"""Judge what an engine paints: the picture tests of set-e.txt, against Chromium when the check runs.

  pictures.py [--engine ENGINE] [--data DIR] [--css CSS] [--keep DIR]

Each page is painted twice, as it is and with red and green, black and blue exchanged, so a fixed picture is wrong. It passes if no pixel outside
the lines of text differs from Chromium's in either. setup.py writes both forms of every page, with one line height, because browsers disagree
about the normal one. Both engines read the same files.
ENGINE is chromium, firefox or our program: {"kind": "paint", "page": "css/x/y.html", "width": 800, "height": 600, "file": "/full/path"}. The program
writes the top left 800 by 600 pixels to that file as raw RGBA, 4 bytes a pixel, row by row, and answers with any JSON that has no "error".
"""
import argparse, asyncio, collections, functools, io, json, os, re, tempfile

import look
from engine import BROWSERS, DATA, DEFAULT, HERE, Program, in_browser, serve
from layout import resources

SIZE = 800, 600
TIMEOUT = 30
NEAR = 200  # pixels
COLOURINGS = "plain", "exchanged"
OTHER = {"green": "red", "red": "green", "black": "blue", "blue": "black"}
# Letters differ between engines, so the lines of text are left out. Ahem is a font of plain squares and stays in.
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


# --- preparing ---

def exchange(text):
    return re.sub(r"(?<![\w#./-])(green|red|black|blue)(?![\w./-])", lambda m: OTHER[m[1].lower()], text, flags=re.I)


def swap(path, text):
    if path.endswith(".css"):
        return exchange(text)
    text = re.sub(r"(<style\b[^>]*>)(.*?)(</style)", lambda m: m[1] + exchange(m[2]) + m[3], text, flags=re.S | re.I)
    return re.sub(r"""(\s(?:style|bgcolor|color)\s*=\s*)("[^"]*"|'[^']*'|\w+)""", lambda m: m[1] + exchange(m[2]), text, flags=re.S | re.I)


def same_lines(path, text):
    """The normal line of Times is 18 pixels high in Chromium and 19 in Firefox, and that moves every square below a sentence."""
    if path.endswith(".css"):
        return text
    # The page must not name the picture it should look like.
    text = re.sub(r"""<link\b(?:"[^"]*"|'[^']*'|[^'">])*>""", lambda m: "" if re.search(r"\brel\s*=\s*[\"']?(match|help|author|reviewer)\b", m[0], re.I) else m[0], text, flags=re.I)
    place = re.search(r"<head\b[^>]*>", text, re.I) or re.search(r"<html\b[^>]*>", text, re.I) or re.search(r"<!doctype[^>]*>", text, re.I)
    at = place.end() if place else 0
    return text[:at] + "<style>html{line-height:20px}</style>" + text[at:]


def prepare(wpt, listed, out):
    pages = open(listed).read().split()
    for colouring in COLOURINGS:
        change = lambda path, text: same_lines(path, swap(path, text) if colouring == "exchanged" else text)
        for page in pages:
            # Bytes outside UTF-8 survive as they are.
            text = change(page, open(os.path.join(wpt, page), encoding="utf-8", errors="surrogateescape", newline="").read())
            target = os.path.join(out, colouring, page)
            os.makedirs(os.path.dirname(target), exist_ok=True)
            open(target, "w", encoding="utf-8", errors="surrogateescape", newline="").write(text)
            resources(wpt, page, text, os.path.join(out, colouring), change)
    json.dump(pages, open(os.path.join(out, "pages.json"), "w"))
    print(len(pages), "picture tests")


# --- judging ---

def differing(a, b, masks):
    """How many pixels outside the lines of text differ at all."""
    from PIL import ImageChops, ImageDraw
    diff = functools.reduce(ImageChops.lighter, ImageChops.difference(a, b).split())
    draw = ImageDraw.Draw(diff)
    for x0, y0, x1, y1 in masks:
        # Two pixels more, because slanted letters and their soft edges reach out of the line box.
        if x1 > -2 and y1 > -2 and x0 < SIZE[0] + 2 and y0 < SIZE[1] + 2:
            draw.rectangle([int(x0) - 2, int(y0) - 2, int(x1) + 2, int(y1) + 2], fill=0)
    return sum(diff.histogram()[1:])


async def shoot(browser, folder, pages, css=""):
    base = serve(folder)

    async def visit(tab, page):
        await tab.goto(base + page)
        text = await tab.evaluate(TEXT)
        return text, await tab.screenshot()
    return (await in_browser(browser, pages, visit, css))[0]


def read(shot):
    from PIL import Image
    return Image.open(io.BytesIO(shot[1])).convert("RGB") if shot else None


def save(folder, page, colouring, right, ours):
    os.makedirs(folder, exist_ok=True)
    name = os.path.join(folder, page.replace("/", "_") + "." + colouring)
    right.save(name + ".chromium.png")
    ours.save(name + ".ours.png")


async def run(engine, data, css="", keep=None):
    from PIL import Image
    pages = json.load(open(os.path.join(data, "pages.json")))
    good = collections.Counter()
    os.makedirs(HERE / "tmp", exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        for colouring in COLOURINGS:
            root, file = os.path.join(data, colouring), os.path.join(folder, "page.rgba")
            program = None if engine in BROWSERS else Program(engine, root, folder)
            if program and program.missing:
                break
            truth, pictures, near = await shoot("chromium", root, pages), {}, []
            theirs = {} if program else await shoot(engine, root, pages, css)
            for page in pages:
                if program:
                    open(file, "wb").close()  # so that an old picture is never judged
                    done = program.ask({"kind": "paint", "page": page, "width": SIZE[0], "height": SIZE[1], "file": file}, TIMEOUT)
                    raw = open(file, "rb").read() if done is not None else b""
                    picture = Image.frombytes("RGBA", SIZE, raw).convert("RGB") if len(raw) == SIZE[0] * SIZE[1] * 4 else None
                else:
                    picture = read(theirs[page])
                if not picture or not truth[page]:
                    continue
                pixels = differing(read(truth[page]), picture, truth[page][0])
                good[page] += pixels == 0
                if 0 < pixels <= NEAR:
                    near.append(page)
                    pictures[page] = picture
                elif pixels and keep:
                    save(keep, page, colouring, read(truth[page]), picture)
            # Chromium itself draws the soft edges of Ahem in two ways in a few tests, about once in ten runs. So a near miss is looked at once more.
            again = await shoot("chromium", root, near) if near else {}
            theirs = {} if program or not near else await shoot(engine, root, near, css)
            for page in near:
                picture = pictures[page] if program else read(theirs[page])
                if again[page] and picture and differing(read(again[page]), picture, again[page][0]) == 0:
                    good[page] += 1
                elif keep:
                    save(keep, page, colouring, read(truth[page]), pictures[page])
            if program:
                program.stop()
    return {page: good[page] == len(COLOURINGS) for page in pages}


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--data", default=DATA / "pictures")
    ap.add_argument("--css", default="", help="extra style for a browser engine, to break pages on purpose")
    ap.add_argument("--keep", help="write both pictures of every page that differs into this folder")
    o = ap.parse_args()
    results = asyncio.run(run(o.engine, o.data, o.css, o.keep))
    folders = collections.Counter(p.split("/")[1] for p in results)
    right = collections.Counter(p.split("/")[1] for p, v in results.items() if v)
    print(look.table("pictures", [(f, f"{right[f]} / {n}") for f, n in sorted(folders.items())] + [("total", f"{sum(results.values())} / {len(results)}")]))
