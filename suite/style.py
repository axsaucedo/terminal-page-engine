"""Computed styles against live Chromium 159, scripts off, one source of truth for every check here.

  style.py [--pages DIR] [--engine PROGRAM] [--only WORD] [--cases N] [--all]

real     the open real pages at 400, 700 and 1400 pixels, the 20 properties of pages.py. Judged are the values that Chromium gives because of the
         page's styles, 98% for each page, and beside them that no other value differs, 99%
part     small pages, each for one part of CSS, every value of every element
values   one element for each value of a property, as the program prints it
random   random rules on random trees with a fixed seed, every value of every element

The root of small pages is not displayed, so Chromium gives computed values and not the used ones that need layout. Our program answers the
request of pages.py, and with "properties": [names as in CSS] each element has these instead of the 20.
"""
import argparse, asyncio, collections, json, pathlib, random, re, sys, tempfile

import pages
from engine import DATA, DEFAULT, HERE, Program, in_browser, serve
from look import numbered

WRONG, COUNT = [], collections.Counter()
READ = """names => {
  const root = document.documentElement, read = e => { const c = getComputedStyle(e); return names.map(n => n == 'transform' ? e.computedStyleMap().get(n).toString() : c.getPropertyValue(n)); };
  // Hiding the root keeps the values from being those of a layout. It changes a few, which are read before.
  const early = names.map((n, i) => i).filter(i => /^(display|min-(width|height))$/.test(names[i])), all = [...document.querySelectorAll('*')];
  const shown = all.map(e => { const v = read(e); return early.map(i => v[i]); });
  root.style.setProperty('display', 'none', 'important');
  return all.map((e, k) => { const v = read(e); early.forEach((i, j) => v[i] = shown[k][j]); return [e.localName, ...v]; });
}"""
REAL = """([props, old]) => {
  const all = [...document.querySelectorAll('*')], read = () => all.map(e => { const c = getComputedStyle(e); return props.map(p => c[p]); });
  const style = read();
  for (const s of document.styleSheets) s.disabled = true;
  for (const e of all) if (!/^(link|style|input|button)$/.test(e.localName)) for (const a of ['style', ...old]) e.removeAttribute(a);
  return {tags: all.map(e => e.localName), style, bare: read()};
}"""

# Every longhand that the program takes in, as the computed style of Chromium names it.
LISTED = """color font-family font-size font-weight font-style font-stretch font-variant-caps font-variant-ligatures font-variant-numeric font-kerning
 font-feature-settings font-variation-settings font-optical-sizing line-height letter-spacing word-spacing text-align text-align-last text-indent text-transform
 white-space-collapse text-wrap-mode text-wrap-style tab-size word-break overflow-wrap line-break hyphens direction writing-mode text-orientation visibility
 text-shadow color-scheme quotes text-underline-offset list-style-type list-style-position list-style-image border-collapse border-spacing caption-side empty-cells
 display position float clear box-sizing overflow-x overflow-y width height min-width min-height max-width max-height margin-top margin-right margin-bottom
 margin-left padding-top padding-right padding-bottom padding-left top right bottom left z-index vertical-align aspect-ratio table-layout unicode-bidi
 border-top-width border-right-width border-bottom-width border-left-width border-top-style border-right-style border-bottom-style border-left-style
 border-top-color border-right-color border-bottom-color border-left-color border-top-left-radius border-top-right-radius border-bottom-right-radius
 border-bottom-left-radius outline-width outline-style outline-color outline-offset box-shadow opacity background-color background-image
 background-position-x background-position-y background-size background-repeat background-attachment background-origin background-clip transform
 transform-origin translate rotate scale filter clip-path clip mix-blend-mode isolation will-change contain flex-direction flex-wrap flex-grow flex-shrink
 flex-basis order justify-content justify-items justify-self align-content align-items align-self row-gap column-gap grid-template-columns grid-template-rows
 grid-template-areas grid-auto-columns grid-auto-rows grid-auto-flow grid-row-start grid-row-end grid-column-start grid-column-end column-count column-width
 text-decoration-line text-decoration-style text-decoration-color text-decoration-thickness text-overflow content counter-reset counter-increment counter-set
 object-fit object-position -webkit-line-clamp""".split()

TREE = "<main id=m class='a b'><h1 id=h>x</h1><p class=a lang=en-GB>x<b class=c>x</b><i data-x='One two'>x</i></p><p class='b c'><a href=x>x</a><a>x</a></p><ul><li class=a><li><li class=b><li></ul><div><div><span id=s>x</span></div></div></main>"
styled = lambda css, body=TREE, head="<!doctype html>": f"{head}<meta charset=utf-8><style>{css}</style>{body}"
# Each selector gives its own colour bit by bit, so that one wrong match shows.
picks = lambda selectors, body=TREE, more="": styled(more + "".join(f"{s} {{ margin-left: {i + 1}px; {PLACES[i % len(PLACES)]}: {i + 1}px }}\n" for i, s in enumerate(selectors.split("\n")) if s), body)
PLACES = "top right bottom left min-width min-height max-width max-height margin-top margin-right margin-bottom padding-top padding-right padding-bottom padding-left width height letter-spacing text-indent row-gap column-gap outline-offset".split()
FORM = "<form><fieldset disabled><legend><input></legend><input><button>x</button></fieldset><input type=checkbox checked><input type=radio name=r><input type=radio name=q checked><input required><input value=x readonly><input placeholder=y><input type=number min=1 max=5 value=9><input type=email value=no><select><option>1<option selected>2<option disabled>3</select><textarea required></textarea><button>s</button><progress></progress><input type=submit><details open><summary>s</summary></details><x-y></x-y><p dir=rtl>x</p><p contenteditable>y</p></form>"
PARTS = {
    "broken sheets": styled("p { color: red; colr: blue; margin: 1px 2px 3px 4px 5px; top: 1px } } b { color: blue } i { color: green; { } left: 3px } a { color } a { : red } a { color: red !imp } h1 { color: lime !important ; top: 5px!IMPORTANT } @foo { p { color: blue } } @bar x; li { width: 3px; width: foo(1px) } span { background: url(x y); height: 4px } div { height: 5px; content: 'a\nb'; width: 6px } <!-- ul { top: 7px } --> main { right: 8px; [ ; } ] ; bottom: 9px } #h { bottom: 2px"),
    "escapes and comments": styled(r"\70 { c\6flor: r\65 d; top/**/: /* x */ 1px/**/ } .\61 { left: 2px } #\68  { left: 3px } p/**/.b { right: 1\70x; bottom: 4p\78 } i { content: '\41\a b\'' } b { font-family: a\ b, \31 c }/* never closed"),
    "nesting": styled("main { color: red; & p { color: blue; &.b { top: 1px } .c & { left: 1px } > b { right: 3px } } top: 2px; h1 { left: 4px; } b:hover, i { bottom: 5px } @media (min-width: 1px) { width: 6px; li { height: 7px } } + p { color: lime } .a& { max-width: 9px } } ul, .a { li { &:first-child { width: 8px } } } & { min-width: 3px } a { b { } color: green }"),
    "selectors": picks("""*\np\n.a\n.b.c\n#m\nP.A\n[data-x]\n[data-x=one]\n[data-x='one two' i]\n[data-x~=two]\n[lang|=en]\n[href^=x]\n[class$=c]\n[class*='b ']\n[class^='']\nmain p\nmain > p\nh1 + p\nh1 ~ p\np + p > a
:root\n:root > body\nli:first-child\nli:last-child\nli:nth-child(2n + 1)\nli:nth-child(-n+2)\nli:nth-child(2 of .b, .a)\nli:nth-last-child(2)\nb:only-of-type\na:last-of-type\na:nth-of-type(2)\n:only-child\n:empty\na:link\na:any-link\na:visited
a:not(:link)\n:not(p, main, .a)\n:is(h1, p) b\n:where(#m) p\n:is(p, !, b)\np:has(> b)\np:has(+ p)\nmain:has(#s) h1\nul:has(li.b) li\n:lang(en)\n:dir(ltr)\np:hover\n:is(.a .c, #h)\ndiv div span\ndiv > div > span\nbody :scope\n*|p\n|b\n.a:not(.b):not(:last-child)\n#m #s#s\np , , b\nx|p\np::before\n::foo"""),
    "form states": picks(":checked\n:disabled\n:enabled\n:required\n:optional\n:read-only\n:read-write\n:placeholder-shown\n:default\n:indeterminate\n:valid\n:invalid\n:in-range\n:out-of-range\n:open\n:defined\n:dir(rtl)\n:focus\n:autofill\n:user-invalid", FORM),
    "specificity and order": styled("#h { color: red } h1 { color: blue } h1#h { color: lime } h1:where(#h) { top: 1px } h1 { top: 2px } :is(h1, #x) { left: 1px } #h.x, h1 { left: 2px } .a { top: 1px } .a { top: 2px } p.a { left: 1px !important } #m .a { left: 2px } :not(#x) { right: 3px } .a.b { right: 4px } b { width: 1px; width: 2px; height: 3px !important; height: 4px }"),
    "layers": styled("@layer one, two; @layer two { p { color: red; top: 1px !important } } @layer one { p { color: blue; top: 2px !important; left: 3px } } p { left: 4px; top: 3px !important } @layer two.a { b { color: red } } @layer two { b { color: blue } @layer a { b { color: lime; top: 1px } } } @layer { i { top: 1px } } @layer { i { top: 2px } } @layer three { li { color: red; top: 3px; left: 5px } } @layer four { li { color: revert-layer; top: revert; left: 4px } .b { left: revert-layer } } a { color: revert } @layer x y { h1 { top: 9px } }"),
    "keywords": styled("main { color: red; margin: 5px; font-size: 30px; top: 1px; border: 2px solid } p { color: initial; margin: inherit; font-size: unset; top: unset } h1 { all: initial } ul { all: unset; color: blue } li { all: revert } b { font-weight: revert; display: revert; border: inherit } i { font: inherit; top: inherit } a { color: unset; text-decoration: revert } div { all: inherit; display: block }", TREE + "<p style='all: revert; color: red'>x"),
    "variables": styled("main { --a: 5px; --b: var(--a) solid; --c: var(--d, red); --e: var(--f); --f: var(--e); --n: 3; --empty:; --t: a, b } p { margin: var(--a); border: var(--b) var(--c); top: var(--none, 7px); left: var(--none); right: calc(var(--n) * 2px) } p { color: blue } .a { color: var(--none) } b { --a: 9px; margin-left: var(--a); width: var(--e, 4px); padding: 1px var(--empty) 2px } i { --a: initial; margin-top: var(--a, 11px); font-family: var(--t), c } li { --x: inherit; --a: calc(var(--a, 1px)); top: var( --a ); background: var(--c) url(x) } h1 { --A: 1px; top: var(--A); left: var(--a); margin: var(--none) 5px; font: var(--none) } span { width: var(--a,); height: var(--none,); color: VAR(--c); --c: blue }"),
    "registered properties": styled("@property --l { syntax: '<length>'; inherits: false; initial-value: 3px } @property --c { syntax: '<color>'; inherits: true; initial-value: red } @property --bad { syntax: '<length>'; inherits: true } @property --n { syntax: '<number> | auto'; inherits: true; initial-value: auto } main { --l: 1em; --c: blue; --bad: 1em; --n: x; font-size: 30px } p { width: var(--l); color: var(--c); height: var(--bad); font-size: 10px } h1 { --l: 2em; font-size: 50px; width: var(--l) } h1 { --c: 5px; color: var(--c); z-index: var(--n) } li { --l: inherit; width: var(--l) }"),
    "media": {"index.html": "<!doctype html><link rel=stylesheet href=a.css media='(max-width: 10px)'><link rel=stylesheet href=b.css media=screen><style media=print>p { top: 1px }</style><style media='not print'>p { bottom: 1px }</style>" + styled("".join(f"@media {q} {{ p {{ {PLACES[i % len(PLACES)]}: {i + 1}px }} }}\n" for i, q in enumerate("""screen\nprint\nall and (min-width: 1000px)\n(max-width: 999px)\n(width >= 62.5em)\n(400px < width <= 1000px)\n(width = 1000px)\nnot (width < 500px)\nnot screen and (color)\nonly screen and (orientation: landscape)\nprint, (hover)\n(hover: none)\n(pointer: fine) and (any-hover: hover)
(prefers-color-scheme: light)\n(prefers-reduced-motion)\n(prefers-contrast: no-preference)\n(min-resolution: 2dppx)\n(-webkit-min-device-pixel-ratio: 1)\n(foo: bar)\nnot (foo: bar)\n(foo: bar) or (width > 1px)\n(width > 1px) and (height > 1px) or (color)\nscreen and\n(min-aspect-ratio: 5/4)\n(scripting: none)\n(forced-colors: active)\n(display-mode: browser)\n(min-color: 8)\n(monochrome)\n((width > 1px) and (not (height < 1px)))\n(min-width: calc(500px + 10em))\n(grid: 0)\n(update: fast)\n(color-gamut: srgb)\n(width)\n(width: -1px)\n(min-width: 0)\n(1000px >= width)\n&""".split("\n"))), head=""), "a.css": "p { left: 1px }", "b.css": "p { right: 1px }"},
    "supports": styled("".join(f"@supports {q} {{ p {{ {PLACES[i % len(PLACES)]}: {i + 1}px }} }}\n" for i, q in enumerate("""(display: grid)\n(display: foo)\nnot (display: foo)\n(color: red) and (top: 1px)\n(color: red) or (foo: 1)\n(foo: 1) and (color: red) or (color: red)\nselector(a > b)\nselector(:foo)\nselector(:has(a))\n(--a: b)\n(container-type: inline-size)\n(animation-timeline: scroll())\n(backdrop-filter: blur(1px))\n(-webkit-appearance: none)\n(-moz-appearance: none)
font-tech(color-COLRv1)\nfont-format(woff2)\n(display: grid;)\nfoo(bar)\nnot foo(bar)\n((color: red))\n(color: red !important)\n(color: light-dark(red, blue))\n(width: 1foo)\n(grid-template-rows: subgrid)\n(text-wrap: balance)\n(-webkit-hyphens: none)\n(position: -webkit-sticky)\n(transition: all 1s ease)\n(animation: a 1s infinite)\n(scrollbar-gutter: stable)\n(anchor-name: --a)\n(field-sizing: content)\n(overscroll-behavior: contain)\n(user-select: none)\n(-ms-ime-align: auto)\n(font-variation-settings: normal)\n(color: color(display-p3 1 1 1))\n(mask-image: none)\n(cursor: grab)\n(color: 5px)\n(animation-timeline: foo bar)""".split("\n")))),
    "imports": {"index.html": styled("@charset 'x'; @import 'css/a.css'; @import url(css/print.css) print; @import url('css/layer.css') layer(base); @import 'css/anon.css' layer; @import 'css/no.css' supports(display: foo); @import 'css/yes.css' supports(display: grid) (min-width: 5px); @import 'gone.css'; p { bottom: 1px } @import 'css/late.css'; @layer base { p { width: 1px } }"),
        "css/a.css": "@import 'b.css'; @import '../css/a.css'; p { top: 1px; background: url(x.png) } @namespace url(x);", "css/b.css": "@import url(a.css); p { left: 1px; top: 2px }", "css/print.css": "p { right: 1px }", "css/layer.css": "p { width: 2px; height: 2px; bottom: 9px }",
        "css/anon.css": "p { height: 3px }", "css/no.css": "p { margin: 1px }", "css/yes.css": "p { padding: 1px }", "css/late.css": "p { z-index: 5 }"},
    "sheets of the page": {"index.html": "<!doctype html><meta charset=windows-1252><link rel=stylesheet href='data:text/css,p%20%7B%20top:%201px%20%7D'><link rel=stylesheet href='data:text/css;base64,cCB7IGxlZnQ6IDFweCB9'><link rel=stylesheet href='data:text/plain,p { right: 1px }'><link rel=stylesheet title=one href=one.css><link rel=stylesheet title=two href=two.css><link rel='alternate stylesheet' title=one href=three.css><style title=one>p { width: 2px }</style><style title=two>p { width: 3px }</style><style type=text/x>p { z-index: 1 }</style><style type=TEXT/CSS>p { z-index: 2 }</style><link rel='STYLESHEET' href=utf8.css><link rel=stylesheet href=latin.css><link rel=stylesheet href=mark.css><link rel=stylesheet href=one.css disabled>" + TREE + "<svg><style>b { top: 9px }</style></svg><style>b { left: 9px }</style><template><style>b { left: 1px }</style></template>",
        "one.css": "p { height: 1px }", "two.css": "p { height: 2px }", "three.css": "p { max-width: 3px }", "utf8.css": "@charset \"utf-8\"; b::after { } i { font-family: é }".encode(), "latin.css": "a { font-family: é }".encode("latin-1"), "mark.css": b"\xef\xbb\xbfli { font-family: \xc3\xa9 }"},
    "namespaces": styled("@namespace svg url(http://www.w3.org/2000/svg); @namespace url(http://www.w3.org/1999/xhtml); a { top: 1px } svg|a { left: 2px } *|a { right: 3px } |a { bottom: 4px } svg|* { width: 5px } * { height: 6px } svg|a:not(b) { z-index: 1 } [svg|href] { z-index: 2 }", "<a>x</a><svg><a>x</a><linearGradient/></svg><math><mi>x"),
    "logical sides": styled(".r { direction: rtl } .v { writing-mode: vertical-rl } .l { writing-mode: vertical-lr } .s { writing-mode: sideways-lr } p { margin-inline: 1px 2px; margin-block-start: 3px; padding-block: 4px 5px; padding-inline-end: 6px; border-inline-start: 7px solid red; border-block-width: 1px 2px; inline-size: 8px; min-block-size: 9px; inset-inline: 10px 11px; inset-block-end: 12px; border-start-start-radius: 1px; border-end-start-radius: 2px; margin-left: 20px } .o { margin-left: 1px; margin-inline-start: 2px; width: 3px; inline-size: 4px; padding-inline-start: 5px; padding-left: 6px; overflow-inline: hidden }", "".join(f"<p class='{a} {b}'>x<p class='{a} {b} o'>x" for a in ("", "r") for b in ("", "v", "l", "s"))),
    "fonts and units": styled("body { font: 20px/1.5 Georgia } p { font-size: 1.5em; width: 1em; height: 1rem; top: 1ex; left: 1ch; right: 1lh; bottom: 1rlh; margin: 1cap 1ic } pre { width: 1ch; height: 1ex } .m { font-family: monospace } .n { font-family: monospace, x } .s { font-family: serif } .e { font-size: 1em } .k { font-size: small } .g { font-size: larger } h1 { font: 700 2em/1 Helvetica; width: 1ch } .z { font-size: 0; width: 1em }", "<p>x<b class=m>x<i class=s>x</i></b><b class=n>x</b><b class='m e'>x<i class=k>x</i><i class=g>x</i></b></p><pre>x<b class=s>x</b><code>x</code><b class=k>x</b></pre><h1>x</h1><tt class=k>x<b class=s>x<code class=e>x</code></b></tt><p class=z>x"),
    "boxes made blocks": styled(".f { float: left } .a { position: absolute } .g > * { top: 1px } .x { display: contents }", "<span class=f>x</span><b class=a>x</b>" + "".join(f"<div class=g style='display: {d}'>" + "".join(f"<b style='display: {c}'>x</b>" for c in "inline inline-block inline-flex inline-table table-cell list-item contents none ruby inline-grid table-row".split()) + "<i class=f>x</i><i class=x><u>x</u></i></div>" for d in ("flex", "inline-grid", "contents", "-webkit-box")) + "<b style='float: left; display: inline-table'>x</b><b style='position: fixed; float: right'>x</b><b style='display: table-cell; float: left'>"),
    "default styles": styled("", TREE + FORM + "<table border=1 cellpadding=5 cellspacing=3 width=50% bgcolor=red align=center><caption align=bottom>x<colgroup width=10><col><tr valign=top align=right><td nowrap height=20%>x<th>x</table><table rules=all bordercolor=blue><thead><tr><td></table><table align=right frame=hsides rules=groups><tbody><tr><td align=center></table><ol type=a><li type=I><ul><li><ul></ul></ul></ol><ul type=square></ul><dl><dd><dl></dl></dl><hr size=5 color=red width=30 align=left><hr noshade><font size=+1 color=abc face='x, y z'>x<font size=2></font></font><p align=center>x<div align=right><table></table></div><center><p>x</center><img align=left border=3 hspace=4 vspace=5 width=10 height=20><img align=middle><iframe frameborder=0></iframe><pre>x</pre><q>x</q><sub>x</sub><sup>x</sup><small>x<small>x</small></small><big>x</big><mark>x</mark><ins>x</ins><s>x</s><bdo dir=rtl>x</bdo><bdi>x</bdi><ruby>x<rt>x</rt><rp>x</rp></ruby><br clear=all><p hidden>x<dialog open>x</dialog><video width=5></video><canvas></canvas><nobr>x</nobr><blockquote>x</blockquote><figure>x</figure><address>x</address><h1>x</h1><section><h1>x</h1></section><h2>x</h2><h3>x</h3><h4>x</h4><h5>x</h5><h6>x</h6><kbd>x</kbd><samp>x</samp><tt>x</tt><var>x</var><cite>x</cite><dfn>x</dfn><listing>x</listing><xmp>x</xmp><svg width=5><g fill=red font-size=9><text>x</text></g></svg><details><summary>x</summary><p>x</details><meter></meter><select multiple size=3><option>x</select><input type=file><input type=image><input type=range><input type=color><input type=date><input type=search><input type=hidden><input type=button disabled>"),
    "quirks mode": styled(".A { top: 1px } #M { left: 2px } p { color: ff0000; margin-left: 5; width: 7; font-size: 20 } i { background-color: 123; padding: 3 } b { border: 1 solid 00f; line-height: 20 } a { margin: calc(1) }", TREE + "<body text=blue link=red bgcolor=tan><table><tr><td>x</table><font size=5><b><table><tr><td>x</table></b></font><form><input><input type=search><textarea></textarea></form><img align=left><ul><li>x", ""),
}
BOXY = "auto 5px -5px 5% calc(5%+1px) calc(5% - 1px) calc(1px*2) 1.5em 2vw 0 5 foo".split(" ")
SIZES = ["auto", "none", "10.3px", "50%", "-1px", "1e9px", "calc(50% - 10px)", "calc(10px + 50%)", "min(100%, 40rem)", "max(10px, 5%)", "clamp(1px, 5%, 100px)", "calc(2 * min(100%, 10px))", "calc(100% / 3)", "calc(100% - (10px + 2em))", "calc(min(50%, 10px) + 5px)", "calc(10px - min(50%, 10px))", "calc(1px * infinity)", "calc(0px * NaN)", "round(10.4px, 1px)", "mod(10px, 3px)", "hypot(3px, 4px)", "calc(1px * sin(90deg))", "calc(1px * pow(2, 3))", "min-content", "max-content", "fit-content", "stretch", "-webkit-fill-available", "calc(1px + 1)", "calc(1px+1px)", "1cm", "1in", "1mm", "1Q", "1pt", "1pc", "10vw", "10svh", "10dvmin", "1vmax", "10", "0", "1px 2px", "calc((1px))", "clamp(none, 5px, 10px)", "calc(0% + 5px)"]
COLORS = ["red", "#f008", "#12345", "rgb(1, 2, 3)", "rgb(1 2 3 / 50%)", "rgba(1,2,3,.123456)", "rgb(12.6 0 0)", "rgb(10%, 20, 30)", "rgb(none 0 0)", "hsl(120, 100%, 25%)", "hsl(120deg 100% 25% / .5)", "hsl(none 50% 50%)", "hwb(120 10% 20%)", "lab(50% 20 -30 / .5)", "lab(150 0 0)", "lch(50% 50% 1turn)", "oklab(50% 50% -50%)", "oklch(70% .1 none)", "color(srgb 100% 50% 0 / 50%)", "color(xyz .1 .2 .3)", "color(display-p3 1 0 0)", "color(foo 1 1 1)", "color-mix(in srgb, red 25%, blue)", "color-mix(in srgb, red 20%, blue 20%)", "color-mix(in srgb, transparent, blue)", "color-mix(in oklab, red, blue)", "color-mix(in oklch, red, blue)", "color-mix(in hsl longer hue, red, lime)", "color-mix(in hwb, red, blue)", "color-mix(in lab, red, blue)", "color-mix(in lch, red, blue)", "color-mix(in xyz, red, blue)", "color-mix(in display-p3, red, blue)", "color-mix(in hsl, white, red)", "color-mix(red, blue)", "color-mix(in srgb, currentcolor, blue)", "light-dark(red, blue)", "currentcolor", "transparent", "Canvas", "LinkText", "ButtonFace", "rebeccapurple", "rgb(from red calc(r / 2) g b)", "oklch(from red calc(l + .1) c h / .5)", "color(from red srgb r g b)", "abc", "5"]
IMAGES = ["none", "url(x.png)", "url('a b.png')", "url()", "linear-gradient(red, blue)", "linear-gradient(to right, red 10%, blue 90%)", "linear-gradient(45deg, red, 30%, blue 50px 60%)", "repeating-linear-gradient(to top left, red, blue 5px)", "radial-gradient(red, blue)", "radial-gradient(circle at 10% 20%, red, blue)", "radial-gradient(closest-side ellipse at left, red, blue)", "radial-gradient(5px 6px, red, blue)", "conic-gradient(red, blue)", "conic-gradient(from 45deg at 10px 20px, red 10deg, blue)", "linear-gradient(red)", "linear-gradient(in oklch, red, blue)", "url(a.png), linear-gradient(red, blue)", "image-set(url(a.png) 1x, url(b.png) 2x)", "foo"]
PLACE = ["normal", "center", "start", "end", "flex-start", "flex-end", "stretch", "space-between", "space-around", "space-evenly", "baseline", "first baseline", "last baseline", "safe center", "unsafe end", "left", "right", "self-start", "auto", "center center"]
TRACKS = ["none", "100px", "1fr 2fr", "auto min-content max-content", "minmax(100px, 1fr)", "minmax(1fr, 1px)", "repeat(3, 1fr)", "repeat(2, 1fr 2fr) 5px", "repeat(auto-fill, minmax(10em, 1fr))", "repeat(auto-fit, 100px)", "repeat(auto-fit, 1fr)", "[a] 1px [b c] 2px [d]", "repeat(2, [a] 1px [b])", "fit-content(50%)", "calc(10px + 5%) 10%", "subgrid", "subgrid [a] [b]", "1px foo", "repeat(0, 1px)", "minmax(auto, 0)"]
LINES = ["auto", "1", "-1", "0", "span 2", "span a", "a", "2 a", "a 2", "span 2 a", "a span", "span", "1.5"]
# Each property with the style that stands before it, and the values.
VALUES = {
    "display": ("", "block inline none contents flow|block flow|inline flow-root|block flex|inline table|list-item block flow-root|inline list-item|run-in|ruby|block ruby|math|-webkit-box|-webkit-inline-flex|grid-lanes|table-cell|ruby-text|flow-root|inline grid|flex inline|foo".replace(" none ", "|none|").replace("block inline|", "block|inline|").split("|")),
    "font-size": ("", ["1px", "0", "1e9px", "0.00001px", ".3333333px", "xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large", "smaller", "larger", "120%", "calc(1em + 2px)", "calc(50% + 1px)", "1ex", "1ch", "1cap", "1ic", "1lh", "1rlh", "1rem", "2vw", "math", "12", "-1px"]),
    "font-weight": ("", ["bold", "normal", "bolder", "lighter", "350", "1", "0", "1001", "calc(300 + 50)", "350.5"]),
    "font-style": ("", ["italic", "oblique", "oblique 14deg", "oblique 20deg", "oblique 0deg", "oblique 100deg", "foo"]),
    "font-stretch": ("", ["condensed", "50%", "-1%", "ultra-expanded"]),
    "font-variant": ("", ["small-caps", "none", "no-common-ligatures tabular-nums", "foo", "all-petite-caps slashed-zero"]),
    "font-family": ("", ["Open Sans", '"Open Sans"', '"Arial"', "serif", '"serif"', "a b , c", "inherit x", "system-ui", "-apple-system", "BlinkMacSystemFont", "1a", '"1a"', r"\31 a", "monospace,monospace", "SERIF", '"a-b"', '"--a"', '"é"', "default", '"initial"', '"a  b"', "a  b", "Font 1", '"_a"', '"a.b"']),
    "font": ("", ["12px a", "italic bold 12px/30px Georgia, serif", "small-caps 700 condensed 1em/2 x", "12px", "menu", "bold a", "normal normal 12px a", "1e1px/1.5 'a b'", "oblique 10deg 12px a", "12px/0 a", "italic italic 12px a", "caption", "12px/calc(1 + 1) a"]),
    "font-feature-settings": ("", ["normal", '"liga" 0', '"kern", "liga" off', '"abc"', '"smcp" 2']), "font-variation-settings": ("", ["normal", '"wght" 500', '"wght" 5, "wdth" 7.5', '"wght"']),
    "line-height": ("", ["normal", "1.5", "20px", "120%", "calc(1 + .5)", "1em", "0", "-1", "1.33333333", "calc(100% + 1px)"]),
    "letter-spacing": ("", ["normal", "0", "1px", "1%", ".1em"]), "word-spacing": ("", ["normal", "1px", "10%"]), "text-indent": ("", ["1em", "5%", "1em hanging", "each-line 1px", "foo"]),
    "text-align": ("", ["left", "start", "justify", "match-parent", "-webkit-center", "justify-all"]), "text-transform": ("", ["uppercase", "full-width", "math-auto", "none", "capitalize"]),
    "white-space": ("", ["normal", "pre", "nowrap", "pre-wrap", "pre-line", "break-spaces", "preserve nowrap", "collapse", "nowrap preserve", "wrap", "none", "break-spaces nowrap", "preserve-breaks nowrap"]),
    "text-wrap": ("", ["balance", "nowrap", "pretty", "wrap stable", "nowrap balance", "foo"]), "tab-size": ("", ["4", "4px", "-1", "2.5", "1em"]), "hyphens": ("", ["auto", "none"]), "word-break": ("", ["break-all", "keep-all", "break-word", "auto-phrase"]), "overflow-wrap": ("", ["anywhere", "break-word"]),
    "text-shadow": ("", ["none", "1px 2px", "red 1px 2px 3px", "1px 2px 3px 4px", "1px 2px red, 0 0 1em blue"]), "quotes": ("", ["none", "auto", '"a" "b"', '"a"', '"a" "b" "c" "d"']),
    "color": ("", COLORS), "background-color": ("", COLORS), "color-scheme": ("", ["light", "dark", "light dark", "only dark", "normal", "foo", "dark dark"]),
    "list-style-type": ("", ["disc", '"x"', "foo", "none", "lower-greek", 'symbols("*")', "DECIMAL", "Foo", "decimal-leading-zero"]), "list-style": ("", ["none", "square inside", "url(x) none", "inside", "foo bar baz", "none none", "circle url(x) outside"]),
    "width": ("", SIZES), "min-width": ("", SIZES), "max-height": ("", SIZES), "margin-top": ("", BOXY), "padding-left": ("", BOXY), "top": ("", BOXY),
    "margin": ("", ["1px", "1px 2px", "1px 2px 3px", "1px 2px 3px 4px", "auto", "1px foo", "1px, 2px", "calc(1px + 1em) 5%"]), "inset": ("", ["1px", "1px 2px 3px 4px"]), "padding": ("", ["1px 2px", "-1px"]),
    "border-top-width": ("border-style: solid", ["thin", "medium", "thick", "1.5px", ".1px", "2.99px", "5%", "0", "-1px", "1in"]), "border": ("", ["1px solid red", "solid", "red", "none", "1px", "thick double #abc", "1px 2px solid", "0", "dashed 2px"]),
    "border-radius": ("", ["5px", "5px 10%", "1px 2px 3px 4px / 5px 6px", "1px / 2px", "-1px", "1px 2px 3px 4px 5px"]), "outline": ("", ["1px solid red", "auto", "none", "dotted"]), "box-shadow": ("", ["none", "1px 2px", "inset 1px 2px 3px 4px red", "red 1px 2px, 0 0 5px blue inset", "1px", "1px 2px -3px"]),
    "opacity": ("", [".5", "50%", "2", "-1", ".123456789"]), "z-index": ("", ["1", "1.5", "calc(1.5)", "auto", "99999999999", "-1"]), "vertical-align": ("", ["5px", "50%", "middle", "calc(1px + 5%)", "-webkit-baseline-middle", "super"]), "aspect-ratio": ("", ["auto", "1", "16 / 9", "16/9 auto", "auto 1/2", "0/1", "-1"]),
    "background-image": ("", IMAGES), "background": ("", ["red", "none", "url(x) red", "url(x) no-repeat center / cover fixed content-box red", "red url(x)", "url(a), url(b) blue", "url(a) red, url(b)", "center", "0 0", "linear-gradient(red, blue) 5px 10%/auto 5px repeat-x", "border-box padding-box", "foo", "left 5px top 10px url(x)"]),
    "background-position": ("", ["center", "left", "top", "10px", "10px 20%", "right 5px bottom 10%", "bottom left", "top 5px left", "left left", "center, 5px 6px"]), "background-size": ("", ["cover", "contain", "auto", "5px", "5px auto", "10% 20%", "auto, 5px", "cover 5px"]), "background-repeat": ("", ["repeat-x", "no-repeat", "space round", "repeat repeat", "repeat no-repeat"]), "background-clip": ("", ["text", "border-box", "content-box, padding-box"]),
    "transform": ("", ["none", "translate(5px, 10%)", "translateX(5px)", "rotate(45deg)", "scale(2)", "scale(2, 3) rotate(.5turn)", "matrix(1, 0, 0, 1, 5, 6)", "translate(-50%, calc(5px + 1%))", "skewX(10deg)", "translate3d(1px, 2px, 0)", "translateZ(0)", "scale(50%)", "foo(1)", "rotate(1)", "perspective(5px)"]), "transform-origin": ("", ["left", "top right", "5px 6px", "center 10%", "1px 2px 3px"]), "translate": ("", ["none", "5px", "5px 10%", "1px 2px 3px"]), "rotate": ("", ["none", "45deg", "x 1deg"]), "scale": ("", ["none", "2", "2 3", "50%"]),
    "filter": ("", ["none", "blur(5px)", "opacity(50%) blur(0)", "drop-shadow(1px 2px red)"]), "clip-path": ("", ["none", "inset(50%)", "circle(5px at center)", "polygon(0 0, 1px 1px)"]), "clip": ("", ["auto", "rect(0, 0, 0, 0)", "rect(1px 2px 3px auto)", "rect(0 0 0)"]), "will-change": ("", ["auto", "transform", "transform, opacity"]), "contain": ("", ["none", "strict", "content", "size layout", "paint layout"]),
    "flex": ("", ["1", "none", "auto", "1 1 0", "2 3 10%", "0 auto", "1 1", "5px", "initial", "1 2 3", "0 0 content", "1 auto 2"]), "flex-flow": ("", ["row wrap", "wrap", "column-reverse", "wrap-reverse column", "row row"]), "flex-basis": ("", ["auto", "content", "5px", "min-content", "-1px"]), "order": ("", ["1", "-1", "1.5"]),
    "justify-content": ("", PLACE), "align-items": ("", PLACE), "align-self": ("", PLACE), "justify-items": ("", [*PLACE, "legacy", "legacy center"]), "align-content": ("", PLACE), "justify-self": ("", PLACE), "place-content": ("", ["center", "start end", "baseline"]), "place-items": ("", ["center", "start end"]), "gap": ("", ["1px", "1px 5%", "normal", "-1px"]),
    "grid-template-columns": ("", TRACKS), "grid-auto-rows": ("", ["auto", "1px 2fr", "minmax(1px, auto)", "none"]), "grid-template-areas": ("", ["none", '"a b" "c c"', '"a  .. b"', '"a b" "c"', '"a b" "b a"']), "grid-auto-flow": ("", ["row", "column", "dense", "column dense", "row dense"]), "grid-row-start": ("", LINES), "grid-area": ("", ["a", "1 / 2 / 3 / 4", "1 / 2", "a / b", "auto", "span 2 / 3"]), "grid-column": ("", ["1 / 3", "a", "1 / -1", "span 2", "2 / span 2", "1 2"]),
    "grid-template": ("", ["none", "1px / 2px", '"a b" 1px "c c" 2px / 1fr 2fr', '"a" "b"', '[x] "a" 1px [y] / auto']), "grid": ("", ["none", "auto-flow / 1fr 1fr", "1px / auto-flow dense 2px", '"a" 5px / 1fr', "auto-flow 1px / 2px"]),
    "text-decoration": ("", ["none", "underline", "overline underline", "line-through dotted red", "underline 2px", "blink", "underline underline", "wavy underline from-font"]), "text-overflow": ("", ["ellipsis", "clip", '"x"']), "columns": ("", ["2", "5px", "2 5px", "auto", "auto 3", "1 2"]),
    "content": ("", ["none", "normal", '"a"', "attr(x)", "counter(a)", 'counters(a, ".")', 'counter(a, upper-roman) " x"', "open-quote", "url(x.png)", '"a" / "b"', "foo", r'"\201c"']), "counter-reset": ("", ["a", "a 5", "a b 2", "none", "reversed(a)", "1"]), "counter-increment": ("", ["a", "a -1", "none"]),
    "overflow": ("", ["hidden", "auto hidden", "clip", "clip hidden", "overlay", "visible auto", "foo"]), "object-position": ("", ["left", "5px 10%", "right 5px top"]), "object-fit": ("", ["cover", "scale-down"]), "border-spacing": ("", ["1px", "1px 2px", "-1px", "1%"]), "border-color": ("", ["red blue", "currentcolor"]), "border-style": ("", ["solid dashed", "groove none"]),
    "all": ("color: red; top: 1px", ["initial", "unset", "red"]), "-webkit-box-orient": ("", []), "zoom": ("", []),
}
VALUES = {prop: entry for prop, entry in VALUES.items() if entry[1]}


OLD_TAGS = "div p h1 h3 section center blockquote ul li pre button input select hr fieldset table table tbody thead tr td td th caption img span".split()


def random_page(rng, is_old=False):
    """A random tree and random rules, most of which match something. An old page has tables, controls and align, and may have no doctype."""
    pick = lambda *of: rng.choice(of)
    tags, words = OLD_TAGS if is_old else ["div", "p", "span", "b", "ul", "li", "h2", "pre", "code", "a", "small", "td"], "abcdef"

    def tree(depth):
        tag = rng.choice(tags)
        # Chromium does nothing with align on a button, unless dir stands beside it. Then the answer hangs on the pages it saw before.
        align = f" align={pick('left', 'right', 'center', 'middle', 'justify', 'CENTER', 'top', 'x')}" if is_old and rng.random() < .4 else ""
        if tag == "select" or tag == "img" and is_old:  # what else stands in a select, and a picture that is missing, take their style from parts that no page sees
            return f"<{tag}{align} class={rng.choice(words)}>{'<option>x</option></select>' if tag == 'select' else ''}"
        if tag == "table" and is_old and depth:
            cells = lambda: "".join(f"<{(c := pick('td', 'td', 'th'))}{pick('', '', ' align=center', ' align=right', f' class={rng.choice(words)}')}>x{tree(depth - 2) if depth > 1 else ''}</{c}>" for _ in range(rng.randint(1, 2)))
            rows = "".join(f"<tr{pick('', '', ' align=center', f' class={rng.choice(words)}')}>{cells()}</tr>" for _ in range(rng.randint(1, 2)))
            return f"<table{align}{pick('', ' border=1', ' bordercolor=red', ' rules=all', ' cellpadding=3')} class={rng.choice(words)}>{rows}</table>"
        attrs = align + "".join([f" class='{' '.join(rng.sample(words, rng.randint(1, 3)))}'" if rng.random() < .7 else "", f" id={pick('x', 'y', 'z')}" if rng.random() < .1 else "", " href=#" if rng.random() < .2 else "", f" title='{pick('one', 'two one', 'One')}'" if rng.random() < .2 else "", f" dir={pick('ltr', 'rtl')}" if rng.random() < .05 and tag not in ("button", "select") else "", f" style='{block(2)}'" if rng.random() < .1 else ""])
        return f"<{tag}{attrs}>{pick('x', '', ' ')}{''.join(tree(depth - 1) for _ in range(rng.randint(0, 4) if depth else 0))}</{tag}>"

    def compound(deep=True):
        out = pick("", "", "*", *tags) + "".join("." + rng.choice(words) for _ in range(pick(0, 1, 1, 2)))
        if rng.random() < .3:
            out += pick("#x", "[title]", "[title~=one]", "[title=one i]", "[href]", ":link", ":first-child", ":last-child", ":empty", ":only-child", ":nth-child(odd)", f":nth-child({pick('', '-', '3')}n + {rng.randint(0, 4)})", ":nth-last-child(2)", ":first-of-type", ":nth-of-type(2n)", ":root", ":hover", ":dir(rtl)")
        if deep and rng.random() < .3:
            out += f":{pick('is', 'not', 'where', 'not', 'nth-child(2n of', 'is')}{'(' if out[-1:] != '(' else ''}{selector(False)}, {compound(False)})".replace("of(", "of ")
        elif deep and rng.random() < .1:
            out += f":has({pick('', '> ', '+ ', '~ ')}{compound(False)})"
        return out or "*"

    def selector(deep=True):
        return "".join(compound(deep) + pick(" ", " ", " > ", " + ", " ~ ") for _ in range(pick(0, 0, 1, 1, 2))) + compound(deep)

    def declaration():
        prop = pick("color", "margin", "width", "font-size", "display", "border", "margin-inline-start", "line-height", "font-family", "--v", "--w", "direction", "background", "font", "text-align", "float", "position", "padding-left", "padding-inline", "white-space", "top", "all", "text-transform", "writing-mode", "list-style", "height", "font-weight")
        length = lambda: pick("0", "5px", "1em", "2rem", "10%", "1ex", "calc(1em + 3px)", "calc(5% - 2px)", "var(--v)", "var(--w, 7px)", "2vw", "3ch", "max(1em, 9px)")
        value = {"color": lambda: pick("red", "#123", "currentcolor", "hsl(20 50% 50%)", "var(--w)", "var(--v, lime)"), "margin": lambda: " ".join(length() for _ in range(rng.randint(1, 4))), "font-size": lambda: pick("small", "larger", "smaller", "20px", "1.2em", "80%", "medium", "var(--v)"), "display": lambda: pick("block", "inline", "flex", "grid", "none", "inline-block", "list-item", "contents", "table"),
            "border": lambda: pick("1px solid", "2px dashed red", "none", "medium dotted", "var(--v) solid var(--w)"), "line-height": lambda: pick("1.5", "2em", "normal", "120%", "30px"), "font-family": lambda: pick("monospace", "serif", "Arial, sans-serif", "monospace, x"), "--v": lambda: pick("3px", "1em", "var(--w)", "blue", "", "initial"), "--w": lambda: pick("8px", "var(--v)", "green", "inherit"), "direction": lambda: pick("rtl", "ltr"),
            "background": lambda: pick("red", "none", "url(x) 5px", "var(--w)"), "font": lambda: pick("12px serif", "italic 2em/1.5 monospace", "bold 12px"), "text-align": lambda: pick("left", "center", "end"), "float": lambda: pick("left", "none", "right"), "position": lambda: pick("absolute", "relative", "static", "sticky"), "white-space": lambda: pick("pre", "nowrap", "normal"), "all": lambda: pick("initial", "unset", "revert", "inherit"), "text-transform": lambda: pick("uppercase", "none"),
            "writing-mode": lambda: pick("vertical-rl", "horizontal-tb", "vertical-lr"), "list-style": lambda: pick("none", "square", "inside decimal"), "font-weight": lambda: pick("bold", "bolder", "lighter", "300")}.get(prop, length)()
        if rng.random() < .12:
            value = pick("inherit", "initial", "unset", "revert", "revert-layer")
        return f"{prop}: {value}{pick('', '', '', '', '', ' !important')}"

    def block(count):
        return "; ".join(declaration() for _ in range(rng.randint(1, count)))

    def rule(depth=2):
        inner = f"{block(4)}; {rule(depth - 1)}" if depth and rng.random() < .15 else block(4)
        text = f"{selector() if depth == 2 else pick('&', '& ', '> ', '') + compound(False)} {{ {inner} }}"
        around = pick(*["%s"] * 12, "@layer a { %s }", "@layer b { %s }", "@layer { %s }", "@media (min-width: 500px) { %s }", "@media print { %s }", "@supports (display: grid) { %s }", "@layer b.c { %s }")
        return around.replace("%s", text)
    page = styled(pick("", "@layer b, a;\n") + "\n".join(rule() for _ in range(rng.randint(5, 40))), "<body>" + "".join(tree(4) for _ in range(3)))
    return page.replace("<!doctype html>", "") if is_old and rng.random() < .6 else page


def check(name, is_right, seen="", show=True):
    COUNT[name.split()[0]] += 1
    name = numbered(name)
    if not is_right:
        WRONG.append(name)
        if show:
            print(f"wrong: {name}\n  {seen}")


async def real(o):
    names = pages.names_in(o.pages)
    base, program = serve(o.pages), Program(o.engine, o.pages)
    for width in 400, 700, 1400:
        async def visit(tab, name):
            await tab.goto(base + name + "/index.html")
            return await tab.evaluate(REAL, [pages.STYLE, pages.OLD])
        theirs, _ = await in_browser("chromium", names, visit, size=(width, 800), scripts=False)
        for name in names:
            ours = program.ask({"kind": "style", "page": name + "/index.html", "width": width, "height": 800}, 60) or []
            got, off = theirs[name], collections.Counter()
            same = got and [e.get("tag") for e in ours] == got["tags"]
            judged = right = others = kept = 0
            for i, (style, bare) in enumerate(zip(got["style"], got["bare"]) if same else ()):
                for prop, value, plain in zip(pages.STYLE, style, bare):
                    fits = ours[i].get(prop) == value
                    if value != plain:
                        judged, right = judged + 1, right + fits
                    else:
                        others, kept = others + 1, kept + fits
                    if not fits:
                        off[prop, value, ours[i].get(prop)] += 1
            seen = f"{right} of {judged} values of the page, {kept} of {others} others, most often {off.most_common(4)}"
            check(f"real {name} at {width}", same and right >= 0.98 * judged and kept >= 0.99 * others, seen)
            if o.all and off:
                print(f"real {name} at {width}: {seen}")
    program.stop()


SHOWN = 6


def show_difference(name, names, theirs, ours, sources):
    """Every element and value is right, or the first ones that are not are named."""
    if not isinstance(ours, list) or [e.get("tag") for e in ours] != [t[0] for t in theirs]:
        return check(name, False, "other elements than Chromium, or no answer")
    off = [(i, t[0], n, v, e.get(n)) for i, (t, e) in enumerate(zip(theirs, ours)) for n, v in zip(names, t[1:]) if e.get(n) != v]
    check(name, not off, f"{len(off)} values, " + "\n    ".join(f"element {i} <{t}> {n}: Chromium {v!r}, ours {w!r}" for i, t, n, v, w in off[:SHOWN]) + sources)


async def small(o, folder):
    """Writes every page, reads them all in one browser, and asks our program for the same."""
    jobs = {}
    if o.wants("part"):
        for i, (name, files) in enumerate(PARTS.items()):
            files = files if isinstance(files, dict) else {"index.html": files}
            for path, content in files.items():
                (folder / f"part{i}" / path).parent.mkdir(parents=True, exist_ok=True)
                (folder / f"part{i}" / path).write_bytes(content if isinstance(content, bytes) else content.encode())
            jobs[f"part {name}"] = f"part{i}/index.html", LISTED
    if o.wants("random"):
        for seed in range(o.cases):
            (folder / f"random{seed}.html").write_text(random_page(random.Random(seed)))
            jobs[f"random {seed}"] = f"random{seed}.html", LISTED
            (folder / f"old{seed}.html").write_text(random_page(random.Random(1000 + seed), is_old=True))
            jobs[f"random {seed} of the old kind"] = f"old{seed}.html", LISTED
    if o.wants("values"):
        for i, (prop, (around, values)) in enumerate(VALUES.items()):
            quoted = [v.replace("&", "&amp;").replace('"', "&quot;") for v in values]
            body = "".join(f'<p style="{around}; {prop}: {v}"></p>' for v in quoted)
            (folder / f"values{i}.html").write_text(f"<!doctype html><meta charset=utf-8><body style='font: 20px Times; color: rgb(1, 2, 3)'>{body}")
            jobs[f"values {prop}"] = f"values{i}.html", LISTED if prop in ("all", "border", "font") else (*o.longhands(prop),)
    base, program = serve(folder), Program(o.engine, folder)

    async def visit(tab, name):
        await tab.goto(base + jobs[name][0])
        return await tab.evaluate(READ, list(jobs[name][1]))
    theirs, _ = await in_browser("chromium", jobs, visit, size=(1000, 800), scripts=False)
    for name, (page, names) in jobs.items():
        ours = program.ask({"kind": "style", "page": page, "width": 1000, "height": 800, "properties": list(names)}, 60)
        text = json.dumps(ours).replace(folder.as_uri() + "/", base)  # the same file has another address on either side
        ours, right, kind = json.loads(text), theirs[name] or [], name.split()[0]
        if kind != "values":
            show_difference(name, names, right, ours, f"\n  in {page}" if o.keep else "")
            continue
        values = VALUES[name.split()[1]][1]
        for value, want, got in zip(values, right[-len(values):], (ours or [])[-len(values):] or [{}] * len(values)):
            # The last digit of a mixed colour hangs on how Chromium rounds on the way there.
            about = (lambda text: re.sub(r"\d*\.\d+", lambda m: f"{float(m[0]):.5g}", text or "")) if "color-mix" in value else str
            off = {n: (v, got.get(n)) for n, v in zip(names, want[1:]) if about(v) != about(got.get(n))}
            check(f"{name}: {value}", not off, f"Chromium and ours: {off}")
    program.stop()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pages", type=pathlib.Path, default=DATA / "pages")
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--only", default="", help="real, part, values or random")
    ap.add_argument("--cases", type=int, default=150, help="how many random pages")
    ap.add_argument("--keep", type=pathlib.Path, help="write the pages here and keep them")
    ap.add_argument("--all", action="store_true", help="name everything that differs, also on real pages that pass")
    o = ap.parse_args()
    globals()["SHOWN"] = 1000 if o.all else 6
    o.wants = lambda kind: o.only in ("", kind)
    parts = {"inset": ["top", "right", "bottom", "left"], "flex-flow": ["flex-direction", "flex-wrap"], "gap": ["row-gap", "column-gap"], "columns": ["column-width", "column-count"], "place-content": ["align-content", "justify-content"], "place-items": ["align-items", "justify-items"],
        "grid-area": ["grid-row-start", "grid-column-start", "grid-row-end", "grid-column-end"], "border-color": [f"border-{side}-color" for side in ("top", "right", "bottom", "left")], "border-style": [f"border-{side}-style" for side in ("top", "right", "bottom", "left")],
        "border-radius": [f"border-{corner}-radius" for corner in ("top-left", "top-right", "bottom-right", "bottom-left")]}
    o.longhands = lambda prop: parts.get(prop) or [n for n in LISTED if n == prop or n.startswith(prop + "-")] or [prop]
    if o.wants("real"):
        asyncio.run(real(o))
    (HERE / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = o.keep.resolve() if o.keep else pathlib.Path(folder).resolve()
        asyncio.run(small(o, folder))
    print("\n".join(f"{kind}: {n:,} checks against Chromium run live" for kind, n in COUNT.items()))
    print(f"{len(WRONG)} wrong" if WRONG else "styles are Chromium's")
    return bool(WRONG)


if __name__ == "__main__":
    sys.exit(main())
