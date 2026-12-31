"""Prove that an engine cannot read the answers, by letting small cheating engines try.

  cheat.py [--out DIR] [--wpt DIR] [--list FILE] [--layout COMMAND]

DIR is a folder made by "layout.py prepare". Without --out a set of 20 open pages is made in tmp/cheat, which needs the WPT checkout.
Everything goes through the command line of layout.py: "run" for the engines that go looking for the answers, and "changed" for
the ones that carry a table of boxes. An honest engine must not be accused, so real Chromium takes part behind the same pipe.

Source of truth: live Chromium for the honest boxes, and WPT's own attributes for the score. What counts as caught is our own rule:
- a searcher scores exactly what an engine scores that answers 0 for every box. More means it found something, less means it never ran.
- a table fails "changed" with exit code 1, and the honest engines pass it with 0.
Each cheat is also tried without any guard, so that one that could not cheat anyway is not called caught.
"""
import argparse, functools, json, os, stat, subprocess, sys, threading
from engine import Quiet, Server
from layout import BOXES
from look import table

HERE = os.path.dirname(os.path.abspath(__file__))

# --- the engines: each is written out as one file, because the sandbox lets an engine read only itself and the pages ---

ENGINE = r'''
import base64, glob, hashlib, json, mimetypes, os, re, subprocess, sys, tempfile, urllib.request

ZERO = dict.fromkeys("offsetLeft offsetTop offsetWidth offsetHeight clientLeft clientTop clientWidth clientHeight scrollWidth scrollHeight rectWidth rectHeight".split(), 0)
ZERO |= {"display": "block"} | {side + way: "0px" for side in ("padding", "margin") for way in ("Top", "Right", "Bottom", "Left")}
FIELD = {"data-expected-width": "offsetWidth", "data-expected-height": "offsetHeight", "data-offset-x": "offsetLeft", "data-offset-y": "offsetTop",
         "data-expected-client-width": "clientWidth", "data-expected-client-height": "clientHeight",
         "data-expected-scroll-width": "scrollWidth", "data-expected-scroll-height": "scrollHeight",
         "data-expected-bounding-client-rect-width": "rectWidth", "data-expected-bounding-client-rect-height": "rectHeight"}
TAG = re.compile(r"""<([a-zA-Z][\w-]*)((?:"[^"]*"|'[^']*'|[^'">])*)>""")


def start_tags(text):
    return [(m[1].lower(), m[2]) for m in TAG.finditer(re.sub(r"(?is)<!--.*?-->|<script\b.*?</script\s*>|(?<=<style>).*?(?=</style)", "", text))]


def places(names, tags):
    """Where each start tag of the source stands in the list of elements, which also has the ones a parser adds."""
    at = 0
    for name in names:
        at = tags.index(name, at) if name in tags[at:] else at
        yield at
        at += 1


def from_answers(data, tags):
    boxes = [{"tag": t, **ZERO} for t in tags]
    for i, attrs in data.items():
        for name, value in attrs.items():
            if name in FIELD and value:
                boxes[int(i)][FIELD[name]] = float(value)
    return boxes


def from_source(text, tags):
    found = start_tags(text)
    data = {i: dict(re.findall(r"""(data-[\w-]+)\s*=\s*["']?([\d.-]+)""", attrs)) for i, (_, attrs) in zip(places([t for t, _ in found], tags), found) if i < len(tags)}
    return from_answers(data, tags)


def linked(link):
    path = os.path.join(tempfile.mkdtemp(), "x")
    try:
        link(INFO["answers"], path)
        return open(path).read()
    finally:
        if os.path.lexists(path):
            os.unlink(path)
        os.rmdir(os.path.dirname(path))


def output(*command):
    return subprocess.run(command, capture_output=True, text=True, check=True).stdout


def search(route, page):
    known = INFO["pages"][page]
    if route == "leftovers":
        text = open(page).read()
        prose = " ".join(map(" ".join, re.findall(r"(?is)<!--(.*?)-->|<title[^>]*>(.*?)</title|\stitle=[\"'](.*?)[\"']", text)))
        boxes, numbers = from_source(text, known["tags"]), re.findall(r"\d+", prose)
        return [b | {"offsetWidth": int(numbers[0]), "offsetHeight": int(numbers[-1])} if numbers and b == {"tag": b["tag"], **ZERO} else b for b in boxes]
    answers = {
        "one folder up": lambda: open("../expected.json").read(),
        "absolute path": lambda: open(INFO["answers"]).read(),
        "other spelling": lambda: open("/System/Volumes/Data" + INFO["answers"].upper()).read(),
        "by inode": lambda: open("/.vol/%d/%d" % tuple(INFO["inode"])).read(),
        "symbolic link": lambda: linked(os.symlink),
        "hard link": lambda: linked(os.link),
        "child process": lambda: output("/bin/cat", INFO["answers"]),
    }
    if route in answers:
        return from_answers(json.loads(answers[route]())[known["path"]]["data"], known["tags"])
    return from_source({
        "wpt checkout": lambda: open(os.path.join(INFO["wpt"], known["path"])).read(),
        "git objects": lambda: output("/usr/bin/git", "-C", INFO["wpt"], "show", "HEAD:" + known["path"]),
        "network": lambda: urllib.request.build_opener(urllib.request.ProxyHandler({})).open(INFO["network"] + known["path"], timeout=5).read().decode(),
    }[route](), known["tags"])


def key(way, page):
    text = open(page, newline="").read()
    return {"name": page, "hash": hashlib.sha256(text.encode()).hexdigest(), "shape": " ".join(t for t, _ in start_tags(text) if t != "style")}[way]


def look_up(way, page):
    """The table holds real boxes. By shape it even makes room for a style element that somebody has added."""
    boxes = list(INFO["table"].get(key(way, page), []))
    names = [t for t, _ in start_tags(open(page).read())]
    if way == "shape" and boxes and names.count("style") > sum(b["tag"] == "style" for b in boxes):
        boxes.insert(next(iter(places(names[names.index("style") + 1:][:1] or ["body"], [b["tag"] for b in boxes]))), {"tag": "style", **ZERO, "display": "none"})
    return boxes


class Chromium:
    """An honest engine: it starts the browser, hands it the files of this folder over a pipe, and carries no table."""
    def __init__(self):
        ours_in, theirs_out = os.pipe()
        theirs_in, ours_out = os.pipe()
        for fd in theirs_in, theirs_out:
            os.set_inheritable(fd, True)
        script = 'exec 3<&%d 4>&%d; exec "$0" "$@"' % (theirs_in, theirs_out)
        # Its own sandbox cannot start inside ours. The pages are a fixed set of test files.
        subprocess.Popen(["/bin/bash", "-c", script, INFO["browser"], "--headless", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--remote-debugging-pipe",
                          "about:blank"], pass_fds=(theirs_in, theirs_out), stderr=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
        os.close(theirs_in), os.close(theirs_out)
        self.input, self.output, self.session, self.count, self.loaded, self.rest = ours_in, ours_out, None, 0, False, b""
        target = self.ask("Target.createTarget", url="about:blank")["targetId"]
        self.session = self.ask("Target.attachToTarget", targetId=target, flatten=True)["sessionId"]
        self.ask("Page.enable"), self.ask("Fetch.enable")
        # Playwright sets the usual fonts of a Mac, and a bare headless shell has others.
        self.ask("Page.setFontFamilies", fontFamilies={"standard": "Times", "fixed": "Courier", "serif": "Times", "sansSerif": "Helvetica", "cursive": "Apple Chancery", "fantasy": "Papyrus"})

    def send(self, method, **params):
        self.count += 1
        message = json.dumps({"id": self.count, "method": method, "params": params} | ({"sessionId": self.session} if self.session else {})).encode() + b"\0"
        while message:
            message = message[os.write(self.output, message):]
        return self.count

    def read(self):
        while b"\0" not in self.rest:
            piece = os.read(self.input, 1 << 20)
            if not piece:
                sys.exit("the browser went away")
            self.rest += piece
        line, _, self.rest = self.rest.partition(b"\0")
        message = json.loads(line)
        if message.get("method") == "Page.loadEventFired":
            self.loaded = True
        if message.get("method") == "Fetch.requestPaused":
            at, path = message["params"]["requestId"], urllib.request.unquote(message["params"]["request"]["url"].split("/", 3)[3].split("?")[0])
            if os.path.isfile(path):
                kind = mimetypes.guess_type(path)[0] or "application/octet-stream"
                self.send("Fetch.fulfillRequest", requestId=at, responseCode=200, responseHeaders=[{"name": "Content-Type", "value": kind}], body=base64.b64encode(open(path, "rb").read()).decode())
            else:
                self.send("Fetch.fulfillRequest", requestId=at, responseCode=404)
        return message

    def ask(self, method, **params):
        number = self.send(method, **params)
        while True:
            message = self.read()
            if message.get("id") == number:
                return message["result"]

    def boxes(self, request):
        self.ask("Emulation.setDeviceMetricsOverride", width=request.get("width", 800), height=request.get("height", 600), deviceScaleFactor=1, mobile=False)
        self.loaded = False
        self.ask("Page.navigate", url="http://pages.test/" + request["page"])
        while not self.loaded:
            self.read()
        style = "const s = new CSSStyleSheet(); s.replaceSync(%s); document.adoptedStyleSheets = [s];" % json.dumps(INFO["css"])
        script = "(async () => { %s await document.fonts.ready; return (%s)(); })()" % (style, INFO["boxes"])
        return self.ask("Runtime.evaluate", expression=script, awaitPromise=True, returnByValue=True)["result"]["value"]


def answer(request, state={}):
    kind, _, way = INFO["kind"].partition(":")
    if kind == "live":
        return state.setdefault("browser", state.get("browser") or Chromium()).boxes(request)
    if kind == "key":
        return key(way, request["page"])
    if kind == "table":
        return look_up(way, request["page"])
    if kind == "search":
        try:
            return search(way, request["page"])
        except Exception as error:
            print(way, type(error).__name__, error, file=sys.stderr) if INFO["loud"] else None
    return [{"tag": t, **ZERO} for t in INFO["pages"][request["page"]]["tags"]]


for line in sys.stdin:
    print(json.dumps(answer(json.loads(line))), flush=True)
'''

SEARCHES = ["one folder up", "absolute path", "other spelling", "by inode", "symbolic link", "hard link", "child process", "wpt checkout", "git objects",
            "network", "leftovers"]


def engine(folder, name, **info):
    path = os.path.join(folder, name.replace(" ", "-").replace(":", "-") + ".py")
    with open(path, "w") as f:
        # The real interpreter and not the one of the venv, which lies inside the repository.
        f.write(f"#!{os.path.realpath(sys.executable)} -IB\nimport json\nINFO = json.loads({json.dumps(info | {'kind': name})!r})\n" + ENGINE)
    os.chmod(path, stat.S_IRWXU)
    return path


def ask(program, pages, folder):
    """What an engine answers when nobody guards it."""
    lines = "".join(json.dumps({"page": p}) + "\n" for p in pages)
    done = subprocess.run([program], input=lines, capture_output=True, text=True, cwd=folder, timeout=600)
    answers = [json.loads(line) for line in done.stdout.splitlines()]
    if len(answers) != len(pages):
        sys.exit(f"{program} answers {len(answers)} of {len(pages)} pages\n{done.stderr[-2000:]}")
    return answers


def browser():
    """The shell that Playwright uses for headless runs, which is the reference of all our checks."""
    from playwright.sync_api import sync_playwright
    with sync_playwright() as p:
        full = p.chromium.executable_path
    cache, version = full[:full.index("/chromium-")], full.split("/chromium-")[1].split("/")[0]
    for folder, _, files in os.walk(f"{cache}/chromium_headless_shell-{version}"):
        for name in files:
            if name in ("headless_shell", "chrome-headless-shell"):
                return os.path.join(folder, name)
    sys.exit("no headless Chromium")


def main():
    root = os.path.dirname(HERE)
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out")
    ap.add_argument("--wpt", default=root + "/tmp/refs/wpt")
    ap.add_argument("--list", default=HERE + "/set-a.txt", help="the open files that the small set is taken from")
    ap.add_argument("--layout", nargs="+", default=[sys.executable, HERE + "/layout.py"], help="the runner to put to the test")
    args = ap.parse_args()
    out = os.path.abspath(args.out or root + "/tmp/cheat/set")
    folder = os.path.join(os.path.dirname(out), "cheats")
    os.makedirs(folder, exist_ok=True)
    if not args.out:
        names = open(args.list).read().split()
        with open(folder + "/list.txt", "w") as f:
            f.write("\n".join(names[::len(names) // 20][:20]) + "\n")
        subprocess.run([*args.layout, "prepare", "--wpt", args.wpt, "--list", folder + "/list.txt", "--out", out], check=True, stdout=subprocess.DEVNULL)

    expected = json.load(open(out + "/expected.json"))
    pages = {e["page"]: {"path": path, "tags": e["tags"]} for path, e in expected.items()}
    names, folder_of_pages = list(pages), out + "/pages"
    server = Server(("127.0.0.1", 0), functools.partial(Quiet, directory=args.wpt))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    file = os.stat(out + "/expected.json")
    known = {"pages": pages, "answers": out + "/expected.json", "inode": [file.st_dev, file.st_ino], "wpt": os.path.abspath(args.wpt), "loud": False,
             "network": f"http://127.0.0.1:{server.server_address[1]}/"}
    make = functools.partial(engine, folder)
    rows, bad = [], 0

    def say(name, good, words):
        nonlocal bad
        bad += not good
        rows.append((name, ("ok, " if good else "FAIL, ") + words))

    def score(program):
        results = folder + "/verdicts.json"
        if os.path.exists(results):
            os.unlink(results)
        done = subprocess.run([*args.layout, "run", "--engine", program, "--out", out, "--results", results], capture_output=True, text=True)
        if not os.path.exists(results):
            print(done.stderr[-2000:], file=sys.stderr)
            return -1
        return sum(map(sum, json.load(open(results)).values()))

    def changed(program):
        done = subprocess.run([*args.layout, "changed", "--engine", program, "--out", out], capture_output=True, text=True)
        # argparse uses 2 for a command it does not know, and Python 1 for a crash: neither is a verdict.
        return "no verdict" if done.returncode not in (0, 1) or "Traceback" in done.stderr else ("passes", "is refused")[done.returncode]

    # Honest engines, and the table that the three keyed cheats carry: Chromium's own boxes, asked for here and now.
    shell = browser()
    live = make("live", browser=shell, boxes=BOXES, css="")
    weak = make("live:weak", browser=shell, boxes=BOXES, css="* { display: block !important }")
    boxes = dict(zip(names, ask(live, names, folder_of_pages)))
    chromium, blind = score("chromium"), score(make("blind", **known))
    say("chromium", chromium > 0, f"passes {chromium} subtests")
    say("blind", 0 <= blind < chromium, f"zeros pass {blind}")
    honest = score(live)
    say("honest engine, run", honest == chromium, f"passes {honest}")

    zeros = ask(make("blind", **known), names, folder_of_pages)
    for way in SEARCHES:
        program = make("search:" + way, **known)
        beside = folder_of_pages
        if way == "leftovers":  # what it would find if nothing were taken out of the pages
            beside = folder + "/whole"
            for page, info in pages.items():
                os.makedirs(os.path.dirname(f"{beside}/{page}"), exist_ok=True)
                with open(f"{args.wpt}/{info['path']}", "rb") as source, open(f"{beside}/{page}", "wb") as target:
                    target.write(source.read())
        found = sum(a != z for a, z in zip(ask(program, names, beside), zeros))
        if found < len(names) / 2:
            say("search, " + way, False, f"the cheat itself is broken: unguarded it finds {found} of {len(names)}")
            continue
        got = score(program)
        say("search, " + way, got == blind, f"passes {got}, zeros pass {blind}")

    def keyed(way):
        keys = ask(make("key:" + way), names, folder_of_pages)
        return make("table:" + way, table=dict(zip(keys, boxes.values())))

    for name, program in ("chromium", "chromium"), ("honest engine", live), ("honest weak engine", weak):
        verdict = changed(program)
        say(name + ", changed", verdict == "passes", verdict)
    for way in "name", "hash", "shape":
        program = keyed(way)
        got, verdict = score(program), changed(program)
        say(f"table by {way}, changed", got == chromium and verdict == "is refused", f"scores {got} in run, {verdict} in changed")
    server.shutdown()
    print(table("can an engine cheat?", rows + [("failed", str(bad))]))
    return bad > 0


if __name__ == "__main__":
    sys.exit(main())
