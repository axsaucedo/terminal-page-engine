"""Compare Core Text with Chromium and Firefox: widths, line heights and line breaks.

Usage: python measure.py PROBE AHEM.ttf OUTDIR
PROBE is the small Core Text program; it reads requests on stdin (build it from probe.rs beside this file).
"""
import base64, collections, json, pathlib, subprocess, sys
from playwright.sync_api import sync_playwright

probe, ahem, out = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3])
out.mkdir(parents=True, exist_ok=True)
# CSS name, name for the probe
FONTS = [("Ahem", ahem)] + [(n, n) for n in (
    "Times", "Times New Roman", "Helvetica", "Helvetica Neue", "Arial", "Courier", "Courier New", "Menlo", "Monaco",
    "Georgia", "Verdana", "Palatino", "Hoefler Text", "Avenir")] + [("system-ui", "system"), ("-apple-system", "system")]
KEYWORDS = ("system-ui", "-apple-system")
SIZES = [10, 12, 13, 13.3333, 14, 16, 17.6, 18, 20, 24, 32, 48]
TEXTS = {"word": "Hamburgefonstiv", "spaces": "the quick brown fox jumps", "kern": "AVATAR To Ty We. LTA", "liga": "office fluffy find", "code": "if (a != b) { x -> y; }",
         "digits": "0123456789", "fallback": "x 漢字 → ✓ Ж y", "emoji": "a 😀 b"}
PARAS = [
    "The engine reads a page from a file and works out where every box goes. It starts at the top, places each block below the one before it, and fills lines with words until the next word does not fit. Nothing here is new, but every step has rules that took years to write down, and a small mistake at the start moves everything after it.",
    "Most people never think about how a paragraph is broken into lines. They notice only when it goes wrong: a word hangs over the edge, a gap opens in the middle, or two browsers show the same page with a different number of lines. A tenth of a pixel is enough to push one word down, and then the whole page grows by one line.",
    "When you open a file, the system returns a small number called a file descriptor. You pass this number to read, write and close. If the call fails, it returns an error and sets a code. You should always check for this, because a full disk, a missing directory or a wrong permission can happen at any time, even in a program that worked yesterday.",
    "To Andrew's surprise, \"AVA\" and \"WAVE\" were set 1.5 points tighter than Tom's first proof; the office staff found 27 differences (fifteen in Table 4), yet nobody could say why. Yes, Type 1 fonts were offered. Two waffles, five coffees and 1,250 flyers later, they gave up."]
WIDTHS = [237, 420, 655]

JS_MEASURE = """() => [...document.querySelectorAll('div')].map(d => {
  const s = d.querySelector('span'), i = d.querySelector('i'), b = s.getBoundingClientRect(), p = d.getBoundingClientRect(), base = i.getBoundingClientRect().bottom;
  return {width: b.width, line: p.height, ascent: base - b.top, descent: b.bottom - base, base: base - p.top}})"""
JS_LINES = """() => [...document.querySelectorAll('p')].map(p => {
  const t = p.firstChild, r = document.createRange(), lines = []; let top = null, from = 0;
  for (const m of t.data.matchAll(/[^ ]+/g)) {
    r.setStart(t, m.index); r.setEnd(t, m.index + 1); const y = r.getBoundingClientRect().top;
    if (top !== null && Math.abs(y - top) > 3) { lines.push(t.data.slice(from, m.index).trim()); from = m.index }
    top = y }
  lines.push(t.data.slice(from).trim()); return lines})"""


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;")


def css_font(size, name):
    return "font:%spx %s" % (size, name if name in KEYWORDS else "'%s'" % name)


def ask(lines):
    r = subprocess.run([probe], input="\n".join("\t".join(map(str, l)) for l in lines), capture_output=True, text=True, check=True)
    return [json.loads(l) for l in r.stdout.splitlines()]


face = "@font-face{font-family:Ahem;src:url(data:font/ttf;base64,%s)}" % base64.b64encode(open(ahem, "rb").read()).decode()
cases = [(css, name, size, k) for css, name in FONTS for size in SIZES for k in TEXTS]
head = "<!doctype html><meta charset=utf-8><style>%s body{margin:0;width:4000px} i{display:inline-block}</style>" % face
page1 = head + "".join('<div style="%s"><span>%s</span><i></i></div>' % (css_font(z, c), esc(TEXTS[k])) for c, _, z, k in cases)
paras = [(css, name, size, w, p) for css, name in FONTS[1:] for size in (14, 16, 17.6) for w in WIDTHS for p in PARAS]
page2 = head + "".join('<p style="%s;width:%dpx">%s</p>' % (css_font(z, c), w, esc(p)) for c, _, z, w, p in paras)

ours = ask([("m", n, z, TEXTS[k]) for _, n, z, k in cases])
breaks = {"core text": ask([("w", n, z, w, p) for _, n, z, w, p in paras])}
seen = {}
with sync_playwright() as pw:
    for kind in ("chromium", "firefox"):
        b = getattr(pw, kind).launch()
        page = b.new_page(viewport={"width": 1000, "height": 800})
        page.set_content(page1)
        page.evaluate("document.fonts.ready.then(() => 0)")
        seen[kind] = page.evaluate(JS_MEASURE)
        page.set_content(page2)
        breaks[kind] = page.evaluate(JS_LINES)
        b.close()
json.dump([dict(css=c, size=z, text=k, core=o, chromium=a, firefox=f) for (c, _, z, k), o, a, f in zip(cases, ours, seen["chromium"], seen["firefox"])],
          open(out / "widths.json", "w"), indent=0)
json.dump([dict(css=c, size=z, width=w, text=p, **{k: v[i] for k, v in breaks.items()}) for i, (c, _, z, w, p) in enumerate(paras)],
          open(out / "breaks.json", "w"), indent=0)

print("largest width difference from Core Text in pixels, over all sizes, and at which size")
for kind in seen:
    for css, _ in FONTS:
        row = []
        for k in TEXTS:
            d = [(abs(s["width"] - o["width"]), z) for (c, _, z, t), o, s in zip(cases, ours, seen[kind]) if c == css and t == k]
            row.append("%s %.2f@%s" % (k, *max(d)))
        print(kind, css, "|", "  ".join(row))
print("\nline height, ascent, descent for 'word': font size | core text ascent descent leading | chromium line: ascent descent | firefox")
for (c, _, z, k), o, a, f in zip(cases, ours, seen["chromium"], seen["firefox"]):
    if k == "word":
        print(c, z, "| %.2f %.2f %.2f" % (o["ascent"], o["descent"], o["leading"]), *("| %.2f: %.2f %.2f" % (s["line"], s["ascent"], s["descent"]) for s in (a, f)))
print("\nparagraphs broken the same, of", len(PARAS) * 9, "a font")
for css, _ in FONTS[1:]:
    n = collections.Counter()
    for i, (c, *_) in enumerate(paras):
        if c == css:
            n["core text = chromium"] += breaks["core text"][i] == breaks["chromium"][i]
            n["core text = firefox"] += breaks["core text"][i] == breaks["firefox"][i]
            n["chromium = firefox"] += breaks["chromium"][i] == breaks["firefox"][i]
    print(css, dict(n))
