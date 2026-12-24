"""Show a tall picture in a terminal pane and scroll it: j and k one row, space a page, q ends.

  show.py PICTURE [--how strips|whole] [--send raw|zlib|png|file] [--log FILE]

strips: the page is cut in pictures of 8 rows, each sent once; a scroll step only writes characters again.
whole: every step sends one picture of the whole view.
"""
import argparse, base64, fcntl, io, json, os, re, select, struct, sys, tempfile, termios, time, tty, zlib
from PIL import Image

ROWS = 8
PLACE = chr(0x10EEEE)
# The marks that say which row of a picture a cell has: the first of the list in the kitty protocol.
MARKS = [0x305, 0x30D, 0x30E, 0x310, 0x312, 0x33D, 0x33E, 0x33F, 0x346, 0x34A, 0x34B, 0x34C, 0x350, 0x351, 0x352, 0x357, 0x35B, 0x363, 0x364, 0x365,
         0x366, 0x367, 0x368, 0x369, 0x36A, 0x36B, 0x36C, 0x36D, 0x36E, 0x36F, 0x483, 0x484, 0x485, 0x486, 0x487, 0x592, 0x593, 0x594, 0x595, 0x597,
         0x598, 0x599, 0x59C, 0x59D, 0x59E, 0x59F, 0x5A0, 0x5A1, 0x5A8, 0x5A9, 0x5AB, 0x5AC, 0x5AF, 0x5C4, 0x610, 0x611, 0x612, 0x613, 0x614, 0x615]
NEON = "\x1b[38;2;184;44;255m"


def ask(fd):
    """The size in cells, the size of a cell in pixels, and whether pictures placed by characters are shown."""
    os.write(fd, b"\x1b[16t\x1b_Ga=q,U=1,i=1,s=1,v=1,f=24;AAAA\x1b\\\x1b[c")
    got, until = b"", time.time() + 2
    # Every terminal answers the last question, so its answer ends the wait for one that ignores the others.
    while not re.search(rb"\x1b\[\?[\d;]*c", got) and time.time() < until:
        if select.select([fd], [], [], 0.05)[0]:
            got += os.read(fd, 4096)
    rows, cols, wide, high = struct.unpack("HHHH", fcntl.ioctl(fd, termios.TIOCGWINSZ, b"\0" * 8))
    said = re.search(rb"\x1b\[6;(\d+);(\d+)t", got)
    cell = (int(said[2]), int(said[1])) if said else (wide // cols, high // rows) if wide and high else None
    return cols, rows, cell, b"\x1b_Gi=1;OK" in got, got, (wide, high)


def picture(number, image, cols, rows, how, folder):
    keys = f"a=T,U=1,q=2,i={number},c={cols},r={rows},s={image.width},v={image.height}"
    if how == "file":
        path = f"{folder}/{number}.rgba"
        with open(path, "wb") as f:
            f.write(image.tobytes())
        return f"\x1b_G{keys},f=32,t=f;{base64.b64encode(path.encode()).decode()}\x1b\\"
    if how == "png":
        out = io.BytesIO()
        image.save(out, "PNG", compress_level=1)
        keys, data = keys + ",f=100", out.getvalue()
    else:
        keys, data = (keys + ",f=32,o=z", zlib.compress(image.tobytes(), 1)) if how == "zlib" else (keys + ",f=32", image.tobytes())
    data = base64.b64encode(data).decode()
    parts = [data[i:i + 4096] for i in range(0, len(data), 4096)]
    return "".join(f"\x1b_G{keys + ',' if i == 0 else ''}m={int(i < len(parts) - 1)};{p}\x1b\\" for i, p in enumerate(parts))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("picture")
    ap.add_argument("--how", default="strips")
    ap.add_argument("--send", default="file")
    ap.add_argument("--log")
    o = ap.parse_args()
    fd = os.open("/dev/tty", os.O_RDWR)
    saved = termios.tcgetattr(fd)
    folder = tempfile.mkdtemp(dir=os.path.dirname(os.path.abspath(o.picture)))
    try:
        tty.setraw(fd)
        cols, rows, cell, shows, got, window = ask(fd)
        if o.log:
            with open(o.log, "w") as f:
                json.dump({"cols": cols, "rows": rows, "cell": cell, "shows": shows, "answers": repr(got), "window": window}, f)
        if not (shows and cell):
            os.write(fd, b"no pictures here: this is where the page comes as text\r\n")
            return
        view = rows - 1
        page = Image.open(o.picture).convert("RGBA").crop((0, 0, cols * cell[0], 4 * view * cell[1]))
        top, number, sent = 0, 1, {}

        def write(s):
            data = s.encode()
            while data:
                data = data[os.write(fd, data):]

        def draw():
            nonlocal number
            pictures, gone = "", ""
            size = ROWS if o.how == "strips" else view
            first = top // ROWS * ROWS if o.how == "strips" else top
            if o.how == "whole":
                gone = "".join(f"\x1b_Ga=d,d=I,i={n},q=2\x1b\\" for n in sent.values())
                sent.clear()
            for start in range(first, top + view, size):
                if start not in sent:
                    sent[start] = number
                    pictures += picture(number, page.crop((0, start * cell[1], page.width, (start + size) * cell[1])), cols, size, o.send, folder)
                    number += 1
            lines = ""
            for y in range(view):
                start = first + (top + y - first) // size * size
                n, row = sent[start], top + y - start
                lines += f"\x1b[{y + 1};1H\x1b[38;2;{n >> 16};{n >> 8 & 255};{n & 255}m{PLACE}{chr(MARKS[row])}{chr(MARKS[0])}{PLACE * (cols - 1)}"
            status = f"\x1b[{rows};1H\x1b[0m{NEON} row {top} \x1b[0m\x1b[K"
            # The old picture goes last, when nothing on the screen names it any more.
            write(pictures + "\x1b[?2026h\x1b[?25l" + lines + status + "\x1b[?2026l" + gone)

        draw()
        while True:
            for key in os.read(fd, 64).decode(errors="replace"):
                if key == "q":
                    write("\x1b_Ga=d,d=A,q=2\x1b\\\x1b[0m\x1b[2J\x1b[H\x1b[?25h")
                    return
                step = {"j": 1, "k": -1, " ": view}.get(key, 0)
                top = max(0, min(3 * view, top + step))
                draw()
    finally:
        termios.tcsetattr(fd, termios.TCSANOW, saved)
        for name in os.listdir(folder):
            os.remove(f"{folder}/{name}")
        os.rmdir(folder)


if __name__ == "__main__":
    main()
