"""The look of everything we draw: phactory's purple neon. Plain text when the output is not a terminal.

  look.py                    show it
  look.py table TITLE        draw "name number" lines from stdin as a table
  look.py check COMMAND...   run COMMAND three times and check its colours: in ph, in a plain terminal, in a pipe

The colours are copied by hand from phactory (src/draw.rs, src/look.rs) on 2026-12-24.
Source of truth of the check: those values, which are the owner's own.
"""
import collections, os, pty, re, subprocess, sys

NEON, DEEP = (184, 44, 255), (55, 13, 77)  # ph's shader looks for exactly these two and lights them up
STOPS = [(168, 112, 255), (0, 176, 255), (255, 94, 135)]  # purple, blue, hot pink: for a terminal without the shader
TEXT, DIM = (230, 230, 230), (150, 150, 150)
BLOCKED, DONE, ERROR = (251, 183, 41), (41, 201, 121), (255, 92, 108)  # states only, never decoration
SPAN = 56  # cells for one turn of the colours


def field(n):
    """The colour of a place, so that lines that meet agree."""
    at = n % SPAN / SPAN * 3
    a, b = STOPS[int(at)], STOPS[(int(at) + 1) % 3]
    return tuple(round(p + (q - p) * (at % 1)) for p, q in zip(a, b))


NAMES = collections.Counter()


def numbered(name):
    """A name that comes again in a script gets a number, so that of 2 with 1 name each is known for itself."""
    NAMES[name] += 1
    return name if NAMES[name] == 1 else f"{name} ({NAMES[name]})"


def ink(text, colour, ground=None):
    if not sys.stdout.isatty():
        return text
    under = "\x1b[48;2;%d;%d;%dm" % ground if ground else ""
    return under + "\x1b[38;2;%d;%d;%dm" % colour + text + "\x1b[0m"


def glow(text, x=0, y=0, ground=None):
    if "PH_PANE" in os.environ:
        return ink(text, NEON, ground)
    return "".join(ink(c, field(x + i + y), ground) for i, c in enumerate(text)) if sys.stdout.isatty() else text


def table(title, rows):
    if not sys.stdout.isatty():
        return "\n".join(f"{name} {number}" for name, number in rows)
    left, right = max(len(n) for n, _ in rows), max(len(v) for _, v in rows)
    width = max(left + right + 5, len(title) + 3)
    out = [glow("╭ ") + glow(title, 2) + glow(" " + "─" * (width - len(title) - 2) + "╮", 2 + len(title))]
    for y, (name, number) in enumerate(rows, 1):
        out.append(glow("│", 0, y) + "  " + ink(name.ljust(left), DIM) + " " * (width - left - right - 4) + ink(number.rjust(right), TEXT) + "  " + glow("│", width + 1, y))
    return "\n".join(out + [glow("╰" + "─" * width + "╯", 0, len(rows) + 1)])


def check(command):
    allowed = {TEXT, DIM, BLOCKED, DONE, ERROR, DEEP}
    clean = {k: v for k, v in os.environ.items() if k != "PH_PANE"}
    wrong = []
    for where, env, own in ("ph", {**clean, "PH_PANE": "check"}, {NEON}), ("a plain terminal", clean, {field(n) for n in range(SPAN)}):
        drawn, colours = in_terminal(command, env), set()
        for sgr in re.findall(r"\x1b\[([\d;:]*)m", drawn):
            colours |= {tuple(map(int, c)) for c in re.findall(r"[34]8;2;(\d+);(\d+);(\d+)", sgr)}
            if re.sub(r"[34]8;2;\d+;\d+;\d+", "", sgr).strip(";") not in ("", "0", "1", "22"):
                wrong.append(f"in {where}: a colour that is not ours: {sgr}")
        wrong += [f"in {where}: {c}" for c in sorted(colours - allowed - own)]
        if not colours & own:
            wrong.append(f"in {where}: nothing glows")
    if b"\x1b" in subprocess.run(command, capture_output=True, stdin=subprocess.DEVNULL).stdout:
        wrong.append("in a pipe: the output is not plain")
    print("\n".join(wrong) or "the look is right: " + " ".join(command))
    return bool(wrong)


def in_terminal(command, env):
    ours, theirs = pty.openpty()
    process = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=theirs, stderr=theirs, env=env)
    os.close(theirs)
    out = b""
    while True:
        try:
            piece = os.read(ours, 65536)
        except OSError:  # macOS and Linux differ in how the end looks
            piece = b""
        if not piece:
            break
        out += piece
    os.close(ours)
    process.wait()
    return out.decode(errors="replace")


if __name__ == "__main__":
    if sys.argv[1:2] == ["check"]:
        sys.exit(check(sys.argv[2:]))
    if sys.argv[1:2] == ["table"]:
        print(table(sys.argv[2], [line.split() for line in sys.stdin if line.strip()]))
    else:
        print(table("page engine", [("neon", "#b82cff"), ("deep", "#370d4d"), ("purple", "#a870ff"), ("blue", "#00b0ff"), ("pink", "#ff5e87")]))
        print(glow(" page engine ", ground=DEEP), ink("done", DONE), ink("waits", BLOCKED), ink("failed", ERROR))
