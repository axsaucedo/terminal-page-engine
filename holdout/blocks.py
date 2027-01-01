"""Held checks for phases 4a and 4b: the boxes of blocks and positioned boxes, against live Chromium.

  blocks.py [--engine CMD|chromium|firefox|zeros] [--css CSS] [--fails] [GROUP ...]

Groups: real, 4a, 4b, random-4a, random-4b, command, and "later", whose pages need text, floats or inline boxes. No group: all but "later".
Every page stays in tmp/blocks/pages under the name that a failure prints. The pages are the same at every run.
Only one run at a time in a worktree, because each run writes the pages anew.
Our program is asked as suite/layout.py asks it. A page is right if all its boxes are: the edges within 0.5 pixel, and within 1 in "later",
where glyphs decide too. Whole numbers such as offsetWidth must be equal, or within 1 on a page that has a box with a fraction of a pixel.
Rules named "rounding" want them equal always. "zeros" says 0 for everything, and --css breaks the pages for a browser: both show what is caught.
Source of truth: live Chromium, scripts off, on every check.
"""
import argparse, asyncio, collections, json, os, random, re, shutil, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT + "/suite")
from engine import BROWSERS, DATA, DEFAULT, Program, in_browser, serve
from look import DONE, ERROR, ink, table

PAGES = ROOT + "/tmp/blocks/pages"
WINDOW = 800, 600
Case = collections.namedtuple("Case", "group name html size ask")
CASES = []

# --- 1. whole documents, as a person or an agent writes them ---

REPORT = """<!DOCTYPE html><html lang=en><head><meta charset=utf-8><title>Report</title><style>
:root{--gap:24px;--line:1px solid #ccd}*{box-sizing:border-box}body{margin:0;font:16px/1.5 sans-serif;background:#fafafe}
.page{max-width:820px;margin:0 auto;padding:32px 5%}header{border-bottom:var(--line);margin-bottom:var(--gap);padding-bottom:12px}
h1{height:41px;margin:0 0 8px}h2{height:31px;margin:1.6em 0 .5em}h3{height:23px;margin:14px 0 6px}p{height:49px;margin:0 0 1em}.lead{height:73px;max-width:60ch;max-width:560px}
.card{border:var(--line);border-left:6px solid #86f;border-radius:8px;padding:16px 20px;margin:var(--gap) 0}.card>:first-child{margin-top:0}.card>:last-child{margin-bottom:0}
.note{background:#ffe;margin:20px 40px 20px 0;padding:.75rem 1rem}.bar{height:9px;background:#eee;margin:10px 0}.bar div{height:100%;width:62.5%}.bar .low{width:13%}
footer{margin-top:calc(var(--gap)*2);border-top:var(--line);padding-top:10px}@media(max-width:700px){.page{padding:16px}.note{margin-right:0}.card{padding:10px 12px}}
</style></head><body><div class=page><header><h1></h1><p class=lead></p></header><main><section><h2></h2><p></p><div class=card><h3></h3><p></p><div class=bar><div></div></div></div>
<div class=card><h3></h3><div class=bar><div class=low></div></div><p></p><div class=note><p></p></div></div></section><section><h2></h2><p></p><blockquote><p></p><p></p></blockquote><hr>
<div class=note><h3></h3><p></p></div></section></main><footer><p></p></footer></div></body></html>"""
NOTES = """<!DOCTYPE html><html><body style="margin:20px;font-family:Arial"><div style="max-width:600px;margin:auto;border:1px solid #ddd;padding:0 24px">
<h2 style="height:28px;margin-top:30px"></h2><div style="background:#f5f5f5;padding:12px;margin:15px 0"><div style="height:18px"></div><div style="height:18px;margin-top:6px"></div></div>
<div style="border-left:4px solid orange;padding-left:14px;margin:25px 0 25px 10px"><p style="height:36px"></p><p style="height:18px"></p></div>
<div><div><p style="height:54px;margin-bottom:40px"></p></div></div><div style="width:80%;min-width:280px;margin:0 auto;border:2px dashed #999"><h4 style="height:20px"></h4>
<div style="width:50%;height:22px;margin-left:auto"></div><div style="width:33.3%;height:22px;margin:11px auto"></div></div><hr style="border:none;border-top:1px solid #eee;margin:30px -24px">
<p style="height:18px;padding:0 0 26px"></p></div></body></html>"""
LETTER = """<!DOCTYPE html><html><head><style>html{font-size:112.5%}body{margin:clamp(12px,4vw,56px)}article{width:min(100%,42rem);margin-inline:auto}
article>*+*{margin-block-start:1.25rem}h1,h2,p,figure{margin:0}h1{block-size:2.6rem}h2{block-size:1.9rem;padding-block-start:18px}p{min-block-size:4.5rem}
figure{margin-inline:calc(-1*clamp(0px,3vw,30px));aspect-ratio:16/9;background:#dde}figure.wide{aspect-ratio:21/9;max-height:210px}.aside{padding-inline:1.5rem 10px;border-inline-start:3px solid;display:flow-root}
.two{width:fit-content;border:1px solid;padding:8px}.two div{width:170px;height:35px}.two div+div{width:14rem;margin-top:5px}</style></head><body><article><h1></h1><p></p><figure></figure><h2></h2><p></p>
<div class=aside><p></p><p style="margin-top:19px"></p></div><figure class=wide></figure><p></p><div class=two><div></div><div></div></div><h2></h2><p></p></article></body></html>"""
BOARD = """<!DOCTYPE html><html><head><style>*{box-sizing:border-box}body{margin:0}nav{position:sticky;top:0;height:52px;border-bottom:1px solid;z-index:2}nav .logo{position:absolute;left:16px;top:50%;width:90px;height:26px;transform:translateY(-50%)}
nav .user{position:absolute;right:16px;top:10px;width:32px;height:32px}.side{position:fixed;top:52px;bottom:0;left:0;width:180px;overflow-y:auto;padding:14px 0}.side div{height:34px;margin:2px 10px}
main{margin-left:180px;padding:22px}.tile{position:relative;height:118px;margin-bottom:17px;border:1px solid;padding:13px}.tile .badge{position:absolute;top:-8px;right:-8px;min-width:22px;height:22px}
.tile .fill{position:absolute;inset:auto 0 0 0;height:4px}.tile .name{height:20px;width:55%}.log{height:140px;overflow:auto;border:1px solid;padding:9px}.log div{height:27px;margin-bottom:6px}.log .long{width:900px}
.veil{position:fixed;inset:0}.dialog{position:absolute;top:50%;left:50%;transform:translate(-50%,-50%);width:min(90%,420px);padding:20px;border:1px solid}.dialog div{height:44px;margin-bottom:12px}
.tip{position:absolute;bottom:calc(100% + 8px);left:50%;translate:-50%;width:140px;height:30px}@media(max-width:700px){.side{position:static;width:auto}main{margin-left:0}}</style></head>
<body><nav><div class=logo></div><div class=user></div></nav><div class=side><div></div><div></div><div></div></div><main><div class=tile><div class=name></div><div class=badge></div><div class=fill></div></div>
<div class=tile><div class=name></div><div class=tip></div></div><div class=log><div></div><div class=long></div><div></div><div></div><div></div><div></div></div></main>
<div class=veil><div class=dialog><div></div><div></div></div></div></body></html>"""


def changed(text, n):
    """The same page with one length changed, as a person tries it."""
    found = list(re.finditer(r"(?<![\w.(-])(\d+)px(?![^<]{0,40}\)\{)", text))
    m = found[random.Random(n).randrange(len(found))]
    return text[:m.start()] + f"{int(m[1]) * 3 // 2 + 3}px" + text[m.end():]


def real():
    for name, text in ("report", REPORT), ("notes", NOTES), ("letter", LETTER), ("board", BOARD):
        for n in range(6):
            page = changed(text, f"{name}{n}") if n else text
            for width in 1000, 640, 375:
                add("real", f"{name}, {f'change {n}' if n else 'as written'}, {width} wide", page, (width, 800))


# --- 2 and 3. one rule at a time ---
# [css|children] is a div. "$" stands for each of the values in turn, "$1" and "$2" for the parts of a value with "~" in it.
# A rule with "*" is asked four times: as it is, and inside a box of each direction in TURNS.

TURNS = "", "direction:rtl", "writing-mode:vertical-rl", "writing-mode:vertical-lr;direction:rtl"
KEYWORDS = "min-content max-content fit-content stretch".split()
MARGINS = "30px~20px", "-10px~25px", "-10px~-25px", "5%~12px", "17px~0"

BLOCKS = [
    ("*siblings", "[height:20px;width:30px;margin-block:0 $1|][height:30px;width:20px;margin-block:$2 0|][height:10px;width:10px|]", *MARGINS),
    ("*parent and first child", "[height:7px;width:7px|][margin-block:$1 0|[margin-block:$2 0;height:20px;width:25px|]]", *MARGINS),
    ("*parent and last child", "[margin-block:0 $1|[height:20px;width:25px;margin-block:0 $2|]][height:9px;width:9px|]", *MARGINS),
    ("last child in a parent with a height", "[$;width:200px|[height:20px;margin-bottom:31px|]][height:9px|]", "height:50px", "height:20px", "min-height:60px", "min-height:10px", "max-height:10px", "height:50%"),
    ("*through an empty box", "[height:20px;width:20px;margin-block:0 12px|][margin-block:$|][margin-block:21px 0;height:20px;width:20px|]", "30px 8px", "10px 40px", "-10px 15px", "-10px -30px"),
    ("empty box", "[height:20px|][margin:10px 0 25px;$|][height:20px|]", "padding-top:1px", "border-top:1px solid", "height:1px", "min-height:3px", "height:0", "overflow:hidden", "display:flow-root", "max-height:0",
     "width:0", "height:min-content", "height:calc(0px + 0%)", "display:none", "aspect-ratio:2", "aspect-ratio:2;width:0", "clear:both", "contain:layout", "height:50%", "position:relative;top:3px"),
    ("nested empty boxes", "[height:20px|][margin:10px 0|[margin:25px 0|[margin:-5px 0 40px|]][margin:3px 0|]][height:20px|]"),
    ("empty first and last children", "[height:8px|][margin:4px 0;$|[margin:15px 0 9px|][margin:-6px 0 22px|][height:12px|][margin:18px 0 -7px|]][height:8px|]", "", "padding:1px 0", "border-top:1px solid", "min-height:70px"),
    ("what stops a child's margin", "[height:6px|][$;width:300px|[margin:25px 0;height:20px|]][height:6px|]", "padding-top:1px", "padding-bottom:1px", "border-top:1px solid", "border-bottom:2px solid", "overflow:hidden",
     "overflow:auto", "overflow:clip", "overflow-x:clip", "display:flow-root", "contain:layout", "contain:paint", "contain:content", "contain:style", "container-type:inline-size", "position:relative", "transform:translateX(5px)", "opacity:.5",
     "align-content:start", "align-content:center", "align-content:normal", "will-change:transform", "writing-mode:vertical-rl", "direction:rtl", "margin:5px 0 60px"),
    ("*box-sizing", "[width:$1;height:80px;padding:10px 20px 15px 5px;border:solid 3px;border-left-width:11px;box-sizing:$2|[height:50%;width:50%|]]", "200px~content-box", "200px~border-box", "30%~border-box", "20px~border-box", "auto~border-box"),
    ("box-sizing of limits", "[height:90px;width:90px;padding:9px 14px;border:3px solid;box-sizing:border-box;$|]", "min-width:120px", "max-width:50px", "max-width:20px", "min-height:130px", "max-height:40px", "max-height:0"),
    ("percent height", "[$;width:300px|[height:50%;min-height:7px;border-bottom:2px solid|[height:50%;width:10px|]]][height:5px|]", "height:120px", "min-height:120px", "height:200px;max-height:120px", "height:25vh", "height:min-content",
     "height:calc(100px + 10%)", "height:stretch", "aspect-ratio:3", "height:90px;padding:10px;box-sizing:border-box", "height:90px;padding:10px", "height:40px;min-height:88px"),
    ("percent height through an automatic box", "[height:200px;width:200px|[$|[height:50%;width:20px;min-height:3px|]]]", "", "height:auto;min-height:100%", "display:contents", "height:100%", "display:flow-root"),
    ("percent limits", "[$1;width:300px|[$2|[height:70px;width:80px|]]][height:5px|]", "height:auto~min-height:50%", "height:auto~max-height:50%", "height:60px~max-height:50%", "height:260px~min-height:50%", "height:60px~max-height:calc(50% + 5px)", "height:auto~max-width:20%"),
    ("*limits that conflict", "[$|[height:33px;width:44px|]]", "width:200px;max-width:100px;min-width:150px", "height:20px;min-height:60px;max-height:40px", "max-width:30%;min-width:20%", "width:60px;min-width:50%", "height:80px;max-height:35px", "width:0;min-width:17px;height:0;min-height:19px"),
    ("*automatic margins", "[width:400px;height:300px;border:2px solid|[width:$1;height:90px;margin:$2|]]", "100px~0 auto", "100px~0 auto 0 30px", "100px~0 30px 0 auto", "500px~0 auto", "auto~0 auto", "100px~auto", "100px~10% auto", "100px~auto 12px 7px auto", "100px~5px -20px 5px auto"),
    ("automatic margins with a limit", "[width:400px;border:2px solid|[margin:0 auto;height:20px;$|]]", "max-width:150px", "min-width:450px", "width:fit-content;padding:0 31px", "width:max-content;border:7px solid", "aspect-ratio:4", "display:flow-root;width:77px"),
    ("*width keywords", "[width:400px;height:350px|[$|[height:20px;width:120px;margin:0 10px|][height:20px;width:50%|][height:20px;width:75px;padding-left:20px|]]]",
     *(f"{p}:{k}" for p in ("width", "min-width;width:40px", "max-width;width:290px", "height") for k in KEYWORDS)),
    ("*keywords by direction", "[width:310px;height:270px;padding:5px|[$;border:3px solid;margin:4px 6px 8px 10px|[height:44px;width:66px|]]]", *(f"{p}:{k}" for p in ("inline-size", "block-size", "min-block-size", "max-inline-size") for k in KEYWORDS)),
    ("keywords and percent children", "[width:300px|[width:$|[width:100%;height:9px;min-width:40px|][width:90px;padding:0 10%;height:11px|][margin-left:20%;width:50px;height:8px|]]]", *KEYWORDS),
    ("stretch", "[$1|[$2;margin:9px 12px;border:2px solid;padding:3px|[height:21px|]]]", "width:300px;height:100px~height:stretch", "width:300px~height:stretch", "width:300px;height:100px~height:-webkit-fill-available", "width:200px~width:stretch;box-sizing:border-box",
     "width:200px~min-width:stretch;width:20px", "height:100px~max-height:stretch;height:300px"),
    ("other sizes", "[width:317px;height:211px|[height:30px;$|]]", "width:calc(50% - 7px)", "width:min(50%,90px)", "width:max(20%,90px)", "width:clamp(40px,50%,120px)", "width:calc(100%/3)", "width:33.33%", "width:calc(1px*7/3)", "width:10vw", "height:10vh",
     "width:round(down,50%,20px)", "width:calc(100% - 400px)", "height:calc(100% - 3rem)", "width:12.34px", "margin-left:calc(10% + 3px)", "padding:3% 0 0 7%", "width:5em;font-size:13px", "width:30vmin;height:4vmax"),
    ("*aspect-ratio", "[width:400px;height:320px|[aspect-ratio:$|]]", "2;width:150px", "2;height:50px", "3/2", "2;height:50px;min-width:140px", "2;height:50px;max-width:60px", "2;width:150px;max-height:40px", "2;width:150px;min-height:100px", "2;height:50%",
     "1;width:100px;padding:10px 30px", "1;width:100px;padding:10px 30px;box-sizing:border-box", "2;width:100px;height:90px", "2;max-width:120px", "0/1;width:60px;height:11px", "1/3;inline-size:40px", "2;width:90px;border:solid;border-width:4px 0"),
    ("aspect-ratio and its content", "[width:400px|[aspect-ratio:$|[width:90px;height:130px|]]][height:5px|]", "2;width:150px", "2;width:150px;min-height:0", "2;width:150px;overflow:hidden", "auto 2;width:150px", "2;height:40px;width:min-content", "2;height:40px;min-width:0;width:auto",
     "2;width:150px;max-height:100px", "4;width:fit-content", "1;width:max-content"),
    ("aspect-ratio and percent children", "[width:240px;aspect-ratio:2|[height:$;width:50%;min-height:4px|]]", "50%", "100%", "stretch", "calc(100% - 20px)"),
    ("contents", "[width:300px;padding:10px|[display:contents;margin:50px;padding:20px;border:9px solid;width:40px|[margin:15px 0;height:20px;width:$|]][height:20px|]]", "auto", "50%", "min-content"),
    ("not displayed", "[height:15px|][display:none;height:40px;margin:10%;padding:3px|[height:20px;width:20px|]][visibility:hidden;height:22px;margin:5px|[visibility:visible;height:9px|]][visibility:collapse;height:13px|][height:15px|]"),
    ("*a child of another direction", "[width:300px;height:200px;border:1px solid|[writing-mode:$;margin:12px 5px 8px 15px;padding:3px|[width:40px;height:50px;margin:10px 20px|][width:30%;height:25%|]][height:14px;width:14px|]]",
     "vertical-rl", "vertical-lr", "horizontal-tb", "vertical-rl;direction:rtl", "sideways-lr", "sideways-rl", "vertical-rl;width:100px", "vertical-lr;height:90px", "horizontal-tb;height:max-content"),
    ("a child of another direction in an automatic box", "[$1|[writing-mode:$2;border:2px solid|[width:40px;height:50px|][inline-size:auto;block-size:30px|]]][height:7px|]", "~vertical-rl", "width:300px~vertical-lr", "width:min-content~vertical-lr", "width:fit-content~vertical-rl",
     "max-height:150px~vertical-lr", "height:150px~vertical-lr", "min-height:150px~vertical-lr"),
    ("percent margins and padding", "[width:310px;height:170px;$|[margin:5% 7%;padding:3% 9% 1% 2%;height:20px;width:30px|]]", "", "writing-mode:vertical-rl", "direction:rtl;padding:10px"),
    ("rounding of offset and client sizes", "[padding:$ 0 0 $|[width:50.5px;height:20.5px;border:1.5px solid|[width:10.3px;height:10.7px|]][width:33.4px;height:20.5px;padding:.25px|]]", "0px", ".3px", ".5px", ".75px"),
    ("a thin border", "[border:$ solid;width:50px;height:20px|[height:5px|]]", ".4px", "1.7px", "thin", "medium", "thick"),
    ("too wide", "[width:200px;height:60px;direction:$|[width:260px;height:20px;margin:0 15px|][height:20px;margin:0 -30px|]]", "ltr", "rtl"),
    ("align-content in a block", "[height:150px;width:200px;align-content:$|[height:20px;margin:10px 0|][height:30px|]]", "center", "end", "start", "space-between", "space-around", "space-evenly", "safe center", "unsafe end", "baseline", "last baseline", "stretch"),
    ("align-content of too much", "[height:40px;width:200px;margin-top:60px;align-content:$|[height:50px|][height:30px|]]", "center", "end", "safe center", "unsafe center", "space-around"),
]

POSITIONED = [
    ("*static position", "[position:relative;width:350px;height:300px;padding:11px 17px;border:2px solid|[height:20px;width:20px;margin-block:0 15px|][position:absolute;margin:10px;$|][height:20px;width:20px|]]", "width:50px;height:40px", "width:20%;height:40px",
     "width:50px;height:40px;top:5px", "width:50px;height:40px;right:5px", "width:50px;height:40px;direction:rtl", "width:50px;height:40px;writing-mode:vertical-rl"),
    ("*static position in a box between", "[position:relative;width:350px;height:300px;padding:9px|[$;padding:6px;margin:8px|[height:20px;width:20px;margin-block:0 13px|][position:absolute;width:50px;height:40px|]]]", "width:150px;height:100px", "direction:rtl", "direction:ltr",
     "writing-mode:vertical-rl", "writing-mode:vertical-lr", "display:flow-root", "display:contents", "margin:0 auto;width:90px"),
    ("static position after margins", "[position:relative;width:300px|[margin-bottom:20px;height:10px|][$|[position:absolute;width:30px;height:30px|]][margin-top:35px;height:10px|]]", "margin:27px 0", "margin:0", "padding-top:1px", "margin-top:-5px"),
    ("size from both insets", "[position:relative;width:300px;height:200px;border:5px solid;padding:10px|[position:absolute;inset:10px 20px 30px 40px;$|[height:50%;width:50%|]]]", "", "margin:7px", "width:100px", "height:60px", "max-width:90px", "min-height:190px", "padding:6px;border:3px solid",
     "box-sizing:border-box;width:100%", "width:min-content", "height:fit-content", "width:stretch;height:stretch", "aspect-ratio:1", "aspect-ratio:1;width:auto;height:50px", "inset:10% 20%", "inset:130px 200px", "inset:-10px"),
    ("*automatic margins of absolute boxes", "[position:relative;width:300px;height:200px|[position:absolute;inset:10px 20px 30px 40px;width:$1;height:80px;margin:$2|]]", "100px~auto", "100px~0 auto", "100px~auto 0", "100px~auto 5px auto auto", "400px~auto", "auto~auto", "100px~3px 6px 9px 12px"),
    ("shrink to fit", "[position:relative;width:300px;height:200px|[position:absolute;$|[width:120px;height:20px;margin:4px|][width:50%;height:20px|]]]", "left:10px", "right:10px", "left:250px", "width:50%", "left:10px;max-width:70px", "left:10px;min-width:160px", "inset:0 auto auto 0;padding:5%"),
    ("containing block", "[margin:21px 0 0 34px;width:300px;height:150px;border:4px solid;padding:10px;$|[width:200px|[position:absolute;right:10px;bottom:15px;width:25%;height:20px|][position:fixed;left:10px;top:15px;width:25%;height:20px|]]]", "position:static", "position:relative",
     "position:sticky", "transform:none", "transform:translateX(0)", "translate:5px", "rotate:0deg", "scale:1", "perspective:100px", "filter:blur(0)", "backdrop-filter:blur(1px)", "will-change:transform", "will-change:opacity", "will-change:filter", "contain:paint", "contain:layout",
     "contain:style", "contain:size", "container-type:size", "opacity:.5", "overflow:hidden", "isolation:isolate", "transform-style:preserve-3d", "clip-path:inset(0)", "position:relative;overflow:auto", "display:contents;position:relative"),
    ("nested containing blocks", "[position:relative;width:400px;height:300px;padding:15px|[position:absolute;top:30px;left:25px;right:35px;padding:8px|[position:absolute;$|][height:60px|]]]", "inset:0", "left:100%;top:100%;width:20px;height:10px", "right:5px;bottom:6px;width:50%;height:50%"),
    ("*relative", "[width:300px;height:200px|[height:20px;width:20px|][position:relative;height:30px;width:40px;$|[height:10px;width:10px|]][height:20px;width:20px|]]", "top:7px;left:9px", "bottom:7px;right:9px", "top:7px;bottom:20px;left:9px;right:30px", "top:10%;left:10%", "inset:auto", "margin:5px;top:-15px",
     "inset-inline-start:8px;inset-block-end:6px"),
    ("relative percent in an automatic height", "[width:300px|[position:relative;top:$;height:30px|][height:20px|]]", "10%", "calc(10% + 4px)", "2vh"),
    ("sticky", "[height:$1|][height:300px|[height:10px|][position:sticky;$2;height:40px;margin:5px|][height:20px|]][height:900px|]", "20px~top:50px", "20px~top:0", "450px~bottom:0", "580px~bottom:30px", "700px~bottom:10px", "20px~top:10%", "20px~left:30px;width:50px", "20px~top:290px", "400px~top:0;bottom:0"),
    ("sticky in a box that scrolls", "[margin-top:30px;height:120px;width:200px;overflow:$1;border:3px solid;padding:10px|[height:70px;width:400px|][position:sticky;$2;height:30px;width:40px|][height:200px|]]", "auto~bottom:0", "scroll~bottom:12px", "hidden~right:5px", "clip~bottom:0", "auto~top:100px", "auto~bottom:0;margin-bottom:20px"),
    ("*alignment of absolute boxes", "[position:relative;width:300px;height:200px|[position:absolute;inset:10px 20px 30px 40px;width:80px;height:50px;$|]]", "align-self:center", "justify-self:center", "place-self:end", "place-self:start end", "align-self:self-end;direction:rtl", "justify-self:right", "place-self:stretch",
     "place-self:safe center;width:400px", "place-self:center;margin:0 9px 0 auto", "justify-self:self-start;writing-mode:vertical-lr"),
    ("alignment and automatic sizes", "[position:relative;width:300px;height:200px|[position:absolute;inset:$1;place-self:$2|[width:60px;height:35px|]]]", "0~center", "10px 20px~end", "0~stretch", "0~start", "0 auto auto 0~center", "auto 0~center", "0~normal"),
    ("static position and alignment", "[position:relative;width:300px;height:200px;$1|[height:25px|][position:absolute;width:60px;height:35px;$2|]]", "align-content:center~", "align-content:end~", "~align-self:end", "~justify-self:center", "justify-items:center~", "align-content:center~align-self:center"),
    ("justify-self of a block", "[width:300px;$1|[width:60px;height:20px;$2|]]", "~justify-self:center", "~justify-self:end", "justify-items:center~", "~justify-self:stretch;width:auto"),
    ("*overflow", "[width:150px;height:100px;padding:10px 20px 30px 40px;border:3px solid;overflow:$|[width:90px;height:60px;margin:5px 5px 25px|][width:210px;height:70px|]]", "visible", "hidden", "auto", "scroll", "clip", "scroll hidden"),
    ("scroll size", "[width:150px;height:100px;overflow:auto;padding:7px;position:relative|[$|[height:20px;width:20px|]]]", "height:180px;margin-bottom:33px", "width:180px;margin-right:33px;height:30px", "position:absolute;top:140px;left:170px;width:30px;height:30px", "position:relative;top:120px;width:30px;height:30px",
     "position:absolute;top:-40px;left:-50px;width:60px;height:60px", "transform:translate(140px,90px);width:30px;height:30px", "width:30px;height:30px;transform:rotate(45deg) scale(5)", "height:300px;overflow:hidden", "position:fixed;top:300px;left:400px;width:30px;height:30px", "height:120px;visibility:hidden",
     "height:90px;padding-bottom:40px", "margin-top:150px", "position:absolute;top:160px"),
    ("scroll size of nested boxes", "[width:200px;height:90px;overflow:$1|[width:100px;height:50px;overflow:$2|[width:300px;height:140px|]]]", "auto~visible", "auto~hidden", "visible~visible", "hidden~clip", "auto~clip visible", "visible~auto"),
    ("scroll bars and room for them", "[width:150px;height:80px;$|[height:300px|]]", "overflow:scroll", "overflow:auto;scrollbar-gutter:stable", "overflow-y:scroll;scrollbar-width:thin", "overflow:auto;direction:rtl"),
    ("*transform", "[width:300px;height:200px|[width:80px;height:50px;margin:20px;transform:$|[width:50%;height:50%;margin:3px|]]]", "translate(10px,20%)", "translateX(-50%)", "scale(1.5)", "scale(-1,.5)", "rotate(90deg)", "rotate(30deg)", "skewX(20deg)", "matrix(1,.2,.3,1,10,20)", "translate(10px) rotate(45deg)",
     "rotate(45deg) translate(10px)", "scale(0)", "translate3d(5px,6px,7px)", "rotateY(60deg)", "perspective(200px) rotateX(40deg)", "translateX(calc(50% + 3px))"),
    ("other ways to transform", "[width:300px;height:200px;$1|[width:80px;height:50px;$2|[width:20px;height:20px|]]]", "~translate:10px 20%", "~rotate:90deg", "~scale:2 .5", "~translate:10px;rotate:45deg;scale:2;transform:translateX(5px)", "~transform:rotate(90deg);transform-origin:0 0", "~transform:scale(2);transform-origin:right 10px",
     "~transform:rotate(30deg);transform-origin:20% 80%", "transform:scale(2)~transform:rotate(45deg)", "transform:rotate(90deg);transform-origin:50% 100px~position:relative;top:10px", "perspective:300px~transform:translateZ(50px)", "perspective:300px;perspective-origin:0 0~transform:rotateY(50deg)",
     "transform:scale(.5)~position:fixed;top:10px;left:20px", "~transform:translate(3px);border:5px solid;box-sizing:border-box;padding:4px"),
    ("transform does not move the others", "[transform:$;height:40px;margin-bottom:15px|][height:20px;position:relative|[position:absolute;top:100%;height:9px;width:9px|]]", "translateY(100px)", "scale(3)", "rotate(45deg)"),
    ("fixed", "[height:40px|][position:fixed;$|[height:20px;width:30px|]][height:900px|]", "right:10px;bottom:20px", "inset:0", "top:10%;left:10%;width:50%;height:50%", "width:50px", "inset:0;margin:auto;width:200px;height:100px", "right:0;width:20vw;top:0;height:100vh", "left:0;top:auto"),
    ("too large for its page", "[position:absolute;$;width:50px;height:50px|]", "left:1200px;top:900px", "right:-200px;top:10px", "left:-80px;top:-60px"),
    ("rounding of positions", "[position:relative;width:300.4px;height:90.6px;margin:$ 0 0 $|[position:absolute;inset:.3px .7px .4px .6px;border:1px solid|][position:absolute;left:33.33%;width:33.33%;top:10.5px;height:10.5px|][position:absolute;right:0;width:calc(100%/3);height:7.5px|]]", "0", ".25px", ".5px"),
]

# Whole pages, where html, body, the mode or old attributes decide.
WHOLE_4A = {
    "margins of body and html collapse": "<!DOCTYPE html><html style='margin:7px 0'><body style='margin:20px 10px'><div style='margin:35px 0;height:40px'></div>",
    "html with a border": "<!DOCTYPE html><html style='border:3px solid;padding:5px;margin:11px'><body><div style='margin:35px 0;height:40px'></div>",
    "percent heights down to body": "<!DOCTYPE html><style>html,body{height:100%}body{margin:0}</style><div style='height:50%;padding:3px'><div style='height:50%'></div></div>",
    "percent height of a body without a height": "<!DOCTYPE html><div style='height:50%'><div style='height:23px'></div></div>",
    "min-height of body": "<!DOCTYPE html><body style='min-height:100vh;margin:0;padding:9px'><div style='height:50%'></div><div style='height:12px'></div>",
    "a sideways body": "<!DOCTYPE html><body style='writing-mode:vertical-rl;margin:10px 20px'><div style='width:40px;margin:0 9px'></div><div style='width:900px;height:50px'></div>",
    "a sideways html": "<!DOCTYPE html><html style='writing-mode:vertical-lr'><body><div style='width:40px'></div><div style='width:70px;height:50%'></div>",
    "a right-to-left body": "<!DOCTYPE html><body dir=rtl style='margin:5px 30px 5px 10px'><div style='width:100px;height:20px;padding:4px'></div><div style='width:900px;height:20px'></div>",
    "quirks: body fills the window": "<body><div style='height:20px'></div>",
    "quirks: percent height without a height above": "<body><div><div style='height:50%'><div style='height:25%;width:30px'></div></div></div>",
    "quirks: percent height and body margins": "<body style='margin:13px 7px 17px'><div style='height:100%'></div>",
    "quirks: a margin at the top": "<body><p style='height:20px'></p><div><p style='height:20px'></p></div>",
    "nearly standard mode": "<!DOCTYPE html PUBLIC '-//W3C//DTD XHTML 1.0 Transitional//EN' 'x'><body><div style='height:50%'><div style='height:20px'></div></div>",
    "old attributes of body": "<!DOCTYPE html><body leftmargin=30 topmargin=12 rightmargin=44 bottommargin=5><div style='height:20px'></div>",
    "marginwidth of body": "<!DOCTYPE html><body marginwidth=25 marginheight=33><div style='height:20px'></div>",
    "hr and its attributes": "<!DOCTYPE html><body><hr><hr width=200><hr width=50% align=left><hr width=50% align=right><hr size=9><hr size=1><hr noshade size=6><hr color=red size=7><hr style='width:90px;height:4px'>",
    "align moves blocks": "<!DOCTYPE html><body><div align=center><div style='width:100px;height:20px'></div><p style='width:50%;height:10px'></p></div><div align=right><div style='width:100px;height:20px'></div></div><center><div style='width:70px;height:20px'></div></center>",
    "default margins": "<!DOCTYPE html><body><h1></h1><h2 style='height:9px'></h2><h3 style='height:9px'></h3><h4 style='height:9px'></h4><h5 style='height:9px'></h5><h6 style='height:9px'></h6><p style='height:9px'></p><blockquote style='height:9px'></blockquote>"
                       "<figure style='height:9px'></figure><dl><dt style='height:9px'></dt><dd style='height:9px'></dd></dl><pre style='height:9px'></pre><ul><ul style='height:9px'></ul></ul><fieldset hidden></fieldset><address style='height:9px'></address>",
}
WHOLE_4B = {
    "absolute boxes without a containing block": "<!DOCTYPE html><html style='margin:9px;border:2px solid'><body style='margin:30px'><div style='position:absolute;right:10px;bottom:20px;width:30px;height:40px'></div><div style='position:absolute;width:50%;height:50%'></div><div style='height:900px'></div>",
    "body as the containing block": "<!DOCTYPE html><body style='position:relative;margin:30px;padding:5px'><div style='position:absolute;right:10px;bottom:20px;width:30px;height:40px'></div><div style='height:70px'></div>",
    "overflow of body goes to the window": "<!DOCTYPE html><body style='overflow:hidden;height:100px;margin:15px'><div style='height:900px;width:1100px'></div>",
    "overflow of html and body": "<!DOCTYPE html><html style='overflow:auto'><body style='overflow:auto;height:100px;margin:15px'><div style='height:900px;width:1100px'></div>",
    "a transform on html": "<!DOCTYPE html><html style='transform:translate(10px,20px)'><body><div style='position:fixed;right:5px;bottom:6px;width:20px;height:30px'></div><div style='height:50px'></div>",
    "a transform on body": "<!DOCTYPE html><body style='transform:scale(.5)'><div style='position:fixed;right:5px;bottom:6px;width:20px;height:30px'></div><div style='height:50px'></div>",
    "quirks: absolute boxes and percent": "<body><div style='position:absolute;top:10px;left:20px;width:80px'><div style='height:50%'><div style='height:30px'></div></div></div><div style='position:relative'><div style='position:absolute;height:50%;width:50%'></div></div>",
    "an absolute html": "<!DOCTYPE html><html style='position:absolute;left:10px;top:20px;padding:3px'><body><div style='width:100px;height:50px'></div>",
}

AHEM = "@font-face{font-family:Ahem;src:url(Ahem.ttf)}body{font:20px/1 Ahem}"
LATER = [
    ("lines", "[width:$|XXX XX XXXX X XX]", "100px", "min-content", "max-content", "fit-content", "61px"),
    ("*a paragraph between margins", "[margin:15px;width:220px;height:200px|XX XXX[margin:10px;padding:2px|XXXX XX X]X]"),
    ("inline box over lines", "[width:130px|XX <span style='padding:0 5px;border:1px solid'>XXX XXXX X</span> XX]"),
    ("thirds in a row of inline blocks", "[width:$;font-size:0|<style>i{display:inline-block;width:calc(100%/3);height:10px}</style><i></i><i></i><i></i>]", "100px", "200px", "317px", "500.5px"),
    ("thirds in a row of floats", "[width:$|[float:left;width:33.3333%;height:10px|][float:left;width:33.3333%;height:10px|][float:left;width:33.3333%;height:10px|]]", "100px", "200px", "317px", "500.5px"),
    ("clearance stops a margin", "[width:200px|[float:left;height:$1;width:50px|][margin-top:$2;clear:both;height:20px|]][height:9px|]", "40px~10px", "40px~70px", "40px~-10px"),  # not a float without height: the browsers differ, and CSS 2 does not say it clearly
    ("clearance in an empty box", "[height:10px;margin-bottom:12px|][|[float:left;height:30px;width:50px|][clear:left;margin:20px 0 25px|]][height:9px|]"),
    ("a new context beside a float", "[width:200px|[float:left;height:40px;width:70px|][display:flow-root;height:20px;width:$|]]", "auto", "100px", "150px", "100%"),
    ("static position in a line", "[position:relative;width:200px|XXX[position:absolute;width:20px;height:10px|] XX<span style='position:absolute'>X</span>X]"),
    ("sizes in glyphs", "[width:$;height:20px|]", "5ch", "3em", "2ex", "4lh", "1ic"),
    ("scroll size of text", "[width:90px;height:30px;overflow:auto;white-space:$|XXX XXXX XXX XX]", "normal", "nowrap"),
]


def add(group, name, html, size=WINDOW, ask=None):
    CASES.append(Case(group, name, html, size, ask))


def divs(text):
    return re.sub(r"\[([^|\[\]]*)\|", r'<div style="\1">', text).replace("]", "</div>")


def rules(group, listed, css=""):
    for name, text, *values in listed:
        for turn in TURNS if name[0] == "*" else TURNS[:1]:
            for value in values or [""]:
                filled = text
                for i, part in enumerate(value.split("~"), 1):
                    filled = filled.replace(f"${i}", part)
                body = divs(filled.replace("$", value))
                if turn:
                    body = f'<div style="{turn};width:500px;height:400px;border:3px solid">{body}</div>'
                add(group, ": ".join(filter(None, [name.strip("*"), value, turn])), f"<!DOCTYPE html><style>{css}body{{margin:0;padding:9px 13px 5px 17px}}</style>{body}")


def insets():
    """Every inset given or automatic, with and without a size, for four boxes on each page."""
    for turn in TURNS:
        for n in range(8):
            across = ("left:21px;" if n & 1 else "") + ("right:32px;" if n & 2 else "") + ("width:70px;" if n & 4 else "")
            boxes = "".join(f"[position:absolute;{across}{down}|[width:45px;height:15px|]]" for down in ("", "top:12px", "bottom:23px;height:31px", "top:12px;bottom:23px"))
            add("4b", f"insets: {across or 'none across'} {turn}", "<!DOCTYPE html>" + divs(f"[margin:10px;width:300px;height:200px;padding:7px 5px 3px 9px;border:2px solid;position:relative;{turn}|[height:16px;width:16px|]{boxes}]"))


# --- 4. generated trees ---

LENGTHS = "0|7px|23px|60px|110px|12.5px|10%|33.3%|75%|100%|calc(50% - 9px)".split("|")
FITS = KEYWORDS[:3]  # "stretch" has rules of its own above: Firefox lacks most of it, and it would hide every other difference here
SPACES = "0|5px|14px|-8px|-21px|3.25px|6%".split("|")
PADS = "0|0|4px|11px|2.75px|4%".split("|")
RANDOM_4A = {  # property: (how often, values)
    "width": (.4, LENGTHS + FITS), "height": (.45, LENGTHS + FITS), "min-width": (.12, LENGTHS + FITS), "max-width": (.12, LENGTHS + FITS), "min-height": (.12, LENGTHS), "max-height": (.12, LENGTHS),
    "margin": (.6, SPACES), "padding": (.3, PADS), "border": (.2, ["1px solid", "4px solid", "0 solid"]), "box-sizing": (.25, ["border-box"]), "aspect-ratio": (.08, ["2", "1/3", "auto 3/2"]),
    "display": (.15, ["flow-root", "flow-root", "contents", "none"]), "writing-mode": (.1, ["vertical-rl", "vertical-lr", "horizontal-tb"]), "direction": (.12, ["rtl", "ltr"]), "overflow": (.06, ["hidden"]), "align-content": (.05, ["center", "end"]),
}
INSETS = "0|9px|26px|-13px|15%|50%|auto".split("|")
RANDOM_4B = {k: (often * .7, values) for k, (often, values) in RANDOM_4A.items()} | {
    "position": (.55, ["absolute", "absolute", "relative", "relative", "fixed", "sticky"]), "top": (.3, INSETS), "left": (.3, INSETS), "right": (.3, INSETS), "bottom": (.3, INSETS), "overflow": (.15, ["hidden", "auto", "scroll", "clip"]),
    "transform": (.15, ["translate(5px,20%)", "scale(1.5)", "rotate(90deg)", "rotate(20deg)"]), "transform-origin": (.05, ["0 0", "20% 90%"]), "align-self": (.08, ["center", "end", "start"]),
    "will-change": (.04, ["transform"]), "contain": (.04, ["layout", "paint"]),
}


def tree(r, values, depth=0):
    style = []
    for name, (often, choices) in values.items():
        if r.random() < often:
            value = r.choice(choices)
            if name in ("margin", "padding"):
                value = " ".join(["auto" if name == "margin" and i % 2 and r.random() < .3 else r.choice(choices) for i in range(4)])
            style.append(f"{name}:{value}")
    children = "".join(tree(r, values, depth + 1) for _ in range(r.choice([(1, 2), (0, 1, 2), (0, 0, 1), (0,)][depth])))
    # A leaf mostly gets a size of its own, or most trees would be flat.
    if not children and r.random() < .8:
        style += [f"width:{r.randint(8, 90)}px"] * (r.random() < .5) + [f"height:{r.randint(6, 70)}px"]
    return f"\n{'  ' * depth}[{';'.join(style)}|{children}]"


def generated(group, values, count):
    for n in range(count):
        r = random.Random(f"{group} {n}")
        quirks = "" if r.random() < .05 else "<!DOCTYPE html>"
        outer = r.choice(["", "", "height:300px", "direction:rtl", "writing-mode:vertical-rl;height:350px"])
        add(group, f"page {n}", f"{quirks}<style>body{{margin:{r.choice(['0', '8px', '20px 5%'])}}}</style>" + divs(f"[width:{r.choice([240, 377, 500])}px;{outer};border:2px solid|{tree(r, values)}{tree(r, values)}]"))


# --- 5. the command, as an agent uses it ---

SHOP = """<!DOCTYPE html><style>body{margin:0;padding:12px 4%}main{position:relative}.list{height:150px;width:70%;overflow:auto;border:2px solid;padding:6px}.item{height:44px;margin:0 0 9px;padding:5px}
.item a,.item b{display:block;height:15px;width:60%}.inner{height:60px;width:200px;overflow:scroll;margin-top:14px}.inner p{height:33px;width:260px;margin:8px}#total{position:absolute;right:0;top:20px;width:20%;height:40px}
.turn{transform:rotate(90deg) scale(.5);width:120px;height:60px;margin:10px}.turn span{display:block;height:20px;width:50%}.pin{position:fixed;right:10px;bottom:10px;width:80px;height:30px}[hidden]{display:none}.gone{display:none}</style>
<header id=top class="bar dark"><h1 style="height:30px">Shop</h1></header><main id=main data-page=shop><div class="list big" role=list><div class="item first" id=item-1 data-sku="a 1"><a href="https://a.example/x.pdf">Pen</a><b>Two</b></div>
<div class="item sale" data-sku=b2><a href="/local">Ink</a><b lang=de>Drei</b></div><div class=item id="3rd"><a name=x>Cap</a></div><div class="inner"><p>One</p><p class=sale>Two</p><p>Three</p></div></div>
<div id=total class="box a:b">Sum</div><div class=turn><span>Left</span><span class="sale last">Right</span></div><section hidden>Not here</section><section class=gone><p>Nor here</p></section><div class=empty style="height:7px"></div></main><div class=pin>Help</div>"""
SELECTORS = r"""* | body | html | #total | #item-1 | .item | div.item.sale | DIV | .list .sale | .list > .item | .item + .item | .item ~ .inner | h1, .pin, #total | .pin, h1 | [data-sku] | [data-sku="a 1"] | [data-sku=b2] | [href^="https:"] | a[href$=".pdf"] | a[href*=example]
| [class~=sale] | [lang|=de] | [role="LIST" i] | .item:first-child | .item:nth-child(2) | p:nth-child(odd) | p:last-child | p:nth-of-type(2n+1) | span:last-of-type | div:not(.item) | :is(h1, b) | :where(#main) .sale | .item:has(b) | main > :has(> p) | .empty:empty | :root
| a:link | a:any-link | #\33 rd | [id="3rd"] | .a\:b | section | section p | [hidden] | .turn span | .inner p | main *:only-child | .item:nth-last-child(-n+2) | p:nth-child(1 of .sale)""".replace("\n", " ")
SELECTORS = [s.strip() for s in re.split(r" \| ", SELECTORS)]


def commands():
    for selector in SELECTORS:
        add("command", f"boxes PAGE '{selector}'", SHOP, (1000, 800), selector)
    for size in (375, 700), (1440, 900), (200, 200):
        for name, page in ("the shop", SHOP), ("the board", BOARD), ("the report", REPORT):
            add("command", f"boxes of {name} at {size[0]} by {size[1]}", page, size, "*")
    add("command", "a sheet of 90 selectors", SHOP, (1000, 800), ",".join(f".n{i}" for i in range(89)) + ",.item")


# --- asking and judging ---

EDGES = "rectX", "rectY", "rectWidth", "rectHeight"
WHOLE = "offsetLeft offsetTop offsetWidth offsetHeight clientLeft clientTop clientWidth clientHeight scrollWidth scrollHeight".split()
STYLES = "display marginTop marginRight marginBottom marginLeft paddingTop paddingRight paddingBottom paddingLeft".split()
READ = """([edges, whole, styles, selector]) => [...document.querySelectorAll(selector)].map(e => {
  const r = e.getBoundingClientRect(), s = getComputedStyle(e), drawn = e.getClientRects().length > 0;
  if (whole.length == 0) return {tag: e.localName, id: e.id, class: e.getAttribute('class') || '', text: e.textContent.replace(/[ \\t\\n\\f\\r]+/g, ' ').trim().slice(0, 80).trim(),
    box: drawn ? {x: r.x + scrollX, y: r.y + scrollY, width: r.width, height: r.height} : null};
  const o = {tag: e.localName, drawn, rectX: r.x + scrollX, rectY: r.y + scrollY, rectWidth: r.width, rectHeight: r.height};
  for (const k of whole) o[k] = e[k] ?? null;
  for (const k of styles) o[k] = s[k];
  return o;
})"""


def browser_answers(browser, cases, css=""):
    base = serve(PAGES)

    async def visit(tab, n):
        case = cases[n]
        await tab.set_viewport_size({"width": case.size[0], "height": case.size[1]})
        answer = await tab.goto(base + file_of(n))
        if answer.status != 200:  # two error pages are equal too, for example when a second run has emptied the folder
            raise OSError(f"status {answer.status}")
        if css:
            await tab.evaluate("css => { const s = new CSSStyleSheet(); s.replaceSync(css); document.adoptedStyleSheets = [s]; }", css)
        for _ in range(100):  # with scripts off Firefox settles no promise, so the state is asked again and again
            if await tab.evaluate("document.body.offsetHeight >= 0 && document.fonts.status") == "loaded":
                break
            await asyncio.sleep(0.05)
        return await tab.evaluate(READ, [EDGES, [] if case.ask else WHOLE, STYLES, case.ask or "*"])
    got, _ = asyncio.run(in_browser(browser, list(cases), visit, size=WINDOW, scripts=False))
    return got


def our_answers(engine, cases):
    program, got = Program(engine, PAGES), {}
    for n, case in cases.items():
        width, height = case.size
        if case.ask:
            out = program.run("boxes", os.path.join(PAGES, file_of(n)), case.ask, "--width", str(width), "--height", str(height))
            try:
                got[n] = json.loads(out)
            except (TypeError, ValueError):
                got[n] = None
        else:
            got[n] = program.ask({"kind": "boxes", "page": file_of(n), "width": width, "height": height}, 30)
    program.stop()
    return got


def zeros(truth):
    """The right elements, the right words, and no layout at all."""
    def flat(b):
        return {k: v and dict.fromkeys(v, 0) if k == "box" else v if k in ("tag", "id", "class", "text", "drawn", "display") else "0px" if k in STYLES else v and 0 for k, v in b.items()}
    return {n: [flat(b) for b in boxes] for n, boxes in truth.items()}


def number(value):
    try:
        return float(value[:-2] if isinstance(value, str) and value.endswith("px") else value)
    except (TypeError, ValueError):
        return None


def differs(case, want, got):
    """What is wrong as (kind, words), or None. Places and sizes are looked at first in all boxes, so a page named for its margins or its scroll
    sizes has every box in place."""
    if want is None:
        return "no page", "Chromium did not open it"
    if not isinstance(got, list):
        return "no boxes", "no answer"
    names = lambda boxes: [b.get("tag") if isinstance(b, dict) else None for b in boxes]
    if names(want) != names(got):
        return "elements", f"{len(want)} in Chromium, {len(got)} here"
    near = 1 if case.group == "later" else 0.5
    if case.ask:
        if any(not isinstance(b.get("box"), (dict, type(None))) for b in got):
            return "elements", "a box is not an object"
        want, got = ([{**b, **(b.get("box") or {}), "drawn": bool(b.get("box"))} for b in boxes] for boxes in (want, got))
        edges, words, others = ("x", "y", "width", "height"), ("id", "class", "text", "drawn"), ()
    else:
        edges, words, others = EDGES, ("drawn", "display"), (("offset and client", WHOLE[:8]), ("margin and padding", STYLES[1:]), ("scroll", WHOLE[8:]))
    fractions = any(b[k] % 1 for b in want for k in edges if number(b.get(k)) is not None)
    slack = 1 if fractions and not case.name.startswith("rounding") else 0
    for kind, keys in ("words", words), ("place and size", edges), *others:
        for i, (w, g) in enumerate(zip(want, got)):
            for key in keys:
                a, b = w.get(key), g.get(key)
                x, y = number(a), number(b)
                if kind == "words" or x is None or y is None:
                    right = a == b
                else:
                    right = abs(x - y) <= (near if keys in (edges, STYLES[1:]) else slack) + 1e-3
                if not right:
                    return kind, f"box {i} {w['tag']} {key} is {a if x is None else round(x, 3)}, here {b if y is None else round(y, 3)}"
    return None


def file_of(n):
    return f"{CASES[n].group}-{n}.html"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--css", default="", help="extra style for a browser engine, to break pages on purpose")
    ap.add_argument("--fails", action="store_true", help="print only what fails")
    ap.add_argument("groups", nargs="*")
    args = ap.parse_args()
    real()
    rules("4a", BLOCKS)
    for name, html in WHOLE_4A.items():
        add("4a", name, html)
    rules("4b", POSITIONED)
    insets()
    for name, html in WHOLE_4B.items():
        add("4b", name, html)
    generated("random-4a", RANDOM_4A, 300)
    generated("random-4b", RANDOM_4B, 300)
    commands()
    rules("later", LATER, AHEM)
    known = list(dict.fromkeys(c.group for c in CASES))
    if set(args.groups) - set(known):
        ap.error(f"the groups are {', '.join(known)}")
    wanted = args.groups or known[:-1]
    cases = {n: c for n, c in enumerate(CASES) if c.group in wanted}
    shutil.rmtree(PAGES, ignore_errors=True)
    os.makedirs(PAGES)
    shutil.copy(DATA / "layout/pages/fonts/Ahem.ttf", PAGES)
    for n, case in cases.items():
        with open(f"{PAGES}/{file_of(n)}", "w") as f:
            f.write(case.html)
    truth = browser_answers("chromium", cases)
    ours = zeros(truth) if args.engine == "zeros" else browser_answers(args.engine, cases, args.css) if args.engine in BROWSERS else our_answers(args.engine, cases)
    counts, kinds = {g: [0, 0] for g in wanted}, collections.Counter()
    for n, case in cases.items():
        wrong = differs(case, truth.get(n), ours.get(n))
        counts[case.group][0] += not wrong
        counts[case.group][1] += 1
        kinds[wrong and wrong[0]] += 1
        if wrong or not args.fails:  # all of them, since known.py counts the lines
            print(ink("FAIL", ERROR) if wrong else ink("ok  ", DONE), f"[live Chromium] {case.group}: {case.name}" + (f": {wrong[1]} ({file_of(n)})" if wrong else ""))
    good, total = map(sum, zip(*counts.values()))
    print(table("blocks", [(g, f"{a} of {b}") for g, (a, b) in counts.items()] + [("all", f"{good} of {total}")]))
    if good < total:
        print(table("wrong first in", [(k, str(v)) for k, v in kinds.most_common() if k]))
    return good < total or not total


if __name__ == "__main__":
    sys.exit(main())
