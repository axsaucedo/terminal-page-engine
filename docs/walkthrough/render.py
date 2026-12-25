"""The pictures of WALKTHROUGH.md. Each comes from really running the program. Run it from the root of the repository.

  render.py terminal OUT.svg COLUMNS COMMAND   run each line of COMMAND in a pseudo-terminal and draw what it prints
  render.py boxes OUT.png PAGE WIDTH           the outlines of "page-engine boxes PAGE '*'" beside Chromium's screenshot
  render.py diagram OUT.svg                    how the program is built
  render.py png IN.svg OUT.png                 an SVG as a picture, to look at it

"boxes" and "png" use the reference Chromium, so they need the Python of the checks. The rest needs nothing but Python.
"""
import base64, fcntl, html, json, os, pathlib, pty, re, struct, subprocess, sys, termios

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


def run(command, columns):
    """What a terminal without ph's shader would get."""
    ours, theirs = pty.openpty()
    fcntl.ioctl(theirs, termios.TIOCSWINSZ, struct.pack("HHHH", 50, columns, 0, 0))
    clean = {k: v for k, v in os.environ.items() if k != "PH_PANE"}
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


def terminal(out, columns, command):
    prompt = "\x1b[38;2;%d;%d;%dm" % look.STOPS[0] + "$ \x1b[0m"
    body, rows = [], cells("".join(prompt + line + "\n" + run(line, columns) for line in command.split("\n")), columns)
    for y, row in enumerate(rows):
        x = 0
        while x < len(row):
            end = x + 1
            while end < len(row) and row[end][1:] == row[x][1:]:
                end += 1
            text, (_, colour, ground) = "".join(c for c, *_ in row[x:end]), row[x]
            left, top, width = EDGE + x * WIDE, EDGE + y * HIGH, (end - x) * WIDE
            if ground:
                body.append(f'<rect x="{left:.1f}" y="{top}" width="{width:.1f}" height="{HIGH}" fill="{paint(ground)}"/>')
            for part in re.finditer(r"\S+(?: \S+)*", text):  # an SVG makes one space of many
                at, long = left + part.start() * WIDE, len(part[0]) * WIDE
                body.append(f'<text x="{at:.1f}" y="{top + 13}" textLength="{long:.1f}" fill="{paint(colour)}">{html.escape(part[0])}</text>')
            x = end
    body = '<g font-family="Menlo, Consolas, monospace" font-size="14">' + "\n".join(body) + "</g>"
    pathlib.Path(out).write_text(svg(columns * WIDE + 2 * EDGE, len(rows) * HIGH + 2 * EDGE, body))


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
    box(at[0], 280, 376, 80, "not built yet", "paint: boxes to pixels", "pane: the page in ph, keys, search, links", dashed=later)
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
