"""Held checks for phase 7a: grids, against live Chromium.

  grid.py [--engine CMD|chromium|firefox|zeros|blocks] [--css CSS] [--fails] [GROUP ...]

Groups: real, rules, subgrid, nested, random, mixed. No group: all of them. "subgrid" belongs to phase 9 and is no gate for 7a.
"mixed" puts grids, flexboxes, tables, floats and blocks into each other. The deep pages of "nested" are 20 to 30 levels deep: an engine that does
not keep results does not end there. It has 30 seconds, twice, for a page that takes Chromium a few milliseconds.
Pages stay in tmp/grid/pages. The options, the engines and how a page is judged are those of flex.py.
Source of truth: live Chromium, scripts off, on every check. Firefox agrees on 92 of 100 rules and on half of the grids of "random". It does not
finish the page that is 20 grids of alternating directions deep in 2 minutes, so ask it group by group and leave out "nested".
"""
import random, re, sys

import blocks, flex
from blocks import CASES, FITS, add
from flex import ALIGN, BASE, SHEET, SPREAD
from flow import FLAT, styled

# --- 1. whole documents, as a person or an agent writes them ---

DASHBOARD = BASE + """body{display:grid;grid-template-columns:200px 1fr;grid-template-rows:auto 1fr;min-height:100vh}header{grid-column:1/-1;padding:12px 20px;border-bottom:1px solid #ddd;display:flex;justify-content:space-between}nav{padding:16px;border-right:1px solid #ddd}nav a{display:block;padding:6px}
main{padding:20px;display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:16px;align-content:start}.tile{border:1px solid #ccc;border-radius:8px;padding:14px;display:grid;gap:4px}.tile b{font-size:28px;line-height:1.1}.wide{grid-column:span 2}.tall{grid-row:span 2}.full{grid-column:1/-1}.bars{display:grid;grid-template-columns:auto 1fr auto;gap:6px 10px;align-items:center}
.bars i{height:10px;background:#86f;display:block}@media(max-width:800px){main{grid-template-columns:repeat(2,minmax(0,1fr))}}@media(max-width:500px){body{grid-template-columns:1fr;grid-template-rows:auto auto 1fr}nav{border:0}main{grid-template-columns:1fr}.wide{grid-column:auto}}</style></head><body><header><b>Harbour</b><span>25 December</span></header>
<nav><a href=#>Overview</a><a href=#>Boats and crews</a><a href=#>Money</a></nav><main><div class=tile>Boats<b>128</b><small>+3 since Monday</small></div><div class=tile>At sea<b>41</b></div><div class=tile>Late<b>2</b><small>Marie, Else</small></div><div class=tile>Income<b>12,408.50</b></div>
<div class="tile wide tall"><h3>Tides of the week</h3><div class=bars><span>Mon</span><i style="width:70%"></i><span>3.1 m</span><span>Tuesday</span><i style="width:40%"></i><span>1.8 m</span><span>Wed</span><i style="width:95%"></i><span>4 m</span></div></div><div class="tile wide">Next ferry leaves at half past nine from the northern pier, if the fog lifts.</div><div class=tile>Wind<b>5</b></div><div class=tile>Rain<b>0</b></div><div class="tile full"><pre style="overflow:auto;margin:0">harbour list --all --sort=name --format=table --columns=name,length,price,captain,home,built,next-departure | less</pre></div></main></body></html>"""
AREAS = BASE + """.page{display:grid;grid-template:"head head head" auto "nav main side" 1fr "foot foot foot" 60px / 160px minmax(0,1fr) 200px;min-height:100vh;gap:10px}header{grid-area:head;padding:16px;background:#eee}main{grid-area:main}nav{grid-area:nav}aside{grid-area:side;align-self:start;border:1px solid;padding:10px}footer{grid-area:foot;display:grid;place-items:center;background:#eee}
nav ul{list-style:none;margin:0;padding:10px}@media(max-width:700px){.page{grid-template:"head" "main" "side" "nav" "foot"/1fr}}</style></head><body><div class=page><header>A page with named places</header><nav><ul><li>First</li><li>Second and longer</li></ul></nav><main><h1>Where everything has its name</h1><p>The areas move when the window is small, and the order of the source stays.</p><p>A second paragraph, short.</p></main><aside>Notes on the side, which are as tall as they need to be.</aside><footer>The end</footer></div></body></html>"""
PHOTOS = BASE + """main{padding:16px}.wall{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));grid-auto-rows:120px;grid-auto-flow:dense;gap:8px}.wall figure{margin:0;overflow:hidden;position:relative}.wall img{width:100%;height:100%;object-fit:cover;display:block}.wall .w{grid-column:span 2}.wall .h{grid-row:span 2}figcaption{position:absolute;left:0;right:0;bottom:0;padding:4px 8px;font-size:13px}
.strip{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:12px;margin-top:20px}.strip div{border:1px solid;padding:8px}</style></head><body><main><h1>Boats</h1><div class=wall>""" + "".join(f"<figure class='{c}'><img src=pic.png alt=''><figcaption>Boat {n}</figcaption></figure>" for n, c in enumerate(["", "w", "", "h", "", "w h", "", "", "w", "", "h", "", ""])) + """</div><div class=strip><div>Three photographers</div><div>Two summers, one very cold winter and a borrowed camera</div></div></main></body></html>"""
PRICES = BASE + """.plans{display:grid;grid-template-columns:repeat(3,1fr);max-width:900px;margin:30px auto;align-items:end}.plan{border:1px solid #ccc;padding:20px;display:grid;grid-template-rows:auto auto 1fr auto;row-gap:12px;text-align:center}.plan.best{padding-block:36px;border-width:3px}.plan h2{margin:0}.plan .cost{font-size:40px;line-height:1}.plan .cost small{font-size:14px}.plan ul{margin:0;padding:0 0 0 18px;text-align:left}
.plan button{justify-self:center;padding:8px 24px}.compare{display:grid;grid-template-columns:minmax(120px,max-content) repeat(3,1fr);max-width:900px;margin:auto}.compare>*{padding:6px 10px;border-bottom:1px solid #ddd}.compare .n{text-align:right}@media(max-width:600px){.plans{grid-template-columns:1fr;gap:16px;padding:0 16px}}</style></head><body><div class=plans>
<div class=plan><h2>Rower</h2><div class=cost>0 <small>a month</small></div><ul><li>One boat</li><li>No harbour</li></ul><button>Start</button></div><div class="plan best"><h2>Sailor</h2><div class=cost>12 <small>a month</small></div><ul><li>Five boats</li><li>A place in the harbour from May to October</li><li>Tides by mail</li></ul><button>Try it for a month</button></div><div class=plan><h2>Fleet</h2><div class=cost>480 <small>a month</small></div><ul><li>Any number of boats</li></ul><button>Write to us</button></div></div>
<div class=compare><b>What you get</b><b>Rower</b><b>Sailor</b><b>Fleet</b><span>Boats</span><span class=n>1</span><span class=n>5</span><span class=n>no limit</span><span>Weather warnings on the phone</span><span class=n>-</span><span class=n>daily</span><span class=n>hourly</span></div></body></html>"""
FORM = BASE + """form{display:grid;grid-template-columns:max-content minmax(0,1fr);gap:12px 16px;max-width:560px;margin:20px auto;padding:0 16px;align-items:baseline}form h2{grid-column:1/-1;margin:0}label{text-align:right}input,textarea{width:100%;padding:6px;font:inherit}.check{grid-column:2;display:grid;grid-template-columns:auto 1fr;gap:8px}.check input{width:auto}.two{display:grid;grid-template-columns:2fr 1fr;gap:12px}
.actions{grid-column:1/-1;justify-self:end;display:grid;grid-auto-flow:column;gap:8px}.hint{grid-column:2;font-size:13px;margin-top:-8px}@media(max-width:480px){form{grid-template-columns:1fr}label{text-align:left}.check,.hint{grid-column:1}}</style></head><body><form><h2>A place in the harbour</h2><label>Name</label><input><label>Where the boat lies now</label><div class=two><input><input></div><span class=hint>Town and pier. Leave the pier empty if there is none.</span>
<label>Notes</label><textarea rows=3></textarea><div class=check><input type=checkbox><span>I know the rules of the harbour, and I pay when the season starts.</span></div><div class=actions><button>Save for later</button><button>Send</button></div></form></body></html>"""
ARTICLE = BASE + """article{display:grid;grid-template-columns:[full-start] minmax(16px,1fr) [wide-start] minmax(0,120px) [text-start] minmax(0,560px) [text-end] minmax(0,120px) [wide-end] minmax(16px,1fr) [full-end]}article>*{grid-column:text}article>.wide{grid-column:wide;margin:16px 0}article>.full{grid-column:full}.full img{width:100%;height:240px;object-fit:cover;display:block}
blockquote{margin:0;padding:16px 24px;border-left:4px solid}.pair{display:grid;grid-template-columns:1fr 1fr;gap:20px}aside{grid-column:text-end/full-end!important;font-size:13px;padding:0 12px}h1{font-size:34px;line-height:1.2}</style></head><body><article><h1>The night the lighthouse went dark</h1><p>Nobody noticed at first. The keeper had gone home at four, and the lamp was supposed to look after itself.</p><aside>The keeper retired in 1987.</aside><div class=full><img src=pic.png alt=""></div>
<p>By midnight there were three boats on the sand, all of them with crews who swore that the light had been there a minute ago.</p><blockquote class=wide>We steered by the smell of the bakery.</blockquote><div class="wide pair"><p>The first boat was the Marie.</p><p>The second was a ferry, with a brass band on the upper deck that went on playing.</p></div><p>The lamp came back at dawn.</p></article></body></html>"""
CARDS = """<!DOCTYPE html><html><body style="font-family:Georgia;margin:24px"><h2>Run report</h2><div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(180px,1fr));gap:12px"><div style="border:1px solid;padding:10px"><div style="font-size:32px">97%</div>checks passed</div><div style="border:1px solid;padding:10px"><div style="font-size:32px">3</div>failed since yesterday</div>
<div style="border:1px solid;padding:10px"><div style="font-size:32px">1,204,117</div>boxes compared</div></div><dl style="display:grid;grid-template-columns:auto 1fr;gap:4px 16px;margin-top:20px"><dt>Run</dt><dd style="margin:0">2026-12-25, on a busy machine</dd><dt>Reference browser</dt><dd style="margin:0">Chromium 159 with scripts off, and the same bytes for both</dd><dt>Time</dt><dd style="margin:0">8 min</dd></dl></body></html>"""
DOCUMENTS = {"dashboard": DASHBOARD, "named areas": AREAS, "photo wall": PHOTOS, "prices": PRICES, "two column form": FORM, "article": ARTICLE, "plain report": CARDS}

# --- 2. one rule at a time, written as in blocks.py and flex.py ---
# "G" is display:grid and «a» a line name, because the notation has its own use for brackets. i, b and u are items of 30 by 20, 50 by 35 and 20 by 10.

TRACKS = """100px 50px|1fr 2fr|auto auto|auto 1fr|min-content max-content|minmax(50px,1fr) 100px|minmax(min-content,80px) 1fr|minmax(10%,max-content) minmax(0,1fr)|fit-content(60px) auto|fit-content(30%) 1fr|10% 20%|calc(50% - 20px) auto|repeat(3,1fr)|repeat(2,20px 1fr)|repeat(3,minmax(0,1fr))
|minmax(100px,50px) auto|0 1fr|none|1fr|minmax(auto,60px) minmax(auto,max-content)|minmax(min-content,1fr) minmax(max-content,2fr)|max-content fit-content(50px)|12.5px 33.3% auto""".replace("\n", "").split("|")
FILLS = "auto-fill,60px|auto-fit,60px|auto-fill,minmax(70px,1fr)|auto-fit,minmax(70px,1fr)|auto-fill,20px 40px|auto-fit,30%|auto-fill,minmax(50px,auto)|auto-fit,minmax(min(100%,90px),1fr)|auto-fill,fit-content(70px)|auto-fill,500px".split("|")
PLACES = """1/2|2/4|-1|-2/-1|span 2|span 2/3|2/span 2|span 2/-1|3/1|2/2|auto/3|5|-5|span 9|a|b/c|a/span b|span b|a 2|b -1|side|side-start/2|nowhere|span nowhere|3 b""".replace("\n", "").split("|")
ODD = ["auto", "start", "end", "center", "stretch", "baseline", "last baseline", "self-start", "self-end", "left", "right", "normal", "safe center", "unsafe end", "flex-start"]

GRID = [
    ("*track lists", "[G;grid-template-columns:$;width:300px;gap:5px|[|XX XXX][|X]<b></b>[|XXXX X X]<i></i>]", *TRACKS),
    ("track lists of an automatic height", "[G;grid-template-rows:$;width:100px;row-gap:5px|[|XX XXX][|X]<b></b>[|XXXX X X]<i></i>]", *TRACKS),
    ("track lists with a height", "[G;grid-template-rows:$;width:100px;height:260px|[|XX XXX][|X]<b></b>[|XXXX X X]<i></i>]", *TRACKS),
    ("track lists of an intrinsic width", "[width:250px|[G;grid-template-columns:$2;width:$1;border:1px solid|[|XX XXX][|X]<b></b>[|XXXX X X]]]", *(f"{s}~{t}" for s in FITS for t in TRACKS)),
    ("*repeating to fill", "[G;grid-template-columns:repeat($);width:310px;gap:7px|<i></i><b></b><u></u>]", *FILLS),
    ("repeating to fill, with more", "[G;grid-template-columns:$1;$2|<i></i><b></b><u></u><i></i>]", *(f"{t}~{s}" for t in ("20px repeat(auto-fill,50px) 1fr", "«a» 30px repeat(auto-fit,«b» 40px «c») «d» 30px", "repeat(2,20px) repeat(auto-fill,«x» minmax(40px,1fr))") for s in ("width:260px", "width:max-content", "min-width:200px;width:min-content", "max-width:180px", "width:220px;padding:0 9px;box-sizing:border-box;gap:10%"))),
    ("repeating to fill in rows", "[G;grid-template-rows:repeat($2);grid-auto-flow:column;$1;gap:4px|<i></i><b></b><u></u><i></i><b></b><i></i><i></i><i></i>]", *(f"{h}~{t}" for h in ("height:200px", "", "min-height:150px", "max-height:130px", "min-height:90px;max-height:170px") for t in ("auto-fill,40px", "auto-fit,40px", "auto-fill,minmax(35px,1fr)"))),
    ("a repeat that fits and is empty", "[G;grid-template-columns:repeat(auto-fit,40px);width:300px;gap:10px;justify-content:$1|$2]", *(f"{j}~{c}" for j in ("start", "center", "space-between", "stretch") for c in ("", "<i style='grid-column:3'></i>", "<i style='grid-column:2/5'></i><i style='grid-column:6'></i>", "<i style='position:absolute;grid-column:3/5'></i><i></i>"))),
    ("*shares", "[G;grid-template-columns:$;width:300px;height:60px|[|X][|XXXX][min-width:0;overflow:hidden|XXXXXXXXXXXXXXXXXXXXX][|XX]]", ".5fr", ".2fr .3fr", ".1fr .1fr 50px", "0fr 1fr", "0fr 0fr", "1fr 1000fr", "minmax(150px,1fr) 1fr 1fr", "minmax(0,.4fr) .4fr", "1fr 1fr 1fr", "2.5fr 1.5fr 20%", "minmax(200px,1fr) minmax(200px,1fr)", "minmax(0,1fr) auto minmax(0,1fr)"),
    ("shares without a size", "[$2|[G;grid-template-columns:$1|[|X][|XXXX][grid-column:span 2|XX XXX XX]]]", *(f"{t}~{w}" for t in ("1fr 1fr", "1fr 3fr", ".3fr .3fr", "0fr 1fr", "minmax(20px,1fr) minmax(90px,2fr)", "1fr auto") for w in ("float:left", "width:min-content", "display:inline-block;min-width:200px", "float:left;max-width:90px"))),
    ("shares of a height", "[G;grid-template-rows:$1;$2;width:100px|[|X][|XX XX XX][|X]]", *(f"{t}~{h}" for t in ("1fr 1fr 1fr", "1fr 2fr auto", ".3fr .3fr", "minmax(0,1fr) 40px") for h in ("", "height:200px", "min-height:200px", "max-height:50px", "height:30px", "height:50%"))),
    ("*placement by line", "[G;grid-template-columns:«a» 40px «b» 50px «b side-start» 60px «c» 30px «side-end»;grid-auto-columns:25px;grid-auto-rows:20px;width:320px|<i style='background:red'></i>[grid-column:$|][|][grid-row:1|]]", *PLACES),
    ("placement by line in rows", "[G;grid-template-rows:«a» 20px «b» 30px «b side-start» 25px «c» 10px «side-end»;grid-auto-rows:15px;grid-auto-columns:25px;width:320px|<u></u>[grid-row:$|][|][grid-column:1|]]", *PLACES),
    ("areas", "[G;grid-template-areas:$;grid-auto-columns:minmax(20px,auto);grid-auto-rows:25px;gap:3px;width:250px|[grid-area:a|X][grid-area:b|XX][grid-area:c|X][grid-column:a-start/b-end|][grid-row:c|][|]]", "'a b' 'c c'", "'a a b' 'a a c'", "'a .' '. b' 'c c'", "'a ... b' 'c ... b'", "'. .' '. .'", "none", "'a b' 'c'", "'a b a'", "'c b a'"),
    ("areas and named lines", "[G;grid-template:$;width:260px;grid-auto-rows:20px|[grid-area:a|X][grid-area:b|X][grid-column:x|X][grid-column:a-end/x 2|X][grid-column:b-start|X]]", "'a b' 30px 'a c' auto/1fr 2fr", "«x» 'a b' 30px «x»/«x» 50px «x» 1fr «y»", "'a b' minmax(20px,auto)/repeat(2,«x» 60px)", "none/«x a-start» 40px «a-end» 60px «x»", "20px 30px/«a» 40px «b» 1fr «x» 20px"),
    ("areas in one word", "[G;grid-template-columns:repeat(4,40px);grid-auto-rows:20px;width:200px|<u></u>[grid-area:$|]<u></u>]", "2/2", "1/2/3/4", "2/3/span 2", "span 2/span 3", "auto/2", "x", "x/2", "3", "auto/auto/2/3", "1/-1/-1/1"),
    ("*automatic flow", "[G;grid-auto-flow:$1;grid-template-columns:repeat(3,40px);grid-template-rows:repeat(3,25px);grid-auto-rows:15px;grid-auto-columns:20px;width:260px;height:200px|<u></u>[grid-column:span 2|][grid-column:span 2|]<u></u>[grid-column:$2|][grid-row:$2|][grid-row:span 2|]<u></u><u></u><u></u>]", *(f"{f}~{p}" for f in ("row", "column", "row dense", "column dense") for p in ("auto", "2", "1/span 3", "-1", "3/5"))),
    ("order", "[G;grid-template-columns:repeat(3,auto);width:200px;grid-auto-flow:$|<i style='order:2'></i><b></b><u style='order:-1'></u><b style='order:1;grid-column:2'></b><i></i>]", "row", "column", "dense"),
    ("the implicit grid", "[G;grid-auto-columns:$1;grid-auto-rows:$1;$2;width:250px|<i></i>[grid-column:3;grid-row:2|X][grid-area:4/5|XX][grid-column:-3;grid-row:-4|][grid-column:span 2|]]", *(f"{t}~{e}" for t in ("auto", "20px 30px 40px", "1fr", "minmax(10px,auto) 25px", "10%") for e in ("", "grid-template:10px/15px", "grid-auto-flow:column", "grid-template:10px 12px/1fr 15px 17px"))),
    ("intrinsic tracks and one that spans", "[G;grid-template-columns:$1;width:$2;gap:4px|[grid-column:span 2|XXXXXX XXXXX][|X][|XX][grid-column:2/4|XXXXXXX XX]]", *(f"{t}~{w}" for t in ("auto auto auto", "min-content auto max-content", "max-content min-content auto", "20px auto auto", "minmax(auto,30px) auto auto", "minmax(20px,min-content) minmax(auto,max-content) 1fr", "fit-content(50px) fit-content(120px) auto", "1fr auto auto", "auto 1fr 1fr", "0 auto minmax(0,auto)", "10% auto min-content", "minmax(0,max-content) auto auto") for w in ("300px", "150px", "max-content", "min-content"))),
    ("spans of several lengths", "[G;grid-template-columns:$;width:400px|[|XX][grid-column:span 2|XXXXXX][grid-column:span 3|XXXXXXXXXXX][grid-column:1/-1|XXXXXXXXXXXXXXX XX][grid-column:2/4|XXXXXXXX][|X]]", "repeat(4,auto)", "auto min-content auto 1fr", "repeat(4,minmax(10px,max-content))", "repeat(2,auto 1fr)", "repeat(4,1fr)", "20px auto 30px auto", "minmax(auto,.5fr) auto auto auto", "fit-content(90px) auto minmax(30px,60px) auto"),
    ("rows and one that spans", "[G;grid-template-columns:60px 60px;grid-template-rows:$1;$2|[grid-row:span 2|XX XX XX XX XX][|X][|X X][grid-row:2/4|XX XX XX XX XX X]]", *(f"{t}~{h}" for t in ("none", "auto auto auto", "30px auto auto", "1fr auto", "auto 1fr 1fr", "min-content 10px max-content", "minmax(0,10px) auto", "10% auto auto") for h in ("", "height:300px", "min-height:180px"))),
    ("*gaps", "[G;grid-template-columns:$1;gap:$2;width:230px;height:150px|<i></i><b></b>[grid-column:span 2|]<u></u>]", *(f"{t}~{g}" for t in ("40px 1fr 20%", "auto auto") for g in ("10px", "5px 20px", "10%", "10% 5%", "calc(1% + 3px) normal", "120px"))),
    ("gaps of an automatic box", "[$2|[G;grid-template-columns:auto 30px;gap:$1|<i></i><b></b>[grid-column:span 2|XXX]<u></u>]]", *(f"{g}~{s}" for g in ("10%", "10% 0", "0 10%", "calc(5% + 4px)") for s in ("", "float:left", "width:min-content", "height:200px"))),
    ("percentages against what is not known", "[$1|[G;grid-template:$2;border:1px solid|[width:50%;height:50%|]<b></b>[height:100%|XX]<i style='margin:10%'></i>]]", *(f"{s}~{t}" for s in ("", "float:left", "height:200px", "width:max-content") for t in ("50%/50%", "20% auto/30% auto", "minmax(10%,auto) 20px/minmax(20%,1fr) 40px", "auto/fit-content(20%) 1fr", "calc(10% + 9px)/calc(10% + 9px)"))),
    ("percentages in items", "[G;grid-template:$1;width:300px;$2|[width:50%;height:50%|][$3|[width:50%;height:50%|]XX][padding:10%;margin:5%|]]", *(f"{t}~{h}~{s}" for t in ("60px 1fr/100px auto", "auto auto/auto 1fr", "none/1fr 1fr") for h in ("", "height:220px", "min-height:220px") for s in ("", "height:100%", "max-height:50%", "align-self:start"))),
    ("*justify-content", "[G;grid-template-columns:40px auto 30px;width:250px;height:90px;gap:3px;justify-content:$|<i></i>[|X]<u></u><b></b>]", *SPREAD),
    ("*align-content", "[G;grid-template:40px auto/60px;width:90px;height:200px;gap:3px;align-content:$|<i></i>[|X]<u></u>]", *SPREAD),
    ("content without room", "[margin:90px;G;grid-template:50px 50px/60px 70px;width:80px;height:60px;justify-content:$;align-content:$|<i></i><b></b><u></u>]", *SPREAD),
    ("one place alone", "[G;grid-template:$1;width:200px;height:120px;place-content:$2|<i></i>]", *(f"{t}~{s}" for t in ("30px/40px", "none", "auto auto/auto auto") for s in ("center", "space-between", "space-around", "space-evenly", "end start", "stretch", "baseline"))),
    ("*justify-self", "[G;grid-template-columns:100px 1fr;width:250px|[justify-self:$|XX]<b style='justify-self:$'></b>[justify-self:$;width:130px|X][justify-self:$;direction:rtl;margin:3px 7px|X]]", *ODD),
    ("*align-self", "[G;grid-template:70px 40px/repeat(4,1fr);width:300px|[align-self:$|XX]<b style='align-self:$'></b>[align-self:$;height:90px|X][align-self:$;margin:3px 7px|X][align-self:$;writing-mode:vertical-rl|XX]]", *ODD),
    ("alignment from the container", "[G;grid-template:60px 60px/90px 90px;$|<i></i>[|XX][justify-self:auto;align-self:auto;font-size:12px|X X]<b style='place-self:start end'></b>]", *(f"place-items:{a}" for a in ("center", "start end", "end", "stretch start", "normal", "baseline", "legacy", "safe center", "last baseline center")), "justify-items:legacy right"),
    ("baselines", "[G;grid-template-columns:$1;width:300px;align-items:$2;$3|[font-size:12px|XX XX][font-size:40px|X]<i></i>[padding:9px 0;font-size:10px|X X][overflow:hidden;font-size:30px|X][grid-row:span 2;font-size:25px|X][margin-top:14px|X]]", *(f"{c}~{a}~{s}" for c in ("repeat(3,auto)", "repeat(6,1fr)") for a in ("baseline", "last baseline", "first baseline") for s in ("", "grid-auto-rows:70px", "height:250px", "grid-auto-rows:min-content"))),
    ("baselines across", "[G;grid-template-rows:repeat(3,auto);justify-items:$1;width:200px|[writing-mode:vertical-lr;font-size:12px|XX][writing-mode:vertical-lr;font-size:35px|X][writing-mode:$2|XX]]", *(f"{a}~{w}" for a in ("baseline", "last baseline") for w in ("vertical-lr", "vertical-rl", "horizontal-tb"))),
    ("the baseline of a grid", "XX [display:inline-grid;$;border:1px solid;padding:3px|<u></u>[font-size:30px;margin:4px|X][|X[|XX]]] XX", "", "grid-template-columns:auto auto", "grid-template-columns:auto auto;align-items:baseline", "align-items:end;height:120px", "grid-auto-flow:column", "vertical-align:middle", "vertical-align:last baseline", "contain:layout", "overflow:hidden", "grid-template-rows:0 1fr"),
    ("the baseline of an empty grid", "XX [display:inline-grid;$|] XX [display:inline-grid;$|<b></b>] XX", "", "height:30px;width:20px", "padding:5px;margin:4px", "grid-template:20px 20px/30px"),
    ("*automatic margins", "[G;grid-template:80px 60px/120px 1fr;width:250px;place-items:$1|<i style='margin:$2'></i>[margin:$2|X]<b style='margin:$2;width:150px'></b>]", *(f"{a}~{m}" for a in ("normal", "end") for m in ("auto", "0 auto", "auto 0", "0 0 0 auto", "auto 5px 3px", "-9px auto 0 -20px"))),
    ("*automatic minimum size", "[G;grid-template-columns:$1;width:90px|[$2|XXXXXX XXX][|X]]", *(f"{t}~{s}" for t in ("1fr 1fr", "auto 50px", "minmax(auto,30px) 1fr", "minmax(0,1fr) 30px", "20px 1fr") for s in ("", "min-width:0", "min-width:70px", "overflow:hidden", "overflow:clip", "width:20px", "max-width:40px", "width:50%", "grid-column:span 2", "contain:inline-size"))),
    ("automatic minimum height", "[G;grid-template-rows:$1;height:60px;width:90px|[$2|XX XX XX XX][|X]]", *(f"{t}~{s}" for t in ("1fr 1fr", "minmax(auto,30px) 1fr", "auto 50px") for s in ("", "min-height:0", "overflow:auto", "height:20px", "max-height:30px", "height:200%"))),
    ("the minimum of one that spans", "[G;grid-template-columns:$1;width:100px|[grid-column:span 2;$2|XXXXXXXX XX][|X][|X]]", *(f"{t}~{s}" for t in ("1fr 1fr", "auto auto", "auto 1fr", "minmax(auto,20px) minmax(auto,30px)", "minmax(0,1fr) auto", "30px auto") for s in ("", "min-width:0", "overflow:hidden", "width:150px", "min-width:120px", "margin:0 9px"))),
    ("*ratios", "[G;grid-template:$1;width:260px;$2|[aspect-ratio:2;$3|]<b></b>[aspect-ratio:1/2;$3|X]]", *(f"{t}~{c}~{s}" for t in ("90px/100px 1fr", "auto/auto auto") for c in ("", "place-items:start", "place-items:center stretch") for s in ("", "width:50px", "height:40px", "max-width:30px", "min-height:120px"))),
    ("pictures", "[G;grid-template:$1;width:200px;$2|<img src=pic.png style='$3'><img src=dot.png><canvas width=40 height=70 style='$3'></canvas><svg width=30 height=20></svg>]", *(f"{t}~{c}~{s}" for t in ("none/1fr 1fr", "50px/auto auto", "auto 1fr/60px 1fr") for c in ("", "place-items:stretch", "height:150px;align-items:center") for s in ("", "width:100%", "max-width:100%", "height:100%", "min-width:0;min-height:0", "width:100%;height:100%;object-fit:cover", "justify-self:stretch"))),
    ("*absolute children and areas", "[position:$1;G;grid-template:«r» 40px 50px/«c» 60px «d» 70px 80px;gap:5px;padding:7px 9px 11px 13px;width:260px;height:150px|<i></i>[position:absolute;$2|X]]", *(f"{p}~{s}" for p in ("relative", "static") for s in ("", "grid-area:2/2", "grid-column:2;inset:0", "grid-column:2/4;left:3px;right:4px", "grid-row:2;top:0;width:50%;height:50%", "grid-column:d;inset:0 5px", "grid-column:nowhere;inset:0", "grid-column:span 2;inset:0", "grid-column:auto/2;inset:0", "grid-area:-2/-2;right:0;bottom:0", "grid-column:9;inset:0", "grid-area:1/3;inset:0;margin:auto;width:20px;height:9px"))),
    ("*static position", "[position:relative;G;grid-template:60px/90px 90px;width:240px;height:120px;padding:5px 9px;$1|<i></i><b></b>[position:absolute;width:40px;height:20px;margin:3px;$2|]]", *(f"{c}~{s}" for c in ("", "place-items:center", "place-items:end start", "place-content:center", "place-items:last baseline") for s in ("", "grid-area:1/2", "place-self:end", "place-self:stretch;width:auto", "grid-column:2;justify-self:center"))),
    ("limits of the container", "[G;grid-template-columns:repeat(auto-fit,minmax(50px,1fr));grid-template-rows:$2;$1|<i></i><b></b><u></u>[|XX XX]<b></b>]", *(f"{s}~{r}" for s in ("min-height:200px;width:200px", "max-height:60px;width:200px", "max-width:170px", "min-width:200px;width:100px", "width:200px;aspect-ratio:1", "width:200px;height:90px;padding:9px;box-sizing:border-box", "width:fit-content;min-width:120px", "width:200px;min-height:50%;max-height:150px") for r in ("none", "1fr 1fr", "auto 20%"))),
    ("stretching automatic tracks", "[G;grid-template:$1;$2;width:260px|[|X]<b></b>[|XX]]", *(f"{t}~{s}" for t in ("auto auto/auto auto", "auto 30px/auto 40px", "min-content auto/max-content auto", "minmax(20px,auto) auto/minmax(auto,50px) auto") for s in ("height:200px", "min-height:200px", "height:200px;place-content:start", "height:200px;justify-content:center", "height:20px"))),
    ("*items of another direction", "[G;grid-template-columns:$1;width:250px;$2|[writing-mode:$3;border:1px solid|XX XXX]<b></b>[writing-mode:$3|X X][writing-mode:$3;height:50%|X]]", *(f"{t}~{c}~{w}" for t in ("auto auto", "1fr 40px") for c in ("", "height:200px;align-items:start") for w in ("vertical-rl", "vertical-lr;direction:rtl", "horizontal-tb"))),
    ("contents and what is not displayed", "[G;grid-template-columns:repeat(3,auto);width:200px;gap:5px|<i></i>[display:$|<b></b>XX<u></u>]<i></i>]", "contents", "none", "contents;grid-column:2;margin:20px", "grid;grid-column:span 2"),
    ("*text as an item", "[G;$;width:150px|XX X<!-- one --> XXX <span>XX</span> \n <b></b> \n XXXX <i></i> ]", "", "grid-template-columns:auto auto", "justify-items:center", "white-space:pre", "grid-auto-flow:column"),
    ("display of an item", "[G;grid-template-columns:auto auto;width:300px|<span style='$;height:20px'>X</span><span style='$'>XX X</span>[$|<u></u>]]", *(f"display:{d}" for d in "inline inline-block inline-grid block flow-root list-item table table-cell table-row".split()), "float:left", "float:right;clear:both", "vertical-align:bottom", "position:relative;left:9px", "position:sticky;top:0", "visibility:collapse"),
    ("generated items", "<style>div.g::before{content:'XX';$}div.g::after{content:'';height:9px}</style><div class=g style='display:grid;grid-template-columns:1fr auto auto;width:200px'><i></i>X</div>", "", "order:1", "position:absolute", "display:none", "grid-column:3"),
    ("*scroll sizes", "[G;overflow:$1;grid-template:$2;width:100px;height:60px;padding:5px 7px 9px 11px|<b></b><b style='margin:12px'></b><b></b><b></b>]", *(f"{o}~{s}" for o in ("auto", "hidden", "visible") for s in ("none", "auto/70px 70px", "50px 50px/30px", "repeat(2,80px)/1fr 1fr"))),
    ("margins stay apart", "[margin:10px 0;height:5px|][G;margin:20px 0;$|[margin:15px 0|[margin:25px 0;height:9px|]][|[margin:5px 0;height:9px|]]][margin:10px 0;height:5px|]", "", "grid-template-columns:1fr 1fr", "display:inline-grid"),
    ("beside floats", "[width:200px|[float:left;width:70px;height:40px|][G;grid-template-columns:auto 1fr;$|<b></b>[|XX]][clear:both;height:4px|]]", "", "width:150px", "margin-left:20px", "float:right"),
    ("other elements as grids", "<$1 style='display:grid;grid-template-columns:auto 1fr;width:200px;height:70px;justify-items:end;margin:0'><i></i><b></b><u></u></$1>", "button", "fieldset", "ul", "li", "span", "p", "section", "a"),
    ("elements as items", "[G;grid-template-columns:$;width:300px|<button>X</button><input size=4><fieldset>X</fieldset><hr><textarea rows=2 cols=4></textarea><table><tr><td>X<td>X</table>[display:flex|<i></i>X]]", "none", "1fr 1fr", "auto auto auto", "60px 1fr"),
    ("collisions", "[G;grid-template-columns:repeat(3,50px);width:200px|[grid-area:1/1/3/3|X][grid-area:1/2|XX]<i></i>[grid-area:2/2/4/4;margin:-9px|]$]", "", "<i style='grid-area:1/1'></i>", "[grid-column:1/-1|]"),
    ("rounding of shares", "[G;grid-template-columns:$1;width:$2;gap:$3|[|][|][|][|][height:9px|]]", *(f"{t}~{w}~{g}" for t in ("repeat(3,1fr)", "repeat(7,1fr)", "1fr 2fr 4fr", "33.3333% 33.3333% 1fr") for w in ("100px", "200px", "317px", "500.5px") for g in ("0", "1px"))),
]
SUB = "grid-template-columns:subgrid"
SUBGRID = [
    ("*columns", "[G;grid-template-columns:$1;width:320px;gap:$2|[|XX][|X][|X][grid-column:$3;G;" + SUB + ";padding:0 7px;border:1px solid|[|XXXXX][|X][|XX XX]]]", *(f"{t}~{g}~{p}" for t in ("auto auto auto", "1fr auto 50px", "min-content 1fr 1fr") for g in ("0", "6px") for p in ("1/-1", "2/4", "span 2"))),
    ("rows", "[G;grid-template-rows:$1;grid-auto-flow:column;grid-auto-columns:1fr;width:300px;$2|" + "[grid-row:span 3;G;grid-template-rows:subgrid;$3|[font-size:$4|X XX XXX XX][|XX][|X X X X X X]]" * 3 + "]", *(f"{t}~{h}~{s}~{f}" for t in ("auto auto auto", "auto 1fr auto") for h in ("", "height:250px") for s in ("", "padding:9px;border:2px solid", "row-gap:12px") for f in ("20px", "35px"))),
    ("both ways", "[G;grid-template:30px auto 30px/auto 1fr auto;gap:5px;width:300px|[grid-area:$;G;grid-template:subgrid/subgrid|[|X][grid-area:2/2|XXX XX]<i></i>[grid-area:-2/-2|XX]]<b></b>]", "1/1/-1/-1", "2/2/4/4", "span 2/span 3"),
    ("gaps that differ", "[G;grid-template-columns:repeat(3,1fr);gap:$1;width:300px|[grid-column:1/-1;G;" + SUB + ";gap:$2|<i></i><b></b><i></i>][grid-column:span 2;G;" + SUB + ";gap:$2|[|X][|X]]]", *(f"{a}~{b}" for a in ("10px", "0", "30px") for b in ("normal", "0", "20px", "10%"))),
    ("names", "[G;grid-template-columns:«a» 40px «b» 50px «c» 60px «d»;grid-template-areas:'x y y';width:200px|[grid-column:1/-1;G;grid-template-columns:$1|[grid-column:$2|]<i></i>]]", *(f"{t}~{p}" for t in ("subgrid", "subgrid «p» «q» «r»", "subgrid repeat(2,«p») «q»", "subgrid repeat(auto-fill,«p q»)") for p in ("b", "y", "p", "q/-1", "span 2", "9", "p 2", "c/p"))),
    ("deeper", "[G;grid-template-columns:auto auto auto auto;width:350px|[grid-column:1/-1;G;" + SUB + ";padding:$|[grid-column:2/-1;G;" + SUB + ";padding:$|[grid-column:span 2;G;" + SUB + "|[|XXX][|XXXXX]][|X]]][|X][|X]]", "0", "5px", "0 9px 0 0"),
    ("*other directions", "[G;grid-template:auto auto/auto auto 1fr;width:300px;height:200px|[grid-area:1/1/3/4;G;$;grid-template:subgrid/subgrid|[|XX X]<b></b>[|X]]]", "direction:rtl", "writing-mode:vertical-rl", "writing-mode:vertical-lr;direction:rtl"),
    ("where nothing is above", "[width:200px|[G;grid-template:subgrid/subgrid;$|<i></i>[|XX]<b></b>]]", "", "grid-auto-flow:column", "position:absolute", "contain:layout"),
    ("odd subgrids", "[G;grid-template-columns:auto 1fr auto;width:300px|[|X][|XX][|X][grid-column:1/-1;G;" + SUB + ";$|[|XXXX][|X]<i></i>[|XX]]]", "overflow:hidden", "position:relative;left:3px", "position:absolute", "justify-content:center", "align-items:baseline", "margin:0 12px", "width:50%", "contain:layout", "aspect-ratio:3", "grid-auto-flow:column"),
]

# --- 3. grids in grids, and in everything else ---

NESTED = [
    ("percentages down four levels", "[G;grid-template:1fr auto/$ 1fr;width:600px;height:400px|[G;grid-template:50% 1fr/1fr|[G;place-items:center|[width:50%;height:50%|]][G;grid-template-columns:2fr 1fr|[|XX X][height:100%|[height:50%;width:50%|]]]][|XXX XX]<b></b>]", "1fr", "auto", "30%", "minmax(0,2fr)"),
    ("intrinsic sizes", "[width:$1|[display:inline-grid;grid-template-columns:$2;gap:3px|[G;grid-template-columns:auto 1fr|[|XX]<b></b>[grid-column:span 2|XXXX XX]][G;grid-template-columns:repeat(2,1fr)|[|X][|XXX X]]<i></i>]]", *(f"{w}~{t}" for w in ("90px", "400px") for t in ("auto auto", "1fr 2fr", "min-content auto", "max-content 1fr", "minmax(0,1fr) auto"))),
    ("grids and flexboxes by turns", "[G;grid-template-columns:$1;width:500px;height:300px|[display:flex;$2|[G;flex:1;grid-template-rows:auto 1fr|<i></i>[display:flex;align-items:center|[|XX XXX]<b></b>]][width:30%|X]][display:flex;flex-direction:column|[flex:1;G;place-content:center|<b></b>]<u></u>]]", *(f"{t}~{s}" for t in ("1fr 1fr", "auto 100px", "max-content 1fr") for s in ("", "flex-direction:column", "align-items:end"))),
    ("grids and tables by turns", "[G;grid-template-columns:$1;width:500px|<table style='$2'><tr><td>[G;grid-template-columns:auto 1fr;gap:4px|<i></i>[|XX XX]]<td style='width:40%'>[display:inline-grid|<b></b>[|XX]]<tr><td colspan=2>[G;grid-template-columns:repeat(3,1fr)|[|X][|XXX][|X]]</table>[float:left|X]]", *(f"{t}~{s}" for t in ("1fr 1fr", "auto auto", "none") for s in ("", "width:100%", "height:200px"))),
    ("floats and positioned boxes", "[G;grid-template-columns:$ 1fr;width:400px|[|[float:left;width:60px;height:70px|][G;grid-template-columns:1fr 1fr|<u></u><u></u>]XX XX][position:relative|XX[position:absolute;inset:10% 20%;G;place-items:end|<u></u>]]]", "1fr", "auto", "200px"),
    ("other directions by turns", "[G;$;grid-template-columns:auto 1fr;width:300px;height:250px|[G;writing-mode:vertical-rl;grid-template-columns:1fr auto|[G;writing-mode:horizontal-tb;grid-template-columns:auto auto|[|XX X]<b></b>]<i></i>]<u></u>[writing-mode:vertical-lr;G;direction:rtl|<i></i>[|X]]]", "", "direction:rtl", "align-items:center", "justify-items:end"),
]
DEEP = {  # what is around the inside of each level, and how deep
    "two automatic columns": (20, "G;grid-template-columns:auto auto"), "shares": (20, "G;grid-template-columns:1fr auto;grid-template-rows:auto 1fr"), "intrinsic by turns": (24, "G;grid-template-columns:min-content 1fr", "G;grid-template-columns:auto;grid-template-rows:max-content 1fr"),
    "grids and flexboxes": (24, "G;grid-template-columns:auto 1fr", "display:flex;flex-direction:column", "G", "display:flex;align-items:center"), "grids and flexboxes that grow": (30, "G;grid-template-rows:auto 1fr;flex:1", "display:flex;flex-direction:column;height:100%"),
    "shrink to fit": (24, "display:inline-grid;grid-template-columns:auto auto", "G;width:fit-content", "float:left"), "sideways": (20, "G;writing-mode:vertical-rl;grid-template-columns:auto auto", "G;writing-mode:horizontal-tb;grid-template-columns:auto auto"),
    "one that spans": (20, "G;grid-template-columns:auto minmax(0,1fr) auto;gap:1px"), "tables too": (21, "G;grid-template-columns:auto 1fr", "display:table", "display:flex"), "baselines": (20, "G;grid-template-columns:auto auto;align-items:baseline", "display:flex;align-items:baseline"),
}


def spell(listed):
    return [(name, re.sub(r"\[([^|\[\]]*;)?G(?=[;|])", r"[\1display:grid", text), *values) for name, text, *values in listed]


def rules(group, listed):
    start = len(CASES)
    blocks.rules(group, spell(listed), SHEET)
    CASES[start:] = [c._replace(html=c.html.replace("«", "[").replace("»", "]")) for c in CASES[start:]]


def nested():
    rules("nested", NESTED)
    for name, (depth, *levels) in DEEP.items():
        text = "XX X"
        for n in range(depth):
            span = "grid-column:span 2;" if name == "one that spans" and n % 2 else ""
            text = f"[{span}{levels[n % len(levels)]}|<u></u>{text if text[0] == '[' else f'[|{text}]'}]"
        rules("nested", [(f"{depth} deep: {name}", f"[width:700px;height:500px|{text}]")])


# --- 4. generated pages. Most items are plain, as on real pages: with a style on each of them hardly a page would be right before all rules are ---

BOX = {"grid-template-columns": (.8, [t for t in TRACKS if t != "none"] + [f"repeat({f})" for f in FILLS[:4]]), "grid-template-rows": (.25, ["auto 1fr", "40px auto", "repeat(2,minmax(20px,auto))", "1fr 1fr"]), "gap": (.5, ["5px", "3px 11px", "8px", "4%"]), "grid-auto-flow": (.15, ["column", "dense"]), "grid-auto-rows": (.15, ["30px", "minmax(25px,auto)", "1fr"]),
       "justify-content": (.12, SPREAD[:11]), "align-content": (.12, SPREAD[:11]), "justify-items": (.15, ["start", "center", "end", "stretch"]), "align-items": (.2, ALIGN[:9])}
PLACE = {"grid-column": (.2, ["span 2", "1/-1", "2", "2/span 2", "-2/-1"]), "grid-row": (.1, ["span 2", "1", "2", "3"]), "justify-self": (.08, ["start", "center", "end"]), "align-self": (.08, ["start", "center", "end", "baseline"])}
flex.ITEM = {name: (often * .35, [v for v in values if v not in FITS and "clip" not in v]) for name, (often, values) in flex.ITEM.items() if name not in ("visibility", "align-self", "aspect-ratio")}


def grid_box(r, style, child):
    inside = "".join(child().replace('style="', f'style="{styled(r, PLACE)};', 1) for _ in range(r.randint(2, 6)))
    return f'\n<div style="{style};display:{r.choice(["grid"] * 6 + ["inline-grid"])};{styled(r, BOX)}">{inside}</div>'


def plain_table(r, style, child):
    """tables.py has the hard ones. Firefox agrees on 14 of 260 pages with those, so they would hide what the mix is about."""
    cell = lambda: f"<td>{child() if r.random() < .4 else 'X' * r.randint(1, 5)}</td>"
    columns = r.randint(1, 3)
    return f'\n<table style="border-spacing:0;{r.choice(["", "", "width:100%"])}">{"".join("<tr>" + "".join(cell() for _ in range(columns)) + "</tr>" for _ in range(r.randint(1, 3)))}</table>'


def fill():
    flex.documents(DOCUMENTS)
    rules("rules", GRID)
    rules("subgrid", SUBGRID)
    nested()
    flex.generated("random", 300, grid_box, grid_box, grid_box, flex.block_box)
    flex.generated("mixed", 300, *[grid_box] * 4, *[flex.flex_box] * 2, plain_table, flex.block_box, flex.float_box)


if __name__ == "__main__":
    sys.exit(flex.run("grid", __doc__, fill))
