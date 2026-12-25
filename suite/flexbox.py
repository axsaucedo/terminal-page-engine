"""Flexboxes, against Chromium 159 run live, scripts off. That is the source of truth of every check but those named RULE.

  flexbox.py [--engine PROGRAM] [--only WORD] [--cases N] [--first SEED] [--keep DIR]

app, shop and tools   written pages as people make them, each at three widths: every number of every box
random                random flexboxes nested in blocks and in each other with a fixed seed
deep                  40 flexboxes inside each other in many orders of row and column, each page in under half a second (RULE)
"""
import argparse, pathlib, random, subprocess, sys, tempfile, time

from blocks import COUNT, RULE, WRONG, check, compare
from engine import DEFAULT, HERE

# No text: the lines have their own checks.
RESET = "<!doctype html><style>* { box-sizing: border-box; margin: 0 } b, i, img, a, span { display: block; min-width: 0 }"

PAGES = {
    "app": RESET + """ body { min-height: 100vh; display: flex; flex-direction: column }
 header { display: flex; align-items: center; gap: 12px; padding: 0 20px; height: 56px; border-bottom: 1px solid } .logo { width: 90px; height: 24px } nav { display: flex; gap: 8px; flex: 1 } nav a { width: 60px; height: 20px }
 .user { width: 32px; height: 32px; margin-left: auto; flex: none } .main { flex: 1; display: flex } aside { flex: 0 0 220px; padding: 16px; border-right: 1px solid } aside a { height: 28px; margin-bottom: 4px }
 article { flex: 1; min-width: 0; padding: 24px } .stat { display: flex; justify-content: space-between; align-items: baseline } .stat i { flex: 0 1 30%; height: 80px; border: 1px solid } .stat i:nth-child(2) { height: 100px; align-self: center }
 .wide { width: 900px; height: 40px } .side { display: flex; flex-direction: column; height: 100% } .side .last { margin-top: auto; height: 30px } footer { height: 48px; flex-shrink: 0; display: flex; justify-content: flex-end; align-items: stretch } footer a { width: 70px; border: 1px solid }
 .shade { position: fixed; inset: 0; display: flex; align-items: center; justify-content: center } .dialog { width: 420px; max-width: 90%; max-height: 80vh; display: flex; flex-direction: column; border: 1px solid }
 .dialog .head { height: 40px; flex: none } .dialog .body { overflow: auto; flex: 1 1 auto } .dialog .body b { height: 900px } .dialog .foot { display: flex; flex-direction: row-reverse; gap: 8px; padding: 12px } .foot i { width: 80px; height: 30px }
</style><header><b class=logo></b><nav><a></a><a></a><a></a></nav><i class=user></i></header>
<div class=main><aside><div class=side><a></a><a></a><a></a><b class=last></b></div></aside><article><div class=stat><i></i><i></i><i></i></div><div class=wide></div></article></div>
<footer><a></a><a></a></footer><div class=shade><div class=dialog><b class=head></b><div class=body><b></b></div><div class=foot><i></i><i></i></div></div></div>""",
    "shop": RESET + """ body { padding: 10px } .cards { display: flex; flex-wrap: wrap; gap: 16px; margin: 0 -4px } .card { flex: 1 1 240px; max-width: 400px; display: flex; flex-direction: column; border: 1px solid; padding: 12px }
 .card .picture { height: 120px; align-self: stretch } .card .words { flex: 1; min-height: 40px } .card .foot { margin-top: auto; display: flex; justify-content: space-between; align-items: center; padding-top: 8px } .foot b { width: 50px; height: 18px } .foot i { width: 90px; height: 32px }
 .tall .words { height: 150px } .tags { display: flex; flex-flow: row wrap; gap: 4px 6px; justify-content: center } .tags i { height: 20px; width: 73px } .tags i:nth-child(3n) { width: 111px } .big { flex-basis: 100%; max-width: none; flex-direction: row; order: -1 }
 .big .picture { flex: 0 0 40%; aspect-ratio: 16 / 9; height: auto; align-self: flex-start } .columns { display: flex; flex-flow: column wrap; height: 200px; align-content: space-around; margin-top: 20px } .columns b { width: 80px; height: 70px; margin: 5px }
</style><div class=cards><div class=card><b class=picture></b><b class=words></b><div class=foot><b></b><i></i></div></div><div class="card tall"><b class=picture></b><b class=words></b><div class=foot><b></b><i></i></div></div>
<div class=card><b class=picture></b><div class=tags><i></i><i></i><i></i><i></i><i></i><i></i></div><div class=foot><b></b></div></div><div class=card><b class=picture></b><div class=foot><i></i></div></div><div class="card big"><b class=picture></b><b class=words></b></div></div>
<div class=tags><i></i><i></i><i></i><i></i><i></i><i></i><i></i><i></i><i></i><i></i></div><div class=columns><b></b><b></b><b></b><b></b><b></b></div>""",
    "tools": RESET + """ .bar { display: flex; align-items: center; padding: 4px; border: 1px solid; height: 44px } .bar > * { height: 28px; flex: none } .bar .button { width: 28px; border: 1px solid } .bar .line { width: 1px; height: auto; align-self: stretch; margin: 0 6px }
 .bar .search { flex: 1 1 200px; min-width: 60px; position: relative } .search i { position: absolute; right: 4px; top: 50%; width: 12px; height: 12px; translate: 0 -50% } .bar .space { flex: 1 } .group { display: flex } .group .button { margin-left: -1px }
 .media { display: flex; gap: 10px; padding: 10px } .media > i { flex: none; width: 48px; height: 48px } .media > div { flex: 1; min-width: 0 } .media .line2 { height: 14px; margin-top: 6px; max-width: 300px } .rtl { direction: rtl } .down { writing-mode: vertical-rl; height: 180px; align-items: flex-start }
 .tabs { display: flex; overflow: auto; width: 300px } .tabs b { flex: 0 0 90px; height: 30px; border: 1px solid } .chat { display: flex; flex-direction: column-reverse; height: 150px; overflow: auto; border: 1px solid } .chat b { flex: none; height: 40px; margin: 4px } .chat b:nth-child(2n) { align-self: flex-end; width: 60% }
 .badge { display: flex; position: relative; width: 100px; height: 50px; justify-content: flex-end; align-items: center } .badge i { position: absolute; width: 20px; height: 20px } .form { display: flex; flex-wrap: wrap; align-items: flex-end } .form b { flex: 1 0 45%; height: 40px; margin: 5px } .form i { width: 100%; height: 20px }
</style>""" + "".join(f"""<div class="{kind}"><div class=bar><b class=button></b><b class=button></b><b class=line></b><div class=group><b class=button></b><b class=button></b></div><div class=search><i></i></div><b class=space></b><b class=button></b></div>
<div class=media><i></i><div><b class=line2></b><b class=line2></b></div></div><div class=tabs><b></b><b></b><b></b><b></b><b></b></div><div class=chat><b></b><b></b><b></b><b></b><b></b></div><div class=badge><i></i></div><div class=form><b></b><b></b><b></b><i></i></div></div>""" for kind in ("", "rtl"))
    + """<div class="media down"><i></i><div><b class=line2></b></div><i></i></div>""",
}


def random_page(rng):
    pick = lambda *of: rng.choice(of)
    px = lambda low, high: f"{pick(rng.randint(low, high), rng.randint(low, high), round(rng.uniform(low, high), 2))}px"
    size = lambda: pick(px(0, 200), px(0, 200), px(0, 200), f"{rng.randint(0, 120)}%", "min-content", "max-content", "fit-content", "stretch")
    safe = lambda: pick("", "", "", "safe ", "unsafe ")
    share = lambda: pick("space-between", "space-around", "space-evenly", "stretch", "normal", safe() + pick("start", "end", "center", "flex-start", "flex-end"))
    own = lambda: pick("stretch", "stretch", "normal", "baseline", "last baseline", safe() + pick("start", "end", "center", "flex-start", "flex-end", "self-start", "self-end"))

    def style(is_item, is_flex):
        rows = [("width", .35, size), ("height", .45, size), ("min-width", .1, size), ("max-width", .1, size), ("min-height", .1, size), ("max-height", .1, size), ("box-sizing", .15, lambda: "border-box"),
                ("padding", .15, lambda: " ".join(px(0, 15) for _ in range(rng.randint(1, 4)))), ("border", .15, lambda: f"{pick('1px', '2.7px', '6px')} solid"), ("overflow", .08, lambda: pick("hidden", "auto", "clip")),
                ("direction", .08, lambda: pick("rtl", "ltr")), ("writing-mode", .08, lambda: pick("vertical-rl", "vertical-lr", "horizontal-tb", "sideways-lr"))]
        if is_flex:
            rows += [("display", 1, lambda: "flex"), ("flex-direction", .6, lambda: pick("row", "column", "column", "row-reverse", "column-reverse")), ("flex-wrap", .4, lambda: pick("wrap", "wrap", "wrap-reverse")),
                     ("justify-content", .3, lambda: pick(share(), share(), "left", "right")), ("align-items", .35, own), ("align-content", .25, share), ("gap", .2, lambda: pick(px(0, 20), f"{px(0, 20)} {px(0, 20)}", "5%"))]
        if is_item:
            rows += [("flex", .3, lambda: pick("1", "2", "none", "auto", "0 1 50px", "1 0 30%", ".3 1 0px", "1 2 content")), ("flex-grow", .12, lambda: pick("1", ".4", "3")), ("flex-shrink", .12, lambda: pick("0", "3", ".5")), ("flex-basis", .12, lambda: pick(size(), size(), "content")),
                     ("align-self", .2, own), ("order", .06, lambda: pick("-1", "1")), ("margin", .25, lambda: " ".join(pick(px(-10, 20), px(0, 20), "0", "auto") for _ in range(rng.randint(1, 4)))), ("aspect-ratio", .07, lambda: pick("1", "2 / 1", "1 / 3")),
                     ("position", .1, lambda: pick("absolute", "absolute", "relative")), ("inset", .02, lambda: "5px"), ("visibility", .02, lambda: "collapse")]
        else:
            rows += [("margin", .2, lambda: px(-5, 20))]
        return "; ".join(f"{name}: {value()}" for name, chance, value in rows if rng.random() < chance)

    def tree(depth, is_item):
        is_flex = depth > 0 and rng.random() < .75
        inside = "".join(tree(depth - 1, is_flex) for _ in range(rng.randint(1 if is_flex else 0, 4) if depth else 0))
        return f'<div style="{style(is_item, is_flex)}">{inside}</div>'
    return f"<!doctype html><html style='{pick('', '', '', '', 'direction: rtl', 'writing-mode: vertical-rl')}'><body>{''.join(tree(3, False) for _ in range(2))}"


def deep_page(directions, item=""):
    start = "".join(f'<div style="display: flex; flex-direction: {way}; padding: 1px; {item}">' for way in directions)
    return "<!doctype html>" + start + '<div style="width: 30px; height: 20px"></div>' + "</div>" * len(directions)


def deep(o, folder):
    rng, two = random.Random(40), ("row", "column")
    orders = {"rows": ["row"] * 40, "columns": ["column"] * 40, "in turn": two * 20, "in pairs": ("row", "row", "column", "column") * 10, **{f"by lot {n}": [rng.choice(two) for _ in range(40)] for n in range(4)}}
    items = {"plain": "", "growing": "flex: 1", "wrapping": "flex-wrap: wrap", "with heights": "height: 100%; min-height: 10px"}
    files = {f"deep {order} {item}": deep_page(orders[order], items[item]) for order in orders for item in items}
    compare(o, folder, files)
    for name in files:
        times = []
        for _ in range(3):  # the best of three, because the machine is shared
            start = time.time()
            code = subprocess.run([o.engine, "boxes", folder / f"{name.replace(' ', '-')}.html", "body"], capture_output=True, timeout=60).returncode
            times.append(time.time() - start)
            if times[-1] < .5:
                break
        check(RULE, f"{name}: in under half a second", code == 0 and min(times) < .5, times)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--only", default="")
    ap.add_argument("--cases", type=int, default=300, help="how many random pages")
    ap.add_argument("--first", type=int, default=0, help="the first seed")
    ap.add_argument("--keep", type=pathlib.Path, help="write the pages here and keep them")
    o = ap.parse_args()
    wants = lambda kind: o.only in ("", kind)
    (HERE / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = o.keep.resolve() if o.keep else pathlib.Path(folder).resolve()
        folder.mkdir(exist_ok=True)
        written = {name: text for name, text in PAGES.items() if wants(name)}
        for width in (1000, 700, 360) if written else ():
            compare(o, folder, {f"{name} at {width}": text for name, text in written.items()}, (width, 700))
        if wants("random"):
            compare(o, folder, {f"random {seed}": random_page(random.Random(seed)) for seed in range(o.first, o.first + o.cases)})
        if wants("deep"):
            deep(o, folder)
    print("\n".join(f"{n:,} checks by {truth}" for truth, n in COUNT.items()))
    print(f"{len(WRONG)} wrong" if WRONG else "flexboxes are Chromium's")
    return bool(WRONG)


if __name__ == "__main__":
    sys.exit(main())
