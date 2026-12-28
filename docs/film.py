"""Makes docs/film.webp, the film of the README, and docs/viewer.png, the still in WALKTHROUGH.md, from the real program.

A shell runs in the pseudo-terminal of suite/pane.py, and every key of the story is typed into it. What the program sends is put together to a screen, as a terminal does it, and drawn with the time that it really took. The line at the bottom is the only thing that is added: it says which key was pressed.

    make film
"""
import os, pathlib, select, shutil, signal, sys, tempfile, time

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "suite"))
import look, pane
from PIL import Image, ImageDraw, ImageFont

SIZE, (W, H), BAR, GROUND = (96, 28), pane.CELL, 64, (18, 8, 28)
TICK = 0.05
MENLO, LABEL = (ImageFont.truetype(f, s) for f, s in (("/System/Library/Fonts/Menlo.ttc", 26), ("/System/Library/Fonts/HelveticaNeue.ttc", 32)))
OPEN = "page-engine suite/looks/cards.html"

# What is typed, the key as the line names it, what the line says, what must be on the screen then, and how long to watch.
STORY = [
    (OPEN + "\r", "", "Open an HTML file in the terminal", lambda t: t.screen(), 2.2),
    ("d", "d", "half a page down", None, 1.2),
    ("?", "?", "names the keys in the last line", lambda t: "j k" in t.status(), 2.2),
    ("g", "g", "to the start", None, 1),
    ("f", "f", "puts a letter on each link", pane.labels, 1.8),
    ("a", "a", "follows the first link", lambda t: "How a line" in t.status(), 2),
    (" ", "space", "a page down", None, 1.6),
    ("H", "H", "back to the page before", lambda t: "Three cards" in t.status(), 1.5),
    ("/card", "/", "search", lambda t: "/card" in t.status(), 0.6),
    ("\r", "Enter", "marks the first match", lambda t: "1 of" in t.status(), 1.5),
    ("n", "n", "the next match", lambda t: "2 of" in t.status(), 1.2),
    ("q", "q", "quit, and the terminal is as it was", lambda t: "$" in t.line(2), 1.8),
]


class Recorder:
    def __init__(self, terminal):
        self.t, self.frames, self.says = terminal, [], ("", "")

    def watch(self, seconds, until=None):
        """Keeps the screen every TICK for this long, or until something is there."""
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            tick = time.monotonic() + TICK
            while (left := tick - time.monotonic()) > 0:
                if select.select([self.t.fd], [], [], left)[0]:
                    self.t.take(self.t.decoder.decode(os.read(self.t.fd, 1 << 20)))
            if not self.t.modes.get("2026"):  # else the program is in the middle of a screen
                self.frames.append((time.monotonic(), dict(self.t.cells), dict(self.t.images), self.says))
            if until and until(self.t):
                return
        if until:
            sys.exit(f"{self.says} did not come: {self.t.status()!r} {self.t.rows()[:3]}")


def drawn(cells, images, says):
    shot = Image.new("RGB", (SIZE[0] * W, SIZE[1] * H + BAR), GROUND)
    pen, pictures = ImageDraw.Draw(shot), {n: Image.frombytes("RGBA", (SIZE[0] * W, len(raw) // (SIZE[0] * W * 4)), raw) for n, raw in images.items() if raw}
    for (y, x), (char, *rest) in cells.items():
        at = (x - 1) * W, (y - 1) * H
        if char == pane.PLACE:
            number, row, col, _ = rest
            if number in pictures:
                shot.paste(pictures[number].crop((col * W, row * H, col * W + W, row * H + H)), at)
            continue
        fore, back = rest
        if back:
            pen.rectangle((*at, at[0] + W - 1, at[1] + H - 1), fill=back)
        if char != " ":
            pen.text((at[0], at[1] + 1), char, font=MENLO, fill=fore or look.TEXT)
    key, words = says
    top, x = SIZE[1] * H, 20
    pen.rectangle((0, top, shot.width, shot.height), fill=(32, 16, 48))
    if key:
        wide = pen.textlength(key, font=LABEL)
        pen.rounded_rectangle((x, top + 10, x + wide + 28, top + BAR - 10), 8, fill=look.STOPS[0])
        pen.text((x + 14, top + BAR // 2), key, font=LABEL, fill=GROUND, anchor="lm")
        x += wide + 46
    pen.text((x, top + BAR // 2), words, font=LABEL, fill=look.TEXT, anchor="lm")
    return shot


def record(folder):
    shutil.copytree(ROOT / "suite/looks", folder / "suite/looks")
    env = {"PATH": f"{ROOT}/target/release:/usr/bin:/bin", "TERM": "xterm-256color", "PS1": "$ ", "HISTFILE": "", "BASH_SILENCE_DEPRECATION_WARNING": "1"}
    t = pane.Terminal(folder, ["/bin/bash", "--norc", "--noprofile", "--noediting", "-i"], SIZE, env=env)
    try:
        # The class writes a line of its own before the shell starts.
        t.until(lambda: "$" in t.line(2))
        t.press("clear\r")
        t.until(lambda: t.line(1) == "$")
        film, still = Recorder(t), None
        film.says = STORY[0][1:3]
        film.watch(0.3)
        for typed, key, words, there, seconds in STORY:
            film.says = key, words
            # The command is typed two letters at a time, so that the page is seen soon.
            parts = [OPEN[i:i + 2] for i in range(0, len(OPEN), 2)] + ["\r"] if typed.startswith(OPEN) else typed
            for part in parts:
                t.press(part)
                if len(parts) > 1 and part != "\r":
                    film.watch(TICK if typed.startswith(OPEN) else 0.15)
            if there:
                film.watch(20, there)
            film.watch(seconds)
            if key == "f":
                still = film.frames[-1]
        if t.unknown:
            sys.exit(f"the terminal does not know {t.unknown[:5]}")
        return film.frames, still
    finally:
        t.signal(signal.SIGKILL)
        t.ended()  # reads the rest, since a Mac keeps a process until its terminal is read
        t.close()


def main():
    (ROOT / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as folder:
        frames, still = record(pathlib.Path(folder).resolve())
    shots, times = [], []
    for i, frame in enumerate(frames):
        long = round(1000 * ((frames[i + 1][0] if i + 1 < len(frames) else frame[0] + TICK) - frame[0]))
        if i and frame[1:] == frames[i - 1][1:]:
            times[-1] += long
        else:
            shots.append(drawn(*frame[1:]))
            times.append(long)
    out = ROOT / "docs/film.webp"
    shots[0].save(out, save_all=True, append_images=shots[1:], duration=times, loop=0, quality=80, method=6)
    drawn(*still[1:]).crop((0, 0, SIZE[0] * W, SIZE[1] * H)).save(ROOT / "docs/viewer.png", optimize=True)
    print(f"docs/film.webp: {len(shots)} pictures, {sum(times) / 1000:.1f} seconds, {out.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
