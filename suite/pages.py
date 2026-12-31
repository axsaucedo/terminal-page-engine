"""Judge an engine on the saved real pages and our own reports, against Chromium when the check runs. Scripts are off, the window is 1000 by 800.

  pages.py [--engine ENGINE] [--data DIR] [--fails] [pages] [style] [text] [boxes]

pages   "NAME boxes": 95% of the boxes outside text are within 2 pixels, each against its neighbours. "NAME lines": 98% of the text blocks have
        the same number of lines. Our reports need 100% of both. These are the numbers of ADR-003.
style   "NAME PROPERTY": every computed value is right that differs from Chromium's with the page's own styles removed.
text    "NAME": the command "text" prints Chromium's innerText with the words that text adds by our rule (opening.py), line by line, with runs of spaces made one.
boxes   "NAME order", "NAME null", "NAME place": the command "boxes PAGE '*'" lists the same elements, the same of them without a box, and
        the boxes as "pages" wants them.

ENGINE is chromium, firefox or our program. It is asked:
  {"kind": "boxes", "page": "NAME/index.html", "width": 1000, "height": 800}   as in layout.py, and each object also has rectX and rectY (from the
      top left of the document, with fractions), drawn (false if the element has no box) and lines (how many lines the text directly in it has)
  {"kind": "style", "page": ..., "width": ..., "height": ...}   one object per element in document order: tag, and the names in STYLE, each with
      the text that getComputedStyle gives, such as "16px" or "rgb(0, 0, 0)"
  PROGRAM text FILE --width 1000 --height 800
  PROGRAM boxes FILE '*' --width 1000 --height 800
"""
import argparse, asyncio, collections, difflib, json, os, re

from engine import BROWSERS, DATA, DEFAULT, Program, in_browser, serve
from opening import WORDS

SIZE = 1000, 800
TIMEOUT = 60
OFF = 2  # pixels
BOXES, LINES, STYLES = 0.95, 0.98, 0.98
# Twenty properties whose computed value needs no layout.
STYLE = ("display position float clear visibility boxSizing overflowX whiteSpace color backgroundColor fontFamily fontSize fontWeight fontStyle "
         "lineHeight textAlign textTransform textDecorationLine listStyleType borderTopWidth").split()
NOT_TEXT = {"img", "svg", "video", "canvas", "iframe", "input", "button", "select", "textarea", "object", "embed"}
OLD = "align valign bgcolor background color face size width height border cellpadding cellspacing nowrap hspace vspace type start text link".split()

READ = """([props, old]) => {
  const all = [...document.querySelectorAll('*')], index = new Map(all.map((e, i) => [e, i])), range = document.createRange();
  const styles = () => all.map(e => { const c = getComputedStyle(e); return props.map(p => c[p]); });
  const boxes = all.map(e => {
    const c = getComputedStyle(e), b = e.getBoundingClientRect(), tops = new Set(), drawn = e.getClientRects().length > 0;
    const words = [...e.childNodes].filter(n => n.nodeType == 3 && n.data.trim());
    if (drawn) for (const n of words) { range.selectNodeContents(n); for (const r of range.getClientRects()) if (r.width) tops.add(Math.round(r.top)); }
    return {tag: e.localName, id: e.id, class: e.getAttribute('class') || '', parent: e.parentElement ? index.get(e.parentElement) : -1, drawn,
      rectX: b.x + scrollX, rectY: b.y + scrollY, rectWidth: b.width, rectHeight: b.height, display: c.display, position: c.position,
      lines: tops.size, words: words.length > 0};
  });
  const style = styles();
  for (const s of document.styleSheets) s.disabled = true;
  // A changed attribute on a link or a style element would load its sheet again.
  for (const e of all) if (!/^(link|style|input|button)$/.test(e.localName)) for (const a of ['style', ...old]) e.removeAttribute(a);
  return {boxes, style, bare: styles()};
}"""


# --- what a page looks like ---

async def look(browser, folder, pages, styles=("",)):
    """Everything the checks need of each page, from one load in a browser: {(page, extra style): what READ gives}."""
    base = serve(folder)

    async def visit(tab, job):
        page, css = job
        await tab.goto(base + page)
        if css:  # with scripts off, a page can only be broken on purpose after it is loaded
            await tab.evaluate("css => { const s = new CSSStyleSheet(); s.replaceSync(css); document.adoptedStyleSheets = [s]; }", css)
        # With scripts off Firefox never settles a promise, so this asks for the state of the fonts again and again.
        for _ in range(100):
            await tab.wait_for_timeout(300)
            if await tab.evaluate("document.fonts.status") == "loaded":
                break
        seen = await tab.evaluate(READ, [STYLE, OLD])
        # The words that text adds are put into the page, so that happens to a fresh one.
        await tab.reload()
        return {**seen, "text": await tab.evaluate(f"() => document.body ? ({WORDS})() : ''")}
    return (await in_browser(browser, [(p, c) for p in pages for c in styles], visit, size=SIZE, scripts=False))[0]


def listed(engine, folder, pages):
    """The boxes our program gives for each page, or None."""
    program = Program(engine, folder)
    out = {p: program.ask({"kind": "boxes", "page": p, "width": SIZE[0], "height": SIZE[1]}, TIMEOUT) for p in pages}
    program.stop()
    return out


# --- box by box against its neighbours, so that one error counts once ---

def in_text(b):
    """Inline boxes are parts of a line: a word more or less on the line moves them."""
    return b.get("display") == "inline" and b["tag"] not in NOT_TEXT


def outside_text(boxes):
    """The drawn boxes outside text. The inside of an svg is a picture and not layout."""
    keep, svg = [], set()
    for i, b in enumerate(boxes):
        if b["parent"] in svg or (b["parent"] >= 0 and boxes[b["parent"]]["tag"] == "svg"):
            svg.add(i)
        elif b["drawn"] and not in_text(b) and b["display"] != "contents":
            keep.append(i)
    return keep


def links(boxes, keep):
    """For each box its nearest kept ancestor, the box before it there, and its last child in the flow."""
    kept, up, before, last, seen = set(keep), {}, {}, {}, {}
    for i in keep:
        p = boxes[i]["parent"]
        while p >= 0 and p not in kept:
            p = boxes[p]["parent"]
        up[i] = p
        before[i] = seen.get(p)
        if boxes[i]["position"] not in ("absolute", "fixed"):
            seen[p] = i
            last[p] = i
    return up, before, last


def local(boxes, ref, up, before, last, i):
    """Two readings for each number: against the nearest edge (chosen in the reference), and against the parent's start.
    For the height: the whole height, and what is left below the last child."""
    r, b, rb = {}, boxes[i], ref[i]
    for at, size in ("rectX", "rectWidth"), ("rectY", "rectHeight"):
        edges = [(n, end) for n in (up[i], before[i]) if n is not None and n >= 0 for end in (0, 1)]
        if edges:
            n, end = min(edges, key=lambda e: abs(rb[at] - ref[e[0]][at] - e[1] * ref[e[0]][size]))
            r[at] = b[at] - boxes[n][at] - end * boxes[n][size], b[at] - (boxes[up[i]][at] if up[i] >= 0 else 0)
        else:
            r[at] = b[at], b[at]
    r["rectWidth"] = b["rectWidth"], b["rectWidth"]
    c = last.get(i)
    r["rectHeight"] = b["rectHeight"], b["rectHeight"] if c is None else b["rectY"] + b["rectHeight"] - boxes[c]["rectY"] - boxes[c]["rectHeight"]
    return r


SIDES = {"rectX": "x", "rectY": "y", "rectWidth": "width", "rectHeight": "height"}


def usable(boxes, tags):
    """A list from our program is only judged if it lists the right elements and gives every number that it must."""
    return isinstance(boxes, list) and len(boxes) == len(tags) and all(
        isinstance(b, dict) and b.get("tag") == t and (not b.get("drawn") or all(isinstance(b.get(k), (int, float)) for k in SIDES)) for b, t in zip(boxes, tags))


def differences(right, ours):
    """What is wrong with each box, as {number of the element: {side: pixels off, or "box": why}}, and how many boxes were judged."""
    keep = outside_text(right)
    both = [i for i in keep if ours[i].get("drawn")]
    up, before, last = links(right, both)
    wrong = {i: {"box": "missing"} for i in keep if not ours[i].get("drawn")}
    extra = [i for i, (r, o) in enumerate(zip(right, ours)) if o.get("drawn") and not r["drawn"] and "display" in o and not in_text(o)]
    wrong |= {i: {"box": "not in Chromium"} for i in extra}
    for i in both:
        p, q = local(right, right, up, before, last, i), local(ours, right, up, before, last, i)
        # A number is right when one of its two readings is right.
        off = {SIDES[k]: min((n - m for m, n in zip(p[k], q[k])), key=abs) for k in SIDES}
        off = {k: v for k, v in off.items() if abs(v) > OFF}
        if off:
            wrong[i] = off
    return wrong, len(keep) + len(extra)


def line_counts(right, ours):
    """The text blocks whose number of lines differs, and how many text blocks there are."""
    blocks = [i for i in outside_text(right) if right[i]["words"]]
    return [i for i in blocks if ours[i].get("lines") != right[i]["lines"] or not ours[i].get("drawn")], len(blocks)


# --- the four sets ---

def share(wrong, count):
    return 1 - wrong / count if count else 1.0


def text_lines(text):
    # Our program leaves control characters out, because a page must not drive the terminal.
    text = re.sub(r"[\x00-\x08\x0b-\x1f\x7f-\x9f]", "", text)
    lines = [re.sub(r"[ \t\xa0]+", " ", l).strip() for l in text.split("\n")]
    return [l for l in lines if l]


def judge_pages(name, right, boxes):
    if not usable(boxes, [b["tag"] for b in right["boxes"]]):
        return {f"{name} boxes": False, f"{name} lines": False}, "no boxes, or other elements than Chromium"
    wrong, count = differences(right["boxes"], boxes)
    lines, blocks = line_counts(right["boxes"], boxes)
    a, b = share(len(wrong), count), share(len(lines), blocks)
    ours = name.startswith("report-")
    return ({f"{name} boxes": a >= (1 if ours else BOXES), f"{name} lines": b >= (1 if ours else LINES)},
            f"boxes {a:.1%} of {count}, lines {b:.1%} of {blocks}")


def judge_style(name, right, style):
    asked, good = collections.Counter(), collections.Counter()
    fits = isinstance(style, list) and [s.get("tag") if isinstance(s, dict) else None for s in style] == [b["tag"] for b in right["boxes"]]
    for i, (values, bare) in enumerate(zip(right["style"], right["bare"])):
        for prop, value, plain in zip(STYLE, values, bare):
            if value != plain:
                asked[prop] += 1
                good[prop] += fits and style[i].get(prop) == value
    return {f"{name} {p}": good[p] == asked[p] for p in asked}, (sum(good.values()), sum(asked.values()))


def judge_text(name, right, text):
    want, got = text_lines(right["text"]), text_lines(text or "")
    same = sum(m.size for m in difflib.SequenceMatcher(None, want, got, autojunk=False).get_matching_blocks())
    return {name: text is not None and want == got}, f"{same} of {len(want)} lines, {len(got)} printed"


def judge_list(name, right, out):
    want = right["boxes"]
    try:
        got = json.loads(out)
        same = [(g["tag"], g.get("id") or "", g.get("class") or "") for g in got] == [(w["tag"], w["id"], w["class"]) for w in want]
        null = same and [g["box"] is None for g in got] == [not w["drawn"] for w in want]
        # The list has no display; Chromium's says which boxes are parts of a line.
        boxes = [{"tag": g["tag"], "drawn": bool(g["box"]), **({side: g["box"][short] for side, short in SIDES.items()} if g["box"] else {})} for g in got] if same else None
    except (TypeError, ValueError, KeyError, AttributeError):
        same = null = False
        boxes = None
    place, note = False, "no list, or other elements than Chromium"
    if boxes and usable(boxes, [w["tag"] for w in want]):
        wrong, count = differences(want, boxes)
        place, note = share(len(wrong), count) >= (1 if name.startswith("report-") else BOXES), f"boxes {share(len(wrong), count):.1%} of {count}"
    return {f"{name} order": same, f"{name} null": null, f"{name} place": place}, note


seen = {}


def names_in(data):
    return sorted(n for n in os.listdir(data) if os.path.isfile(os.path.join(data, n, "index.html")))


async def run(which, engine, data, css=""):
    """The verdicts of one set by id, and a line on each page."""
    data = str(data)
    names = names_in(data)
    pages = {n: n + "/index.html" for n in names}
    # Chromium's side is the same for all four sets, so it is read once. A browser that stands in for the engine loads the pages itself.
    if data not in seen:
        seen[data] = {page: got for (page, _), got in (await look("chromium", data, pages.values())).items()}
    if engine in BROWSERS and (data, engine, css) not in seen:
        seen[data, engine, css] = {page: got for (page, _), got in (await look(engine, data, pages.values(), [css])).items()}
    right, ours = seen[data], seen.get((data, engine, css))
    program = None if ours else Program(engine, data)
    results, notes, values = {}, [], [0, 0]
    for name, page in pages.items():
        if not right[page]:
            notes.append(f"{name}: Chromium did not open the page")
            continue
        o = ours and (ours[page] or {})
        if which == "pages":
            got, note = judge_pages(name, right[page], o["boxes"] if o else program and program.ask({"kind": "boxes", "page": page, "width": SIZE[0], "height": SIZE[1]}, TIMEOUT))
        elif which == "style":
            style = [dict(zip(["tag", *STYLE], [b["tag"], *s])) for b, s in zip(o["boxes"], o["style"])] if o else program and program.ask({"kind": "style", "page": page, "width": SIZE[0], "height": SIZE[1]}, TIMEOUT)
            got, n = judge_style(name, right[page], style)
            values = [values[0] + n[0], values[1] + n[1]]
            note = f"{n[0]} of {n[1]} values"
        else:
            command = ["text", os.path.join(data, page)] if which == "text" else ["boxes", os.path.join(data, page), "*"]
            if o and which == "text":
                out = o["text"]
            elif o:
                out = json.dumps([{"tag": b["tag"], "id": b["id"], "class": b["class"], "box": {s: b[k] for k, s in SIDES.items()} if b["drawn"] else None} for b in o["boxes"]])
            else:
                out = program and program.run(*command, "--width", str(SIZE[0]), "--height", str(SIZE[1]), timeout=TIMEOUT)
            got, note = (judge_text if which == "text" else judge_list)(name, right[page], out)
        results |= got
        notes.append(f"{name}: {note}")
    if which == "style":
        notes.append(f"all values: {values[0]} of {values[1]}, {values[0] / max(1, values[1]):.1%}, the goal is {STYLES:.0%}")
    if program:
        program.stop()
    return results, notes


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--data", default=DATA / "pages")
    ap.add_argument("--css", default="", help="extra style for a browser engine, to break pages on purpose")
    ap.add_argument("sets", nargs="*", default=[], help="pages, style, text, boxes (default: all)")
    o = ap.parse_args()
    for which in o.sets or ("pages", "style", "text", "boxes"):
        results, notes = asyncio.run(run(which, o.engine, o.data, o.css))
        print("\n".join("  " + n for n in notes))
        print(f"{which}: {sum(results.values())} of {len(results)}")
