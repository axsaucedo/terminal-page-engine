"""Held checks for phase 2a: the tree of real pages, whole and damaged, against Chromium's tree of the same characters.

  broken.py [--engine CMD|chromium|firefox] [--refs DIR] [--fails]

The engine is asked as suite/parsing.py asks it, with {"kind": "tree"}. The damage is the same at every run.
Source of truth: live Chromium, scripts off, on every check. Pages that are held back are only named by a number.
"""
import argparse, collections, difflib, os, random, re, shlex, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, ROOT + "/suite")
import parsing
from look import DONE, ERROR, ink, table

SOURCE = "live Chromium"


def cut_text(text, r):
    return text[:text.index(" ", r.randrange(len(text) // 4, len(text) // 2))]


def cut_tag(text, r):
    tags = [m for m in re.finditer(r"<\w+ [^>]{6,}>", text)]
    m = tags[r.randrange(len(tags) // 4, len(tags))]
    return text[:r.randrange(m.start() + 2, m.end() - 1)]


def swap_tags(text, r):
    """Neighbouring tags change places, so elements close in the wrong order."""
    for _ in range(25):
        m = r.choice(list(re.finditer(r"(<[^<>]+>)([^<>]*)(<[^<>]+>)", text)))
        text = text[:m.start()] + m[3] + m[2] + m[1] + text[m.end():]
    return text


def lose_quotes(text, r):
    for _ in range(8):
        at = r.choice([m.start() for m in re.finditer(r"[\"']", text)])
        text = text[:at] + text[at + 1:]
    return text


def flip_bytes(text, r):
    data = bytearray(text.encode())
    for _ in range(60):
        data[r.randrange(len(data))] ^= 1 << r.randrange(8)
    return data.decode("utf-8", "replace")


def lose_ends(text, r):
    return re.sub(r"</[a-z0-9]+>", lambda m: "" if r.random() < 0.2 else m[0], text)


def lose_starts(text, r):
    return re.sub(r"<[a-z0-9]+\b[^<>]*>", lambda m: "" if r.random() < 0.1 else m[0], text)


def strew_tags(text, r):
    """Tags that have rules of their own, put where they do not belong."""
    tags = "<table> <tr> <td> </table> <p> </p> </br> <form> </form> <a> <b> </b> <i> </i> <li> <select> <option> </select> <body class=x> <html lang=x> </body> </html> " \
           "<svg> </svg> <math> <mi> <title> </title> <template> </template> <frameset> <button> <h1> </h2> <caption> <col> <image> <nobr> <!-- --> <![CDATA[ ]]> </ <? <plaintext".split()
    for _ in range(25):
        at = r.randrange(len(text))
        text = text[:at] + r.choice(tags) + text[at:]
    return text


DAMAGE = [cut_text, cut_tag, swap_tags, lose_quotes, flip_bytes, lose_ends, lose_starts, strew_tags]
OWN = {
    "nothing at all": "", "only text": "just words", "only a comment": "<!-- x -->", "only a space": " ",
    "600 divs deep": "<div>" * 600 + "x", "600 b deep": "<p><b>" + "<b class=y>" * 600 + "x<p>z", "600 deep and closed": "<span>" * 600 + "x" + "</span>" * 600 + "<p>after",
    "300 tables deep": "<table><tr><td>" * 300 + "x",
}


def cases(refs):
    def read(name):
        with open(f"{refs}/pages/{name}/index.html", encoding="utf-8", errors="replace", newline="") as f:
            return f.read()
    given = open(ROOT + "/suite/pages.txt").read().split()
    held = open(ROOT + "/holdout/pages.txt").read().split()
    pages = [(n, read(n)) for n in given] + [(f"held page {i}", read(n)) for i, n in enumerate(held, 1)]
    for name, text in pages:
        yield f"{name}, whole", text
    # Small pages, because the damage is what counts here and a tree of 2 MB says no more.
    small = [(n, t) for n, t in pages if len(t) < 250_000]
    for i in range(48):
        (name, text), damage = small[i * 5 % len(small)], DAMAGE[i % len(DAMAGE)]
        yield f"{name}, {damage.__name__} {i}", damage(text, random.Random(i))
    yield from OWN.items()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=ROOT + "/target/release/page-engine serve " + ROOT + "/tmp")
    ap.add_argument("--refs", default=ROOT + "/tmp/refs")
    ap.add_argument("--fails", action="store_true", help="print the first lines that differ")
    args = ap.parse_args()
    asked = [parsing.Case(name, text, {}, None) for name, text in cases(args.refs)]
    truth = parsing.ask_browser("chromium", "tree", asked)
    browser = args.engine in ("chromium", "firefox")
    try:
        answers = parsing.ask_browser(args.engine, "tree", asked) if browser else parsing.ask_command(shlex.split(args.engine), "tree", asked)
    except OSError as error:
        print(f"the engine does not start: {error}", file=sys.stderr)
        answers = [None] * len(asked)
    good = 0
    for case, want, got in zip(asked, truth, answers):
        right = got == want and want is not None
        good += right
        print(ink("ok  ", DONE) if right else ink("FAIL", ERROR), f"[{SOURCE}] {case.id}")
        if args.fails and not right:
            lines = difflib.unified_diff(want.split("\n"), str(got).split("\n"), "Chromium", "engine", n=2, lineterm="")
            print("\n".join("       " + line[:160] for line, _ in zip(lines, range(14))))
    print(table("broken pages", [(SOURCE, f"{good} of {len(asked)}")]))
    return good < len(asked)


if __name__ == "__main__":
    sys.exit(main())
