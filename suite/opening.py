"""Open pages as a person does, from files, pipes and a real server on 127.0.0.1, and look at what comes out.

  opening.py [--pages DIR] [--engine PROGRAM]

Every check names its source of truth. CHROMIUM is Chromium 159 run live on the same address with scripts off: the words of its innerText,
without white space, and the style sheets it asks for. CURL is /usr/bin/curl on the same address. RULE is only our own rule, ADR-001 or ADR-002.
"""
import argparse, collections, gzip, http.server, json, os, pathlib, re, subprocess, sys, tempfile, threading, time, urllib.parse

from engine import DATA, DEFAULT, HERE, Server, ended
from look import numbered

CHROMIUM, CURL, RULE = "Chromium run live", "curl run live", "our own rule"
# What a person sees, as ADR-003 defines the command text. text.py judges the spaces and the lines.
# What text adds by the rule in adrs/engine.md is put into Chromium's page first: folded parts are open, and pictures, fields,
# drawings and films give their words. The rest is Chromium's innerText.
WORDS = """() => {
  const name = e => e.getAttribute('aria-label') || e.getAttribute('title') || '';
  // The element stays, because the spaces around it hang on it. The marks become a space where words stand on that side in the same line.
  const put = (e, words) => { if (words.trim()) e.before(`\\uE000${words.replace(/\\s+/g, ' ').trim()}\\uE001`); };
  for (const e of document.querySelectorAll('details')) e.open = true;
  for (const e of document.querySelectorAll('svg')) {
    if (e.parentElement?.closest('svg') || getComputedStyle(e).display === 'none') continue;
    const texts = [...e.querySelectorAll('text, foreignObject')].filter(t => !t.parentElement.closest('text, foreignObject')).map(t => t.textContent.trim()).filter(Boolean).join(' ');
    const title = [...e.children].find(c => c.localName === 'title');
    put(e, texts || (e.getAttribute('aria-hidden') === 'true' ? '' : name(e) || (title ? title.textContent : '')));
    e.replaceChildren();
  }
  for (const e of document.querySelectorAll('img, input, textarea, video, audio, iframe, embed')) {
    if (getComputedStyle(e).display === 'none' || e.type === 'image') continue;
    const is_field = e.matches('textarea') || e.matches('input') && !/^(hidden|checkbox|radio|range|color|file|submit|reset|button)$/.test(e.type);
    put(e, e.matches('img') ? e.alt : is_field ? (e.type === 'password' ? '' : e.value) || e.placeholder : e.matches('input') ? (/^(submit|reset|button)$/.test(e.type) ? e.getAttribute('value') ?? {submit: 'Submit', reset: 'Reset'}[e.type] ?? '' : '') : e.matches('video') ? name(e) || 'video'
      : e.matches('audio') ? (e.controls ? name(e) || 'audio' : '') : name(e));
  }
  for (const e of document.querySelectorAll('select')) {
    if (getComputedStyle(e).display !== 'none') put(e, (e.multiple || e.size > 1 ? [...e.options] : [...e.selectedOptions]).map(o => o.textContent).join(' '));
    e.replaceChildren();
  }
  return document.body.innerText.replace(/\\uE001\\uE000/g, ' ').replace(/(^|\\s)\\uE000/g, '$1').replace(/\\uE000/g, ' ')
    .replace(/\\uE001(?=\\s|$)/g, '').replace(/\\uE001/g, ' ');
}"""
WRONG, COUNT = [], collections.Counter()


def check(truth, name, is_right, seen=""):
    COUNT[truth] += 1
    name = numbered(name)
    if not is_right:
        WRONG.append(name)
        print(f"wrong: {name} ({truth})\n  {str(seen)[:600]}")


class Handler(http.server.SimpleHTTPRequestHandler):
    """Files from the folder of the check, and the answers in ROUTES: status, headers and body, or a function that writes to the client."""
    routes, asked = {}, []

    def log_request(self, code="-", size="-"):
        self.asked.append((self.path, int(code)))

    def do_GET(self):
        answer = self.routes.get(self.path)
        if answer is None:
            return super().do_GET()
        if callable(answer):
            return answer(self)
        status, headers, body = answer
        self.send_response(status)
        for name, value in {"Content-Length": str(len(body)), **headers}.items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def squeeze(text):
    """Without white space, and without the control characters that the command leaves out."""
    return re.sub(r"[\s\0-\x1f\x7f-\x9f]", "", text)


def bare(url):
    return urllib.parse.urlsplit(url).path


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pages", type=pathlib.Path, default=DATA / "pages")
    ap.add_argument("--engine", default=DEFAULT)
    o = ap.parse_args()
    (HERE / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = pathlib.Path(folder)
        (folder / "pages").symlink_to(o.pages.resolve())
        server = Server(("127.0.0.1", 0), lambda *a: Handler(*a, directory=str(folder)))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        import reference
        with reference.browser("chromium") as browser:
            # The size that our program takes when none is given: what a page shows depends on its width.
            tab = browser.new_context(java_script_enabled=False, viewport={"width": 1000, "height": 800}).new_page()
            checks(o, folder, f"http://127.0.0.1:{server.server_address[1]}", tab)
    print("\n".join(f"{n} checks by {truth}" for truth, n in COUNT.items()) + f"\n{len(WRONG)} wrong")
    return bool(WRONG)


def checks(o, folder, site, tab):
    def run(*args, stdin=b"", timeout=60):
        done = subprocess.run([o.engine, *args], input=stdin, capture_output=True, timeout=timeout, cwd=folder)
        ended(f"command {args}", done.returncode, 0, 1, 2, said=done.stderr)
        return done.returncode, done.stdout.decode(), done.stderr.decode()

    def fails(name, args, *words, stdin=b""):
        code, out, err = run(*args, stdin=stdin)
        check(RULE, name, code == 2 and not out and err.count("\n") == 1 and all(w in err for w in words), (args, code, out[:200], err))
        return err

    def shows(name, args, text, *warned, stdin=b"", truth=RULE):
        code, out, err = run(*args, stdin=stdin)
        check(truth, name, code == 0 and out == text and all(w in err for w in warned) and bool(err) == bool(warned), (args, code, out[:300], err))

    def like_chromium(name, address, *args):
        """The same words, and the same style sheets for the links of the page. One that is missing has no sheet in Chromium."""
        tab.goto(address)
        theirs = tab.evaluate(WORDS)
        # A sheet that another one imports is asked for too, unless it is for another medium.
        sheets = tab.evaluate("""() => {
          const imported = s => [...s.cssRules].filter(r => r.styleSheet && matchMedia(r.media.mediaText || 'all').matches).flatMap(r => [r.styleSheet, ...imported(r.styleSheet)]);
          const own = [...document.styleSheets].filter(s => !s.ownerNode.relList || !s.ownerNode.relList.contains('alternate'));
          return own.flatMap(s => [s, ...(location.protocol == 'file:' ? [] : imported(s))]).map(s => s.href).filter(href => href);
        }""")
        Handler.asked.clear()
        code, ours, err = run("text", *(args or [address]))
        check(CHROMIUM, name + ", the words", code == 0 and squeeze(ours) == squeeze(theirs), (code, err, first_difference(squeeze(ours), squeeze(theirs))))
        if address.startswith("http"):
            theirs, ours = {bare(s) for s in sheets}, {bare(path) for path, _ in Handler.asked} - {bare(address), bare(tab.url)}
            check(CHROMIUM, name + ", the style sheets", ours == theirs, (ours ^ theirs, Handler.asked))

    def put(name, content):
        (folder / name).parent.mkdir(parents=True, exist_ok=True)
        (folder / name).write_bytes(content if isinstance(content, bytes) else content.encode())
        return name

    routes, html = Handler.routes, {"Content-Type": "text/html"}

    # The real event: real pages from a real server, and the same ones as files.
    for name in (HERE / "suite/pages.txt").read_text().split():
        like_chromium(f"{name} from a server", f"{site}/pages/{name}/index.html")
        like_chromium(f"{name} as a file", (o.pages / name / "index.html").resolve().as_uri(), str(o.pages / name / "index.html"))

    # Encodings. Each page is served and, where no header has a say, also opened as a file.
    word = "é ß “x” Ж 日本"
    pages = {
        "utf-8 by header": (word.encode(), "text/html; charset=utf-8"),
        "latin1 by header means windows-1252": ("é “x”".encode("cp1252"), "text/html; charset=latin1"),
        "the header beats the meta": ("<meta charset=utf-8>é".encode("cp1252"), 'text/html;charset="ISO-8859-1"'),
        "a byte order mark beats the header": (b"\xef\xbb\xbf" + word.encode(), "text/html; charset=koi8-r"),
        "utf-16 by its mark": (b"\xff\xfe" + word.encode("utf-16-le"), "text/html"),
        "utf-16 big end first": (b"\xfe\xff" + word.encode("utf-16-be") + b"\0", "text/html"),
        "utf-16 by header": (word.encode("utf-16-le"), "text/html; charset=utf-16"),
        "meta says utf-16 in ASCII": ("<meta charset=utf-16>é".encode(), "text/html"),
        "an unknown charset in the header": ("<meta charset=koi8-r>Ж".encode("koi8-r"), "text/html; charset=nonsense"),
        "a guess": ("é “x”".encode("cp1252"), "text/html"),
        "utf-8 without a word about it": ("é “x” and more words".encode(), "text/html"),
        "broken utf-8": (b"a\xe2\x82b\xf0\x9f\x98c\xffd\xed\xa0\x80e\xc0\xafz", "text/html; charset=utf-8"),
        "meta after a long comment": (b"<html><head><!--" + b"x" * 3000 + b"--><title>a<b</title><style>p > a</style><meta http-equiv=Content-Type content='text/html; charset=koi8-r'>" + "Жук".encode("koi8-r"), "text/html"),
        "meta inside a comment, a script and a title": ("<!--<meta charset=koi8-r>--><script>'<meta charset=koi8-r>'</script><title><meta charset=koi8-r></title>é".encode("cp1252"), "text/html"),
        "meta early in the body": ("<body><p>a<meta charset=windows-1251>Ж".encode("cp1251"), "text/html"),
        "meta late in the body": (("<body><p>" + "a" * 2000 + "<meta charset=windows-1251>é").encode("cp1252"), "text/html"),
        "an XML declaration": ('<?xml version="1.0" encoding="windows-1251"?><p>Ж'.encode("cp1251"), "text/html"),
        "plain text has no meta": ("<meta charset=koi8-r>é".encode("cp1252"), "text/plain"),
    }
    for codec in "shift_jis euc_jp iso2022_jp gbk gb18030 big5 euc_kr cp1250 cp1253 cp1255 koi8_u iso8859_2 iso8859_7 cp874 mac_roman".split():
        text = bytes(range(0xC0, 0xFF)).decode(codec, "ignore") if codec[:2] in "cp ko is ma" and codec != "iso2022_jp" else {"b": "中文字", "g": "中文字é", "e": "한국말" if codec == "euc_kr" else "日本語"}.get(codec[0], "日本語テスト")
        label = {"iso2022_jp": "iso-2022-jp", "cp874": "tis-620", "mac_roman": "macintosh"}.get(codec, codec.replace("iso8859_", "iso-8859-").replace("cp", "windows-").replace("_", "-"))
        pages[f"{codec} by meta"] = (f"<meta charset={label}><p>{text}".encode(codec), "text/html")
        if codec != "iso2022_jp":
            pages[f"broken {codec}"] = (text.encode(codec)[:-1] + b"<p>\xff\x80 a\x81\x30b\xa0\xfe\xfe", f"text/html; charset={label}")
    for i, (name, (body, type)) in enumerate(pages.items()):
        routes[f"/encoding/{i}"] = 200, {"Content-Type": type}, body
        like_chromium(name, f"{site}/encoding/{i}")
        if type == "text/html":
            path = folder / put(f"encoding-{i}.html", body)
            like_chromium(name + ", as a file", path.as_uri(), str(path))

    # The network. A redirect moves the base, and what the page names is asked for there.
    routes["/start"] = 302, {"Location": "/new/place/page.html?a=1"}, b"moved"
    put("new/place/page.html", "<link rel=stylesheet href=missing.css><link rel=stylesheet href=../there.css><p>foo<b>bar</b><p>two")
    put("new/there.css", "p{}")
    shows("a redirect to another folder", ["text", site + "/start"], "foobar\n\ntwo\n", site + "/new/place/missing.css")
    like_chromium("a redirect to another folder", site + "/start")
    fetched = subprocess.run(["/usr/bin/curl", "-q", "-sL", site + "/start"], capture_output=True).stdout
    check(CURL, "a page through standard input is the page from the server", run("text", "-", stdin=fetched)[1] == run("text", site + "/start")[1])
    routes["/to-file"] = 302, {"Location": (folder / "secret.html").as_uri()}, b""
    put("secret.html", "secret")
    fails("a redirect to a file", ["text", site + "/to-file"], "file:")
    routes["/loop"] = 302, {"Location": "/loop"}, b""
    fails("a redirect without an end", ["text", site + "/loop"], "redirect")
    for i in range(12):
        routes[f"/hop{i}"] = (302, {"Location": f"hop{i + 1}"}, b"") if i < 11 else (200, html, b"end")
    shows("ten redirects", ["text", site + "/hop1"], "end\n")
    fails("eleven redirects", ["text", site + "/hop0"], "redirect")
    routes["/gone"] = 404, html, b"<h1>Nothing here</h1>"
    shows("a 404 is shown", ["text", site + "/gone"], "Nothing here\n", "404")
    routes["/zip"] = 200, {**html, "Content-Encoding": "gzip"}, gzip.compress(b"<p>unpacked")
    shows("a gzip body", ["text", site + "/zip"], "unpacked\n")
    routes["/bomb"] = 200, {**html, "Content-Encoding": "gzip"}, gzip.compress(b"<p>" + b"a" * 21_000_000)
    fails("21 MB after unpacking", ["text", site + "/bomb"], "20 MB")
    routes["/short"] = 200, {**html, "Content-Length": "5000"}, b"<p>only this"
    fails("a body shorter than promised", ["text", site + "/short"], site + "/short")
    routes["/late"] = lambda client: (time.sleep(12), client.wfile.write(b"HTTP/1.0 200 OK\r\nContent-Type: text/html\r\n\r\n<p>at last"))
    shows("a server that answers after 12 seconds", ["text", site + "/late"], "at last\n")
    routes["/slow"] = lambda client: time.sleep(33)
    start = time.time()
    fails("a server that does not answer", ["text", site + "/slow"], site + "/slow")
    check(RULE, "the time limit is 30 seconds", 29 < time.time() - start < 33, time.time() - start)
    fails("nobody listens", ["text", "http://127.0.0.1:9/"], "127.0.0.1")
    err = fails("a password in the address", ["text", site.replace("//", "//me:secret@")], "password")
    check(RULE, "the password is not shown", "secret" not in err, err)
    routes["/spy"] = 200, html, f"<link rel=stylesheet href='{(folder / 'secret.css').as_uri()}'><p>x".encode()
    put("secret.css", "p{}")
    put("shown.css", "p::before{content:'read '}")
    routes["/base-spy"] = 200, html, f"<base href='file:///'><style>@import '{(folder / 'shown.css').as_uri()}';</style><p>x".encode()
    shows("nor does one whose base says file", ["text", site + "/base-spy"], "x\n", "shown.css")
    shows("a page from the network names a local file", ["text", site + "/spy"], "x\n", "secret.css")
    routes["/braces/%7Ba,b%7D[1-3]"] = 200, html, b"braces"
    shows("braces are only characters", ["text", site + "/braces/{a,b}[1-3]"], "braces\n")
    routes["/base"] = 200, html, b"<base href=/new/x/><link rel='alternate stylesheet' href=no.css><link rel=stylesheet href=../there.css><link rel=stylesheet type=text/x href=no2.css><template><link rel=stylesheet href=no3.css></template>"
    like_chromium("which links are style sheets", site + "/base")
    put("local.html", f"<link rel=stylesheet href={site}/new/there.css><link rel=stylesheet href=new/there.css><p>x")
    shows("a local page may use the network", ["text", "local.html"], "x\n")

    # Types.
    for name, start, type in ("png", b"\x89PNG\r\n\x1a\n\0\0", "image/png"), ("pdf", b"%PDF-1.7\n", "application/pdf"), ("gzip", b"\x1f\x8b\x08\0", "application/gzip"), ("zip", b"PK\3\4", "application/zip"):
        fails(f"{name} by its first bytes", ["text", put(name + "-file", start + b"\1\2")], name)
        routes["/" + name] = 200, {"Content-Type": type}, b"no such bytes"
        fails(f"{name} by its header", ["text", f"{site}/{name}"], name)
    tags = "# A\n<b>x</b>  &amp;\n\ty\n"
    for name in "a.md", "a.txt", "a.json", "a.css", "no-ending":
        shows(f"{name} is shown as it is", ["text", put(name, tags)], tags)
    routes["/plain"] = 200, {"Content-Type": "text/plain"}, b"<p>as it is"
    shows("text/plain by header", ["text", site + "/plain"], "<p>as it is\n")
    routes["/no-type"] = 200, {}, b" <!-- x --><p>no type"
    shows("no type, and it starts like HTML", ["text", site + "/no-type"], "no type\n")
    shows("no ending, and it starts like HTML", ["text", put("page", "\n<!doctype html><p>a&amp;b")], "a&b\n")
    shows("XHTML", ["text", put("a.xhtml", "<?xml version='1.0'?><html xmlns='http://www.w3.org/1999/xhtml'><body><p>x</p></body></html>")], "x\n")

    # Names, as a person types them.
    put("a b%20c?d.html", "<p>odd name")
    put("e.html", "<p>one<p>two")
    put("e.html#x", "<p>its own name")
    os.mkfifo(folder / "pipe")
    threading.Thread(target=lambda: (folder / "pipe").write_bytes(b"<p>piped"), daemon=True).start()
    shows("a named pipe", ["text", "pipe"], "piped\n")
    shows("a local name is taken literally", ["text", "a b%20c?d.html"], "odd name\n")
    shows("a file address is not", ["text", (folder / "a b%20c?d.html").as_uri() + "?q#part"], "odd name\n")
    shows("a part of a page", ["text", "new/place/../../e.html#part"], "one\n\ntwo\n")
    shows("a file with # in its name wins", ["text", "e.html#x"], "its own name\n")
    shows("standard input is HTML", ["text", "-"], "a b\n", stdin=b"a  <i>b")
    shows("an empty file", ["text", put("empty.html", "")], "")
    shows("no terminal, so the text view", ["e.html"], "one\n\ntwo\n")
    shows("options in any order", ["text", "--width=0500", "e.html", "--height", "300", "--width", "20"], "one\n\ntwo\n")
    shows("-- ends the options", ["text", "--", put("--width", "<p>dashes")], "dashes\n")
    shows("what is left out", ["text", "-"], "a\tb[31m\nno script\n", stdin=b"<title>t</title><style>s</style><script>s</script><template>t</template><!--c--><pre>a\tb\x1b[31m\x07</pre><noscript>no script</noscript>")
    fails("a missing file", ["text", "gone.html"], "gone.html")
    check(RULE, "a missing page is no web address", "http" not in run("text", "gone.html#x")[2])
    fails("a folder", ["text", "new"], "new")
    fails("a web address without a scheme", ["text", "example.invalid/a.html"], "no such file", "https://example.invalid/a.html")
    fails("a local server without a scheme", ["text", "localhost:9/a"], "http://localhost:9/a")
    fails("a numeric address without a scheme", ["text", "[::1]:9/a"], "http://[::1]:9/a")
    shows("a server that answers, without a scheme", ["text", site.removeprefix("http://") + "/plain"], "<p>as it is\n")
    fails("another scheme", ["text", "ftp://example.com/"], "ftp")

    # The command line.
    for args, *words in ([], "usage"), (["text"], "usage"), (["boxes", "e.html"], "usage"), (["serve"], "usage"), (["text", "e.html", "page"], "page"), (["frob", "e.html"], "frob"), \
            (["text", "--frob", "e.html"], "--frob"), (["text", "e.html", "--width"], "--width"), *((["text", "e.html", "--width", w], "--width", w) for w in ("0", "-5", "abc", "5px")), (["text", "--height=", "e.html"], "--height"):
        fails(f"arguments {args}", args, *words)
    for option, word in ("--help", "usage"), ("-h", "usage"), ("--version", "page-engine"):
        code, out, err = run(option)
        check(RULE, option, code == 0 and word in out and not err, (code, out, err))
    for name in "before", "breaks", "after":
        put(f"{name}.svg", "<svg xmlns='http://www.w3.org/2000/svg' width='30' height='20'><rect width='30' height='20'/></svg>")
    put("breaks.html", "<!doctype html>" + "".join(f"<p><img src={name}.svg></p>" for name in ("before", "breaks", "after")))
    done = subprocess.run([o.engine, "boxes", "breaks.html", "img"], capture_output=True, text=True, timeout=60, cwd=folder, env={**os.environ, "PAGE_ENGINE_PANIC": "/breaks.svg"})
    wide = [b["box"] and b["box"]["width"] for b in json.loads(done.stdout or "[]")]
    check(RULE, "a picture that breaks the engine is named, and the others are there", done.returncode == 0 and done.stderr.count("\n") == 1 and "a picture broke the engine" in done.stderr
          and len(wide) == 3 and wide[0] == wide[2] == 30, (done.returncode, wide, done.stderr))
    put("long.txt", "line\n" * 500_000)
    done = subprocess.run(["/bin/bash", "-c", '"$0" text long.txt | head -1; echo "${PIPESTATUS[0]}"', o.engine], capture_output=True, cwd=folder)
    ended("a closed pipe", int(done.stdout.split()[-1]), said=done.stderr)
    check(RULE, "a closed pipe ends quietly", (done.stdout, done.stderr) == (b"line\n0\n", b""), done)


def first_difference(a, b):
    at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
    return f"at {at}: ours {a[max(0, at - 30):at + 40]!r}, theirs {b[max(0, at - 30):at + 40]!r}"


if __name__ == "__main__":
    sys.exit(main())
