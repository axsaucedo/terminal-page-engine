"""Held checks for phase 3: computed styles against live Chromium, scripts off, the window 1000 by 800.

  style.py [--engine CMD|chromium|firefox|unstyled] [--held DIR] [--pages DIR] [--seeds N] [--fails] [GROUP ...]

The engine is asked as suite/pages.py asks it, with {"kind": "style"}, for the same twenty properties. Only values are judged that differ from
Chromium's with the page's own styles removed, so an engine that ignores style sheets gets none of them. "unstyled" is such an engine:
Firefox with the styles removed. Source of truth: live Chromium, on every check.

real        the held pages, named only by a number: one check for each page and property
damaged     open pages with their largest sheet damaged as authors damage them. Right: 98% of the values, and none lost that was right undamaged
small       the cases below, many to a page. Right: every judged value inside the case
generated   random pages with a fixed seed. Right: every judged value
"""
import argparse, asyncio, collections, os, pathlib, random, re, shutil, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "suite"))
import pages
from engine import DATA, DEFAULT, Program
from look import DONE, ERROR, ink, table

SOURCE = "live Chromium"
OUT = ROOT / "tmp/style"
GROUPS = "real", "damaged", "small", "generated"


# --- real sheets, damaged ---

def at(text, mark, r):
    """A place right after a mark, not in the last tenth, so that something is left to lose."""
    places = [m.end() for m in re.finditer(mark, text)]
    return r.choice(places[:max(1, len(places) * 9 // 10)])


def put(text, mark, new, r, times=1):
    for _ in range(times):
        i = at(text, mark, r)
        text = text[:i] + new + text[i:]
    return text


def drop(text, mark, r, times=1):
    for _ in range(times):
        i = at(text, mark, r)
        text = text[:i - 1] + text[i:]
    return text


def prefixes(text, r):
    text = re.sub(r"([;{]\s*)(display|box-sizing|position|float|color)(\s*:)", lambda m: m[1] + r.choice(["-moz-", "-webkit-", "-ms-", ""]) + m[2] + m[3], text)
    return put(text, "}", "\n.x::-moz-selection, p { color: red }\n.x::-webkit-frob, li { color: green }\n", r)


NAMED = "\nbody { font-family: 'Grüße', serif }\n"
DAMAGE = {
    "a closing brace lost": lambda t, r: drop(t, "}", r),
    "an opening brace lost": lambda t, r: drop(t, r"\{", r),
    "semicolons lost": lambda t, r: drop(t, ";", r, 12),
    "a string left open": lambda t, r: put(t, r"[;{]", "content: \"oops;", r),
    "unknown at-rules": lambda t, r: put(put(t, "}", "\n@frob x { p { color: red } } @frob y;\n", r, 4), "}", "\n@frob;\n", r, 4),
    "unknown properties": lambda t, r: put(put(t, r"\{", "*zoom: 1; frob: 2px (;) [}];", r, 6), r"\{", "_height: 1px; filter: progid:X.Y(a='#80000000', b=1); color: 12px;", r, 6),
    "vendor prefixes": prefixes,
    "a comment left open": lambda t, r: put(t, "[;}]", "/* oops ", r),
    "cut in the middle": lambda t, r: t[:r.randrange(len(t) // 4, len(t) * 3 // 4)],
    "strays between rules": lambda t, r: put(put(put(t, "}", ";", r, 4), "}", "<!-- ", r, 2), "}", " } ", r, 2),
    "Latin-1 without a word": lambda t, r: (t + NAMED).encode("cp1252", "replace"),
    "a wrong charset named": lambda t, r: ('@charset "windows-1251";' + t + NAMED).encode("utf-8"),
    "UTF-16 with a mark": lambda t, r: (t + NAMED).encode("utf-16"),
}
STRAINED = "css21-box docusaurus effective-go man7-open nginx-guide openbsd-ls python-json rust-book git-rebase postgres-select".split()


def copy(source, target):
    """Only what style needs. The originals are shared, so this copies and never links."""
    shutil.copytree(source, target, ignore=lambda folder, names: [n for n in names if not n.endswith((".html", ".css")) and not os.path.isdir(os.path.join(folder, n))])


def damaged(source):
    for name in STRAINED:
        copy(source / name, OUT / "whole" / name)
    for i, (what, change) in enumerate(DAMAGE.items()):
        for k in range(3):
            name = STRAINED[(i * 3 + k) % len(STRAINED)]
            target = OUT / f"damaged-{i}-{k}"
            copy(source / name, target)
            html = (target / "index.html").read_text("utf-8", "replace")
            sheet = max((f for f in target.rglob("*.css") if f.name in html), key=lambda f: f.stat().st_size)
            new = change(sheet.read_text("utf-8", "replace"), random.Random(i * 10 + k))
            sheet.write_bytes(new if isinstance(new, bytes) else new.encode())
            yield f"{what}, {name}", f"{target.name}/index.html", f"whole/{name}/index.html"


# --- small pages ---
# A line is a case: NAME // CSS // HTML. $ is the case's own section. CSS that starts with < is markup for the head.
# In a group with a * each case is a page of its own, and with a ? the pages have no doctype.

SMALL = r'''
# specificity and order
the later rule wins // $ p { color: red } $ p { color: green } // <p>x
a class beats many types // $ .a { color: green } section$ div p { color: red } $ section div p { color: red } // <div><p class=a>x</div>
an id beats classes // $ #k { color: green } $ .a.a.a.b { color: red } // <p id=k class="a b">x
:where counts nothing // $ p { color: green } $ :where(#k.a) { color: red } // <p id=k class=a>x
:is counts its strongest // $ :is(p, #none) { color: green } $ .a.a { color: red } // <p class=a>x
:not counts what is in it // $ p:not(#none) { color: green } $ p.a.a { color: red } // <p class=a>x
:nth-child of counts its list // $ :nth-child(1 of .a, #none) { color: green } $ p.a.a { color: red } // <p class=a>x
an attribute counts as a class // $ [title] { color: red } $ .a { color: green } $ p { color: blue } // <p class=a title=t>x
the universal selector counts nothing // $ p { color: green } $ * { color: red } $ *|* { font-size: 20px } // <p>x<b>y</b>
two declarations in one rule // $ p { color: red; color: green; display: inline; display: frob } // <p>x
# importance and style attributes
the attribute beats an id // $ #k { color: red } // <p id=k style="color: green">x
important beats the attribute // $ p { color: green !important } // <p style="color: red">x
important in the attribute // $ #k { color: red !important } // <p id=k style="color: green !important">x
important within one rule // $ p { color: green !important; color: red } // <p>x
spaces and case of important // $ p { color: green ! IMPORTANT; float: left!important; clear: both ! frob } $ p.a { color: red; float: right; clear: left } // <p class=a>x
important on a shorthand // $ p { font: 20px serif !important } $ p.a { font-size: 30px; font-family: x; text-transform: uppercase } // <p class=a>x
broken attributes //  // <p style="color: green; } float: left">x<p style="{color: red} ; float: left">x<p style="color: green; frob; float: left">x<p style="color: green; /* oops">x
an entity in the attribute //  // <p style="font-family: &quot;A B&quot;, c; color: gr&#101;en">x
a rule beats old attributes // $ td { background-color: green; text-align: right } // <table><tr><td bgcolor=red align=center>x</table>
even * beats old attributes // $ * { color: green; background-color: transparent } // <font color=red>x</font><table bgcolor=red><tr><td>x</table>
the browser's own rules are weaker than * // $ * { display: inline; font-weight: 300 } // <div><h1>x</h1><b>y</b></div>
# *layers
unlayered beats layered // @layer a { #k { color: red; float: left } } p { color: green } // <p id=k>x
the later layer wins // @layer a { p.a { color: red } } @layer b { p { color: green } } // <p class=a>x
the order is set first // @layer b, a; @layer a { p { color: green } } @layer b { p.a { color: red } } // <p class=a>x
important turns layers round // @layer a { p { color: green !important } } @layer b { p { color: red !important } } p { color: blue !important } // <p>x
nested layers // @layer a { @layer b { p { color: red } } p { color: green } } @layer a.b { p { font-size: 20px; color: blue } } // <p>x
layers without a name // @layer { p { color: red } } @layer { p { color: green } } // <p>x
revert-layer // @layer a { p { color: green } } @layer b { p { color: red; color: revert-layer } } // <p>x
a layer inside media // @media (min-width: 1px) { @layer b { p { color: red } } } @layer a { p { color: green } } @media print { @layer z; } // <p>x
# inheritance and keywords
what inherits and what does not // $ div { color: green; font: italic 700 20px/30px x; text-align: right; text-transform: uppercase; white-space: pre; list-style-type: square; visibility: hidden; float: left; overflow: hidden; border-top: 3px solid; box-sizing: border-box; background: red } // <div><p>x<b>y</b></p><ul><li>z</ul></div>
inherit // $ div { float: left; border-top: 7px solid; background-color: green; display: flex } $ p { float: inherit; border-top: inherit; background: inherit; display: inherit } // <div><p>x</div>
initial // $ div { color: red } $ b { font-weight: initial; color: initial; font-size: 20px } $ h1 { display: initial; font-size: initial } $ mark { background: initial } // <div><b>x</b></div><h1>y</h1><mark>z</mark>
unset // $ div { color: green; float: left } $ p { color: red; color: unset; float: right; float: unset; text-align: right } $ h1 { display: unset; font-weight: unset } // <div><p>x</div><h1>y</h1>
revert // $ div { font-size: 20px } $ h1 { font-size: 1px; font-size: revert; font-weight: 300 } $ b { font-weight: 100; font-weight: revert; color: green } // <div><h1>x</h1><b>y</b></div>
all // $ div { color: green; font-size: 20px } $ h1 { all: unset } $ h2 { all: initial } $ h3 { float: left; all: revert } // <div><h1>x</h1><h2>y</h2><h3>z</h3></div>
the keyword must stand alone // $ p { font-family: a; font-family: inherit, b; font: 20px inherit; color: green } // <p>x
currentcolor // $ div { color: green; background-color: currentcolor } $ p { color: red; background-color: inherit } $ b { color: currentcolor } // <div><p>x<b>y</b></div>
decoration does not inherit // $ div { text-decoration: underline } $ a { text-decoration: none } // <div><p>x <a href=y>z</a></div>
table cells and lists // $ table { color: green; text-align: right; font-size: 20px; white-space: nowrap } $ ul { list-style: none } // <table><tr><th>x<td>y</table><ul><li>x<ul><li>y</ul></ul>
# shorthands
font resets the rest // $ b { font: 20px x } $ em { font: 1.5em/2 "A B", serif } $ h1 { line-height: 3; font: small-caps 100 condensed 10pt/120% x } // <b>x</b><em>y</em><h1>z</h1>
font that is wrong // $ p { font: 20px a; font: 30px; font: bold b; font: 30px/ c; font: 30px 700 c } // <p>x
background resets the colour // $ mark { background: none } $ p { background: url(a.png) no-repeat 0 0 / cover, green } $ i { background: red; background: green, blue } // <mark>x</mark><p>y <i>z</i></p>
border // $ p { border: solid } $ div { border: thick dotted red; border-top: 0 } $ i { border: 3px } $ b { border: 1em solid; border-style: none } $ u { border-width: 5px 1px; border-style: solid } // <p>x</p><div>y</div><i>z</i><b>w</b><u>v</u>
border widths // $ i { border-top: 0.4px solid } $ b { border-top: 1.9px solid } $ u { border-top: thin solid } $ s { border: medium solid } $ p { border-top: -1px solid; border-top-style: solid } // <i>a</i><b>b</b><u>c</u><s>d</s><p>e
list-style // $ ol { list-style: none } $ ul { list-style: inside } $ .c { list-style: url(x.png) square } $ .d { list-style: lower-roman outside } $ .e { list-style: "- " } // <ol><li>x</ol><ol class=c><li>x</ol><ol class=d><li>x</ol><ol class=e><li>x</ol><ol><ul><li>x</ul></ol>
text-decoration // $ p { text-decoration: underline dotted red } $ u { text-decoration: none } $ i { text-decoration: line-through overline } $ b { text-decoration-line: underline; text-decoration: wavy } $ a { text-decoration: overline } // <p>x</p><u>y</u><i>z</i><b>w</b><a href=x>v</a>
overflow // $ p { overflow: hidden scroll } $ div { overflow-y: auto } $ ul { overflow: clip } $ pre { overflow: frob } // <p>x</p><div>y</div><ul></ul><pre></pre>
logical borders // $ p { border-block-start: 4px solid } $ div { border-top: 1px solid; border-block: 6px solid } $ b { border-inline: 5px solid; border-top: 2px solid } // <p>x</p><div>y</div><b>z</b>
white-space in its new parts // $ p { white-space-collapse: preserve } $ div { text-wrap: nowrap } $ i { text-wrap-mode: nowrap; white-space-collapse: preserve } $ b { white-space: pre-line } // <p>x</p><div>y</div><i>z</i><b>w</b>
# variables
use, inherit, override // $ { --c: green; --s: 20px } $ div { --c: blue } $ p { color: var(--c); font-size: var(--s) } // <p>x</p><div><p>y</div>
fallbacks // $ p { color: var(--none, green); font-family: var(--none, a, "b c"); font-size: var(--none, var(--none2, 20px)); float: var(--none,) left } // <p>x
invalid when computed // $ div { color: green; float: left } $ p { --c: 12px; color: red; color: var(--c); float: right; float: var(--none); text-align: right } // <div><p>x</div>
cycles // $ div { color: green } $ p { --a: var(--b); --b: var(--a, red); --c: var(--c, red); color: red; color: var(--a, blue); background: var(--c, green) } // <div><p>x</div>
parts of a value // $ p { --n: 700; --f: 20px / 2; --l: a, b; font: italic var(--n) var(--f) var(--l) } $ i { --r: 0 128; color: rgb(var(--r) 0) } // <p>x <i>y</i>
no pasting // $ p { --n: 20; font-size: 30px; font-size: var(--n)px; color: green } $ i { --n: 20; font-size: calc(var(--n) * 1px) } // <p>x <i>y</i>
in a shorthand // $ p { --b: 3px solid; border: var(--b); --bg: green; background: var(--bg) } $ i { font-weight: 700; --x: 20px; font: var(--x) } // <p>x <i>y</i>
names have case // $ p { --C: green; --c: red; color: var(--C) } $ i { --\63 1: blue; color: VAR(--c1) } // <p>x <i>y</i>
empty and spaces // $ p { --e:; --f: ; color: green var(--e); float: var(--f) left; clear: var(--e) } $ .a { clear: both } // <p>x<p class=a>x
keywords in variables // $ { --c: green } $ p { --c: initial; color: var(--c, blue) } $ i { --c: inherit; color: var(--c, red) } $ b { --k: inherit; color: red; color: var(--k) } // <p>x <i>y</i></p><b>z</b>
important in variables // $ p { --c: green !important; color: var(--c) } $ p.a { --c: red } // <p class=a>x
units stay where they are set // $ div { font-size: 20px; --e: 2em } $ p { font-size: 10px; border-top: var(--e) solid } $ i { font-size: var(--e) } // <div><p>x <i>y</i></div>
# units and maths
em and percent of the parent // $ { font-size: 20px } $ p { font-size: 1.5em; line-height: 2em; border-top: 0.5em solid } $ i { font-size: 50%; line-height: 150% } $ b { font-size: larger } $ u { font-size: smaller } // <p>x <i>y</i> <b>z</b> <u>w</u>
rem // $ p { font-size: 2rem } $ i { font-size: 0.5rem; line-height: 3rem } // <p>x <i>y</i>
the window // $ p { font-size: 2vw; line-height: 5vh } $ i { font-size: 2vmin; line-height: 3vmax } $ b { font-size: 2dvh; line-height: 3svw } $ u { font-size: 3vi; line-height: 4lvb } // <p>x</p><i>y</i><b>z</b><u>w</u>
fixed units // $ p { font-size: 1cm } $ i { font-size: 10mm } $ b { font-size: 0.25in } $ u { font-size: 2pc } $ s { font-size: 15pt } $ em { font-size: 40q } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s><em>u</em>
ex and ch // $ { font: 20px Courier } $ p { font-size: 2ch } $ i { font-size: 3ex } $ b { border-top: 1ch solid } // <p>x</p><i>y</i><b>z</b>
lh // $ { font-size: 20px; line-height: 30px } $ p { font-size: 1lh } $ i { border-top: 1lh solid } // <p>x</p><i>y</i>
calc mixed // $ { font-size: 20px } $ p { font-size: calc(50% + 1em - 4px) } $ i { font-size: calc((1vw + 2px) * 2 / 3) } $ b { line-height: calc(1 + 0.5) } $ u { font-weight: calc(300 + 2 * 100) } // <p>x</p><i>y</i><b>z</b><u>w</u>
calc that is wrong // $ p { font-size: 20px; font-size: calc(1px+2px); font-size: calc(1px * 2px); font-size: calc(1 + 2px); font-size: calc(3px / 0px); font-size: calc(0) } // <p>x
min, max and clamp // $ p { font-size: min(5vw, 30px, 2in) } $ i { font-size: max(1em, 24px) } $ b { font-size: clamp(10px, 4vw, 33px) } $ u { font-size: clamp(30px, 1px, 20px) } $ s { font-size: calc(min(1em, 10px) + max(1px, 2px) * 3) } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
negative and out of range // $ p { font-size: 20px; font-size: -1px } $ i { font-size: calc(1px - 10px) } $ b { font-weight: 1001; color: green } $ u { font-weight: 1000 } $ s { line-height: -1; float: left } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
numbers in odd forms // $ p { font-size: 2e1px } $ i { font-size: +.5E+2PX } $ b { font-size: 1.e1px; color: green } $ u { font-size: 20 px; float: left } $ s { font-size: 20; clear: left } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
size words // $ p { font-size: xx-small } $ i { font-size: x-large } $ b { font-size: xxx-large } $ u { font-size: small } $ s { font-size: large } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
the monospace size // $ p { font-family: monospace } $ i { font-family: monospace, monospace } $ b { font-family: monospace; font-size: 1.5em } $ u { font-family: serif } // <p>x <u>v</u></p><i>y</i><b>z</b><pre><u>w</u></pre><code><b>x</b></code>
weights // $ p { font-weight: 600 } $ i { font-weight: bolder } $ b { font-weight: lighter } $ u { font-weight: 350.5 } // <p>x <i>y <i>z</i></i> <b>w <b>v</b></b></p><i>u</i><u>t</u>
line height goes down as given // $ div { font-size: 20px; line-height: 1.5 } $ section, $ .p { font-size: 20px; line-height: 150% } $ i { font-size: 10px } $ b { line-height: normal; font-size: 30px } // <div><i>x</i><b>w</b></div><div class=p><i>y</i></div>
# colours
hex // $ p { color: #0f08 } $ i { color: #ABCDEF } $ b { color: #12345678 } $ u { color: red; color: #12345; color: #ggg } $ s { color: #1234567; float: left } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
names // $ p { color: RebeccaPurple } $ i { color: transparent } $ b { color: lightgoldenrodyellow } $ u { color: grey } $ s { color: DarkSlateGrey; background: red; background-color: gren } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
rgb // $ p { color: rgb(10, 20, 30) } $ i { color: rgba(10 20 30 / 50%) } $ b { color: rgb(10%, 20%, 30%, .25) } $ u { color: rgb(300 -5 1.6) } $ s { color: red; color: rgb(1, 2 3); color: rgb(1 2) } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
mixed numbers and percent // $ i { color: rgb(10 20% 30) } $ u { color: red; color: rgb(10%, 20, 30) } // <i>y</i><u>w</u>
hsl and hwb // $ p { color: hsl(120, 100%, 25%) } $ i { color: hsla(0.5turn 50% 50% / 0.3) } $ b { color: hwb(200 20% 30%) } $ u { color: hsl(-60deg 100% 50%) } $ s { color: hsl(100grad 40 60) } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
lab and lch // $ p { color: lab(50% 40 -20) } $ i { color: lch(60 30 120 / 0.5) } $ b { color: oklab(0.5 0.1 -0.1) } $ u { color: oklch(70% 0.15 200) } // <p>x</p><i>y</i><b>z</b><u>w</u>
color() // $ p { color: color(srgb 1 0.5 0) } $ i { color: color(display-p3 0.2 0.4 0.6 / 0.5) } $ b { color: red; color: color(frob 1 1 1) } // <p>x</p><i>y</i><b>z</b>
color-mix // $ p { color: color-mix(in srgb, red, blue) } $ i { color: color-mix(in srgb, green 25%, transparent) } $ b { color: color-mix(in oklab, red 30%, blue) } // <p>x</p><i>y</i><b>z</b>
light-dark // $ p { color: light-dark(green, red) } $ div { color-scheme: dark; background-color: light-dark(red, green) } // <p>x</p><div>y</div>
calc in colours // $ p { color: rgb(calc(10 * 2) 30 40 / calc(1 / 2)) } $ i { color: hsl(calc(60deg * 2) 100% 25%) } // <p>x</p><i>y</i>
# media
the window's size // $ p { color: red } @media (min-width: 1000px) and (max-height: 800px) { $ p { color: green } } @media (min-width: 1001px) { $ p { color: blue } } // <p>x
ranges // $ p, $ i { color: red } @media (400px <= width < 1001px) { $ p { color: green } } @media (1000px < width) or (height > 800px) { $ p { color: blue } } @media (width = 1000px) { $ i { color: green } } // <p>x</p><i>y</i>
em in a query // $ { font-size: 40px } $ p { color: red } @media (min-width: 62.5em) and (max-width: 63rem) { $ p { color: green } } // <p>x
lists and types // $ * { color: red } @media print, screen { $ p { color: green } } @media print { $ p { color: blue } } @media all { $ i { color: green } } @media only screen { $ b { color: green } } @media not print { $ u { color: green } } // <p>x</p><i>y</i><b>z</b><u>w</u>
not and brackets // $ * { color: red } @media not (width < 500px) { $ p { color: green } } @media ((color) and (not (hover: none))) { $ i { color: green } } @media not screen and (min-width: 1px) { $ i { color: blue } } // <p>x</p><i>y</i>
a query that is wrong // $ * { color: green } @media (frob: 1), (min-width) , frob and ( { $ p { color: red } } @media (min-width: 10) { $ i { color: red } } @media and { $ i { color: blue } } // <p>x</p><i>y</i>
one wrong in a list // $ p { color: red } @media (frob), screen { $ p { color: green } } @media not (frob) { $ p { color: blue } } // <p>x
the user's wishes // $ * { color: red } @media (prefers-color-scheme: light) { $ p { color: green } } @media (prefers-color-scheme: dark) { $ p { color: blue } } @media (prefers-reduced-motion: no-preference) { $ i { color: green } } @media (prefers-contrast: no-preference) and (forced-colors: none) { $ b { color: green } } @media (prefers-reduced-motion) { $ i { color: blue } } // <p>x</p><i>y</i><b>z</b>
the machine // $ * { color: red } @media (hover) and (pointer: fine) { $ p { color: green } } @media (orientation: landscape) and (aspect-ratio: 5/4) { $ i { color: green } } @media (min-resolution: 1dppx) and (max-resolution: 96dpi) { $ b { color: green } } @media (-webkit-min-device-pixel-ratio: 1.5), (resolution: 2x) { $ b { color: blue } } @media (any-hover: hover) and (update: fast) { $ u { color: green } } // <p>x</p><i>y</i><b>z</b><u>w</u>
nested and calc // $ p { color: red } @media screen { @media (min-width: calc(10px + 2em)) { $ p { color: green } @media print { $ p { color: blue } } } } // <p>x
# supports
yes and no // $ * { color: red } @supports (display: grid) { $ p { color: green } } @supports (display: frob) { $ p { color: blue } } @supports not (frob: 1) { $ i { color: green } } @supports (color: green) and ((float: left) or (frob: 1)) { $ b { color: green } } // <p>x</p><i>y</i><b>z</b>
selectors and variables // $ * { color: red } @supports selector(:has(a)) { $ p { color: green } } @supports selector(:frob) { $ p { color: blue } } @supports (--a: b) { $ i { color: green } } // <p>x</p><i>y</i>
later features of version 1 // $ * { color: red } @supports (position: sticky) and (gap: 1px) and (aspect-ratio: 1) { $ p { color: green } } @supports (grid-template-rows: subgrid) { $ i { color: green } } // <p>x</p><i>y</i>
a condition that is wrong // $ * { color: green } @supports (display: grid) and (float: left) or (color: red) { $ p { color: red } } @supports frob(1) { $ i { color: red } } @supports display: grid { $ i { color: blue } } // <p>x</p><i>y</i>
# nested rules
with and without & // $ div { color: red; & p { color: green } i { color: blue } .a & { float: left } > b { color: green } } // <div><p>x</p><i>y</i><b>z</b></div><div class=a><div>w</div></div>
joined to the parent // $ p { color: red; &.a { color: green } &:not(.a) { color: blue } + p { float: left } } // <p class=a>x</p><p>y</p>
the parent's strength // $ { p, #none { & i { color: green } } } $ p.a i { color: red } // <p class=a><i>x</i></p>
media inside a rule // $ p { color: red; @media (min-width: 1px) { color: green; i { color: blue } } @media print { color: red } } // <p>x <i>y</i>
declarations after a rule // $ p { color: red; & { color: blue } color: green } // <p>x
a bad rule inside // $ p { color: red; :frob { color: blue } color: green; i: { } float: left } // <p>x
# attribute selectors
all the forms // $ * { color: red } $ [title=ab] { color: green } $ [title~=cd] { color: blue } $ [lang|=en] { color: navy } $ [title^=xy] { color: teal } $ [title$=yz] { color: olive } $ [title*="q r"] { color: maroon } $ [hidden] { color: gray } // <p title=ab>1<p title="ab cd">2<p lang=en-GB>3<p lang=english>4<p title=xyz>5<p title=wyz>6<p title="1q r2">7<p hidden>8
flags // $ * { color: red } $ [title=AB i] { color: green } $ [title="AB"I] { float: left } $ [title=AB frob] { color: blue } $ [title=ab] { font-size: 20px } $ [type="A"] { clear: both } // <p title=ab>1<p title=AB>2<ol type=a><li>x</ol><ol type=A><li>x</ol>
empty values never match // $ * { color: green } $ [title^=""], $ [title*=''], $ [title~=""], $ [title~="a b"] { color: red } $ [title=""] { color: blue } // <p title="a b">1<p title>2
names and values in case // $ * { color: red } $ [TITLE=a] { color: green } $ [title=A] { color: blue } $ [ALIGN=LEFT] { float: left } // <p title=a>1<p align=left>2
quotes and escapes // $ * { color: red } $ [data-x="a\"b"] { color: green } $ [data-x=\31 2] { color: blue } $ [data-x=12] { color: gray } // <p data-x='a"b'>1<p data-x=12>2
# counting selectors
nth-child // $ li { color: red } $ li:nth-child(2n+1) { color: green } $ li:nth-child(even) { float: left } $ li:nth-child(-n+2) { clear: both } $ li:nth-child( 3n - 1 ) { font-weight: 700 } $ li:NTH-CHILD(n+5) { font-size: 20px } // <ul><li>1<li>2<li>3<li>4<li>5<li>6</ul>
nth-last-child and of-type // $ * { color: red } $ :nth-last-child(2) { color: green } $ i:nth-of-type(2) { color: blue } $ b:nth-last-of-type(1) { float: left } $ i:first-of-type { clear: left } $ i:last-of-type { clear: right } $ u:only-of-type { clear: both } // <p><i>1</i><b>2</b><i>3</i><u>4</u><b>5</b></p>
of a list // $ li { color: red } $ li:nth-child(2 of .a) { color: green } $ li:nth-last-child(1 of .a, .b) { float: left } $ :nth-child(even of :not(.a)) { font-size: 20px } // <ul><li>1<li class=a>2<li>3<li class=a>4<li class=b>5<li>6</ul>
wrong counts // $ li { color: green } $ li:nth-child(2 n), $ li { color: red } $ li:nth-child(+ 2) { color: red } $ li:nth-child(n + -1) { color: red } $ li:nth-child() { color: blue } $ li:nth-child(+n+2) { float: left } // <ul><li>1<li>2</ul>
first, last, only, empty // $ * { color: red } $ p:first-child { color: green } $ p:last-child { color: blue } $ i:only-child { float: left } $ :empty { clear: both } // <p>text <i>x</i></p><p><!-- y --></p><p> </p><p><b></b></p>
# functional selectors
:is, :where, :matches // $ * { color: red } $ :is(p, i, :frob) b { color: green } $ :where(u, :frob(2)) { color: blue } $ :matches(p) { color: gray } // <p><b>x</b><u>y</u></p>
:not // $ * { color: red } $ p:not(.a, .b) { color: green } $ :not(p) > b { float: left } $ p:not(:frob) { color: blue } // <p class=a>1<b>x</b></p><p class=b>2</p><p>3</p><div><b>y</b></div>
:has // $ * { color: red } $ div:has(> i) { color: green } $ p:has(+ p) { color: blue } $ div:has(.a .b, u) { float: left } $ :not(:has(*)) { font-size: 20px } // <div><i>x</i></div><div><b><i>y</i></b></div><p>1</p><p>2</p><div class=a><b class=b>z</b></div>
combinators // $ * { color: red } $ div > p { color: green } $ p ~ p { color: blue } $ p + p { float: left } $ div p i { font-size: 20px } $ div>p+p>i{clear:both} // <div><p>1</p><p>2<i>x</i></p>t<p>3</p></div><b><p>4<i>y</i></p></b>
one wrong ends the list // $ p { color: green } $ p, $ p:frob { color: red } $ p, $ p::frob { color: red } $ p,, i { color: red } $ > > p { color: red } $ p, $ p::-webkit-frob { float: left } // <p>x
:link, :any-link, :visited // $ a { color: red } $ a:link { color: green } $ :any-link { float: left } $ a:visited { color: blue } $ a:not(:link) { font-size: 20px } // <a href=x>1</a><a>2</a><a href>3</a>
:lang and :dir // $ * { color: red } $ p:lang(en) { color: green } $ p:lang(de) { color: blue } $ :dir(rtl) { float: left } $ :lang(fr, de) { clear: both } // <p lang=en-US>1<p lang=de-CH>2<p lang="">3<div lang=fr><p>4<p dir=rtl>5</div>
state in the page // $ * { color: red } $ :checked { color: green } $ :disabled { float: left } $ :enabled { clear: both } $ :required { font-size: 20px } $ :hover, $ :focus, $ :active, $ :target { color: blue } $ :read-write { font-size: 30px } // <input type=checkbox checked><input disabled><input required><fieldset disabled><button>x</button></fieldset>
# pseudo-elements
they do not leak // $ p { color: green } $ p::before { color: red; content: "x"; display: block; float: left } $ p:after { font-size: 40px } $ p::first-line, $ p::first-letter { font-weight: 900; color: red } // <p>x
marker, selection and unknown // $ li { color: green } $ li::marker { color: red } $ ::selection { color: blue; background: red } $ li::placeholder { float: left } $ li::frob { color: red } $ ::before { color: red } // <ul><li>x</ul><input>
# *the root
:root and rem // :root { font-size: 10px; color: green } p { font-size: 2rem } html { font-size: 200% } // <p>x
rem in the root itself // html { font-size: 2rem; line-height: 1.5rem } p { font-size: 1rem } // <p>x
the root's display // html { display: inline; float: left; position: absolute } body { display: inline-flex } // <p>x
:root is not the body // :root > p { color: red } :root > body section { color: green } :not(:root) > section { float: left } :nth-child(1):root { font-size: 20px } // <p>x
variables on the root // :root { --a: 1.5rem; --b: calc(var(--a) * 2) } p { font-size: var(--a) } i { font-size: var(--b) } // <p>x</p><i>y</i>
a namespace // @namespace s url(http://www.w3.org/2000/svg); s|* { color: green } *|p { color: blue } |p { color: red } // <svg><g></g></svg><p>x
# what display becomes
floats // $ span { float: left } $ .f { display: inline-flex } $ .t { display: inline-table } $ .g { display: inline-grid } $ .b { display: inline-block } $ .c { display: table-cell } $ .r { display: contents } $ .l { display: list-item } $ .n { display: none } // <span>1</span><span class=f>2</span><span class=t>3</span><span class=g>4</span><span class=b>5</span><span class=c>6</span><span class=r>7</span><span class=l>8</span><span class=n>9</span>
absolute and fixed boxes // $ i { position: absolute; float: left } $ b { position: fixed; display: table-row } $ u { position: sticky; float: right } $ s { position: relative } // <i>1</i><b>2</b><u>3</u><s>4</s>
children of flex and grid // $ .f { display: flex } $ .g { display: inline-grid } $ .c { display: contents } $ .t { display: table-cell } $ i { float: left } // <div class=f><span>1</span><i>2</i><b class=t>3</b><b class=c><span>4</span></b></div><div class=g><a>5</a><input></div>
two words // $ i { display: block flow-root } $ b { display: inline flow-root } $ u { display: flow list-item } $ s { display: inline flex } $ em { display: block table } $ p { display: inline flow } // <i>1</i><b>2</b><u>3</u><s>4</s><em>5</em><p>6</p>
old forms // $ i { display: -webkit-flex } $ b { display: -webkit-inline-flex } $ u { display: -moz-box; display: -ms-grid } $ p { display: run-in; float: left } // <i>1</i><b>2</b><u>3</u><p>4</p>
# case, escapes and comments
capitals // $ P { COLOR: GREEN; Font-Size: 20PX; DISPLAY: Inline-Block; font-family: Foo } @MEDIA SCREEN { $ p { FLOAT: LEFT } } // <p>x
classes keep their case // $ p { color: green } $ .foo { color: red } $ #KEY { color: red } $ .Foo { float: left } // <p class=Foo id=key>x
escapes in names // $ .\31 0 { color: green } $ .a\:b { float: left } $ .\000063c { color: blue } $ .c\, { font-size: 20px } $ .\1F600 { color: gray } // <p class="10 a:b">1<p class=cc>2<p class="c,">3<p class=😀>4
escapes in properties // $ p { c\6f lor: gr\65 en; font-family: A\ B, \43 ; float: \6c eft; f\oat: right } // <p>x
comments anywhere // $ /**/ p/* } */{color/**/:/**/green;/* ; */float:left/**/} $ p { font-size: 2/**/0px; clear: b/**/oth } $ i/**/b { color: red } // <p>x <i>y</i>
bad strings and urls // $ p { color: green; font-family: "a
  b"; float: left; } $ p { background: url(a b) red; clear: both } $ i { color: green } // <p>x <i>y</i>
font names // $ p { font-family: Foo  Bar, 'Baz Qux' , "serif", SERIF } $ i { font-family: "A"; font-family: 1a, b } $ b { font-family: system-ui, -apple-system } $ u { font-family: "It's" } // <p>x <i>y</i> <b>z</b> <u>w</u>
blocks inside out // $ p { color: green; {float: left} clear: both } $ p { font-size: 20px; [ ; } ] ; float: right } $ i { color: blue } // <p>x <i>y</i>
# old attributes
colours //  // <table bgcolor=red><tr bgcolor="#0f0"><td bgcolor=chucknorris>1<td bgcolor=" #12 "><font color=fff>2</font></table><font color=transparent>3</font><font color="">4</font>
font size and face //  // <font size=5>1</font><font size=+2>2<font size=-1>3</font></font><font size=99>4</font><font size=" 2x">5</font><font size=x>6</font><font face="A B, serif">7</font>
align //  // <div align=center><p>1<table><tr><td>2</table></div><p align=RIGHT>3<h1 align=justify>4</h1><img align=left><img align=right><table align=right><tr align=center><td>5<td align=left>6</table><div align=frob>7</div>
tables //  // <table border><tr><td>1</table><table border=5><tr><td nowrap>2<th align=left>3</table><table border=0><tr><td>4</table><table border=x><tr><td>5</table>
lists and breaks //  // <ol type=a><li>1<li type=I>2</ol><ul type=square><li>3<li type=circle>4</ul><ol type=A><li>5</ol><ul type=NONE><li>6</ul><br clear=all><br clear=left>
# *old attributes of the body
text, link and bgcolor // <link rel=stylesheet href=missing.css> // <body text=green link=red bgcolor="#123456" vlink=blue><a href=x>1</a><p>2
# ?quirks mode
classes and ids lose their case // $ p { color: red } $ .FOO { color: green } $ #KEY { float: left } // <p class=foo id=key>x
colours without a hash // $ p { color: 008000 } $ i { color: 123 } $ b { background-color: abcdef } $ u { color: green; background: abcdef } $ s { color: rgb(1,2,3); color: 12 } // <p>x</p><i>y</i><b>z</b><u>w</u><s>v</s>
lengths without a unit // $ p { font-size: 20 } $ i { font-size: calc(20); color: green } $ b { border-top: solid; border-top-width: 5 } $ u { font: 20 x; float: left } // <p>x</p><i>y</i><b>z</b><u>w</u>
tables start afresh // $ div { font-size: 20px; font-weight: 700; color: green; white-space: pre; text-align: right } $ td { font-size: 1.5em } $ th { font-weight: lighter; text-align: inherit } // <div><table><tr><td>1<th>2</table><p>3</div>
# *sheets that are loaded
@import // <style>@import "a.css"; @import url(b.css); p { float: left }</style> // <p>x <i>y</i>
@import with media // <style>@import "a.css" print; @import "b.css" screen and (min-width: 1px);</style> // <p>x <i>y</i>
@import into a layer // <style>@layer z, y; @import "a.css" layer(z); @import "b.css" layer(y); p { clear: both }</style> // <p class=a>x <i>y</i>
@import with supports // <style>@import "a.css" supports(display: grid); @import "b.css" supports(display: frob);</style> // <p>x <i>y</i>
@import that comes too late // <style>p { float: left } @import "a.css";</style> // <p>x <i>y</i>
@import from an import, in a circle // <style>@import "sub/c.css";</style> // <p>x <i>y</i>
a sheet that is missing // <link rel=stylesheet href=missing.css><style>@import "missing2.css"; p { color: green }</style> // <p>x
which links count // <link rel=stylesheet href=a.css media=print><link rel="alternate stylesheet" title=t href=a.css><link rel="StyleSheet" href=b.css><link rel=preload as=style href=a.css><link rel=stylesheet disabled href=a.css> // <p>x <i>y</i>
sheets with titles // <link rel=stylesheet title=one href=b.css><link rel=stylesheet title=two href=a.css> // <p>x <i>y</i>
which style elements count // <style media=print>p { color: red }</style><style type=text/frob>p { color: red }</style><style type="TEXT/CSS" media="">p { float: left }</style><style></style> // <p>x<style>p { color: green }</style>
links and styles in order // <link rel=stylesheet href=a.css><style>p { color: blue }</style><link rel=stylesheet href=b.css> // <p>x <i>y</i>
a base address // <base href=sub/><link rel=stylesheet href=d.css> // <p>x
charsets // <meta charset=utf-8><link rel=stylesheet href=latin.css><link rel=stylesheet href=named.css><link rel=stylesheet href=marked.css> // <p>x <i>y</i> <b>z</b>
a sheet in the address // <link rel=stylesheet href="data:text/css,p%7Bcolor:green%7D"> // <p>x
'''
FILES = {
    "a.css": b"p { color: red; font-size: 20px } i { color: teal }", "b.css": b"p { color: green } i { font-size: 30px }",
    "sub/c.css": b"@import '../a.css'; @import 'c.css'; @import 'd.css'; i { clear: both }", "sub/d.css": b"p { color: olive }",
    "latin.css": "p { font-family: 'Grüße' }".encode("cp1252"), "named.css": "@charset \"windows-1252\"; i { font-family: 'Grüße' }".encode("cp1252"),
    "marked.css": "b { font-family: 'Grüße' }".encode("utf-16"),
}


def small():
    """(name of the case, page, id of its section or None if the page is its own)"""
    folder = OUT / "small"
    for name, data in FILES.items():
        (folder / name).parent.mkdir(parents=True, exist_ok=True)
        (folder / name).write_bytes(data)
    n = 0
    for part in re.split(r"(?m)^# ", SMALL)[1:]:
        title, body = part.split("\n", 1)
        alone, quirks, title = title[0] == "*", title[0] == "?", title.lstrip("*?")
        page = ""
        for line in re.split(r"\n(?! )", body.strip("\n")):
            n += 1
            name, css, html = re.split(r" // ?", line, maxsplit=2)
            css = css.replace("section$", "section#c%d" % n).replace("$ ", f"#c{n} ").replace("$,", f"#c{n},")
            page += (css if css.startswith("<") else f"<style>{css}</style>") + f"\n<section id=c{n}>{html}</section>\n"
            where = f"small/{n if alone else title.replace(' ', '-').replace(',', '')}.html"
            yield f"{title}: {name}", where, None if alone else f"c{n}"
            if alone:
                (OUT / where).write_text("<!DOCTYPE html>" + page)
                page = ""
        if page:
            (OUT / where).write_text(("" if quirks else "<!DOCTYPE html>") + page)

# --- random pages ---

VALUES = {
    "display": "block inline inline-block flex inline-flex grid table table-cell list-item contents none flow-root inline-table",
    "position": "static relative absolute fixed sticky", "float": "left right none", "clear": "left right both none",
    "visibility": "hidden visible collapse", "box-sizing": "border-box content-box", "overflow": "hidden auto visible|scroll|hidden visible|clip",
    "overflow-x": "hidden visible scroll", "white-space": "pre nowrap normal pre-wrap pre-line", "font-weight": "bold bolder lighter 300 normal 650",
    "color": "red|#0a0|#12345678|rgb(1 2 3 / 40%)|hsl(200 50% 40%)|currentcolor|transparent|var(--c)|var(--none, teal)|oklch(0.6 0.1 90)|var(--s)",
    "background-color": "navy|#fed|currentcolor|rgba(9,8,7,.5)|var(--c)", "background": "none|olive|url(x.png) gold|var(--c)", "font-style": "italic normal",
    "font-family": "serif|monospace|A, 'B c'|monospace, monospace|var(--none, Z)", "text-transform": "uppercase none capitalize lowercase",
    "font-size": "20px|1.5em|80%|2rem|larger|small|calc(1em + 2px)|max(1em, 1.7vw)|clamp(9px, 2vh, 1.2em)|var(--s)|calc(var(--s) * 2)|x-large|3vmin",
    "font": "italic 700 18px/1.5 X, serif|2em Y|inherit|bold 12px/20px monospace", "line-height": "1.5|2em|150%|normal|30px|calc(1em + 1vh)|var(--n)",
    "text-align": "left right center justify start end", "text-decoration": "underline|none|line-through red", "list-style-type": "square decimal none disc",
    "list-style": "none|inside|circle outside", "border-top": "3px solid|0.2em dashed red|none|solid", "border-width": "2px|1px 5px|thick", "border": "1px solid|none|2px",
    "border-style": "solid none hidden", "all": "unset initial revert", "--c": "green|var(--d)|initial|#abc", "--d": "purple|var(--c)|inherit", "--s": "15px|2em|var(--n)", "--n": "2|1.2",
}
TAGS = "div p span b i a ul li h2 table tr td pre code em section button label blockquote mark u".split()
JUNK = ["color: 12px", "display: frob", "frob: 1", "font-size: -3px", "color red", "float: left right", "font-size: 12", "{}", "color: var(--c", "*float: left"]


def selector(r, deep=True):
    def simple():
        s = r.choice(["", "", "*"] + r.sample(TAGS, 6))
        more = [".a", ".b", ".c", ".a.b", "#k1", "#k2", "[title]", "[title~=x]", "[title^='x' i]", ":first-child", ":last-child", ":empty", ":nth-child(2n+1)", ":nth-last-child(-n+2)",
                ":nth-of-type(2)", ":nth-child(2 of .a, .b)", ":link", ":lang(en)", ":only-child"]
        if deep:
            more += [f":{f}({selector(r, False)}, {selector(r, False)})" for f in ("is", "where", "not")] + [f":has({r.choice(['', '> ', '+ '])}{selector(r, False)})"]
        return s + (r.choice(more) if not s or r.random() < 0.5 else "")
    return "".join(simple() + r.choice([" ", " > ", " + ", " ~ ", " "]) for _ in range(r.choice([0, 0, 1, 1, 2]) if deep else 0)) + simple()


def declarations(r):
    out = []
    for _ in range(r.randint(1, 5)):
        name = r.choice(list(VALUES))
        given = VALUES[name]
        value = r.choice(given.split("|" if "|" in given else " ")) if r.random() < 0.92 else r.choice(["inherit", "initial", "unset", "revert"])
        out.append(r.choice(JUNK) if r.random() < 0.06 else f"{name}: {value}" + (" !important" if r.random() < 0.08 else ""))
    return "; ".join(out)


def rules(r, count, depth=0):
    out = []
    for _ in range(count):
        rule = f"{selector(r)}{r.choice(['', '', ', ' + selector(r)])} {{ {declarations(r)}"
        rule += f"; {r.choice(['&', '& >', '&.a,', ''])} {selector(r, False)} {{ {declarations(r)} }} {declarations(r)} }}" if r.random() < 0.1 else " }"
        if depth < 2 and r.random() < 0.2:
            head = r.choice(["@media (min-width: 900px)", "@media (width < 1000px)", "@media print", "@media not print", "@supports (display: flex)", "@supports not (float: left)",
                             "@layer x", "@layer y", "@layer", "@layer x.y", "@frob"])
            rule = f"{head} {{ {rule} {rules(r, 2, depth + 1)} }}"
        out.append(rule)
    return "\n".join(out)


def tree(r, depth=0):
    out = ""
    for _ in range(r.randint(2, 4) if depth < 2 else r.randint(0, 2)):
        tag = r.choice(TAGS)
        given = [f' class="{" ".join(r.sample("abc", r.randint(1, 2)))}"'] * (r.random() < 0.6) + [f" id=k{r.randint(1, 2)}"] * (r.random() < 0.1)
        given += [r.choice([" title='x y'", " title=X", " lang=en", " lang=de"])] * (r.random() < 0.2) + [" href=x"] * (tag == "a")
        given += [f' style="{declarations(r)}"'.replace("'", "&apos;")] * (r.random() < 0.12) + [" align=center"] * (tag in ("div", "p", "h2", "tr", "td") and r.random() < 0.2) + [" bgcolor=pink"] * (tag in ("table", "tr", "td") and r.random() < 0.1)
        out += f"<{tag}{''.join(given)}>{r.choice(['', 'text ', 'text '])}{tree(r, depth + 1) if depth < 4 else ''}</{tag}>"
    return out


def generated(seeds):
    (OUT / "generated").mkdir()
    for n in range(seeds):
        r = random.Random(n)
        page = "" if r.random() < 0.15 else "<!DOCTYPE html>"
        page += "<style>:root { font: 17px/1.3 R; color: #010203 }</style>"  # so that a rule that hits too much is seen
        page += "".join(f"<style>\n{rules(r, r.randint(3, 9))}\n</style>" for _ in range(r.randint(1, 2))) + f"<body>{tree(r)}"
        (OUT / f"generated/{n}.html").write_text(page)
        yield f"page {n}", f"generated/{n}.html"


# --- asking and judging ---

def answers(engine, wanted):
    """{page: a list as "style" gives it, or None}"""
    if engine in ("chromium", "firefox", "unstyled"):
        got = asyncio.run(pages.look("firefox" if engine == "unstyled" else engine, OUT, wanted))
        which = "bare" if engine == "unstyled" else "style"
        return {p: o and [{"tag": b["tag"], **dict(zip(pages.STYLE, s))} for b, s in zip(o["boxes"], o[which])] for (p, _), o in got.items()}
    program = Program(engine, OUT)
    got = {p: program.ask({"kind": "style", "page": p, "width": pages.SIZE[0], "height": pages.SIZE[1]}, pages.TIMEOUT) for p in wanted}
    program.stop()
    return got


FIREFOX = {'"': "", "BlinkMacSystemFont": "system-ui", "-moz-": "", "-webkit-": "", "Times": "serif"}


def same(have, want, firefox):
    """Lab colours pass through matrices, whose last digits no standard fixes. Firefox prints fonts and fractions in its own way."""
    if have == want or not isinstance(have, str):
        return have == want
    if firefox:
        for a, b in FIREFOX.items():
            have, want = have.replace(a, b), want.replace(a, b)
    number = r"-?\d+(?:\.\d+)?(?:e-?\d+)?"
    near = 0.005 * abs(float(re.search(number, want)[0])) if firefox and want.endswith("px") else 0.0005 if re.match("(ok)?(lab|lch)", want) else 0
    return re.sub(number, "", have) == re.sub(number, "", want) and all(abs(float(a) - float(b)) <= near for a, b in zip(re.findall(number, have), re.findall(number, want)))


def judge(right, got, section=None, firefox=False):
    """{(number of the element, property): None if right, else what is wrong} for every judged value"""
    if not right:
        return {}
    boxes, inside, out = right["boxes"], set(), {}
    fits = isinstance(got, list) and [g.get("tag") if isinstance(g, dict) else None for g in got] == [b["tag"] for b in boxes]
    for i, (b, values, bare) in enumerate(zip(boxes, right["style"], right["bare"])):
        if section and b["id"] != section and b["parent"] not in inside:
            continue
        inside.add(i)
        for prop, want, plain in zip(pages.STYLE, values, bare):
            if want != plain:
                have = got[i].get(prop) if fits else "no list, or other elements than Chromium"
                out[i, prop] = None if same(have, want, firefox) else f"element {i} <{b['tag']} class='{b['class'][:20]}'> {prop}: {have!r} and not {want!r}"
    return out


def verdict(judged):
    wrong = [w for w in judged.values() if w]
    return (f"{len(wrong)} of {len(judged)} values, first {wrong[0]}" if wrong else "") if judged else "nothing to judge"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--held", type=pathlib.Path, default=ROOT / "tmp/held/pages", help="made by: make setup LISTS=holdout OUT=tmp/held")
    ap.add_argument("--pages", type=pathlib.Path, default=DATA / "pages")
    ap.add_argument("--seeds", type=int, default=300)
    ap.add_argument("--fails", action="store_true", help="after each failure every wrong value, up to 40")
    ap.add_argument("groups", nargs="*", metavar="GROUP", help=", ".join(GROUPS))
    o = ap.parse_args()
    groups = o.groups or GROUPS
    if set(groups) - set(GROUPS):
        ap.error(f"the groups are {', '.join(GROUPS)}")
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir(parents=True)
    checks = []  # (group, name, page, section, the same page undamaged)
    if "real" in groups:
        for i, name in enumerate((ROOT / "holdout/pages.txt").read_text().split(), 1):
            copy(o.held / name, OUT / f"held-{i}")
            checks.append(("real", f"held page {i}", f"held-{i}/index.html", None, None))
    if "damaged" in groups:
        checks += [("damaged", name, page, None, whole) for name, page, whole in damaged(o.pages)]
    if "small" in groups:
        checks += [("small", name, page, section, None) for name, page, section in small()]
    if "generated" in groups:
        checks += [("generated", name, page, None, None) for name, page in generated(o.seeds)]
    wanted = list(dict.fromkeys(p for c in checks for p in (c[4], c[2]) if p))
    right = {p: got for (p, _), got in asyncio.run(pages.look("chromium", OUT, wanted)).items()}
    got = answers(o.engine, wanted)
    counts, kinds = collections.defaultdict(lambda: [0, 0]), collections.Counter()

    def show(group, name, problem, judged):
        counts[group][0] += not problem
        counts[group][1] += 1
        print(ink("FAIL", ERROR) if problem else ink("ok  ", DONE), f"[{SOURCE}] {group}: {name}" + (f": {problem}" if problem else ""))
        for (_, prop), w in judged.items():
            kinds[prop] += bool(w)
        for w in [w for w in judged.values() if w and problem and o.fails][:40]:
            print(f"       {w}")

    firefox = o.engine == "firefox"
    for group, name, page, section, whole in checks:
        judged = judge(right[page], got[page], section, firefox)
        if group == "real":
            for prop in pages.STYLE:
                some = {k: w for k, w in judged.items() if k[1] == prop}
                if some or not judged:
                    show(group, f"{name} {prop}", verdict(some), some)
        elif group == "damaged" and judged:
            before = judge(right[whole], got[whole], None, firefox)
            lost = [w for k, w in judged.items() if w and k in before and not before[k]]
            good = sum(not w for w in judged.values())
            problem = f"{good} of {len(judged)} values are right, {len(lost)} lost by the damage" + (f", first {lost[0]}" if lost else "")
            show(group, name, "" if good >= pages.STYLES * len(judged) and not lost else problem, judged)
        elif group == "generated" and right[page] and not judged:
            print(f"left out: {name}, whose rules undo every style")
        else:
            show(group, name, verdict(judged), judged)
    if kinds.total():
        print("wrong values: " + ", ".join(f"{p} {n}" for p, n in kinds.most_common() if n))
    good, total = map(sum, zip(*counts.values()))
    print(table("computed styles", [(g, f"{a} of {b}") for g, (a, b) in counts.items()] + [("all", f"{good} of {total}")]))
    return good < total


if __name__ == "__main__":
    sys.exit(main())
