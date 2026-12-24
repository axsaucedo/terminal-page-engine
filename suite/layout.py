"""Judge an engine's boxes against the expected numbers in WPT layout tests.

  layout.py prepare --wpt DIR --list FILE [--list FILE] --out DIR
  layout.py run --engine ENGINE --out DIR [--css CSS] [--results FILE]
  layout.py changed --engine ENGINE --out DIR

"prepare" splits each page in two: DIR/pages holds the pages without their answers, DIR/expected.json holds the answers.
"run" asks an engine for its boxes and judges them by the rules of WPT's resources/check-layout-th.js.
"changed" asks again with every page renamed and restyled, and Chromium says live what is right. Boxes that were looked up and not computed fail there.
ENGINE is chromium, firefox, or our program, which is started once as "ENGINE serve DIR/pages". DIR/pages is also the root for addresses like
/fonts/ahem.css. A request is {"kind": "boxes", "page": "css/x/y.html", "width": 800, "height": 600}. The answer is a JSON list with one object
per element in document order. The keys are those that BOXES makes below; pages.py names four more, which are not looked at here.
"""
import argparse, asyncio, collections, hashlib, json, os, random, re, shutil, sys, tempfile

import look
from engine import BROWSERS, HERE, Program, Quiet, Server, in_browser, serve  # cheat.py takes some of these from here

SIZE = 800, 600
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


def bare(path, text):
    return strip(text) if path.endswith(".html") else re.sub(r"/\*.*?\*/", " ", text, flags=re.S)


def resources(wpt, page, text, out, change=bare):
    """Copy the files a page names, each page and style sheet changed, so that the engine's folder never holds an original page."""
    for url in re.findall(r"""(?:src|href|data|poster)\s*=\s*["']?([^"'\s>]+)|url\(\s*["']?([^"')]+)|@import\s+["']([^"']+)""", text):
        url = next(filter(None, url)).split("#")[0].split("?")[0]
        if not url or ":" in url:
            continue
        path = os.path.normpath(url[1:] if url[0] == "/" else os.path.join(os.path.dirname(page), url))
        source, target = os.path.join(wpt, path), os.path.join(out, path)
        if path.startswith("..") or not os.path.isfile(source) or os.path.exists(target):
            continue
        data = open(source, "rb").read()
        if path.endswith((".html", ".xht", ".xhtml", ".css")):
            data = change(path, data.decode("utf-8", "surrogateescape")).encode("utf-8", "surrogateescape")
        os.makedirs(os.path.dirname(target), exist_ok=True)
        open(target, "wb").write(data)
        if path.endswith((".html", ".xht", ".xhtml", ".css")):
            resources(wpt, path, data.decode("utf-8", "surrogateescape"), out, change)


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
    except (TypeError, ValueError):
        return False


def plus(a, b):
    return None if a is None or b is None else a + b


# Where each answer comes from in an engine's list of keys.
NUMBERS = {
    "data-expected-width": "offsetWidth", "data-expected-height": "offsetHeight", "data-offset-x": "offsetLeft", "data-offset-y": "offsetTop",
    "data-expected-client-width": "clientWidth", "data-expected-client-height": "clientHeight",
    "data-expected-scroll-width": "scrollWidth", "data-expected-scroll-height": "scrollHeight",
    "data-expected-bounding-client-rect-width": "rectWidth", "data-expected-bounding-client-rect-height": "rectHeight",
}
VALUES = {name: lambda b, key=key: b[key] for name, key in NUMBERS.items()}
VALUES["data-total-x"] = lambda b: plus(b["clientLeft"], b["offsetLeft"])
VALUES["data-total-y"] = lambda b: plus(b["clientTop"], b["offsetTop"])
VALUES["data-expected-display"] = lambda b: b["display"]
for box in "padding", "margin":
    for side in "top", "right", "bottom", "left":
        # The script compares text here, not numbers: "10px" without its unit must equal the attribute.
        VALUES[f"data-expected-{box}-{side}"] = lambda b, key=box + side.title(): b[key][:-2]


def right(name, box, wanted):
    try:
        actual = VALUES[name](box)
    except (KeyError, TypeError):
        return False  # an engine may leave out what it does not know yet
    return near(actual, wanted) if name in NUMBERS or name.startswith("data-total") else actual == wanted


def tags(boxes):
    return [b.get("tag") if isinstance(b, dict) else None for b in boxes] if isinstance(boxes, list) else None


def judge(want, boxes):
    """One verdict per subtest. No boxes, or a different list of elements, fails them all."""
    if tags(boxes) != want["tags"]:
        return [False] * len(want["tests"])

    def holds(node):
        for name, value in want["data"].get(str(node), {}).items():
            if name not in VALUES:
                if name != "data-anchor-polyfill" and not name.startswith("data-test"):
                    return False  # the script fails a page that misspells an attribute
            elif value and not right(name, boxes[node], value):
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


async def boxes_from(engine, pages, names, css=""):
    if engine in BROWSERS:
        base = serve(pages)

        async def visit(tab, name):
            await tab.goto(base + name)
            await tab.evaluate("document.fonts.ready.then(() => 0)")
            return await tab.evaluate(BOXES)
        return (await in_browser(engine, names, visit, css))[0]
    program = Program(engine, pages)
    boxes = {name: program.ask({"kind": "boxes", "page": name, "width": SIZE[0], "height": SIZE[1]}, TIMEOUT) for name in names}
    program.stop()
    return boxes


async def run(engine, out, css="", results=None):
    expected = json.load(open(os.path.join(out, "expected.json")))
    boxes = await boxes_from(engine, os.path.join(out, "pages"), [e["page"] for e in expected.values()], css)
    verdicts = {path: judge(e, boxes[e["page"]]) for path, e in expected.items()}
    groups = collections.defaultdict(lambda: [0, 0])
    for path, v in verdicts.items():
        for group in path.split("/")[1], "total":
            groups[group][0] += sum(v)
            groups[group][1] += len(v)
    print(look.table("layout", [(g, f"{groups[g][0]} / {groups[g][1]}") for g in sorted(groups, key=lambda g: (g == "total", g))]))
    if results:
        json.dump(verdicts, open(results, "w"))
    return verdicts


LEAST = 0.8  # of its share on the untouched pages an engine must keep


async def changed(engine, out):
    """Ask about pages that no table can hold: a new name, a new order, and a border on every box, one width for each page, all drawn by lot.
    A box is an element that carries answers. It counts if Chromium says that the border changed one of them."""
    expected = json.load(open(os.path.join(out, "expected.json")))
    lot = random.SystemRandom()
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        pages, names = os.path.join(folder, "pages"), {}
        shutil.copytree(os.path.join(out, "pages"), pages)
        for path, want in expected.items():
            name = names[path] = f"{os.path.dirname(path)}/{lot.getrandbits(48):012x}.html"
            os.rename(os.path.join(pages, want["page"]), os.path.join(pages, name))
            with open(os.path.join(pages, name), "a", encoding="utf-8") as f:
                f.write("<style>body *{border:%dpx solid!important}</style>" % lot.randint(3, 9))
        order = lot.sample(sorted(names.values()), len(names))
        truth, after = await boxes_from("chromium", pages, order), await boxes_from(engine, pages, order)
    before = await boxes_from(engine, os.path.join(out, "pages"), [e["page"] for e in expected.values()])
    count = kept = still = 0
    for path, want in expected.items():
        real, old, new = truth[names[path]], before[want["page"]], after[names[path]]
        if tags(real) != want["tags"] + ["style"]:
            continue
        for node, answers in want["data"].items():
            node = int(node)
            answers = {k: v for k, v in answers.items() if v and k in VALUES}
            now = {k: VALUES[k](real[node]) for k in answers}
            if not any(v is not None and not right(k, real[node], answers[k]) for k, v in now.items()):
                continue
            count += 1
            kept += tags(old) == want["tags"] and all(right(k, old[node], v) for k, v in answers.items())
            still += tags(new) == tags(real) and all(v is None or right(k, new[node], v) for k, v in now.items())
    print(f"{count} boxes change. {kept / count:.1%} are right on the untouched pages, {still / count:.1%} on the changed ones")
    # Below one box in twenty the share says nothing: many answers are 0, and a border makes them something else.
    drop = kept >= count / 20 and still < LEAST * kept
    if drop:
        print("a large drop: the engine does not work the boxes out")
    return not drop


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
    a = sub.add_parser("changed")
    a.add_argument("--engine", required=True)
    a.add_argument("--out", required=True)
    o = ap.parse_args()
    if o.do == "changed":
        sys.exit(not asyncio.run(changed(o.engine, o.out)))
    asyncio.run(prepare(o.wpt, o.list, o.out) if o.do == "prepare" else run(o.engine, o.out, o.css, o.results))
