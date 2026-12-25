"""A small stand-in for page-engine, only to show that the checks in opening.py can pass and can fail. It has no parser worth the name.

  standin.py ...           follows the ADRs as opening.py reads them
  standin.py naive ...     the program one would write in five minutes: curl or open, tags out with a pattern, always 0
"""
import html.parser, json, os, re, signal, subprocess, sys, tempfile
from urllib.parse import quote, unquote, urljoin, urlsplit

signal.signal(signal.SIGPIPE, signal.SIG_DFL)


class Reader(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.words, self.skip, self.base, self.sheets = [], None, None, []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag in ("script", "style", "title", "template"):
            self.skip = self.skip or tag
        if tag == "base":
            self.base = self.base or attrs.get("href")
        if tag == "link" and "stylesheet" in (attrs.get("rel") or "") and attrs.get("href"):
            self.sheets.append(attrs["href"])

    def handle_endtag(self, tag):
        if tag == self.skip:
            self.skip = None

    def handle_data(self, data):
        if not self.skip:
            self.words.append(data)


def fail(text):
    print("page-engine: " + text, file=sys.stderr)
    sys.exit(2)


def tidy(address):
    """Enough of the address standard for the checks."""
    u = urlsplit(address.strip().replace("\\", "/"))
    path = urlsplit(urljoin(f"http://{u.netloc}/", quote(u.path, safe="/%[]~'!$&()*+,;=:@"))).path
    return f"{u.scheme.lower()}://{u.netloc}{path}" + ("?" + quote(u.query, safe="/%[]~!$&()*+,;=:@?") if u.query else "")


def fetch(address):
    with tempfile.NamedTemporaryFile() as body:
        done = subprocess.run(["/usr/bin/curl", "-q", "-sSgL", "--compressed", "--max-time", "10", "--max-redirs", "10", "--max-filesize", "20000000", "--proto", "=http,https",
                               "--proto-redir", "=http,https", "-o", body.name, "-w", "%{http_code}\n%{url_effective}\n%{content_type}", "--", address], capture_output=True, text=True)
        if done.returncode:
            fail(f"{address}: {(done.stderr.strip().splitlines() or ['no answer'])[0]}")
        status, final, kind = done.stdout.split("\n")
        return body.read(), int(status), final, kind


def decode(data, kind, local):
    for mark, name in (b"\xef\xbb\xbf", "utf-8"), (b"\xff\xfe", "utf-16-le"), (b"\xfe\xff", "utf-16-be"):
        if data.startswith(mark):
            return data[len(mark):].decode(name, "replace")
    said = re.search(r"(?i)charset=\"?([\w-]+)", kind)
    meta = re.search(rb"(?i)<meta[^>]*charset=[\"']?([\w-]+)", data)
    for name in said and said[1], meta and meta[1].decode().lower().replace("utf-16", "utf-8"):
        name = (name or "").lower()
        try:
            return data.decode({"iso-8859-1": "cp1252"}.get(name, name), "replace")
        except LookupError:
            pass
    try:
        return data.decode("utf-8" if local else "cp1252")
    except UnicodeDecodeError:
        return data.decode("cp1252", "replace")


def load(name):
    """Bytes, type, base address and whether it is local."""
    if name == "-":
        return sys.stdin.buffer.read(), "text/html", "file://" + os.getcwd() + "/", True
    scheme = re.match(r"([A-Za-z][\w+.-]*)://", name)
    scheme = scheme and scheme[1].lower()
    if scheme in ("http", "https"):
        data, status, final, kind = fetch(tidy(name))
        if status >= 400:
            print(f"page-engine: the server says {status}", file=sys.stderr)
        return data, kind, final, False
    if scheme and scheme != "file":
        fail(f"{name}: cannot open {scheme} addresses")
    path = unquote(re.sub(r"[?#].*", "", re.sub(r"(?i)^file://(localhost)?", "", name))) if scheme else name
    if not scheme and not os.path.exists(path):
        path = path.split("#")[0]
        if re.match(r"[\w-]+(\.[\w-]+)+(/|$)", name) and not re.search(r"^[^/]*\.html?$", name):
            fail(f"{name}: no such file. Did you mean https://{name}?")
    try:
        with open(path, "rb") as f:
            data = f.read()
    except OSError as error:
        fail(f"{path}: {error.strerror}")
    kind = {"html": "text/html", "htm": "text/html", "txt": "text/plain", "pdf": "application/pdf", "png": "image/png"}.get(os.path.splitext(path)[1][1:].lower(), "")
    return data, kind, "file://" + quote(os.path.abspath(path)), True


def text(name):
    data, kind, base, local = load(name)
    plain = kind.split(";")[0].strip().lower()
    if not plain:
        plain = "text/html" if re.match(rb"(?i)\s*<(!doctype|html|head|body|title|p|div|!--)", data) else "text/plain"
    if plain not in ("text/html", "text/plain"):
        fail(f"{name}: cannot show {plain}")
    page = decode(data, kind, local)
    if plain == "text/plain":
        return print(page)
    reader = Reader()
    reader.feed(page)
    reader.close()
    for sheet in reader.sheets:
        address = urljoin(urljoin(base, reader.base or ""), sheet)
        if address.startswith("http") and fetch(address)[1] >= 400:
            print(f"page-engine: warning: no style sheet {address}", file=sys.stderr)
    print("".join(reader.words))


def serve():
    """Only trees of one element with text in it."""
    for line in sys.stdin:
        try:
            tag = re.fullmatch(r"<(\w)>(.*)", json.loads(line)["input"], re.S)
            print(json.dumps(f'| <html>\n|   <head>\n|   <body>\n|     <{tag[1]}>\n|       "{tag[2]}"'), flush=True)
        except (ValueError, KeyError):
            print('{"error": "cannot read this"}', flush=True)


def boxes(name, selector):
    sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))) + "/suite")
    import reference
    with reference.browser("chromium") as browser:
        tab = browser.new_context(java_script_enabled=False).new_page()
        tab.goto("file://" + os.path.abspath(name))
        found = tab.evaluate("""s => { try { return [...document.querySelectorAll(s)].map(e => { const r = e.getBoundingClientRect(); return {tag: e.localName, id: e.id,
            class: e.className, text: e.textContent.trim().slice(0, 80), box: e.checkVisibility() ? {x: r.x, y: r.y, width: r.width, height: r.height} : null}; }) } catch { return null } }""", selector)
    if found is None:
        fail(f"not a selector: {selector!r}")
    print("[" + ",\n ".join(map(json.dumps, found)) + "]")
    return 0 if found else 1


def main(args):
    usage = "page-engine [text] PAGE | boxes PAGE SELECTOR | serve ROOT   [--width N] [--height N]"
    if args in (["--help"], ["--version"]):
        return print(usage if args == ["--help"] else "page-engine 0.0")
    rest = []
    while args:
        a = args.pop(0)
        if a in ("--width", "--height"):
            value = args.pop(0) if args else ""
            if not re.fullmatch(r"[1-9]\d*", value):
                fail(f"{a} wants a number of pixels and not {value!r}")
        elif a.startswith("--"):
            fail(f"no option {a}")
        else:
            rest.append(a)
    if rest[:1] == ["serve"] and len(rest) == 2:
        return serve()
    if rest[:1] == ["boxes"] and len(rest) == 3:
        return boxes(*rest[1:])
    if rest[:1] == ["text"]:
        rest.pop(0)
    if len(rest) != 1 or rest[0] in ("serve", "boxes"):
        fail(usage)
    text(rest[0])


def naive(args):
    name = args[-1] if args else ""
    data = subprocess.run(["/usr/bin/curl", "-sL", name], capture_output=True).stdout if "://" in name else sys.stdin.buffer.read() if name == "-" else open(name, "rb").read()
    print(re.sub(r"<[^>]*>", " ", data.decode("utf-8", "replace")))


if __name__ == "__main__":
    naive(sys.argv[2:]) if sys.argv[1:2] == ["naive"] else sys.exit(main(sys.argv[1:]))
