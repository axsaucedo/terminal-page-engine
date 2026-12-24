"""Save a page with its style sheets, pictures and fonts, so that it opens offline, and print a line about it.

  fetch.py ADDRESS FOLDER

A page is other people's content: FOLDER belongs in ./tmp and is never committed.
"""
import datetime, hashlib, html, mimetypes, pathlib, re, subprocess, sys
from urllib.parse import urldefrag, urljoin

AGENT = "Mozilla/5.0 (compatible; page-saver/1.0)"


def get(url):
    r = subprocess.run(["/usr/bin/curl", "-q", "-sSL", "--proto", "=http,https", "--proto-redir", "=http,https", "--compressed", "--fail", "--connect-timeout", "20", "--max-time", "90", "--retry", "2", "-A", AGENT,
                        "-w", "%{stderr}%{url_effective}\t%{content_type}", "--", url], capture_output=True)
    if r.returncode:
        raise OSError(r.stderr.decode()[:200])
    final, kind = r.stderr.decode().split("\t")
    return r.stdout, final, kind.split(";")[0].strip()


class Page:
    def __init__(self, folder):
        self.folder, self.saved, self.missing = folder, {}, 0

    def asset(self, url, base, css=False):
        """Fetch one file and return its name in the page's folder."""
        url = html.unescape(url.strip())
        if not url or url.startswith(("data:", "#", "about:")):
            return url
        url, fragment = urldefrag(urljoin(base, url))
        if url not in self.saved:
            self.saved[url] = "missing"  # also ends an import loop
            try:
                body, final, kind = get(url)
                ext = ".css" if css else mimetypes.guess_extension(kind) or pathlib.Path(url.split("?")[0]).suffix
                name = hashlib.sha256(url.encode()).hexdigest()[:12] + ext
                if css:
                    body = self.css(body.decode("utf-8", "replace"), final).encode()
                (self.folder / name).write_bytes(body)
                self.saved[url] = name
            except OSError as e:
                self.missing += 1
                print("missing", url, e, file=sys.stderr)
        return self.saved[url] + ("#" + fragment if fragment else "")

    def css(self, text, base):
        text = re.sub(r"""@import\s+(?:url\(\s*)?["']?([^"')\s;]+)["']?\s*\)?""",
                      lambda m: '@import "%s"' % self.asset(m[1], base, css=True), text)
        return re.sub(r"""url\(\s*("[^"]*"|'[^']*'|[^)"']*)\s*\)""",
                      lambda m: 'url("%s")' % self.asset(m[1].strip("\"' "), base), text)

    def tag(self, m, base):
        tag, name = m[0], m[1].lower()
        value = r"""\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"""
        sheet = name == "link" and re.search(r"\brel" + value, tag, re.I)
        sheet = bool(sheet) and "stylesheet" in sheet[1].lower()
        if name == "link" and not sheet:
            return tag
        # The hash and origin no longer fit the rewritten file.
        tag = re.sub(r"\s(integrity|crossorigin)(" + value + ")?", "", tag, flags=re.I)

        def one(a):
            old = a[2].strip("\"'")
            if a[1].lower() == "srcset":
                parts = [p.split() for p in re.split(r",\s+", old) if p.strip()]
                new = ", ".join(" ".join([self.asset(p[0], base), *p[1:]]) for p in parts)
            else:
                new = self.asset(old, base, css=sheet)
            return ' %s="%s"' % (a[1], new)
        return re.sub(r"\s(href|src|srcset|poster|data)" + value, one, tag, flags=re.I)

    def html(self, text, base):
        found = re.search(r"""<base\b[^>]*href\s*=\s*["']?([^"'\s>]+)[^>]*>""", text, re.I)
        if found:
            base = urljoin(base, found[1])
            text = text.replace(found[0], "")
        text = re.sub(r"<(link|img|source|video|iframe|embed|object|input)\b(?:\"[^\"]*\"|'[^']*'|[^>\"'])*>",
                      lambda m: self.tag(m, base), text, flags=re.I)
        text = re.sub(r"(<style\b[^>]*>)(.*?)(</style>)", lambda m: m[1] + self.css(m[2], base) + m[3], text, flags=re.I | re.S)
        return re.sub(r'(\sstyle=")([^"]*url\([^"]*)(")',
                      lambda m: m[1] + self.css(html.unescape(m[2]), base).replace('"', "&quot;") + m[3], text)


def save(url, folder):
    """The folder then holds served.html as it came and index.html with its addresses changed. Raises OSError if the page itself does not come."""
    body, final, _ = get(url)
    folder = pathlib.Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "served.html").write_bytes(body)
    page = Page(folder)
    # Bytes outside UTF-8 survive as they are; only addresses change.
    text = page.html(body.decode("utf-8", "surrogateescape"), final)
    (folder / "index.html").write_bytes(text.encode("utf-8", "surrogateescape"))
    return url, datetime.date.today(), hashlib.sha256(body).hexdigest(), len(body), len(page.saved), page.missing


if __name__ == "__main__":
    print("address", "date", "sha256_as_served", "bytes", "files", "missing", sep="\t")
    print(*save(sys.argv[1], sys.argv[2]), sep="\t")
