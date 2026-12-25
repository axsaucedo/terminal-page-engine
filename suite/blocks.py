"""Blocks and the command boxes, against Chromium 159 run live, scripts off. That is the source of truth of every check but those named RULE.

  blocks.py [--pages DIR] [--engine PROGRAM] [--only WORD] [--cases N] [--keep DIR]

document  one written page of nested blocks, with and without a doctype: every number of every box
placed    a written page with a header that sticks, a badge on a card, a dialog in the middle and a list that scrolls, at two widths
real      the open real pages: the same elements in the same order, and the same of them without a box. What is inside an svg is drawn and not laid out
command   "boxes PAGE SELECTOR" as a person types it, exit codes and messages (RULE: ADR-002) and the boxes of the document
random    random trees of nested blocks with a fixed seed, every number of every box
moved     the same with positions, insets, overflow, alignment and transforms
deep      20,000 blocks beside and inside each other in under a second (RULE), and 1,400 levels
"""
import argparse, asyncio, collections, json, pathlib, random, re, subprocess, sys, tempfile, time

import pages
from engine import DATA, DEFAULT, HERE, Program, in_browser, serve

WRONG, COUNT = [], collections.Counter()
RULE, CHROMIUM = "our own rule", "Chromium run live"
NUMBERS = "offsetLeft offsetTop offsetWidth offsetHeight clientLeft clientTop clientWidth clientHeight scrollWidth scrollHeight rectX rectY rectWidth rectHeight".split()
SPACE = [side + end for side in ("padding", "margin") for end in ("Top", "Right", "Bottom", "Left")]
READ = """([numbers, space]) => [...document.querySelectorAll('*')].map(e => {
  const r = e.getBoundingClientRect(), s = getComputedStyle(e), o = {tag: e.localName, isShape: !!e.ownerSVGElement, drawn: e.getClientRects().length > 0,
    rectX: r.x + scrollX, rectY: r.y + scrollY, rectWidth: r.width, rectHeight: r.height};
  for (const k of numbers) if (!k.startsWith('rect')) o[k] = e[k] ?? 0;
  for (const k of space) o[k] = s[k];
  return o; })"""

DOCUMENT = """<!doctype html><title>Blocks</title><style>
 body { margin: 8px } section { margin: 1em 0; padding: 1px 10px; border: 1.5px solid } p { height: 40px } .narrow { width: 50%; margin: auto }
 .wide { width: 120%; height: 10px } .pull { margin-top: -15px; height: 20px } .side { writing-mode: vertical-rl; height: 90px } .side div { width: 30px; margin: 5px }
 .rtl { direction: rtl } .rtl div { width: 200px; height: 12px } .square { aspect-ratio: 1; width: 77px } .part { height: 33.3%; min-height: 5px } .none { display: none }
</style><body><header><h1 style="height: 30px"></h1><p></p></header>
<main><section id=one class="first one"><h2 style="height: 1em"></h2><p></p><div><div><p></p></div></div><p></p></section>
<section id=two><div class=narrow><p></p><div class=wide></div></div><div class=pull></div><div></div><div style="margin: 30px 0"></div></section>
<section class=side id=three><div></div><div></div><div class=square></div></section>
<section class=rtl><div></div><div style="margin: 0 10px"></div><div style="margin: 0 auto"></div></section>
<section style="height: 200px; box-sizing: border-box"><div class=part></div><div class=part style="max-height: 20px"></div><div class=none><p></p></div></section>
<section><a><b><div style="height: 10px; width: 50px"></div><div style="height: 12px"></div></b></a><div style="display: contents"><p></p></div></section>
<blockquote><ul style="list-style: none"><li><div style="height: 9px"></div></li><li style="height: 11px"></li></ul></blockquote></main><footer style="height: 7px"></footer></body>"""

PLACED = """<!doctype html><title>Placed</title><style>
 * { box-sizing: border-box } body { margin: 0; height: 2000px } header { position: sticky; top: 12px; height: 50px; padding: 5px 20px; margin-top: 4px }
 header i { display: block; position: absolute; right: 10px; top: 50%; width: 30px; height: 20px; transform: translateY(-50%) }
 main { max-width: 700px; margin: 0 auto; padding: 16px } .card { position: relative; width: 45%; height: 120px; margin: 20px 0; border: 1px solid }
 .badge { position: absolute; top: -8px; right: -8px; min-width: 20px; height: 20px; border-radius: 50% } .badge b { display: block; width: 26px; height: 5px }
 .card .cover { position: absolute; inset: 0 } .card .foot { position: absolute; left: 0; right: 0; bottom: 0; height: 25%; margin: 4px } .turned { rotate: 10deg; scale: 1.5 }
 .shade { position: fixed; inset: 0; overflow: auto } .dialog { position: fixed; inset: 0; margin: auto; width: min(80%, 400px); height: fit-content; padding: 20px }
 .old { position: absolute; left: 50%; top: 50%; transform: translate(-50%, -50%); width: 300px; height: 90px } .dialog p { height: 60px; margin: 10px 0 }
 .list { height: 150px; width: 260px; overflow: auto; border: 2px solid; padding: 6px } .list div { height: 40px; margin: 3px } .list .head { position: sticky; top: 0; margin: 0 }
 .list .wide { width: 400px } .menu { position: relative; width: 90px; height: 30px } .menu ul { position: absolute; top: 100%; margin: 0; padding: 4px; min-width: 100% }
 .menu li { width: 160px; height: 18px; display: block } .down { position: sticky; bottom: 10px; height: 30px } .middle { height: 100px; align-content: center }
</style><body><header><i></i></header><main>
<div class=card><div class=cover></div><div class=badge><b></b></div><div class=foot></div></div>
<div class="card turned" dir=rtl><div class=badge></div><div style="position: absolute; width: 20px; height: 20px"></div><div class=foot></div></div>
<div class=list><div class=head></div>${items}<div class=wide></div></div><div class=menu><ul><li></li><li></li></ul></div>
<div class=middle><div style="height: 20px; width: 50px; justify-self: center"></div></div><div class=old></div><div class=down></div></main>
<div class=shade><div style="height: 1200px; margin: 10px"></div></div><div class=dialog><p></p><p></p></div></body>""".replace("${items}", "<div></div>" * 8)


def check(truth, name, is_right, seen=""):
    COUNT[truth] += 1
    if not is_right:
        WRONG.append(name)
        print(f"wrong: {name} ({truth})\n  {str(seen)[:900]}")


def differences(right, ours):
    """Every number that is more than a hundredth of a pixel off."""
    if not isinstance(ours, list) or [b.get("tag") for b in ours] != [b["tag"] for b in right]:
        return ["other elements than Chromium, or no answer"]
    number = lambda v: float(v[:-2]) if isinstance(v, str) and re.fullmatch(r"-?[\d.]+(e[+-]?\d+)?px", v) else v
    same = lambda a, b: abs(a - b) < 0.02 if isinstance(a, (int, float)) and isinstance(b, (int, float)) else a == b
    return [f"element {i} <{r['tag']}> {k}: Chromium {r[k]}, ours {o.get(k)}" for i, (r, o) in enumerate(zip(right, ours))
            for k in ["drawn", *NUMBERS, *SPACE] if not same(number(r[k]), number(o.get(k)))]


def random_page(rng):
    pick = lambda *of: rng.choice(of)
    px = lambda low, high: f"{pick(rng.randint(low, high), rng.randint(low, high), round(rng.uniform(low, high), 2))}px"
    size = lambda: pick(px(0, 300), px(0, 300), f"{rng.randint(0, 130)}%", "auto", "min-content", "max-content", "fit-content", "stretch", f"calc({rng.randint(0, 90)}% + 7px)")

    def style(is_page=False):
        out = []
        for name, chance, value in (
            ("margin", .5, lambda: " ".join(pick(px(-20, 40), px(0, 40), "0", "auto", "5%") for _ in range(rng.randint(1, 4)))), ("padding", .25, lambda: " ".join(pick(px(0, 20), "0", "3%") for _ in range(rng.randint(1, 4)))),
            ("border", .2, lambda: f"{pick('1px', '2.7px', '0.4px', '8px')} solid"), ("border-top", .08, lambda: "3px solid"), ("width", .3, size), ("height", .4, size), ("min-width", .1, size), ("max-width", .1, size),
            ("min-height", .1, size), ("max-height", .1, size), ("box-sizing", .2, lambda: "border-box"), ("overflow", .1, lambda: pick("hidden", "auto", "clip")), ("display", .12, lambda: pick("flow-root", "contents", "none", "flow-root")),
            ("aspect-ratio", .1, lambda: pick("1", "2 / 1", "1 / 3", "auto 3 / 2")), ("direction", .08, lambda: pick("rtl", "ltr")), ("writing-mode", .08, lambda: pick("vertical-rl", "vertical-lr", "horizontal-tb", "sideways-lr")),
            ("contain", .04, lambda: pick("size", "layout", "inline-size")), ("text-align", .04, lambda: pick("-webkit-center", "-webkit-right"))):
            if rng.random() < chance:
                out.append(f"{name}: {value()}")
        # Two things are left out where Chromium does not agree with itself: percentages around lines that run across, and a body that has no box.
        if any(s.startswith("writing-mode") for s in out):
            out = [s for s in out if "%" not in s or not s.startswith(("margin", "padding"))]
        return "; ".join(s for s in out if not (is_page and s == "display: contents"))

    def tree(depth):
        inside = "".join(tree(depth - 1) for _ in range(rng.randint(0, 3) if depth else 0))
        return f'<div style="{style()}">{inside}</div>'
    head = pick("<!doctype html>", "<!doctype html>", "<!doctype html>", "")
    return f"{head}<html style='{style(True) if rng.random() < .15 else ''}'><body style='{style(True) if rng.random() < .3 else ''}'>{''.join(tree(4) for _ in range(3))}"


def moved_page(rng):
    pick = lambda *of: rng.choice(of)
    px = lambda low, high: f"{pick(rng.randint(low, high), rng.randint(low, high), round(rng.uniform(low, high), 2))}px"
    size = lambda: pick(px(0, 200), px(0, 200), px(0, 200), f"{rng.randint(0, 130)}%", "min-content", "fit-content", "stretch")
    place = lambda: pick("", "", "safe ", "unsafe ") + pick("start", "end", "center", "self-start", "self-end", "left", "right")
    # An absolute box without insets takes left for start and right for end in Chromium, also in rtl, where the open tests of css-align want the side.
    # So only boxes in the flow ask for a side here.
    in_place = lambda: re.sub("left|right", "center", place())
    inset = lambda: pick(px(-30, 60), px(-30, 60), f"{rng.randint(-20, 60)}%", "auto")

    def style(depth):
        out = []
        for name, chance, value in (
            ("position", .5, lambda: pick("absolute", "absolute", "relative", "relative", "fixed", "sticky")), ("inset", .12, lambda: pick("0", px(-10, 40))), *((side, .2, inset) for side in ("top", "right", "bottom", "left")),
            ("width", .45, size), ("height", .6, size), ("min-width", .06, size), ("max-width", .06, size), ("min-height", .06, size), ("max-height", .06, size), ("box-sizing", .1, lambda: "border-box"), ("aspect-ratio", .05, lambda: pick("1", "2 / 1")),
            ("margin", .35, lambda: " ".join(pick(px(-20, 30), px(0, 30), "0", "auto") for _ in range(rng.randint(1, 4)))), ("padding", .2, lambda: " ".join(px(0, 20) for _ in range(rng.randint(1, 4)))), ("border", .2, lambda: f"{pick('1px', '2.7px', '8px')} solid"),
            ("overflow", .2, lambda: pick("hidden", "auto", "scroll", "clip", "clip visible", "visible clip")), ("overflow-clip-margin", .04, lambda: pick("10px", "content-box 5px", "border-box")),
            ("justify-self", .15, place), ("justify-items", .06, in_place), ("align-self", .12, lambda: pick("start", "end", "center", "safe end", "unsafe center", "stretch")), ("align-content", .1, lambda: pick("center", "end", "safe end", "unsafe center", "space-around", "start")),
            ("transform", .1, lambda: pick("translate(10px, 20%)", "rotate(30deg)", "scale(1.5, .5)", "skewX(20deg)", "matrix(1, .2, .3, 1, 5, 6)", "rotateY(40deg)", "translate3d(5px, 10%, 30px) rotate(-90deg)", "perspective(300px) rotateX(30deg)")),
            ("translate", .04, lambda: pick("10px", "-50% 20px")), ("rotate", .03, lambda: pick("45deg", "x 60deg")), ("scale", .03, lambda: pick("2", ".5 1.5")), ("transform-origin", .05, lambda: pick("0 0", "right 10px", "100% 100%")), ("perspective", .03, lambda: "200px"),
            ("direction", .1, lambda: pick("rtl", "ltr")), ("writing-mode", .1, lambda: pick("vertical-rl", "vertical-lr", "horizontal-tb", "sideways-lr")), ("contain", .03, lambda: pick("size", "layout", "paint")), ("will-change", .02, lambda: pick("transform", "position")),
            ("display", .05, lambda: pick("inline-block", "flow-root") if depth else "block")):
            if rng.random() < chance:
                out.append(f"{name}: {value()}")
        # An inline-block that is not absolute stands in a line, which has its own checks.
        away = any(s in ("position: absolute", "position: fixed") for s in out)
        if away:
            out = [re.sub("left|right", "center", s) if s.startswith("justify-self") else s for s in out]
        return "; ".join(s for s in out if away or s != "display: inline-block")

    def tree(depth):
        inside = "".join(tree(depth - 1) for _ in range(rng.randint(0, 3) if depth else 0))
        return f'<div style="{style(depth)}">{inside}</div>'
    return f"<!doctype html><html style='{pick('', '', '', 'direction: rtl', 'writing-mode: vertical-rl')}'><body>{''.join(tree(3) for _ in range(2))}"


async def chromium(folder, names, size):
    base = serve(folder)

    async def visit(tab, name):
        answer = await tab.goto(base + name)
        return await tab.evaluate(READ, [NUMBERS, SPACE]) if answer.ok else None
    return (await in_browser("chromium", names, visit, size=size, scripts=False))[0]


def compare(o, folder, files, size=(1000, 800)):
    """Writes the pages, and asks both sides about each."""
    for name, text in files.items():
        (folder / f"{name.replace(' ', '-')}.html").write_text(text)
    names = {name: f"{name.replace(' ', '-')}.html" for name in files}
    right, program = asyncio.run(chromium(folder, names.values(), size)), Program(o.engine, folder)
    for name, page in names.items():
        ours = program.ask({"kind": "boxes", "page": page, "width": size[0], "height": size[1]}, 60)
        off = differences(right[page] or [], ours)
        check(CHROMIUM, name, right[page] and not off, f"{len(off)} numbers: " + "\n  ".join(off[:8]))
    program.stop()
    return right


def real(o):
    names, program = pages.names_in(o.pages), Program(o.engine, o.pages)
    right = asyncio.run(chromium(o.pages, [n + "/index.html" for n in names], (1000, 800)))
    for name in names:
        want = right[name + "/index.html"] or []
        ours = program.ask({"kind": "boxes", "page": name + "/index.html", "width": 1000, "height": 800}, 60) or []
        check(CHROMIUM, f"real {name}: the same elements in the same order", want and [b["tag"] for b in want] == [b.get("tag") for b in ours], f"{len(want)} and {len(ours)}")
        off = [(i, w["tag"], "a box" if w["drawn"] else "no box") for i, (w, b) in enumerate(zip(want, ours)) if not w["isShape"] and w["drawn"] != b.get("drawn")]
        check(CHROMIUM, f"real {name}: the same elements have no box", want and ours and not off, f"{len(off)}: Chromium has {off[:8]}")
    program.stop()


def command(o, folder, right):
    page = str(folder / "document.html")

    def run(*args, stdin=b""):
        done = subprocess.run([o.engine, *args], input=stdin, capture_output=True, timeout=60)
        return done.returncode, done.stdout.decode(), done.stderr.decode()

    def fails(name, *args, word=""):
        code, out, err = run(*args)
        check(RULE, name, code == 2 and not out and err.count("\n") == 1 and word in err, (code, out[:200], err))
    code, out, err = run("boxes", page, "*")
    got = json.loads(out) if code == 0 else []
    box = lambda b: {"x": b["rectX"], "y": b["rectY"], "width": b["rectWidth"], "height": b["rectHeight"]} if b["drawn"] else None
    near = lambda a, b: a == b or a and b and all(abs(a[k] - b[k]) < 0.02 for k in b)
    check(CHROMIUM, "command: the boxes of the document", len(got) == len(right) and all(g["tag"] == b["tag"] and near(g["box"], box(b)) for g, b in zip(got, right)), err)
    code, out, _ = run("boxes", page, ".side div, #two, #three, #one, section#two")
    lines, got = out.splitlines(), json.loads(out)
    check(RULE, "command: a list of selectors gives each match once, in document order", code == 0 and [g["id"] for g in got] == ["one", "two", "three", "", "", ""] and got[0]["class"] == "first one", out)
    check(RULE, "command: one object on each line", len(lines) == len(got) + 2 and lines[0] == "[" and lines[-1] == "]" and json.loads(lines[1].rstrip(",")) == got[0], out)
    check(RULE, "command: the keys", all(list(g) == ["tag", "id", "class", "text", "box"] for g in got), got[0])
    check(RULE, "command: no box is null", run("boxes", page, ".none")[:2] == (0, '[\n{"tag": "div", "id": "", "class": "none", "text": "", "box": null}\n]\n'), run("boxes", page, ".none"))
    check(RULE, "command: nothing matches", run("boxes", page, "table") == (1, "[]\n", ""), run("boxes", page, "table"))
    text = "  one\n<b>two</b>  " + "x" * 100
    check(RULE, "command: the text", json.loads(run("boxes", "-", "div", stdin=f"<div>{text}</div>".encode())[1])[0]["text"] == "one two " + "x" * 72)
    wide, narrow = (json.loads(run("boxes", *args)[1])[0]["box"]["width"] for args in ((page, "main"), ("--width", "500", page, "--height=9", "main")))
    check(RULE, "command: --width, before and after the page", (wide, narrow) == (984, 484), (wide, narrow))
    for selector, word in ("", "empty"), ("h1,,h2", "h1,,h2"), ("div:nope", ":nope"), ("p >", "p >"), ("p[", "p["), ("p::before", "::before"):
        fails(f"command: the selector {selector!r}", "boxes", page, selector, word=word)
    fails("command: no selector", "boxes", page, word="usage")
    fails("command: a missing page", "boxes", page + "x", "p", word="document.htmlx")
    fails("command: a selector too many", "boxes", page, "p", "div", word="div")


def deep(o, folder):
    many = "<!doctype html><style>div{margin:1px;padding:1px}</style>" + ("<div>" * 20 + "<div></div>" * 180 + "</div>" * 20) * 100
    (folder / "many.html").write_text(many)
    (folder / "deep.html").write_text("<!doctype html>" + "<a><div style='width: fit-content; margin: 1px'>" * 700)
    times = []
    for _ in range(3):  # the best of three, because the machine is shared
        start = time.time()
        code = subprocess.run([o.engine, "boxes", folder / "many.html", "body"], capture_output=True).returncode
        times.append(time.time() - start)
    check(RULE, "deep: 20,000 blocks in under a second", code == 0 and min(times) < 1, times)
    code = subprocess.run([o.engine, "boxes", folder / "deep.html", "body"], capture_output=True, timeout=60).returncode
    check(RULE, "deep: 1,400 levels", code == 0, code)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pages", type=pathlib.Path, default=DATA / "pages")
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--only", default="")
    ap.add_argument("--cases", type=int, default=300, help="how many random pages")
    ap.add_argument("--keep", type=pathlib.Path, help="write the pages here and keep them")
    o = ap.parse_args()
    wants = lambda kind: o.only in ("", kind)
    (HERE / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = o.keep.resolve() if o.keep else pathlib.Path(folder).resolve()
        folder.mkdir(exist_ok=True)
        files = {"document": DOCUMENT, "document without a doctype": DOCUMENT.replace("<!doctype html>", "")} if wants("document") or wants("command") else {}
        right = compare(o, folder, files) if files else {}
        if wants("command"):
            command(o, folder, right["document.html"])
        if wants("real"):
            real(o)
        if wants("random"):
            compare(o, folder, {f"random {seed}": random_page(random.Random(seed)) for seed in range(o.cases)})
        if wants("placed"):
            for width in 1000, 420:
                compare(o, folder, {f"placed at {width}": PLACED}, (width, 700))
        if wants("moved"):
            compare(o, folder, {f"moved {seed}": moved_page(random.Random(seed)) for seed in range(o.cases)})
        if wants("deep"):
            deep(o, folder)
    print("\n".join(f"{n:,} checks by {truth}" for truth, n in COUNT.items()))
    print(f"{len(WRONG)} wrong" if WRONG else "blocks are Chromium's")
    return bool(WRONG)


if __name__ == "__main__":
    sys.exit(main())
