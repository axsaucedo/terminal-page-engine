"""The questions that measure.py does not answer: generic names, fallback, rounding, styles, break places.

Usage: python probe.py PROBE OUTDIR   (after measure.py, which writes OUTDIR/widths.json)
"""
import collections, hashlib, json, math, pathlib, subprocess, sys
from playwright.sync_api import sync_playwright

probe, out = sys.argv[1], pathlib.Path(sys.argv[2])
rows = json.load(open(out / "widths.json"))


def ask(lines):
    r = subprocess.run([probe], input="\n".join("\t".join(map(str, l)) for l in lines), capture_output=True, text=True, check=True)
    return [json.loads(l) for l in r.stdout.splitlines()]


def half_up(x):
    return math.floor(x + 0.5)


# Rules found by looking at the numbers, then tested on every row.
def chromium(r):
    a, d, lead = half_up(r["core"]["ascent"]), half_up(r["core"]["descent"]), r["core"]["leading"]
    if r["css"] in ("Times", "Helvetica", "Courier"):
        a += half_up((a + d) * 0.15)
    return a, d, half_up(a + d + lead)


def firefox(r):
    a, d, lead = (r["core"][k] for k in ("ascent", "descent", "leading"))
    a, d = math.ceil(a - 0.001), math.ceil(d - 0.001)
    return a, d, a + d + lead if a + d + lead > r["size"] + 0.001 else r["size"] * 1.2


for kind, rule in (("chromium", chromium), ("firefox", firefox)):
    plain = [r for r in rows if r["text"] == "word" and r["css"] != "-apple-system"]
    bad = [(r["css"], r["size"], rule(r), [round(r[kind][k], 2) for k in ("ascent", "descent", "line")]) for r in plain
           if max(abs(x - r[kind][k]) for x, k in zip(rule(r), ("ascent", "descent", "line"))) > 0.05]
    print(kind, "line height rule holds on", len(plain) - len(bad), "of", len(plain), bad[:12])
print("baseline from the top of the line, Chromium and Firefox, fonts with leading:")
for r in rows:
    if r["text"] == "word" and r["css"] in ("Times New Roman", "Monaco") and r["size"] in (10, 12, 14, 16, 18, 24, 48):
        print(" ", r["css"], r["size"], "leading %.2f" % r["core"]["leading"], *("%s ascent %g line %.2f baseline %.2f" % (k, r[k]["ascent"], r[k]["line"], r[k]["base"]) for k in ("chromium", "firefox")))
print("system-ui width of 'spaces' by size: core text, chromium, firefox")
for r in rows:
    if r["css"] == "system-ui" and r["text"] == "spaces":
        print(" ", r["size"], *("%.2f" % r[k]["width"] for k in ("core", "chromium", "firefox")))

GENERIC = ["serif", "sans-serif", "monospace", "system-ui", "-apple-system", "BlinkMacSystemFont", "ui-monospace", "ui-serif", "ui-sans-serif", "ui-rounded", "cursive", "fantasy", "math", "emoji",
           "NoSuchFont", "'Segoe UI'", "Roboto", "Consolas", "'Liberation Mono'", "'SF Mono'", "SFMono-Regular", "Monospace", "Helvetica", "Arial", "'Nimbus Roman'", "'Lucida Grande'", "Lucida", "'DejaVu Sans Mono'"]
KNOWN = ["Times", "Times New Roman", "Helvetica", "Arial", "Courier", "Courier New", "Menlo", "Monaco", "system-ui", "Lucida Grande", "Apple Chancery", "Papyrus", "Snell Roundhand", "STIX Two Math"]
CHARS = "漢→✓Ж☃∀𝒳אعक한ไ😀─★✗•…–€\xa0\N{NON-BREAKING HYPHEN}\N{ZERO WIDTH SPACE}\xad"
STYLES = ["font-weight:bold", "font-style:italic", "font-weight:bold;font-style:italic", "font-weight:600", "font-weight:500", "font-weight:300"]
SPACES = "well-known word-for-word and/or a/b/c http://example.org/some/long/path?x=1&y=2 foo_bar(baz) one\N{EM DASH}two 'quoted' (paren) semi;colon 1,000.50 50% C++ end"
doc = "<!doctype html><meta charset=utf-8><style>div{display:inline-block;white-space:pre;font-size:20px}</style>"


def boxes(page, css_list, text):
    """One element for each style; its width and picture."""
    page.set_content(doc + "".join('<div style="line-height:40px;%s">%s</div><br>' % (c, text) for c in css_list))  # whole pixels, so equal fonts give equal pictures
    r = []
    for el in page.query_selector_all("div"):
        b = el.bounding_box()
        r.append((round(b["width"], 2), hashlib.sha256(el.screenshot()).hexdigest()[:10]))
    return r


# Is adding up word widths enough, or must the whole line be shaped?
breaks = [r for r in json.load(open(out / "breaks.json")) if r["css"] != "-apple-system"]
name = {"system-ui": "system"}
need = sorted({(name.get(r["css"], r["css"]), r["size"], w) for r in breaks for w in r["text"].split() + [" "]})
wide = dict(zip(need, (o["width"] for o in ask([("m", *n) for n in need]))))
same = collections.Counter()
for r in breaks:
    lines, room = [[]], 0
    for w in r["text"].split():
        own, gap = (wide[name.get(r["css"], r["css"]), r["size"], t] for t in (w, " "))
        if lines[-1] and room + gap + own > r["width"]:
            lines.append([]); room = 0
        room += own + (gap if lines[-1] else 0)
        lines[-1].append(w)
    lines = [" ".join(l) for l in lines]
    for k in ("chromium", "firefox"):
        same[k] += lines == r[k]
print("paragraphs broken the same when word widths are added up, of", len(breaks), dict(same))
BOLD = [("Times", "Times-Bold", "bold"), ("Times", "Times-Italic", "normal;font-style:italic"), ("Helvetica", "Helvetica-Bold", "bold"), ("Helvetica", "Helvetica-Oblique", "normal;font-style:italic"),
        ("Courier", "Courier-Bold", "bold"), ("Arial", "Arial-BoldMT", "bold"), ("Menlo", "Menlo-Bold", "bold"), ("Georgia", "Georgia-Bold", "bold"), ("Verdana", "Verdana-Bold", "bold")]

with sync_playwright() as pw:
    for kind in ("chromium", "firefox"):
        b = getattr(pw, kind).launch()
        page = b.new_page(viewport={"width": 1400, "height": 900})
        print("\n==", kind)
        text = "Hamburgefonstiv 0123 iIl"
        known = dict(zip((x[1] for x in boxes(page, ["font-family:%s" % (k if k == "system-ui" else "'%s'" % k) for k in KNOWN], text)), KNOWN))
        got = boxes(page, ["font-family:" + g for g in GENERIC], text)
        print("same picture as:", {g: known.get(x[1], x) for g, x in zip(GENERIC, got)})
        page.set_content(doc + "<div style='font-family:monospace;font-size:medium'>x</div><div style='font-family:monospace,monospace;font-size:medium'>x</div><pre>x</pre><pre style='font-size:14px'>x</pre>")
        print("computed size of monospace, monospace+monospace, pre, pre 14px:", page.evaluate("[...document.querySelectorAll('div,pre')].map(e=>getComputedStyle(e).fontSize)"))
        if kind == "chromium":
            cdp = page.context.new_cdp_session(page)
            cdp.send("DOM.enable"); cdp.send("CSS.enable")

            def used(htmls):
                page.set_content(doc + "".join(htmls))
                root = cdp.send("DOM.getDocument")["root"]["nodeId"]
                ids = cdp.send("DOM.querySelectorAll", {"nodeId": root, "selector": "div"})["nodeIds"]
                return [[f["postScriptName"] for f in cdp.send("CSS.getPlatformFontsForNode", {"nodeId": i})["fonts"]] for i in ids]
            print("fonts by name:", dict(zip(GENERIC, used('<div style="font-family:%s">Hamburg</div>' % g for g in GENERIC))))
            for f in ("Times", "Menlo", "Courier"):
                theirs = used('<div style="font-family:%s">%s</div>' % (f, c) for c in CHARS)
                mine = [[r[0] for r in o["runs"]] for o in ask([("m", f, 20, c) for c in CHARS])]
                print("fallback from", f, "(character, chromium, core text) where different:", [("U+%04X" % ord(c), t, m) for c, t, m in zip(CHARS, theirs, mine) if t != m], "same:", sum(t == m for t, m in zip(theirs, mine)), "of", len(CHARS))
            for f in ("Times", "Helvetica", "Menlo", "system-ui"):
                print("styles", f, dict(zip(STYLES, used('<div style="font-family:%s;%s">Hamburg</div>' % (f, s) for s in STYLES))))
        page.set_content(doc + "".join('<div style="font-family:%s;font-weight:%s">The quick brown AVATAR</div><br>' % (f, s) for f, _, s in BOLD))
        got = page.evaluate("[...document.querySelectorAll('div')].map(e=>[e.getBoundingClientRect().width,e.getBoundingClientRect().height])")
        print("bold and italic at 20px (width browser, core text; line browser, rule):")
        for (f, n, _), g, o in zip(BOLD, got, ask([("m", n, 20, "The quick brown AVATAR") for _, n, _ in BOLD])):
            print("  %s %.2f %.2f; %.2f %.2f" % (n, g[0], o["width"], g[1], (chromium if kind == "chromium" else firefox)({"css": f, "size": 20, "core": o})[2]))
        page.set_content(doc + "".join("<div style='font-family:Times'>x%s</div><br>" % c for c in "a漢→😀Ж"))
        print("line height at Times 20 with a, CJK, arrow, emoji, Cyrillic:", page.evaluate("[...document.querySelectorAll('div')].map(e=>e.getBoundingClientRect().height)"))
        sizes = [13.3333, 13.337, 15.008, 17.123, 11.1]
        page.set_content(doc + "".join("<div style='font:%spx Arial'>%s</div><br>" % (z, "the quick brown fox " * 5) for z in sizes))
        w = page.evaluate("[...document.querySelectorAll('div')].map(e=>e.getBoundingClientRect().width)")
        core = [o["width"] for o in ask([("m", "Arial", z, "the quick brown fox " * 5) for z in sizes])]
        print("odd sizes, width browser / core text:", [(z, round(x, 3), round(y, 3), "acts like size %.4f" % (z * x / y)) for z, x, y in zip(sizes, w, core)])
        sp = ["", "font-kerning:none", "font-variant-ligatures:none", "letter-spacing:1px", "word-spacing:3px", "text-rendering:optimizeLegibility", "text-rendering:geometricPrecision"]
        print("Times 20 'office AVATAR fi':", dict(zip(sp, [x[0] for x in boxes(page, ["font-family:Times;" + s for s in sp], "office AVATAR fi")])))
        page.set_content(doc + "<p style='width:1px;font:16px Arial'>%s</p>" % SPACES.replace("&", "&amp;"))
        print("break places at width 1px:", page.evaluate("""() => { const t = document.querySelector('p').firstChild, r = document.createRange(), o = []; let y = null, cur = '';
            for (let i = 0; i < t.length; i++) { r.setStart(t, i); r.setEnd(t, i + 1); const q = r.getClientRects(); const top = q.length ? q[q.length - 1].top : y;
              if (t.data[i] !== ' ' && y !== null && Math.abs(top - y) > 3) { o.push(cur); cur = '' } if (t.data[i] !== ' ') y = top; cur += t.data[i] } o.push(cur); return o.join('|') }"""))
        b.close()
