"""Does the engine skip what it does not know, and never its words? adrs/engine.md has the rule.

  rest.py [--engine PROGRAM] [--only WORD]

Source of truth: our own rule. Chromium knows most of these things, so it cannot say how to go on without them.
Each case is a page, the words that must be in `text`, those that must not, points of the painted page that must
have a colour, and rooms that must have ink in them.
"""
import argparse, pathlib, sys, tempfile

import look
from engine import DEFAULT, HERE, Program

GRADIENT, WHITE, GREEN = "linear-gradient(#80f, #f08)", (255, 255, 255), (0, 128, 0)
BOX = "<!doctype html><meta charset=utf-8><style>body { margin: 0; font: 16px/20px Helvetica } .box { position: relative; width: 200px; height: 60px }"
FRAME = ".box::before { content: ''; position: absolute; inset: 0; padding: 4px; background: green; %s }</style><div class=box>framed words</div>"
FILL = "filler " * 150
HIDDEN = "<!doctype html><meta charset=utf-8><title>t</title><style>%s</style><script>alert(1)</script>"
ASKS = "<!doctype html><meta charset=utf-8><style>.out, .in { display: none } @supports not ASKED { .out { display: block } } @supports ASKED { .in { display: block } }</style><p class=out>the way out</p><p class=in>only for others</p><p>always there</p>"
DRAWING = "data:image/svg+xml,%3Csvg%20xmlns=%22http://www.w3.org/2000/svg%22%20width=%22300%22%20height=%2240%22%3E%3Crect%20width=%22300%22%20height=%2240%22/%3E%3C/svg%3E"
CASES = {
    # A frame is a full box with a hole cut out of it. Without the hole it covers what stands in the box.
    "mask: a frame, short form": (BOX + FRAME % "mask: linear-gradient(#000 0 0) content-box exclude, linear-gradient(#000 0 0)", "framed words", "", [(190, 30, WHITE)]),
    "mask: a frame, old names": (BOX + FRAME % "-webkit-mask: linear-gradient(#000 0 0) content-box, linear-gradient(#000 0 0); -webkit-mask-composite: xor; mask-composite: exclude", "framed words", "", [(190, 30, WHITE)]),
    "mask: a picture that is not there": (BOX + ".icon { width: 40px; height: 40px; background: green; mask: url(gone.svg) no-repeat center / contain }</style><div class=icon></div>", "", "", [(20, 20, WHITE)]),
    "mask: words stay": (BOX + ".said { background: green; width: 200px; height: 40px; mask: url(gone.svg) }</style><div class=said>masked words</div>", "masked words", "", [(190, 30, GREEN)]),
    "mask: a drawing that is there": (BOX + ".said { background: green; width: 200px; height: 40px; mask: url(%s) }</style><div class=said>masked words</div>" % DRAWING, "masked words", "", [(190, 30, GREEN)]),
    "mask: one that we can cut": (BOX + ".half { background: green; width: 200px; height: 40px; mask-image: linear-gradient(to right, #000 50%, transparent 50%) }</style><div class=half></div>", "", "", [(20, 20, GREEN), (180, 20, WHITE)]),
    # Without scripts only a menu would be left of these.
    "blank: parts behind a script": (HIDDEN % ".part { display: none }" + "<nav>Menu</nav><section class=part>first part %s</section><section class=part>second part</section>" % FILL, "Menu|first part|second part", "alert", []),
    "blank: other ways to hide": (HIDDEN % ".part { visibility: hidden }" + "<nav>Menu</nav><section class=part>first part %s</section><div hidden>second part</div><div style='display: none !important'>third part</div>" % FILL, "first part|second part|third part", "alert", []),
    # A sheet for enlarged pictures or a menu would cover what is shown.
    "blank: nothing is laid over it": (HIDDEN % ".part, .sheet, .menu { display: none } .sheet { position: fixed; inset: 0; background: green } .menu { position: absolute; top: 0; left: 200px; width: 100px; height: 100px; background: green }" + "<nav>Menu</nav><section class=part>first part %s</section><div class=menu>a menu</div><div class=sheet>a sheet</div>" % FILL, "first part", "a menu|a sheet", [(390, 5, WHITE), (250, 5, WHITE)]),
    "blank: a sheet that is hidden in another way": (HIDDEN % ".part { display: none } .sheet { position: fixed; inset: 0; background: green; visibility: hidden; opacity: 0 }" + "<nav>Menu</nav><section class=part>first part %s</section><div class=sheet>a sheet</div>" % FILL, "first part", "a sheet", [(390, 5, WHITE)]),
    "blank: a sheet in a part that is hidden": (HIDDEN % ".part, .root { display: none } .sheet { position: fixed; inset: 0; background: green }" + "<nav>Menu</nav><section class=part>first part %s</section><div class=root><div class=sheet>a sheet</div></div>" % FILL, "first part", "a sheet", [(390, 5, WHITE)]),
    # If all that there is to read lies over the page, it is no sheet but the page itself.
    "blank: slides on top of each other": (HIDDEN % ".slide { display: none; position: absolute; top: 0; left: 0; width: 400px; height: 60px; overflow: hidden; background: green } .last { background: white }" + "<div class=slide>first slide %s</div><div class='slide last'>second slide %s</div>" % (FILL, FILL), "first slide|second slide", "", [(399, 30, GREEN), (399, 90, WHITE)]),
    "blank: a page with enough to read stays": (HIDDEN % ".part { display: none }" + "<p>%s</p><section class=part>hidden part %s</section>" % (FILL, FILL), "filler", "hidden part", []),
    "blank: without scripts nothing would show it": (HIDDEN.replace("<script>alert(1)</script>", "") % ".part { display: none }" + "<nav>Menu</nav><section class=part>hidden part %s</section>" % FILL, "Menu", "hidden part", []),
    # A page that asks gets an honest answer, so that its own way out for us counts.
    "supports: what we lack": (ASKS.replace("ASKED", "(animation-timeline: view())"), "the way out|always there", "only for others", []),
    "supports: what we read and do not do": (ASKS.replace("ASKED", "(container-type: inline-size)"), "the way out|always there", "only for others", []),
    "supports: subgrid": (ASKS.replace("ASKED", "(grid-template-rows: subgrid)"), "the way out|always there", "only for others", []),
    "supports: several columns": (ASKS.replace("ASKED", "(columns: 2)"), "the way out|always there", "only for others", []),
    "supports: a mask with a hole": (ASKS.replace("ASKED", "(mask-composite: exclude)"), "the way out|always there", "only for others", []),
    "supports: what we have": (ASKS.replace("ASKED", "(display: grid)"), "only for others|always there", "the way out", []),
    "supports: what changes nothing here": (ASKS.replace("ASKED", "(scrollbar-gutter: stable)"), "only for others|always there", "the way out", []),
    # What we do not draw gives its words or its name.
    "words: of a drawing": (BOX + "</style><svg width=300 height=40><text x=5 y=20>drawn words</text></svg>", "drawn words", "", ["ink 0 0 300 40"]),
    "words: of a drawing in parts": (BOX + "</style><svg width=300 height=40><text><tspan x=0>first line</tspan><tspan x=0 dy=20>sec<tspan>ond</tspan> line</tspan></text></svg>", "first line second line", "", ["ink 0 0 300 40"]),
    "words: of a page in a drawing": (BOX + "</style><svg width=300 height=40><style>.a{}</style><foreignObject width=300 height=40><div>first <b>no</b>de</div><div>second node</div></foreignObject></svg>", "first node second node", ".a", ["ink 0 0 300 40"]),
    "words: the title of a drawing": (BOX + "</style><svg width=300 height=40><title>a titled drawing</title><path d='M0 0h9v9z'/></svg>", "a titled drawing", "", ["ink 0 0 300 40"]),
    "words: the name of a drawing": (BOX + "</style><svg width=300 height=40 aria-label='a named drawing'><path d='M0 0h9v9z'/></svg>", "a named drawing", "", ["ink 0 0 300 40"]),
    "words: of fields": (BOX + "</style><input value='typed words' style='width: 200px; height: 30px'><textarea>long words</textarea><input placeholder='a hint'><input type=password value=secret><input type=hidden value=unseen>", "typed words|long words|a hint", "secret|unseen", ["ink 4 4 190 26"]),
    "words: of buttons and lists": (BOX + "</style><input type=submit value='send it'><input type=reset><select><option>one<option selected>two<option>three</select><select multiple><option>red<option>blue</select>", "send it Reset two red blue", "one|three", []),
    "words: a canvas and an object": (BOX + "</style><canvas width=200 height=40>canvas words</canvas><object data=gone.xyz>object words</object>", "canvas words|object words", "", ["ink 0 0 200 40"]),
    "words: a film and a page in the page": (BOX + "</style><video width=300 height=40 title='a named film'>old words</video><iframe title='a named page' src=gone.html></iframe>", "a named film|a named page", "old words", ["ink 0 0 300 40"]),
    "words: of a page that stands in the page": (BOX + "</style><iframe width=300 height=60 srcdoc='<title>no</title><style>p{}</style><p>inner &lt;b>words&lt;/b></p>'></iframe>", "inner words", "p{}", ["ink 4 4 300 60"]),
    "words: of a day and an hour": (BOX + "</style><input type=date value=2026-01-02 style='border: 0; width: 200px; height: 30px'>", "2026-01-02", "", ["ink 0 0 120 30"]),
    "words: of a picture": (BOX + "</style><p>before<img src=gone.png alt='what it shows'>after</p>", "before what it shows after", "", []),
    "words: of a drawing in a file": (BOX + "</style><img src='%s' alt='what it draws' width=300 height=40>" % DRAWING, "what it draws", "", ["ink 0 0 300 40"]),
    "words: none of what is hidden": (BOX + "</style><p>seen<span style='visibility: hidden'><img src=a alt='hidden one'><svg aria-label='hidden two'></svg></span><img src=b alt='hidden three' style='display: none'></p>", "seen", "hidden", []),
    # Nothing moves, so what fades in is there at once.
    "animation: text that fades in": (BOX + ".in { opacity: 0; animation: come 1s forwards } @keyframes come { to { opacity: 1 } }</style><p class=in>faded in</p>", "faded in", "", ["ink 0 10 300 45"]),
    "animation: names in another order": (BOX + ".in { -webkit-animation-name: come; opacity: 0 }</style><p class=in>faded in</p>", "faded in", "", ["ink 0 10 300 45"]),
    "animation: none stays clear": (BOX + ".in { opacity: 0; animation: none; background: green; height: 40px }</style><div class=in></div>", "", "", [(20, 20, WHITE)]),
    "animation: named in another rule": (BOX + ".in { opacity: 0 } .late { animation: come 1s forwards } @keyframes come { to { opacity: 1 } }</style><p class='in late'>faded in</p>", "faded in", "", ["ink 0 10 300 45"]),
    "animation: in the attribute style": (BOX + "@keyframes come { from { opacity: 0 } to { opacity: 1 } }</style><p style='opacity: 0; animation: come 1s forwards'>faded in</p>", "faded in", "", ["ink 0 10 300 45"]),
    # What is clear again at the end would cover the page.
    "animation: a flash is over": (BOX + ".flash { position: fixed; inset: 0; background: green; opacity: 0; animation: flash 1s } @keyframes flash { 50% { opacity: 1 } }</style><p>words</p><div class=flash></div>", "words", "", [(390, 100, WHITE)]),
    "animation: what fades out is gone": (BOX + ".flash { position: fixed; inset: 0; background: green; opacity: 0; animation: 3s flash forwards } @keyframes flash { 0%, to { opacity: 0 } 50% { opacity: 1 } }</style><p>words</p><div class=flash></div>", "words", "", [(390, 100, WHITE)]),
    "animation: one that never ends shows its words": (BOX + ".turn { opacity: 0; animation: turn 9s infinite } @keyframes turn { 0%, 100% { opacity: 0 } 50% { opacity: 1 } }</style><p class=turn>by turns</p>", "by turns", "", ["ink 0 10 300 45"]),
    "blank: parts as clear as glass": (HIDDEN % ".part { opacity: 0; transition: opacity 1s }" + "<nav>Menu</nav><section class=part>clear part %s</section>" % FILL, "Menu|clear part", "", ["ink 0 40 400 80"]),
}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--only", default="")
    o = ap.parse_args()
    wrong, count = 0, 0
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = pathlib.Path(folder).resolve()
        program = Program(o.engine, folder, folder)
        for i, (name, (page, there, gone, points)) in enumerate(CASES.items()):
            if o.only not in name:
                continue
            count += 1
            file = f"{i}.html"
            (folder / file).write_text(page, encoding="utf-8")
            said = " ".join((program.run("text", str(folder / file)) or "").split())
            faults = [f"{word!r} is missing" for word in filter(None, there.split("|")) if word not in said]
            faults += [f"{word!r} is there" for word in filter(None, gone.split("|")) if word in said]
            if points:
                program.ask({"kind": "paint", "page": file, "width": 400, "height": 200, "scale": 1, "file": str(folder / "page.rgba")}, 60)
                pixels = (folder / "page.rgba").read_bytes()
                at = lambda x, y: tuple(pixels[(y * 400 + x) * 4:][:3])
                for point in points:
                    if isinstance(point, str):
                        left, top, right, bottom = map(int, point.split()[1:])
                        dark = sum(sum(at(x, y)) < 450 for y in range(top, bottom) for x in range(left, right))
                        faults += [f"only {dark} dark points in {point[4:]}"] if dark < 40 else []
                    elif at(*point[:2]) != point[2]:
                        faults.append(f"at {point[0]}, {point[1]} stands {at(*point[:2])}, not {point[2]}")
            if faults:
                wrong += 1
                print(look.ink("wrong: ", look.ERROR) + look.numbered(name))
                print("  " + "; ".join(faults) + f"\n  text: {said[:200]!r}")
        program.stop()
    print(f"{count} checks by our own rule\n{wrong} wrong")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
