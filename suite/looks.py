"""Do our own pages look right? Compares what an engine paints with the stored pictures of Chromium in suite/looks.

  looks.py [--engine ENGINE] [PAGE...]   ENGINE is our program (needs no browser), chromium or firefox. PAGE is a name such as table.html
  looks.py --prove                       check the check: Chromium's picture taken again passes, and each page changed on purpose fails
  looks.py --make                        take the stored pictures again with Chromium. looks/made-with.txt says with which

The rule: each pixel must lie, in red, green and blue, between the darkest and the lightest value within NEAR pixels of its place in the other
picture, give or take SOFT, and this is asked both ways. A page is wrong if any square of 25 by 25 pixels has more than SPOT pixels that do not.

Firefox passes only table.html, with 0. Where its letters stand in the same place they give nearly nothing, so the rule is strict about places and
not about how letters are drawn. It fails by lines that stand more than a point elsewhere, and by its own dashes and greys of old table borders.

Source of truth: Chromium's pictures of the same pages, recorded, 900 CSS pixels wide, 2 pixels a point, the whole page.
A wrong page leaves theirs, ours and the difference side by side in tmp/looks.
"""
import argparse, asyncio, functools, io, os, pathlib, platform, shutil, sys, tempfile

from PIL import Image, ImageChops, ImageDraw, ImageFilter

import look
from engine import BROWSERS, DEFAULT, HERE, Program, in_browser, serve

FOLDER, KEEP = HERE / "suite/looks", HERE / "tmp/looks"
PAGES = sorted(p.name for p in FOLDER.glob("*.html"))
WIDTH, SCALE, TIMEOUT = 900, 2, 60
NEAR, SOFT, SPOT = 2, 6, 40  # the faintest change that must fail gives 49, and a pale ground such as #f6f8fa is 9 from white
# What must fail: a name, the page, the text in it and what stands there instead.
CHANGES = [
    ("a table line is missing", "table.html", "<td>writer</td>", '<td style="border-top-style: hidden">writer</td>'),
    ("a word is changed", "article.html", "takes as many words", "takes as heavy words"),
    ("a link has no underline", "article.html", '<a href="lists.html">', '<a href="lists.html" style="text-decoration: none">'),
    ("a bullet is missing", "lists.html", "<li>A hot oven", '<li style="list-style: none">A hot oven'),
    ("a colour of a link is a little different", "lists.html", "a { color: #0969d9 }", "a { color: #2b7fe0 }"),
    ("a colour of a border is a little different", "ledger.html", "border: 3px solid #0969d9", "border: 3px solid #2b7fe0"),
    ("a picture stands 3 points to the right", "pictures.html", 'class="framed"', 'class="framed" style="position: relative; left: 3px"'),
    ("a picture stands 3 points lower", "pictures.html", 'class="round"', 'class="round" style="position: relative; top: 3px"'),
    ("a heading is 2 points smaller", "review.html", "h2 { margin: 0 0 8px; font-size: 20px }", "h2 { margin: 0 0 8px; font-size: 18px; line-height: 32px }"),
    ("a picture is left out", "pictures.html", 'class="beside"', 'class="beside" style="visibility: hidden"'),
    ("a picture in a background is left out", "pictures.html", "url(img/tile.png)", ""),
    ("a pale ground is missing", "review.html", "pre { background: var(--soft);", "pre {"),
]


def stored(page):
    return FOLDER / page.replace(".html", ".chromium.png")


def truth(page):
    return Image.open(stored(page)).convert("RGB")


def strays(a, b):
    """White where a pixel of a is nowhere near in b."""
    low, high = b.filter(ImageFilter.MinFilter(2 * NEAR + 1)), b.filter(ImageFilter.MaxFilter(2 * NEAR + 1))
    out = ImageChops.lighter(ImageChops.subtract(low, a), ImageChops.subtract(a, high))
    return functools.reduce(ImageChops.lighter, out.split()).point(lambda v: 255 if v > SOFT else 0)


def judge(right, ours):
    """The strays in the worst square, the middle of that square in points, and the picture of all strays."""
    marks = ImageChops.lighter(strays(right, ours), strays(ours, right))
    dense = marks.filter(ImageFilter.BoxBlur(12))
    most = dense.getextrema()[1]
    x, y, *_ = dense.point(lambda v: 255 if v == most else 0).getbbox()
    return round(most / 255 * 625), (x // SCALE, y // SCALE), marks


async def shoot(browser, folder, heights):
    """Pictures of the pages in a window as high as given, or of the whole page where that is None."""
    base = serve(folder)

    async def visit(tab, page):
        await tab.set_viewport_size({"width": WIDTH, "height": heights[page] or 600})
        await tab.goto(base + page)
        return await tab.screenshot(full_page=heights[page] is None)
    shots, version = await in_browser(browser, heights, visit, size=(WIDTH, 600), scale=SCALE)
    return {page: Image.open(io.BytesIO(shot)).convert("RGB") if shot else None for page, shot in shots.items()}, version


def painted(engine, heights):
    """The same pictures from our program. It gets a copy of the pages without the stored pictures, so it cannot read the answers."""
    (HERE / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        root, out = pathlib.Path(folder, "pages"), pathlib.Path(folder, "out")
        shutil.copytree(FOLDER, root, ignore=shutil.ignore_patterns("*.chromium.png"))
        out.mkdir()
        program, pictures = Program(engine, root, out), {}
        for page, height in heights.items():
            file, size = out / (page + ".rgba"), (WIDTH * SCALE, height * SCALE)
            done = program.ask({"kind": "paint", "page": page, "width": WIDTH, "height": height, "scale": SCALE, "file": str(file)}, TIMEOUT)
            raw = file.read_bytes() if done is not None and file.exists() else b""
            pictures[page] = Image.frombytes("RGBA", size, raw).convert("RGB") if len(raw) == size[0] * size[1] * 4 else None
        program.stop()
    return pictures


def keep(page, right, ours, marks, engine):
    """Theirs, ours, and theirs in the dark with the strays in red, side by side."""
    KEEP.mkdir(parents=True, exist_ok=True)
    dark = Image.blend(right, Image.new("RGB", right.size, (20, 8, 30)), 0.8)
    dark.paste(look.ERROR, mask=marks.filter(ImageFilter.MaxFilter(5)))
    w, h, top = *right.size, 60
    sheet = Image.new("RGB", (3 * w + 80, h + top + 20), (20, 8, 30))
    draw = ImageDraw.Draw(sheet)
    for n, (name, picture) in enumerate((("Chromium", right), (engine if engine in BROWSERS else "ours", ours), ("what differs", dark))):
        x = 20 + n * (w + 20)
        draw.text((x, 12), name, fill=look.STOPS[n], font_size=32)
        sheet.paste(picture, (x, top))
        draw.rounded_rectangle([x - 4, top - 4, x + w + 3, top + h + 3], 8, outline=look.STOPS[n], width=3)
    sheet.save(KEEP / page.replace(".html", ".png"))
    return KEEP / page.replace(".html", ".png")


def compare(engine, pages):
    heights = {page: truth(page).height // SCALE for page in pages}
    pictures = asyncio.run(shoot(engine, FOLDER, heights))[0] if engine in BROWSERS else painted(engine, heights)
    rows, notes = [], []
    for page in pages:
        kept = KEEP / page.replace(".html", ".png")
        kept.unlink(missing_ok=True)  # an old one would tell of a mistake that is mended
        if not pictures.get(page):
            rows.append((page, "no picture"))
            notes.append(f"{page}: no picture")
            continue
        most, (x, y), marks = judge(truth(page), pictures[page])
        rows.append((page, f"{most} of {SPOT}"))
        if most > SPOT:
            notes.append(f"{page}: worst at {x}, {y} points, see {keep(page, truth(page), pictures[page], marks, engine)}")
    print(look.table("strays in the worst square", rows))
    print("\n".join([look.ink("wrong  ", look.ERROR) + note for note in notes] or [look.ink("right  ", look.DONE) + "every page looks right"]))
    return bool(notes)


def make():
    pictures, version = asyncio.run(shoot("chromium", FOLDER, dict.fromkeys(PAGES)))
    if None in pictures.values():
        sys.exit("a page gave no picture, so nothing is stored")
    for page, picture in pictures.items():
        picture.save(stored(page), optimize=True)
    (FOLDER / "made-with.txt").write_text(f"Chromium {version} on macOS {platform.mac_ver()[0]}, {WIDTH} CSS pixels wide, {SCALE} pixels a point, by suite/looks.py --make\n")
    print(look.table("stored", [(page, f"{p.width} x {p.height}") for page, p in sorted(pictures.items())]))


def prove():
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        root = pathlib.Path(folder, "pages")
        shutil.copytree(FOLDER, root)
        heights = {page: truth(page).height // SCALE for page in PAGES}
        cases = [("the same page again: " + page, page, page, False) for page in PAGES]
        for n, (name, page, old, new) in enumerate(CHANGES):
            text = (root / page).read_text()
            if text.count(old) < 1:
                sys.exit(f"{page} has no {old!r} to change")
            changed = f"{n}-{page}"
            (root / changed).write_text(text.replace(old, new, 1))
            heights[changed] = heights[page]
            cases.append((name, page, changed, True))
        pictures, _ = asyncio.run(shoot("chromium", root, heights))
    rows, wrong = [], []
    for name, page, shown, must_fail in cases:
        most = judge(truth(page), pictures[shown])[0] if pictures[shown] else None
        rows.append((name, "no picture" if most is None else str(most)))
        if most is None or (most > SPOT) != must_fail:
            wrong.append(name)
    print(look.table(f"strays in the worst square, wrong above {SPOT}", rows))
    print("\n".join([look.ink("wrong  ", look.ERROR) + name for name in wrong] or [look.ink("right  ", look.DONE) + "the rule passes what it must and fails what it must"]))
    return bool(wrong)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("pages", nargs="*", default=PAGES)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--make", action="store_true")
    ap.add_argument("--prove", action="store_true")
    o = ap.parse_args()
    sys.exit(make() if o.make else prove() if o.prove else compare(o.engine, o.pages))
