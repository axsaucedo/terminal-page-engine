"""Open one page in Chromium and in our engine and name the boxes that differ, worst first.

  compare.py PAGE [--engine ENGINE] [--all]     PAGE is a file or an address
  compare.py check                              break boxes of real pages on purpose and see that each one is named; our own rule

An address is saved once, in tmp/saved, and both engines get the same bytes. Delete its folder there to fetch it again.
Boxes are measured against their neighbours, as in pages.py, so one box that is too tall is one line here. Scripts are off, the window is 1000 by 800.
"""
import argparse, asyncio, hashlib, os, random, re, shutil, sys

import fetch, look, pages
from engine import BROWSERS, DATA, DEFAULT, HERE, Program

ROWS = 25


def selectors(boxes):
    """A name for each element that also works as a selector: from the nearest id down."""
    children, names = {}, []
    for i, b in enumerate(boxes):
        nth = children[b["parent"]] = children.get(b["parent"], 0) + 1
        classes = "".join("." + c for c in b["class"].split()[:2] if re.fullmatch(r"[A-Za-z_][\w-]*", c))
        if re.fullmatch(r"[A-Za-z_][\w-]*", b["id"]):
            names.append(f"{b['tag']}#{b['id']}")
        elif b["tag"] in ("html", "head", "body"):
            names.append(b["tag"])
        else:
            names.append(f"{names[b['parent']]} > {b['tag']}{classes}:nth-child({nth})")
    return names


def differing(right, ours):
    """Every element with a wrong box or a wrong number of lines, worst first: its number and what is wrong."""
    wrong, count = pages.differences(right, ours)
    lines, _ = pages.line_counts(right, ours)
    size = lambda off: float("inf") if "box" in off else max(map(abs, off.values()), default=0)
    out = []
    for i in sorted({*wrong, *lines}, key=lambda i: (-size(wrong.get(i, {})), i)):
        said = [v if k == "box" else f"{k} {v:+.0f}" for k, v in wrong.get(i, {}).items()]
        if i in lines and "box" not in wrong.get(i, {}):
            said.append(f"lines {ours[i].get('lines')} not {right[i]['lines']}")
        out.append((i, "  ".join(said)))
    return out, len(wrong), count


def locate(page):
    """The folder and the name of the file that both engines open."""
    if re.match(r"https?://", page):
        name = re.sub(r"\W+", "-", page.split("://")[1])[:60].strip("-") + "-" + hashlib.sha256(page.encode()).hexdigest()[:8]
        folder = HERE / "tmp/saved" / name
        if not (folder / "index.html").exists():
            fetch.save(page, folder)
        return str(folder), "index.html"
    path = os.path.abspath(page)
    if not os.path.isfile(path):
        raise OSError(f"no such file: {page}")
    return os.path.split(path)


def compare(page, engine, everything):
    folder, name = locate(page)
    right = asyncio.run(pages.look("chromium", folder, [name]))[name, ""]
    if engine in BROWSERS:
        ours = (asyncio.run(pages.look(engine, folder, [name]))[name, ""] or {}).get("boxes")
    else:
        if Program(engine, folder).missing:
            sys.exit(f"there is no engine yet: {engine}. Try --engine firefox")
        ours = pages.listed(engine, folder, [name])[name]
    if not right:
        sys.exit("Chromium did not open the page")
    right = right["boxes"]
    if not pages.usable(ours, [b["tag"] for b in right]):
        sys.exit("the engine gave no boxes, or other elements than Chromium")
    found, wrong, count = differing(right, ours)
    names, shown = selectors(right), found if everything else found[:ROWS]
    room = shutil.get_terminal_size().columns - 8 - max((len(what) for _, what in shown), default=0)
    fit = lambda s: s if not sys.stdout.isatty() or len(s) <= room else "…" + s[1 - max(room, 20):]
    print(look.table(f"{os.path.basename(folder) + '/' if name == 'index.html' else ''}{name} against Chromium",
                     [(fit(names[i]), what) for i, what in shown] or [("every box", "right")]))
    print(look.ink(f"{count - wrong} of {count} boxes are right" + (f", {len(found) - len(shown)} more lines with ALL=1" if len(found) > len(shown) else ""), look.DIM))


def check():
    lot, missed, tried = random.Random(7), [], 0
    for page in "report-tests", "rust-book":
        if not (DATA / "pages" / page).exists():
            continue
        page += "/index.html"
        see = lambda styles: {css: got["boxes"] for (_, css), got in asyncio.run(pages.look("chromium", DATA / "pages", [page], styles)).items()}
        right = see([""])[""]
        names, broken = selectors(right), {"": None}
        blocks = [i for i in pages.outside_text(right) if right[i]["display"] == "block" and right[i]["rectWidth"] > 10 and right[i]["tag"] not in ("html", "body")]
        for n, i in enumerate(lot.sample(blocks, 6)):
            broken[names[i] + ("{translate: 6px 0 !important}" if n % 2 else "{min-height: %dpx !important}" % (right[i]["rectHeight"] + 9))] = i
        for css, boxes in see(list(broken)).items():
            named = [j for j, _ in differing(right, boxes)[0]]
            tried += css != ""
            if css == "" and named or css and broken[css] not in named:
                missed.append(f"{page}: " + (f"not named: {css}" if css else f"{len(named)} boxes differ though nothing is broken"))
    print("\n".join(missed) or f"{tried} boxes broken on purpose, all named")
    return bool(missed) or not tried


if __name__ == "__main__":
    if sys.argv[1:] == ["check"]:
        sys.exit(check())
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("page")
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--all", action="store_true", help=f"every box, not only the worst {ROWS}")
    o = ap.parse_args()
    try:
        compare(o.page, o.engine, o.all)
    except OSError as error:
        sys.exit(str(error))
