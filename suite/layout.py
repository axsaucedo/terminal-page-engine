"""Judge an engine's boxes against the expected numbers in WPT layout tests.

  layout.py prepare --wpt DIR --list FILE [--list FILE] --out DIR
  layout.py run --engine ENGINE --out DIR [--css CSS] [--results FILE]

"prepare" splits each page in two: DIR/pages holds the pages without their answers, DIR/expected.json holds the answers.
"run" asks an engine for its boxes and judges them by the rules of WPT's resources/check-layout-th.js.
ENGINE is chromium, firefox, or a command. A command is started once, in DIR/pages, which is also the root for addresses
like /fonts/ahem.css. It reads one request per line, {"page": "css/x/y.html"}, and answers each with one line: a JSON list
with one object per element in document order. The keys are those that BOXES makes below. The viewport is 800 by 600.
"""
import argparse, asyncio, collections, functools, hashlib, http.server, json, os, re, shlex, sys, threading

VIEWPORT = {"width": 800, "height": 600}
TIMEOUT = 30  # seconds an engine gets for one page

# --- taking the answers out ---

PIECES = re.compile(r"""(?P<drop><!--.*?-->|<script\b.*?</script\s*>)|(?P<style><style\b[^>]*>)(?P<css>.*?)(?P<end></style\s*>)"""
                    r"""|(?P<title><title\b[^>]*>).*?(?=</title)|<(?P<tag>[a-zA-Z][^\s>/]*)(?P<attrs>(?:"[^"]*"|'[^']*'|[^'">])*)>""", re.S | re.I)
ATTR = re.compile(r"""[\s/]*([^\s=>/"']+)(?:\s*=\s*("[^"]*"|'[^']*'|[^\s>]+))?""")


def leaks(tag, name, attrs):
    """Attributes the engine must not see: the answers, the scripts, and prose about the test."""
    return (name.startswith(("data-", "on")) or (name == "title" and tag not in ("style", "link"))  # there it names a style sheet set
            or (tag == "meta" and name == "content" and "name" in attrs and attrs["name"].lower() != "viewport")
            or (tag == "link" and name == "href" and "stylesheet" not in attrs.get("rel", "").lower()))


def strip(text):
    def piece(m):
        if m["drop"]:
            return ""
        if m["style"]:
            return m["style"] + re.sub(r"/\*.*?\*/", " ", m["css"], flags=re.S) + m["end"]
        if m["title"]:
            return m["title"]
        found = list(ATTR.finditer(m["attrs"]))
        attrs = {a[1].lower(): (a[2] or "").strip("\"'") for a in found}
        gone = [a for a in found if leaks(m["tag"].lower(), a[1].lower(), attrs)]
        out = m["attrs"]
        for a in reversed(gone):
            out = out[:a.start()] + out[a.end():]
        return "<" + m["tag"] + out + ">"
    return PIECES.sub(piece, text)


# A real parser says which elements a page has and which ones its selectors pick. DOMParser runs no script and loads nothing.
PARSE = r"""([text, selectors]) => {
  const doc = new DOMParser().parseFromString(text, 'text/html');
  const all = [...doc.querySelectorAll('*')].filter(e => e.localName != 'script');
  const index = new Map(all.map((e, i) => [e, i]));
  const words = doc.createTreeWalker(doc, NodeFilter.SHOW_TEXT);
  let seen = '';
  while (words.nextNode()) if (!/^(script|style|title)$/.test(words.currentNode.parentNode.localName)) seen += words.currentNode.data;
  return {
    elements: all.map(e => [e.localName, Object.fromEntries([...e.attributes].map(a => [a.name, a.value]))]),
    seen: seen.replace(/\s+/g, ''),  // dropping a script can move the white space beside it; the boxes show if that matters
    tests: selectors.flatMap(s => [...doc.querySelectorAll(s)].map(e => ({
      selector: s, title: e.title || '',
      nodes: [e.parentNode, e, ...e.querySelectorAll('*')].filter(n => index.has(n)).map(n => index.get(n))})))};
}"""


def resources(wpt, page, text, out):
    """Copy the files a page names, so that the engine's folder never holds an original page."""
    for url in re.findall(r"""(?:src|href|data|poster)\s*=\s*["']?([^"'\s>]+)|url\(\s*["']?([^"')]+)|@import\s+["']([^"']+)""", text):
        url = next(filter(None, url)).split("#")[0].split("?")[0]
        if not url or ":" in url:
            continue
        path = os.path.normpath(url[1:] if url[0] == "/" else os.path.join(os.path.dirname(page), url))
        source, target = os.path.join(wpt, path), os.path.join(out, path)
        if path.startswith("..") or not os.path.isfile(source) or os.path.exists(target):
            continue
        data = open(source, "rb").read()
        if path.endswith((".html", ".css")):
            text2 = data.decode("utf-8")
            data = (strip(text2) if path.endswith(".html") else re.sub(r"/\*.*?\*/", " ", text2, flags=re.S)).encode()
        os.makedirs(os.path.dirname(target), exist_ok=True)
        open(target, "wb").write(data)
        if path.endswith((".html", ".css")):
            resources(wpt, path, data.decode(), out)


async def prepare(wpt, lists, out):
    from playwright.async_api import async_playwright
    pages, expected = os.path.join(out, "pages"), {}
    async with async_playwright() as p:
        browser = await p.chromium.launch()
        tab = await browser.new_page()
        for path in [line for name in lists for line in open(name).read().split()]:
            text = open(os.path.join(wpt, path), encoding="utf-8", newline="").read()
            selectors = [m[2] for m in re.finditer(r"""checkLayout\(\s*(["'])(.*?)\1""", text)]
            clean = strip(text)
            full, bare = await tab.evaluate(PARSE, [text, selectors]), await tab.evaluate(PARSE, [clean, []])
            kept = [[tag, {k: v for k, v in a.items() if not leaks(tag, k, a)}] for tag, a in full["elements"]]
            if kept != bare["elements"] or full["seen"] != bare["seen"]:
                sys.exit(f"stripping changes the page itself: {path}")
            name = os.path.join(os.path.dirname(path), hashlib.sha256(path.encode()).hexdigest()[:12] + ".html")
            os.makedirs(os.path.join(pages, os.path.dirname(path)), exist_ok=True)
            open(os.path.join(pages, name), "w", encoding="utf-8", newline="").write(clean)
            resources(wpt, path, clean, pages)
            expected[path] = {
                "page": name, "tags": [tag for tag, _ in full["elements"]], "tests": full["tests"],
                "data": {i: d for i, (_, a) in enumerate(full["elements"]) if (d := {k: v for k, v in a.items() if k.startswith("data-")})}}
        await browser.close()
    json.dump(expected, open(os.path.join(out, "expected.json"), "w"))
    print(len(expected), "files,", sum(len(e["tests"]) for e in expected.values()), "subtests")


# --- judging, by the rules of check-layout-th.js ---

def near(actual, wanted):
    try:
        return actual is not None and abs(actual - float(wanted)) < 1
    except ValueError:
        return False


def plus(a, b):
    return None if a is None or b is None else a + b


RULES = {
    "data-expected-width": lambda b, w: near(b["offsetWidth"], w),
    "data-expected-height": lambda b, w: near(b["offsetHeight"], w),
    "data-offset-x": lambda b, w: near(b["offsetLeft"], w),
    "data-offset-y": lambda b, w: near(b["offsetTop"], w),
    "data-expected-client-width": lambda b, w: near(b["clientWidth"], w),
    "data-expected-client-height": lambda b, w: near(b["clientHeight"], w),
    "data-expected-scroll-width": lambda b, w: near(b["scrollWidth"], w),
    "data-expected-scroll-height": lambda b, w: near(b["scrollHeight"], w),
    "data-expected-bounding-client-rect-width": lambda b, w: near(b["rectWidth"], w),
    "data-expected-bounding-client-rect-height": lambda b, w: near(b["rectHeight"], w),
    "data-total-x": lambda b, w: near(plus(b["clientLeft"], b["offsetLeft"]), w),
    "data-total-y": lambda b, w: near(plus(b["clientTop"], b["offsetTop"]), w),
    "data-expected-display": lambda b, w: b["display"] == w,
}
for box in "padding", "margin":
    for side in "top", "right", "bottom", "left":
        # The script compares text here, not numbers: "10px" without its unit must equal the attribute.
        RULES[f"data-expected-{box}-{side}"] = lambda b, w, key=box + side.title(): b[key][:-2] == w


def judge(want, boxes):
    """One verdict per subtest. No boxes, or a different list of elements, fails them all."""
    if not isinstance(boxes, list) or [b.get("tag") for b in boxes] != want["tags"]:
        return [False] * len(want["tests"])

    def holds(node):
        for name, value in want["data"].get(str(node), {}).items():
            if name not in RULES:
                if name != "data-anchor-polyfill" and not name.startswith("data-test"):
                    return False  # the script fails a page that misspells an attribute
            elif value and not RULES[name](boxes[node], value):
                return False
        return True
    return [all(map(holds, test["nodes"])) for test in want["tests"]]


# --- engines ---

BOXES = """() => [...document.querySelectorAll('*')].map(e => {
  const o = {tag: e.localName}, r = e.getBoundingClientRect(), s = getComputedStyle(e);
  for (const k of ['offsetLeft', 'offsetTop', 'offsetWidth', 'offsetHeight', 'clientLeft', 'clientTop', 'clientWidth',
                   'clientHeight', 'scrollWidth', 'scrollHeight']) o[k] = e[k] ?? null;
  o.rectWidth = r.width; o.rectHeight = r.height;
  for (const k of ['display', 'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft', 'marginTop', 'marginRight',
                   'marginBottom', 'marginLeft']) o[k] = s[k];
  return o;
})"""


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


class Server(http.server.ThreadingHTTPServer):
    request_queue_size = 128  # the default of 5 drops connections on a busy machine, and then a page lacks a script or a style


def serve(folder):
    server = Server(("127.0.0.1", 0), functools.partial(Quiet, directory=folder))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_address[1]}/"


async def in_browser(engine, jobs, visit, css=""):
    """Call visit(tab, job) for every job, two tabs at a time. The css is there before the page is."""
    from playwright.async_api import async_playwright
    results, queue = {}, list(jobs)[::-1]
    async with async_playwright() as p:
        browser = await getattr(p, engine).launch()

        async def worker():
            tab = await (await browser.new_context(viewport=VIEWPORT)).new_page()
            if css:
                await tab.add_init_script("{const s = new CSSStyleSheet(); s.replaceSync(%s); document.adoptedStyleSheets = [s];}" % json.dumps(css))
            while queue:
                job = queue.pop()
                try:
                    results[job] = await visit(tab, job)
                except Exception as error:
                    results[job] = None
                    print("no result:", str(error).splitlines()[0][:80], file=sys.stderr)
        await asyncio.gather(*[worker() for _ in range(2)])
        version = browser.version
        await browser.close()
    return results, version


async def boxes_from(engine, pages, names, css=""):
    if engine in ("chromium", "firefox"):
        base = serve(pages)

        async def visit(tab, name):
            await tab.goto(base + name, timeout=60000)
            await tab.evaluate("document.fonts.ready.then(() => 0)")
            return await tab.evaluate(BOXES)
        return (await in_browser(engine, names, visit, css))[0]
    # One process serves every page. After a crash, a timeout or a line that is not JSON it is started again.
    process, boxes = None, {}
    for name in names:
        try:
            if process is None:
                process = await asyncio.create_subprocess_exec(*shlex.split(engine), cwd=pages, limit=2 ** 28,
                                                               stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE)
            process.stdin.write(json.dumps({"page": name}).encode() + b"\n")
            boxes[name] = json.loads(await asyncio.wait_for(process.stdout.readline(), TIMEOUT))
        except (OSError, ValueError, asyncio.TimeoutError) as error:
            boxes[name] = None
            print("no result:", name, type(error).__name__, file=sys.stderr)
            await stop(process)
            process = None
    await stop(process)
    return boxes


async def stop(process):
    if process and process.returncode is None:
        process.kill()
    if process:
        await process.wait()


async def run(engine, out, css, results):
    expected = json.load(open(os.path.join(out, "expected.json")))
    boxes = await boxes_from(engine, os.path.join(out, "pages"), [e["page"] for e in expected.values()], css)
    verdicts = {path: judge(e, boxes[e["page"]]) for path, e in expected.items()}
    groups = collections.defaultdict(lambda: [0, 0])
    for path, v in verdicts.items():
        for group in path.split("/")[1], "total":
            groups[group][0] += sum(v)
            groups[group][1] += len(v)
    for group in sorted(groups, key=lambda g: (g == "total", g)):
        print(f"{group:16} {groups[group][0]:6} / {groups[group][1]}")
    if results:
        json.dump(verdicts, open(results, "w"))
    return verdicts


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="do", required=True)
    a = sub.add_parser("prepare")
    a.add_argument("--wpt", required=True)
    a.add_argument("--list", action="append", required=True)
    a.add_argument("--out", required=True)
    a = sub.add_parser("run")
    a.add_argument("--engine", required=True)
    a.add_argument("--out", required=True)
    a.add_argument("--css", default="", help="extra style for a browser engine, to break pages on purpose")
    a.add_argument("--results", help="write every verdict here as JSON")
    o = ap.parse_args()
    asyncio.run(prepare(o.wpt, o.list, o.out) if o.do == "prepare" else run(o.engine, o.out, o.css, o.results))
