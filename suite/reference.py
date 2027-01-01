"""The reference browsers: one Chromium and one Firefox for the whole run, shared by every script of every worktree.

  with browser("chromium") as b: ...            async with browser_async("firefox") as b: ...
  reference.py stop                             stop both now

The first script that needs a browser starts it, and later ones connect to it. The laptop is shared by many runs, so only one script at a time
uses the browsers and the others wait for their turn. A script started by the one that has the turn shares it. A browser that nobody has used
for 20 minutes stops by itself, so a script that is killed leaves nothing behind for long.
"""
import contextlib, faulthandler, fcntl, json, os, pathlib, re, signal, socket, subprocess, sys, time, urllib.parse

HERE = pathlib.Path(__file__).resolve().parent.parent
MAIN = pathlib.Path(subprocess.run(["git", "-C", HERE, "rev-parse", "--path-format=absolute", "--git-common-dir"], capture_output=True, text=True, check=True).stdout.strip()).parent
PLACE = MAIN / "tmp/browsers"
IDLE = 20 * 60
OLD = 2 * 3600  # a Firefox of four hours took connections and opened no page any more
MOST = 30 * 60  # for one turn. A browser can lose an answer, and Playwright waits for it without end while all other scripts wait too.
SHARED = "PAGE_ENGINE_HAS_THE_BROWSERS"
DEAD = re.compile(r"^RuntimeError: (\w+ does not start), see .*$", re.M)  # what address says. Each script behind it would wait as long again
held = 0


@contextlib.contextmanager
def turn():
    global held
    if held or SHARED in os.environ:
        yield
        return
    PLACE.mkdir(parents=True, exist_ok=True)
    with open(PLACE / "lock", "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print("another script uses the browsers, waiting for its end", file=sys.stderr, flush=True)
            fcntl.flock(lock, fcntl.LOCK_EX)
        held, os.environ[SHARED] = 1, "1"
        faulthandler.dump_traceback_later(MOST, exit=True)  # says where it hangs and ends with an error
        try:
            yield
        finally:
            faulthandler.cancel_dump_traceback_later()
            held = 0
            del os.environ[SHARED]


def running(name):
    """Its address, if it answers."""
    try:
        address = json.loads((PLACE / f"{name}.json").read_text())["address"]
        at = urllib.parse.urlsplit(address)  # its host is 127.0.0.1 or [::1], as the machine resolves localhost
        socket.create_connection((at.hostname, at.port), 5).close()
        os.utime(PLACE / f"{name}.json")
        return address
    except (OSError, ValueError, LookupError):
        return None


def address(name):
    if not (found := running(name)):
        (PLACE / f"{name}.json").unlink(missing_ok=True)
        with open(PLACE / f"{name}.log", "w") as log:
            subprocess.Popen([sys.executable, __file__, "keep", name], stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True, cwd=PLACE)
        end = time.monotonic() + 180  # a busy machine
        while not (found := running(name)):
            if time.monotonic() > end:
                print("\n".join((PLACE / f"{name}.log").read_text(errors="replace").splitlines()[-60:]), file=sys.stderr, flush=True)
                raise RuntimeError(f"{name} does not start, see {PLACE}/{name}.log")
            time.sleep(0.2)
    return found


@contextlib.contextmanager
def browser(name):
    from playwright.sync_api import sync_playwright
    with turn(), sync_playwright() as p:
        one = getattr(p, name).connect(address(name))
        try:
            yield one
        finally:
            one.close()  # only the connection and its pages


@contextlib.asynccontextmanager
async def browser_async(name):
    from playwright.async_api import async_playwright
    with turn():
        async with async_playwright() as p:
            one = await getattr(p, name).connect(address(name))
            try:
                yield one
            finally:
                await one.close()


def is_free():
    with open(PLACE / "lock", "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return True
        except BlockingIOError:
            return False


def keep(name):
    """Runs beside the browser and ends with it."""
    server = subprocess.Popen([sys.executable, "-m", "playwright", "launch-server", "--browser", name], stdout=subprocess.PIPE, text=True, start_new_session=True)
    # Python only starts the real server, so the whole group is told to stop. The server then closes its browser.
    stop = lambda *_: os.killpg(server.pid, signal.SIGTERM)
    signal.signal(signal.SIGTERM, stop)
    note = PLACE / f"{name}.json"
    line = server.stdout.readline().strip()
    if line:
        part = PLACE / f"{name}.part"
        part.write_text(json.dumps({"address": line, "keeper": os.getpid()}))
        part.rename(note)
    def is_mine():  # and not that of a newer browser
        try:
            return json.loads(note.read_text())["keeper"] == os.getpid()
        except (OSError, ValueError):
            return False

    start = time.time()
    while server.poll() is None:
        time.sleep(1)
        if is_free():
            if not is_mine():
                stop()
            elif time.time() - note.stat().st_mtime > IDLE or time.time() - start > OLD:
                note.unlink()  # so that the next script starts a new one
                stop()
        elif is_mine():
            os.utime(note)
    if is_mine():
        note.unlink()


if __name__ == "__main__":
    if sys.argv[1:2] == ["keep"]:
        keep(sys.argv[2])
    elif sys.argv[1:] == ["stop"]:
        for note in PLACE.glob("*.json"):
            note.unlink()  # its keeper sees that and stops the browser
    else:
        sys.exit(__doc__)
