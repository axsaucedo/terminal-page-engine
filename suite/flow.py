"""What flows on a page beside plain blocks and text, against Chromium 159 run live, scripts off. That is the source of truth of every check here.

  flow.py [--engine PROGRAM] [--only WORD] [--cases N] [--keep DIR]

article  a written page with a floated picture and its caption, lists in lists, a quote, footnotes and a form, at three widths
rules    short cases for one rule each: every box, and the place of every word
random   random documents of floats, lists, clear and formatting contexts with a fixed seed: every number of every box
"""
import argparse, pathlib, random, sys, tempfile

from PIL import Image

import blocks, text
from engine import DEFAULT, HERE

WIDTHS = 360, 700, 1000
WORDS = "The quick brown fox jumps over the lazy dog, and then it sleeps for a while near the river until the sun goes down."
SVG = '<svg xmlns="http://www.w3.org/2000/svg"{}><rect width="10" height="10"/></svg>'

ARTICLE = f"""<!doctype html><html lang=en><meta charset=utf-8><title>Article</title><style>
 body {{ font: 16px/1.5 Georgia; max-width: 720px; margin: 0 auto; padding: 0 16px }} figure {{ float: right; margin: 0 0 1em 1.5em; width: 200px; border: 1px solid; padding: 6px }}
 figure img {{ max-width: 100%; height: auto; display: block }} figcaption {{ font-size: .8em; line-height: 1.3 }} .left {{ float: left; margin: 4px 12px 4px 0 }} blockquote {{ border-left: 4px solid; padding-left: 1em; margin: 1em 0 }}
 blockquote::before {{ content: open-quote; font-size: 2em }} blockquote::after {{ content: close-quote }} .toc {{ counter-reset: part }} .toc li::marker {{ font-weight: bold }} h2 {{ counter-increment: part; clear: both }} h2::before {{ content: counter(part) ". " }}
 .notes {{ font-size: 13px; border-top: 1px solid; clear: both }} sup {{ line-height: 0 }} label {{ display: block; margin: 8px 0 }} .clearfix::after {{ content: ""; display: table; clear: both }} aside {{ float: left; width: 40%; background: #eee }}
</style><body class=toc><h1>The river and the fox</h1><p>{WORDS}<sup><a href=#n1>[1]</a></sup> {WORDS}</p><figure><img src=wide.png alt="A river"><figcaption>A river, seen from the hill. {WORDS[:50]}</figcaption></figure>
<p><img class=left src=small.gif alt="">{WORDS} <code>fox.jump()</code> {WORDS}</p><p>{WORDS}</p><h2>Things to bring</h2><ul><li>A coat<li>Food for the way: <ol><li>bread<li value=7>cheese<ol type=a><li>hard<li>soft</ol><li>apples</ol><li><p>A map.</p><p>{WORDS}</p></ul>
<blockquote><p>{WORDS}</p><footer>A person</footer></blockquote><h2>Places</h2><dl><dt>Hill<dd>High up.<dt>River<dd>{WORDS}</dl><div class=clearfix><aside><p>Beside.</p></aside><p>{WORDS}</p></div><hr>
<ol start=9 class=roman style="list-style: upper-roman inside"><li>nine<li>ten<li>{WORDS}</ol><h2>Write to us</h2><form><label>Name <input name=n></label><label>Age <input type=number value=5></label><label><input type=checkbox checked> I agree</label>
<label><input type=radio name=r> One <input type=radio name=r> Two</label><label>Where <select><option>Hill<option>By the river</select></label><label>Words<br><textarea rows=4 cols=30>Dear fox</textarea></label><fieldset><legend>Choice</legend><button>Send it</button> <input type=submit> <input type=reset value="Start again"></fieldset>
<progress value=.3></progress> <meter value=.5></meter></form><details><summary>More</summary><p>{WORDS}</p></details><details open><summary>Less</summary><p>{WORDS}</p></details><div class=notes><ol><li id=n1>{WORDS}<li>Second.</ol></div></body>"""

F = lambda side, size="60px", more="": f'<b style="float: {side}; width: {size}; height: 40px; {more}"></b>'
D = lambda inside, style="width: 240px": f'<div style="{style}">{inside}</div>'
LISTS = "disc circle square decimal decimal-leading-zero lower-roman upper-roman lower-alpha upper-latin lower-greek armenian georgian hebrew hiragana katakana cjk-decimal cjk-earthly-branch arabic-indic devanagari thai disclosure-open disclosure-closed none '-- '".split(" ")
KINDS = "text password email number search tel url date time month week datetime-local checkbox radio range color file submit reset button image hidden".split()

RULES = {
    "floats and lines": [D(a + WORDS + b) for a, b in ((F("left"), ""), (F("right"), ""), (F("left") + F("right", "50px", "height: 70px"), ""), (F("left", "100px") * 3, ""), (F("left", "100px") + F("right", "200px"), ""), (F("left", "300px"), ""))]
        + [D(f"The quick brown {F(s, w)} fox jumps over the lazy dog and then it {F('left')} sleeps") for s in ("left", "right") for w in ("60px", "150px", "260px")] + [D(f"{F('left')}<br>one<br style='clear: left'>two"), D(f"{F('left')}<span style='padding: 0 9px; border: 1px solid'>{WORDS} {F('right')}</span> end")]
        + [D(F("left") + WORDS, f"width: 240px; text-align: {a}; text-indent: 20px") for a in ("right", "center", "justify")] + [D(F("left", "200px") + "Incomprehensibilities of it"), D(F("left") + "<i style='display: inline-block; width: 200px; height: 30px'></i> after")],
    "clear": [D(f"{F('left')}{F('right', '50px', 'height: 80px')}<p style='clear: {c}; margin: {m}'>one</p><p>two</p>") for c in ("left", "right", "both") for m in ("0", "20px 0", "60px 0", "-10px 0")] + [D(f"<p>{F('left')}one</p><div style='clear: both'></div><p>two</p>"), D(f"{F('left')}{F('left', '60px', 'clear: left')}{F('right', '60px', 'clear: left')}{WORDS}")]
        + [D(f"<div style='margin: 15px 0'>{F('left')}<div style='clear: left; margin-top: {m}'>in</div></div>after") for m in ("0", "30px", "50px")],
    "blocks beside floats": [D(f"{F(s)}<div style='{k}; {w}'>beside the float</div><p>after it</p>") for s in ("left", "right") for k in ("overflow: hidden", "display: flow-root", "display: flow-root; margin-left: 20px", "display: flow-root; margin: 10px") for w in ("", "width: 170px", "width: 200px", "width: 50%")]
        + [D(f"{F('left', '100px')}{F('right', '100px', 'height: 20px')}<div style='display: flow-root; {w}'>one two three four five</div>") for w in ("", "width: 100px", "min-width: 80px")] + [D(f"{F('left')}<hr>one<table><tr><td>cell of a table</table>")],
    "what holds floats": [D(f"<div style='{k}; border: 1px solid'>{F('left')}</div>x") for k in ("", "overflow: hidden", "display: flow-root", "float: left", "position: absolute", "display: inline-block", "height: 10px")] + [D(f"<div style='{m}'>{F('left', '60px', 'margin: 5px')}</div><div style='{m}'>{F('left')}text</div>") for m in ("margin: 10px 0", "padding: 5px", "margin-top: -8px")],
    "floats as wide as their content": [D(f"<div style='float: left; {s}'>{t}</div>{WORDS}") for s in ("", "padding: 4px; margin: 3px", "max-width: 90px", "min-width: 150px") for t in ("short", WORDS, "<p>a</p><p>longer words here</p>", F("left") + F("left") + "x", F("left") + "<div style='clear: left'>under</div>")] + [f"<div style='width: {w}'>{F('left')}{F('left', '50px')}<p>word {F('right', '30px')} longer</p></div>" for w in ("min-content", "max-content", "fit-content")],
    "negative margins of floats": [D(F("left", "60px", f"margin: {m}") + F("left", "80px") + WORDS) for m in ("0 0 0 -20px", "0 -30px 0 0", "-10px 0 0 0", "0 0 -20px 0", "0 -60px 0 0")] + [D(F("left", "100%", "") + F("left", "50px", f"margin-left: {m}") + "x") for m in ("-100%", "-50px", "-20px")],
    "floats in other directions": [D(F("left") + F("right", "30px") + WORDS + F("inline-start") + "<p style='clear: inline-end'>x</p>", f"{s}; width: 240px; height: 240px") for s in ("direction: rtl", "writing-mode: vertical-rl", "writing-mode: vertical-lr", "writing-mode: sideways-lr", "writing-mode: vertical-rl; direction: rtl")],
    "lists": [f"<ol style='list-style: {t} {p}'><li>one<li value=14>two<li>three {WORDS}</ol>" for t in LISTS for p in ("outside", "inside")] + ["<ol reversed><li>a<li>b<li value=9>c<li>d</ol>", "<ol start=-2><li>a<li>b</ol>", "<ol type=I start=3><li>a<li>b</ol>", "<ul><li><ul><li><ul><li>x</ul></ul></ul>", "<ul><li><p>p</p><li><div></div><li><ul><li>in</ul><li></ul>", "<li>alone", "<ul style='direction: rtl'><li>a<li>b</ul>",
        "<ul style='list-style-image: url(small.gif)'><li>a<li>b</ul>", "<ul style='list-style: url(small.gif) inside'><li>a<li>b</ul>", "<ul style='list-style: url(gone.gif) square inside'><li>a</ul>", "<ul><li style='font-size: 30px; line-height: 1'>big<li style='overflow: hidden'>cut<li style='display: flow-root list-item'>root</ul>"],
    "marker": [f"<style>.m{i}::marker {{ {s} }}</style><ul style='list-style-position: {p}'><li class=m{i}>one<li>two</ul>" for i, (s, p) in enumerate((s, p) for s in ("content: '-> '", "font-size: 30px", "content: counter(list-item) ') '; font-weight: bold", "content: none", "content: url(small.gif)") for p in ("outside", "inside"))],
    "generated content": [f"<style>.g{i}::before {{ content: {c} }} .g{i}::after {{ content: {a} }}</style><p class=g{i} title=words>text</p>" for i, (c, a) in enumerate((("'one '", "' two'"), ("attr(title) ' '", "attr(nothing)"), ("open-quote", "close-quote"), ("open-quote open-quote 'x'", "close-quote close-quote"), ("url(small.gif)", "url(gone.gif)"), ("'a' url(small.gif) 'b'", "'\\A c'"), ("no-open-quote", "close-quote")))]
        + ["<style>.c { counter-reset: a 3 b } .c p { counter-increment: a b 2 } .c p::before { content: counter(a) '/' counter(b, upper-roman) ': ' }</style><div class=c><p>one<p>two<p style='counter-set: a 20'>three</div>", "<style>.n { counter-reset: n } .n li { counter-increment: n; display: block } .n li::before { content: counters(n, '.') ' ' }</style><ol class=n><li>a<ol class=n><li>b<li>c</ol><li>d</ol>",
           "<p><q>one <q>two <q>three</q></q></q></p><p lang=de><q>eins <q>zwei</q></q></p><p style='quotes: \"<<\" \">>\"'><q>a <q>b</q></q></p>", "<style>.f::before { content: ''; float: left; width: 20px; height: 20px } .t::after { content: 'x'; display: block; margin: 5px }</style><div class='f t'>text</div>"],
    "pictures": [f"<p>a <img src={f} {a}> b</p>" for f in ("wide.png", "photo.jpg", "small.gif", "photo.webp", "both.svg", "box.svg", "bare.svg", "wide.svg", "tall.svg") for a in ("", "width=50", "height=30", "style='width: 40px; height: 10px'", "style='max-width: 60px; min-height: 50px'", "style='width: 50%; height: auto; padding: 3px; border: 1px solid'")],
    "pictures that are missing": [f"<p>a <img src=gone.png {a}> b</p>" for a in ("", "alt=''", "alt='some words for it'", "alt='some words' width=80", "alt='some words' width=100 height=50", "width=30 height=20", "alt='words' style='display: block'", "alt='' width=20 height=20")] + ["<img>", "<img alt=words>", "<p><img src=wide.png srcset='small.gif 1x, tall.svg 2x'></p>", "<p><img sizes='100px' srcset='small.gif 50w, wide.png 100w, photo.jpg 400w'></p>",
        "<picture><source media='(min-width: 5000px)' srcset=photo.jpg><source type='image/webp' srcset=photo.webp><img src=wide.png></picture>", "<picture><source type='image/nope' srcset=photo.jpg><img src=wide.png></picture>", "<picture><source srcset=wide.png width=80 height=50><img></picture>"],
    "other boxes from outside": ["<video></video>", "<video width=200></video>", "<video poster=wide.png></video>", "<video style='width: 100px'></video>", "<canvas></canvas>", "<canvas width=50 height=20></canvas>", "<canvas width=50 height=20 style='width: 100px'></canvas>", "<iframe></iframe>", "<iframe width=80 height=40></iframe>", "<iframe style='width: 50%' frameborder=0></iframe>", "<embed>", "<embed width=40 height=30>", "<object>fall back</object>", "<object data=wide.png></object>", "<object data=wide.png type=image/png width=60></object>", "<object data=gone.png>words instead</object>", "<audio controls></audio>", "<audio></audio>"],
    "svg": [f"<p>a <svg {a}></svg> b</p>" for a in ("", "width=50", "width=50 height=20", "viewBox='0 0 40 20'", "viewBox='0 0 40 20' width=80", "viewBox='0 0 40 20' height=80", "viewBox='0 0 40 20' style='width: 50px'", "viewBox='0 0 40 20' style='width: 2em; height: 1em; vertical-align: middle'", "width=100% height=30", "width=50% viewBox='0 0 40 20'", "style='display: block' viewBox='0 0 4 1'", "preserveAspectRatio=none viewBox='0 0 40 20' style='max-width: 100px'")] + [D("<svg viewBox='0 0 10 10'></svg>", "float: left"), D("<svg viewBox='0 0 10 10'></svg>", "display: inline-block")],
    "details": [f"<details {a}><summary>{s}</summary><p>inside</p>loose</details>" for a in ("", "open") for s in ("Words", WORDS, "<b>bold</b> <h3 style='display: inline'>h</h3>")] + ["<details>no summary</details>", "<details open>no summary</details>", "<details><summary style='list-style: none'>plain</summary></details>", "<details><summary style='display: block'>block</summary>x</details>", "<details open style='direction: rtl'><summary>rtl</summary>x</details>", "<details><summary>a</summary><details open><summary>b</summary>c</details></details>", "<details open><summary style='list-style-position: outside'>out</summary>x</details>"],
    "rulers and fieldsets": ["<hr>", "<hr width=50%>", "<hr size=10>", "<hr noshade>", "<hr style='border: 0; height: 3px'>", "<hr align=right width=100>", "<fieldset>x</fieldset>", "<fieldset><legend>Name</legend>inside</fieldset>", "<fieldset style='width: 200px'><legend>A long legend that does not fit on a line</legend><p>inside</p></fieldset>", "<fieldset><legend align=center>mid</legend>x</fieldset>", "<fieldset><legend align=right>end</legend>x</fieldset>", "<fieldset><legend style='margin: 5px; padding: 10px'>big</legend>x</fieldset>",
        "<fieldset style='border: 20px solid; padding: 3px'><legend>small</legend>x</fieldset>", "<fieldset style='border: 0'><legend>none</legend>x</fieldset>", "<fieldset><p>first</p><legend>later</legend></fieldset>", "<fieldset style='height: 100px'><legend>fixed</legend><div style='height: 100%'></div></fieldset>", "<fieldset style='float: left'><legend>wide legend</legend>x</fieldset>", "<fieldset style='min-width: 0; width: 50px'>incomprehensibilities</fieldset>"],
    "inputs": [f"<p>a <input type={k}> b</p>" for k in KINDS] + [f"<p>a <input {a}> b</p>" for a in ("size=5", "size=40", "value='some words'", "style='width: 100px'", "style='font-size: 24px'", "style='font: 13px Menlo' size=10", "style='padding: 10px; border: 0'", "style='width: 100%; box-sizing: border-box'", "style='height: 50px'", "type=submit value='Go on'", "type=button value=''", "type=button value='x' style='width: 100px; height: 40px'", "type=checkbox style='width: 30px; height: 30px'", "type=checkbox style='margin: 0'", "type=range style='width: 50%'", "type=image src=wide.png", "type=image alt=words", "type=text placeholder='many words in a small field'", "style='line-height: 40px'", "style='display: block'", "type=number style='width: 5em'", "type=search value=x style='appearance: none'", "type=checkbox style='appearance: none; width: 20px'")],
    "other controls": [f"<p>a <textarea {a}></textarea> b</p>" for a in ("", "rows=5", "cols=10", "rows=1 cols=1", "style='width: 100px; height: 30px'", "style='font: 16px Times'", "style='padding: 0; border: 0'")] + [f"<p>a <select {a}><option>One<option>A longer choice<option>Three</select> b</p>" for a in ("", "size=2", "multiple", "size=6", "style='width: 60px'", "style='font-size: 20px'", "style='appearance: none'", "style='padding: 8px'", "style='height: 40px'", "style='border: 1px solid'")] + ["<p><select></select></p>", "<p><select><optgroup label='A group of them'><option>x</optgroup></select></p>"]
        + [f"<p>a <button {a}>{t}</button> b</p>" for a in ("", "style='width: 120px; height: 60px'", "style='padding: 0; border: 0'", "style='font-size: 20px'", "style='display: block; height: 50px'") for t in ("Send", "two<br>lines", "<i>x</i><div>block</div>", "")] + ["<p>a <progress></progress> b</p>", "<p>a <progress style='width: 50px; height: 5px'></progress> b</p>", "<p>a <meter></meter> b</p>", "<p>a <meter style='width: 100%'></meter></p>", "<label>x<input></label><output>12</output>"],
    "fonts of the page": [f"<style>@font-face {{ font-family: F{i}; src: local(Arial); {d} }} .f{i} {{ font: 20px F{i} }}</style><p class=f{i}>one two<br>three</p><p class=f{i} style='width: 9ch; height: 3ex'>x</p>" for i, d in enumerate(("", "size-adjust: 150%", "ascent-override: 50%", "descent-override: 80%", "line-gap-override: 50%", "size-adjust: 107%; ascent-override: 90%; descent-override: 22.43%; line-gap-override: 0%"))],
    "squeezed by a percentage": [f"<div style='width: min-content; border: 1px solid'>{t} style='{s}'>{e}</div><div style='width: 20px'><div style='float: left; border: 1px solid'>{t} style='{s}'>{e}</div></div>" for t, e in (("<img src=wide.png", ""), ("<svg width=50 height=20", "</svg>"), ("<iframe", "</iframe>"), ("<input", ""), ("<select", "<option>a longer choice</select>"), ("<textarea", "</textarea>"), ("<button", "a word</button>"), ("<input type=submit", ""), ("<input type=checkbox", "")) for s in ("width: 100%", "max-width: 100%")],
    "legends": [f"<fieldset style='{f}'><legend style='{l}'>Name</legend>x</fieldset>" for f, l in (("", "margin: 5px; padding: 10px"), ("border-width: 30px", "margin: 5px"), ("border-width: 20px", "margin-bottom: 10px"), ("", "margin-left: auto"), ("", "margin: 0 auto"), ("", "width: 100%"), ("", "float: left"), ("", "position: absolute"), ("", "display: inline"), ("direction: rtl", ""), ("", "text-align: center"), ("height: 100px; box-sizing: border-box", ""), ("height: 5px", ""), ("float: left", "margin: 0 30px"))],
    "isolated beside other words": [f"<div style='direction: rtl'><p style='display: list-item; list-style: {k} inside'>abc</div>" for k in ("disc", "decimal", "disclosure-open")] + ["<div dir=rtl><bdi>x</bdi>abc</div>", "<div dir=rtl>one <bdi>x</bdi> two <bdi>&#x5d0;</bdi>abc</div>", "<p>one <bdi>&#x5d0;</bdi> &#x5d0; <bdi>&#x5d0;</bdi>abc</p>"],
    "pictures as items": [f"<div style='display: flex; {c}'><img src=wide.png style='{i}'>{more}</div>" for c, more in (("width: 60px", ""), ("height: 30px; width: 40px", "<b>a word</b>"), ("flex-direction: column; height: 15px", ""), ("flex-direction: column; width: 30px", "<b>a word</b>"), ("align-items: center; width: 300px", "<p style='flex: 1'>some words that go on for a while and then break</p>")) for i in ("", "height: 40px", "width: 100%", "max-width: 100%", "max-width: 100%; height: auto", "flex: 1", "min-width: 0", "max-height: 10px", "min-height: 50px", "align-self: flex-start; border: 3px solid; padding: 2px", "height: 50%", "flex: none; width: 50%", "width: 200px", "width: 200px; height: 90px", "width: 200px; min-height: 60px; align-self: start", "width: 200px; aspect-ratio: 1")],
    "other boxes from outside as items": [f"<div style='display: flex; {c}'>{t} style='{s}'>{e}<i>x</i></div>" for t, e in (("<svg viewBox='0 0 2 1'", "</svg>"), ("<svg width=50 height=20", "</svg>"), ("<iframe", "</iframe>"), ("<video", "</video>"), ("<img alt='some words' src=none.png", "")) for c in ("width: 100px", "flex-direction: column; width: 100px; height: 50px") for s in ("", "width: 100%", "flex: 1", "height: 100%")],
    "floats and lists in items": [f"<div style='display: flex; {c}'>{a}{b}</div>" for c in ("", "width: 150px", "flex-direction: column", "flex-direction: column; height: 60px", "flex-wrap: wrap; width: 120px; align-items: baseline", "height: 100px; align-items: flex-end", "direction: rtl")
        for a, b in (("<div><i style='float: left; width: 30px; height: 50px'></i>words beside it that go on</div>", "<p>one two</p>"), ("<div><i style='float: right; width: 30px; height: 50px'></i></div>", "<ul><li>one<li>two three four</ul>"), ("<ol style='flex: 1'><li>one<li><p>two</p></ol>", "<ol start=9 style='list-style-position: inside'><li>one<li></ol>"),
                     ("<i style='float: left; clear: both; width: 30px; height: 50px'>x</i>", "loose words <b>and more</b>"), ("<details open><summary>more</summary>words</details>", "<fieldset><legend>Name</legend>x</fieldset>"), ("<li>an item</li>", "<li style='height: 100%'><i style='float: left; height: 50%; width: 20px'></i>x</li>"))],
    "controls as items": [f"<div style='display: flex; {c}'>{t} style='{s}'>{e}<b>word</b></div>" for t, e in (("<input", ""), ("<input type=checkbox", ""), ("<input type=range", ""), ("<select", "<option>a longer choice</select>"), ("<textarea", "</textarea>"), ("<button", "a word</button>"), ("<input type=submit", "")) for c in ("width: 100px", "align-items: baseline", "flex-direction: column; width: 100px", "height: 60px") for s in ("", "width: 100%", "flex: 1")],
    "flexboxes beside floats": [f"<i style='float: {side}; width: 60px; height: 30px'></i><div style='display: {d}; {s}'><p>one two three</p><p>four</p></div>after it" for side in ("left", "right") for d in ("flex", "inline-flex") for s in ("", "width: 100px", "width: 100%", "margin: 10px", "flex-wrap: wrap; width: min-content", "clear: both", "float: left", "flex-direction: column", "overflow: hidden; margin-left: 20px")],
    "a flexbox that holds its parts": ["<button style='display: flex; width: 200px; height: 60px'><b>a</b><i>b</i></button>", "<button style='display: inline-flex; align-items: center; gap: 5px'><b>a</b><i>b</i></button>x", "<fieldset style='display: flex; gap: 5px'><legend>Name</legend><p>one</p><p>two</p></fieldset>", "<fieldset style='display: flex; flex-direction: column; height: 100px'><legend>Name</legend><p style='flex: 1'>one</p></fieldset>",
        "<ul style='display: flex'><li>one<li>two</ul>", "<ul style='display: flex; list-style: none; padding: 0; gap: 10px'><li>one<li>two</ul>", "<li><div style='display: flex'><p>one</p><p>two</p></div></li>", "<li style='font-size: 10px'><div style='display: flex; align-items: center'><b style='font-size: 30px'>one</b>two</div></li>", "<div style='display: flex; align-items: last baseline'><div style='border: 2px solid'><p>x</p><div style='overflow: auto; height: 20px'></div></div>y</div>",
        "<style>.q::before { content: 'a'; flex: 1 } .q::after { content: 'b' }</style><div class=q style='display: flex; width: 100px'>x</div>", "<style>.k { counter-reset: n } .k p { counter-increment: n; flex: 1 } .k p::before { content: counter(n) '. '; font-size: 30px }</style><div class=k style='display: flex; width: 150px; height: 90px; align-items: stretch'><p>one two</p><p>three</p><p>four</p></div>", "<label style='display: flex; align-items: center'><input type=checkbox><span>a label</span></label>", "<summary style='display: flex'>a<b>b</b></summary>", "<details><summary style='display: flex'>a<b>b</b></summary></details>"],
}


def random_document(rng):
    pick = lambda *of: rng.choice(of)
    px = lambda low, high: f"{rng.randint(low, high)}px"

    def style(depth):
        out = []
        is_float = rng.random() < .3
        for name, chance, value in (("float", 1 if is_float else 0, lambda: pick("left", "right", "left", "inline-end")), ("width", .7 if is_float else .2, lambda: pick(px(10, 150), px(10, 300), "50%", "30%", "min-content", "auto")), ("height", .35, lambda: px(0, 90)), ("clear", .15, lambda: pick("left", "right", "both")),
            ("margin", .35, lambda: " ".join(pick(px(-15, 25), px(0, 25), "0") for _ in range(rng.randint(1, 4)))), ("padding", .15, lambda: px(0, 12)), ("border", .15, lambda: "1px solid"), ("display", .12, lambda: pick("flow-root", "inline-block", "list-item")), ("overflow", .08, lambda: "hidden"), ("text-align", .06, lambda: pick("right", "center")),
            ("direction", .05, lambda: "rtl"), ("position", .05, lambda: "relative; left: 5px"), ("max-width", .05, lambda: px(40, 200)), ("writing-mode", .02, lambda: pick("vertical-rl", "vertical-lr")), ("list-style-position", .04, lambda: "inside")):
            if rng.random() < chance:
                out.append(f"{name}: {value()}")
        return "; ".join(out)

    def inside(depth):
        out = []
        for _ in range(rng.randint(0, 4) if depth else 1):
            kind = rng.random()
            if kind < .3 or not depth:
                out.append(" ".join(pick('<i class=w></i>', '<i class="w wide"></i>', '<i class=w></i>') for _ in range(rng.randint(1, 8))))
            elif kind < .4:
                out.append(f"<ul>{''.join(f'<li style={chr(34)}{style(depth)}{chr(34)}>{inside(depth - 1)}</li>' for _ in range(rng.randint(1, 3)))}</ul>")
            elif kind < .45:
                out.append(pick("<br>", "<br clear=all>", "<br style='clear: left'>"))
            elif kind < .5:
                out.append(f"<span style='padding: 0 4px'>{inside(depth - 1)}</span>")
            else:
                out.append(f'<div style="{style(depth)}">{inside(depth - 1)}</div>')
        return "".join(out)
    return f"<!doctype html><style>.w {{ display: inline-block; width: 20px; height: 12px }} .wide {{ width: 55px }}</style><body style='width: {rng.randint(150, 600)}px'>{''.join(inside(3) for _ in range(3))}"


def pictures(folder):
    """Pictures of every kind, with and without a size of their own."""
    for name, size in (("wide.png", (120, 40)), ("photo.jpg", (90, 60)), ("small.gif", (16, 12)), ("photo.webp", (70, 50))):
        Image.new("RGB", size, "purple").save(folder / name)
    for name, attrs in (("both.svg", ' width="80" height="40"'), ("box.svg", ' viewBox="0 0 60 20"'), ("bare.svg", ""), ("wide.svg", ' width="90" viewBox="0 0 30 10"'), ("tall.svg", ' height="50"')):
        (folder / name).write_text(SVG.format(attrs))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--only", default="", help="article, rules, random, or the name of a rule")
    ap.add_argument("--cases", type=int, default=200, help="how many random documents")
    ap.add_argument("--keep", type=pathlib.Path, help="write the pages here and keep them")
    o = ap.parse_args()
    (HERE / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = o.keep.resolve() if o.keep else pathlib.Path(folder).resolve()
        folder.mkdir(parents=True, exist_ok=True)
        pictures(folder)
        if o.only in ("", "article"):
            (folder / "article.html").write_text(ARTICLE)
            for width in WIDTHS:
                text.compare(o, folder, {f"article at {width} pixels": "article.html"}, width)
        cases = {name: cases for name, cases in RULES.items() if o.only in ("", "rules", name)}
        files = {name: f"{name.replace(' ', '-')}.html" for name in cases}
        for name, parts in cases.items():
            (folder / files[name]).write_text("<!doctype html><meta charset=utf-8><style>section { border-top: 1px solid; display: flow-root }</style>" + "".join(f"<section>{p}</section>\n" for p in parts))
        if files:
            text.compare(o, folder, files)
        if o.only in ("", "random"):
            blocks.compare(o, folder, {f"flow {seed}": random_document(random.Random(f"flow {seed}")) for seed in range(o.cases)})
    count, wrong = text.COUNT + blocks.COUNT, text.WRONG + blocks.WRONG
    print("\n".join(f"{n:,} checks by {truth}" for truth, n in count.items()))
    print(f"{len(wrong)} wrong: {', '.join(wrong)}" if wrong else "the flow is Chromium's")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
