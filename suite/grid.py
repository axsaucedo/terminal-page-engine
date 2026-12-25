"""Grids, against Chromium 159 run live, scripts off. That is the source of truth of every check but those named RULE.

  grid.py [--engine PROGRAM] [--only WORD] [--cases N] [--first SEED] [--keep DIR]

page, cards, board and form   written pages as people make them, each at three widths: every number of every box
cases                         short pages, each about one thing the specification says
random                        random grids nested in blocks, flexboxes and each other with a fixed seed
deep                          20 grids inside each other, and 10 grids and 10 flexboxes in turn, each page in under a second and within the work limit (RULE)
many                          2,000 items in one grid in under half a second (RULE)
"""
import argparse, pathlib, random, subprocess, sys, tempfile, time

from blocks import COUNT, RULE, WRONG, check, compare
from engine import DEFAULT, HERE

# No text: the lines have their own checks.
RESET = "<!doctype html><style>* { box-sizing: border-box; margin: 0 } b, i, img, a, span { display: block; min-width: 0 }"

PAGES = {
    "page": RESET + """ body { min-height: 100vh; display: grid; grid-template: "head head head" 60px "side main toc" 1fr "foot foot foot" auto / 240px minmax(0, 1fr) 200px; gap: 0 24px }
 header { grid-area: head; border-bottom: 1px solid; display: grid; grid-template-columns: auto 1fr auto; align-items: center; column-gap: 16px; padding: 0 20px } header .logo { width: 90px; height: 24px } header .search { width: 100%; max-width: 400px; height: 32px; justify-self: center } header .user { width: 32px; height: 32px }
 aside { grid-area: side; padding: 16px; border-right: 1px solid } aside a { height: 28px; margin-bottom: 4px } main { grid-area: main; padding: 24px 0 } main .wide { width: 900px; height: 40px } main .text { height: 300px; margin-bottom: 1em } .toc { grid-area: toc; align-self: start; position: sticky; top: 10px; height: 150px }
 footer { grid-area: foot; display: grid; grid-template-columns: repeat(3, 1fr); padding: 20px; gap: 10px } footer b { height: 50px } @media (max-width: 800px) { body { grid-template: "head" 60px "main" "side" "foot" / 100% } .toc { display: none } footer { grid-template-columns: 1fr } }
</style><header><b class=logo></b><b class=search></b><b class=user></b></header><aside><a></a><a></a><a></a></aside><main><div class=text></div><div class=wide></div><div class=text></div></main><nav class=toc></nav><footer><b></b><b></b><b></b></footer>""",
    "cards": RESET + """ body { padding: 12px } .fill, .fit { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 16px; margin-bottom: 20px } .fit { grid-template-columns: repeat(auto-fit, minmax(min(100%, 220px), 1fr)) }
 .card { display: grid; grid-template-rows: auto 1fr auto; border: 1px solid; padding: 12px } .card .picture { aspect-ratio: 16 / 9 } .card .words { min-height: 40px } .tall .words { height: 150px } .card .foot { display: flex; justify-content: space-between; align-items: center; padding-top: 8px } .foot b { width: 50px; height: 18px } .foot i { width: 90px; height: 32px }
 .big { grid-column: 1 / -1; grid-template: "a b" / 2fr 3fr } .two { grid-row: span 2 } .dense { display: grid; grid-auto-flow: dense; grid-template-columns: repeat(auto-fill, 90px); grid-auto-rows: 60px; gap: 6px; justify-content: center } .dense b:nth-child(3n) { grid-column: span 2 } .dense b:nth-child(5n) { grid-row: span 2 } .dense b:nth-child(7n) { grid-area: span 2 / span 3 }
</style><div class=fill><div class=card><b class=picture></b><b class=words></b><div class=foot><b></b><i></i></div></div><div class="card tall"><b class=picture></b><b class=words></b><div class=foot><b></b><i></i></div></div><div class="card two"><b class=picture></b><b class=words></b><div class=foot><i></i></div></div>
<div class=card><b class=picture></b><b class=words></b></div><div class="card big"><b class=picture></b><b class=words></b></div></div><div class=fit><div class=card><b class=words></b></div><div class=card><b class=picture></b></div></div><div class=dense>""" + "<b></b>" * 23 + "</div>",
    "board": RESET + """ body { padding: 16px } .board { display: grid; grid-template-columns: repeat(12, 1fr); grid-auto-rows: minmax(80px, auto); gap: 12px } .panel { border: 1px solid; padding: 10px; position: relative } .c3 { grid-column: span 3 } .c4 { grid-column: span 4 } .c5 { grid-column: span 5 } .c8 { grid-column: span 8 } .c12 { grid-column: 1 / -1 } .r2 { grid-row: span 2 }
 .number { height: 36px; width: 60% } .chart { height: 100%; min-height: 160px } .menu { position: absolute; top: 6px; right: 6px; width: 16px; height: 16px } .list { display: grid; grid-template-columns: max-content auto min-content; gap: 4px 8px; align-items: baseline } .list b { width: 70px; height: 18px } .list b:nth-child(3n) { width: 40px; height: 24px }
 .bars { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; align-items: end; height: 120px; column-gap: 2% } .bars i { height: 30% } .bars i:nth-child(2n) { height: 75% } @media (max-width: 800px) { .c3 { grid-column: span 6 } .c4, .c5, .c8 { grid-column: 1 / -1 } }
</style><div class=board><div class="panel c3"><b class=number></b><i class=menu></i></div><div class="panel c3"><b class=number></b></div><div class="panel c3"><b class=number></b></div><div class="panel c3"><b class=number></b></div><div class="panel c8 r2"><b class=chart></b><i class=menu></i></div><div class="panel c4"><div class=list><b></b><b></b><b></b><b></b><b></b><b></b></div></div>
<div class="panel c4"><div class=bars><i></i><i></i><i></i><i></i><i></i></div></div><div class="panel c5"></div><div class="panel c12"><b class=number></b></div></div>""",
    "form": RESET + """ body { padding: 16px } form { display: grid; grid-template-columns: [labels] auto [fields] minmax(0, 420px) [end]; gap: 10px 14px; align-items: center } .label { grid-column: labels; height: 18px; width: 80px; justify-self: end } .label.long { width: 130px } .label.top { align-self: start; margin-top: 6px } .field { grid-column: fields; height: 32px } .field.area { height: 96px } .field.short { width: 50% }
 .hint { grid-column: fields; height: 14px } .buttons { grid-column: fields / end; display: flex; gap: 8px; justify-content: flex-end } .buttons b { width: 90px; height: 32px } .wide { grid-column: 1 / -1; height: 1px } .choice { grid-column: fields; display: inline-grid; grid-template-columns: repeat(2, max-content); gap: 6px } .choice b { width: 60px; height: 20px } .rtl { direction: rtl; margin-top: 20px }
 @media (max-width: 500px) { form { grid-template-columns: [labels fields] 1fr [end] } .label { justify-self: start } }
</style>""" + "".join(f"""<form class="{kind}"><b class=label></b><b class=field></b><b class="label long"></b><b class="field short"></b><i class=hint></i><b class=wide></b><b class="label top"></b><b class="field area"></b><b class=label></b><div class=choice><b></b><b></b><b></b></div><div class=buttons><b></b><b></b></div></form>""" for kind in ("", "rtl")),
}


def grid(style, items, more=""):
    """One grid, and the style of each item. A bar in an item's style starts the content."""
    return f'<div style="display: grid; {style}">' + "".join('<div style="{}">{}</div>'.format(*(item.split("|") + [""])[:2]) for item in items) + f"</div>{more}"


BOX = "width: 40px; height: 20px"
CASES = {
    "tracks of all kinds": grid("width: 500px; grid-template-columns: 50px 10% auto 1fr min-content max-content minmax(20px, 60px) fit-content(30px)", [BOX] * 9),
    "thirds": grid("width: 100px; grid-template-columns: repeat(3, 1fr)", ["height: 5px"] * 3) + grid("width: 100.5px; grid-template-columns: 1fr 2fr 4fr; gap: 1.3px", ["height: 5px"] * 6) + grid("width: 200px; grid-template-columns: repeat(7, auto)", ["height: 5px"] * 7),
    "parts of a fr": grid("width: 200px; grid-template-columns: .2fr .3fr", ["height: 5px"] * 2) + grid("width: 200px; grid-template-columns: .5fr 1fr 0fr", ["height: 5px"] * 2 + [BOX]),
    "fr of no known width": grid("width: max-content; grid-template-columns: 1fr 2fr", [BOX, "width: 100px; height: 5px"]) + grid("width: min-content; grid-template-columns: 1fr 2fr", [BOX, BOX]),
    "fr rows": grid("height: 200px; grid-template-rows: 1fr 3fr auto", [BOX] * 3) + grid("grid-template-rows: 1fr 3fr", [BOX] * 2) + grid("min-height: 120px; grid-template-rows: 1fr 1fr", [BOX] * 2) + grid("max-height: 50px; grid-template-rows: 1fr 3fr", [BOX] * 2),
    "repeat to fill": grid("width: 330px; gap: 10px; grid-template-columns: repeat(auto-fill, 60px) 20px", [BOX] * 3) + grid("width: 330px; gap: 10px; grid-template-columns: repeat(auto-fit, 60px 30px); justify-content: end", [BOX] * 3) + grid("min-height: 100px; grid-template-rows: repeat(auto-fill, 30px)", ["grid-row: -1"]),
    "repeat of no known width": grid("width: fit-content; min-width: 200px; grid-template-columns: repeat(auto-fill, 60px)", [BOX] * 5) + grid("display: inline-grid; max-width: 250px; grid-template-columns: repeat(auto-fill, 60px)", [BOX] * 2),
    "named lines": grid("grid-template-columns: [a] 20px [b c] 30px [a] 40px [d]; width: 300px", ["grid-column: a 2; height: 5px", "grid-column: c / d; height: 6px", "grid-column: a / span a; height: 7px", "grid-column: a 5; height: 8px", "grid-column: span b / d; height: 9px", "grid-column: -2 b; height: 9px"]),
    "areas": grid("grid-template-areas: 'a a .' 'b c c'; grid-template-columns: 30px 40px; grid-auto-columns: 50px; width: 300px", ["grid-area: c; height: 10px", "grid-area: a; height: 11px", "grid-column: b-start / c-end; height: 12px", "grid-area: b; height: 13px", "grid-column: a-end; height: 5px"]),
    "tracks before the first": grid("grid-template-columns: 50px 50px; grid-auto-columns: 10px 20px 30px; width: 400px", ["grid-column: -5; height: 5px", "height: 5px", "grid-column: 5; height: 5px", "grid-row: -4; height: 6px"]),
    "sparse and dense": "".join(grid(f"grid-auto-flow: {flow}; grid-template: repeat(3, 20px) / repeat(3, 40px)", ["grid-column: 2", "grid-column: span 2", "", "grid-row: 2", "grid-column: 1", "", "grid-area: span 2 / span 2", ""]) for flow in ("row", "column", "row dense", "column dense")),
    "order": grid("grid-template-columns: 50px 50px", ["order: 2; height: 5px", "height: 6px", "order: -1; height: 7px"]),
    "large line numbers": grid("grid-template-columns: 50px", ["grid-column: 99999999999; " + BOX, "grid-column: span 5000; height: 5px", "grid-row: 20000; " + BOX]),
    "an item over tracks by content": grid("width: 400px; justify-content: start; grid-template-columns: min-content auto max-content", ["grid-column: 1 / 4; width: 200px; height: 5px", BOX, "", "width: 10px; height: 5px"]) + grid("width: 400px; justify-content: start; grid-template-columns: minmax(auto, 30px) fit-content(50px) auto 1fr", ["grid-column: 1 / 4; width: 300px; height: 5px", "grid-column: 2 / 5; width: 350px; height: 5px"]),
    "the least size of an item": grid("width: 100px; grid-template-columns: 1fr 1fr", ["|<div style='width: 80px; height: 5px'></div>", ""]) + grid("width: 100px; grid-template-columns: 1fr 1fr", ["min-width: 0|<div style='width: 80px; height: 5px'></div>", ""]) + grid("width: 100px; grid-template-columns: 1fr 1fr", ["overflow: hidden|<div style='width: 80px; height: 5px'></div>", ""]) + grid("width: 100px; grid-template-columns: minmax(auto, 30px) 1fr", ["|<div style='width: 80px; height: 5px'></div>", ""]),
    "limits, borders and percentages": grid("width: 300px; grid-template: 100px 50% / 1fr 1fr; height: 300px", ["width: 50%; height: 50%; padding: 5%", "max-width: 60px; min-height: 120px", "box-sizing: border-box; border: 3px solid; margin: 10%; height: 100%", "min-width: 200px; max-height: 20px"]),
    "auto margins": grid("width: 300px; grid-template: 100px 30px / 1fr 1fr", [BOX + "; margin: auto", BOX + "; margin-left: auto", BOX + "; margin: auto 0; height: 60px", BOX + "; margin: 10px auto auto 5px"]),
    "ratios": grid("width: 300px; grid-template-columns: 1fr 1fr auto; grid-auto-rows: 80px", ["aspect-ratio: 1", "aspect-ratio: 2; justify-self: start", "aspect-ratio: 1; align-self: stretch; justify-self: stretch", "aspect-ratio: 1; height: 30px", "aspect-ratio: 1 / 2; width: 50px", "aspect-ratio: 1; align-self: stretch"]) + grid("width: 200px; grid-template-columns: auto auto; justify-content: start", ["aspect-ratio: 1; height: 50px", "aspect-ratio: 3; min-height: 20px"]),
    "pictures": "<style>canvas { display: block }</style>" + "".join(f'<div style="display: grid; width: 300px; grid-template: 80px / 1fr 1fr; {style}"><canvas width=40 height=20></canvas><canvas width=40 height=20 style="width: 100%"></canvas></div>' for style in ("", "align-items: stretch", "justify-items: stretch", "place-items: stretch", "place-items: center end")),
    "content": "".join(grid(f"width: 200px; height: 90px; grid-template: 20px 20px 20px / 30px 30px 30px; gap: 5px; place-content: {word}", [BOX, "grid-column: span 2", "grid-area: span 2 / span 2"]) for word in ("start", "center", "end", "space-between", "space-around", "space-evenly", "stretch", "left", "right", "flex-end")).replace("place-content: left", "justify-content: left").replace("place-content: right", "justify-content: right"),
    "content that does not fit": "".join(grid(f"width: 80px; height: 40px; margin: 40px; overflow: {flow}; grid-template: 30px 30px / 60px 60px; place-content: {word}", [""] * 4) for word in ("center", "safe center", "end", "space-around", "unsafe end") for flow in ("visible", "auto")),
    "items": "".join(grid(f"width: 200px; grid-template: 40px 10px / 60px 20px; place-items: {word}", [BOX] * 4) for word in ("start", "center", "end", "stretch", "self-end", "safe center", "unsafe end", "baseline", "last baseline")),
    "baselines": grid("grid-template-columns: repeat(3, 60px); align-items: baseline; padding: 1px", ["padding-top: 10px|<div style='display: flex'><b style='height: 20px; display: block; width: 5px'></b></div>", BOX, "padding-bottom: 30px; border: 1px solid|<div style='display: grid'><b style='height: 9px'></b></div>", "align-self: last baseline; " + BOX, "height: 50px; margin-top: 7px", "align-self: last baseline; height: 30px; margin-bottom: 4px"]),
    "its own baseline": "".join(f'<div style="display: flex; align-items: {word}"><b style="width: 9px; height: 40px"></b>' + grid(style, items) + "</div>" for word in ("baseline", "last baseline") for style, items in (("grid-template-columns: 50px 50px", [BOX, "height: 30px", "grid-column: 2; height: 12px"]), ("grid-template: 5px 20px / 50px 50px", ["grid-row: 2; height: 11px", "grid-row: 2; align-self: baseline; padding-top: 3px; height: 4px"]), ("height: 50px", []))),
    "absolute children": grid("position: relative; width: 300px; height: 120px; padding: 10px; border: 2px solid; grid-template: 30px 40px / 50px [x] 60px [y] 70px; gap: 5px; place-content: center", ["position: absolute; inset: 0; grid-area: 1 / 2", "position: absolute; grid-area: 2 / x / auto / y; width: 10px; height: 10px", "position: absolute; inset: 0; grid-column: 9 / 10", "position: absolute; inset: 0; grid-column: 2; grid-row: 1 / -1; margin: 5px", "position: absolute; width: 10px; height: 10px; place-self: end", "position: absolute; width: 50%; height: 50%; grid-column: 2 / 4", "position: absolute; inset: 0; grid-column: span 2", "position: absolute; inset: 0; grid-column: auto / 3; grid-row: 2 / auto"]),
    "absolute children held elsewhere": '<div style="position: relative; padding: 5px">' + grid("width: 200px; height: 100px; padding: 3px; grid-template: 20px / 30px 40px; place-items: center end", ["position: absolute; width: 10px; height: 10px; grid-column: 2", "position: absolute; width: 10px; height: 10px; place-self: start"]) + "</div>",
    "relative items": grid("width: 200px; grid-template: 50px / 1fr 1fr", [BOX + "; position: relative; left: 10%; top: 50%", BOX + "; position: relative; right: 5px"]),
    "words are items": '<div style="display: grid; width: 200px; font: 20px/1 Courier; grid-template-columns: auto auto">one <span>two</span> three <b style="float: left; clear: both">four</b><br>five <div style="display: contents">six<i>seven</i></div></div>',
    "directions": "".join(grid(f"width: 200px; height: 100px; grid-template: 20px 30px / 40px 50px 1fr; gap: 3px; justify-items: start; {style}", [BOX, "width: 10px", "height: 10px", "direction: ltr; justify-self: self-end; width: 9px", "justify-self: right; width: 5px"]) for style in ("direction: rtl", "writing-mode: vertical-rl", "writing-mode: vertical-lr; direction: rtl", "writing-mode: sideways-lr", "direction: rtl; justify-content: center")),
    "items that run across": grid("width: 300px; grid-template-columns: auto 1fr; justify-content: start", ["writing-mode: vertical-rl; font: 20px/1 Courier|some words that break", "height: 20px", "writing-mode: vertical-lr|<div style='width: 20px; height: 50%'></div>", "writing-mode: vertical-rl; width: 30px"]) + grid("width: 300px; grid-template: 60px 80px / auto auto", ["writing-mode: vertical-rl; font: 20px/1 Courier|some words that break", "writing-mode: vertical-rl; padding: 10%"]),
    "in a flexbox": '<div style="display: flex; width: 400px">' + grid("grid-template-columns: 1fr 1fr", [BOX, "width: 70px; height: 5px"]) + grid("flex: 1; grid-template-columns: 1fr 1fr", [BOX, BOX]) + '</div><div style="display: flex; flex-direction: column; height: 200px">' + grid("flex: 1; grid-template-rows: 1fr 1fr", [BOX, "height: 50%"]) + "</div>",
    "in a table": "<table><tr><td>" + grid("grid-template-columns: 1fr 30%", [BOX, "width: 70px; height: 5px"]) + "<td>" + grid("grid-template-columns: repeat(auto-fill, 50px)", [BOX, BOX]) + "</table>",
    "percentages of its own size": '<div style="float: left">' + grid("grid-template-columns: 50% 50%; column-gap: 10%", [BOX, "width: 70px; height: 5px"]) + "</div>" + grid("grid-template-rows: 50% 25%; row-gap: 10%", [BOX, "height: 70px"]) + '<div style="width: min-content">' + grid("grid-template-columns: 20% auto; padding: 5%", [BOX, BOX]) + "</div>",
    "rows that see the height": grid("height: 200px; grid-template-rows: auto auto", ["|<div style='height: 50%; width: 10px'></div>", "height: 50%"]) + grid("grid-template-rows: auto", ["|<div style='height: 50%; width: 10px'></div>", "height: 60px", "height: 50%"]),
    "scrolls": "".join(grid(f"overflow: auto; width: 100px; height: 60px; padding: 7px; {style}", items) for style, items in (("grid-template: 80px / 150px", []), ("grid-template: 80px / 150px", [BOX]), ("grid-template: 80px / 150px; direction: rtl", [""]), ("grid-template: 20px / 50px", ["margin: 0 0 90px 120px; " + BOX]), ("align-content: end; grid-template: 80px / 150px", [""]))),
    "limits of the grid": grid("max-width: 100px; width: max-content; grid-template-columns: 1fr 1fr", ["width: 90px; height: 5px", BOX]) + grid("min-width: 300px; width: min-content; grid-template-columns: auto 1fr", [BOX, BOX]) + grid("max-height: 60px; grid-auto-rows: auto", ["height: 30px"] * 3) + grid("min-height: 100px; align-content: center", [BOX] * 2),
    "ratio of the grid": grid("width: 200px; aspect-ratio: 2; grid-template: 1fr 1fr / 1fr 1fr", [""] * 4) + grid("height: 100px; aspect-ratio: 2; grid-template: 1fr 1fr / 1fr 1fr", [""] * 4),
}


def random_page(rng):
    pick = lambda *of: rng.choice(of)
    px = lambda low, high: f"{pick(rng.randint(low, high), rng.randint(low, high), round(rng.uniform(low, high), 2))}px"
    size = lambda: pick(px(0, 150), px(0, 150), px(0, 150), f"{rng.randint(0, 120)}%", "min-content", "max-content", "fit-content", "stretch")
    safe = lambda: pick("", "", "", "safe ", "unsafe ")
    share = lambda: pick("space-between", "space-around", "space-evenly", "stretch", "normal", safe() + pick("start", "end", "center"))
    own = lambda: pick("stretch", "stretch", "normal", "baseline", "last baseline", safe() + pick("start", "end", "center", "self-start", "self-end"))
    least = lambda: pick(px(0, 80), px(0, 80), "auto", "min-content", "max-content", f"{rng.randint(5, 60)}%")
    track = lambda: pick(px(0, 100), px(0, 100), "auto", "auto", "1fr", "1fr", f"{rng.randint(1, 30) / 10}fr", "min-content", "max-content", f"{rng.randint(5, 60)}%", f"minmax({least()}, {pick(least(), '1fr', '2fr')})", f"fit-content({px(10, 100)})")
    line = lambda: pick("auto", "auto", str(rng.randint(1, 4)), str(rng.randint(1, 4)), str(rng.randint(-4, -1)), "span 2", "span 2", "span 3", "a", "b")
    place = lambda: pick(line(), f"{line()} / {line()}")

    def tracks():
        out = [track() for _ in range(rng.randint(1, 3))]
        if rng.random() < .3:
            out.insert(rng.randint(0, len(out)), pick("[a]", "[b]", "[a b]"))
        if rng.random() < .15:
            return f"repeat({pick('auto-fill', 'auto-fit')}, {pick(px(20, 90), f'minmax({px(20, 90)}, 1fr)')})"
        return " ".join(out)

    def style(is_item, kind):
        rows = [("width", .3, size), ("height", .35, size), ("min-width", .1, size), ("max-width", .1, size), ("min-height", .1, size), ("max-height", .1, size), ("box-sizing", .15, lambda: "border-box"),
                ("padding", .15, lambda: " ".join(px(0, 15) for _ in range(rng.randint(1, 4)))), ("border", .15, lambda: f"{pick('1px', '2.7px', '6px')} solid"), ("overflow", .08, lambda: pick("hidden", "auto", "clip")),
                ("direction", .06, lambda: pick("rtl", "ltr")), ("writing-mode", .06, lambda: pick("vertical-rl", "vertical-lr", "horizontal-tb", "sideways-lr"))]
        if kind == "grid":
            rows += [("display", 1, lambda: "grid"), ("grid-template-columns", .75, tracks), ("grid-template-rows", .5, tracks), ("grid-auto-columns", .15, track), ("grid-auto-rows", .15, track), ("grid-auto-flow", .25, lambda: pick("column", "dense", "column dense")),
                     ("justify-content", .25, share), ("align-content", .25, share), ("justify-items", .2, own), ("align-items", .2, own), ("gap", .3, lambda: pick(px(0, 20), f"{px(0, 20)} {px(0, 20)}", "5%"))]
        if kind == "flex":
            rows += [("display", 1, lambda: "flex"), ("flex-direction", .4, lambda: "column"), ("align-items", .3, own)]
        if is_item:
            rows += [("grid-column", .35, place), ("grid-row", .3, place), ("justify-self", .15, own), ("align-self", .15, own), ("order", .05, lambda: pick("-1", "1")), ("margin", .25, lambda: " ".join(pick(px(-10, 20), px(0, 20), "0", "auto") for _ in range(rng.randint(1, 4)))),
                     ("aspect-ratio", .07, lambda: pick("1", "2 / 1", "1 / 3")), ("position", .1, lambda: pick("absolute", "absolute", "relative")), ("inset", .03, lambda: "5px"), ("flex", .1, lambda: pick("1", "none"))]
        else:
            rows += [("margin", .2, lambda: px(-5, 20))]
        return "; ".join(f"{name}: {value()}" for name, chance, value in rows if rng.random() < chance)

    def tree(depth, is_item):
        kind = pick("grid", "grid", "grid", "flex", "block") if depth else "block"
        inside = "".join(tree(depth - 1, kind != "block") for _ in range(rng.randint(0 if kind == "block" else 1, 5) if depth else 0))
        return f'<div style="{style(is_item, kind)}">{inside}</div>'
    return f"<!doctype html><html style='{pick('', '', '', '', 'direction: rtl', 'writing-mode: vertical-rl')}'><body>{''.join(tree(3, False) for _ in range(2))}"


def seconds(o, page, *selector):
    """The best of three, because the machine is shared, and whether the program was content with the page."""
    times = []
    for _ in range(3):
        start = time.time()
        code = subprocess.run([o.engine, "boxes", page, *selector], capture_output=True, timeout=60).returncode
        times.append(time.time() - start)
    return code == 0, min(times)


def deep(o, folder):
    grids = {"columns by content": "auto auto", "shares": "1fr 2fr", "one share": "1fr", "words": "min-content max-content", "limits": "minmax(auto, 200px) fit-content(90%)"}
    flex = ("display: flex", "display: flex; flex-direction: column")
    files = {}
    for name, tracks in grids.items():
        one = f"display: grid; padding: 1px; grid-template-columns: {tracks}"
        for more, items in ("", ""), (" and rows", "; grid-template-rows: 1fr auto; height: 100%"):
            files[f"deep {name}{more}"] = [one + items] * 20
        files[f"deep {name} in turn"] = [style for n in range(10) for style in (one, flex[n % 2])]
        files[f"deep {name} across"] = [one + ("; writing-mode: vertical-rl" if n % 2 else "; writing-mode: horizontal-tb") for n in range(20)]
    leaf = '<div style="width: 30px; height: 20px"></div>'
    files = {name: "<!doctype html>" + "".join(f'<div style="{style}">' for style in styles) + leaf + f"{leaf}</div>" * 20 for name, styles in files.items()}
    compare(o, folder, files)
    for name in files:
        is_done, time = seconds(o, folder / f"{name.replace(' ', '-')}.html", "body")
        check(RULE, f"{name}: in under a second", is_done and time < 1, time)


def many(o, folder):
    items = lambda count: "".join(f'<div style="height: {n % 17 + 3}px; min-width: {n % 23}px; grid-column: span {n % 3 + 1}"></div>' for n in range(count))
    head = lambda style: f"<!doctype html><div style='display: grid; {style}'>"
    styles = {"many": "grid-template-columns: repeat(auto-fill, minmax(60px, 1fr)); gap: 4px", "many dense": "grid: auto-flow dense / repeat(12, auto)", "many in a line": "grid: auto / auto-flow auto"}
    files = {name: head(style) + items(2000) for name, style in styles.items()}
    compare(o, folder, files)
    for name in files:
        is_done, time = seconds(o, folder / f"{name.replace(' ', '-')}.html", "body")
        check(RULE, f"{name}: in under half a second", is_done and time < .5, time)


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
        if wants("cases"):
            compare(o, folder, {name: "<!doctype html>" + text for name, text in CASES.items()})
        if wants("random"):
            compare(o, folder, {f"random {seed}": random_page(random.Random(seed)) for seed in range(o.first, o.first + o.cases)})
        if wants("deep"):
            deep(o, folder)
        if wants("many"):
            many(o, folder)
    print("\n".join(f"{n:,} checks by {truth}" for truth, n in COUNT.items()))
    print(f"{len(WRONG)} wrong" if WRONG else "grids are Chromium's")
    return bool(WRONG)


if __name__ == "__main__":
    sys.exit(main())
