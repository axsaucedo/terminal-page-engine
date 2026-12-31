"""Held checks for phase 7b: the pane, driven by real key presses in a real pseudo-terminal.

  pane.py [--engine CMD] [--fails] [GROUP ...]

Groups: real, keys, cases, safe, look, text, and "open", which holds what only my reading of the documents says. No group: all but "open".
Terminal below plays the terminal. It puts together what a person sees: characters with their colours, and pictures from files and placeholders.
It answers questions as ph does ("yes"), only the last one ("no"), never ("silent"), or all but the size of a cell ("ioctl").
Every check names its source of truth: live Chromium at the same width, look.py for colours and movement, or only our own rule (ADR-002).
Pages with a ruler have one colour for each 16 pixels at the left edge, so a screen says exactly how far the page is scrolled.
A check counts only if the program has opened a pane, so a program that is missing, or prints and ends, gets nothing there.
"""
import argparse, base64, codecs, collections, contextlib, fcntl, io, os, pty, re, select, shlex, shutil, signal, struct, subprocess, sys, termios, time, unicodedata, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path[:0] = [ROOT + "/suite", ROOT + "/.github/adrs/001-page-engine/research/spikes/pane"]
from PIL import Image
import reference
from engine import DEFAULT, MAIN, ended, serve
from look import BLOCKED, DEEP, DIM, DONE, ERROR, NEON, SPAN, TEXT, field, ink, table
from show import MARKS, PLACE

DIR = ROOT + "/tmp/pane"
CHROMIUM, LOOK, OWN = "live Chromium", "look.py", "own rule"
FIELD = {field(n) for n in range(SPAN)}
GROUND = (1, 2, 3)  # of the terminal: no page has it
PIECES = re.compile(r"\x1b([_P\]^X])(.*?)(?:\x1b\\|\x07)|\x1b\[([?<=>]?)([\d;:]*)([ !\"'$]?)([@-~])|\x1b([ -/]*)([0-OQ-WYZ\\\x60-~])|([\x00-\x1a\x1c-\x1f\x7f-\x9f])|([^\x00-\x1f\x7f-\x9f]+)", re.S)


class Terminal:
    def __init__(self, page, size=(100, 30), cell=(8, 16), mode="yes", neon=False, keys=True):
        self.size, self.cell, self.mode, self.neon = size, cell, mode, neon
        self.cells, self.at, self.fg, self.bg, self.modes, self.title = {}, [1, 1], None, None, {"25": True}, None
        self.images, self.part, self.files, self.wrong, self.frames, self.said, self.raw = {}, None, set(), [], [], [], b""
        self.asked = None  # how it was told to end
        self.opened, self.code, self.slow, self.rest, self.everything, self.decoder = False, None, 0, "", "", codecs.getincrementaldecoder("utf-8")("replace")
        self.folder = f"{DIR}/temp"
        shutil.rmtree(self.folder, ignore_errors=True)
        os.makedirs(self.folder)
        self.fd, self.theirs = pty.openpty()
        self.set_size()
        self.before = termios.tcgetattr(self.fd)
        env = {k: v for k, v in os.environ.items() if k != "PH_PANE"} | {"TERM": "xterm-256color", "TMPDIR": self.folder} | ({"PH_PANE": "check"} if neon else {})
        try:
            self.process = subprocess.Popen([*shlex.split(ARGS.engine), page], stdin=self.theirs if keys else subprocess.DEVNULL, stdout=self.theirs, stderr=self.theirs, env=env, cwd=ROOT,
                                            start_new_session=True, preexec_fn=lambda: fcntl.ioctl(1, termios.TIOCSCTTY, 0))
        except OSError:
            self.process = None
        self.wait(lambda: self.opened and (self.images or self.status().strip()), 40)

    def set_size(self):
        cols, rows = self.size
        wide, high = self.cell if self.mode == "ioctl" else (0, 0)  # ph says 0 by 0 pixels
        fcntl.ioctl(self.theirs, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, cols * wide, rows * high))

    # --- what a person does ---

    def press(self, keys, until=None):
        """Waits for a state, or only until nothing moves any more. Returns the time of the key press."""
        start, self.frames = time.perf_counter(), []
        self.send(keys)
        self.wait(until, 15) if until else self.wait(lambda: self.raw, 2, False)
        return start

    def send(self, keys):
        with contextlib.suppress(OSError):  # the program has ended
            os.write(self.fd, keys.encode())

    def resize(self, *size):
        self.size, self.cells = size, {}  # what a terminal keeps of the old picture is its own affair
        if self.process and self.process.poll() is None:
            self.set_size()
        self.wait(lambda: self.status().strip())

    def wait(self, until, seconds=15, needed=True):
        """Until it is so, and then until nothing has come for a while. A program that is late three times waits less, or a wrong one takes an hour."""
        end, self.raw = time.time() + (seconds if self.slow < 3 else 2), b""
        while not (done := until()) and time.time() < end and self.pump(.1):
            pass
        self.slow += needed and not done
        quiet = time.time()
        while time.time() - quiet < .35 and time.time() < end + 5:
            size = len(self.raw)
            if not self.pump(.05):
                break
            quiet = time.time() if len(self.raw) > size else quiet

    def pump(self, seconds):
        """False if the program has ended and all it wrote is read."""
        if self.process is None:
            return False
        if select.select([self.fd], [], [], seconds)[0] and (data := os.read(self.fd, 1 << 18)):  # nothing to read means that the program has ended
            text = self.decoder.decode(data)
            self.raw += data
            self.everything = (self.everything + text)[-300_000:]
            self.take(text)
            return True
        time.sleep(.01)
        self.code = self.process.poll()
        return self.code is None

    def quit(self, how="q"):
        """The exit code, or None if it goes on."""
        self.asked = how
        if self.process and self.process.poll() is None:
            self.process.send_signal(how) if isinstance(how, int) else self.send(how)
        end = time.time() + 15
        while self.pump(.1) and time.time() < end:
            pass
        return self.code

    def close(self, *right):
        """Says so if the program did not end as it should. Only a check that wants another end than that of its key names it."""
        if self.asked is None:  # one that hangs does not hear this
            self.press("\x1b"), self.quit()
        number = {"q": 0, "\x03": signal.SIGINT}.get(self.asked, self.asked)
        ended("pane", "timeout" if self.code is None else self.code, *(right or ((128 + number, -number) if number else (0,))), said=self.everything)
        if self.process and self.process.poll() is None:
            os.killpg(self.process.pid, signal.SIGKILL)
            self.process.wait()
        os.close(self.fd)
        os.close(self.theirs)

    # --- what it understands ---

    def take(self, text):
        self.rest += text
        end = 0
        for m in PIECES.finditer(self.rest):
            if m.start() != end:  # the rest of a sequence has not come yet
                break
            end = m.end()
            if m[1]:
                self.string(m[1], m[2])
            elif m[6]:
                self.control(m[3], m[4], m[6])
            elif m[9]:
                y, x = self.at
                self.at = {"\n": [min(y + 1, self.size[1]), x], "\r": [y, 1], "\b": [y, max(1, x - 1)]}.get(m[9], self.at)
                if m[9] not in "\n\r\b\t\x07":
                    self.wrong.append(f"control character {m[9]!r}")
            elif m[10]:
                self.write(m[10])
        self.rest = self.rest[end:]
        self.frame()

    def write(self, text):
        for c in text:
            y, x = self.at
            if unicodedata.combining(c) or c in (chr(0x200D), chr(0xFE0F)):
                if old := self.cells.get((y, x - 1)):
                    self.cells[y, x - 1] = (old[0] + c, *old[1:])
                continue
            if x > self.size[0]:
                y, x = min(y + 1, self.size[1]), 1
            self.cells[y, x] = (c, self.fg, self.bg)
            wide = unicodedata.east_asian_width(c) in "WF"
            if wide:
                self.cells[y, x + 1] = ("", self.fg, self.bg)
            self.at = [y, x + 1 + wide]

    def control(self, mark, numbers, letter):
        n = [int(p or 0) for p in re.split("[;:]", numbers)]
        first, (y, x), (cols, rows) = max(1, n[0]), self.at, self.size
        if letter in "hl" and mark == "?":
            self.modes |= dict.fromkeys(numbers.split(";"), letter == "h")
            self.opened |= bool(self.modes.get("1049"))
            if "2026" in numbers and letter == "l":
                self.frame()
        elif letter == "m" and not mark:
            self.colour(n)
        elif letter in "ABCDEFGHfd" and not mark:
            to = {"A": [y - first, x], "B": [y + first, x], "C": [y, x + first], "D": [y, x - first], "E": [y + first, 1], "F": [y - first, 1], "G": [y, first], "d": [first, x]}.get(letter, [first, n[1] if len(n) > 1 else 1])
            self.at = [min(max(1, to[0]), rows), min(max(1, to[1]), cols)]
        elif letter in "JKX":
            here = (y - 1) * cols + x  # the cells in reading order
            line = (y - 1) * cols + 1, y * cols
            low, high = (here, here + first - 1) if letter == "X" else [(here, line[1] if letter == "K" else rows * cols), (line[0] if letter == "K" else 1, here), line if letter == "K" else (1, rows * cols)][min(n[0], 2)]
            self.cells |= {((i - 1) // cols + 1, (i - 1) % cols + 1): (" ", None, self.bg) for i in range(low, high + 1)}
        elif letter == "t" and n[0] == 16:
            self.answer("\x1b[6;%d;%dt" % self.cell[::-1], "yes")
        elif letter == "c" and not mark:
            self.answer("\x1b[?62;4c", "yes", "no", "ioctl")
        elif letter in "STLM@Pr" and not mark and numbers not in ("", f"1;{rows}"):
            self.wrong.append(f"this terminal does not know CSI {numbers}{letter}, so it shows the wrong thing")

    def answer(self, text, *modes):
        if self.mode in modes:
            os.write(self.fd, text.encode())

    def colour(self, n):
        while n:
            c = n.pop(0)
            if c in (38, 48):
                value = tuple(n[1:4]) if n[:1] == [2] else ("palette", *n[1:2])
                del n[:4 if n[:1] == [2] else 2]
                self.fg, self.bg = (value, self.bg) if c == 38 else (self.fg, value)
            elif c in (0, 39, 49):
                self.fg, self.bg = None if c != 49 else self.fg, None if c != 39 else self.bg
            elif c == 7 or 30 <= c <= 47 or 90 <= c <= 107:
                self.fg = ("palette", c)

    def string(self, kind, body):
        if kind == "]" and body[:2] in ("0;", "2;"):
            self.title = body[2:]
        elif kind == "_" and body.startswith("ph;"):
            self.said.append(body.split(";", 2)[-1])
        elif kind == "_" and body[:1] == "G":
            self.picture(*body[1:].partition(";")[::2])

    def picture(self, head, data):
        keys = dict(k.split("=", 1) for k in head.split(",") if "=" in k)
        number = int(keys.get("i", 0))
        if keys.get("a") == "q":
            return self.answer(f"\x1b_Gi={number};OK\x1b\\", "yes", "ioctl")
        if keys.get("a") == "d":
            for n in [number] if keys.get("d", "a") in "iI" else list(self.images):
                self.images.pop(n, None)
            return
        if self.mode not in ("yes", "ioctl"):
            self.wrong.append("a picture for a terminal that shows none")
        if keys.get("a") == "p":
            if number in self.images:
                self.images[number][1].update(keys)
            return
        if "a" in keys or not self.part:
            self.part = keys, []
        self.part[1].append(data)
        if keys.get("m") == "1":
            return
        (keys, parts), self.part, path = self.part, None, None
        number = int(keys.get("i", 0))
        try:
            raw = base64.b64decode("".join(parts))
            if keys.get("t", "d") == "f":
                path = raw.decode()
                self.files.add(path)
                with open(path, "rb") as f:
                    raw = f.read()
            elif keys.get("t", "d") != "d" or keys["a"] == "T" and keys.get("U") != "1":
                raise ValueError("ph refuses temporary files, shared memory and pictures placed at the cursor")
            raw = zlib.decompress(raw) if keys.get("o") == "z" else raw
            form = {"24": "RGB", "32": "RGBA"}.get(keys.get("f", "32"))
            image = Image.frombytes(form, (int(keys["s"]), int(keys["v"])), raw) if form else Image.open(io.BytesIO(raw))
            over = Image.new("RGB", image.size, GROUND)
            over.paste(image, (0, 0), image.convert("RGBA"))
            self.images[number] = [over, keys, path]
        except (OSError, ValueError, KeyError, zlib.error) as error:
            self.wrong.append(f"picture {number}: {error}")

    # --- what a person sees ---

    def spot(self, y, x):
        """The picture number, row and column a placeholder stands for, or None. What it does not say, it takes from the cell before it."""
        cell, steps = self.cells.get((y, x)), 0
        if not cell or cell[0][:1] != PLACE or not isinstance(cell[1], tuple) or cell[1][0] == "palette":
            return None
        ink_ = cell[1]
        while cell[0] == PLACE and (before := self.cells.get((y, x - steps - 1))) and before[0][:1] == PLACE and before[1] == ink_:
            cell, steps = before, steps + 1
        row, column, high = ([MARKS.index(ord(c)) for c in cell[0][1:] if ord(c) in MARKS] + [0, 0, 0])[:3]
        return high << 24 | ink_[0] << 16 | ink_[1] << 8 | ink_[2], row, column + steps

    def source(self, number):
        """A picture in the size of its cells."""
        if number not in self.images:
            return None
        image, keys, _ = self.images[number]
        size = int(keys.get("c", 0)) * self.cell[0] or image.width, int(keys.get("r", 0)) * self.cell[1] or image.height
        if image.size != size:
            image = self.images[number][0] = image.resize(size)
        return image

    def screen(self):
        (w, h), out = self.cell, Image.new("RGB", (self.size[0] * self.cell[0], self.size[1] * self.cell[1]), GROUND)
        for y in range(1, self.size[1] + 1):
            x = 1
            while x <= self.size[0]:
                at, run = self.spot(y, x), 1
                cell = self.cells.get((y, x))
                if at:
                    while (more := self.cells.get((y, x + run))) and more[:2] == (PLACE, cell[1]):
                        run += 1
                    if image := self.source(at[0]):
                        out.paste(image.crop((at[2] * w, at[1] * h, (at[2] + run) * w, at[1] * h + h)), ((x - 1) * w, (y - 1) * h))
                elif cell and cell[2]:
                    out.paste(cell[2], ((x - 1) * w, (y - 1) * h, x * w, y * h)) if cell[2][0] != "palette" else None
                x += run
        return out

    def row(self, y):
        return "".join(self.cells.get((y, x), " ")[0] for x in range(1, self.size[0] + 1))

    def status(self):
        return self.row(self.size[1])

    def words(self):
        return [self.row(y).rstrip() for y in range(1, self.size[1])]

    def top(self):
        """What the ruler says at the first row: (page, row of 16 pixels)."""
        at = self.spot(1, 2)
        image = at and self.source(at[0])
        if not image or at[2] * self.cell[0] + 2 >= image.width or at[1] * self.cell[1] >= image.height:
            return None
        r, g, b = image.getpixel((at[2] * self.cell[0] + 2, at[1] * self.cell[1] + self.cell[1] // 2))
        return (b, g // 16 * 16 + r // 16) if r % 16 == g % 16 == 8 else None

    def frame(self):
        top = self.top()
        if top and (not self.frames or self.frames[-1][1] != top):
            self.frames.append((time.perf_counter(), top))

    def neon_near(self, x, y, wide=0):
        """Whether a cell or a picture shines at a place of the screen, given in pixels. The status line does not count."""
        own, (w, h), last = {NEON, DEEP} if self.neon else FIELD | {DEEP}, self.cell, self.size[1]
        if not 0 <= y < (last - 1) * h:
            return False
        for r in range(y // h, min(last, y // h + 3)):
            for c in range(x // w, (x + wide) // w + 3):
                if (cell := self.cells.get((r, c))) and cell[0][:1] != PLACE and own & set(cell[1:]):
                    return True
        box = self.screen().crop((max(0, x - 4), max(0, y - 4), x + wide + 4, min(y + 24, (last - 1) * h)))
        return sum(n for n, c in box.getcolors(1 << 20) if c in own) >= 10

    def label(self, x, y):
        """The letters that stand in cells at the start of a link."""
        for r in y // self.cell[1] + 1, y // self.cell[1] + 2, y // self.cell[1]:
            line = ""
            for i in range(1, self.size[0] + 1):
                letter, *colours = self.cells.get((r, i), (" ",))
                line += letter if re.fullmatch("[A-Za-z]", letter) and {NEON, DEEP, *FIELD} & set(colours) else " "
            near = [m for m in re.finditer(r"\w{1,2}", line) if abs(m.start() - x // self.cell[0]) <= 3]
            if near and r < self.size[1]:
                return min(near, key=lambda m: abs(m.start() - x // self.cell[0]))[0]
        return ""


# --- live Chromium ---

class Truth:
    """A page as Chromium shows it in a window of this size: its picture, and where words, links and marked elements stand, in pixels of the screen."""
    def __init__(self, browser, page, size, cell):
        scale = 2 if cell[1] >= 24 else 1  # the ADRs are silent. My reading: so high a cell is on a screen with two pixels for a point
        context = browser.new_context(java_script_enabled=False, device_scale_factor=scale, viewport={"width": size[0] * cell[0] // scale, "height": max(1, size[1] - 1) * cell[1] // scale})
        tab = context.new_page()
        tab.goto(page if "://" in page else "file://" + page)
        whole = Image.open(io.BytesIO(tab.screenshot(full_page=True))).convert("RGB")
        self.image = whole.crop((0, 0, size[0] * cell[0], whole.height))  # what is wider than the window cannot be reached
        found = tab.evaluate("""scale => { const range = document.createRange(), walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT), words = [];
          const at = r => [r.x, r.y + scrollY, r.width].map(n => Math.floor(n * scale));
          while (walk.nextNode()) for (const m of walk.currentNode.data.matchAll(/\\w+/g)) { range.setStart(walk.currentNode, m.index); range.setEnd(walk.currentNode, m.index + m[0].length); const r = range.getClientRects()[0]; if (r && r.width) words.push([m[0], ...at(r)]); }
          return {words, links: [...document.links].filter(a => a.getClientRects().length).map(a => [a.getAttribute('href'), ...at(a.getClientRects()[0])]), ids: Object.fromEntries([...document.querySelectorAll('[id]')].map(e => [e.id, at(e.getBoundingClientRect())])), text: document.body.innerText}; }""", scale)
        self.words, self.links, self.ids, self.text, self.cell = found["words"], found["links"], found["ids"], found["text"], cell
        self.view, self.rows = max(1, size[1] - 1), -(-self.image.height // cell[1])
        self.last = max(0, self.rows - self.view)
        context.close()

    def find(self, word):
        return [w[1:] for w in self.words if word.lower() in w[0].lower()]

    def link(self, href, n=0):
        return [link[1:] for link in self.links if link[0] == href][n]

    def plain(self, top):
        """Points of the window with one colour all around them, as (x, y, colour)."""
        shown = self.image.crop((0, top * self.cell[1], self.image.width, min(self.image.height, (top + self.view) * self.cell[1])))
        near = lambda x, y: shown.crop((x - 6, y - 6, x + 7, y + 7)).getcolors(1)
        return [(x, y, c[0][1]) for y in range(8, shown.height - 8, 13) for x in range(8, shown.width - 8, 17) if (c := near(x, y))]


def needs():
    """The pages and sizes that each group is held against. All are taken from Chromium at once, so that it is free again before a terminal starts."""
    book, reports = f"{MAIN}/tmp/refs/pages/rust-book/index.html", [f"{DIR}/pages/reports/report-{n}.html" for n in ("plain", "tests")]
    return {"real": [(book, (100, 30)), (book, (80, 24))] + [(r, (90, 12)) for r in reports],
            "keys": [(own("harbour"), (100, 30), (16, 32)), (own("second"), (100, 30), (16, 32)), (own("flow"), (100, 30)), (own("flow"), (70, 20))],
            "cases": [(own(n), (100, 30)) for n in ("harbour", "web", "empty", "many", "wide")] + [(own("harbour"), (20, 5)), (own("harbour"), (400, 110), (4, 8))],
            "text": [(own("story"), (60, 20))]}


def truth(page, size=(100, 30), cell=(8, 16)):
    return SEEN[page, size, cell]


def coloured(t, page, top=0):
    """What is wrong with the colours of plain areas, or nothing. The ground and the rest are judged apart, or a white screen would be nearly right."""
    seen, points = t.screen(), page.plain(top)
    ground = collections.Counter(c for _, _, c in points).most_common(1)[0][0]
    for name, some in ("ground", [p for p in points if p[2] == ground]), ("coloured", [p for p in points if p[2] != ground]):
        wrong = [(x, y, c, seen.getpixel((x, y))) for x, y, c in some if max(abs(a - b) for a, b in zip(c, seen.getpixel((x, y)))) > 3]
        if len(wrong) > len(some) * .05:
            return f"{len(wrong)} of {len(some)} {name} points differ, at {wrong[0][:2]} {wrong[0][2]} is {wrong[0][3]}"
    return ""


def where(t, page):
    """The row the window starts at, found by laying it over Chromium's picture of the page. Letters may differ a little."""
    small = lambda image, rows: image.crop((0, 0, page.image.width, rows * page.cell[1])).convert("L").resize((50, rows), Image.BOX).tobytes()
    whole, seen = small(page.image, page.rows), small(t.screen(), page.view)
    score = lambda top: sum(abs(a - b) for a, b in zip(seen, whole[top * 50:])) / min(len(seen), len(whole))
    best = min(range(page.last + 1), key=score)
    return best if score(best) < 12 else None


# --- pages of our own ---

HEAD = "<!DOCTYPE html><html lang=en><meta charset=utf-8><title>%s</title><style>body{margin:0;height:%dpx;font:14px/16px Arial;position:relative}i{position:absolute;left:0;width:40px;height:16px}p,b{position:absolute;margin:0;white-space:nowrap}b{width:200px;height:64px;left:400px}</style>"
EVIL = "\x1b[31;45mpaint\x1b]0;stolen\x07 \x9b31;45mmore \x1b_Ga=d\x1b\\ &#27;[2J&#155;5m bell\x07 end"
LAMPS = 12, 40, 47, 90


def ruled(title, blue, rows, body):
    """A page with one colour for each 16 pixels, down the left edge."""
    return HEAD % (title, rows * 16) + "".join(f"<i style='top:{n * 16}px;background:rgb({n % 16 * 16 + 8},{n // 16 * 16 + 8},{blue})'></i>" for n in range(rows)) + body


def put(row, html, left=60):
    return f"<p style='top:{row * 16}px;left:{left}px'>{html}</p>"


def write_pages():
    shutil.rmtree(DIR, ignore_errors=True)
    os.makedirs(DIR + "/pages")
    log = "".join(put(n, f"Line {n} of the log") for n in range(1, 149, 3)) + "".join(put(n, "a new <u>Lantern</u> hangs" if n == 47 else "the old <u>lantern</u> hangs", 220) for n in LAMPS)
    log += "<b style='top:64px;background:#e0b040'></b><b style='top:800px;background:#3070c0'></b><b style='top:2300px;background:#c03050'></b>" + put(80, "<span id=deep>deep place</span>", 420)
    for row, address, words in (5, "second.html", "second page"), (8, "mailto:keeper@example.org", "write"), (14, "missing.html", "nothing there"), (17, "#deep", "go down"), (60, "second.html", "second again"):
        log += put(row, f"<a href='{address}'>{words}</a>", 420)
    words = "storm harbour lantern ferry baker lantern gull anchor rope tide keeper winter lantern pier sail".split() * 4
    pages = {
        "harbour": ruled("Harbour log", 100, 150, log),
        "second": ruled("Second page", 200, 12, put(3, "Short and sweet") + put(5, "<a href=harbour.html>back to the log</a>") + "<b style='top:16px;background:#20a080'></b>"),
        "many": ruled("Many links", 100, 60, "".join(put(n % 20 + 1, f"<a href=second.html?{n}>link {n}</a>", 60 + n // 20 * 120) for n in range(70))),
        "flow": "<!DOCTYPE html><meta charset=utf-8><title>Flow</title><style>body{margin:0;font:14px/16px Arial}div{height:48px}p{margin:0}</style>" + "".join(
            f"<div id=d{n} style='background:rgb({n % 16 * 16 + 8},{n // 16 * 16 + 8},50)'></div><p>" + "The keeper wrote down every boat that passed, and the hour, and the colour of the sail. " * (n % 4 + 2) + "</p>" for n in range(40)),
        "empty": "", "wide": ruled("Wide", 100, 60, "<b style='top:32px;left:60px;width:3000px;background:#c05020'></b>"),
        "evil": f"<!DOCTYPE html><meta charset=utf-8><title>{EVIL}</title><body style='background:#eee'><p>{EVIL}</p><a href='x\x1b[31;45m.html'>odd link</a>",
        "busy": ruled("Busy", 100, 60, put(2, "words") + "<script>document.title = 'no'</script><form><input></form><video></video>"),
        "web": ruled("Web", 100, 60, put(3, f"<a href={BASE}gone.html>lost</a>") + put(6, "<a href=http://127.0.0.1:1/>closed</a>")),
        "story": "<!DOCTYPE html><meta charset=utf-8><title>Story</title><h1>The story</h1>" + "".join(f"<p>Chapter {n} tells of the {w} and of what came after it.</p>" for n, w in enumerate(words)) + "<p><a href=second.html>the end</a></p>",
    }
    for name, html in pages.items():
        with open(own(name), "w", encoding="utf-8") as f:
            f.write(html)
    shutil.copytree(ROOT + "/.github/adrs/001-page-engine/research/spikes/real-pages/reports", DIR + "/pages/reports")


# --- the checks ---

CHECKS, GROUP, SEEN = [], None, {}


def check(name, source, right, t=None, words=""):
    """With a terminal it only counts if a pane has been opened in it."""
    right = bool(right) and (t is None or t.opened)
    CHECKS.append((GROUP, right))
    if not right or not ARGS.fails:
        why = "" if right else ": no pane was opened" if t and not t.opened else f": {words}" if words else ""
        print(ink("ok  ", DONE) if right else ink("FAIL", ERROR), f"[{source}] {GROUP}: {name}{why}", flush=True)


def own(name):
    return f"{DIR}/pages/{name}.html"


def follow(t, page, href, top, until=None, n=0):
    """Presses f and then the letters that stand on the link."""
    x, y, _ = page.link(href, n)
    y -= top * page.cell[1]
    t.press("f", lambda: t.label(x, y))
    label = t.label(x, y)
    t.press(label or "?", until)
    return label


def search(t, word, until=None):
    t.press("/")
    t.press(word, lambda: word in t.status())
    t.press("\r", until)


def real():
    """A real page of a book, and two reports that link to each other, as a person reads them."""
    size, path = (100, 30), f"{MAIN}/tmp/refs/pages/rust-book/index.html"
    book, t = truth(path, size), Terminal(path, size)
    row = lambda page=book: -99 if (at := where(t, page)) is None else at
    said = lambda: f"the window starts at row {row()}"
    check("a page of a book opens at its top, with its colours", CHROMIUM, row() == 0 and not coloured(t, book), t, said() + ", " + coloured(t, book))
    t.press("j"), t.press("j"), t.press("\x1b[B")
    check("three lines down", CHROMIUM, row() == 3, t, said())
    t.press(" ")
    check("a page down", CHROMIUM, book.view <= row() <= 3 + book.view, t, said())
    t.press("b"), t.press("k")
    check("a page and a line up", CHROMIUM, row() == 2, t, said())
    t.press("G")
    check("to the end", CHROMIUM, abs(row() - book.last) <= book.last * .02 + 1, t, f"{said()} of {book.last}")
    t.press("g")
    word = next(w for w, x, y, _ in book.words if len(w) > 6 and y > 1.5 * book.view * 16 and len(book.find(w)) > 1 and all(0 < p[0] < 700 for p in book.find(w)))
    for key, (x, y, wide) in zip(("", "n"), book.find(word)):
        t.press(key) if key else search(t, word)
        at = row()
        check(f"a search {'goes on' if key else 'finds the first'}", CHROMIUM, at <= y // 16 < at + book.view and t.neon_near(x, y - at * 16, wide), t, f"{word} stands in row {y // 16}, {said()}")
    t.press("\x1b"), t.press("g"), t.resize(80, 24)
    narrow = truth(path, (80, 24))
    check("a smaller window lays it out again", CHROMIUM, row(narrow) == 0 and not coloured(t, narrow), t, coloured(t, narrow))
    check("q ends it", OWN, t.quit() == 0, t, f"exit {t.code}")
    t.close()
    size = 90, 12
    plain, tests = (truth(f"{DIR}/pages/reports/report-{n}.html", size) for n in ("plain", "tests"))
    t = Terminal(f"{DIR}/pages/reports/report-plain.html", size)
    y = plain.link("report-tests.html")[1] // 16
    at = min(plain.last, max(0, y - 3))
    t.press("j" * at, lambda: row(plain) == at)
    check("a report, scrolled to its link", CHROMIUM, row(plain) == at and not coloured(t, plain, at), t, f"row {row(plain)}, not {at}")
    follow(t, plain, "report-tests.html", at, lambda: row(tests) == 0)
    check("the link opens the other report", CHROMIUM, row(tests) == 0 and not coloured(t, tests), t, coloured(t, tests))
    t.press("j"), t.press("H", lambda: row(plain) == at)
    check("H goes back to the same place", CHROMIUM, row(plain) == at, t, f"row {row(plain)}, was {at}")
    t.quit(), t.close()


def keys():
    """Every key of ADR-002, on a page with a ruler and a screen with two pixels for a point."""
    size, cell = (100, 30), (16, 32)
    page, t = truth(own("harbour"), size, cell), Terminal(own("harbour"), size, cell)
    view, last = page.view, page.last
    at = lambda row, blue=100: t.top() == (blue, row)
    row = lambda: (t.top() or (0, -99))[1]
    said = lambda: f"the window starts at {t.top()}"
    check("the page has its colours", CHROMIUM, not coloured(t, page), t, coloured(t, page))
    for press, to in ("j", 1), ("j", 2), ("\x1b[B", 3), ("k", 2), ("\x1b[A", 1), ("k", 0), ("k", 0), ("jjjjjjj", 7), ("g", 0), ("G", last), ("j", last), (" ", last), ("k", last - 1), ("G", last), ("g", 0), ("b", 0):
        t.press(press, lambda: at(to))
        check(f"{press!r} leads to row {to}", CHROMIUM if to == last else OWN, at(to), t, said())
    t.press(" ", lambda: row() >= view - 2)
    down = row()
    check("space moves by a page and leaves out no row", OWN, view - 2 <= down <= view, t, said())
    t.press("b", lambda: at(0))
    check("b moves back by as much", OWN, at(0), t, said())
    t.press("G", lambda: at(last))
    check("the end has its colours", CHROMIUM, not coloured(t, page, last), t, coloured(t, page, last))
    t.press("g", lambda: at(0))
    lamps = page.find("lantern")
    shown = lambda i: row() <= lamps[i][1] // cell[1] < row() + view and t.neon_near(lamps[i][0], lamps[i][1] - row() * cell[1], lamps[i][2])
    check("nothing is marked before a search", OWN, t.opened and not shown(0), t)
    search(t, "lantern", lambda: shown(0))
    check("a search marks the first match", CHROMIUM, shown(0), t, said())
    for key, i in ("n", 1), ("n", 2), ("n", 3), ("N", 2), ("N", 1):
        t.press(key, lambda: shown(i))
        check(f"{key} goes to match {i + 1}, capitals or not", CHROMIUM, shown(i), t, said())
    t.press("\x1b"), t.press("g", lambda: at(0))
    search(t, "zeppelin", lambda: "zeppelin" in t.status())
    check("a search without a match says so, and the page stays", OWN, at(0) and "zeppelin" in t.status() and not shown(0), t, t.status())
    t.press("jj", lambda: at(2))
    label = follow(t, page, "#deep", 2, lambda: row() > 50)
    deep = page.ids["deep"][1] // cell[1]
    check("f puts a letter on a link", CHROMIUM, re.fullmatch("[a-z]", label), t, repr(label))
    check("a link into the page goes there", CHROMIUM, at(min(deep, last)), t, f"{said()}, the place is in row {deep}")
    t.press("H", lambda: at(2))
    check("H goes back from there", OWN, at(2), t, said())
    follow(t, page, "second.html", 2, lambda: at(0, 200))
    second = truth(own("second"), size, cell)
    check("a link opens the other page at its top", CHROMIUM, at(0, 200) and not coloured(t, second), t, f"{said()} {coloured(t, second)}")
    check("the status line names it", OWN, "Second page" in t.status(), t, t.status())
    t.press("j"), t.press(" "), t.press("G")
    check("a page shorter than the window does not move", OWN, at(0, 200), t, said())
    t.press("H", lambda: at(2))
    check("H goes back to the old place", OWN, at(2), t, said())
    t.press("H")
    check("H without a page before does nothing", OWN, at(2), t, said())
    t.press("j" * 40, lambda: at(42))
    follow(t, page, "second.html", 42, lambda: at(0, 200), 1)
    check("a link in the middle of the page", OWN, at(0, 200), t, said())
    t.press("H", lambda: at(42))
    check("and back to the middle", OWN, at(42), t, said())
    x, y, _ = page.link("second.html", 1)
    for key in "f", "/":
        t.press(key), t.press("\x1b"), t.press("j", lambda: at(43)), t.press("k", lambda: at(42))
        check(f"escape leaves {key}", OWN, at(42) and not t.label(x, y - 42 * cell[1]), t, said())
    t.press("Zx\x1b[5~\x1bOP" + chr(0xE9))
    check("keys without a meaning change nothing", OWN, at(42), t, said())
    t.press("g", lambda: at(0))
    t.send(" ")
    end = time.time() + .06
    while time.time() < end and t.pump(.01):
        pass
    t.press("j", lambda: at(down + 1))
    check("a key during a movement counts on top of it", OWN, at(down + 1), t, said())
    check("nothing on the way that the terminal does not know", OWN, not t.wrong, t, str(t.wrong[:2]))
    check("q ends it with 0", OWN, t.quit() == 0, t, f"exit {t.code}")
    t.close()
    t = Terminal(own("flow"))
    for block in 9, 20:
        t.press("g"), t.press("j" * (truth(own("flow"), size).ids[f"d{block}"][1] // 16), lambda: t.top() == (50, block))
        for size in (70, 20), (100, 30):
            t.resize(*size)
            page = truth(own("flow"), size)
            top = page.ids[f"d{block}"][1] // 16
            check(f"at {size[0]} columns block {block} is still at the top", CHROMIUM, t.top() == (50, block) and not coloured(t, page, top), t, f"{t.top()} {coloured(t, page, top)}")
    t.quit(), t.close()


def cases():
    log, t = truth(own("harbour")), Terminal(own("harbour"))
    for old, href, word in (1, "mailto:keeper@example.org", "mailto"), (3, "missing.html", "missing.html"):
        t.press("j", lambda: t.top() == (100, old))
        follow(t, log, href, old, lambda: word in t.status())
        check(f"a link to {word} says why, and the page stays", OWN, word in t.status() and t.top() == (100, old), t, f"{t.top()} {t.status()}")
        check("in the colour of a state", LOOK, {ERROR, BLOCKED} & {t.cells.get((30, x), (0, 0))[1] for x in range(1, 101)}, t)
        t.press("j", lambda: t.top() == (100, old + 1))
        check("the next key works and clears it", OWN, t.top() == (100, old + 1) and word not in t.status(), t, f"{t.top()} {t.status()}")
    t.close()
    web, t = truth(own("web")), Terminal(own("web"))
    follow(t, web, "http://127.0.0.1:1/", 0, lambda: "127.0.0.1" in t.status())
    check("a server that is not there", OWN, "127.0.0.1" in t.status() and t.top() == (100, 0), t, t.status())
    t.press("j", lambda: t.top() == (100, 1)), follow(t, web, BASE + "gone.html", 1, lambda: "404" in t.status())
    check("an error page is shown, with its status", OWN, "404" in t.status() and t.top() is None, t, t.status())
    t.press("H", lambda: t.top() == (100, 1))
    check("and H leaves it", OWN, t.top() == (100, 1), t, str(t.top()))
    t.close()
    t = Terminal(own("empty"))
    check("an empty page has the ground of a browser", CHROMIUM, {c for *_, c in truth(own("empty")).plain(0)} == {t.screen().getpixel(p) for p in ((5, 5), (700, 400))}, t)
    t.press("j"), t.press(" "), t.press("G"), t.press("f"), t.press("\x1b"), search(t, "word"), t.press("\x1b")
    check("and all keys work on it", OWN, t.quit() == 0, t, f"exit {t.code}")
    t.close()
    many, t = truth(own("many")), Terminal(own("many"))
    x, y, _ = many.link("second.html?33")
    t.press("f", lambda: t.label(x, y))
    labels = [t.label(x, y) for _, x, y, _ in many.links]
    check("70 links have 70 different labels, and none begins another", CHROMIUM, len(set(labels)) == 70 and not any(a != b and b.startswith(a) for a in labels for b in labels), t, str(labels[:5]))
    t.press(t.label(x, y) or "?", lambda: t.top() == (200, 0))
    check("a label of two letters works", OWN, t.top() == (200, 0), t, str(t.top()))
    t.close()
    t = Terminal(own("busy"))
    for word in "script", "form", "video":
        check(f"the status line says that the page has {word}", OWN, word in t.status().lower(), t, t.status())
    t.close()
    t = Terminal(own("harbour") + "#deep")
    check("a page opens at the part that its address names", CHROMIUM, t.top() == (100, 80), t, str(t.top()))
    t.close()
    for size, cell in ((20, 5), (8, 16)), ((3, 2), (8, 16)), ((1, 1), (8, 16)), ((400, 110), (4, 8)):
        t = Terminal(own("harbour"), size, cell)
        if size[0] > 3:
            page = truth(own("harbour"), size, cell)
            check(f"{size[0]} by {size[1]} cells", CHROMIUM, not coloured(t, page), t, coloured(t, page))
        for key in "j", " ", "f", "\x1b", "G", "/x\r", "g":
            t.press(key)
        check(f"{size[0]} by {size[1]} cells: keys and quit", OWN, t.quit() == 0 and not t.wrong, t, f"exit {t.code} {t.wrong[:1]}")
        t.close()
    for name, mode, words in ("wide", "yes", "a page wider than the window is cut off"), ("harbour", "ioctl", "the system says how large a cell is if the terminal does not"):
        t, page = Terminal(own(name), mode=mode), truth(own(name))
        check(words, CHROMIUM, not coloured(t, page), t, coloured(t, page))
        t.close()


def leaves(name, how):
    """How it ends: the terminal as it was, and no file left."""
    t = Terminal(own("harbour"))
    t.press(" "), t.press("j")
    wanted = {path for _, _, path in t.images.values() if path}
    if name == "q":
        check("files stay while their pictures are shown", OWN, t.images and all(map(os.path.exists, wanted)), t, str(len(wanted)))
    ended = t.quit(how) is not None
    left = [f"mode {m}" for m, on in t.modes.items() if on != (m == "25") and m != "7"] + ["a colour"] * bool(t.fg or t.bg) + ["raw input"] * (termios.tcgetattr(t.fd) != t.before)
    check(f"{name} ends it and leaves the terminal as it was", OWN, ended and not left, t, str(left))
    kept = [f for f in t.files if os.path.exists(f)] + os.listdir(t.folder)
    check(f"{name} leaves no files", OWN, ended and not kept, t, str(kept[:2]))
    t.close()


def safe():
    raw = re.compile("\x1b\\[31;45m|\x1b\\]0;stolen|\x9b|\x1b_Ga=d\x1b|bell\x07")
    for mode in "yes", "silent":
        t = Terminal(own("evil"), mode=mode)
        t.press("j"), search(t, "paint"), t.press("\x1b"), t.press("f"), t.press("a")
        check(f"control characters of a page, its title and its links stay out, pictures: {mode}", OWN, not raw.search(t.everything) and "paint" in t.everything, t, repr(raw.findall(t.everything)[:2]))
        check("the title of the window has none", OWN, not any(unicodedata.category(c) == "Cc" for c in t.title or ""), t, repr(t.title))
        t.close()
    leaves("q", "q"), leaves("SIGTERM", signal.SIGTERM)
    t = Terminal(f"{DIR}/pages/not-here.html")
    check("a page that is not there never opens the pane", OWN, t.quit() == 2 and "not-here.html" in "".join(t.words()) and not t.opened, None, f"exit {t.code}")
    t.close(2)
    try:
        plain, text = (subprocess.run([*shlex.split(ARGS.engine), *words, own("story")], stdin=subprocess.DEVNULL, capture_output=True, timeout=60) for words in ([], ["text"]))
        right = all([ended("pane", done.returncode, said=done.stderr) for done in (plain, text)]) and plain.stdout == text.stdout and b"Chapter 9" in plain.stdout and b"\x1b" not in plain.stdout
    except (OSError, subprocess.TimeoutExpired):
        right = ended("pane", "timeout")
    check("into a pipe goes the plain text, the same as from the command text", OWN, right)


def look():
    for neon in True, False:
        t, name, own_ = Terminal(own("harbour"), neon=neon), "in ph" if neon else "elsewhere", {NEON} if neon else FIELD
        allowed = {TEXT, DIM, DEEP} | own_

        def drawn(first, last):
            """The colours of our own characters in some rows. None stands for the terminal's plain default."""
            some = [cell for y in range(first, last + 1) for x in range(1, 101) if (cell := t.cells.get((y, x))) and cell[0][:1] != PLACE]
            return {c[1] for c in some if c[0].strip()} | {c[2] for c in some if c[2]}
        check(f"the status line glows and has only our colours, {name}", LOOK, drawn(30, 30) <= allowed and drawn(30, 30) & own_, t, str(drawn(30, 30) - allowed))
        check(f"nothing but the page stands above it and down the sides, {name}", LOOK, all(t.spot(y, x) for y in range(1, 30) for x in (1, 2, 50, 99, 100)), t)
        t.press("f")
        check(f"link letters have our colours, {name}", LOOK, drawn(1, 29) and drawn(1, 29) <= allowed, t, str(drawn(1, 29) - allowed))
        t.press("\x1b"), search(t, "lantern")
        check(f"a search has our colours and none of a state, {name}", LOOK, drawn(1, 30) <= allowed, t, str(drawn(1, 30) - allowed))
        t.close()
    t = Terminal(own("harbour"))
    for key, back in (" ", "b"), ("G", "g"):
        best = 9, 0
        for _ in range(6 if t.opened else 0):  # a busy machine spoils some tries, so the best counts
            start = t.press(key)
            moves, final = [(when - start, top[1]) for when, top in t.frames], (t.top() or (0, 0))[1]
            if final and len(moves) >= 5:
                for lag in range(0, round(moves[0][0] * 1000) + 1, 2):  # until the program has read the key, so before its first step
                    due = lambda when: final * (1 - (1 - min(1, max(0, when - lag / 1000) / .2)) ** 4)
                    # What is on the screen was worked out up to 16 ms earlier, a frame.
                    best = min(best, (max(max(due(w - .016) - n, n - due(w), 0) for w, n in moves) / final, moves[-1][0]))
            t.press(back, lambda: t.top() == (100, 0))
        check(f"{key!r} moves in 200 ms, fast and then settling", LOOK, best[0] <= .12, t, f"off by {best[0]:.0%} of the way, the last step came after {best[1] * 1000:.0f} ms")
    t.close()


def text():
    """No pictures: the text view with the same keys."""
    page = truth(own("story"), (60, 20))
    said = " ".join(page.text.split())
    for mode in "silent", "no":
        t = Terminal(own("story"), (60, 20), mode=mode)
        lines = lambda: [" ".join(w.split()) for w in t.words() if w.strip()] or [""]
        inside = lambda: lines()[0] and all(line in said for line in lines())
        check(f"the page as text, a terminal that is {mode if mode == 'silent' else 'without pictures'}", CHROMIUM, inside() and lines()[0] == "The story" and not t.images, t, str(lines()[:2]))
        old, last = t.words(), lines()[-1]
        t.press("j", lambda: t.words() != old)
        check("j moves by a line", OWN, t.words()[:-1] == old[1:], t, str(lines()[:1]))
        t.press("k", lambda: t.words() == old), t.press(" ", lambda: t.words() != old)
        check("space moves by a page and leaves out no line", OWN, inside() and said.find(old[8] or old[9]) < said.find(lines()[0]) <= said.find(last) + len(last) + 1, t, str(lines()[:1]))
        t.press("G", lambda: lines()[-1] == "the end")
        check("G goes to the end", CHROMIUM, lines()[-1] == "the end", t, str(lines()[-1:]))
        end = t.words()
        y = next((y for y, w in enumerate(end) if "the end" in w), 0) * 16
        t.press("f", lambda: t.label(0, y)), t.press(t.label(0, y) or "?", lambda: "Short and sweet" in lines())
        check("f follows a link", CHROMIUM, "Short and sweet" in lines(), t, str(lines()[:2]))
        t.press("H", lambda: t.words() == end)
        check("H goes back to the same place", OWN, t.words() == end, t, str(lines()[:1]))
        t.press("g", lambda: t.words() == old)
        for key, chapter in ("", "Chapter 2 "), ("n", "Chapter 5 "):
            t.press(key) if key else search(t, "lantern")
            marked = [w for y, w in enumerate(t.words(), 1) if "lantern" in w and any((FIELD | {DEEP}) & set(t.cells.get((y, x), " ")[1:]) for x in range(1, 61))]
            check(f"a search marks the lantern of {chapter.strip()}", CHROMIUM, any(chapter in w for w in marked), t, str(marked))
        t.press("\x1b"), t.press("g", lambda: t.words() == old), t.resize(40, 12)
        check("a smaller window", CHROMIUM, inside() and lines()[0] == "The story", t, str(lines()[:2]))
        check("q ends it", OWN, t.quit() == 0 and not t.wrong, t, f"exit {t.code} {t.wrong[:1]}")
        t.close()


def unsaid():
    """Only my reading. The documents do not say it."""
    t = Terminal(own("harbour"), neon=True)
    check("the title of the window is the title of the page", OWN, "Harbour log" in (t.title or ""), t, repr(t.title))
    check("ph is told the words in a picture", CHROMIUM, any("Line 4 of the log" in base64.b64decode(w + "==").decode("utf-8", "replace") for w in t.said), t)
    search(t, "lantern"), t.press("nnn"), t.press("n")
    check("after the last match n goes on with the first", OWN, t.top() and t.top()[1] <= LAMPS[0], t, str(t.top()))
    t.close()
    t = Terminal(own("harbour"), keys=False)
    t.press("j", lambda: t.top() == (100, 1))
    moved = t.top() == (100, 1)
    check("keys come from the terminal if the input is something else", OWN, moved and t.quit() == 0, t, f"moved: {moved}, exit {t.code}")
    t.close()
    leaves("control and c", "\x03"), leaves("SIGHUP", signal.SIGHUP)


def main():
    global ARGS, BASE, GROUP
    groups = {"real": real, "keys": keys, "cases": cases, "safe": safe, "look": look, "text": text, "open": unsaid}
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--fails", action="store_true", help="print only what fails")
    ap.add_argument("groups", nargs="*")
    ARGS = ap.parse_args()
    if set(ARGS.groups) - set(groups):
        ap.error(f"the groups are {', '.join(groups)}")
    BASE = serve(DIR + "/pages/reports")
    write_pages()
    wanted = ARGS.groups or list(groups)[:-1]
    keys_ = {(page, size, *(cell or [(8, 16)])) for g in wanted for page, size, *cell in needs().get(g, [])}
    if keys_:
        with reference.browser("chromium") as browser:
            SEEN.update({key: Truth(browser, *key) for key in sorted(keys_)})
    for GROUP in wanted:
        try:
            groups[GROUP]()
        except Exception as error:  # so that a program that does something odd in one group still gets its count in the others
            check("the group broke off here", OWN, False, None, repr(error))
            ended("pane", "in the middle of a group")  # the rest of its cases did not run
    counts = [(n, [r for g, r in CHECKS if g == n]) for n in dict.fromkeys(g for g, _ in CHECKS)] + [("all", [r for _, r in CHECKS])]
    print(table("the pane", [(n, f"{sum(some)} of {len(some)}") for n, some in counts]))
    return not all(r for _, r in CHECKS)


if __name__ == "__main__":
    sys.exit(main())
