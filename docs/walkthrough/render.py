"""The pictures of WALKTHROUGH.md and the film of the README. Each comes from really running the program, in the root folder of the repository.

  render.py walkthrough [PART]                 every picture of WALKTHROUGH.md whose name holds PART: the sh block of its step is run, as its caption says
  render.py film OUT.svg                       the film of the README: commands typed and what they print, one animated picture
  render.py terminal OUT.svg COLUMNS COMMAND   run each line of COMMAND in a pseudo-terminal and draw what it prints
  render.py boxes OUT.png PAGE WIDTH           the outlines of "page-engine boxes PAGE '*'" beside Chromium's screenshot
  render.py diagram OUT.svg                    how the program is built
  render.py png IN.svg OUT.png                 an SVG as a picture, to look at it

"boxes" and "png" use the reference Chromium, so they need the Python of the checks, and so do the steps of the walkthrough from 4 to 11 and from 17 on.
The rest needs nothing but Python and the built program.
"""
import base64, fcntl, html, json, os, pathlib, pty, re, shlex, struct, subprocess, sys, termios

HERE = pathlib.Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(HERE / "suite"))
import look

GROUND = (18, 8, 28)
WIDE, HIGH, EDGE = 8.43, 17, 16  # one cell of Menlo at 14 pixels, and the room around the text
paint = lambda colour: "#%02x%02x%02x" % tuple(colour)
PURPLE, BLUE, PINK = map(paint, look.STOPS)


def svg(width, height, body):
    glow = "".join(f'<stop offset="{i / 3:.2f}" stop-color="{c}"/>' for i, c in enumerate((PURPLE, BLUE, PINK, PURPLE)))
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0f}" height="{height:.0f}" viewBox="0 0 {width:.0f} {height:.0f}">'
            f'<defs><linearGradient id="glow" x2="1" y2="1">{glow}</linearGradient></defs>'
            f'<rect x="1" y="1" width="{width - 2:.0f}" height="{height - 2:.0f}" rx="10" fill="{paint(GROUND)}" stroke="url(#glow)"/>{body}</svg>\n')


def run(command, columns, path=""):
    """What a terminal without ph's shader would get."""
    ours, theirs = pty.openpty()
    fcntl.ioctl(theirs, termios.TIOCSWINSZ, struct.pack("HHHH", 50, columns, 0, 0))
    clean = {k: v for k, v in os.environ.items() if k not in ("PH_PANE", "MAKEFLAGS", "MFLAGS", "MAKELEVEL")}  # also not what "make pictures" hands down
    clean["PATH"] = path + clean["PATH"]
    process = subprocess.Popen(["/bin/sh", "-c", command], stdin=theirs, stdout=theirs, stderr=theirs, cwd=HERE, env=clean, start_new_session=True)
    os.close(theirs)
    out = b""
    while True:
        try:
            piece = os.read(ours, 65536)
        except OSError:
            piece = b""
        if not piece:
            break
        out += piece
    process.wait()
    return out.decode(errors="replace")


def cells(text, columns):
    """Rows of (character, colour, ground). Knows colours, tabs and line ends, which is all that our programs send."""
    rows, colour, ground = [[]], look.TEXT, None
    for sgr, char in re.findall(r"\x1b\[([\d;]*)m|(\r?\n|[^\x1b\r])", text):
        if char in ("\n", "\r\n"):
            rows.append([])
        elif char:
            row = rows[-1]
            for c in " " * (8 - len(row) % 8) if char == "\t" else char:
                if len(row) == columns:
                    row = []
                    rows.append(row)
                row.append((c, colour, ground))
        else:
            for where, *rgb in re.findall(r"([34])8;2;(\d+);(\d+);(\d+)", sgr):
                colour, ground = (tuple(map(int, rgb)), ground) if where == "3" else (colour, tuple(map(int, rgb)))
            if sgr in ("", "0"):
                colour, ground = look.TEXT, None
    return rows if rows[-1] else rows[:-1]


def drawn(row):
    """One row of cells as SVG, from the top left corner."""
    body, x = [], 0
    while x < len(row):
        end = x + 1
        while end < len(row) and row[end][1:] == row[x][1:]:
            end += 1
        text, (_, colour, ground) = "".join(c for c, *_ in row[x:end]), row[x]
        if ground:
            body.append(f'<rect x="{x * WIDE:.1f}" y="0" width="{(end - x) * WIDE:.1f}" height="{HIGH}" fill="{paint(ground)}"/>')
        for part in re.finditer(r"\S+(?: \S+)*", text):  # an SVG makes one space of many
            at, long = (x + part.start()) * WIDE, len(part[0]) * WIDE
            body.append(f'<text x="{at:.1f}" y="13" textLength="{long:.1f}" fill="{paint(colour)}">{html.escape(part[0])}</text>')
        x = end
    return "".join(body)


PROMPT = "\x1b[38;2;%d;%d;%dm" % look.STOPS[0] + "$ \x1b[0m"
FONT = 'font-family="Menlo, Consolas, monospace" font-size="14"'


def terminal(out, columns, command):
    rows = cells("".join(PROMPT + line + "\n" + run(line, columns) for line in command.split("\n")), columns)
    body = "\n".join(f'<g transform="translate({EDGE} {EDGE + y * HIGH})">{drawn(row)}</g>' for y, row in enumerate(rows))
    pathlib.Path(out).write_text(svg(columns * WIDE + 2 * EDGE, len(rows) * HIGH + 2 * EDGE, f"<g {FONT}>{body}</g>"))


# The story of the film: what happens, and the command that is typed. The program is found by its name, as after "cargo install".
FILM = [("read a page as text", "page-engine text docs/walkthrough/pages/table.html"),
        ("ask where the cards are", "page-engine boxes docs/walkthrough/pages/cards.html .card"),
        ("the side bar on a wide screen", "page-engine boxes docs/walkthrough/pages/areas.html nav --width 700"),
        ("and on a narrow one, below the content", "page-engine boxes docs/walkthrough/pages/areas.html nav --width 400"),
        ("HTML from any program", "printf '<h1>Hi</h1><p>one<p>two <b>bold</b>' | page-engine text -")]


def film(out, columns=100, high=14):
    """One picture for each few letters typed and one for what the command prints, shown one after the other. A row that is drawn twice is kept once."""
    kept, shots = {}, []

    def shot(text, label, seconds, typing=False):
        rows = cells(text, columns)
        if typing:
            rows[-1] = rows[-1] + [(" ", look.TEXT, look.STOPS[0])]  # the cursor
        shots.append(([kept.setdefault(drawn(row), len(kept)) for row in rows[-high:]], label, seconds))

    for label, command in FILM:
        for n in [*range(0, len(command), 3), len(command)]:
            shot(PROMPT + command[:n], label, 0.09, typing=True)
        shots[-1] = (*shots[-1][:2], 0.5)
        shot(PROMPT + command + "\n" + run(command, columns, path=str(HERE / "target/release") + ":"), label, 3.5)
    total, at = sum(s[2] for s in shots), 0
    body = ["<defs>%s</defs>" % "".join(f'<g id="r{n}">{row}</g>' for row, n in kept.items())]
    for n, (ids, label, seconds) in enumerate(shots):
        a, b, last = at / total, (at + seconds) / total, n == len(shots) - 1
        at += seconds
        values, times = ("visible;hidden", f"0;{b:.4f}") if n == 0 else ("hidden;visible", f"0;{a:.4f}") if last else ("hidden;visible;hidden", f"0;{a:.4f};{b:.4f}")
        # Where nothing moves, the last screen stays.
        body.append(f'<g visibility="{"visible" if last else "hidden"}"><animate attributeName="visibility" values="{values}" keyTimes="{times}" dur="{total:.2f}s" calcMode="discrete" repeatCount="indefinite"/>')
        body.extend(f'<use href="#r{i}" x="{EDGE}" y="{EDGE + y * HIGH}"/>' for y, i in enumerate(ids))
        body.append(f'<text x="{EDGE}" y="{EDGE + high * HIGH + 22}" fill="{PINK}">{html.escape(label)}</text></g>')
    pathlib.Path(out).write_text(svg(columns * WIDE + 2 * EDGE, high * HIGH + 2 * EDGE + 30, f"<g {FONT}>{''.join(body)}</g>"))


def walkthrough(only):
    """Each picture again from the sh block of its step. The caption says how wide the terminal or the page is."""
    for step in (HERE / "WALKTHROUGH.md").read_text().split("\n### ")[1:]:
        command = re.search(r"^```sh\n(.*?)\n```$", step, re.M | re.S)
        picture = re.search(r"\]\((docs/walkthrough/(\S+?\.(svg|png)))\)", step)
        if not (command and picture) or only not in picture[2]:
            continue
        if picture[3] == "svg":
            terminal(HERE / picture[1], int(re.search(r"A terminal (\d+) columns wide", step)[1]), command[1])
        else:
            boxes(HERE / picture[1], shlex.split(command[1])[2], int(re.search(r"gives at (\d+) pixels", step)[1]))
        print(picture[1], flush=True)


def screenshot(page, width, out=None):
    """Of an address, or of SVG text. The text is put into a page, because the browser never finishes a picture of a bare SVG file."""
    from reference import browser
    with browser("chromium") as b:
        tab = b.new_page(viewport={"width": width, "height": 100}, java_script_enabled=False)
        if page.startswith("<svg"):
            tab.set_content('<!doctype html><body style="margin: 0; background: #%02x%02x%02x">' % GROUND + page.replace("<svg", '<svg style="display: block"', 1))
        else:
            tab.goto(page)
        tab.wait_for_timeout(500)
        return tab.screenshot(full_page=True, path=out)


def boxes(out, page, width):
    command = [str(HERE / "target/release/page-engine"), "boxes", page, "*", "--width", str(width)]
    found = [b for b in json.loads(subprocess.run(command, cwd=HERE, capture_output=True, check=True).stdout) if b["box"]]
    shot = screenshot((HERE / page).as_uri(), width)
    height = max(struct.unpack(">I", shot[20:24])[0], *(b["box"]["y"] + b["box"]["height"] for b in found))
    inline = "a abbr b br code em i kbd label mark small span strong".split()
    parts = [f'<g transform="translate({EDGE} 44)">']
    for b in found:
        r = b["box"]
        colour = PINK if b["tag"] in inline else BLUE if b["tag"] in "table caption thead tbody tr th td img input button select textarea".split() else PURPLE
        parts.append(f'<rect x="{r["x"]}" y="{r["y"]}" width="{r["width"]}" height="{r["height"]}" rx="2" fill="{colour}" fill-opacity=".07" stroke="{colour}"/>')
    parts.append("</g>")
    right = width + 2 * EDGE
    parts.append(f'<image x="{right}" y="44" width="{width}" href="data:image/png;base64,{base64.b64encode(shot).decode()}"/>')
    for x, words in (EDGE, f"page-engine: {len(found)} boxes"), (right, "Chromium"):
        parts.append(f'<text x="{x}" y="29" font-family="Menlo, monospace" font-size="16" fill="{paint(look.TEXT)}">{words}</text>')
    screenshot(svg(2 * width + 3 * EDGE, height + 44 + EDGE, "".join(parts)), 2 * width + 3 * EDGE, out)


def diagram(out):
    body = []

    def box(x, y, width, height, name, *said, dashed=""):
        body.append(f'<rect x="{x}" y="{y}" width="{width}" height="{height}" rx="8" fill="{PURPLE}" fill-opacity=".09" stroke="{PURPLE}" {dashed}/>')
        body.append(f'<text x="{x + 12}" y="{y + 24}" font-size="15" fill="{PINK}">{name}</text>')
        body.extend(f'<text x="{x + 12}" y="{y + 46 + 19 * i}" fill="{paint(look.TEXT)}">{line}</text>' for i, line in enumerate(said))

    def arrow(points, dashed="", tip="end"):
        body.append(f'<path d="M{points}" fill="none" stroke="{BLUE}" stroke-width="1.5" marker-{tip}="url(#tip)" {dashed}/>')

    later = 'stroke-dasharray="5 5"'
    body.append(f'<marker id="tip" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M1 1L7 4L1 7" fill="none" stroke="{BLUE}"/></marker>')
    body.append('<g font-family="Menlo, Consolas, monospace" font-size="12">')
    at = [20 + 206 * i for i in range(5)]
    box(at[3], 20, 376, 74, "mac.rs", "Core Text: fonts, glyphs and widths. ImageIO", "and Core Foundation. The only unsafe file.")
    steps = [("a page", "a file, an address", "or standard input"), ("load.rs", "bytes to text,", "curl for the web"), ("parse/", "HTML to a tree"),
             ("style/", "CSS to one style", "for each element"), ("layout/, text/", "boxes and lines, the", "whole page each time")]
    for x, step in zip(at, steps):
        box(x, 130, 170, 80, *step)
    for i in range(4):
        arrow(f"{at[i] + 172} 170H{at[i + 1] - 3}")
    for i in 3, 4:
        arrow(f"{at[i] + 85} 95V127")
    # What each step made stays as it is, and every command reads what it needs.
    body.append(f'<path d="M{at[2] + 85} 211V236Q{at[2] + 85} 244 {at[2] + 93} 244H{at[4] + 77}Q{at[4] + 85} 244 {at[4] + 85} 236V211M{at[3] + 85} 211V244" fill="none" stroke="{BLUE}" stroke-width="1.5"/>')
    body.append(f'<text x="{at[2] + 100}" y="236" fill="{paint(look.DIM)}">tree</text><text x="{at[3] + 93}" y="236" fill="{paint(look.DIM)}">styles</text><text x="{at[4] + 93}" y="236" fill="{paint(look.DIM)}">boxes</text>')
    for i in 2, 3, 4:
        arrow(f"{at[i] + 85} 244V277")
    arrow(f"{at[2] + 85} 244H{at[0] + 196}Q{at[0] + 188} 244 {at[0] + 188} 252V277", later)
    box(at[0], 280, 376, 80, "not built", "paint: boxes to pixels", "pane: the page in ph, keys, search, links", dashed=later)
    box(at[2], 280, 170, 80, "serve", "one line of JSON in,", "one line out")
    box(at[3], 280, 170, 80, "text", "words in reading", "order")
    box(at[4], 280, 170, 80, "boxes", "JSON: place and size", "of each match")
    arrow(f"{at[2] + 85} 363V397", tip="start")
    body[-1] = body[-1].replace("/>", ' marker-end="url(#tip)"/>')
    box(at[0], 400, at[4] + 150, 74, "suite/, Python, not part of the program", "Asks serve and judges the answers against published tests and against Chromium, run live.", "Its lists of what passes are in suite/passed, its data and browsers in tmp/.")
    body.append("</g>")
    pathlib.Path(out).write_text(svg(at[4] + 190, 494, "\n".join(body)))


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["walkthrough", *only]:
            walkthrough("".join(only))
        case ["film", out]:
            film(out)
        case ["terminal", out, columns, command]:
            terminal(out, int(columns), command)
        case ["boxes", out, page, width]:
            boxes(out, page, int(width))
        case ["diagram", out]:
            diagram(out)
        case ["png", source, out]:
            drawn = pathlib.Path(source).read_text()
            screenshot(drawn, int(re.search(r'width="(\d+)"', drawn)[1]), out)
        case _:
            sys.exit(__doc__)
