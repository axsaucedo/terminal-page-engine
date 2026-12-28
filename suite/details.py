"""Are the small things that no document has much of drawn as in Chromium? Lines under text, dashes, dots, shades of borders, bullets, letters
made bold or slanted, what is turned, and shadows of any size.

  details.py [--engine ENGINE] [PAGE...]   ENGINE is our program or firefox. PAGE is a name such as dashes.html

Source of truth: Chromium, run live on the pages in suite/details, judged by the rule of looks.py.
Known to differ and not on the pages: text-underline-position: under stands 1 to 3 points lower, text in Apple Chancery stands a point to
the side, collapsed borders with groove or ridge meet in another way, and a blur of a thousand million points, for which Chromium draws nothing. A line under text that runs down goes to its far side in Chromium, kanji
that stand in such a line are about a point lower, and the blurred shadow of skewed text is a little less slanted.
A wrong page leaves theirs, ours and the difference side by side in tmp/looks.
"""
import argparse, asyncio, sys

import look, looks
from engine import BROWSERS, DEFAULT, HERE

FOLDER = HERE / "suite/details"
PAGES = sorted(p.name for p in FOLDER.glob("*.html"))


def main(engine, pages):
    looks.FOLDER = FOLDER
    truth, _ = asyncio.run(looks.shoot("chromium", FOLDER, dict.fromkeys(pages)))
    heights = {page: picture.height // looks.SCALE for page, picture in truth.items() if picture}
    ours = asyncio.run(looks.shoot(engine, FOLDER, heights))[0] if engine in BROWSERS else looks.painted(engine, heights)
    rows, notes = [], []
    for page in pages:
        if not truth[page] or not ours.get(page):
            most, why = looks.SPOT + 1, "no picture"
        else:
            most, at, marks = looks.judge(truth[page], ours[page])
            why = f"{most} of {looks.SPOT}"
            if most > looks.SPOT:
                why += f", worst at {at[0]}, {at[1]}"
                looks.keep(page, truth[page], ours[page], marks, engine)
        rows.append((page, why))
        notes += [page] * (most > looks.SPOT)
    print(look.table("strays in the worst square", rows))
    print("\n".join([look.ink("wrong  ", look.ERROR) + note for note in notes] or [look.ink("right  ", look.DONE) + "every page looks right"]))
    return bool(notes)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("pages", nargs="*", default=PAGES)
    ap.add_argument("--engine", default=DEFAULT)
    o = ap.parse_args()
    sys.exit(main(o.engine, o.pages))
