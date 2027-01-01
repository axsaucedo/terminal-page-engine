"""Held checks for phase 6a: flexboxes, against live Chromium.

  flex.py [--engine CMD|chromium|firefox|zeros|blocks] [--css CSS] [--fails] [GROUP ...]

Groups: real, rules, nested, random. No group: all of them. A random page that fails prints its number and the first box that differs.
Pages stay in tmp/flex/pages. Only one run at a time in a worktree. Asked and judged as in blocks.py and flow.py: a page is right if all its
boxes are, within 0.5 pixel if the only font is Ahem, whose letters are squares, and within 1 where real glyphs decide.
The last pages of "nested" are 40 flexboxes deep. An engine that does not keep results does not end there. It has 30 seconds, twice.
"zeros" says 0 for every box, "blocks" is Chromium with every flexbox, grid and table made a block, and --css breaks the pages for a browser:
they show what is caught. "blocks" is given the right "display", or that word alone would fail every page.
Source of truth: live Chromium, scripts off, on every check.
"""
import argparse, collections, random, re, sys

import blocks, flow
from blocks import BROWSERS, CASES, DEFAULT, DONE, ERROR, FITS, LENGTHS, PADS, ROOT, SPACES, add, changed, file_of, ink, table
from flow import FLAT, styled

# --- 1. whole documents, as a person or an agent writes them ---

BASE = "<!DOCTYPE html><html lang=en><head><meta charset=utf-8><meta name=viewport content='width=device-width'><style>*{box-sizing:border-box}body{margin:0;font:16px/1.5 Arial,sans-serif}"
APP = BASE + """body{display:flex;flex-direction:column;min-height:100vh}header{display:flex;align-items:center;gap:16px;padding:12px 24px;border-bottom:1px solid #ddd}header .logo{font-weight:700;font-size:20px}header nav{display:flex;gap:4px;margin-left:auto}
nav a{padding:6px 12px;border-radius:6px}.search{flex:0 1 220px;min-width:80px;height:34px;border:1px solid}.main{display:flex;flex:1}aside{flex:0 0 210px;padding:20px;border-right:1px solid}aside ul{list-style:none;margin:0;padding:0;display:flex;flex-direction:column;gap:6px}
aside li{display:flex;justify-content:space-between}.badge{background:#eee;border-radius:9px;padding:0 8px;font-size:12px;align-self:center}main{flex:1;min-width:0;padding:24px}.cards{display:flex;flex-wrap:wrap;gap:20px}.card{flex:1 1 240px;border:1px solid #ccc;border-radius:8px;padding:16px;display:flex;flex-direction:column}
.card h3{margin:0 0 8px}.card p{margin:0 0 16px;flex:1}.card footer{margin-top:auto;display:flex;justify-content:space-between;align-items:baseline}.price{font-size:24px}pre{overflow:auto;background:#f6f6f6;padding:12px}body>footer{display:flex;justify-content:center;gap:2em;padding:18px;border-top:1px solid}
@media(max-width:700px){.main{flex-direction:column}aside{flex:none;border:0}header{flex-wrap:wrap}}</style></head><body><header><span class=logo>Harbour</span><div class=search></div><nav><a href=#>Boats</a><a href=#>Tides and weather</a><a href=#>Sign in</a></nav></header>
<div class=main><aside><ul><li>All boats <span class=badge>128</span></li><li>Sailing boats for a day <span class=badge>7</span></li><li>Ferries <span class=badge>12</span></li></ul></aside><main><h1>Boats in the harbour</h1><div class=cards>
<div class=card><h3>Marie</h3><p>A small wooden boat that goes out twice a day.</p><footer><span class=price>12.50</span><a href=#>Book</a></footer></div><div class=card><h3>The long name of an old ferry</h3><p>Runs all year. Takes cars, bicycles and dogs, and in summer also a brass band that plays on the upper deck.</p><footer><span class=price>4</span><a href=#>Book now</a></footer></div>
<div class=card><h3>Else</h3><p>Under repair.</p><footer><span class=price>0</span><a href=#>Ask</a></footer></div></div><pre>harbour list --all --sort=name --format=table --columns=name,length,price,captain,home,built,next-departure | less</pre></main></div><footer><span>About</span><span>Contact</span><span>2026</span></footer></body></html>"""
TOOLBAR = BASE + """.bar{display:flex;align-items:center;height:48px;padding:0 8px;border-bottom:1px solid}.bar button{height:32px;margin-right:4px}.bar .sep{align-self:stretch;width:1px;margin:8px 6px;background:#ccc}.bar .title{flex:1;min-width:0;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;padding:0 10px}
.bar .group{display:inline-flex;border:1px solid}.bar .group span{padding:4px 9px}.bar .group span+span{border-left:1px solid}.status{position:fixed;bottom:0;left:0;right:0;display:flex;font-size:12px;padding:3px 10px}.status :first-child{margin-right:auto}.status span{margin-left:14px}</style></head><body>
<div class=bar><button>Open</button><button>Save as</button><div class=sep></div><div class=group><span>Left</span><span>Centre</span><span>Right</span></div><div class=title>A very long name of a document that does not fit into the bar.md</div><img src=dot.png alt=""><button>...</button></div><div class=status><span>main</span><span>Line 12, column 40</span><span>UTF-8</span></div></body></html>"""
DIALOG = BASE + """.veil{position:fixed;inset:0;display:flex;align-items:center;justify-content:center;padding:20px}.dialog{display:flex;flex-direction:column;width:100%;max-width:460px;max-height:80%;border:1px solid;border-radius:10px}.dialog header,.dialog footer{padding:14px 20px;flex-shrink:0}.dialog header{display:flex;align-items:start}
header h2{margin:0;font-size:19px;flex:1}.dialog .text{overflow-y:auto;padding:0 20px}.dialog footer{display:flex;flex-direction:row-reverse;gap:10px}.dialog button{padding:8px 16px;min-width:90px}</style></head><body><p>The page behind.</p><div class=veil><div class=dialog><header><h2>Delete the file and all copies of it?</h2><span>x</span></header>
<div class=text>""" + "<p>This cannot be undone. The file is on three machines, and all of them forget it.</p>" * 9 + """</div><footer><button>Delete</button><button>Cancel</button></footer></div></div></body></html>"""
FORM = BASE + """form{max-width:640px;margin:20px auto;padding:0 16px}.row{display:flex;align-items:baseline;margin-bottom:12px}.row label{flex:0 0 30%;padding-right:12px;text-align:right}.row input{flex:1;min-width:0;padding:6px}.row small{flex-basis:100%}.pair{display:flex;gap:12px}.pair>*{flex:1 1 0}.pair .wide{flex-grow:2}
.pair input{width:100%;height:30px}.check{display:flex;gap:8px;align-items:flex-start}.actions{display:flex;justify-content:flex-end;gap:8px;flex-wrap:wrap}@media(max-width:480px){.row{flex-direction:column;align-items:stretch}.row label{text-align:left;flex-basis:auto}}</style></head><body><form><div class=row><label>Name</label><input></div>
<div class=row><label>Where the boat lies at night</label><input></div><div class=pair><div class=wide>Street<input></div><div>Number<input></div><div>Town<input></div></div><div class=check><input type=checkbox><span>I have read the rules of the harbour, and I know that nobody pulls me out if I fall in.</span></div><div class=actions><button>Save for later</button><button>Send</button></div></form></body></html>"""
GRAIL = BASE + """.page{min-height:100vh;display:flex;flex-direction:column}.middle{display:flex;flex:1 0 auto}.middle main{flex:1}.middle nav{order:-1}.middle nav,.middle aside{flex:0 0 12em;padding:10px}header,footer{padding:1em;background:#eee}.media{display:flex;align-items:flex-start;margin:1em}.media img{margin-right:1em;flex:none}.media .media{margin:1em 0 0}
.hero{display:flex;height:220px;align-items:center;justify-content:center;text-align:center}.tags{display:flex;flex-wrap:wrap;margin:-4px}.tags a{margin:4px;padding:2px 10px;border:1px solid}@media(max-width:640px){.middle{flex-direction:column}.middle nav{order:0}.middle nav,.middle aside{flex-basis:auto}}</style></head><body><div class=page><header>Header</header>
<div class=middle><main><div class=hero><div><h1>One middle, two sides</h1><p>And a footer at the bottom.</p></div></div><div class=media><img src=pic.png width=60><div><b>Anna</b> wrote: the side columns keep their width and the middle takes the rest.<div class=media><img src=dot.png><div>Short answer.</div></div></div></div>
<div class=tags><a>layout</a><a>flexbox</a><a>a longer tag</a><a>css</a><a>columns of equal height</a><a>2026</a></div></main><nav>Left side, first on the screen and second in the source</nav><aside>Right side</aside></div><footer>Footer</footer></div></body></html>"""
BOARD = BASE + """.board{display:flex;height:100vh;overflow-x:auto;padding:12px;gap:12px}.lane{display:flex;flex-direction:column;flex:0 0 260px;max-height:100%;border:1px solid;border-radius:6px}.lane h4{margin:0;padding:10px;display:flex;justify-content:space-between}.list{overflow-y:auto;flex:1 1 auto;min-height:0;display:flex;flex-direction:column;gap:8px;padding:8px}
.task{border:1px solid #bbb;padding:8px;flex:none}.task div{display:flex;align-items:center;gap:6px;margin-top:6px}.task i{width:20px;height:20px;border-radius:50%;background:#99f}.task time{margin-left:auto;font-size:12px}</style></head><body><div class=board>""" + "".join(
    f"<div class=lane><h4>{name}<span>{n}</span></h4><div class=list>" + "<div class=task>Mend the net before the storm comes<div><i></i><i></i><time>3 days</time></div></div>" * n + "</div></div>" for name, n in (("To do", 9), ("Doing", 2), ("Done and paid", 4), ("Never", 0))) + "</div></body></html>"
PLAIN = """<!DOCTYPE html><html><body style="font-family:Georgia"><div style="display:flex;justify-content:space-between"><h2>Report</h2><p>25 December 2026</p></div><div style="display:flex;gap:10px;text-align:center"><div style="flex:1;border:1px solid;padding:10px"><div style="font-size:32px">97%</div>checks passed</div>
<div style="flex:1;border:1px solid;padding:10px"><div style="font-size:32px">3</div>failed since yesterday</div><div style="flex:1;border:1px solid;padding:10px"><div style="font-size:32px">1,204,117</div>boxes compared</div></div><div style="display:flex;align-items:center;margin-top:20px"><span style="width:120px">flexbox</span><div style="flex:1;height:14px;background:#eee"><div style="width:63%;height:100%;background:#86f"></div></div><b style="width:60px;text-align:right">63%</b></div></body></html>"""
DOCUMENTS = {"app": APP, "toolbar": TOOLBAR, "dialog": DIALOG, "form": FORM, "holy grail": GRAIL, "board": BOARD, "plain report": PLAIN}


def documents(listed):
    for name, text in listed.items():
        for n in range(3 if "px" in text else 1):  # an old page has no length in a style that could be changed
            for width in 1000, 640, 375:
                add("real", f"{name}, {f'change {n}' if n else 'as written'}, {width} wide", changed(text, f"{name}{n}") if n else text, (width, 800))


# --- 2. one rule at a time, written as in blocks.py: [css|children] is a div, "$" each value, "*" also in the other directions ---
# "F" is display:flex. i, b and u are items of 30 by 20, 50 by 35 and 20 by 10 pixels.

SHEET = FLAT + "i,b,u{display:block;font-style:normal;text-decoration:none}i{width:30px;height:20px}b{width:50px;height:35px}u{width:20px;height:10px}"
FLOWS = [f"{d} {w}" for d in ("row", "row-reverse", "column", "column-reverse") for w in ("nowrap", "wrap", "wrap-reverse")]
SPREAD = "normal start end flex-start flex-end center left right space-between space-around space-evenly stretch".split() + ["safe center", "unsafe center", "safe end", "unsafe end", "safe flex-end"]
ALIGN = "normal stretch start end self-start self-end flex-start flex-end center baseline".split() + ["first baseline", "last baseline", "safe center", "unsafe center", "safe end", "unsafe flex-end"]
BASES = "auto content min-content max-content fit-content 0 0% 80px 30%".split() + ["calc(10% + 5px)"]

FLEX = [
    ("*direction and wrap", "[F;flex-flow:$;width:140px;height:130px;padding:3px 5px 7px 9px;border:1px solid|<i></i><b></b><u></u><b></b><i></i>]", *FLOWS),
    ("direction and wrap of an automatic box", "[F;flex-flow:$;width:140px|<i></i><b></b><u></u><b></b><i></i>]", *FLOWS),
    ("order", "[F;flex-flow:$;width:150px;height:90px|<i style='order:2'></i><b></b><u style='order:-1'></u><b style='order:2'></b><i style='order:0;position:absolute'></i><u style='order:1'></u>]", "row", "row-reverse", "column", "row wrap"),
    ("*basis", "[F;width:400px;height:90px|[flex:0 0 $;padding:5px;border:2px solid|<i></i><b></b>][width:60px;flex:none;flex-basis:$|XX X][box-sizing:border-box;width:60px;flex:0 0 $;padding:5px 10px|]]", *BASES),
    ("basis in a column", "[F;flex-direction:column;width:200px;$1|[flex:0 0 $2;padding:5px;border:2px solid|<i></i><b></b>][height:60px;flex:none;flex-basis:$2|XX X][box-sizing:border-box;height:60px;flex:0 0 $2;padding:5px 10px|]]", *(f"{h}~{b}" for h in ("height:300px", "", "min-height:250px") for b in BASES)),
    ("the short form", "[F;width:400px|[flex:$|XXX XX][flex:$;width:70px|X]<b></b>]", "1", "auto", "none", "initial", "2 1", "1 30px", "0 1 50px", "1 1 0%", "0", "30%", "1 1 content", "2 2 min-content"),
    ("*growing", "[F;width:400px;height:350px|[flex-grow:$1;width:50px;height:20px;margin:0 3px|][flex-grow:$2;width:90px;height:20px;padding:0 7px|]]", "1~1", "1~3", ".3~.2", "0~.5", ".5~.5", ".9~.2", "1~0", "0~0", ".001~0", "1e6~1"),
    ("growing in a column", "[F;flex-direction:column;width:90px;$1|[flex-grow:$2;height:30px|][flex-grow:1;border:2px solid|XX]]", "height:200px~1", "height:200px~.25", "min-height:200px~2", "~1", "max-height:200px~1", "min-height:20px~1"),
    ("shrinking", "[F;width:200px|[flex:0 $1 150px;min-width:0;height:9px|][flex:0 $2 200px;min-width:0;padding:0 20px;height:9px|]]", "1~1", "1~3", ".2~.3", "0~1", "0~0", ".5~.5", "0~.4", ".1~.1", "100~1"),
    ("shrinking weighs the inner size", "[F;width:160px|[flex:0 1 100px;padding:0 $;box-sizing:border-box|][flex:0 1 100px;border:$ solid|][flex:0 1 100px;min-width:0|XXXXXXXX]]", "0px", "10px", "33px", "70px"),
    ("freezing", "[F;width:$1;height:20px|[flex:1;max-width:60px|][flex:1;min-width:150px|][flex:2|][flex:1 1 20%;max-width:$2|]]", "600px~70px", "300px~70px", "180px~none", "600px~10%", "100px~70px"),
    ("freezing both ways", "[F;width:$;height:20px|[flex:1 1 50px;min-width:120px|][flex:3 1 90px;max-width:100px|][flex:1 3 200px;min-width:40px|][flex:.2 .2 60px|]]", "200px", "350px", "410px", "500px", "900px"),
    ("freezing with fractions", "[F;width:$;height:20px|[flex:.4 .4 50px;max-width:60px|][flex:.3 .3 50px;min-width:20px|][flex:.2 .2 50px;min-width:45px|]]", "90px", "140px", "200px", "500px"),
    ("freezing in a column", "[F;flex-direction:column;height:$;width:20px|[flex:1 1 50px;min-height:120px|][flex:3 1 90px;max-height:100px|][flex:1 3 200px;min-height:40px|]]", "200px", "350px", "900px"),
    ("*automatic minimum size", "[F;width:70px;height:60px|[$|XXXX XX][flex:0 1 40px|XXX]]", "", "min-width:0", "min-inline-size:0;min-block-size:0", "overflow:hidden", "overflow:auto", "overflow:clip", "overflow-x:clip", "width:50px", "width:200px", "max-width:45px", "flex-basis:0", "flex:1 1 0;width:30px",
     "min-width:min-content", "min-width:50%", "min-width:max-content", "contain:size", "contain:inline-size", "position:relative", "padding:0 9px;box-sizing:border-box;width:30px", "display:flex", "display:flex;overflow:hidden", "writing-mode:vertical-rl"),
    ("automatic minimum height", "[F;flex-direction:column;height:$1;width:100px|[$2|<b></b><b></b>][flex:0 1 30px|<i></i>]]", *(f"50px~{s}" for s in ("", "min-height:0", "overflow:hidden", "height:20px", "height:300px", "max-height:33px", "flex:1 1 0", "flex:1", "flex:1;overflow:auto", "height:50%", "height:min-content", "aspect-ratio:1", "display:flex")), "auto~flex:1", "auto~flex:1 1 0px"),
    ("automatic minimum of a ratio", "[F;width:60px;height:50px;$1|[aspect-ratio:2;$2|<i></i>]<b style='flex:none'></b>]", *(f"{a}~{b}" for a in ("", "flex-direction:column", "align-items:start") for b in ("", "height:40px", "width:90px", "height:40px;min-width:0", "max-height:20px", "height:30px;max-width:35px", "flex:1", "flex:1 1 0;min-height:30px"))),
    ("pictures", "[F;width:$1|<img src=pic.png style='$2'><img src=dot.png><canvas width=40 height=70 style='$2'></canvas>]", *(f"{w}~{s}" for w in ("90px", "400px", "90px;height:50px", "90px;flex-direction:column", "90px;height:60px;flex-direction:column")
      for s in ("", "min-width:0", "width:50%", "height:30px", "flex:1", "align-self:start", "align-self:center;max-width:30px", "max-height:25px", "min-width:0;min-height:0", "object-fit:cover;height:100%"))),
    ("*gaps", "[F;flex-flow:$1;width:150px;height:140px;gap:$2|<i></i><b></b><u></u><b></b><i></i><b></b>]", *(f"{f}~{g}" for f in ("row wrap", "column wrap") for g in ("10px", "5px 20px", "10%", "10% 5%", "calc(1% + 3px) normal", "60px"))),
    ("gaps of an automatic box", "[F;$|<i></i><b></b><u style='flex:1'></u><b></b><i style='display:none'></i>]", "gap:10%", "gap:10%;width:max-content", "gap:7px 10%;width:min-content;flex-wrap:wrap", "gap:10%;flex-direction:column", "gap:9px;flex-direction:column;width:fit-content", "gap:10px;width:100px", "column-gap:11px;row-gap:3px;flex-wrap:wrap;width:120px"),
    ("*justify-content", "[F;width:200px;height:160px;justify-content:$|<i></i><b></b><u></u>]", *SPREAD),
    ("justify-content without room", "[margin-left:90px;F;width:90px;flex-direction:$1;height:50px;justify-content:$2|<b style='flex:none'></b><b style='flex:none'></b><i style='flex:none'></i>]", *(f"{d}~{s}" for d in ("row", "row-reverse", "column", "column-reverse") for s in SPREAD)),
    ("justify-content in reverse", "[F;width:200px;height:160px;flex-direction:$1;justify-content:$2|<i></i><b></b><u></u>]", *(f"{d}~{s}" for d in ("row-reverse", "column-reverse") for s in SPREAD)),
    ("*align-items", "[F;width:200px;height:90px;align-items:$|<i></i>[width:30px|]<b style='margin:5px 0 9px'></b>[font-size:30px|X][padding-top:7px|X X]]", *ALIGN),
    ("align-items without room", "[margin:60px;F;width:200px;height:20px;align-items:$|<i style='height:50px'></i><b></b>[writing-mode:vertical-rl;direction:rtl|XX X]]", *ALIGN),
    ("align-self", "[F;flex-flow:$1;width:120px;height:110px;align-items:center|<i></i><b style='align-self:$2'></b>[align-self:$2|XX][align-self:$2;direction:rtl;font-size:10px|X]]", *(f"{f}~{a}" for f in ("row", "row wrap-reverse", "column") for a in ["auto"] + ALIGN)),
    ("*align-content", "[F;flex-flow:$1;width:110px;height:150px;align-content:$2|<i></i><b></b><u></u><b></b><i></i>]", *(f"{w}~{s}" for w in ("wrap", "wrap-reverse") for s in SPREAD if s not in ("left", "right")), "nowrap~center", "nowrap~end"),
    ("align-content without room", "[margin:80px;F;flex-flow:$1;width:60px;height:50px;align-content:$2|<b></b><i></i><b></b>]", *(f"{w}~{s}" for w in ("wrap", "wrap-reverse") for s in SPREAD if s not in ("left", "right"))),
    ("align-content and stretched lines", "[F;flex-flow:wrap;width:110px;$|<b></b>[width:40px|][width:90px|X][width:30px;height:100%|][width:30px;height:50%|]]", "height:200px", "min-height:200px", "height:200px;align-content:start", "max-height:60px", "height:200px;align-items:center", ""),
    ("baselines", "[F;width:300px;align-items:$1;height:120px|[font-size:12px;$2|XX XX XX][font-size:40px|X]<i></i>[|<b></b>][padding:9px;F;flex-direction:column|<u></u>[|X]][overflow:hidden;font-size:30px|X]]",
     *(f"{a}~{s}" for a in ("baseline", "last baseline") for s in ("", "width:45px;flex:none", "margin:20px 0", "margin-top:auto", "align-self:flex-end", "writing-mode:vertical-lr", "display:inline-block;width:40px;flex:none", "height:70px"))),
    ("baselines in lines and columns", "[F;$;width:120px;align-items:baseline|X[font-size:40px|X][font-size:10px;direction:rtl|X X]<b></b>[font-size:30px|XX]]", "flex-wrap:wrap", "flex-wrap:wrap-reverse", "flex-direction:column", "flex-wrap:wrap;align-items:last baseline", "flex-wrap:wrap;height:200px"),
    ("the baseline of a flexbox", "XX [display:inline-flex;$;border:1px solid;padding:3px|<u></u>[font-size:30px;margin:4px|X][|X[|XX]]] XX", "", "flex-direction:column", "flex-direction:column-reverse", "flex-direction:row-reverse", "align-items:baseline", "flex-wrap:wrap;width:40px", "flex-wrap:wrap-reverse;width:40px",
     "vertical-align:middle", "vertical-align:top", "vertical-align:last baseline", "overflow:hidden", "contain:layout", "align-items:last baseline", "align-items:end;height:70px"),
    ("the baseline of an empty flexbox", "XX [display:inline-flex;$|] XX [display:inline-flex;$|<b></b>] XX", "", "height:30px;width:20px", "padding:5px;margin:4px", "flex-direction:column"),
    ("*automatic margins", "[F;flex-direction:$1;width:200px;height:150px;justify-content:space-around;align-items:end|<i></i><b style='margin:$2'></b><u></u>]", *(f"{d}~{m}" for d in ("row", "column") for m in ("auto", "0 auto", "auto 0", "0 0 0 auto", "auto 0 0", "0 auto 0 5px", "-20px auto"))),
    ("automatic margins without room", "[margin:50px;F;width:60px;height:20px|<b style='flex:none;margin:$'></b><i style='flex:none;margin-left:auto'></i>]", "auto", "0 auto", "auto 0", "0 0 0 auto", "auto 5px 3px auto"),
    ("*stretch", "[F;width:200px;height:120px|<i></i>[width:40px;$|[height:50%;width:50%|]][height:50px|X]]", "", "max-height:40px", "min-height:150px", "height:auto;margin:10px 0", "margin:auto 0", "height:50%", "padding:9px;border:1px solid", "box-sizing:border-box;padding:9px", "align-self:start", "height:min-content", "height:fit-content",
     "height:stretch", "max-height:50%", "aspect-ratio:1;width:auto", "display:flex", "writing-mode:vertical-lr", "overflow:auto"),
    ("stretch without a height", "[F;width:200px;$1|[$2|[height:50%;width:30px|]][height:90px;width:20px|]]", *(f"{c}~{i}" for c in ("", "min-height:120px", "max-height:60px", "flex-wrap:wrap", "height:min-content", "height:50%") for i in ("", "max-height:40px", "height:100%", "display:flex", "min-height:50%"))),
    ("percent heights in a column", "[$1;F;flex-direction:column;width:100px|[$2|[height:50%;border:1px solid|]<u></u>][flex:none|<i></i>]]", *(f"{c}~{i}" for c in ("height:200px", "min-height:200px", "", "max-height:50px") for i in ("flex:1", "flex:auto", "flex:0 0 80px", "height:50%", "flex:1 1 0;overflow:auto", "min-height:50%"))),
    ("percent heights through several boxes", "[height:300px;F;flex-direction:column|<i></i>[flex:1;F|[flex:1|[height:100%|[height:50%;width:20px|]]][$|[height:100%;width:10px|]]]]", "", "align-self:center", "height:50%", "display:flex", "width:30px;padding:10%"),
    ("*lines in a column", "[F;flex-flow:$1;height:90px;$2|<b></b><i></i><b></b><i style='flex:1'></i><b></b>]", *(f"{f}~{w}" for f in ("column wrap", "column wrap-reverse", "column-reverse wrap") for w in ("width:200px", "width:min-content", "width:max-content", "float:left", "max-height:60px"))),
    ("*intrinsic sizes", "[width:300px|[F;border:1px solid;$1;width:$2|[flex:$3|XX XXX][padding:0 5px|X XXXX]<b></b>]]", *(f"{w}~{s}~{f}" for w in ("", "flex-wrap:wrap", "flex-direction:column", "gap:9px") for s in FITS for f in ("1", "none", "0 0 20px"))),
    ("intrinsic sizes and odd items", "[F;width:$1|[$2|XX XXX]<b></b>]", *(f"{w}~{s}" for w in FITS for s in ("min-width:100px", "max-width:30px", "width:50%", "flex:0 0 50%", "margin:0 10%", "padding:0 10%", "position:absolute", "writing-mode:vertical-rl", "margin:0 -20px", "display:none", "order:2;margin-left:auto"))),
    ("shrink to fit", "[width:$2;height:40px|[$1;F|[|XX XXX]<b style='flex:1'></b>]]", *(f"{s}~{w}" for s in ("float:left", "position:absolute", "display:inline-flex", "float:right;flex-wrap:wrap", "position:absolute;flex-direction:column") for w in ("90px", "300px"))),
    ("*static position", "[F;position:relative;width:150px;height:130px;padding:5px 9px;$|<i></i>[position:absolute;width:40px;height:20px;margin:3px|]<u></u>]", *(f"justify-content:{j};align-items:{a}" for j, a in (("start", "start"), ("center", "center"), ("end", "end"), ("space-between", "stretch"), ("space-around", "baseline"), ("flex-end", "last baseline"), ("safe center", "self-end"))),
     "flex-direction:column;justify-content:center;align-items:end", "flex-direction:row-reverse", "flex-direction:column-reverse;align-items:flex-end", "flex-wrap:wrap-reverse", "flex-wrap:wrap;align-content:center"),
    ("absolute children with sizes", "[F;position:$1;width:150px;height:130px;justify-content:center;align-items:center|[position:absolute;$2|XX]<i></i>]", *(f"{p}~{s}" for p in ("relative", "static") for s in ("", "left:5px", "inset:0", "inset:0;margin:auto;width:40px;height:30px", "align-self:end", "align-self:stretch", "justify-self:end", "width:50%;height:50%", "flex:1", "width:200px;height:200px", "inset:10px 20px;width:40px;align-self:center"))),
    ("*items of another direction", "[F;$1;width:200px;height:150px|[writing-mode:$2;border:1px solid|XX XXX]<b></b>[writing-mode:$2;flex:1|X X]]", *(f"{f}~{w}" for f in ("", "flex-direction:column", "align-items:baseline") for w in ("vertical-rl", "vertical-lr;direction:rtl", "horizontal-tb"))),
    ("items with a ratio", "[F;$1;width:200px;height:90px|[aspect-ratio:2;$2|]<i></i>]", *(f"{f}~{s}" for f in ("", "flex-direction:column", "align-items:center", "height:auto") for s in ("", "width:50px", "height:30px", "flex:1", "max-width:60px", "min-height:70px", "width:50px;align-self:stretch", "padding:10px", "flex-basis:40px"))),
    ("contents and what is not displayed", "[F;width:200px;gap:5px|<i></i>[display:$|<b></b>XX<u></u>]<i></i>]", "contents", "none", "contents;margin:20px;flex:1", "flex;flex:1"),
    ("*text as an item", "[F;$;width:150px;height:90px|XX X<!-- one --> XXX <span>XX</span> \n <b></b> \n XXXX <i></i> ]", "", "flex-direction:column", "align-items:center;justify-content:space-between", "white-space:pre", "flex-wrap:wrap"),
    ("display of an item", "[F;width:300px;align-items:start|<span style='$;width:60px;height:20px'>X</span><span style='$'>XX X</span>[$|<u></u>]]", *(f"display:{d}" for d in "inline inline-block inline-flex block flow-root list-item table inline-table table-cell table-row table-caption".split()), "float:left", "float:right;clear:both", "vertical-align:bottom", "position:relative;left:9px"),
    ("generated items", "<style>div.g::before{content:'XX';$}div.g::after{content:'';flex:1;height:9px}</style><div class=g style='display:flex;width:200px'><i></i>X</div>", "", "order:1", "position:absolute", "display:none", "margin-right:auto", "content:none"),
    ("visibility: collapse", "[F;flex-flow:$;width:120px|<i></i><b style='visibility:collapse;height:60px'></b><u></u>[flex:1|]<i></i>]", "row", "row wrap", "column", "row;height:50px"),
    ("*scroll sizes", "[F;overflow:$1;width:100px;height:60px;padding:5px 7px 9px 11px;$2|<b style='flex:none;margin:4px'></b><b style='flex:none;margin:12px'></b><b style='flex:none;height:90px'></b>]", *(f"{o}~{s}" for o in ("auto", "hidden", "visible") for s in ("", "flex-direction:row-reverse", "flex-direction:column", "flex-direction:column-reverse", "flex-wrap:wrap", "justify-content:center", "align-items:end"))),
    ("margins stay apart", "[margin:10px 0;height:5px|][F;margin:20px 0;$|[margin:15px 0|[margin:25px 0;height:9px;width:9px|]][|[margin:5px 0;height:9px;width:9px|][margin:8px 0;height:9px;width:9px|]]][margin:10px 0;height:5px|]", "", "flex-direction:column", "display:inline-flex"),
    ("beside floats", "[width:200px|[float:left;width:70px;height:40px|][F;$|<b></b>[flex:1|XX]][clear:both;height:4px|]]", "", "width:150px", "margin-left:20px", "min-width:140px", "float:right"),
    ("moved items", "[F;width:200px;position:relative|<i></i><b style='$'></b><i></i>]", "position:relative;top:5px;left:9px", "transform:translate(50%,10px)", "position:relative;inset:10% 20%", "position:sticky;left:60px", "will-change:transform"),
    ("limits of the container", "[F;$;width:120px|<i></i><b></b><u style='flex:1'></u><b></b>]", "min-height:90px;align-items:center", "max-height:20px;align-items:center", "flex-direction:column;min-height:200px;justify-content:center", "flex-direction:column;max-height:60px;justify-content:end", "flex-flow:column wrap;max-height:60px", "min-width:300px", "max-width:80px;flex-wrap:wrap",
     "aspect-ratio:2", "aspect-ratio:1;flex-direction:column", "box-sizing:border-box;height:60px;padding:9px;flex-direction:column", "flex-flow:column wrap;min-height:60px"),
    ("percent margins and paddings", "[F;width:200px;height:100px;$|[margin:5% 10%;padding:3% 2%|X][margin-left:5%;width:20%|]]", "", "flex-direction:column", "writing-mode:vertical-rl", "height:auto"),
    ("other elements as flexboxes", "<$1 style='display:flex;width:200px;height:70px;justify-content:space-between;align-items:center;margin:0'><i></i><b></b></$1>", "button", "fieldset", "ul", "li", "summary", "span", "p", "section"),
    ("elements as items", "[F;width:300px;$|<button>X</button><input size=4><fieldset>X</fieldset><hr><textarea rows=2 cols=4></textarea><svg width=20 height=30></svg>]", "", "align-items:center", "flex-direction:column", "flex-wrap:wrap"),
    ("a line break", "[F;width:200px|XX<br>XX<wbr>X<i></i>]"),
    ("rounding of thirds", "[F;$1;width:$2|[flex:1;height:9px|][flex:1;height:9px|][flex:1;height:9px|]]", *(f"{g}~{w}" for g in ("", "gap:1px", "flex-wrap:wrap") for w in ("100px", "200px", "317px", "500.5px"))),
    ("thirds that wrap", "[F;flex-wrap:wrap;width:$|[width:33.3333%;height:9px|][width:calc(100%/3);height:9px|][flex:0 0 33.33%;height:9px|][flex:1 0 33.34%;height:9px|]]", "100px", "200px", "317px", "500.5px"),
]

# --- 3. flexboxes in flexboxes ---

NESTED = [
    ("percentages down five levels", "[F;width:600px;height:400px|[flex:1;F;flex-direction:column|[flex:$;F|[width:50%;F;flex-direction:column|[height:50%;F;align-items:center|[width:50%;height:50%|]<i></i>][flex:1|XX X]][flex:1|XXX XX]]<b></b>][flex:0 1 30%|X]]", "1", "none", "0 0 50%", "1 1 0", "2 1 auto"),
    ("percentages without a height", "[F;width:500px|[flex:1;F;flex-direction:column;$|[flex:1;F|[width:50%;F;flex-direction:column|[height:50%;F|[width:50%;height:50%;min-height:5px|]<i></i>][flex:1|XX X]]]<b></b>][flex:0 1 30%;height:210px|X]]", "", "height:100%", "align-self:center", "min-height:250px"),
    ("ratios", "[F;width:500px;$|[flex:1;F;flex-direction:column|[F;flex:1|[aspect-ratio:1;F|[aspect-ratio:1/2;F;height:50%|[flex:1;aspect-ratio:3|]]<u></u>][flex:1|XX X XXX]]<i></i>][aspect-ratio:2;width:100px|]]", "height:200px", "", "height:200px;align-items:start", "flex-direction:column;height:300px"),
    ("pictures", "[F;width:400px|[F;flex-direction:column;$|[F|[F;flex:1|<img src=pic.png style='width:100%'>][F;flex-direction:column|<img src=pic.png style='flex:1;min-height:0'><img src=dot.png style='align-self:center'>]]]<b></b>]", "", "flex:1", "width:50%", "height:90px", "min-width:0"),
    ("stretch and centre by turns", "[F;$1;width:300px;height:200px|[F;$2;border:1px solid|[F;$1;padding:3px|[F;$2;margin:2px|[F;$1;gap:4px|[|XX]<i></i>]<u></u>]XX]<b></b>]<i></i>]", *(f"{a}~{b}" for a in ("align-items:center", "flex-direction:column;align-items:center", "justify-content:end") for b in ("flex-direction:column", "align-items:stretch;flex:1", "flex-wrap:wrap;align-content:center"))),
    ("intrinsic sizes", "[width:$1|[display:inline-flex;$2|[F;flex-direction:column|[F;gap:5px|[F;flex-wrap:wrap|[|XX]<b></b>[|XXX X]]<i></i>][F|[flex:1|X][flex:2|XX XXX]]]<b></b>]]", *(f"{w}~{s}" for w in ("90px", "400px") for s in ("", "flex-direction:column", "width:min-content", "width:max-content"))),
    ("other directions by turns", "[F;$;width:300px;height:250px|[F;writing-mode:vertical-rl|[F;writing-mode:horizontal-tb;flex:1|[F;writing-mode:vertical-lr;direction:rtl|[|XX X]<b></b>]<i></i>][|X]]<u></u>]", "", "flex-direction:column", "direction:rtl", "align-items:center"),
    ("scrolling lists", "[F;flex-direction:column;height:200px;width:300px|<i></i>[$;F|[F;flex-direction:column;flex:1;min-height:0|<b></b>[overflow:auto;flex:1|[height:500px|]]][overflow:auto;width:80px|[height:300px|]]]<u></u>]", "flex:1;min-height:0", "flex:1", "flex:1 1 0;overflow:hidden", "height:100%"),
]
DEEP = {  # what is around the inside of each level
    "rows and columns": ("F;flex-direction:column", "F"), "rows and columns that grow": ("F;flex-direction:column;flex:1", "F;flex:1"), "columns that stretch": ("F;flex-direction:column;padding:1px",),
    "shrink to fit": ("display:inline-flex;flex-direction:column", "F;width:fit-content;flex-wrap:wrap"), "percentages": ("F;flex-direction:column;height:100%", "F;flex:1;width:100%"), "sideways": ("F;writing-mode:vertical-rl", "F;writing-mode:horizontal-tb"),
}


def spell(listed):
    return [(name, re.sub(r"\[([^|\[\]]*;)?F(?=[;|])", r"[\1display:flex", text), *values) for name, text, *values in listed]


def nested():
    blocks.rules("nested", spell(NESTED), SHEET)
    for name, levels in DEEP.items():
        text = "XX X"
        for depth in range(40):
            text = f"[{levels[depth % len(levels)]}|<u></u>{text}]"
        blocks.rules("nested", spell([(f"40 deep: {name}", f"[width:700px;height:500px|{text}]")]), SHEET)


# --- 4. generated pages ---

ITEM = {  # property: (how often, values)
    "flex": (.35, ["1", "none", "2 1 0", "0 3 auto", "1 1 30%", "auto", ".4 .4 50px", "0 1 90px"]), "width": (.25, LENGTHS + FITS), "height": (.25, LENGTHS + FITS), "min-width": (.1, LENGTHS + FITS), "max-width": (.1, LENGTHS + FITS), "min-height": (.1, LENGTHS), "max-height": (.1, LENGTHS),
    "margin": (.3, SPACES + ["auto", "0 auto", "auto 0 0 5px"]), "padding": (.2, PADS), "border": (.2, ["1px solid", "4px solid"]), "box-sizing": (.2, ["border-box"]), "align-self": (.2, ALIGN), "order": (.08, ["1", "-1"]), "aspect-ratio": (.06, ["2", "1/3", "auto 3/2"]), "overflow": (.1, ["hidden", "auto", "clip"]),
    "position": (.1, ["relative;top:3px", "absolute", "absolute;left:5px;bottom:10%"]), "writing-mode": (.06, ["vertical-rl", "vertical-lr", "horizontal-tb"]), "direction": (.06, ["rtl", "ltr"]), "display": (.05, ["none", "contents", "inline-block"]), "visibility": (.02, ["collapse"]), "font-size": (.1, ["10px", "33px"]),
}
BOX = {"flex-flow": (.6, FLOWS), "justify-content": (.4, SPREAD), "align-items": (.4, ALIGN), "align-content": (.3, SPREAD), "gap": (.3, ["5px", "3px 11px", "4%"])}


def flex_box(r, style, child):
    return f'\n<div style="{style};display:{r.choice(["flex"] * 5 + ["inline-flex"])};{styled(r, BOX)}">{"".join(child() for _ in range(r.randint(1, 4)))}</div>'


def block_box(r, style, child):
    return f'\n<div style="{style}">{"".join(child() for _ in range(r.randint(1, 3)))}</div>'


def float_box(r, style, child):
    return block_box(r, f"{style};float:{r.choice(['left', 'right'])}", child)


def tree(r, kinds, depth=0):
    """A box of one of these kinds with more inside, or in the end words or a box with a size."""
    style = styled(r, ITEM)
    if depth < 4 and r.random() < (1, .6, .5, .3)[depth]:
        return r.choice(kinds)(r, style, lambda: tree(r, kinds, depth + 1))
    if r.random() < .5:
        return f'\n<div style="{style}">{" ".join("X" * r.randint(1, 6) for _ in range(r.randint(1, 5)))}</div>'
    return f'\n<div style="{style};width:{r.randint(8, 90)}px;height:{r.randint(6, 70)}px"></div>'


def generated(group, count, *kinds):
    for n in range(count):
        r = random.Random(f"{group} {n}")
        outer = r.choice(["", "", "height:300px", "direction:rtl", "writing-mode:vertical-rl;height:350px"])
        add(group, f"page {n}", f"<!DOCTYPE html><style>{FLAT}</style><div style='width:{r.choice([240, 377, 500])}px;{outer};border:2px solid'>{tree(r, kinds)}{tree(r, kinds)}</div>")


# --- asking and judging ---

PARTS = "table,caption,colgroup,col,thead,tbody,tfoot,tr,td,th"


def as_blocks(html):
    html = re.sub(r"display: ?(inline-)?(flex|grid|table[\w-]*)", lambda m: f"display:{m[1] or ''}block", html)
    return html.replace("<style>", f"<style>{PARTS}{{display:block}}", 1) if "<style>" in html else f"<style>{PARTS}{{display:block}}</style>{html}"


def run(name, words, fill):
    """The command line, the pages and the counts. tables.py uses it too."""
    ap = argparse.ArgumentParser(description=words, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--css", default="", help="extra style for a browser engine, to break pages on purpose")
    ap.add_argument("--fails", action="store_true", help="print only what fails")
    ap.add_argument("groups", nargs="*")
    args = ap.parse_args()
    fill()
    known = list(dict.fromkeys(c.group for c in CASES))
    if set(args.groups) - set(known):
        ap.error(f"the groups are {', '.join(known)}")
    wanted = args.groups or known
    cases = {n: c for n, c in enumerate(CASES) if c.group in wanted}
    flow.PAGES = blocks.PAGES = f"{ROOT}/tmp/{name}/pages"
    blocks.READ = flow.READ
    flow.files()

    def save(change=str):
        for n, case in cases.items():
            with open(f"{flow.PAGES}/{file_of(n)}", "w", encoding="utf-8") as f:
                f.write(change(case.html))
    save()
    truth = blocks.browser_answers("chromium", cases)
    if args.engine == "zeros":
        ours = flow.zeros(truth)
    elif args.engine == "blocks":
        save(as_blocks)
        ours = blocks.browser_answers("chromium", cases)
        for n in cases:
            for want, got in zip(truth[n]["boxes"], ours[n]["boxes"]):
                got["display"] = want.get("display")
    else:
        ours = blocks.browser_answers(args.engine, cases, args.css) if args.engine in BROWSERS else flow.ours_of(args.engine, cases)
    counts, kinds = {g: [0, 0] for g in wanted}, collections.Counter()
    for n, case in cases.items():
        wrong = flow.differs(case, truth.get(n), ours.get(n))
        counts[case.group][0] += not wrong
        counts[case.group][1] += 1
        kinds[wrong and wrong[0]] += 1
        if wrong or not args.fails:  # all of them, since known.py counts the lines
            title = " ".join(case.name.split())
            print(ink("FAIL", ERROR) if wrong else ink("ok  ", DONE), f"[live Chromium] {case.group}: {title}" + (f": {wrong[1]} ({file_of(n)})" if wrong else ""))
    good, total = map(sum, zip(*counts.values()))
    print(table(name, [(g, f"{a} of {b}") for g, (a, b) in counts.items()] + [("all", f"{good} of {total}")]))
    if good < total:
        print(table("wrong first in", [(k, str(v)) for k, v in kinds.most_common() if k]))
    return good < total or not total


def fill():
    documents(DOCUMENTS)
    blocks.rules("rules", spell(FLEX), SHEET)
    nested()
    generated("random", 300, flex_box, flex_box, flex_box, block_box)


if __name__ == "__main__":
    sys.exit(run("flex", __doc__, fill))
