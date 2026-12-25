"""A stand-in for the pane, only to show that the checks in pane.py can pass and can fail. Chromium paints the page, and show.py's way shows it.

  viewer.py --prepare                records every page and size that pane.py uses, with one browser. Once is enough until the pages change
  viewer.py [--break NAME] PAGE      each NAME is one fault: see the uses of "broken" below. Starts no browser. A page without a record does not load
"""
import base64, fcntl, hashlib, json, os, re, select, shutil, signal, struct, sys, tempfile, termios, textwrap, time, tty
from urllib.parse import urljoin
from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path[:0] = [ROOT + "/suite", ROOT + "/.github/adrs/001-page-engine/research/spikes/pane"]
from look import DEEP, DIM, ERROR, NEON, TEXT, field
from show import MARKS, PLACE, ROWS

RECORDS = ROOT + "/tmp/viewer"

broken = sys.argv.pop(1) if sys.argv[1:2] == ["--break"] and sys.argv.pop(1) else ""
READ = """() => { const links = [...document.links].map(a => { const r = a.getClientRects()[0]; return r && {x: r.x, y: r.y + scrollY, href: a.getAttribute('href'), text: a.innerText}; }).filter(Boolean);
  const words = [], range = document.createRange(), walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) for (const m of walk.currentNode.data.matchAll(/\\S+/g)) { range.setStart(walk.currentNode, m.index); range.setEnd(walk.currentNode, m.index + m[0].length);
    const r = range.getClientRects()[0]; if (r && r.width) words.push([m[0], r.x, r.y + scrollY]); }
  const has = s => document.querySelector(s) !== null;
  const tops = [...document.body.querySelectorAll('*')].filter(e => !e.children.length).map(e => e.getBoundingClientRect().y + scrollY);
  return {title: document.title, links, words, tops, text: document.body.innerText, notes: ['script', 'form', 'video'].filter(has), targets: Object.fromEntries([...document.querySelectorAll('[id]')].map(e => [e.id, e.getBoundingClientRect().y + scrollY]))}; }"""


def record_of(address, wide, view, scale):
    """The name of a record. The port of our server differs at every run."""
    address = re.sub(r":\d{4,}/", "/", re.split("[?#]", address)[0])
    return f"{RECORDS}/{hashlib.md5(f'{address} {wide} {view} {scale}'.encode()).hexdigest()}"


def prepare():
    import pane
    from playwright.sync_api import sync_playwright
    pane.BASE = pane.serve(pane.DIR + "/pages/reports")
    pane.write_pages()
    shutil.rmtree(RECORDS, ignore_errors=True)
    os.makedirs(RECORDS)
    usual, sharp = (100, 30, 8, 16), (100, 30, 16, 32)
    wanted = [(pane.own(n), usual) for n in "harbour second many flow empty wide evil busy web story".split()] + [(pane.own(n), sharp) for n in ("harbour", "second")] + [(pane.own("flow"), (70, 20, 8, 16)), (pane.BASE + "gone.html", usual)]
    wanted += [(pane.own("harbour"), size) for size in ((20, 5, 8, 16), (3, 2, 8, 16), (1, 1, 8, 16), (400, 110, 4, 8))] + [(pane.own(n), size) for n in ("story", "second") for size in ((60, 20, 8, 16), (40, 12, 8, 16))]
    wanted += [(f"{pane.MAIN}/tmp/refs/pages/rust-book/index.html", size) for size in (usual, (80, 24, 8, 16))] + [(f"{pane.DIR}/pages/reports/report-{n}.html", (90, 12, 8, 16)) for n in ("plain", "tests")]
    with sync_playwright() as p:
        browser = p.chromium.launch()
        for page, (cols, rows, wide, high) in wanted:
            scale, view = 2 if high >= 24 else 1, max(1, rows - 1)
            address = page if "://" in page else "file://" + page
            context = browser.new_context(java_script_enabled=False, device_scale_factor=scale, viewport={"width": cols * wide // scale, "height": view * high // scale})
            tab = context.new_page()
            answer = tab.goto(address)
            name = record_of(address, cols * wide // scale, view * high // scale, scale)
            tab.screenshot(full_page=True, path=name + ".png")
            with open(name + ".json", "w") as f:
                json.dump(tab.evaluate(READ) | {"status": answer.status if answer and answer.status >= 400 else 0}, f)
            context.close()
        browser.close()


def clean(text):
    return "".join(c if c.isprintable() else " " for c in text)


class Viewer:
    def __init__(self, fd):
        self.fd, self.folder, self.past, self.number, self.sent = fd, tempfile.mkdtemp(), [], 0, {}
        self.top, self.goal, self.move, self.note, self.mode, self.typed, self.found, self.labels, self.keys = 0, 0, None, "", "", "", [], {}, b""
        os.write(fd, b"\x1b[16t\x1b_Ga=q,U=1,i=1,s=1,v=1,f=24;AAAA\x1b\\\x1b[c")
        got, until = b"", time.time() + 2
        while not re.search(rb"\x1b\[\?[\d;]*c", got) and time.time() < until:
            if select.select([fd], [], [], .05)[0]:
                got += os.read(fd, 4096)
        said = re.search(rb"\x1b\[6;(\d+);(\d+)t", got)
        self.cell = (int(said[2]), int(said[1])) if said else self.window()[2]
        self.pictures = b"i=1;OK" in got
        self.scale = 2 if self.cell[1] >= 24 else 1

    def window(self):
        rows, cols, wide, high = struct.unpack("HHHH", fcntl.ioctl(self.fd, termios.TIOCGWINSZ, b"\0" * 8))
        return cols, rows, (wide // cols, high // rows) if wide and cols else (8, 16)

    def write(self, text):
        data = text.encode()
        while data:
            data = data[os.write(self.fd, data):]

    def open(self, address):
        self.layout(address)
        self.address = address
        self.top = self.goal = self.rows_to(self.page["targets"].get(address.partition("#")[2], 0)) if "#" in address else 0

    def layout(self, address):
        cols, rows, _ = self.window()
        view, (wide, high) = max(1, rows - 1), self.cell
        name = record_of(address, cols * wide // self.scale, view * high // self.scale, self.scale)
        with open(name + ".json") as f:
            self.page = json.load(f)
        self.cols, self.rows, self.view, self.status = cols, rows, view, self.page["status"]
        self.title = self.page["title"] if broken == "leak" else clean(self.page["title"])
        self.found, self.labels = [], {}
        if self.pictures:
            image = Image.open(name + ".png").convert("RGBA")
            image = image if broken != "colours" else Image.merge("RGBA", [image.split()[i] for i in (2, 1, 0, 3)])
            self.total = -(-image.height // high)
            self.image = Image.new("RGBA", (self.cols * wide, max(self.total, self.view + ROWS) * high), image.getpixel((image.width - 1, image.height - 1)))
            self.image.paste(image, (0, 0))
            self.forget()
        else:
            self.lines = [part for line in clean_lines(self.page["text"]) for part in textwrap.wrap(line, self.cols) or [""]]
            self.total = len(self.lines)

    def forget(self):
        self.write("".join(f"\x1b_Ga=d,d=I,i={n},q=2\x1b\\" for n in self.sent.values()))
        self.sent = {}

    def last(self):
        return max(0, self.total - self.view)

    def rows_to(self, y):
        return max(0, min(self.last(), int(y * self.scale // self.cell[1])))

    def places(self, kind):
        """Row, column and word of every word or link."""
        if self.pictures:
            listed = self.page["words"] if kind == "words" else [(link, link["x"], link["y"]) for link in self.page["links"]]
            return [(int(y * self.scale // self.cell[1]), int(x * self.scale // self.cell[0]), what) for what, x, y in listed]
        if kind == "words":
            return [(y, m.start(), m[0]) for y, line in enumerate(self.lines) for m in re.finditer(r"\S+", line)]
        out, y, x = [], 0, 0
        for link in self.page["links"]:
            while y < self.total and self.lines[y].find(link["text"], x) < 0:
                y, x = y + 1, 0
            if y < self.total:
                x = self.lines[y].find(link["text"], x)
                out.append((y, x, link))
        return out

    def go(self, row):
        self.goal = max(0, min(self.last(), row))
        self.move = self.top, time.perf_counter()

    def step(self):
        """200 ms, fast then settling."""
        start, since = self.move
        t = min(1, (time.perf_counter() - since) / {"slow": .5, "instant": 1e-9}.get(broken, .2))
        self.top = round(start + (self.goal - start) * (t if broken == "linear" else 1 - (1 - t) ** 4))
        if t == 1:
            self.move = None

    def draw(self):
        wide, high, out, pictures = *self.cell, "\x1b[?2026h\x1b[0m", ""
        for y in range(self.view):
            row = self.top + y
            out += f"\x1b[{y + 1};1H"
            if not self.pictures:
                out += "\x1b[0m" + (self.lines[row] if row < self.total else "") + "\x1b[K"
                continue
            start = row // ROWS * ROWS
            if start not in self.sent:
                self.number += 1
                self.sent[start] = n = self.number
                with open(f"{self.folder}/{n}.rgba", "wb") as f:
                    f.write(self.image.crop((0, start * high, self.cols * wide, (start + ROWS) * high)).tobytes())
                name = base64.b64encode(f"{self.folder}/{n}.rgba".encode()).decode()
                said = "\n".join(" ".join(w for w, _, y in self.page["words"] if y * self.scale // high == r) for r in range(start, start + ROWS))
                pictures += f"\x1b_ph;{n};{base64.b64encode(said.encode()).decode()}\x1b\\"
                pictures += f"\x1b_Ga=T,U=1,q=2,i={n},c={self.cols},r={ROWS},s={self.cols * wide},v={ROWS * high},f=32,t=f;{name}\x1b\\"
            n, mark = self.sent[start], (row - start + (broken == "rows")) % ROWS
            out += f"\x1b[38;2;{n >> 16};{n >> 8 & 255};{n & 255}m{PLACE}{chr(MARKS[mark])}{chr(MARKS[0])}{PLACE * (self.cols - 1)}"
        for (row, x, word), ink in [(f, 0) for f in self.found if broken != "mark"] + [((r, x, label), 9) for label, (r, x, _) in self.labels.items()]:
            if 0 <= row - self.top < self.view:
                out += f"\x1b[{row - self.top + 1};{x + 1}H" + self.neon(word[:self.cols - x], ink, True)
        if broken == "sides":
            out += "".join(f"\x1b[{y + 1};{self.cols}H" + self.neon("│") for y in range(self.view))
        state = "/" + self.typed if self.mode == "search" else self.note
        text = f"\x1b[38;2;%d;%d;%dm{clean(state)[:self.cols]}" % (ERROR if self.note else TEXT) if state else ""
        rest = f" {self.top + 1}/{self.total} " + (f"{self.status} " if self.status else "") + " ".join(self.page["notes"])
        title = (" " + self.title)[:max(0, self.cols - len(rest) - len(clean(state)) - 1)]
        out += f"\x1b[{self.rows};1H" + (title + rest if broken == "plain" else self.neon(title, 0) + "\x1b[38;2;%d;%d;%dm" % DIM + rest[:self.cols] + text) + "\x1b[0m\x1b[K"
        self.write(pictures + out + "\x1b[?2026l")

    def neon(self, text, at=0, ground=False):
        under = "\x1b[48;2;%d;%d;%dm" % DEEP if ground else ""
        return under + "".join("\x1b[38;2;%d;%d;%dm" % (NEON if "PH_PANE" in os.environ else field(at + i)) + c for i, c in enumerate(text)) + "\x1b[0m"

    def follow(self, link):
        address = urljoin(self.address, link["href"])
        if not address.startswith(("file:", "http")):
            self.note = f"cannot open {link['href']}"
            return
        old = self.address, self.top
        try:
            self.open(address)
            self.past.append(old)
        except OSError:
            self.note = f"could not load {link['href']}"

    def key(self, key):
        self.note = ""
        if self.mode == "search":
            if key in "\r\n":
                self.mode, words = "", self.typed.lower()
                self.found = [p for p in self.places("words") if words and words in p[2].lower()]
                if not self.found:
                    self.note = f"not found: {self.typed}"
                else:
                    self.hit = next((i for i, f in enumerate(self.found) if f[0] >= self.top), 0)
                    self.show_hit()
            elif key == "\x1b":
                self.mode = ""
            else:
                self.typed = self.typed[:-1] if key == "\x7f" else self.typed + key
        elif self.mode == "follow":
            self.typed += key
            if self.typed in self.labels or not any(label.startswith(self.typed) for label in self.labels):
                link, self.mode, self.labels = self.labels.get(self.typed), "", {}
                if link:
                    self.follow(link[2])
        elif key in "jk":
            self.go((self.top if broken == "keys" else self.goal) + (1 if key == "j" else -1))
        elif key in " b":
            self.go(self.goal + (self.view if key == " " else -self.view))
        elif key in "gG":
            self.go(0 if key == "g" else self.last())
        elif key in "nN" and self.found:
            self.hit = (self.hit + (1 if key == "n" else -1)) % len(self.found)
            self.show_hit()
        elif key == "/":
            self.mode, self.typed = "search", ""
        elif key == "f":
            shown = [p for p in self.places("links") if self.top <= p[0] < self.top + self.view]
            letters = "abcdefghijklmnopqrstuvwxyz"
            names = letters if len(shown) <= 26 else [a + b for a in letters for b in letters]
            self.labels, self.mode, self.typed = dict(zip(names, shown)), "follow" if shown else "", ""
        elif key == "H" and self.past:
            address, top = self.past.pop()
            self.open(address)
            self.top = self.goal = 0 if broken == "back" else top
        elif key in "q\x03":
            raise SystemExit(0)

    def show_hit(self):
        row = self.found[self.hit][0]
        if not self.goal <= row < self.goal + self.view:
            self.go(row - self.view // 3)

    def resized(self):
        self.write("\x1b[2J")
        first = min((y for y in self.page["tops"] if y * self.scale >= self.top * self.cell[1]), default=0)
        index = self.page["tops"].index(first) if first in self.page["tops"] else None
        lead, old = int(first * self.scale // self.cell[1]) - self.top, self.top
        self.layout(self.address)
        self.top = self.goal = max(0, min(self.last(), old if broken == "resize" or index is None or not self.pictures else self.rows_to(self.page["tops"][index]) - lead))

    def run(self, address):
        size = self.window()
        self.write("\x1b[?1049h\x1b[?25l")
        self.open(address)
        self.write(f"\x1b[22;2t\x1b]2;{self.title}\x1b\\")
        self.draw()
        while True:
            if select.select([self.fd], [], [], .008 if self.move else .05)[0]:
                keys = os.read(self.fd, 256).decode(errors="ignore").replace("\x1b[A", "k").replace("\x1b[B", "j")
                for key in keys:
                    self.key(key)
                self.draw()
            if self.window() != size:
                size = self.window()
                self.resized()
                self.draw()
            if self.move:
                before = self.top
                self.step()
                if self.top != before:
                    self.draw()


def clean_lines(text):
    return [clean(line).rstrip() for line in text.split("\n")]


def main():
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    signal.signal(signal.SIGHUP, lambda *_: sys.exit(129))
    page = sys.argv[-1]
    address = page if "://" in page else "file://" + os.path.abspath(page.partition("#")[0]) + "".join(page.partition("#")[1:])
    if address.startswith("file:") and not os.path.exists(address[7:].partition("#")[0]):
        print(f"page-engine: {page}: no such file", file=sys.stderr)
        return 2
    if not sys.stdout.isatty() or sys.argv[1] == "text":
        with open(record_of(address, 800, 464, 1) + ".json") as f:
            print("\n".join(clean_lines(json.load(f)["text"])))
        return 0
    fd = os.open("/dev/tty", os.O_RDWR)
    saved, viewer = termios.tcgetattr(fd), None
    try:
        tty.setraw(fd)
        viewer = Viewer(fd)
        viewer.run(address)
    finally:
        if broken != "restore":
            os.write(fd, b"\x1b_Ga=d,d=A,q=2\x1b\\\x1b[23;2t\x1b[0m\x1b[?25h\x1b[?1049l")
            termios.tcsetattr(fd, termios.TCSANOW, saved)
        if viewer and broken != "files":
            shutil.rmtree(viewer.folder)


if __name__ == "__main__":
    sys.exit(prepare() if sys.argv[1:] == ["--prepare"] else main())
