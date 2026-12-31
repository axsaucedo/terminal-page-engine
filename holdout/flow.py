"""Held checks for phases 5a and 5b: text, lines, floats, lists, pictures, form controls and the command "text", against live Chromium.

  flow.py [--engine CMD|chromium|firefox|zeros] [--css CSS] [--fails] [GROUP ...]

Groups: real, 5a, 5b, random-5a, random-5b, text, exact, and "open", which holds what the ADRs leave open or put out of version 1. No group: all but "open".
Every page stays in tmp/flow/pages under the name that a failure prints. The pages are the same at every run. Only one run at a time in a worktree.
Boxes are asked and judged as in blocks.py, and "lines", how many lines the text directly in an element has, as in suite/pages.py. A page is right
if all its boxes are: within 0.5 pixel if the only font is Ahem, whose letters are squares, and within 1 where real glyphs decide.
Not judged: the inside of svg and select, which are pictures and controls, and the lines of sideways text, which the exchange format does not define.
text    the command "text" as ADR-003 judges it: Chromium's innerText without select and svg, no empty lines, runs of spaces made one
exact   the same to the letter, with empty lines and the spaces of "pre"
"zeros" says 0 for every box, one line for every paragraph and no text. --css breaks the pages for a browser. Both show what is caught.
Source of truth: live Chromium, scripts off, on every check. Only our own rule: control characters are left out of the text, and select and svg too.
"""
import argparse, collections, os, random, shutil, sys

import blocks
from blocks import AHEM, BROWSERS, CASES, DATA, DEFAULT, DONE, ERROR, ROOT, Program, add, changed, file_of, ink, rules, table
from pages import text_lines

PAGES = ROOT + "/tmp/flow/pages"
P = "The quick brown fox jumps over the lazy dog, while 12 wizards (all of them awake) quietly vex a jury of 7 judges."
Q = "She said <b>never again</b>, then <i>wrote it down</i> in <code>notes.txt</code> and <a href=x>went home</a> by the river."

# --- 1. whole documents, as a person or an agent writes them ---

ARTICLE = """<!DOCTYPE html><html lang=en><head><meta charset=utf-8><title>Tides</title><style>
body{font:18px/1.6 Georgia,serif;max-width:680px;margin:0 auto;padding:24px 20px;color:#222}h1{font-size:2.2em;line-height:1.15;margin:.4em 0}h2{font:600 1.4em/1.3 Helvetica,sans-serif;margin:1.8em 0 .5em;border-bottom:1px solid #ddd}
p{margin:0 0 1.1em}a{color:#06c}code{font:.85em Menlo,monospace;background:#f3f3f3;padding:2px 5px;border-radius:3px}blockquote{margin:1.5em 0;padding:4px 20px;border-left:4px solid #ccc;font-style:italic}blockquote footer{font-style:normal;font-size:.8em}
figure{float:right;width:240px;margin:6px 0 14px 22px}figure img{max-width:100%;height:auto;display:block}figcaption{font:13px/1.4 Arial;color:#666;padding-top:6px}sup{font-size:.7em;line-height:0}.notes{clear:both;font-size:.82em;border-top:1px solid;margin-top:32px}
@media(max-width:600px){figure{float:none;width:auto;margin:16px 0}body{font-size:16px}}</style></head><body><h1>Why the tide is late: an hour, more or less, every day</h1><p><em>By a keeper of clocks</em> &middot; 24 December 2026 &middot; 6 minutes</p>
<p>The sea comes in twice a day, and each time about <strong>fifty minutes later</strong> than the day before. Fishermen know it by heart.<sup><a href="#n1">1</a></sup> The rest of us need a table, or the command <code>tide --at harbour</code>.</p>
<figure><img src="pic.png" alt="A harbour" width=300 height=200><figcaption>The old harbour at low water, seen from the wall. Photo: the author.</figcaption></figure>
<h2>The moon does most of it</h2><p>While the earth turns once, the moon has moved on by a twenty-eighth of its way. So the earth has to turn a little further&nbsp;&mdash; about 12&deg;&nbsp;&mdash; until the same harbour faces it again.<sup><a href="#n2">2</a></sup></p>
<p>Three things change the height:</p><ul><li>the <a href="/sun">sun</a>, which helps at new and full moon;</li><li>the <b>shape</b> of the coast:<ul><li>a funnel such as the Bay of Fundy makes sixteen metres of it,</li><li>an inland sea nearly nothing;</li></ul></li><li>wind and air pressure.</li></ul>
<blockquote><p>Time and tide wait for no man, but the tide at least says when it will be back.</p><footer>- an old pilot, "Memoirs", p. 212</footer></blockquote>
<h2>How to read a table</h2><ol><li>Find the harbour. If yours is missing, take the next one and add the difference.</li><li>Find the day.</li><li>Add one hour in summer. <em>Really.</em></li></ol><p>Heights are in metres above <abbr title="lowest astronomical tide">LAT</abbr>. A name like Rotterdam-Hoek van Holland is one place.</p>
<div class=notes><p id=n1>1. And by the smell. <a href="#top">&#8617;</a></p><p id=n2>2. 360 / 29.5 = 12.2, see https://example.org/astronomy/moon/synodic-month?from=new&amp;to=full#mean-length for more.</p></div></body></html>"""
MANUAL = """<!DOCTYPE html><html><head><meta charset=utf-8><style>*{box-sizing:border-box}body{margin:0;font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Helvetica,Arial,sans-serif;font-size:15px;line-height:1.5}main{padding:20px 5%;max-width:900px}
nav{float:left;width:170px;font-size:13px;margin-right:24px}nav ul{list-style:none;margin:0;padding:0}nav li{padding:3px 0}.body{overflow:hidden}pre{background:#f6f8fa;padding:14px;overflow:auto;font:13px/1.45 Menlo,monospace;border-radius:6px}kbd{font:11px Menlo;border:1px solid #ccc;border-bottom-width:2px;padding:1px 4px;display:inline-block}
dt{font-weight:600;margin-top:10px}dd{margin-left:24px}.badge{display:inline-block;padding:0 7px;font-size:12px;line-height:18px;border-radius:9px;background:#dfd;vertical-align:middle}.warn{border:1px solid #ea0;background:#fff8e6;padding:10px 14px;margin:16px 0}.warn::before{content:"Careful: ";font-weight:bold}
h1 small{font-weight:normal;color:#777}@media(max-width:700px){nav{float:none;width:auto}nav li{display:inline;margin-right:10px}}</style></head><body><main><nav><ul><li><a href=#i>Install</a></li><li><a href=#o>Options and files</a></li><li><a href=#k>Keys</a></li></ul></nav>
<div class=body><h1>grind <small>v2.4.1</small> <span class=badge>stable</span></h1><p>Grinds coffee, and <code>*.log</code> files, into <strong>small</strong> pieces. Press <kbd>Ctrl</kbd>+<kbd>C</kbd> to stop.</p><h2 id=i>Install</h2><pre><code>$ curl -O https://example.org/grind.tar.gz
$ tar xf grind.tar.gz &amp;&amp; cd grind
$ make PREFIX=/usr/local install   # needs a C compiler, nothing else at all, not even make 4</code></pre>
<h2 id=o>Options</h2><dl><dt><code>-n</code>, <code>--lines=N</code></dt><dd>Stop after <var>N</var> lines. The default is 10.</dd><dt><code>--colour</code></dt><dd><p>One of <code>auto</code>, <code>always</code> or <code>never</code>.</p><p>With <code>auto</code> the output is plain in a pipe.</p></dd></dl>
<div class=warn>It overwrites <code>/very/long/path/to/the/configuration/directory/grind.conf</code> without asking.</div><details><summary>Why?</summary><p>Because.</p></details><details open><summary>Files</summary><ul><li>~/.grind</li><li>/etc/grind.conf</li></ul></details><h3 id=k>Keys</h3><p>Search: <input size=12 value=beans> <button>Go</button> <select><option>all</option><option>this page only</option></select></p></div></main></body></html>"""
MAIL = """<div style="font-family:Arial,sans-serif;font-size:14px;max-width:600px;margin:0 auto;border:1px solid #ddd;padding:20px"><h2 style="margin-top:0;color:#333">Weekly summary &#128640;</h2><p>Hi all,</p><p>Here is what happened in <b>week 52</b>:</p>
<ul style="padding-left:18px"><li>&#9989; Migration <u>finished</u> (3 days early)</li><li>&#9888;&#65039; Latency p99 went from <b>120&nbsp;ms</b> to <b style="color:red">180&nbsp;ms</b></li><li>&#10060; The caf&eacute; order for M&uuml;nchen and &#26481;&#20140; did not arrive</li></ul>
<div style="float:left;width:46%;background:#f5f5f5;padding:8px;margin:0 2% 10px 0">Open tickets<br><span style="font-size:28px;font-weight:bold">42</span></div><div style="float:left;width:46%;background:#f5f5f5;padding:8px">Closed<br><span style="font-size:28px;font-weight:bold">117</span></div><div style="clear:both"></div>
<p style="text-align:justify">Thanks to everybody who stayed late on Tuesday. The numbers above come from the dashboard and may still change by a few per cent, as the last hour of Friday is not in yet.</p><hr style="border:none;border-top:1px solid #eee"><p style="font-size:11px;color:#999;text-align:center">You get this mail because you are on the list.<br>Unsubscribe</p></div>"""
OLD = """<html><head><title>Home page</title></head><body bgcolor=white text=black><center><h1>Welcome to my page!</h1><font size=2 face=Verdana>Last changed: <i>12 May 1999</i></font></center><hr width=80%><img src=pic.png align=left hspace=10 vspace=4 width=90 height=60><p>This is a page about <a href=trains.html>model trains</a>. <font size=+1>It is new.</font>
<p>Some links:<dl><dt>Clubs<dd>North, South <tt>(tel. 555-0199)</tt><dt>Shops<dd>None any more</dl><br clear=all><ol type=a start=3><li>Tracks<li>Engines<li value=9>Smoke</ol><pre>  H0    1:87
  N     1:160</pre><address>webmaster</address><p align=right>&copy; me</body></html>"""


def real():
    for name, text in ("article", ARTICLE), ("manual", MANUAL), ("mail", MAIL), ("old page", OLD):
        for n in range(4 if "px" in text else 1):
            for width in 1000, 640, 375:
                add("real", f"{name}, {f'change {n}' if n else 'as written'}, {width} wide", changed(text, f"{name}{n}") if n else text, (width, 800))


# --- 2. phase 5a, one rule at a time, in the notation of blocks.py: [css|children] is a div, "$" stands for each value, "$1" and "$2" for its parts ---

ARIAL = "body{font:16px/22px Arial}"
FLAT = AHEM + "b{font-weight:400}"  # Ahem has no bold face, and what a made-up one does to widths is asked in cases of its own
WS = "normal nowrap pre pre-wrap pre-line break-spaces".split()
ALIGN = "baseline sub super top bottom middle text-top text-bottom 7px -5px 30% 1em".split()
SQUARES = [
    ("*lines", "[width:200px;height:190px|XXX XX XXXX <b>X XXX</b> XX X[$|XX XXX XXXXX X]XXX X]", "margin:10px", "padding:3px;border:2px solid", "display:inline-block;width:90px", "text-indent:30px"),
    ("*alignment of lines", "[width:210px;height:190px;text-align:$|XXX XX <b>XXXX X</b> XXX XX X XXXXX XX]", "left", "right", "center", "justify", "start", "end", "justify;text-align-last:center", "justify;text-align-last:justify"),
    ("line-height", "[width:200px;line-height:$1|XXX <span style='line-height:$2'>XX XX XXX</span> XXXX X]", "20px~normal", "1~2", "30px~10px", "0~20px", "150%~1.5", "normal~3em", "2~80%", "5px~40px"),
    ("*vertical-align", "[width:240px;height:150px;line-height:30px|XX <span style='vertical-align:$;font-size:12px'>XXX</span> X <span style='vertical-align:$;line-height:46px'>XX</span> XXX X]", *ALIGN),
    ("vertical-align of a box", "[width:240px;line-height:30px|XX <i style='display:inline-block;width:20px;height:50px;margin:3px 0 4px;vertical-align:$'></i> XXX <i style='display:inline-block;width:9px;height:70px;vertical-align:top'></i>]", *ALIGN),
    ("nested vertical-align", "[line-height:26px|XX <span style='vertical-align:$1'>X <span style='vertical-align:$2;font-size:30px'>X</span> X</span> X]", "top~super", "bottom~middle", "10px~10px", "sub~text-top", "middle~bottom", "super~top"),
    ("baseline of an inline block", "[|XX <span style='display:inline-block;padding:4px;$'>XXX<br>XX</span> X]", "", "overflow:hidden", "height:70px", "line-height:40px", "margin-bottom:11px;overflow:auto", "width:0", "contain:layout", "display:inline-flow-root"),
    ("inline block with blocks inside", "[|X <span style='display:inline-block;border:1px solid;$1'>[$2|XX][height:12px|]</span> X]", "~", "~height:50px", "~position:absolute", "~overflow:hidden", "width:120px~margin:9px", "~display:none", "~float:left"),
    ("*size of an inline block", "[width:200px;height:200px|XX <span style='display:inline-block;$'>XX XXX XXXX</span> XX]", "", "width:50%", "max-width:90px", "min-width:170px", "width:min-content", "margin:5px 12px;padding:3px", "width:100%", "height:50%"),
    ("*inline boxes over lines", "[width:150px;height:160px;line-height:32px|XX <span style='$'>XXX XX <b>XXXX</b> X</span> XX]", "padding:0 9px", "border:3px solid", "margin:0 13px", "margin-left:-15px", "padding:5px 7px;border:2px solid;box-decoration-break:clone;-webkit-box-decoration-break:clone", "position:relative;top:4px;left:6px", "padding-left:200px"),
    ("empty inline boxes", "[width:150px|[height:5px|]$[height:5px|]]", "<b></b>", "<b> </b>", "<b style='padding:1px'></b>", "<b style='margin:0 5px'></b>", "<b style='border:1px solid'></b>", "X<b></b>X", "XXXXX <b></b> XXXXX", "<b style='line-height:50px'></b>X", "<b style='padding-left:140px'></b>XX", "<br>", "X<br><b></b>", "<b><br></b>", "&#8203;", "&nbsp;"),
    ("letters and words apart", "[width:230px;$|XX XXX <b>XX</b> X XXXX &nbsp; XX]", "letter-spacing:3px", "letter-spacing:-2px", "letter-spacing:.1em", "word-spacing:12px", "word-spacing:-9px", "word-spacing:50%", "letter-spacing:2px;word-spacing:5px;text-align:justify"),
    ("text-indent", "[width:200px;text-indent:$|XX XXX XX XXXX<br>X XX[|XX XXXX XXX]X]", "40px", "-15px", "25%", "190px", "calc(10% + 3px)", "2em hanging", "30px each-line"),
    ("white space", "[width:170px;white-space:$|  XX   XXX\n  XXXX XX \tX\n\n<b> X </b> XXX XX  ]", *WS),
    ("white space around elements", "[width:300px|XX$XX]", " <b> X </b> ", "<b> X</b>", "<b>X </b> ", " <b></b> ", "\n<!-- --> \n", "<br> ", " <br>", " <wbr> ", "<i style='display:inline-block'> X </i>", " <i style='position:absolute'>X</i> ", " <i style='float:left'>X</i> ", "<i style='display:none'>X</i> "),
    ("white space at line ends", "[width:100px;white-space:$;border:1px solid|XXXXX <b style='padding:0 1px'>  </b> XXX   XX XX    XXXX     ]", *WS),
    ("tabs", "[white-space:pre;tab-size:$|X\tXX\tX\n\tXXX<b>\tX</b>\t\tX\nXXXXXXXXXX\tX]", "8", "4", "0", "35px", "3.5"),
    ("tabs that move", "[white-space:pre;$|XX\tX\n\tX]", "padding-left:7px", "text-indent:15px", "letter-spacing:2px", "word-spacing:9px", "text-align:right;width:300px"),
    ("long words", "[width:110px;$|XX XXXXXXXXXXXXXX X XXX <b>XXXX</b>XXXXX]", *(f"{p}:{v}" for p, v in (("overflow-wrap", "normal"), ("overflow-wrap", "break-word"), ("overflow-wrap", "anywhere"), ("word-break", "break-all"), ("word-break", "keep-all"), ("word-break", "break-word"), ("line-break", "anywhere"))), "white-space:nowrap;overflow-wrap:anywhere"),
    ("shrink to fit and long words", "[width:min-content;border:1px solid;$|XX XXXXXX X]", "", "overflow-wrap:break-word", "overflow-wrap:anywhere", "word-break:break-all", "word-break:break-word", "white-space:nowrap", "text-indent:30px", "hyphens:none"),
    ("widths of a paragraph", "[width:400px|[width:$;border:1px solid;padding:0 3px|XX <b style='margin:0 5px'>XXXX</b><br>XXX X <i style='display:inline-block;width:33px'></i>]]", "min-content", "max-content", "fit-content"),
    ("br and wbr", "[width:140px|$]", "XX<br>XX", "XX<br><br>XX", "XX<br>", "<br>XX", "XXXX<wbr>XXXX", "XXX<wbr>XXX<wbr>XXX", "<nobr>XXXX<wbr>XXXXXX XX</nobr>", "XX<br style='line-height:50px'>X", "XX <br> XX", "XX<br style='display:none'>X"),
    ("blocks in inline boxes", "[width:200px|XX <span style='$1'>XXX [$2|XX] XX</span> X]", "~", "padding:4px;border:2px solid~margin:12px 0", "~height:0", "position:relative;left:9px~width:50%", "~display:none", "~position:absolute", "~float:right", "font-size:30px~font-size:10px", "~margin:-10px 0 5px", "margin:0 30px~"),
    ("nothing but a block in an inline box", "[width:200px|[height:9px;margin-bottom:11px|]<span style='$'>[margin:15px 0|XX]</span>[height:9px|]]", "", "padding:3px", "border-left:3px solid", "line-height:50px"),
    ("clamped and cut", "[width:120px;$|XXX XX XXXX XX XXX X]", "overflow:hidden;text-overflow:ellipsis;white-space:nowrap", "display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden", "max-height:30px;overflow:hidden", "height:3lh"),
    ("text-wrap", "[width:210px;text-wrap:$|XX XXX XXXX XX XXX XX X]", "wrap", "nowrap", "balance", "stable"),
    ("inline blocks from the right", "[width:200px;direction:rtl;font-size:0|" + "".join(f"<i style='display:inline-block;width:{w}px;height:9px;margin:$'></i>" for w in (40, 55, 80, 30)) + "]", "0", "2px 9px 0 3px"),
    ("quirks: line height", "<!-- -->[|<img src=pic.png width=30 height=30>][font-size:40px|<b style='font-size:10px'>X</b>]"),
]
SPACES = {"no-break": "&nbsp;", "em": "&emsp;", "thin": "&thinsp;", "zero width": "&#8203;", "ideographic": "&#12288;", "narrow no-break": "&#8239;", "figure": "&#8199;", "word joiner": "&#8288;", "hair": "&#8202;", "zero width no-break": "&#65279;", "line separator": "&#8232;", "zero width joiner": "&#8205;"}  # not form feed: the standard wants a visible sign for it and does not say how wide
FONTS = """serif|sans-serif|monospace|system-ui|cursive|fantasy|Times|Helvetica|Arial|Courier|Courier New|Menlo|Monaco|Georgia|Verdana|Trebuchet MS|Palatino|Avenir|Futura|Gill Sans|Hoefler Text|Arial Black|-apple-system,Georgia|BlinkMacSystemFont,Georgia
|ui-monospace,Menlo|Nowhere Sans,Verdana|'Times New Roman',serif|Helvetica Neue|Impact|Tahoma|TIMES|monospace,monospace""".replace("\n", "").split("|")
LONG = "See https://www.example.org/a/very/long/path/with-hyphens/and_underscores/index.html?query=one&amp;other=two%20three#part-4 or mail first.last@example.org, state-of-the-art and/or 1,234,567.89-1.5 x86_64-apple-darwin (e.g.) \"quoted\" 50% - 3/4 -- end&hellip;"
SCRIPTS = {
    "Chinese": "&#25105;&#20204;&#22312;&#36825;&#37324;&#65292;&#20320;&#20204;&#22312;&#37027;&#37324;&#12290;&#12300;&#22825;&#27668;&#24456;&#22909;&#12301;&#65292;&#20182;&#35828;&#65306;&#26126;&#22825;&#20063;&#26159;&#65288;&#22823;&#27010;&#65289;&#12290;",
    "Japanese": "&#26085;&#26412;&#35486;&#12398;&#25991;&#31456;&#12399;&#12289;&#12402;&#12425;&#12364;&#12394;&#12392;&#12459;&#12479;&#12459;&#12490;&#12391;&#12377;&#12290;&#12467;&#12531;&#12500;&#12517;&#12540;&#12479;&#12540;&#12434;&#12388;&#12363;&#12387;&#12390;&#12289;&#26360;&#12365;&#12414;&#12375;&#12423;&#12358;&#65281;",
    "Korean": "&#50504;&#45397;&#54616;&#49464;&#50836; &#49464;&#44228;, &#50724;&#45720;&#51008; &#45216;&#50472;&#44032; &#51339;&#49845;&#45768;&#45796;. &#45236;&#51068;&#46020; &#44536;&#47092; &#44163;&#51077;&#45768;&#45796;.",
    "Cyrillic": "&#1057;&#1098;&#1077;&#1096;&#1100; &#1077;&#1097;&#1105; &#1101;&#1090;&#1080;&#1093; &#1084;&#1103;&#1075;&#1082;&#1080;&#1093; &#1092;&#1088;&#1072;&#1085;&#1094;&#1091;&#1079;&#1089;&#1082;&#1080;&#1093; &#1073;&#1091;&#1083;&#1086;&#1082;, &#1076;&#1072; &#1074;&#1099;&#1087;&#1077;&#1081; &#1095;&#1072;&#1102;.",
    "Greek": "&#922;&#945;&#955;&#951;&#956;&#941;&#961;&#945; &#954;&#972;&#963;&#956;&#949;, &#964;&#953; &#954;&#940;&#957;&#949;&#953;&#962; &#963;&#942;&#956;&#949;&#961;&#945;; &#922;&#945;&#955;&#940;.",
    "accents": "C&oslash;penhagen, S&atilde;o Paulo, &#321;&oacute;d&#378;, na&iuml;ve caf&eacute; &agrave; la carte, &#7877; &#7919; stra&szlig;e",
    "combining marks": "cafe&#769; noe&#776;l n&#771;andu a&#778;ngstro&#776;m e&#803;&#770; z&#808;&#780;",
    "emoji": "Done &#128640; and &#10084;&#65039; or &#128077;&#127997; with &#128104;&#8205;&#128105;&#8205;&#128103; and &#127465;&#127466; &#9989; 1&#65039;&#8419; end",
    "arrows and signs": "a &rarr; b &harr; c &#10003; done &#9733;&#9733;&#9734; &euro;5 &#8734; &#8804; 3 &#9474;&#9472;&#9484; &#8984;K &#9650;",
    "Hindi": "&#2344;&#2350;&#2360;&#2381;&#2340;&#2375; &#2342;&#2369;&#2344;&#2367;&#2351;&#2366;, &#2310;&#2332; &#2325;&#2366; &#2342;&#2367;&#2344; &#2309;&#2330;&#2381;&#2331;&#2366; &#2361;&#2376;&#2404;",
}
GLYPHS = [
    ("fonts", f"[width:330px;font:17px $|{P} <b>Bold words</b> and <i>slanted ones</i>, <b><i>both</i></b>.]", *FONTS),
    ("generic families and size", f"[font-family:$|Text <code>code</code> <kbd style='font-family:monospace,monospace'>key</kbd> <small>small</small> <big>big</big>[width:220px|{P}]]", "serif", "monospace", "Menlo,monospace"),
    ("sizes", f"[width:300px;font-size:$|{P}]", "9px", "10.5px", "11.2px", "13.3333px", "0", ".5px", "1.17em", "87.5%", "larger", "x-small", "xx-large", "15.008px", "40px", "clamp(14px,2.3vw,30px)"),
    ("weights", f"[width:310px;font-family:$1;font-weight:$2|{P} {Q}]", *(f"{f}~{w}" for f in ("system-ui", "Helvetica Neue", "Avenir", "Georgia") for w in (100, 300, 500, 600, 800, 900))),
    ("made-up faces", f"[width:310px;font-family:$|{P} <b>Heavy</b> <i>leaning</i>]", "Monaco", "Impact", "Papyrus", "Apple Chancery", "PingFang SC", "Hiragino Sans"),
    ("normal line height", f"[width:300px;font:$/normal Times|{P} <span style='font-family:Menlo'>Menlo</span> <span style='font-family:Verdana;font-size:1.3em'>Verdana</span>]", "12px", "16px", "19px", "24.5px"),
    ("runs inside a line", f"[width:$|{Q} {P}]", "250px", "333px", "min-content", "max-content"),
    ("one word in parts", "[width:$|un<b>believ</b>able, A<i>V</i>A <b>T</b>o, of<b>f</b>ice W<span>A</span>VE fi<span></span>nd]", "90px", "300px", "max-content"),
    ("shaping", "[width:max-content;$|AVATAR To Ty We. office affluent fjord 1/2 11:07]", "", "font-kerning:none", "font-variant-ligatures:none", "letter-spacing:1px", "font-feature-settings:'kern' 0", "font-variant-numeric:tabular-nums;font-family:system-ui", "font-variant:small-caps", "text-rendering:optimizeSpeed", "font-stretch:condensed;font-family:Helvetica Neue", "font-family:Hoefler Text", "word-spacing:.3em"),
    ("own width", f"[$1;border:1px solid|{Q}]$2", "float:left~", "display:inline-block~", "width:fit-content~", "width:max-content;font:13.3px Verdana~", "display:inline-block;letter-spacing:.07em~", "position:absolute;font:15.01px system-ui~"),
    ("long words and addresses", f"[width:$1;$2|{LONG}]", "300px~", "120px~", "min-content~", "210px~overflow-wrap:anywhere", "210px~word-break:break-all", "210px~word-break:break-word", "170px~font-family:Menlo", "260px~line-break:strict"),
    ("punctuation at line ends", "[width:$|Yes! (No?) \"Well...\" [a] {b} it's 'so' - and; that: is, all. A/B 3.5% $5 #7 @you *star* a&mdash;b c&ndash;d &laquo;e&raquo; &iquest;f?]".replace("[a] ", "").replace("$5", "&#36;5"), "1px", "35px", "60px", "90px", "140px"),
    ("hyphens", "[width:$1;hyphens:$2|extra&shy;ordi&shy;nary well-known co-op&shy;er&shy;ation non&#8209;breaking anti-<b>dis</b>&shy;establish a--b -5 x-]", *(f"{w}~{h}" for w in ("60px", "100px", "150px", "min-content") for h in ("manual", "none"))),
    *((f"{name} space", f"[width:$|One{s}two {s}three{s} four{s}{s}five six{s}seven eight]", "100px", "min-content", "max-content") for name, s in SPACES.items()),
    *((name, f"[width:$1;font-family:$2|{text}<b>{text}</b>]", "130px~Arial", "210px~Times", "max-content~system-ui", "min-content~Arial", "170px;line-height:normal~Georgia") for name, text in SCRIPTS.items()),
    ("rules for East Asian lines", f"[width:$1;$2|{SCRIPTS['Japanese']} abc {SCRIPTS['Chinese']} {SCRIPTS['Korean']}]", *(f"90px~{r}" for r in ("word-break:keep-all", "word-break:break-all", "line-break:loose", "line-break:strict", "line-break:anywhere", "text-align:justify")), "143px~", "143px~text-spacing-trim:space-all"),
    ("a language chooses the font", f"<div lang=$>[width:150px;font-family:serif|{SCRIPTS['Chinese']}]</div>", "ja", "zh-Hans", "zh-Hant", "ko", "en"),
    ("justified", f"[width:290px;text-align:justify;$|{P} {Q}<br>{P}]", "", "text-align-last:justify", "word-spacing:3px", "text-justify:none", "white-space:pre-wrap", "text-justify:inter-character"),
    ("text-transform", "[width:180px;text-transform:$|the quick stra&szlig;e o'neil's &#64257;ne e-mail 3rd &eacute;t&eacute; &#499; <b>mixed</b>Word]", "uppercase", "lowercase", "capitalize", "full-width", "none"),
    ("sub and sup", "[width:200px;line-height:$|E = mc<sup>2</sup> and H<sub>2</sub>O, x<sup>a<sup>b</sup></sup> y<sub>i<sup>j</sup></sub> on the next line too<sup>[1]</sup>]".replace("[1]", "1"), "normal", "1.5", "18px"),
    ("*sideways", f"[width:240px;height:200px|{P}[margin:5px;border:1px solid;$|{Q}]]", "", "writing-mode:vertical-rl", "writing-mode:vertical-lr;text-orientation:upright", "writing-mode:vertical-rl;text-orientation:sideways", "writing-mode:sideways-lr"),
    ("sideways and East Asian", f"[writing-mode:$;height:170px|{SCRIPTS['Japanese']} abc 2026 <b>{SCRIPTS['Chinese']}</b>]", "vertical-rl", "vertical-lr", "vertical-rl;text-orientation:upright", "vertical-rl;text-orientation:sideways"),
    ("sizes in glyphs", "[width:$1;height:1em;font:17px $2|]", *(f"{v}~{f}" for v in ("10ch", "10ex", "10cap", "10ic", "3lh") for f in ("Arial", "Georgia", "Menlo", "system-ui"))),
    ("font shorthand and inheritance", f"[font:$|{Q}]", "italic 700 15px/2 Georgia", "caption", "small-caps 14px/20px Verdana", "12px/normal Courier", "menu"),
]

# --- 3. phase 5b ---

FLOATS = [
    ("*floats", "[width:240px;height:200px;border:1px solid|XX[float:$1;width:70px;height:45px;margin:4px|][float:$2;width:90px;height:30px|]XXX XX XXXXX X XXX XX XXXX XX XXX]", "left~left", "left~right", "right~right", "inline-start~inline-end"),
    ("floats that do not fit", "[width:200px|[float:left;width:90px;height:40px|][float:left;width:80px;height:20px|][float:$|]XX XXX X[float:right;width:50px;height:10px|]]", *(f"{s};width:{w}px;height:25px" for s in ("left", "right") for w in (25, 60, 115, 220))),
    ("a float inside a line", "[width:200px|XXX <b style='float:$'>XXX</b> XXXX XX XXX XX XXXX]", "left", "right", "left;height:0", "right;width:100%", "left;margin:9px -5px"),
    ("*clear", "[width:220px;height:200px|[float:left;width:60px;height:70px|][float:right;width:50px;height:40px|]XX [clear:$;margin-top:12px|XX XXX]X]", "left", "right", "both", "none", "inline-start"),
    ("clear on a float and a br", "[width:220px|[float:left;width:60px;height:50px|]$ XX XXX]", "<b style='float:left;clear:left'>XX</b>", "XX<br clear=all>", "XX<br style='clear:both'>", "<b style='float:right;clear:left'>XX</b>"),
    ("a new context beside floats", "[width:240px|[float:left;width:90px;height:50px;margin:5px|][float:right;width:40px;height:20px|][$;border:2px solid|XX XXX XX]XX]", "overflow:hidden", "display:flow-root", "overflow:hidden;width:130px", "overflow:auto;margin-left:30px", "display:flow-root;width:100%", "display:flow-root;margin-left:120px", "overflow:hidden;clear:left", "display:flow-root;min-width:190px"),
    ("floats taller than their parent", "[$|XX[float:left;width:40px;height:70px|]X][width:200px|XXX XX XXXX XXX XX][clear:both|X]", "width:200px", "width:200px;overflow:hidden", "width:200px;display:flow-root;padding:4px", "width:200px;height:30px", "float:left", "display:inline-block", "position:absolute", "width:200px;min-height:50px;border-bottom:1px solid"),
    ("*size of a float", "[width:200px;height:200px|[float:left;border:1px solid;$|XX XXX XX XXXX]X]", "", "width:50%", "max-width:70px", "min-width:150px;margin:0 9px", "width:min-content", "padding:0 10%", "width:auto;height:50%"),
    ("shrinking around floats", "[width:200px|[$1;border:1px solid|[float:left;width:60px;height:20px|][float:$2;width:70px;height:20px|][clear:both|XX]]]", "float:left~left", "float:left~right", "display:inline-block~left", "position:absolute~left", "width:min-content~left", "width:max-content~right"),
    ("negative margins on floats", "[width:200px;margin-left:40px|[float:$;width:80px;height:40px|]XXX XX XXXX XX XXX XX]", "left;margin-left:-30px", "left;margin-right:-30px", "right;margin-right:-25px", "left;margin-top:-15px", "left;margin-bottom:-25px", "left;margin-right:-80px", "right;margin-left:-90px"),
    ("a float and margins", "[width:200px|[height:10px;margin-bottom:20px|][float:left;width:50px;height:30px|][margin-top:$|XX XXXX XXX]]", "35px", "5px", "-10px"),
    ("a float and a thin line", "[width:200px;line-height:$|[float:left;width:50px;height:33px|]XX XXX XX XXXX XX XXX XXXX]", "10px", "20px", "33px", "40px"),
    ("a float with a block inside", "[width:200px|[float:left;$|[float:left;width:30px;height:60px|]XX[margin:7px 0|XXX]]XXXX XX]", "", "width:50%", "position:relative;top:5px"),
    ("position and float", "[position:relative;width:200px;height:100px|XX [float:left;position:$;top:5px;left:6px|XXX]XXX]", "relative", "absolute", "fixed", "sticky"),
]
# A marker is no element. Only what follows it on the line shows how wide it is, so each item has a bold word.
LIST = "<li><b>One</b></li><li>Two <b>words</b> and some more to fill the line<ol><li>Inner</li></ol></li><li value=9>Nine</li>"
CONTENT = "<style>.t::before{content:$1}.t::after{content:$2}</style>[width:200px|<span class=t title='a title' lang=en>words here</span> and <b class=t>more</b>]"
LISTS = [
    ("list types", f"[width:240px|<ul style='list-style-type:$'>{LIST}</ul>]", *"disc circle square decimal decimal-leading-zero lower-alpha upper-roman lower-greek none '-' disclosure-open cjk-decimal".split()),
    ("markers inside", f"[width:240px|<ol style='list-style:$ inside'>{LIST}</ol>]", *"disc square decimal upper-roman lower-latin none hebrew '&gt;'".split()),
    ("a picture as marker", f"[width:240px;font-size:$1|<ul style='list-style:url(dot.png) $2'>{LIST}</ul>]", "16px~inside", "16px~outside", "40px~inside"),
    ("numbers", "[width:200px|<ol $><li><b>a</b><li><b>b</b><li value=2><b>c</b></ol>]", "start=5", "reversed", "reversed start=3", "type=I", "type=a start=27", "style='list-style:inside decimal' start=99", "style='list-style:inside' reversed"),
    ("items without text", "[width:200px|<ul><li></li><li>[$|]</li><li><p>a</p></li><li><br></li><li style='line-height:40px'></li><li style='overflow:hidden'></li></ul>]", "", "height:20px", "display:none"),
    ("other boxes as items", "[display:list-item;$|text][display:list-item;list-style-position:inside;$|text]", "margin-left:30px", "margin-left:30px;font:30px Georgia", "margin-left:30px;list-style-type:lower-roman"),
    ("default lists", f"[width:300px|<ul>{LIST}</ul><dl><dt>Term<dd>Meaning</dl><menu><li>x</menu><dir><li>y</dir>]"),
    ("styled markers", f"<style>li::marker{{$}}</style>[width:200px|<ol style='list-style-position:inside'>{LIST}</ol>]", "font-size:30px", "content:'* '", "font-weight:bold"),
    ("counters", "<style>div{counter-reset:$1}p{counter-increment:$2}p::before{content:$3}</style>[width:260px|<p>a<p>b[|<p>c<p>d]<p>e]", "n~n~counter(n) ' '", "n 9~n 5~counter(n,upper-roman) '. '", "n~n~counters(n,'.') ' '", "n~n -1~counter(n,lower-alpha)", "none~n 100~counter(n) counter(m)", "n~none~'sec ' counter(n,'x')"),
    ("generated content", CONTENT, "'before '~' after'", "attr(title)~attr(nothing) '!'", "open-quote~close-quote", "open-quote open-quote~close-quote close-quote", "url(pic.png)~''", "'a\\A b';white-space:pre~none", "normal~'x';display:block", "'';display:inline-block;width:30px;height:10px~'';padding:5px", "'x';float:left~'y';position:absolute", "'';display:block;clear:both~'\\2192'", "url(gone.png)~'z'", "counter(list-item)~'a' / 'b'"),
    ("quotes", "[width:300px;quotes:$|He said <q>she said <q>no</q> twice</q>.]", "auto", "none", "'&lt;&lt;' '&gt;&gt;' '(' ')'", "'ab' 'cd'"),
    ("clearfix", "<style>.c::after{content:'';display:$;clear:both}</style><div class=c style='border:1px solid'>[float:left;width:30px;height:50px|]x</div>y", "block", "table", "inline"),
]
FIT = "fill contain cover none scale-down".split()
VIEW = "viewBox='0 0 30 20'"
PICTURES = [
    ("pictures", "[width:200px;height:150px|a <img src=pic.png $> b]", "", "width=30", "height=30", "width=50 height=10", "width=50%", "style='width:50%'", "style='height:50%'", "style='max-width:40px'", "style='max-height:30px'", "style='min-width:150px'", "style='min-height:90px;max-width:50px'", "style='width:90px;max-height:20px'", "style='width:auto;height:auto' width=10 height=10", "style='height:auto' width=90 height=10",
     "style='padding:5px 10px;border:2px solid;box-sizing:border-box;width:50px'", "style='padding:5%'", "style='aspect-ratio:1;width:50px'", "style='aspect-ratio:auto 1;width:50px'", "style='width:min-content'", "style='width:stretch'", "border=3", "style='vertical-align:middle'", "style='display:block;margin:0 auto'", "align=right", "align=top", "align=middle", "hspace=9 vspace=4", "style='float:left;width:33%'", "style='object-fit:cover;width:80px;height:80px'"),
    ("object-fit does not change a box", "[|" + "".join(f"<img src=pic.png style='object-fit:{f};width:70px;height:$'>" for f in FIT) + "]", "70px", "auto", "10px"),
    ("a missing picture", "[width:200px|a <img $> b]", "src=gone.png", "src=gone.png alt=''", "src=gone.png alt='A long text instead of it'", "src=gone.png width=50 height=40", "src=gone.png alt=Short width=50 height=40", "", "alt=words", "src=gone.png style='aspect-ratio:2;width:60px'", "src='' alt=x"),
    ("other picture files", "[width:200px|<img src=$1 style='$2'>]", "wide.svg~", "wide.svg~width:80px", "ratio.svg~", "ratio.svg~height:40px", "plain.svg~", "plain.svg~width:80px", "ratio.svg~float:left", "dot.png~width:100%", "half.svg~", "pic.jpg~", "pic.gif~width:50px"),
    ("svg", "[width:200px|a <svg $><rect width=9 height=9 /></svg> b]", "", "width=50", "height=50", "width=50 height=20", VIEW, VIEW + " width=60", VIEW + " height=60", VIEW + " style='width:60px'", VIEW + " style='height:60px'", VIEW + " width=1em height=1em", "width=50%", VIEW + " width=100% height=100%", VIEW + " style='max-width:90px;display:block'", "viewBox='0 0 0 0'", VIEW + " preserveAspectRatio=none width=80",
     "style='padding:4px;border:1px solid' width=20 height=20", VIEW + " style='width:auto;height:auto' width=20 height=90", VIEW + " style='float:right'", VIEW + " style='position:absolute;height:30px'", "style='aspect-ratio:3'"),
    ("svg in a height", "[height:80px;width:300px|<svg $></svg>]", VIEW + " height=100%", VIEW + " width=100% height=50%", "height=50%"),
    ("video, canvas, iframe and others", "[width:350px|a <$></$> b]".replace("</$>", "</video></canvas></iframe></object></audio>"), "video", "video width=90", "video width=90 height=40", "video controls", "video poster=pic.png", "canvas", "canvas width=70 height=30", "canvas width=70 height=30 style='width:35px'", "canvas style='width:60px'", "iframe", "iframe width=100 height=50", "iframe frameborder=0", "iframe style='width:50%;border:0'", "iframe srcdoc='<p>x' height=40", "audio", "audio controls", "embed", "object", "object width=40 height=30",
     "video style='max-width:100%;height:auto' width=600 height=300", "iframe style='aspect-ratio:16/9;width:100%'"),
    ("hr", "[width:300px|text<hr $>text]", "", "width=100", "width=50% align=left", "size=8", "noshade", "style='margin:0'", "style='width:50px;border:0;height:3px'", "style='float:left;width:40px'", "color=red"),
    ("picture and lines", "[width:200px;line-height:$|words <img src=dot.png> more words and <img src=pic.png width=60> the end of them]", "normal", "10px", "50px", "0"),
    ("picture elements", "[width:200px|$]", "<picture><source srcset=dot.png><img src=pic.png></picture>", "<picture><source srcset=dot.png media='(max-width:10px)'><img src=pic.png></picture>", "<img srcset='dot.png 1x, pic.png 2x'>", "<img src=dot.png srcset='pic.png 60w' sizes=100px>", "<picture><source srcset=x type=image/none><img src=dot.png></picture>"),
]
FACE = "<style>@font-face{font-family:Mine;src:$1}</style>[width:220px;font:20px/24px Mine,$2|XX XXX <b>XXXX X</b> XX <i>XXX</i> Words]"
WEB = [
    ("web fonts", FACE, "url(Ahem.ttf)~Arial", "url(gone.ttf)~Arial", "url(gone.ttf)~Georgia", "url(gone.ttf),url(Ahem.ttf)~Arial", "url(gone.ttf);unicode-range:U+58~Arial", "url(Ahem.ttf);unicode-range:U+58~Arial", "url(Ahem.ttf);font-weight:700~Arial", "url(pic.png)~Verdana", "local(Georgia)~Arial", "local(Nowhere),url(Ahem.ttf) format('truetype')~Arial", "url(Ahem.ttf) format('unheard-of')~Arial",
     "url(Ahem.ttf);ascent-override:120%;descent-override:30%~Arial", "url(Ahem.ttf);size-adjust:50%~Arial", "url(Ahem.ttf);font-display:optional~Arial"),
    ("web fonts and lines", "<style>@font-face{font-family:Mine;src:url(Ahem.ttf)}</style>[font:20px Mine|XX <b style='font:$'>XXX</b>]", "14px Arial", "30px/1 Mine", "bold 20px Mine", "italic 20px Mine"),
]
DETAILS = "<details $><summary>More of this</summary>Loose words <p>A paragraph</p>[height:20px|]</details>after"
CONTROLS = """input|input value=text|input size=5|input type=checkbox|input type=radio|input type=button value=Press|input type=submit|input type=reset|input type=hidden|input type=number|input type=password value=abc|input type=search|input type=range|input type=color|input type=date|input type=file
|input type=image src=dot.png|input type=email placeholder=mail|input type=time|button>Go</button|button></button|button style='width:120px;height:50px'>Go</button|button style='padding:9px;font:20px Georgia'>Two<br>lines</button|button disabled><img src=dot.png> A</button|textarea></textarea|textarea rows=4 cols=10>some text</textarea
|select><option>One<option>Longer one</select|select></select|select multiple><option>One<option>Two</select|select size=3><option>One<option>Two</select|select><optgroup label=Group><option>In</optgroup></select|progress|progress value=.5|meter value=.5>x</meter
|input style='width:90px;padding:7px;border:1px solid;font:inherit'|input style='all:unset;width:50px'|input style='display:block;width:100%;box-sizing:border-box'|button style='all:unset'>Go</button|input type=checkbox style='width:30px;height:30px;margin:0'|select style='font-size:20px;padding:6px'><option>One</select""".replace("\n", "").split("|")
FORMS = [
    ("details", DETAILS, "", "open", "open style='padding:9px;border:1px solid'", "style='width:90px'"),
    ("parts of details", "[width:200px|$]", "<details><p>No summary</p></details>", "<details open><p>No summary</p></details>", "<details open><p>a</p><summary>Late</summary></details>", "<details open><summary style='display:block'>Block</summary>x</details>", "<details open><summary style='list-style:none'>None</summary>x</details>", "<details open><summary><h3 style='display:inline'>Head</h3></summary><details><summary>In</summary>y</details></details>"),
    ("a control in a line", "[width:320px|Name <$> after]", *CONTROLS),
    ("a control as it is", "<body style='font:20px Georgia'><$> x", *CONTROLS[:3], "button>Go</button", "textarea></textarea", "select><option>One</select", "input type=checkbox"),
    ("groups of controls", "[width:300px|$]", "<fieldset><legend>Title</legend>Text</fieldset>", "<fieldset><legend style='margin-left:30px'>A title</legend><p>Text</p></fieldset>", "<fieldset style='padding:0;border:0'><p>x</p></fieldset>", "<fieldset style='width:100px'>no legend</fieldset>", "<label>Name <input size=8></label><label><input type=checkbox> yes</label>", "<form><p>a</p></form><form>b</form>", "<button>[|block][|inside]</button>", "<fieldset style='width:min-content'><legend>One two</legend>a</fieldset>"),
]

# --- 4. the command "text" ---

TEXTS = {
    "pre": "<pre>  two  spaces\n\ttab\n\n\nend  </pre>after", "pre in a block": "<div style='white-space:pre-wrap'>a  b\n c</div><div style='white-space:pre-line'>a  b\n c</div><div style='white-space:nowrap'>a  b\n c</div>",
    "hidden parts": "a<p style='display:none'>no</p><p style='visibility:hidden'>no <b style='visibility:visible'>yes</b> no</p><p hidden>no</p><p style='opacity:0'>clear</p><p style='height:0;overflow:hidden'>cut</p><p aria-hidden=true>aria</p><p style='content-visibility:hidden'>skipped</p><p style='position:absolute;left:-999px'>away</p><p style='font-size:0'>zero</p>b",
    "text-transform": "<p style='text-transform:uppercase'>stra&szlig;e one</p><p style='text-transform:capitalize'>two words o'clock</p><p style='text-transform:lowercase'>THREE</p>",
    "lists": "Before<ul><li>one<li>two<ul><li>inner</ul><li></ul><ol start=4><li>four<li><p>five</p></ol>After", "br": "a<br>b<br><br>c<br><p>d<br></p>e<br>", "wbr and soft hyphens": "long<wbr>word co&shy;operate a&#8203;b c&#8288;d",
    "blocks in inline boxes": "a <span>b <div>c</div> d</span> e<b><p>f</p></b>g", "margins": "<h1>Head</h1><p>one</p><p>two</p><div>three</div><div style='margin:50px 0'>four</div><p style='margin:0'>five</p><section><p>six</p></section>seven<h2>eight</h2><blockquote>nine</blockquote>",
    "empty paragraphs": "a<p></p><p> </p><p>&nbsp;</p><div></div><p><br></p>b<div><div></div></div>c", "spaces": "  a  \n b <b> c </b> d<i> </i>e &nbsp; f&emsp;g\n<!-- x --> h ", "inline blocks": "a<span style='display:inline-block'>b</span>c <span style='display:inline-block'><p>d</p></span> e",
    "floats and positioned": "a<div style='float:left'>left</div>b<span style='position:absolute'>abs</span>c<span style='float:right'>right</span>d", "order of flex": "<div style='display:flex'><b style='order:2'>one</b><b style='order:1'>two</b></div>x", "contents": "a<div style='display:contents'>b</div>c<p style='display:contents'>d</p>e",
    "details": "<details><summary>Shut</summary>no<p>no</p></details><details open><summary>Open</summary>yes</details>end", "generated content": "<style>b::before{content:'no '}q::after{content:'x'}</style><b>word</b> <q>quoted</q>", "pictures": "a <img src=pic.png alt=words> b <svg><text>in svg</text><title>t</title></svg> c <video>old</video><canvas>old</canvas><iframe>old</iframe>d",
    "left out": "a<script>1</script><style>i{}</style><template>t</template><noscript>no script</noscript><!-- c -->b<title>late</title><object>object</object>c", "controls": "a <input value=in> <button>Press <b>me</b></button> <select><option>o</select> <textarea>area</textarea> <progress>p</progress> <label>label</label><fieldset><legend>Legend</legend>x</fieldset>z",
    "definition list": "<dl><dt>Term<dd>Meaning<dt>T2<dd><p>M2</p></dl>", "headings and rules": "a<hr>b<h3>c</h3><hr><hr>d<address>e</address><center>f</center><figure>g<figcaption>h</figcaption></figure>", "ruby": "<ruby>kan<rp>(</rp><rt>reading</rt><rp>)</rp></ruby> x",
    "scripts of the world": f"<p>{SCRIPTS['Japanese']}</p><p>{SCRIPTS['emoji']}</p><p>{SCRIPTS['combining marks']}</p><p>&#1513;&#1500;&#1493;&#1501; abc &#1506;&#1493;&#1500;&#1501;</p>", "a long line stays one": f"<div style='width:50px'>{P}</div>", "control characters": "a&#1;b&#27;[31mc&#127;d&#133;e&#155;f",
    "newlines between words": "one\ntwo\n\nthree<b>\nfour</b>\n<p>\nfive\n</p>\n", "a line of its own": "<span style='display:block'>a</span>b<b style='display:block'>c</b><p style='display:inline'>d</p><p style='display:inline'>e</p>", "hidden and white space": "a <span hidden>x</span> b<span style='visibility:hidden'> x </span>c", "body with a class": "<body style='text-transform:uppercase;white-space:pre'>a  b\nc",
}
OPEN = [
    ("automatic hyphens", "<div lang=$1>[width:$2;hyphens:auto|extraordinary internationalisation of Donaudampfschifffahrt responsibilities]</div>", "en~90px", "de~90px", "xx~90px", "en~min-content"),
    ("Thai", "[width:$|&#3626;&#3623;&#3633;&#3626;&#3604;&#3637;&#3594;&#3634;&#3623;&#3650;&#3621;&#3585;&#3623;&#3633;&#3609;&#3609;&#3637;&#3657;&#3629;&#3634;&#3585;&#3634;&#3624;&#3604;&#3637;&#3617;&#3634;&#3585;]", "60px", "100px", "min-content"),
    ("first letter and first line", "<style>p::$1{$2}</style>[width:200px|<p>Once upon a time there was a small engine.</p>]", "first-letter~font-size:40px;float:left", "first-letter~font-size:30px", "first-letter~margin-right:9px;padding:3px", "first-line~font-size:24px", "first-line~text-transform:uppercase", "first-line~letter-spacing:3px"),
    ("right to left", "[width:$1;direction:$2|&#1513;&#1500;&#1493;&#1501; <b>&#1506;&#1493;&#1500;&#1501;</b>, abc <i>def</i> 123. &#1605;&#1585;&#1581;&#1576;&#1575; <u>&#1576;&#1575;&#1604;&#1593;&#1575;&#1604;&#1605;</u>!]", "300px~rtl", "300px~ltr", "90px~rtl", "max-content~rtl"),
    ("Latin words and boxes from the right", "[width:200px;direction:rtl|One <b>two</b> three. <i style='display:inline-block;width:30px;height:9px'></i> <u>four</u> (five)]"),
    ("lines across and in columns", "[width:300px;columns:$|XX XXX XXXX XX XXX XX XXXX XXX XX XXX XXXX]", "2", "80px", "3;column-gap:0"),
    ("ruby", "[width:200px|a <ruby>word<rt>small reading</rt></ruby> b]"), ("initial-letter and hanging", "[width:120px;$|\"One two,\" three four, five.]", "hanging-punctuation:first last", "text-wrap:pretty", "text-autospace:normal", "text-box:trim-both cap alphabetic"),
]
TABLE_TEXT = "<table><caption>Cap</caption><tr><th>a<th>b<tr><td>1<td><p>2</p><tr><td></table>after<div style='display:table-cell'>c</div><div style='display:table-cell'>d</div>"

# --- 5. generated pages ---

WORDS = "a the of river engine stone, window. however; (perhaps) \"quoted\" well-known 1,250.75 I'm to-day &amp; WAVE To. office extraordinarily counter&shy;intui&shy;tively e.g. https://example.org/a-b/c_d?e=f&amp;g=1 user@example.org and/or 50% &mdash; a&ndash;b one&nbsp;two x&#8203;y Yes! No? A.B.C. ...".split()
OTHERS = [w for text in SCRIPTS.values() for w in text.split()]
TEXT_STYLE = {  # property: (how often, values)
    "font-family": (.2, ["Georgia", "Menlo", "Verdana", "system-ui", "Times", "monospace", "Helvetica"]), "font-size": (.2, ["12px", "13.3px", "20px", "1.4em", "80%", "27px"]), "font-weight": (.1, ["bold", "600"]), "font-style": (.08, ["italic"]), "line-height": (.15, ["normal", "1.5", "12px", "35px", "120%"]),
    "letter-spacing": (.05, ["1px", "-.5px", ".1em"]), "word-spacing": (.05, ["4px", "-1px"]), "text-transform": (.05, ["uppercase", "capitalize"]), "white-space": (.07, ["nowrap", "pre-wrap", "pre-line"]), "overflow-wrap": (.05, ["anywhere", "break-word"]), "word-break": (.05, ["break-all", "keep-all"]),
}
BLOCK_STYLE = TEXT_STYLE | {"text-align": (.35, ["right", "center", "justify"]), "text-indent": (.1, ["25px", "-10px", "10%"]), "margin": (.3, ["0", "9px 20px", "-5px 0 12px"]), "padding": (.15, ["5px", "0 7%"]), "width": (.15, ["70%", "fit-content", "min-content", "150px"]), "writing-mode": (.03, ["vertical-rl;height:200px"]), "hyphens": (.05, ["none"])}
INLINE_STYLE = TEXT_STYLE | {"padding": (.1, ["0 4px", "3px"]), "border": (.08, ["1px solid", "0 solid;border-left-width:5px"]), "margin": (.08, ["0 6px", "0 -3px"]), "vertical-align": (.15, ALIGN), "position": (.04, ["relative;top:3px;left:4px"]), "display": (.12, ["inline-block", "inline-block;width:60px", "inline-block;overflow:hidden", "block", "none"])}
FLOAT_STYLE = {"float": (.35, ["left", "left", "right"]), "clear": (.12, ["left", "right", "both"]), "width": (.45, ["70px", "35%", "120px", "min-content", "60%"]), "height": (.1, ["30px", "55px"]), "margin": (.4, ["0", "8px", "5px 12px 0 0", "15px 0", "-6px 0 0 -10px"]), "padding": (.2, ["4px", "2px 9px"]), "border": (.2, ["1px solid", "3px solid"]),
               "display": (.12, ["flow-root", "inline-block"]), "overflow": (.1, ["hidden"]), "position": (.05, ["relative;top:4px", "absolute"]), "max-width": (.08, ["90px", "50%"]), "font-size": (.1, ["13px", "22px"]), "text-align": (.1, ["center", "justify"]), "list-style": (.1, ["inside", "square", "none", "inside upper-roman"]), "line-height": (.1, ["normal", "30px"])}


def styled(r, values):
    return ";".join(f"{name}:{r.choice(choices)}" for name, (often, choices) in values.items() if r.random() < often)


def words(r, n):
    return " ".join(r.choice(OTHERS if r.random() < .12 else WORDS) for _ in range(n))


def inline(r, depth=0):
    out = []
    for _ in range(r.randint(1, 5 - 2 * depth)):
        kind = r.random()
        if kind < .5 or depth == 2:
            out.append(words(r, r.randint(1, 9)))
        elif kind < .6:
            out.append(r.choice(["<br>", "<wbr>", "<span></span>", "<img src=dot.png>", "<img src=pic.png width=30>"]))
        else:
            tag = r.choice("span span b i code a sub sup small em".split())
            out.append(f'<{tag} style="{styled(r, INLINE_STYLE)}">{inline(r, depth + 1)}</{tag}>')
    return r.choice([" ", " ", ""]).join(out)


def flow(r, depth=0):
    kind, style = r.random(), styled(r, FLOAT_STYLE)
    if kind < .45 or depth == 2:
        return f'\n<{(tag := r.choice(["p", "div", "div", "h3"]))} style="{style}">{words(r, r.randint(0, 14))}</{tag}>'
    if kind < .6:
        tag = r.choice(["ul", "ol"])
        return f'\n<{tag} style="{style}">' + "".join(f"<li>{words(r, r.randint(0, 8))}{flow(r, 2) if r.random() < .3 else ''}</li>" for _ in range(r.randint(1, 3))) + f"</{tag}>"
    if kind < .7:
        return f'\n{words(r, 3)} <{r.choice(["img src=pic.png", "img src=dot.png width=40", "hr", "svg " + VIEW + " width=50", "br clear=all", "input size=6", "canvas width=50 height=20"])} style="{style}"></svg></canvas> {words(r, 4)}'
    return f'\n<div style="{style}">{"".join(flow(r, depth + 1) for _ in range(r.randint(1, 3)))}</div>'


def generated(count):
    for n in range(count):
        r = random.Random(f"5a {n}")
        body = "".join(f'\n<p style="{styled(r, BLOCK_STYLE)}">{inline(r)}</p>' for _ in range(r.randint(1, 3)))
        add("random-5a", f"page {n}", f"<!DOCTYPE html><meta charset=utf-8><style>body{{font:16px/{r.choice(['22px', '1.4', 'normal'])} {r.choice(['Arial', 'Times', 'Georgia'])};width:{r.choice([180, 290, 455])}px}}</style>{body}")
    for n in range(count):
        r = random.Random(f"5b {n}")
        add("random-5b", f"page {n}", f"<!DOCTYPE html><meta charset=utf-8><style>body{{font:16px/20px {r.choice(['Arial', 'Georgia'])};width:{r.choice([240, 360, 520])}px}}</style>" + "".join(flow(r) for _ in range(r.randint(2, 5))))


# --- asking and judging ---

READ = """args => {
  const boxes = (%s)(args), range = document.createRange();
  [...document.querySelectorAll('*')].forEach((e, i) => {
    const b = boxes[i], tops = new Set(), words = [...e.childNodes].filter(n => n.nodeType == 3 && n.data.trim());
    if (e.parentElement && e.parentElement.closest('svg, select')) { boxes[i] = {tag: b.tag, inside: true}; return; }
    if (!b.drawn || !words.length || getComputedStyle(e).writingMode != 'horizontal-tb') return;
    for (const n of words) { range.selectNodeContents(n); for (const r of range.getClientRects()) if (r.width) tops.add(Math.round(r.top)); }
    b.lines = tops.size;
  });
  for (const e of document.querySelectorAll('svg, select')) e.replaceChildren();
  return {boxes, text: document.body.innerText};
}""" % blocks.READ


def files():
    from PIL import Image
    shutil.rmtree(PAGES, ignore_errors=True)
    os.makedirs(PAGES)
    shutil.copy(DATA / "layout/pages/fonts/Ahem.ttf", PAGES)
    for name, size in ("pic.png", (120, 80)), ("dot.png", (12, 9)), ("pic.jpg", (64, 48)), ("pic.gif", (31, 17)):
        Image.new("RGB", size, "teal").save(f"{PAGES}/{name}")
    for name, words_ in ("wide", "width='90' height='30'"), ("ratio", VIEW), ("plain", ""), ("half", "width='50%' " + VIEW):
        with open(f"{PAGES}/{name}.svg", "w") as f:
            f.write(f"<svg xmlns='http://www.w3.org/2000/svg' {words_}><rect width='9' height='9'/></svg>")


def ours_of(engine, cases):
    """Our program: boxes through "serve", and text as a person types it."""
    boxes = blocks.our_answers(engine, {n: c for n, c in cases.items() if c.group not in ("text", "exact")})
    program, got = Program(engine, PAGES), {n: {"boxes": b} for n, b in boxes.items()}
    for n in cases.keys() - boxes.keys():
        got[n] = {"text": program.run("text", os.path.join(PAGES, file_of(n)), "--width", str(cases[n].size[0]), "--height", str(cases[n].size[1]))}
    return got


def zeros(truth):
    boxes = blocks.zeros({n: t["boxes"] for n, t in truth.items() if t})
    return {n: {"text": "", "boxes": [b | ({"lines": 1} if "lines" in b else {}) for b in boxes[n]]} for n in boxes}


def plain(text):
    return "".join(c for c in text if c in "\n\t" or not (c < " " or "\x7f" <= c < "\xa0")).strip("\n")


def differs(case, want, got):
    """What is wrong as (kind, words), or None."""
    if want is None:
        return "no page", "Chromium did not open it"
    got = got or {}
    if case.group in ("text", "exact"):
        if got.get("text") is None:
            return "no text", "no answer"
        a, b = (text_lines(t["text"]) if case.group == "text" else plain(t["text"]).split("\n") for t in (want, got))
        at = next((i for i in range(max(len(a), len(b))) if a[i:i + 1] != b[i:i + 1]), None)
        return at if at is None else ("text", f"line {at + 1} is {a[at:at + 1]}, here {b[at:at + 1]}")
    want, got = want["boxes"], got.get("boxes")
    if isinstance(got, list) and len(got) == len(want):  # the inside of a picture or a control is not judged, but its elements are listed
        got = [w if w.get("inside") and isinstance(g, dict) and g.get("tag") == w["tag"] else g for w, g in zip(want, got)]
    # blocks.py allows 1 pixel in its group "later", and half a pixel in others.
    squares = AHEM in case.html
    wrong = blocks.differs(case._replace(group="squares" if squares else "later"), want, got)
    if wrong:
        return wrong
    for i, (w, g) in enumerate(zip(want, got)):
        if "lines" in w and w["lines"] != g.get("lines"):
            return "lines", f"box {i} {w['tag']} has {w['lines']} lines, here {g.get('lines')}"
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--css", default="", help="extra style for a browser engine, to break pages on purpose")
    ap.add_argument("--fails", action="store_true", help="print only what fails")
    ap.add_argument("groups", nargs="*")
    args = ap.parse_args()
    real()
    rules("5a", SQUARES, FLAT)
    rules("5a", GLYPHS, ARIAL)
    rules("5b", FLOATS, FLAT)
    for listed in LISTS, PICTURES, WEB, FORMS:
        rules("5b", listed, ARIAL)
    generated(300)
    documents = {"article": ARTICLE, "manual": MANUAL, "mail": MAIL, "old page": OLD} | {name: "<!DOCTYPE html><meta charset=utf-8>" + text for name, text in TEXTS.items()}
    for group in "text", "exact":
        for name, text in documents.items():
            add(group, name, text)
    rules("open", OPEN, ARIAL)
    known = list(dict.fromkeys(c.group for c in CASES))
    if set(args.groups) - set(known):
        ap.error(f"the groups are {', '.join(known)}")
    wanted = args.groups or known[:-1]
    cases = {n: c for n, c in enumerate(CASES) if c.group in wanted}
    blocks.PAGES, blocks.READ = PAGES, READ  # blocks.py opens the pages and asks for them, here with lines and text too
    files()
    for n, case in cases.items():
        with open(f"{PAGES}/{file_of(n)}", "w", encoding="utf-8") as f:
            f.write(case.html)
    truth = blocks.browser_answers("chromium", cases)
    ours = zeros(truth) if args.engine == "zeros" else blocks.browser_answers(args.engine, cases, args.css) if args.engine in BROWSERS else ours_of(args.engine, cases)
    counts, kinds = {g: [0, 0] for g in wanted}, collections.Counter()
    for n, case in cases.items():
        wrong = differs(case, truth.get(n), ours.get(n))
        counts[case.group][0] += not wrong
        counts[case.group][1] += 1
        kinds[wrong and wrong[0]] += 1
        if wrong or not args.fails:  # all of them, since known.py counts the lines
            name = case.name.replace("\n", " ").replace("\t", " ")
            print(ink("FAIL", ERROR) if wrong else ink("ok  ", DONE), f"[live Chromium] {case.group}: {name}" + (f": {wrong[1]} ({file_of(n)})" if wrong else ""))
    good, total = map(sum, zip(*counts.values()))
    print(table("flow", [(g, f"{a} of {b}") for g, (a, b) in counts.items()] + [("all", f"{good} of {total}")]))
    if good < total:
        print(table("wrong first in", [(k, str(v)) for k, v in kinds.most_common() if k]))
    return good < total or not total


if __name__ == "__main__":
    sys.exit(main())
