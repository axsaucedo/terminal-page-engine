"""Play the terminal for show.py: read its bytes through a pseudo-terminal, put the picture together again from the
characters on the screen, and compare it with the page, before and after scrolling. Then time the steps.

  gate.py PICTURE [COLSxROWS] [CELLWxCELLH]     default 118x36 and 16x33
"""
import base64, fcntl, io, os, pty, re, select, statistics, struct, subprocess, sys, termios, time, zlib
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from show import MARKS, PLACE

END = b"\x1b[?2026l"
MARK = "[" + "".join(map(chr, MARKS)) + "]*"
PIECE = re.compile(r"\x1b_G(.*?)\x1b\\|\x1b\[([\d;?]*)([A-Za-z])|(\r|\n)|([^\x1b\r\n])(" + MARK + ")", re.S)


class Terminal:
    def __init__(self, size, cell, command, pictures=True):
        self.size, self.cell, self.shows = size, cell, pictures
        self.images, self.open, self.cells, self.at, self.ink = {}, None, {}, [1, 1], 0
        self.fd, theirs = pty.openpty()
        fcntl.ioctl(theirs, termios.TIOCSWINSZ, struct.pack("HHHH", size[1], size[0], size[0] * cell[0], size[1] * cell[1]))
        # The program opens /dev/tty, so the pseudo-terminal has to be its controlling one.
        self.process = subprocess.Popen(command, stdin=theirs, stdout=theirs, start_new_session=True, preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0))
        os.close(theirs)

    def read(self, until, seconds=60):
        """Everything up to a mark, then what still follows at once. Returns the bytes and the time the mark came."""
        got, limit, came = bytearray(), time.time() + seconds, None
        while time.time() < limit:
            if select.select([self.fd], [], [], 0.03 if came else 0.5)[0]:
                try:
                    piece = os.read(self.fd, 1 << 20)
                except OSError:
                    break
                got += piece
                if came is None and until in got[-len(piece) - 16:]:
                    came = time.perf_counter()
            elif came:
                break
        if came is None:
            raise SystemExit(f"never came: {until!r}, got {bytes(got[-200:])!r}")
        return bytes(got), came

    def answer_questions(self):
        got, _ = self.read(b"\x1b[c")
        assert b"a=q,U=1" in got and b"\x1b[16t" in got
        yes = b"\x1b_Gi=1;OK\x1b\\" if self.shows else b""
        os.write(self.fd, b"\x1b[6;%d;%dt" % self.cell[::-1] + yes + b"\x1b[?62;4c")

    def take(self, data):
        for m in PIECE.finditer(data.decode()):
            if m[1] is not None:
                self.command(m[1])
            elif m[3] == "H":
                self.at = [int(n) for n in (m[2] or "1;1").split(";")]
            elif m[3] == "m":
                rgb = re.fullmatch(r"38;2;(\d+);(\d+);(\d+)", m[2])
                self.ink = int(rgb[1]) << 16 | int(rgb[2]) << 8 | int(rgb[3]) if rgb else 0
            elif m[5]:
                y, x = self.at
                before = self.cells.get((y, x - 1))
                if m[5] != PLACE:
                    self.cells[y, x] = None
                elif m[6]:
                    self.cells[y, x] = (self.ink, MARKS.index(ord(m[6][0])), MARKS.index(ord(m[6][1])))
                else:  # one without marks goes on from the cell before it
                    self.cells[y, x] = (self.ink, before[1], before[2] + 1)
                self.at[1] += 1

    def command(self, c):
        head, _, data = c.partition(";")
        keys = dict(k.split("=") for k in head.split(","))
        if keys.get("a") == "d":
            if keys["d"] == "I":
                self.images.pop(int(keys["i"]), None)
            return
        if "a" in keys:
            self.open = (keys, [])
        self.open[1].append(data)
        if keys.get("m") == "1":
            return
        keys, parts = self.open
        raw = base64.b64decode("".join(parts))
        if keys.get("t") == "f":
            raw = open(raw.decode(), "rb").read()
        if keys.get("o") == "z":
            raw = zlib.decompress(raw)
        size = int(keys["s"]), int(keys["v"])
        self.images[int(keys["i"])] = Image.open(io.BytesIO(raw)).convert("RGBA") if keys["f"] == "100" else Image.frombytes("RGBA", size, raw)

    def screen(self):
        (w, h), out = self.cell, Image.new("RGBA", (self.size[0] * self.cell[0], (self.size[1] - 1) * self.cell[1]))
        for (y, x), c in self.cells.items():
            if c:
                n, row, col = c
                out.paste(self.images[n].crop((col * w, row * h, col * w + w, row * h + h)), ((x - 1) * w, (y - 1) * h))
        return out


def main():
    pair = lambda s: tuple(map(int, s.split("x")))
    path = sys.argv[1]
    size, cell = pair(sys.argv[2]) if len(sys.argv) > 2 else (118, 36), pair(sys.argv[3]) if len(sys.argv) > 3 else (16, 33)
    page, show = Image.open(path).convert("RGBA"), os.path.join(os.path.dirname(os.path.abspath(__file__)), "show.py")
    high = (size[1] - 1) * cell[1]
    want = lambda top: page.crop((0, top * cell[1], size[0] * cell[0], top * cell[1] + high)).tobytes()
    bad = 0
    print(f"{size[0]}x{size[1]} cells of {cell[0]}x{cell[1]}: {size[0] * cell[0]}x{high} pixels")
    print("how     send   first bytes  equal  one row: bytes  median ms  worst ms  one page: bytes    ms  equal after")
    for how in "whole", "strips":
        for send in "raw", "zlib", "png", "file":
            t = Terminal(size, cell, [sys.executable, show, path, "--how", how, "--send", send])
            t.answer_questions()
            first, _ = t.read(END)
            t.take(first)
            before = t.screen().tobytes() == want(0)
            top, times, sizes, after = 0, [], [], want(0) != want(1)
            for key, step in [(b"j", 1)] * 12 + [(b" ", size[1] - 1)]:
                start = time.perf_counter()
                os.write(t.fd, key)
                got, came = t.read(END)
                times.append((came - start) * 1000)
                sizes.append(len(got))
                t.take(got)
                top += step
                after &= t.screen().tobytes() == want(top)
            os.write(t.fd, b"q")
            t.read(b"\x1b[?25h")
            t.process.wait(20)
            os.close(t.fd)
            bad += not (before and after)
            print(f"{how:7} {send:5} {len(first):12,}  {before!s:5} {statistics.median_low(sizes[:12]):15,} {statistics.median(times[:12]):10.1f} {max(times[:12]):9.1f} {sizes[12]:16,} {times[12]:5.0f}  {after}", flush=True)
    t = Terminal(size, cell, [sys.executable, show, path], pictures=False)
    t.answer_questions()
    got, _ = t.read(b"as text")
    print("without pictures:", "falls back, sends none" if b"a=T" not in got else "WRONG, sends pictures")
    t.process.wait(20)
    return int(bool(bad) or b"a=T" in got)


if __name__ == "__main__":
    sys.exit(main())
