"""The limits of a page and the form of the output. Our own rule is the truth of every check.

  limits.py [--engine PROGRAM]

sheets   at most 500 imports of style sheets, and a page with 100 of them has all
blocks   blocks of CSS count 500 deep, and 40 in each other all do
table    borders collapse in a table of at most 4 million places
signs    control characters are escapes in the JSON of boxes

It needs no browser. A program that takes longer than 20 seconds is ended, and that is a failure.
"""
import argparse, json, os, pathlib, subprocess, sys, tempfile, threading

from engine import DEFAULT, HERE

WRONG, COUNT = [], 0
PAGE = "<!doctype html><meta charset=utf-8>"
WORDS = "<p>seen<p class=z>hidden"


def check(name, is_right, seen):
    global COUNT
    COUNT += 1
    if not is_right:
        WRONG.append(name)
        print(f"wrong: {name}\n  {str(seen)[:300]}")


def run(o, folder, *arguments):
    """The exit code, what it printed, its errors, and the most memory that it had, in MB."""
    with open(folder / "out", "w+b") as out, open(folder / "err", "w+b") as err:
        process = subprocess.Popen([o.engine, *arguments], cwd=folder, stdin=subprocess.DEVNULL, stdout=out, stderr=err)
        timer = threading.Timer(20, process.kill)
        timer.start()
        _, status, usage = os.wait4(process.pid, 0)
        timer.cancel()
        process.returncode = os.waitstatus_to_exitcode(status)
        out.seek(0), err.seek(0)
        return process.returncode, out.read(), err.read(), usage.ru_maxrss / 1e6


def sheets(o, folder):
    for i in range(26):
        (folder / f"s{i}.css").write_text(f'@import "s{i + 1}.css"; @import "s{i + 1}.css";')
    (folder / "s26.css").write_text(".z { display: none }")
    (folder / "sheets.html").write_text(f"{PAGE}<link rel=stylesheet href=s0.css>{WORDS}")
    got = run(o, folder, "text", "sheets.html")
    check("after 500 imports the rest is left out, with 1 warning", got[0] == 0 and got[1] == b"seen\n" and got[2].count(b"imports") == 1, got)
    for i in range(100):
        (folder / f"one{i}.css").write_text(".z { display: none }" if i == 99 else "b { top: 1px }")
    (folder / "hundred.html").write_text(PAGE + "<style>" + "".join(f"@import 'one{i}.css';" for i in range(100)) + f"</style>{WORDS}")
    got = run(o, folder, "text", "hundred.html")
    check("a hundred imports all count", got[:3] == (0, b"seen\n", b""), got)


def blocks(o, folder):
    for name, start in {"@media": "@media all {", "@supports": "@supports(top:0){", "@layer": "@layer a {", "rules": "p {", "nested rules": "& {"}.items():
        (folder / "deep.html").write_text(f"{PAGE}<style>{start * 1_000_000}</style><p>seen")
        got = run(o, folder, "text", "deep.html")
        check(f"{name} deeper than 500 is left out", got[:3] == (0, b"seen\n", b""), got)
    (folder / "forty.html").write_text(f"{PAGE}<style>{'@media all {' * 40} .z {{ display: none }} {'}' * 40}</style>{WORDS}")
    got = run(o, folder, "text", "forty.html")
    check("40 in each other all count", got[:3] == (0, b"seen\n", b""), got)
    for count, text in (500, b"seen\n"), (501, b"seen\n\nhidden\n"):  # the rule is a block too
        (folder / "edge.html").write_text(f"{PAGE}<style>{'@media all {' * (count - 1)} .z {{ display: none }} {'}' * (count - 1)}</style>{WORDS}")
        got = run(o, folder, "text", "edge.html")
        check(f"a rule that is block {count} {'counts' if count == 500 else 'is left out'}", got[:3] == (0, text, b""), got)


def table(o, folder):
    rows = "<tr>" + "<td colspan=1000>x" * 200 + "<tr><td>y" * 100
    (folder / "table.html").write_text(f"{PAGE}<table style='border-collapse: collapse; border: 1px solid'>{rows}</table>")
    got = run(o, folder, "boxes", "table.html", "td")
    check("a table of 20 million places has all its cells, in less than 500 MB", got[0] == 0 and len(json.loads(got[1])) == 300 and got[3] < 500, (got[0], got[2], got[3]))


def signs(o, folder):
    # The text of a box has at most 80 characters.
    text = "a" + "".join(map(chr, [0x1b, 0x7f, *range(0x80, 0xa0)])) + "é"
    (folder / "signs.html").write_text(f"{PAGE}<p id='{text}'>{text}")
    code, out, err, _ = run(o, folder, "boxes", "signs.html", "p")
    raw = [c for c in out.decode() if (c < " " and c != "\n") or "\x7f" <= c < "\xa0"]
    box = json.loads(out)[0] if code == 0 else {}
    check("control characters are written as escapes, and read back the same", not raw and box.get("id") == text and "\x9b" in box.get("text", ""), (code, raw, out, err))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    o = ap.parse_args()
    o.engine = os.path.abspath(o.engine)
    (HERE / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        for part in sheets, blocks, table, signs:
            part(o, pathlib.Path(folder))
    print(f"{COUNT} checks by our own rule\n" + (f"{len(WRONG)} wrong" if WRONG else "every limit holds"))
    return bool(WRONG)


if __name__ == "__main__":
    sys.exit(main())
