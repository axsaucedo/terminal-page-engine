"""Play the terminal for "page-engine PAGE": answer its questions, press keys, put the screen together again and compare it with the page.

  pane.py [--engine PROGRAM] [--only WORD]     only the steps whose name holds WORD

The program runs in a pseudo-terminal of its own. This script reads every byte that it writes, decodes the picture files that it names and lays them
where the placeholder characters stand. What it does not know it reports, so a page that drives the terminal is found.
Every check names its source of truth. PAINTER is our own painter, asked for the same part of the page through "serve"; pictures.py compares that
one with Chromium. PROTOCOL is the kitty graphics protocol and the control sequences of xterm. PLAIN is "page-engine text", which opening.py compares
with Chromium. RULE is only our own rule, ADR-002.
"""
import argparse, base64, codecs, collections, contextlib, fcntl, http.server, os, pathlib, pty, re, select, shutil, signal, socket, struct, subprocess, sys, tempfile, termios
import threading, time, unicodedata

import look
from look import numbered
from engine import CRASH, DEFAULT, HERE, Program, Server

PAINTER, PROTOCOL, PLAIN, RULE = "our painter, asked through serve", "the protocols of the terminal", "our own text view", "our own rule"
WRONG, COUNT = [], collections.Counter()
PLACE = chr(0x10EEEE)
# From where to where the marks go that say which row and which column of a picture a cell has. Copied from phactory, src/pictures.rs, on 2026-12-27.
MARKS = [chr(c) for a, b in [
    (0x305, 0x305), (0x30d, 0x30e), (0x310, 0x310), (0x312, 0x312), (0x33d, 0x33f), (0x346, 0x346), (0x34a, 0x34c), (0x350, 0x352), (0x357, 0x357), (0x35b, 0x35b),
    (0x363, 0x36f), (0x483, 0x487), (0x592, 0x595), (0x597, 0x599), (0x59c, 0x5a1), (0x5a8, 0x5a9), (0x5ab, 0x5ac), (0x5af, 0x5af), (0x5c4, 0x5c4), (0x610, 0x617),
    (0x657, 0x65b), (0x65d, 0x65e), (0x6d6, 0x6dc), (0x6df, 0x6e2), (0x6e4, 0x6e4), (0x6e7, 0x6e8), (0x6eb, 0x6ec), (0x730, 0x730), (0x732, 0x733), (0x735, 0x736),
    (0x73a, 0x73a), (0x73d, 0x73d), (0x73f, 0x741), (0x743, 0x743), (0x745, 0x745), (0x747, 0x747), (0x749, 0x74a), (0x7eb, 0x7f1), (0x7f3, 0x7f3), (0x816, 0x819),
    (0x81b, 0x823), (0x825, 0x827), (0x829, 0x82d)] for c in range(a, b + 1)]
SEQUENCE = re.compile("\x1b_(?P<apc>[^\x1b]*)\x1b\\\\|\x1b\\](?P<osc>[^\x07\x1b]*)(?:\x07|\x1b\\\\)|\x1b\\[(?P<csi>[?<>=]?[\\d;:]*)(?P<end>[@-~])|(?P<char>[^\x1b])", re.S)
CELL, COLS, ROWS = (16, 33), 100, 37
VIEW = ROWS - 1
WAIT = 60
# Stands for the shell. On a Mac the terminal is gone when the first program of its session ends, and then nobody could see how it was left.
SHELL = """import os, signal, subprocess, sys
for number in signal.SIGINT, signal.SIGHUP: signal.signal(number, signal.SIG_IGN)
def usual():
    for number in signal.SIGINT, signal.SIGHUP: signal.signal(number, signal.SIG_DFL)
wire = int(sys.argv[1])
program = subprocess.Popen(sys.argv[2:], preexec_fn=usual)
os.write(wire, b"%d\\n" % program.pid)
os.write(wire, b"%d\\n" % program.wait())
os.read(wire, 1)"""


def check(truth, name, is_right, seen=""):
    COUNT[truth] += 1
    name = numbered(name)
    if not is_right:
        WRONG.append(name)
        print(f"wrong: {name} ({truth})\n  {str(seen)[:600]}", flush=True)
    return is_right


class Terminal:
    def __init__(self, folder, words, size=(COLS, ROWS), pictures=True, stdin=None, env=None):
        self.size, self.shows = size, pictures
        self.heard, self.may_break = "", "PAGE_ENGINE_PANIC" in (env or {})  # only that one start is meant to break
        self.images, self.said, self.cells, self.main = {}, {}, {}, ({}, [1, 1])
        self.at, self.ink, self.last, self.saved = [1, 1], (None, None), None, []
        self.modes, self.title, self.unknown, self.frames, self.rest = {"25": True, "7": True}, "before", [], [], ""
        self.decoder, self.over = codecs.getincrementaldecoder("utf-8")("strict"), False
        self.folder = pathlib.Path(tempfile.mkdtemp(dir=folder))
        self.fd, self.theirs = pty.openpty()
        self.resize(size, False)
        os.write(self.theirs, b"what was here before\r\n")
        self.usual = termios.tcgetattr(self.theirs)
        environment = {**os.environ, "PH_PANE": "check", "TMPDIR": str(self.folder), **(env or {})}
        # The program opens /dev/tty, so the pseudo-terminal has to be its controlling one.
        self.wire, end = socket.socketpair()
        self.shell = subprocess.Popen([sys.executable, "-c", SHELL, str(end.fileno()), *words], stdin=self.theirs if stdin is None else stdin, stdout=self.theirs,
                                      stderr=self.theirs, cwd=folder, env=environment, pass_fds=[end.fileno()], start_new_session=True,
                                      preexec_fn=lambda: fcntl.ioctl(1, termios.TIOCSCTTY, 0))
        end.close()
        self.wire.settimeout(WAIT)
        self.told = self.wire.makefile("r")
        self.program, self.code = int(self.told.readline()), None

    def resize(self, size, tells=True):
        self.size = size
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", size[1], size[0], 0, 0))  # ph gives no pixels here either
        if tells:
            self.signal(signal.SIGWINCH)

    def signal(self, number):
        os.kill(self.program, number)

    def has_ended(self):
        if self.code is None and select.select([self.wire], [], [], 0)[0]:
            self.code = int(self.told.readline())
        return self.code is not None

    def press(self, keys):
        os.write(self.fd, keys.encode())

    def pump(self, seconds=0.05):
        """Reads what comes until nothing does for this long."""
        while select.select([self.fd], [], [], seconds)[0]:
            try:
                piece = os.read(self.fd, 1 << 20)
            except OSError:
                return
            if not piece:
                return
            text = self.decoder.decode(piece)
            self.heard = self.heard[-100:] + text
            if not self.may_break and (broke := CRASH.search(self.heard)):
                print(f"no result: the viewer: {broke[0]}")
                self.may_break = True  # once is enough
            self.take(text)

    def until(self, is_there, seconds=WAIT):
        limit = time.time() + seconds
        while True:
            self.pump()
            if is_there():
                return True
            if time.time() > limit:
                return False

    def take(self, text):
        text, at = self.rest + text, 0
        while m := SEQUENCE.match(text, at):
            at = m.end()
            if m["apc"] is not None:
                self.command(m["apc"])
            elif m["osc"] is not None:
                kind, _, value = m["osc"].partition(";")
                if kind == "2":
                    self.title = value
                else:
                    self.unknown.append(m[0])
            elif m["end"]:
                self.control(m["csi"], m["end"], m[0])
            else:
                self.put(m["char"])
        self.rest = text[at:]
        if len(self.rest) > 100_000 or re.match("\x1b[^_\\]\\[]", self.rest):
            self.unknown.append(self.rest[:20])
            self.rest = self.rest[1:]

    def control(self, given, end, whole):
        numbers = [int(n or 0) for n in re.split("[;:]", given.lstrip("?<>="))]
        if end == "H":
            self.at = [max(numbers[0], 1), max(numbers[1] if len(numbers) > 1 else 1, 1)]
        elif end == "m":
            self.colour(numbers)
        elif end == "K" and numbers == [0]:
            for x in range(self.at[1], self.size[0] + 1):
                self.cells[self.at[0], x] = (" ", *self.ink)
        elif end == "J":
            self.cells.clear()
        elif end == "b" and self.last:
            for _ in range(numbers[0]):
                self.put(self.last)
        elif end in "hl" and given.startswith("?"):
            for n in given[1:].split(";"):
                on = end == "h"
                if n == "1049" and on and not self.modes.get(n):
                    self.main, self.cells = (self.cells, self.at), {}
                if n == "1049" and not on and self.modes.get(n):
                    self.cells, self.at = self.main
                if n == "2026" and not on:
                    self.frames.append(self.cells.get((1, 1)))
                self.modes[n] = on
        elif whole == "\x1b[16t":
            os.write(self.fd, b"\x1b[6;%d;%dt" % CELL[::-1])
        elif whole == "\x1b[c":
            os.write(self.fd, b"\x1b[?62;4c")
        elif whole == "\x1b[22;2t":
            self.saved.append(self.title)
        elif whole == "\x1b[23;2t" and self.saved:
            self.title = self.saved.pop()
        else:
            self.unknown.append(whole)

    def colour(self, n):
        fore, back = self.ink
        while n:
            if n[0] == 0:
                fore, back, n = None, None, n[1:]
            elif n[0] in (38, 48) and n[1:2] == [2]:
                fore, back = (tuple(n[2:5]), back) if n[0] == 38 else (fore, tuple(n[2:5]))
                n = n[5:]
            else:
                self.unknown.append(f"colour {n}")
                break
        self.ink = fore, back

    def put(self, c):
        y, x = self.at
        if c in "\r\n":
            self.at = [y, 1] if c == "\r" else [y + 1, x]
            return
        if unicodedata.category(c) in ("Cc", "Cf"):
            self.unknown.append(c)
            return
        if unicodedata.combining(c):
            old = self.cells.get((y, x - 1))
            if old and old[0] == PLACE and c in MARKS and old[4] < 2:
                place = [*old[2:4]]
                place[old[4]] = MARKS.index(c)
                self.cells[y, x - 1] = (PLACE, old[1], *place, old[4] + 1)
            return
        wide = 2 if unicodedata.east_asian_width(c) in "WF" else 1
        if x + wide - 1 > self.size[0]:
            self.over |= self.modes["7"]
            x = self.size[0] - wide + 1
        self.last = c
        if c == PLACE:
            red, green, blue = self.ink[0]
            number, left = red << 16 | green << 8 | blue, self.cells.get((y, x - 1))
            goes_on = left and left[:2] == (PLACE, number)
            # Picture, row, column, and how many marks it has. One without marks goes on from the cell before it.
            self.cells[y, x] = (PLACE, number, left[2] if goes_on else 0, left[3] + 1 if goes_on else 0, 0)
        else:
            self.cells[y, x] = (c, *self.ink)
        self.at = [y, x + wide]

    def command(self, c):
        if c.startswith("ph;"):
            _, number, text = c.split(";")
            self.said[int(number)] = base64.b64decode(text).decode().split("\n")
            return
        head, _, data = c[1:].partition(";")
        keys = dict(k.split("=") for k in head.split(",") if "=" in k)
        if c[0] != "G" or "a" not in keys:
            self.unknown.append(c[:30])
        elif keys["a"] == "q":
            if self.shows:
                os.write(self.fd, b"\x1b_Gi=%d;OK\x1b\\" % int(keys["i"]))
        elif keys["a"] == "d":
            self.images.pop(int(keys["i"]), None)
        elif [keys.get(k) for k in "atfU"] == ["T", "f", "32", "1"]:
            path, size = base64.b64decode(data).decode(), (int(keys["s"]), int(keys["v"]))
            raw = open(path, "rb").read() if os.path.exists(path) else b""  # ph says OK to a file that is not there
            fits = len(raw) == size[0] * size[1] * 4 and size == (int(keys["c"]) * CELL[0], int(keys["r"]) * CELL[1])
            if not fits or not path.startswith(str(self.folder)):
                self.unknown.append(f"a picture of {len(raw)} bytes for {head} in {path}")
            self.images[int(keys["i"])] = raw
        else:
            self.unknown.append(c[:60])

    def screen(self):
        """The rows of the page as pixels, or None while a cell shows no picture."""
        out, (w, h) = [], CELL
        for y in range(1, self.size[1]):
            row, parts, x = [self.cells.get((y, x)) for x in range(1, self.size[0] + 1)], [], 0
            while x < len(row):
                if not row[x] or row[x][0] != PLACE or not self.images.get(row[x][1]):
                    return None
                _, number, at, col, _ = row[x]
                end = x
                while end < len(row) and row[end] and row[end][:4] == (PLACE, number, at, col + end - x):
                    end += 1
                parts.append((number, at, col, end - x))
                x = end
            for line in range(h):
                for number, at, col, count in parts:
                    start = ((at * h + line) * self.size[0] + col) * w * 4
                    out.append(self.images[number][start:start + count * w * 4])
        return b"".join(out)

    def line(self, y):
        return "".join((self.cells.get((y, x)) or " ")[0] for x in range(1, self.size[0] + 1)).rstrip()

    def status(self):
        return self.line(self.size[1])

    def rows(self):
        return [self.line(y) for y in range(1, self.size[1])]

    def ended(self, seconds=WAIT):
        """Its exit code, once it has left and all that it wrote is read."""
        if not self.until(self.has_ended, seconds):
            self.signal(signal.SIGKILL)
            return "it did not end"
        self.pump(0.2)
        return self.code

    def close(self):
        self.pump(0)  # it may have said something last
        if not self.has_ended():
            self.signal(signal.SIGKILL)
        self.told.close()
        self.wire.close()
        self.shell.wait()
        os.close(self.fd)
        os.close(self.theirs)


class Pages:
    """What the painter and the layout say of a page."""
    def __init__(self, engine, folder):
        self.program, self.folder, self.known = Program(engine, folder, folder), folder, {}

    def ask(self, kind, page, size, **more):
        width, height = size[0] * CELL[0] // 2, (size[1] - 1) * CELL[1] // 2
        answer = self.program.ask({"kind": kind, "page": page, "width": width, "height": height, **more}, 120)
        if answer is None:
            raise RuntimeError(f"serve gives no {kind} of {page}")
        return answer

    def tall(self, page, size=(COLS, ROWS)):
        """All of the page as pixels, and how many rows it can scroll."""
        if (page, size) not in self.known:
            high = self.ask("boxes", page, size)[0]["scrollHeight"]
            # An even number of rows, because a window of an odd one has half a pixel of the page too much.
            rows, view, step = -(-high * 2 // CELL[1]), size[1] - 1, (size[1] - 1) // 2 * 2
            stride, parts, file = size[0] * CELL[0] * 4, [], self.folder / "page.rgba"
            for top in range(0, max(rows, view) + view, step):
                self.ask("paint", page, size, scale=2, top=top * CELL[1] / 2, file=str(file))
                parts.append(file.read_bytes()[:step * CELL[1] * stride])
            self.known[page, size] = b"".join(parts), max(0, rows - view)
        return self.known[page, size]

    def tops(self, terminal, page):
        """At which rows the page may be scrolled, by what is on the screen."""
        screen, (tall, most) = terminal.screen(), self.tall(page, terminal.size)
        row = terminal.size[0] * CELL[0] * CELL[1] * 4
        # Its height is rounded in the answer of serve, so the last row is one more or less.
        return [t for t in range(most + 2) if tall.startswith(screen, t * row)] if screen else []

    def words(self, page, size=(COLS, ROWS), tag=None):
        """The words of each element, each with its place in columns and rows: left, top, right and bottom."""
        place = lambda x, y, w, h, word: (word, x * 2 / CELL[0], y * 2 / CELL[1], (x + w) * 2 / CELL[0], (y + h) * 2 / CELL[1])
        return [[place(*word) for word in box["words"]] for box in self.ask("boxes", page, size, words=True) if tag in (None, box["tag"])]

    def link(self, text, page="one.html", size=(COLS, ROWS)):
        """The first word of the link whose text begins so."""
        return next(words[0] for words in self.words(page, size, "a") if " ".join(w[0] for w in words).startswith(text))


FILLER = "".join(f"<p>Paragraph {n} says something short, and then a little more, so that a narrow window breaks it into several lines of text.</p>\n" for n in range(1, 41))
ONE = """<!doctype html><title>Page &amp; one</title><meta charset=utf-8>
<link rel=stylesheet href="WEB/away.css"><style>@font-face { font-family: Far; src: url(WEB/far.woff) }
body { font: 16px/1.5 Helvetica, sans-serif; margin: 24px } .far { font-family: Far, serif } footer { height: 700px; background: linear-gradient(#fff, #a870ff) }</style>
<h1 id=start>First page</h1><p><a href="two.html">The second page</a> and <a href="#part">a part of this one</a>, <a href="missing.html">one that is missing</a>,
<a href="mailto:somebody@example.com">a letter</a>, <a href="https://example.com/far?x=1">the web</a>, <a href="two.html#deep">deep in the second</a>,
<a href="pipe.html">one that never comes</a>, <a href="picture.png">a picture</a>, <a href="#nowhere">nowhere</a>.</p>
<ul><li>A list<li>with a <b>wa</b>ter<i>fall</i> in it</ul><table border=1><tr><th>Left<th>Right<tr><td>1<td>2</table>
<p class=far><img src="picture.png" width=60 height=40 alt=near> <img src="WEB/away.png" alt=away> words</p>
<script>document.body.textContent = "scripts ran"</script>""" + FILLER + """<h2 id=part>The part</h2><p>Here is the second waterfall.</p>
<form><input value=x></form>""" + FILLER.replace("Paragraph", "Section") + "<footer>The end</footer>"
TWO = "<!doctype html><title>Page two</title><body style='font: 18px/1.4 Georgia, serif'><h1>Second page</h1><p><a href='one.html'>Back by a link</a></p>" + FILLER + "<h2 id=deep>Deep</h2>" + FILLER
FOLDED = "<!doctype html><title>Folded</title><h1>Folded</h1><details><summary>The title</summary><p>secret words<details><summary>Inner</summary>deeper words</details></details><p><a href=two.html>A link</a></p>"
UNTITLED = "<!doctype html><title>Untitled</title><h1>Untitled</h1><details><p>secret words</details><p>after</p>"
FRAMED = "<!doctype html><title>Framed</title><p>A page</p><iframe src=gone.html></iframe>"
MANY = "<!doctype html><title>Many</title>" + " ".join(f"<a href='two.html#{n}'>link{n}</a> and" for n in range(60))
HOSTILE = "<!doctype html><meta charset=utf-8><title>bad \x1b]2;owned\x07 \x1b[2J\x1b[31m &#x202e;title&#10;two " + "wide 字 " * 60 + "</title><p>Text \x1b[2J\x1b]2;owned\x07 here</p><a href='gone\x1b[2J.html'>gone</a><p>" + FILLER


class Web(http.server.BaseHTTPRequestHandler):
    asked = []

    def do_GET(self):
        self.asked.append(self.path)
        body = b"<!doctype html><title>Not here</title><h1>Sorry</h1><a href='file:///etc/hosts'>a file</a>"
        self.send_response(404 if self.path == "/gone.html" else 200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class Chain(http.server.BaseHTTPRequestHandler):
    """A page whose style sheets import one more each, without end."""
    asked = []

    def do_GET(self):
        self.asked.append(self.path)
        number = int(re.sub(r"\D", "", self.path) or 0)
        body = f"@import '/{number + 1}.css';" if number else "<!doctype html><title>Chain</title><style>@import '/1.css';</style><p>x"
        time.sleep(0.2)
        self.send_response(200)
        self.send_header("Content-Type", "text/css" if number else "text/html")
        self.end_headers()
        with contextlib.suppress(BrokenPipeError):  # the program left
            self.wfile.write(body.encode())

    def log_message(self, *args):
        pass


class Far(http.server.BaseHTTPRequestHandler):
    """A page with a style sheet and 13 pictures. The names in WAITS are held back until their event is set."""
    protocol_version = "HTTP/1.1"
    asked, waits, opened = collections.Counter(), {}, [0]
    picture = b""

    def setup(self):
        super().setup()
        self.opened[0] += 1

    def do_GET(self):
        name = self.path.strip("/")
        self.asked[name] += 1
        if name in self.waits:
            self.waits[name].wait(WAIT)
        rest = "".join(f"<img src={n}.png width=20 height=20>" for n in range(12))
        kind, body = {"page": ("text/html", f"<!doctype html><title>Far away</title><link rel=stylesheet href=far.css><h1>Far</h1><p>word one, word two<p>{rest}<img src=last.png>".encode() + b"".join(b"<p class=%s>row %d" % (b"gone" if n % 2 else b"stays", n) for n in range(200))),
                      "far.css": ("text/css", b"body{background:#00f}.gone{display:none}")}.get(name, ("image/png", self.picture))
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


def labels(t):
    """What f wrote on the screen: the letters, and the row and the column where they begin."""
    out = {}
    for y in range(1, t.size[1]):
        x = 1
        while x <= t.size[0]:
            start, word = x, ""
            while (c := t.cells.get((y, x))) and c[0].isalpha() and c[1:] == (look.NEON, look.DEEP):
                word, x = word + c[0], x + 1
            if word:
                out[word] = (y - 1, start - 1)
            x += 1
    return out


def first_row(t):
    """The number of the first "row 12" in the window, from the words that the program sends with its pictures, or from the screen."""
    for y in range(1, t.size[1]):
        cell = t.cells.get((y, 1))
        text = t.said[cell[1]][cell[2]] if cell and cell[0] == PLACE else t.line(y)
        if m := re.search(r"row (\d+)", text):
            return int(m[1])
    return -1


class Checks:
    def __init__(self, engine, folder, site):
        self.engine, self.folder, self.site = engine, folder, site
        self.pages = Pages(engine, folder)

    def start(self, page="one.html", **more):
        if (self.folder / page).is_file():
            self.pages.tall(page)  # before the start, because it takes long, and meanwhile nobody would answer the questions of the program
        return Terminal(self.folder, [self.engine, page], **more)

    def at(self, name, t, page, top, more_or_less=0):
        """The screen comes to show the page from this row on, and stays so."""
        there = lambda: any(abs(top - seen) <= more_or_less for seen in self.pages.tops(t, page))
        ok = t.until(there)
        t.pump(0.3)
        return check(PAINTER, name, ok and there(), f"wanted row {top}, seen {self.pages.tops(t, page)}, status {t.status()!r}, unknown {t.unknown[:3]}, ended {t.has_ended()}")

    def says(self, name, t, *words):
        return check(RULE, name, t.until(lambda: all(w in t.status() for w in words), 20), f"wanted {words}, status {t.status()!r}")

    def as_before(self, name, t, code):
        ended = t.ended()
        check(RULE, f"{name}: the exit code", ended == code, f"{ended}, not {code}: {t.line(2)}")
        left = {n for n, on in t.modes.items() if on} ^ {"25", "7"}
        check(PROTOCOL, f"{name}: the modes of the terminal are as before", not left, left)
        keys = termios.tcgetattr(t.theirs)
        keys[3] &= ~termios.PENDIN  # macOS sets it by itself when whole lines come again, and takes it away with the next read
        check(PROTOCOL, f"{name}: the keys work as before", keys == t.usual, [(hex(a), hex(b)) for a, b in zip(keys[:4], t.usual[:4]) if a != b])
        check(PROTOCOL, f"{name}: the screen and the title are as before", t.line(1) == "what was here before" and t.title == "before" and not t.saved, (t.line(1), t.title))
        check(PROTOCOL, f"{name}: no picture and no file is left", not t.images and not any(t.folder.iterdir()), (len(t.images), list(t.folder.iterdir())))
        check(PROTOCOL, f"{name}: every sequence is known", not t.unknown and not t.over, (t.unknown[:5], t.over))
        t.close()

    def quit(self, name, t):
        t.press("q")
        self.as_before(name, t, 0)

    # The steps, in the order in which they were built.

    def step_open_and_leave(self):
        ways = [("q", lambda t: t.press("q"), 0), ("control-C", lambda t: t.press("\x03"), 130), ("SIGTERM", lambda t: t.signal(signal.SIGTERM), 143),
                ("SIGHUP", lambda t: t.signal(signal.SIGHUP), 129)]
        for name, leave, code in ways:
            t = self.start()
            self.at(f"the first screen, then {name}", t, "one.html", 0)
            check(PROTOCOL, f"{name}: another screen without a cursor", t.modes.get("1049") and not t.modes["25"], t.modes)
            leave(t)
            self.as_before(name, t, code)
        t = self.start(env={"PAGE_ENGINE_PANIC": "1"})
        self.at("the first screen, then a panic", t, "one.html", 0)
        t.press("j")
        t.ended()
        check(RULE, "a panic is told in one line", "the engine broke on this page" in t.line(2), t.line(2))
        self.as_before("a panic", t, 2)
        t = self.start("missing.html")
        code = t.ended()
        check(RULE, "a missing file never changes the screen", code == 2 and "no such file: missing.html" in t.line(2) and "1049" not in t.modes, (code, t.line(2)))
        t.close()
        with open(self.folder / "two.html", "rb") as page:
            t = self.start("-", stdin=page)
        self.at("a page from standard input", t, "two.html", 0)
        t.press("j")
        self.at("and its keys come from the terminal", t, "two.html", 1)
        self.quit("standard input", t)

    def step_real_pages(self):
        for name in sorted(p.name for p in (self.folder / "real").glob("*.html")):
            page = f"real/{name}"
            t = self.start(page)
            self.at(f"{name}, the first screen", t, page, 0)
            t.press("G")
            self.at(f"{name}, the end", t, page, self.pages.tall(page)[1], 1)
            self.quit(name, t)

    def step_scroll(self):
        t, most, page = self.start(), self.pages.tall("one.html")[1], VIEW - 1
        self.at("before any key", t, "one.html", 0)
        top = 0
        for name, key, step in [("j", "j", 1), ("down", "\x1b[B", 1), ("down of a keypad", "\x1bOB", 1), ("space", " ", page), ("control-D", "\x04", VIEW // 2), ("k", "k", -1),
                                ("up", "\x1b[A", -1), ("b", "b", -page), ("space again", " ", page), ("control-U", "\x15", -(VIEW // 2)), ("the wheel down", "\x1b[<65;10;10M", 3),
                                ("the wheel up", "\x1b[<64;10;10M", -3), ("ten times j at once", "j" * 10, 10), ("up past the start", "bb", -1000), ("k at the start", "k", 0)]:
            t.press(key)
            top = max(0, top + step)
            self.at(name, t, "one.html", top)
        t.press("G")
        self.at("G goes to the end", t, "one.html", most, 1)
        end = self.pages.tops(t, "one.html")
        for key in "j", " ":
            t.press(key)
            t.pump(0.6)
            check(RULE, f"{key!r} at the end stays there", self.pages.tops(t, "one.html") == end, self.pages.tops(t, "one.html"))
        t.press("g")
        self.at("g goes to the start", t, "one.html", 0)
        check(RULE, "only the pictures of the screen are kept", len(t.images) <= VIEW // 8 + 2, len(t.images))
        files = lambda: len(list(t.folder.glob("*/*")))
        check(RULE, "and only their files", t.until(lambda: files() == len(t.images), 10), (files(), len(t.images)))
        self.quit("scrolling", t)

    def step_words_for_ph(self):
        t = self.start()
        self.at("a page with words", t, "one.html", 0)
        lost = []
        for word, _, y0, _, y1 in sum(self.pages.words("one.html"), []):
            row = int((y0 + y1) / 2)
            if row < VIEW:
                _, number, line, _, _ = t.cells[row + 1, 1]
                said = t.said.get(number, [""] * 8)[line]
                if word not in said:
                    lost.append((word, row, said))
        check(RULE, "ph is told the words of each row", not lost, lost[:5])
        self.quit("words", t)

    def step_size(self):
        t = self.start()
        self.at("before the change", t, "one.html", 0)
        t.press("  j")
        old = 2 * (VIEW - 1) + 1
        self.at("somewhere in the page", t, "one.html", old)
        words = sum(self.pages.words("one.html"), [])
        first = min((i for i, w in enumerate(words) if w[2] >= old), key=lambda i: (words[i][2], words[i][1]))
        for size in (60, ROWS), (130, 25), (COLS, ROWS):
            self.pages.tall("one.html", size)
            t.resize(size)
            top = sum(self.pages.words("one.html", size), [])[first][2]
            self.at(f"at {size[0]} by {size[1]} the first line stays where it is", t, "one.html", top - (words[first][2] - old), 1)
        self.quit("a change of size", t)

    def follow(self, t, text, top=0):
        """Presses f and the letters that stand at this link."""
        t.press("f")
        t.until(lambda: labels(t), 20)
        _, x0, y0, _, y1 = self.pages.link(text)
        found = [k for k, (y, x) in labels(t).items() if y0 - 1 < y + top < y1 and abs(x - x0) <= 1]
        check(PAINTER, f"letters stand at the link {text!r}", len(found) == 1, (labels(t), y0, x0))
        t.press(found[0] if found else "\x1b")

    def click(self, t, text):
        _, x0, y0, x1, y1 = self.pages.link(text)
        x, y = int((x0 + x1) / 2) + 1, int((y0 + y1) / 2) + 1
        t.press(f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m")

    def step_links(self):
        t = self.start()
        self.at("a page with links", t, "one.html", 0)
        t.press("f")
        t.until(lambda: len(labels(t)) == 9, 20)
        check(RULE, "f puts one letter on each of the 9 links", len(labels(t)) == 9 and all(len(k) == 1 for k in labels(t)), labels(t))
        t.press("\x1b")
        self.at("escape takes them away", t, "one.html", 0)
        t.press("j")
        self.at("and the keys are back", t, "one.html", 1)
        self.follow(t, "The second page", 1)
        self.at("f opens the next page", t, "two.html", 0)
        t.press(" ")
        self.at("which scrolls", t, "two.html", VIEW - 1)
        t.press("H")
        self.at("H goes back to the page and to its place", t, "one.html", 1)
        t.press("k")
        self.at("which still scrolls", t, "one.html", 0)
        place = lambda page, first: next(words[0][2] for words in self.pages.words(page, tag="h2") if words[0][0] == first)
        self.follow(t, "deep")
        self.at("#part of another page", t, "two.html", place("two.html", "Deep"), 1)
        t.press("\x7f")
        self.at("Backspace goes back too", t, "one.html", 0)
        self.follow(t, "a part")
        self.at("#part of this page", t, "one.html", place("one.html", "The"), 1)
        t.press("H")
        self.at("and back from there", t, "one.html", 0)
        for text, *said in [("one that is missing", "no such file", "missing.html"), ("a letter", "mailto:somebody@example.com"), ("the web", "https://example.com/far?x=1"),
                            ("a picture", "png"), ("nowhere", "nowhere")]:
            self.click(t, text)
            self.says(f"a click on {text!r} says why it stays", t, *said)
            self.at(f"and the page stays after {text!r}", t, "one.html", 0)
        t.press("\x1b")
        check(RULE, "the next key clears it", t.until(lambda: "nowhere" not in t.status(), 20), t.status())
        self.click(t, "The second page")
        self.at("a click opens a page", t, "two.html", 0)
        t.press("H")
        self.at("and H goes back", t, "one.html", 0)
        t.press("H")
        self.says("H on the first page says so", t, "no page before")
        # Nobody writes into this pipe, so opening it never ends.
        self.click(t, "one that never comes")
        t.pump(1)
        t.press("\x03")
        self.as_before("control-C while a page loads", t, 130)

    def step_many_links(self):
        t = self.start("many.html")
        self.at("a page with 60 links", t, "many.html", 0)
        t.press("f")
        t.until(lambda: len(labels(t)) == 60, 20)
        found = labels(t)
        check(RULE, "60 links have labels of two letters", len(found) == 60 and {len(k) for k in found} == {2}, found)
        t.press(max(found, default=""))
        self.at("and the last one opens", t, "two.html", 0)
        self.quit("many links", t)

    def step_status(self):
        Web.asked.clear()
        t = self.start()
        self.says("the status line names the page and what it has", t, "Page & one", "script", "form", "3 left out")
        check(RULE, "it does not name what the page has not", "video" not in t.status(), t.status())
        check(RULE, "the window has the title of the page", t.title == "Page & one", t.title)
        check(RULE, "nothing came from the web", not Web.asked, Web.asked)
        self.click(t, "one that is missing")
        self.says("an error", t, "no such file")
        seen = {c for x in range(1, COLS + 1) for c in t.cells[ROWS, x][1:]}
        ours = {look.NEON, look.DEEP, look.TEXT, look.DIM, look.ERROR, None}
        check(RULE, "the status line has the colours of phactory", look.NEON in seen and look.ERROR in seen and seen <= ours, seen - ours)
        self.quit("the status line", t)
        t = self.start("hostile.html")
        self.at("a page with control characters in its title", t, "hostile.html", 0)
        check(PROTOCOL, "they do not reach the terminal", not t.unknown and "owned" in t.title, (t.unknown, t.title))
        t.press("f")
        t.until(lambda: labels(t), 20)
        t.press(min(labels(t), default=""))
        self.says("nor do those of an address", t, "no such file")
        self.quit("a hostile page", t)
        t = self.start(self.site + "/gone.html")
        self.says("an address that is typed is opened, and the status line has its error", t, "Not here", "404")
        t.press("f")
        t.until(lambda: labels(t), 20)
        t.press(min(labels(t), default=""))
        self.says("a page from the web opens no file", t, "file:///etc/hosts")
        self.quit("an address", t)

    def step_far(self):
        server = Server(("127.0.0.1", 0), Far)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        address = f"127.0.0.1:{server.server_address[1]}/page"
        has = lambda t, colour: int.from_bytes(bytes((*colour, 255)), sys.byteorder) in memoryview(t.screen() or b"").cast("I")
        page, sheet, last = (Far.waits.setdefault(name, threading.Event()) for name in ("page", "far.css", "last.png"))
        t = self.start(address)
        self.says("the last line says what is loading, for an address without http", t, "loading", address)
        ink = {t.cells[ROWS, x][1:] for x in range(2, 9)}
        check(RULE, "it has the colours of phactory", ink == {(look.NEON, look.DEEP)}, ink)
        page.set()
        self.says("the page is there before its style sheet and a picture", t, "Far away", "loading")
        check(RULE, "and is drawn", t.until(lambda: has(t, (255, 255, 255)), 20) and not has(t, (0, 0, 255)))
        sheet.set()
        check(RULE, "the style sheet comes in later", t.until(lambda: has(t, (0, 0, 255)), 20))
        self.says("and one picture is still on its way", t, "1 loading")
        t.press("/word\rn")
        self.says("a search while it loads", t, "2 of 2")
        last.set()
        check(RULE, "the last picture comes in by itself", t.until(lambda: "loading" not in t.status(), 20), t.status())
        self.says("and the match stays marked", t, "2 of 2")
        t.resize((80, 30))
        t.until(lambda: t.screen() is not None, 20)
        check(RULE, "each file is fetched once, also after a change of size", len(Far.asked) == 15 and set(Far.asked.values()) == {1}, Far.asked)
        check(RULE, "15 files share at most 6 connections", Far.opened[0] <= 6, Far.opened)
        self.quit("a page from far away", t)
        for name, pictures in ("pictures", True), ("words only", False):
            sheet.clear()
            t = self.start(address, pictures=pictures)
            self.says(f"{name}: without its style sheet", t, "1 loading")
            t.press("50%")
            t.pump(0.5)
            t.press("/row 1\r")
            self.says(f"{name}: a search", t, "of 111")
            t.pump(0.5)
            old = first_row(t)
            t.press("1")
            t.pump(0.3)
            sheet.set()
            self.says(f"{name}: with it, and without the matches that it hides", t, "of 55")
            new = first_row(t)
            check(RULE, f"{name}: the place stays, though every second row is gone", old > 10 and abs(new - old) <= 1, (old, new))
            t.press("0G")
            check(RULE, f"{name}: a number that was begun before goes on", t.until(lambda: first_row(t) < 10, 5), (first_row(t), t.status()))
            self.quit(name, t)
        page.clear()
        t = self.start(address)
        self.says("it loads again", t, "loading")
        self.quit("q while it loads", t)
        page.set()
        server.shutdown()

    def step_chain(self):
        server = Server(("127.0.0.1", 0), Chain)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        t = self.start(f"http://127.0.0.1:{server.server_address[1]}/")
        self.says("style sheets without end: the page is there", t, "Chain")
        t.until(lambda: False, 33)
        count = len(Chain.asked)
        t.until(lambda: False, 3)
        check(RULE, "after 30 seconds no more is asked for", 10 < count == len(Chain.asked), (count, len(Chain.asked)))
        self.quit("a chain", t)
        server.shutdown()

    def marked(self, t, top, where):
        """Whether the pixels that are not those of the page stand around this place, and are neon."""
        (tall, _), screen, stride, neon = self.pages.tall("one.html"), t.screen(), COLS * CELL[0] * 4, 0
        x0, y0, x1, y1 = where[0] * CELL[0] - 8, (where[1] - top) * CELL[1] - 8, where[2] * CELL[0] + 8, (where[3] - top) * CELL[1] + 8
        for y in range(VIEW * CELL[1]) if screen else []:
            ours = screen[y * stride:(y + 1) * stride]
            if tall.startswith(ours, (top * CELL[1] + y) * stride):
                continue
            theirs = tall[(top * CELL[1] + y) * stride:][:stride]
            for x in range(COLS * CELL[0]):
                pixel = ours[x * 4:x * 4 + 3]
                if pixel != theirs[x * 4:x * 4 + 3]:
                    if not (x0 <= x <= x1 and y0 <= y <= y1):
                        return False
                    neon += pixel == bytes(look.NEON)
        return neon > 100

    def step_search(self):
        t = self.start()
        self.at("a page to search", t, "one.html", 0)
        words = sum(self.pages.words("one.html"), [])
        wa, fall, second = (next(w for w in words if w[0].startswith(start)) for start in ("wa", "fall", "waterfall"))
        t.press("/")
        self.says("the slash waits for words", t, "/")
        t.press("WATEX")
        self.says("what is typed stands in the status line", t, "/WATEX")
        t.press("\x7fRFALL")
        self.says("Backspace takes a letter away", t, "/WATERFALL")
        t.press("\r")
        check(PAINTER, "a match over three elements is marked in neon", t.until(lambda: self.marked(t, 0, (wa[1], wa[2], fall[3], fall[4])), 20), t.status())
        self.says("and counted", t, "1 of 2")
        t.press("n")
        self.says("n goes to the next", t, "2 of 2")
        tops = [top for top in range(max(0, int(second[4]) - VIEW), int(second[2]) + 1)]
        # The status line has no mark, so the first row of the screen tells how far it is scrolled.
        row = COLS * CELL[0] * CELL[1] * 4
        top = lambda: [n for n in tops if t.screen() and self.pages.tall("one.html")[0].startswith(t.screen()[:row], n * row)]
        check(PAINTER, "which is on the screen and marked", t.until(lambda: any(self.marked(t, n, second[1:]) for n in top()), 90), (t.status(), top()))
        t.press("n")
        self.says("and round to the first", t, "1 of 2")
        t.press("N")
        self.says("N goes the other way", t, "2 of 2")
        t.press("/nothing like it\r")
        self.says("what is not there is told", t, "not found", "nothing like it")
        t.press("g/zzz\x1b")
        t.pump(0.5)
        t.press("j")
        self.at("escape leaves the search, and the marks are gone", t, "one.html", 1)
        self.quit("searching", t)

    def step_movement(self):
        t = self.start()
        self.at("before it moves", t, "one.html", 0)
        (tall, _), size, strips, take = self.pages.tall("one.html"), 8 * COLS * CELL[0] * CELL[1] * 4, {}, t.command

        def know():
            for number, raw in t.images.items():
                if number not in strips:
                    strips[number] = next((n for n in range(20) if tall.startswith(raw, n * size)), None)

        def command(c):
            take(c)
            know()
        know()
        t.command = command
        t.frames.clear()
        t.press(" ")
        self.at("space moves by a page", t, "one.html", VIEW - 1)
        seen = [strips[cell[1]] * 8 + cell[2] for cell in t.frames]
        check(RULE, "it passes what lies between, and never goes back", len(set(seen)) > 2 and seen == sorted(seen), seen)
        t.press("  j")
        self.at("keys during a movement count from where it goes", t, "one.html", 3 * (VIEW - 1) + 1)
        self.quit("moving", t)

    def step_vim(self):
        """The keys that somebody who knows Vim or less tries. None of them may do nothing without a word."""
        t, most, page = self.start(), self.pages.tall("one.html")[1], VIEW - 1
        self.at("before any key", t, "one.html", 0)
        top = 0
        for name, key, step in [("control-F", "\x06", page), ("control-B", "\x02", -page), ("page down", "\x1b[6~", page), ("page up", "\x1b[5~", -page), ("control-E", "\x05", 1),
                                ("Return", "\r", 1), ("control-Y", "\x19", -1), ("d", "d", VIEW // 2), ("u", "u", -(VIEW // 2)), ("10j", "10j", 10), ("3k", "3k", -3), ("2 pages", "2 ", 2 * page)]:
            t.press(key)
            top = max(0, top + step)
            self.at(name, t, "one.html", top)
        for name, key, top in [("Home", "\x1b[H", 0), ("End", "\x1b[F", most), ("Home of another terminal", "\x1b[1~", 0), ("End of another terminal", "\x1b[4~", most), ("gg", "gg", 0),
                               ("a number and G", "12G", 11), ("a share of the page", "50%", most // 2), (":1", ":1\r", 0)]:
            t.press(key)
            self.at(name, t, "one.html", top, 1)
        t.press("w")
        self.says("a key that does nothing says so", t, "w", "?")
        t.press("?")
        self.says("? names the keys", t, "j k", "links and folds", "q")
        t.press(":nothing\r")
        self.says("so does a command that is not there", t, "nothing")
        for name, key in (":q", ":q\r"), ("ZZ", "ZZ"):
            t.press(key)
            self.as_before(name, t, 0)
            t = self.start("two.html") if key[0] == ":" else t
        t = self.start("many.html")
        self.at("a page that fits", t, "many.html", 0)
        t.press("j")
        self.says("says why it does not move", t, "whole page")
        self.quit("a page that fits", t)
        t = self.start(pictures=False)
        self.says("without pictures the last line says so", t, "words only")
        heading = lambda: t.line(1).strip()
        t.press("}")
        check(PLAIN, "} goes to the next heading", t.until(lambda: heading() == "The part"), heading())
        t.press("{")
        check(PLAIN, "{ goes to the one before", t.until(lambda: heading() == "First page"), heading())
        self.quit("headings", t)

    def step_folded(self):
        for pictures in True, False:
            how = "in the picture" if pictures else "in words"
            t = self.start("folded.html", pictures=pictures)
            told = lambda: [t.said.get(c[1], [""] * 8)[c[2]] for y in range(1, ROWS) if (c := t.cells.get((y, 1))) and c[0] == PLACE]
            shown = lambda: "\n".join(told() if pictures else t.rows())
            t.until(lambda: "The title" in shown(), 20)
            check(RULE, f"a folded part is closed at first, {how}", "The title" in shown() and "secret" not in shown(), shown()[:200])
            t.press("f")
            t.until(lambda: len(labels(t)) == 2, 20)
            check(RULE, f"its title gets a letter as a link does, {how}", len(labels(t)) == 2, labels(t))
            t.press("a")
            check(RULE, f"the letter opens it, {how}", t.until(lambda: "secret" in shown() and "deeper" not in shown(), 20), shown()[:200])
            t.press("f")
            t.until(lambda: len(labels(t)) == 3, 20)
            t.press("b")
            check(RULE, f"a part in a part opens too, {how}", t.until(lambda: "deeper" in shown(), 20), shown()[:200])
            t.press("fa")
            check(RULE, f"the same letter closes it, {how}", t.until(lambda: "secret" not in shown() and "The title" in shown(), 20), shown()[:200])
            self.quit(f"folded parts {how}", t)
            t = self.start("untitled.html", pictures=pictures)
            check(RULE, f"a part without a title says that it is there, {how}", t.until(lambda: "Details" in shown() and "secret" not in shown(), 20), shown()[:200])
            t.press("f")
            check(RULE, f"it gets a letter too, {how}", t.until(lambda: len(labels(t)) == 1, 20), labels(t))
            t.press("a")
            check(RULE, f"the letter opens it, without a title {how}", t.until(lambda: "secret" in shown(), 20), shown()[:200])
            t.press("fa")
            check(RULE, f"and closes it again, without a title {how}", t.until(lambda: "secret" not in shown(), 20), shown()[:200])
            self.quit(f"a part without a title {how}", t)
        # Each child once looked through all the others for a title, which grows with the square of their number.
        (self.folder / "long.html").write_text("<!doctype html><title>Long</title><details open>" + "<p>w" * 40000 + "</details>")
        # Started without the picture of our painter, which would take longer than what is asked here.
        t = Terminal(self.folder, [self.engine, "long.html"], pictures=False)
        check(RULE, "a long part without a title opens soon", t.until(lambda: "words only" in t.status(), 10), t.status())
        self.quit("a long part", t)
        said = self.pages.program.run("text", str(self.folder / "folded.html")) or ""
        check(RULE, "text prints what folds", "secret" in said and "deeper" in said, said)

    def step_skipped(self):
        t = self.start("framed.html")
        self.says("a page in the page is named as skipped", t, "frame")
        self.quit("a page in the page", t)

    def step_no_pictures(self):
        t = self.start(pictures=False)
        plain = (self.pages.program.run("text", str(self.folder / "one.html")) or "").split()
        t.until(lambda: "First page" in t.line(1))
        rows = t.rows()
        shown = " ".join(rows).split()
        check(PLAIN, "without pictures the page comes as text", len(shown) > 100 and shown == plain[:len(shown)], (shown[:8], plain[:8]))
        check(PROTOCOL, "and no picture is sent", not t.images and not t.said and not t.unknown, t.unknown[:3])
        t.press("j")
        check(PLAIN, "j", t.until(lambda: t.rows()[:-1] == rows[1:]), t.rows()[:2])
        t.press("k ")
        check(PLAIN, "space", t.until(lambda: t.rows()[0] == rows[-1]), t.rows()[:2])
        t.press("G")
        check(PLAIN, "G", t.until(lambda: "The end" in t.rows()[-1]), t.rows()[-3:])
        t.press("gG/WATERFALL\r")
        self.says("a search", t, " of 2")
        there = lambda: [y for y in range(1, ROWS) if "waterfall" in t.line(y) and any(t.cells[y, x][1:] == (look.NEON, look.DEEP) for x in range(1, COLS + 1))]
        check(RULE, "which is marked", t.until(there), t.rows()[:3])
        t.press("\x1b")
        t.pump(0.5)
        t.press("g")
        check(PLAIN, "g", t.until(lambda: t.rows() == rows), t.rows()[:2])
        t.press("f")
        t.until(lambda: len(labels(t)) == 9, 20)
        check(RULE, "f puts a letter on each link", len(labels(t)) == 9, labels(t))
        by_place = sorted(labels(t), key=lambda k: labels(t)[k]) or ["", ""]
        t.press(by_place[0])
        check(PLAIN, "and the first one opens", t.until(lambda: t.line(1) == "Second page"), t.rows()[:2])
        t.press("H")
        check(PLAIN, "H goes back", t.until(lambda: t.rows() == rows), t.rows()[:2])
        t.press("f" + by_place[1])
        check(PLAIN, "#part goes there", t.until(lambda: t.line(1) == "The part"), t.rows()[:2])
        t.resize((50, 20))
        check(PLAIN, "a change of size keeps the first line", t.until(lambda: t.line(1) == "The part" and "form" in t.status()), t.rows()[:2])
        self.quit("the text view", t)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--only", default="")
    o = ap.parse_args()
    from PIL import Image
    (HERE / "tmp").mkdir(exist_ok=True)
    server = Server(("127.0.0.1", 0), Web)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    site = f"http://127.0.0.1:{server.server_address[1]}"
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = pathlib.Path(folder).resolve()
        for name, text in ("one.html", ONE.replace("WEB", site)), ("two.html", TWO), ("many.html", MANY), ("folded.html", FOLDED), ("untitled.html", UNTITLED), ("framed.html", FRAMED), ("hostile.html", HOSTILE):
            (folder / name).write_text(text)
        Image.linear_gradient("L").convert("RGB").save(folder / "picture.png")
        Image.new("RGB", (40, 40), (255, 0, 0)).save(folder / "red.png")
        Far.picture = (folder / "red.png").read_bytes()
        os.mkfifo(folder / "pipe.html")
        for pages in "docs/walkthrough/pages", ".github/adrs/001-page-engine/research/spikes/real-pages/reports":
            shutil.copytree(HERE / pages, folder / "real", dirs_exist_ok=True)
        checks = Checks(os.path.abspath(o.engine), folder, site)
        for name in [n for n in vars(Checks) if n.startswith("step_") and o.only in n]:
            before, start = len(WRONG), time.time()
            try:
                getattr(checks, name)()
            except Exception as error:  # so that one step that breaks does not hide the others
                # What comes behind it in the step is not asked, so it is no case, which could be known and hide those.
                WRONG.append(name)
                print(f"no result: {name}: {error!r}"[:600], flush=True)
            print(f"{name[5:].replace('_', ' ')}: {len(WRONG) - before} wrong, {time.time() - start:.0f} seconds", flush=True)
        checks.pages.program.stop()
    print("\n".join(f"{n} checks by {truth}" for truth, n in COUNT.items()) + f"\n{len(WRONG)} wrong")
    return bool(WRONG)


if __name__ == "__main__":
    sys.exit(main())
