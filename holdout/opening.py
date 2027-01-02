"""Held checks for phase 2b: opening files and addresses, encodings, and the ordinary cases of ADR-002.

  opening.py [--engine CMD] [--refs DIR] [--boxes] [NAME ...]      only the checks that have NAME in their name

Every check starts the real program and looks at stdout, stderr and the exit code. Pages come from a server on 127.0.0.1 or from files.
"text" is judged by its words, because its lines come in a later phase. --boxes adds the rows about selectors, for phase 4a.
Each check names its source of truth: live Chromium, live curl with the limits of ADR-001, a standard, or only our own rule.
"""
import argparse, collections, gzip, http.server, json, os, re, shlex, shutil, ssl, subprocess, sys, threading, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT + "/suite")
from engine import ended
from look import DONE, ERROR, ink, table

DIR = ROOT + "/tmp/opening"
CHROMIUM, CURL, STANDARD, OWN = "live Chromium", "live curl", "standard", "own rule"
PNG = bytes.fromhex("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360606060000000050001a5f645400000000049454e44ae426082")
CHECKS, LOG, ROUTES, ARGS, BASE, TAB = [], [], {}, None, None, None


# --- the server ---

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        LOG.append((self.path, dict(self.headers)))
        self.answer(self.path.split("?")[0])

    def answer(self, path):
        if path.startswith("/real/") and ".." not in path:
            file = f"{ARGS.refs}/pages/{path[6:]}" + ("index.html" if path.endswith("/") else "")
            kind = {"html": "text/html; charset=utf-8", "css": "text/css", "svg": "image/svg+xml"}.get(file.rsplit(".")[-1], "application/octet-stream")
            answer = (200, {"Content-Type": kind}, open(file, "rb").read()) if os.path.isfile(file) else (404, {}, b"")
        else:
            answer = ROUTES.get(path, (404, {"Content-Type": "text/html"}, b"<p>gone away"))
        if callable(answer):
            return answer(self)
        status, headers, body = answer
        self.send_response(status)
        for name, value in ({"Content-Length": len(body)} | headers).items():
            self.send_header(name, str(value))
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass  # the program may stop reading


class Server(http.server.ThreadingHTTPServer):
    request_queue_size = 128
    daemon_threads = True


def page(path, body, kind="text/html; charset=utf-8", status=200, **headers):
    ROUTES[path] = (status, ({"Content-Type": kind} if kind else {}) | {k.replace("_", "-"): v for k, v in headers.items()}, body if isinstance(body, bytes) else body.encode())
    return path


def hop(path, to, status=302):
    ROUTES[path] = (status, {"Location": to}, b"")
    return path


def slow(self):
    time.sleep(3)
    self.answer("/new/page.html")


def drip(self):
    self.send_response(200)
    self.send_header("Content-Type", "text/html")
    self.end_headers()
    try:
        for _ in range(35):
            self.wfile.write(b"<p>drop")
            time.sleep(1)
    except OSError:
        pass


def unsafe_server():
    """An https server with a certificate of its own making."""
    subprocess.run(["/usr/bin/openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=127.0.0.1", "-keyout", DIR + "/key.pem", "-out", DIR + "/cert.pem"],
                   check=True, capture_output=True)
    context, server = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER), Server(("127.0.0.1", 0), Handler)
    context.load_cert_chain(DIR + "/cert.pem", DIR + "/key.pem")
    server.socket = context.wrap_socket(server.socket, server_side=True)
    server.handle_error = lambda *args: None  # a client that hangs up is what we want
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"https://127.0.0.1:{server.server_address[1]}/new/page.html"


# --- running the program and judging it ---

Result = collections.namedtuple("Result", "code out err")


def run(args, stdin=b"", env=None):
    command = shlex.split(ARGS.engine) + args
    for attempt in range(2):  # a timeout on a busy machine is asked once more before it counts
        try:
            done = subprocess.run(command, input=stdin, capture_output=True, timeout=90, cwd=DIR, env=os.environ | {"no_proxy": "127.0.0.1"} | (env or {}))
            ended("opening", done.returncode, 0, 1, 2, said=done.stderr)
            return Result(done.returncode, done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace"))
        except subprocess.TimeoutExpired:
            result = Result("timeout", "", "")
    ended("opening", "timeout")
    return result


def shows(args, words, err=(), **more):
    """Exit 0 and exactly these words, with these pieces on stderr."""
    r = run(args, **more)
    if r.code != 0:
        return f"exit {r.code}, stderr {r.err[-150:]!r}"
    if r.out.split() != words.split():
        return f"words {r.out.split()[:12]}, wanted {words.split()[:12]}"
    return next((f"stderr lacks {e!r}: {r.err[-150:]!r}" for e in err if e.lower() not in r.err.lower()), "")


def blank(args, err=()):
    """Exit 0 and no words, from a program that does show words when there are some."""
    return shows(["text", "page.html"], "two words") or shows(args, "", err)


def refused(args, *names, one_line=True, kind="", **more):
    """Exit 2, nothing on stdout, one line on stderr that has these pieces, and the kind of file outside its name."""
    r = run(args, **more)
    if r.code != 2:
        return f"exit {r.code} and not 2, stdout {r.out[:80]!r}, stderr {r.err[-150:]!r}"
    if r.out:
        return f"stdout is not empty: {r.out[:80]!r}"
    if not r.err.strip() or (one_line and len(r.err.strip().splitlines()) != 1):
        return f"stderr is not one line: {r.err[:200]!r}"
    if kind not in r.err.replace("".join(args[-1:]), "").lower():
        return f"stderr does not say {kind}: {r.err[:200]!r}"
    return next((f"stderr lacks {n!r}: {r.err[:200]!r}" for n in names if n.lower() not in r.err.lower()), "")


SEEN = """() => {
  const walk = document.createTreeWalker(document, NodeFilter.SHOW_TEXT), out = [];
  while (walk.nextNode()) {
    const e = walk.currentNode.parentElement;
    if (!e.closest('head, script, style, title, template, select, svg, textarea') && e.checkVisibility({visibilityProperty: true})) out.push(walk.currentNode.data);
  }
  return out;
}"""


def visible(address):
    """Every piece of text that Chromium shows. Also what it asked our server for."""
    LOG.clear()
    TAB.goto(address if "://" in address else BASE + address, timeout=90000)
    return TAB.evaluate(SEEN), sorted(p for p, _ in LOG if p != "/favicon.ico")


def squash(text):
    return re.sub(r"\s+", "", text).casefold()


def like_chromium(args, address, **more):
    """The program shows every visible piece of text, in the same order. It may show hidden ones too, until it knows styles."""
    pieces = [squash(p) for p in visible(address)[0] if p.strip()]
    r = run(args, **more)
    if r.code != 0:
        return f"exit {r.code}, stderr {r.err[-150:]!r}"
    out, at, missing = squash(r.out), 0, []
    for piece in pieces:
        found = out.find(piece, at)
        if found < 0:
            missing.append(piece)
        else:
            at = found + len(piece)
    return f"{len(missing)} of {len(pieces)} pieces are missing, first {missing[:1]}" if missing or not pieces else ""


def same_requests(path, only=""):
    """The program asks the server for the same paths as Chromium does."""
    want = [p for p in visible(path)[1] if only in p]
    LOG.clear()
    r = run(["text", BASE + path])
    got = sorted(p for p, _ in LOG if only in p)
    return "" if want and got == want and r.code == 0 else f"asked for {got}, Chromium for {want}, exit {r.code}"


def like_curl(path):
    """What curl gets with the limits of ADR-001 is shown, and what curl refuses is refused."""
    address = path if "://" in path else BASE + path
    curl = subprocess.run(["/usr/bin/curl", "-q", "-sL", "--compressed", "--max-time", "30", "--max-redirs", "10", "--max-filesize", "20000000", "--proto", "=http,https",
                           "--proto-redir", "=http,https", "--", address], capture_output=True, env=os.environ | {"no_proxy": "127.0.0.1"})
    return refused(["text", address]) if curl.returncode else shows(["text", address], re.sub(r"<[^>]*>", " ", curl.stdout.decode()))


def check(source, name, test):
    CHECKS.append((source, name, test))


def put(name, data):
    path = f"{DIR}/{name}"
    with open(path, "wb") as f:
        f.write(data if isinstance(data, bytes) else data.encode())
    return path


# --- the checks ---

def real_event():
    for name in "nginx-guide", "wikipedia-box", "rfc8259":
        check(CHROMIUM, f"a real page from a real server: {name}", lambda n=name: like_chromium(["text", f"{BASE}/real/{n}/"], f"/real/{n}/"))
    file = lambda n: os.path.abspath(f"{ARGS.refs}/pages/{n}/index.html")
    check(CHROMIUM, "a real page from a file", lambda: like_chromium(["text", file("effective-go")], "file://" + file("effective-go")))
    check(OWN, "the same real page from a file and from a server", lambda: "" if (a := run(["text", file("pep8")])).code == 0 and a.out.strip()
          and a.out == run(["text", f"{BASE}/real/pep8/"]).out else "the two differ, or there is no text")
    check(CHROMIUM, "a real page asks for the same style sheets", lambda: same_requests("/real/nginx-guide/", ".css"))


def network():
    page("/new/page.html", "<link rel=stylesheet href=style.css><p>arrived safely")
    page("/new/style.css", "p { color: red }", "text/css")
    for status in 301, 302, 303, 307, 308:
        check(CURL, f"redirect {status} to another folder", lambda p=hop(f"/old/{status}", "/new/page.html", status): like_curl(p))
    check(CHROMIUM, "after a redirect the new address is the base", lambda: same_requests("/old/302"))
    check(CURL, "redirect to a relative address", lambda: like_curl(hop("/old/relative", "../new/page.html")))
    check(CURL, "redirect without a scheme", lambda: like_curl(hop("/old/slashes", BASE[5:] + "/new/page.html")))
    put("secret.html", "<p>secret")
    check(CURL, "redirect to file:", lambda: like_curl(hop("/old/file", f"file://{DIR}/secret.html")))
    check(CURL, "redirect to ftp:", lambda: like_curl(hop("/old/ftp", "ftp://127.0.0.1/x")))
    check(CURL, "redirect to itself", lambda: like_curl(hop("/loop", "/loop")))
    for n in range(1, 12):
        hop(f"/hop/{n}", f"/hop/{n - 1}" if n > 1 else "/new/page.html")
    check(CURL, "10 redirects", lambda: like_curl("/hop/10"))
    check(CURL, "11 redirects", lambda: like_curl("/hop/11"))
    check(OWN, "a 404 is shown and named", lambda: shows(["text", BASE + "/nowhere"], "gone away", ["404"]))
    check(OWN, "a 500 is shown and named", lambda: shows(["text", BASE + page("/broken", "<p>try later", status=500)], "try later", ["500"]))
    check(OWN, "a 404 without a body", lambda: blank(["text", BASE + page("/bare", "", status=404)], ["404"]))
    ROUTES.update({"/slow": slow, "/drip": drip, "/stuck": lambda self: time.sleep(35), "/mute": lambda self: None})
    check(CURL, "an answer after 3 seconds", lambda: like_curl("/slow"))

    def limit(path):
        start = time.time()
        # curl takes 30 seconds and then the program as long, so less than 59 means that it gave up early.
        return like_curl(path) or ("" if 59 < time.time() - start < 80 else f"curl and the program took {time.time() - start:.0f} seconds, not 30 each")
    check(CURL, "no answer within 30 seconds", lambda: limit("/stuck"))
    check(CURL, "an answer that drips for 35 seconds", lambda: limit("/drip"))
    packed = gzip.compress(b"<p>was packed tight")
    check(CHROMIUM, "a gzip body", lambda: like_chromium(["text", BASE + page("/gzip", packed, Content_Encoding="gzip")], "/gzip"))
    check(CURL, "a body shorter than promised", lambda: like_curl(page("/short", "<p>half a", Content_Length=5000)))
    check(CURL, "a server that hangs up", lambda: like_curl("/mute"))
    check(CURL, "nobody listens", lambda: like_curl("http://127.0.0.1:9/x"))
    check(CURL, "a host that does not exist", lambda: like_curl("http://no-such-host.invalid/"))
    check(CURL, "a certificate that nobody vouches for", lambda: like_curl(unsafe_server()))
    check(CURL, "a page of 25 MB is over the limit", lambda: like_curl(page("/huge", b"<p>word</p>" * 2_300_000)))
    check(CURL, "a page of 5 MB", lambda: like_curl(page("/big", b"<p>word</p>\n" * 420_000)))
    hop("/cookie", "/jar")[0]
    ROUTES["/cookie"][1]["Set-Cookie"] = "a=b; Path=/"
    page("/jar", "<p>jar")

    def private():
        put("home/.curlrc", 'user-agent = "from-curlrc"\n')
        LOG.clear()
        r = run(["text", BASE + "/cookie"], env={"HOME": DIR + "/home", "CURL_HOME": DIR + "/home"})
        jar = [h for p, h in LOG if p == "/jar"]
        return "" if r.code == 0 and len(jar) == 1 and "Cookie" not in jar[0] and "from-curlrc" not in str(LOG) else f"exit {r.code}, {len(jar)} requests, or a cookie or the .curlrc was used"
    check(OWN, "no cookie goes back and .curlrc is not read", private)
    for path in "/x[1-3].html", "/%7Ba,b%7D.html", "/a%20b.html", "/%C3%A9.html", "/b.html", "/a%7Cb", "/a%20b", "/x.html", "/a/b", "/a%5Eb":
        page(path, "<p>odd")
    for odd in "/x[1-3].html", "/{a,b}.html", "/a b.html", "/é.html?q=ä", "/a/../b.html", "/a|b", "/a%20b", "/x.html#part", "/a\\b", "/a^b":
        check(CHROMIUM, f"what is asked for: {odd}", lambda o=odd: same_requests(o))
    check(CHROMIUM, "a base element", lambda: same_requests(page("/based", "<base href=/new/><link rel=stylesheet href=style.css><p>x")))
    check(STANDARD, "a scheme in capitals", lambda: shows(["text", BASE.replace("http", "HTTP") + "/new/page.html"], "arrived safely"))
    check(OWN, "a style sheet that is missing", lambda: shows(["text", BASE + page("/bald", "<link rel=stylesheet href=/lost.css><p>still here")], "still here", ["lost.css"]))
    # A program that does open the pipe waits there for ever and fails by its timeout. Chromium refuses such a link.
    os.mkfifo(DIR + "/spy.css")
    check(OWN, "a page from a server does not open a local file", lambda: shows(["text", BASE + page("/spy", f"<link rel=stylesheet href='file://{DIR}/spy.css'><p>quiet")], "quiet"))
    check(OWN, "a picture that is missing", lambda: shows(["text", BASE + page("/blind", "<img src=/lost.png><p>still here")], "still here"))


def types():
    pdf = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n"
    check(OWN, "a PDF from a server", lambda: refused(["text", BASE + page("/doc", pdf, "application/pdf")], kind="pdf"))
    check(OWN, "a picture from a server", lambda: refused(["text", BASE + page("/pic", PNG, "image/png")], kind="png"))
    check(OWN, "an archive from a server", lambda: refused(["text", BASE + page("/packed", b"PK\3\4", "application/zip")], kind="zip"))
    check(OWN, "a PDF file", lambda: refused(["text", put("doc.pdf", pdf)], kind="pdf"))
    check(OWN, "a picture file", lambda: refused(["text", put("pic.png", PNG)], kind="png"))
    check(CHROMIUM, "plain text from a server is not HTML", lambda: like_chromium(["text", BASE + page("/plain", "a <b>c</b> &amp; d", "text/plain")], "/plain"))
    check(CHROMIUM, "a .txt file is not HTML", lambda: like_chromium(["text", put("p.txt", "a <b>c</b> &amp; d")], f"file://{DIR}/p.txt"))
    check(CHROMIUM, "HTML from a server that names no type", lambda: shows(["text", BASE + page("/untyped", "<!doctype html><p>a <b>c</b>", None)], "".join(visible("/untyped")[0])))
    check(STANDARD, "a type in capitals", lambda: shows(["text", BASE + page("/loud", "<p>café", "Text/HTML; Charset=UTF-8")], "café"))
    check(OWN, "an ending in capitals", lambda: shows(["text", put("LOUD.HTM", "<p>a <b>c</b>")], "a c"))
    # Chromium shows this one as plain text, and we do not follow it: the user has saved a page without its ending.
    check(OWN, "HTML in a file without an ending", lambda: shows(["text", put("noend", "<!doctype html><p>a <b>c</b>")], "a c"))
    check(CHROMIUM, "plain text in a file without an ending", lambda: like_chromium(["text", put("README", "a <b>c</b> &amp; d")], f"file://{DIR}/README"))


def encodings():
    text = open(f"{ARGS.refs}/pages/wikipedia-box/index.html", encoding="utf-8").read()
    for name in "utf-8", "windows-1252", "utf-16", "shift_jis":
        body = re.sub(r'(?i)<meta charset="?[\w-]+"?', f'<meta charset="{name}"', text).encode(name, "xmlcharrefreplace")
        check(CHROMIUM, f"a real page in {name}", lambda p=page(f"/coded/{name}", body, f"text/html; charset={name}"): like_chromium(["text", BASE + p], p))
    plain = "naïve café".encode()
    for name, body, kind in (
            ("a byte order mark beats the header", b"\xef\xbb\xbf<p>" + plain, "text/html; charset=windows-1252"),
            ("the header beats meta", b"<meta charset=windows-1252><p>" + plain, "text/html; charset=utf-8"),
            ("meta alone", b"<meta charset=utf-8><p>" + plain, "text/html"),
            ("meta in the old form", b"<META content='text/html; charset=utf-8' http-equiv=content-type><p>" + plain, "text/html"),
            ("meta that says utf-16 means utf-8", b"<meta charset=utf-16><p>" + plain, "text/html"),
            ("meta behind 5,000 bytes", b"<!doctype html><head><!--" + b"x" * 5000 + b"--><meta charset=utf-8></head><p>" + plain, "text/html"),
            ("a header with an unknown name", b"<meta charset=utf-8><p>" + plain, "text/html; charset=nonsense"),
            ("latin1 means windows-1252", b"<p>\x80 \x93x\x94 \xe9", "text/html; charset=iso-8859-1"),
            ("nothing said, from a server", b"<p>" + plain, "text/html"),
            ("bytes that are not UTF-8", b"<p>a\xffb\xe2\x82c \xf0\x9f\x98\x80", "text/html; charset=utf-8"),
            ("utf-16 big end first", b"\xfe\xff" + "<p>naïve".encode("utf-16-be"), "text/html")):
        path = page(f"/code/{len(CHECKS)}", body, kind)
        check(CHROMIUM, "encoding: " + name, lambda p=path: like_chromium(["text", BASE + p], p))
    # ADR-001 says windows-1252 here. Chromium sees that a local file is UTF-8, and nearly every file without a label is.
    check(CHROMIUM, "encoding: nothing said, in a UTF-8 file", lambda: like_chromium(["text", put("nolabel.html", b"<p>" + plain)], f"file://{DIR}/nolabel.html"))
    check(CHROMIUM, "encoding: nothing said, in a windows-1252 file", lambda: like_chromium(["text", put("old.html", "<p>café".encode("cp1252"))], f"file://{DIR}/old.html"))


def files():
    word = lambda name: f"file {name.encode().hex()}"
    odd = "a b.html", "a#b.html", "é.html", "100%.html", "a%20b.html", "what?.html"
    for name in *odd, "example.org", "-", "-dash.html":
        put(name, f"<p>{word(name)}")
    check(OWN, "a relative name", lambda: shows(["text", "page.html"], "two words"))
    for name in odd:
        check(OWN, f"a file named {name}", lambda n=name: shows(["text", n], word(n)))
    check(OWN, "an address that is also a file", lambda: shows(["text", "example.org"], word("example.org")))
    check(OWN, "files named - and -dash.html, with ./", lambda: shows(["text", "./-"], word("-")) or shows(["text", "./-dash.html"], word("-dash.html")))
    check(OWN, "page.html#part", lambda: shows(["text", "page.html#part"], "two words"))
    for tail in "a%20b.html", "a%23b.html", "%C3%A9.html", "page.html#part", "page.html?x=1":
        check(CHROMIUM, f"file:// address, {tail}", lambda t=tail: shows(["text", f"file://{DIR}/{t}"], " ".join(visible(f"file://{DIR}/{t}")[0])))
    check(CHROMIUM, "file://localhost/", lambda: like_chromium(["text", f"file://localhost{DIR}/page.html"], f"file://localhost{DIR}/page.html"))
    check(OWN, "an empty file", lambda: blank(["text", put("empty.html", "")]))
    check(CHROMIUM, "a page that is only text", lambda: like_chromium(["text", put("words.html", "just some words")], f"file://{DIR}/words.html"))
    put("code.html", "<title>t</title><style>p{}</style><script>x()</script><!-- c --><p>only <i>this</i>")
    check(CHROMIUM, "script, style, title and comments are not text", lambda: shows(["text", "code.html"], "".join(visible(f"file://{DIR}/code.html")[0])))
    check(OWN, "a missing file", lambda: refused(["text", "no/such.html"], "no/such.html"))
    check(OWN, "a missing file:// address", lambda: refused(["text", f"file://{DIR}/no-such.html"], "no-such.html"))
    check(OWN, "a folder", lambda: refused(["text", DIR + "/home"], DIR + "/home"))

    def locked():
        path = put("locked.html", "<p>locked")
        os.chmod(path, 0)
        return refused(["text", path], path)
    check(OWN, "a file that may not be read", locked)
    check(OWN, "an address without a scheme", lambda: refused(["text", "example.invalid"], "cannot load https://example.invalid"))
    check(OWN, "an address without a scheme, with a path", lambda: refused(["text", "example.invalid/a/b.html"], "cannot load https://example.invalid/a/b.html"))
    check(OWN, "a scheme we do not open", lambda: refused(["text", "ftp://127.0.0.1/x"], "ftp"))
    check(OWN, "a page of 5 MB from standard input", lambda: shows(["text", "-"], "word " * 420_000, stdin=b"<p>word</p>\n" * 420_000))
    check(OWN, "nothing on standard input", lambda: blank(["text", "-"]))

    def pipe():
        os.mkfifo(DIR + "/fifo")
        threading.Thread(target=lambda: open(DIR + "/fifo", "w").write("<!doctype html><p>two words"), daemon=True).start()
        return shows(["text", DIR + "/fifo"], "two words")
    check(OWN, "a pipe with a name, as <(command) gives", pipe)


def commands():
    check(OWN, "PAGE alone, into a pipe, is the text", lambda: shows(["page.html"], "two words"))
    check(OWN, "- alone is standard input", lambda: shows(["-"], "from outside", stdin=b"<p>from outside"))
    for args in "text --width 500 page.html", "text page.html --width 500", "text --height 300 page.html --width 500", "page.html --width 500":
        check(OWN, "options: " + args, lambda a=args: shows(a.split(), "two words"))
    equals = ["text", "--width=500", "page.html"]
    check(OWN, "--width=500 works or is refused, and is never a page", lambda: shows(equals, "two words") and refused(equals, "--width"))
    for args, name in ("text page.html --width wide", "wide"), ("text page.html --width -5", "-5"), ("text page.html --width", "--width"), ("text page.html --wdith 500", "--wdith"):
        check(OWN, "refused: " + args, lambda a=args, n=name: refused(a.split(), n))
    check(OWN, "two pages", lambda: refused(["text", "page.html", "page.html"]))
    check(OWN, "a command that does not exist", lambda: refused(["txet", "page.html"]))
    check(OWN, "no arguments", lambda: refused([], "text", "boxes", one_line=False))
    check(OWN, "text without a page", lambda: refused(["text"], one_line=False))
    check(OWN, "serve without a folder", lambda: refused(["serve"], one_line=False))

    def helps():
        r = run(["--help"])
        return "" if r.code == 0 and not r.err and all(w in r.out for w in ("text", "boxes", "serve", "--width", "--height")) else f"exit {r.code}, stdout {r.out[:100]!r}"
    check(OWN, "--help goes to stdout", helps)

    def version():
        r = run(["--version"])
        return "" if r.code == 0 and re.fullmatch(r"[^\n]*\d+\.\d+[^\n]*\n", r.out) and not r.err else f"exit {r.code}, stdout {r.out[:100]!r}"
    check(OWN, "--version is one line", version)

    def head():
        put("long.html", b"<p>word</p>\n" * 420_000)
        process = subprocess.Popen([*shlex.split(ARGS.engine), "text", "long.html"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=DIR)
        timer = threading.Timer(90, process.kill)
        timer.start()
        first = process.stdout.read(5)
        process.stdout.close()
        err = process.stderr.read()
        code = process.wait()
        timer.cancel()
        ended("opening", code, 0, -13, 141, said=err)
        return "" if b"word" in first and not err and code in (0, -13, 141) else f"exit {code}, first {first!r}, stderr {err[-150:]!r}"
    check(OWN, "text PAGE | head ends quietly", head)

    def stream():
        ask = lambda text: json.dumps({"kind": "tree", "input": text}).encode()
        # U+2028 ends a line for some readers, but not in JSON lines.
        r = run(["serve", "."], stdin=b"\n".join([ask("<p>é\N{LINE SEPARATOR}x"), b"{not json", b'{"kind": "nonsense"}', ask("<b>y")]) + b"\n")
        try:
            lines = [json.loads(line) for line in r.out.split("\n")[:-1]]
        except ValueError:
            return f"a line is not JSON: {r.out[:200]!r}"
        tree = "| <html>\n|   <head>\n|   <body>\n|     <%s>\n|       \"%s\""
        got = [next(iter(line)) if isinstance(line, dict) else line for line in lines]
        return "" if r.code == 0 and got == [tree % ("p", "é\N{LINE SEPARATOR}x"), "error", "error", tree % ("b", "y")] else f"exit {r.code}, lines {got}, stderr {r.err[-100:]!r}"
    check(OWN, "serve goes on after a line it cannot read, and ends with its input", stream)


def boxes():
    put("many.html", "<h2 class='a b'>one</h2><h1 id=top>two</h1><p style='display:none'>three</p><h2>four</h2><p>" + "long " * 40)

    def lists(selector, want, code=0):
        r = run(["boxes", "many.html", selector])
        try:
            got = [[b["tag"], b["id"] or "", b["class"] or "", b["text"].strip(), b["box"] is None] for b in json.loads(r.out)]
        except (ValueError, KeyError, TypeError) as error:
            return f"exit {r.code}, {type(error).__name__} {error}, stdout {r.out[:100]!r}, stderr {r.err[-100:]!r}"
        lines = [line.count('"tag"') for line in r.out.splitlines() if '"tag"' in line]
        return "" if r.code == code and got == want and lines == [1] * len(want) else f"exit {r.code}, {got}"
    one, two, four = ["h2", "", "a b", "one", False], ["h1", "top", "", "two", False], ["h2", "", "", "four", False]
    check(OWN, "boxes: a list of selectors, in document order, each once", lambda: lists("h1, h2, .a", [one, two, four]))
    check(OWN, "boxes: matched but not displayed", lambda: lists("p:not([class])", [["p", "", "", "three", True], ["p", "", "", ("long " * 16).strip(), False]]))
    check(OWN, "boxes: nothing matches", lambda: lists("h6", [], 1))
    for bad, name in ("h1 >", ""), ("::nonsense", "nonsense"), ("p:frob(2)", "frob"), ("", ""), ("h1,,h2", ""):
        check(OWN, f"boxes: the selector {bad!r} is refused", lambda b=bad, n=name: refused(["boxes", "many.html", b], n))
    check(OWN, "boxes: no selector", lambda: refused(["boxes", "many.html"], one_line=False))

    def orders():
        a, b = run(["boxes", "many.html", "--width", "500", "h1"]), run(["boxes", "many.html", "h1", "--width", "500"])
        return "" if a.code == 0 and a.out and a == b else f"exit {a.code} and {b.code}, or the two differ"
    check(OWN, "boxes: options between and after", orders)


def main():
    global ARGS, BASE, TAB
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=ROOT + "/target/release/page-engine")
    ap.add_argument("--refs", default=ROOT + "/tmp/refs")
    ap.add_argument("--boxes", action="store_true")
    ap.add_argument("names", nargs="*")
    ARGS = ap.parse_args()
    shutil.rmtree(DIR, ignore_errors=True)
    os.makedirs(DIR + "/home")
    server = Server(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    BASE = f"http://127.0.0.1:{server.server_address[1]}"
    put("page.html", "<p id=part>two words")
    for group in [real_event, network, types, encodings, files, commands] + [boxes] * ARGS.boxes:
        group()
    counts = collections.defaultdict(lambda: [0, 0])
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))) + "/suite")
    import reference
    with reference.browser("chromium") as browser:
        TAB = browser.new_context(java_script_enabled=False, viewport={"width": 1000, "height": 800}).new_page()
        for source, name, test in CHECKS:
            if ARGS.names and not any(n in name for n in ARGS.names):
                continue
            try:
                problem = test()
            except Exception as error:
                problem = f"{type(error).__name__}: {error}".splitlines()[0][:200]
            counts[source][0] += not problem
            counts[source][1] += 1
            print(ink("ok  ", DONE) if not problem else ink("FAIL", ERROR), f"[{source}] {name}" + (f": {problem}" if problem else ""), flush=True)
    server.shutdown()
    good, total = map(sum, zip(*counts.values())) if counts else (0, 0)
    print(table("opening pages", [(s, f"{a} of {b}") for s, (a, b) in sorted(counts.items())] + [("all", f"{good} of {total}")]))
    return good < total or not total


if __name__ == "__main__":
    sys.exit(main())
