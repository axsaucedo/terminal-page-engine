"""Find the picture tests that two browsers draw alike.

  record.py list WPT                      print the candidates
  record.py shoot WPT OUT RUN             take the pictures of one run: chromium, firefox, chromium-swap, firefox-swap or chromium-block
  record.py judge WPT OUT                 after all five runs: compare the runs, print the counts and write OUT/set-e.txt

A candidate is a script-free test in 12 CSS folders whose every reference page is one sentence and one filled square.
"swap" exchanges red with green and black with blue in the styles of the page, so that a fixed picture is wrong. "block" makes every element a plain block, as an engine without layout modes would.
"""
import asyncio, collections, functools, hashlib, http.server, json, os, re, sys, threading, time

FOLDERS = "css-flexbox css-grid CSS2 css-sizing css-align css-position css-tables css-box css-text css-backgrounds css-display css-lists".split()
SQUARE = re.compile(r"(ref-filled-\w+-\d+px-square(-only)?|pass_if_square_96px_black)\.(html|xht)$")
SIZE = 800, 600
OTHER = {"green": "red", "red": "green", "black": "blue", "blue": "black"}
BLOCK = "*:not(head,head *,style,title){display:block!important;float:none!important;position:static!important}"
# Text differs between browsers, so its lines are left out of the comparison. Ahem is a font of plain squares and stays in.
TEXT = r"""async () => {
  await document.fonts.ready;
  const out = [], walk = document.createTreeWalker(document, NodeFilter.SHOW_TEXT), range = document.createRange();
  while (walk.nextNode()) {
    const n = walk.currentNode;
    if (!n.data.trim() || !n.parentElement || /^\W*ahem/i.test(getComputedStyle(n.parentElement).fontFamily)) continue;
    range.selectNodeContents(n);
    for (const r of range.getClientRects()) out.push([r.left, r.top, r.right, r.bottom]);
  }
  return out;
}"""


def candidates(wpt):
    out = {}
    for folder in FOLDERS:
        for where, _, files in os.walk(f"{wpt}/css/{folder}"):
            if re.search("/(support|reference|resources|tools)", where[len(wpt):]):
                continue
            for name in files:
                if not re.search(r"\.(html|xht|xhtml|htm)$", name) or re.search(r"-(ref|notref|manual)\.", name):
                    continue
                text = open(f"{where}/{name}", encoding="utf-8", errors="replace").read()
                refs = [re.search(r"""href=["']?([^"'> ]+)""", link)[1] for link in re.findall(r"<link\b[^>]*>", text) if re.search(r"""rel=["']?(mis)?match\b""", link)]
                if refs and "mismatch" not in text and not re.search(r"<script\b", text) and all(SQUARE.search(r) for r in refs):
                    where_to = lambda r: os.path.relpath(os.path.normpath(wpt + r if r[0] == "/" else f"{where}/{r}"), wpt)
                    out[os.path.relpath(f"{where}/{name}", wpt)] = [where_to(r) for r in refs]
    return dict(sorted(out.items()))


def swap(text, css):
    exchange = lambda s: re.sub(r"(?<![\w#./-])(green|red|black|blue)(?![\w./-])", lambda m: OTHER[m[1].lower()], s, flags=re.I)
    if css:
        return exchange(text)
    text = re.sub(r"(<style\b[^>]*>)(.*?)(</style)", lambda m: m[1] + exchange(m[2]) + m[3], text, flags=re.S | re.I)
    return re.sub(r"""(\s(?:style|bgcolor|color)\s*=\s*)("[^"]*"|'[^']*'|\w+)""", lambda m: m[1] + exchange(m[2]), text, flags=re.S | re.I)


def same_lines(text):
    """The normal line of Times is 18 pixels high in Chromium and 19 in Firefox, and that moves every square below a sentence."""
    place = re.search(r"<head\b[^>]*>", text, re.I) or re.search(r"<html\b[^>]*>", text, re.I) or re.search(r"<!doctype[^>]*>", text, re.I)
    at = place.end() if place else 0
    return text[:at] + "<style>html{line-height:20px}</style>" + text[at:]


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, ".xht": "application/xhtml+xml", ".xhtml": "application/xhtml+xml"}
    swapped = False

    def log_message(self, *args):
        pass

    def do_GET(self):
        path = self.translate_path(self.path)
        css = path.endswith(".css")
        if not path.endswith((".html", ".htm", ".xht", ".xhtml", ".css")) or not os.path.isfile(path):
            return super().do_GET()
        text = open(path, encoding="utf-8", errors="surrogateescape", newline="").read()
        if self.swapped:
            text = swap(text, css)
        body = (text if css else same_lines(text)).encode("utf-8", "surrogateescape")
        self.send_response(200)
        self.send_header("Content-Type", self.guess_type(path))
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


class Server(http.server.ThreadingHTTPServer):
    request_queue_size = 128


async def shoot(wpt, out, run):
    from playwright.async_api import async_playwright
    engine, _, variant = run.partition("-")
    tests = candidates(wpt)
    pages = sorted({*tests, *(r for refs in tests.values() for r in refs)})
    os.makedirs(f"{out}/{run}", exist_ok=True)
    server = Server(("127.0.0.1", 0), functools.partial(type("H", (Handler,), {"swapped": variant == "swap"}), directory=wpt))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    text, queue, start = {}, pages[::-1], time.time()
    async with async_playwright() as p:
        browser = await getattr(p, engine).launch()

        async def worker():
            tab = await browser.new_page(viewport={"width": SIZE[0], "height": SIZE[1]})
            while queue:
                page = queue.pop()
                for attempt in range(2):  # a timeout on a busy machine is asked once more
                    try:
                        await tab.goto(f"http://127.0.0.1:{server.server_port}/{page}", timeout=60000)
                        if variant == "block":
                            await tab.add_style_tag(content=BLOCK)
                        text[page] = await tab.evaluate(TEXT)
                        await tab.screenshot(path=f"{out}/{run}/{key(page)}.png")
                        break
                    except Exception as error:
                        print("again" if attempt == 0 else "no picture", page, str(error).splitlines()[0][:100])
        await asyncio.gather(worker(), worker())
        await browser.close()
    json.dump(text, open(f"{out}/{run}.json", "w"))
    print(run, len(text), "pages in", round(time.time() - start), "seconds")


def key(page):
    return hashlib.sha256(page.encode()).hexdigest()[:12]


def differing(a, b, masks, threshold=0, solid=False):
    """How many pixels outside the masks differ by more than the threshold in any channel. Solid: only 3 by 3 blocks of them."""
    from PIL import ImageChops, ImageDraw, ImageFilter
    diff = functools.reduce(ImageChops.lighter, ImageChops.difference(a, b).split())
    draw = ImageDraw.Draw(diff)
    for x0, y0, x1, y1 in masks:
        # Two pixels more, because slanted letters and their soft edges reach out of the line box.
        if x1 > -2 and y1 > -2 and x0 < SIZE[0] + 2 and y0 < SIZE[1] + 2:
            draw.rectangle([int(x0) - 2, int(y0) - 2, int(x1) + 2, int(y1) + 2], fill=0)
    if solid:
        diff = diff.filter(ImageFilter.MinFilter(3))
    return sum(diff.histogram()[threshold + 1:])


def judge(wpt, out):
    from PIL import Image
    tests = candidates(wpt)
    runs = [r for r in "chromium firefox chromium-swap firefox-swap chromium-block".split() if os.path.exists(f"{out}/{r}.json")]
    text = {r: json.load(open(f"{out}/{r}.json")) for r in runs}
    load = lambda run, page: Image.open(f"{out}/{run}/{key(page)}.png").convert("RGB")
    white = Image.new("RGB", SIZE, "white")
    rows = {}
    for page, refs in tests.items():
        if not all(page in text[r] for r in runs):
            continue
        c, f = load("chromium", page), load("firefox", page)
        masks = text["chromium"][page] + text["firefox"][page]
        row = {"all": differing(c, f, []), "both": differing(c, f, masks), "both32": differing(c, f, masks, 32),
               "ref_c": min(differing(c, load("chromium", r), masks + text["chromium"][r]) for r in refs),
               "ref_f": min(differing(f, load("firefox", r), masks + text["firefox"][r]) for r in refs),
               # Letters of Ahem have soft edges, one pixel wide, that the square of the reference page lacks. That is no failure.
               "wrong": min(differing(c, load("chromium", r), masks + text["chromium"][r], solid=True) for r in refs),
               "blank": differing(c, white, masks), "shape": hashlib.sha256(c.tobytes()).hexdigest()[:8]}
        if "chromium-swap" in runs:
            a, b = load("chromium-swap", page), load("firefox-swap", page)
            m = text["chromium-swap"][page] + text["firefox-swap"][page]
            row |= {"swap_both": differing(a, b, m), "swap_moved": differing(a, c, masks + m), "swap_blank": differing(a, white, m)}
        if "chromium-block" in runs:
            row["block"] = differing(load("chromium-block", page), c, masks + text["chromium-block"][page])
        rows[page] = row
    json.dump(rows, open(f"{out}/rows.json", "w"), indent=0)
    fit = [p for p, r in rows.items() if r["both"] == 0 and r["wrong"] == 0 and r["blank"] > 0 and r["swap_both"] == 0 and r["swap_blank"] > 0]
    with open(f"{out}/set-e.txt", "w") as f:
        f.write("".join(p + "\n" for p in fit))
    square = load("chromium", "css/reference/ref-filled-green-100px-square.xht")
    square_text = text["chromium"]["css/reference/ref-filled-green-100px-square.xht"]
    always = [p for p in fit if differing(load("chromium", p), square, text["chromium"][p] + text["firefox"][p] + square_text) == 0]
    say = lambda what, n: print(f"{n:5} {what}")
    count = lambda test, pages=rows: sum(bool(test(rows[p])) for p in pages)
    say("candidates", len(tests))
    say("browsers agree on every pixel, text included", count(lambda r: r["all"] == 0))
    say("browsers agree on every pixel outside text", count(lambda r: r["both"] == 0))
    say("  and both equal the reference page", count(lambda r: r["both"] == r["ref_c"] == r["ref_f"] == 0))
    say("equal the reference page in Chromium", count(lambda r: r["ref_c"] == 0))
    say("equal the reference page in Firefox", count(lambda r: r["ref_f"] == 0))
    say("browsers agree, but both show the wrong picture", count(lambda r: r["both"] == 0 and r["wrong"] > 0))
    say("a blank page would pass", count(lambda r: r["blank"] == 0))
    say("fit: agree in both colourings, equal the reference page but for soft edges, and a blank page fails", len(fit))
    say("  always drawing the 100 pixel green square passes", len(always))
    say("  the same, if the swapped colours must be right too", count(lambda r: r["swap_moved"] == 0, always))
    say("  making every element a plain block passes", count(lambda r: r["block"] == 0, fit))
    say("  the swap changes the picture", count(lambda r: r["swap_moved"] > 0, fit))
    say("  XHTML pages", sum(p.endswith((".xht", ".xhtml")) for p in fit))
    for folder, n in sorted(collections.Counter(p.split("/")[1] for p in fit).items()):
        say("  " + folder, n)


if __name__ == "__main__":
    do, wpt = sys.argv[1], sys.argv[2]
    if do == "list":
        for page, refs in candidates(wpt).items():
            print(page, *refs)
    elif do == "shoot":
        asyncio.run(shoot(wpt, sys.argv[3], sys.argv[4]))
    else:
        judge(wpt, sys.argv[3])
