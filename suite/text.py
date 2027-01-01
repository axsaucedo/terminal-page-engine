"""Text and lines, against Chromium 159 run live, scripts off. That is the source of truth of every check here.

  text.py [--pages DIR] [--engine PROGRAM] [--only WORD] [--cases N] [--keep DIR]

article  a real page with headings, links, bold words, code and long addresses, at three widths
rules    short paragraphs for one rule each, many to a page
random   random paragraphs with a fixed seed
plain    the command text prints innerText, with the words that it adds by our rule, with every space and empty line, for a page of all rules and for the real pages

Each compares the box of every element, and the place and size of every word on every line, which Chromium gives through Range.getClientRects.
Our program answers the request of pages.py with "words": true, and each element then has a list of [left, top, width, height, word].
"""
import argparse, asyncio, collections, pathlib, random, re, subprocess, sys, tempfile

from engine import DATA, DEFAULT, HERE, Program, ended, in_browser, serve
from look import numbered
from opening import WORDS

WRONG, COUNT = [], collections.Counter()
ARTICLE, WIDTHS = "lua-manual", (400, 700, 1000)
# ADR-003 and the text spike: a line of Latin text is at most a quarter of a pixel off. Heights are exact.
ACROSS, DOWN = 0.3, 0.05
READ = r"""() => { const range = document.createRange(); return [...document.querySelectorAll('*')].map(e => {
  const r = e.getBoundingClientRect(), words = [];
  if (e.getClientRects().length) for (const n of e.childNodes) if (n.nodeType == 3) for (const m of n.data.matchAll(/\S+/g)) {
    range.setStart(n, m.index); range.setEnd(n, m.index + m[0].length);
    for (const b of range.getClientRects()) if (b.width) words.push([b.x + scrollX, b.y + scrollY, b.width, b.height, m[0]]); }
  return {tag: e.localName, drawn: e.getClientRects().length > 0, box: [r.x + scrollX, r.y + scrollY, r.width, r.height], words}; }); }"""

LATIN = "The quick brown fox jumps over the lazy dog, and then it sleeps (for a while) near the river-bank."
P = lambda style, text=LATIN: f'<p style="{style}">{text}</p>'
IN = lambda style, text="brown fox jumps over": P("width: 200px", f'The quick <span style="{style}">{text}</span> the lazy dog, and then it sleeps.')
BOX = lambda style, inside="": f'<i style="display: inline-block; width: 30px; height: 40px; {style}">{inside}</i>'
SPACES = "  one  two <b> three </b> four\n  five \t six\n\n seven  "

RULES = {
    "fonts": [P(f"font: {size}px {f}") for f in ("Times", "Helvetica", "Courier", "Arial", "Georgia", "Verdana", "Menlo", "system-ui", "serif", "sans-serif", "monospace", "'Helvetica Neue'") for size in (13, 16, 21.5)],
    "system font at whole sizes": [P(f"font: {size}px system-ui") for size in (13, 16, 20)],
    "weights and slants": [P(f"font: {s} {w} 16px {f}") for f in ("Times", "Helvetica", "'Helvetica Neue'", "Menlo", "system-ui", "Avenir") for w in (300, 400, 500, 600, 700, 900) for s in ("normal", "italic")],
    "other fonts": [P(f"width: 220px; font: 16px {f}", t) for f in ("Times", "Helvetica", "system-ui", "Menlo") for t in ("Hello 中文字 and arrows → ← done", "smile 😀 and 👍🏽 thumbs", "Привет мир, как дела", "שלום עולם", "한국어 텍스트", "x² ½ ∑ √2 ≤ 3")],
    "line height": [P(f"line-height: {h}; width: 200px; font-family: {f}") for h in ("normal", "1", "1.5", "22.4px", "0.5", "0", "150%") for f in ("Times", "Helvetica", "Menlo")]
        + [IN(f"line-height: {h}; font-size: {s}") for h in ("1", "3", "40px", "normal") for s in ("10px", "16px", "30px")],
    "vertical align": [IN(f"vertical-align: {v}; font-size: {s}") for v in ("sub", "super", "text-top", "text-bottom", "middle", "top", "bottom", "5px", "-20%") for s in ("16px", "10px", "28px")]
        + [P("width: 200px", f"The {BOX('vertical-align: ' + v)} quick {BOX('height: 9px; vertical-align: ' + v)} brown fox") for v in ("baseline", "sub", "super", "text-top", "text-bottom", "middle", "top", "bottom", "7px", "50%")],
    "inline boxes": [IN(s) for s in ("padding: 5px", "border: 3px solid", "margin: 0 10px", "padding: 0 20px; border-left: 2px solid", "margin: 0 -8px", "padding: 0 10%", "font-size: 24px; padding: 3px 7px")]
        + [P("width: 200px", t) for t in ("a <span></span> b", "<span></span>", "<span style='padding: 4px'></span>", "<b><i>The quick brown</i> fox jumps</b> over the lazy", "<span style='border: 1px solid'>one<br>two</span>", "<b></b>text<b></b>")],
    "atomic boxes": [P("width: 200px", t) for t in (f"The quick {BOX('')} brown fox {BOX('', 'x')} jumps {BOX('overflow: hidden', 'x')} over.", BOX("") * 9, (BOX("") + " ") * 9, f"a{BOX('margin: 5px')}b, {BOX('')}.", f"word {BOX('height: auto; width: auto', 'two words<br>three')} word",
        f"({BOX('')})", "<i style='display: inline-block; width: 50%'>half of it all</i> <i style='display: inline-block'>shrinks to fit the text that is here</i>", BOX("height: auto", "") + "x")],
    "white space": [P(f"white-space: {w}; width: 90px", SPACES) for w in ("normal", "nowrap", "pre", "pre-wrap", "pre-line", "break-spaces")] + [P(f"white-space: {w}; width: 60px; text-align: {a}", "one two    three   \n four") for w in ("pre-wrap", "pre", "normal") for a in ("right", "center")],
    "white space across boxes": [P("width: 90px", t) for t in ("a <b> b </b> c", " <b> a</b>", "a<b> </b>b", "a <br> b", "a <b style='white-space: pre'>  b  </b> c", "a\u200b \nb", "日本\n語 the", "one <i style='white-space: nowrap'>two three four five</i> six", "<i style='white-space: nowrap'>two three four </i>five six seven")],
    "tabs": [P(f"white-space: pre; tab-size: {t}; font-family: {f}", "a\tb\tcc\n\tone\t\ttwo\n1234567\t8\n12345678\t9") for t in ("8", "4", "30px", "0") for f in ("Courier", "Times")],
    "where a line may end": [P("width: 0", t) for t in ("one-two-three --all -1 a-1", "http://example.com/a/b?c=d&amp;e=f#g", "a/b\\c|d (e) [f] {g}h", "10,000.50 $5 5% 1/2 +1", "well—known a–b wait…what", "“quoted” ‘words’ don’t", "日本語の「文」です。よ、ッー", "한국어 단어", "é-é è(é) «ù» é!é", "a\u00a0b\u2060c\u200bd\u2010e", "👍🏽👍🇩🇪🇫🇷👨‍👩‍👧", "foo.bar_baz::qux&lt;T&gt;(x)")],
    "breaking words": [P(f"width: 70px; {s}", "Incomprehensibilities of 日本語テキスト aaa-bbbbbbbbbbbb") for s in ("overflow-wrap: anywhere", "overflow-wrap: break-word", "word-break: break-all", "word-break: keep-all", "word-break: break-word", "line-break: anywhere", "line-break: strict", "line-break: loose")]
        + [f"<div style='width: {w}; {s}'>Incomprehensibilities of it</div>" for w in ("min-content", "max-content") for s in ("overflow-wrap: anywhere", "overflow-wrap: break-word", "word-break: break-all", "")],
    "soft hyphens, wbr and br": [P(f"width: {w}px; {s}", t) for w in (45, 80, 130) for s in ("", "hyphens: none") for t in ("extra\u00adordi\u00adnary words", "extra<wbr>ordi<wbr>nary words", "one<br>two<br><br>three<br>")],
    "letter and word spacing": [P(f"width: 220px; {s}") for s in ("letter-spacing: 2px", "letter-spacing: -0.5px", "word-spacing: 10px", "word-spacing: -2px; letter-spacing: .1em")] + [IN("letter-spacing: 3px", "office fi")],
    "transforms": [P(f"text-transform: {t}", "the quick-brown fox's ßtraße (hello) 'world' ünder a<b>bc</b> 3rd") for t in ("uppercase", "lowercase", "capitalize")] + [P(f"font-variant-caps: {c}", "Small Caps 123") for c in ("small-caps", "all-small-caps")],
    "alignment": [P(f"width: 230px; text-align: {a}; direction: {d}") for a in ("left", "right", "center", "justify", "start", "end") for d in ("ltr", "rtl")] + [P(f"width: 230px; text-align: justify; text-align-last: {a}") for a in ("center", "justify", "right")]
        + [P("width: 40px; text-align: center", "Incomprehensible")],
    "a Hebrew word, and lines from the right without signs": [P("width: 220px", "שלום")] + [P(f"width: 230px; text-align: {a}; direction: rtl", LATIN.translate(str.maketrans("", "", ",().-"))) for a in ("left", "justify", "start", "end")],
    "indents": [P(f"width: 200px; text-indent: {i}") for i in ("30px", "-10px", "10%", "20px hanging", "20px each-line")] + [P("width: 200px; text-indent: 30px; text-align: center"), P("width: max-content; text-indent: 30px", "short")],
    "balance and clamp": [P(f"width: {w}px; text-wrap: balance") for w in (200, 333, 480)] + [P(f"width: 200px; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: {n}; overflow: hidden") for n in (1, 2, 9)],
    "blocks in inline boxes": [P("width: 200px", "")] + [f"<div style='width: 200px'>{t}</div>" for t in ("The <b>quick <div>brown fox</div> jumps</b> over", "<b><div>only</div></b>", "a <span style='padding: 5px; border: 1px solid'>b<div>c</div>d</span> e")],
    "vertical": [f"<div style='writing-mode: {m}; height: 150px; text-orientation: {o}'>The quick brown fox 日本語 and <b style='font-size: 24px'>dog</b> {BOX('')}</div>" for m in ("vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr") for o in ("mixed", "sideways", "upright")],
    "left-to-right words in an rtl block": [P(f"width: {w}px; direction: rtl{s}", t) for w in (130, 230, 600) for s in ("", "; text-align: left", "; text-align: center") for t in ("The quick <b>brown fox</b> jumps over <i>the <u>lazy</u> dog</i> and sleeps", f"one <b>two</b> {BOX('margin: 0 5px')} three {BOX('width: 12px')} four five", "a <span style='padding: 0 9px 0 3px; border-left: 2px solid; margin-right: 6px'>padded and long</span> word<br>and <b>more</b>")]
        + [f"<div style='writing-mode: {m}; height: 150px; direction: rtl'>The quick <b>brown fox</b> jumps {BOX('')} over <i>the dog</i></div>" for m in ("vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr")],
    "nested vertical align": [P("width: 200px", f"The <span style='vertical-align: {a}; font-size: 20px'>quick <b style='vertical-align: {b}; font-size: {s}'>brown</b> fox {BOX('height: 9px; vertical-align: ' + b)}</span> jumps") for a in ("super", "sub", "10px", "top", "bottom", "middle") for b in ("top", "bottom", "super", "middle", "text-top") for s in ("12px", "30px")]
        + [P("", "x<sup>a<sup>b<sup>c</sup></sup><sub>d</sub></sup> y")],
    "inline boxes over several lines": [P(f"width: 150px; {d}", f'The quick <span style="{s}">brown fox jumps over the lazy dog and</span> then') for d in ("", "direction: rtl") for s in ("padding: 2px 10px; border: 3px solid; box-decoration-break: clone", "margin: 0 9px; padding: 0 4px; -webkit-box-decoration-break: clone", "position: relative; left: 7px; top: 3px", "padding: 0 10px 0 4px; border-left: 3px solid; border-right: 1px solid")]
        + [f"<div style='writing-mode: {m}; height: 120px; {d}'>The quick <span style='border: 2px solid; border-top-width: 7px; padding: 3px 1px 5px 2px; {s}'>brown fox jumps over</span> it</div>" for m in ("vertical-rl", "vertical-lr", "sideways-lr") for d in ("", "direction: rtl") for s in ("", "box-decoration-break: clone", "position: relative; left: 4px; top: 6px")],
    "justified lines from the right": [P(f"width: 230px; text-align: justify; direction: rtl; {s}", t) for s in ("", "text-align-last: justify", "text-indent: 20px") for t in ("The quick <b>brown fox</b> jumps over the lazy dog and then it sleeps near the river", "one <i>two three four five six seven eight nine</i> ten eleven twelve")],
    "sizes in ch and ic": [f"<div style='font: {s} {f}; width: {w}; border-left: 1ch solid'>The quick brown fox</div>" for s in ("16px", "13px", "bold 21px") for f in ("Times", "Menlo", "Helvetica", "system-ui") for w in ("20ch", "6ic", "calc(3ch + 2ic)")],
    "faces that are made": [P(f"font: {s} 16px {f}", "The quick brown fox jumps") for f in ("Papyrus", "'Apple Chancery'", "Monaco", "Geneva", "'Hiragino Sans'", "Symbol") for s in ("normal", "bold", "italic", "italic bold")],
    "arrows and signs beside words from the right": [P(f"width: 260px; font: 16px {f}; direction: {d}", t) for f in ("Times", "system-ui") for d in ("ltr", "rtl") for t in ("Hello → world ← and ↔ done ✓", "a ⇒ b ≠ c • d ★ e")],
    "old pages": ["<!-- quirks -->" + t for t in ("<div><span style='font-size: 10px'>small</span></div>", f"<div>{BOX('height: 5px')}</div>", "<div style='line-height: 30px'><span style='line-height: 10px'>x</span></div>")],
}

# ADR-003 leaves the words of select and svg out on both sides.
EVERYTHING = """<!doctype html><meta charset=utf-8><body><div>one<p>two</p>three<br>four <b>x </b> y<table><caption>cap</caption><tr><td>1<td>2<tr><td> <td>3<p>4</table>
<span style="visibility: hidden">hid<b style="visibility: visible">seen</b></span> z<div style="display: flex"><i>f</i> <i>g</i></div><div style="display: inline-block">ib<p>q</p></div>w
<details>loose<summary>s</summary>in</details><details open><summary>s</summary>in</details><ul><li>l<li>m</ul><button>btn<div>u</div></button><textarea>ta</textarea><input value=v><video>vv</video>
<pre>\np1\n\n  p2\t|\n</pre><p></p>end<div style="float: left">fl</div>more<div style="position: absolute">abs</div>tail<table><tr><td>last</table>
<table><thead><tr><th>h1<th>h2<tbody><tr><td>b1<td>b2<tfoot><tr><td>f</table><ruby>base<rt>rt</rt></ruby><h1>H</h1><hr>e<div style="content-visibility: hidden">cv</div><div style="display: contents">dc<p>k</p></div>
<label style="text-transform: uppercase">lab</label><div style="opacity: 0">clear</div><div hidden>no</div><p>a<!-- -->   b&nbsp;c <svg><text>no</text></svg><select><option>no</select> d</p><style>p::before { content: "no" }</style></div>"""


def check(name, is_right, seen):
    COUNT["Chromium run live"] += 1
    name = numbered(name)
    if not is_right:
        WRONG.append(name)
        print(f"wrong: {name}\n  " + "\n  ".join(seen[:6])[:1500])


def differences(right, ours):
    if not right or not isinstance(ours, list) or [b.get("tag") for b in ours] != [b["tag"] for b in right]:
        return ["other elements than Chromium, or no answer"]
    out = []
    near = lambda a, b: all(abs(x - y) <= s for x, y, s in zip(a, b, (ACROSS, DOWN, ACROSS, DOWN)))
    text = lambda values: str([round(v, 3) for v in values[:4]])
    for i, (r, o) in enumerate(zip(right, ours)):
        box = [o[k] for k in ("rectX", "rectY", "rectWidth", "rectHeight")]
        if r["drawn"] and not near(r["box"], box):
            out.append(f"element {i} <{r['tag']}>: Chromium {text(r['box'])}, ours {text(box)}")
        words = [w for w in o["words"] if w[2]]
        if len(words) != len(r["words"]):
            out.append(f"element {i} <{r['tag']}>: Chromium has {len(r['words'])} pieces of words, ours {len(words)}")
        off = next(((a, b) for a, b in zip(r["words"], words) if not near(a, b)), None)
        if off:
            out.append(f"element {i} <{r['tag']}> {off[0][4]!r}: Chromium {text(off[0])}, ours {text(off[1])} {off[1][4]!r}")
    return out


def page(paragraphs):
    head = "" if any("quirks" in p for p in paragraphs) else "<!doctype html>"
    return f"{head}<meta charset=utf-8><style>body {{ margin: 8px }} p {{ margin: 0 0 5px }}</style>" + "".join(f"<section>{p}</section>\n" for p in paragraphs)


def random_paragraph(rng):
    pick = lambda *of: rng.choice(of)
    words = "a I of the and with. (some) words, text-wrap long http://example.com/path?x=1 extraordinarily fi Ty. WAVE 12,345.6 — “so” don't x=y;日本語 é 50% [1] end...".split(" ")

    def style():
        out = []
        for name, chance, value in (("font-size", .3, lambda: pick("12px", "20px", "0.8em", "1.7em")), ("font-family", .15, lambda: pick("Helvetica", "Courier", "Georgia", "system-ui")), ("font-weight", .2, lambda: "bold"), ("font-style", .1, lambda: "italic"),
            ("vertical-align", .15, lambda: pick("sub", "super", "middle", "top", "bottom", "text-top", "3px")), ("line-height", .15, lambda: pick("1", "1.6", "30px", "normal")), ("padding", .15, lambda: pick("2px 5px", "0 1em")), ("border", .1, lambda: "1px solid"),
            ("margin", .1, lambda: pick("0 4px", "0 -3px")), ("white-space", .1, lambda: pick("nowrap", "pre-wrap", "pre")), ("letter-spacing", .06, lambda: pick("1px", "-.3px")), ("word-spacing", .05, lambda: "4px"), ("text-transform", .05, lambda: pick("uppercase", "capitalize"))):
            if rng.random() < chance:
                out.append(f"{name}: {value()}")
        return "; ".join(out)

    def inside(depth):
        out = []
        for _ in range(rng.randint(1, 5)):
            kind = rng.random()
            if kind < .6 or not depth:
                out.append(pick("", " ", " ") + pick(" ", " ", "  ", "\n").join(pick(*words) for _ in range(rng.randint(1, 9))) + pick("", " "))
            elif kind < .87:
                out.append(f'<span style="{style()}">{inside(depth - 1)}</span>')
            elif kind < .93:
                out.append(pick("<br>", "<wbr>", "<span></span>"))
            else:
                out.append(f'<i style="display: inline-block; {style()}">{inside(0)}</i>')
        return "".join(out)
    whole = [f"width: {rng.randint(40, 500)}px", style()]
    for name, chance, value in (("text-align", .3, lambda: pick("right", "center", "justify")), ("text-indent", .15, lambda: pick("20px", "-9px", "5%")), ("overflow-wrap", .15, lambda: pick("anywhere", "break-word")), ("word-break", .08, lambda: pick("break-all", "keep-all"))):
        if rng.random() < chance:
            whole.append(f"{name}: {value()}")
    return f'<div style="{"; ".join(s for s in whole if s)}">{inside(2)}</div>'


def compare(o, folder, names, width=1000):
    """Asks both sides about the pages, given as {name: file}."""
    base = serve(folder)

    async def visit(tab, name):
        answer = await tab.goto(base + name)
        return await tab.evaluate(READ) if answer.ok else None
    right, program = asyncio.run(in_browser("chromium", names.values(), visit, size=(width, 800), scripts=False))[0], Program(o.engine, folder)
    for name, file in names.items():
        off = differences(right[file], program.ask({"kind": "boxes", "page": file, "width": width, "height": 800, "words": True}, 60))
        check(name, not off, [f"{len(off)} differences", *off])
    program.stop()


def plain(o, folder, names):
    base = serve(folder)

    async def visit(tab, name):
        await tab.goto(base + name)
        return await tab.evaluate(WORDS)
    right = asyncio.run(in_browser("chromium", names.values(), visit, size=(1000, 800), scripts=False))[0]
    for name, file in names.items():
        done = subprocess.run([o.engine, "text", folder / file], capture_output=True, text=True)
        ended(f"text of {name}", done.returncode, said=done.stderr)
        ours = done.stdout.split("\n")
        # Our program ends the last line, and leaves out what could drive the terminal.
        want = re.sub(r"[\x00-\x08\x0b-\x1f\x7f-\x9f]", "", right[file]).rstrip("\n").split("\n")
        while len(ours) > 1 and not ours[-1]:
            ours.pop()
        off = [f"line {i + 1}: Chromium {a!r}, ours {b!r}" for i, (a, b) in enumerate(zip(want, ours)) if a != b]
        check(name, want == ours, [f"{len(want)} lines, ours {len(ours)}", *off])


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pages", type=pathlib.Path, default=DATA / "pages")
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--only", default="", help="article, rules, random, plain, or the name of a rule")
    ap.add_argument("--cases", type=int, default=300, help="how many random paragraphs, ten to a page")
    ap.add_argument("--keep", type=pathlib.Path, help="write the pages here and keep them")
    o = ap.parse_args()
    (HERE / "tmp").mkdir(exist_ok=True)
    if o.only in ("", "article"):
        for width in WIDTHS:
            compare(o, o.pages, {f"{ARTICLE} at {width} pixels": f"{ARTICLE}/index.html"}, width)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = o.keep.resolve() if o.keep else pathlib.Path(folder).resolve()
        folder.mkdir(parents=True, exist_ok=True)
        pages = {}
        if o.only in ("", "rules", *RULES):
            pages |= {name: page(paragraphs) for name, paragraphs in RULES.items() if o.only in ("", "rules", name)}
        if o.only in ("", "random"):
            pages |= {f"random {seed}": page([random_paragraph(random.Random(f"{seed} {i}")) for i in range(10)]) for seed in range(o.cases // 10)}
        files = {name: f"{name.replace(' ', '-').replace(',', '')}.html" for name in pages}
        for name, text in pages.items():
            (folder / files[name]).write_text(text)
        if files:
            compare(o, folder, files)
        if o.only in ("", "plain"):
            (folder / "everything.html").write_text(EVERYTHING)
            plain(o, folder, {"plain text": "everything.html"})
            plain(o, o.pages, {f"plain text of {p}": f"{p}/index.html" for p in (HERE / "suite/pages.txt").read_text().split()})
    print("\n".join(f"{n:,} checks by {truth}" for truth, n in COUNT.items()))
    print(f"{len(WRONG)} wrong" if WRONG else "text is Chromium's")
    return bool(WRONG)


if __name__ == "__main__":
    sys.exit(main())
