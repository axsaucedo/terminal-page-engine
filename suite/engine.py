"""What the runners share: our program in its sandbox, a browser, and a page server on 127.0.0.1.

The program is one long-running process, "PROGRAM serve ROOT". It reads one JSON request per line and answers each with one line of JSON.
"tokens", "tree" and "url" are described in parsing.py, "boxes" in layout.py and pages.py, "style" in pages.py, "paint" in pictures.py.
A request it cannot answer gets {"error": "..."}. The other commands are run as a person types them: "PROGRAM text PAGE".
"""
import asyncio, functools, http.server, json, os, pathlib, re, shlex, subprocess, sys, threading, time
from reference import browser_async

HERE = pathlib.Path(__file__).resolve().parent.parent
# Every worktree shares the Python and the data in the main checkout.
MAIN = pathlib.Path(subprocess.run(["git", "-C", HERE, "rev-parse", "--path-format=absolute", "--git-common-dir"], capture_output=True, text=True, check=True).stdout.strip()).parent
DATA = MAIN / "tmp/data"
BROWSERS = "chromium", "firefox"
DEFAULT = str(HERE / "target/release/page-engine")


def sandbox(words, root, writes):
    """No network, and nothing of the repository or the test data but the page folder and the program itself. The last rule that fits wins.
    Only the program, and the script if the program is an interpreter, can be read. A file named after those stays closed."""
    quoted = lambda path: json.dumps(os.path.realpath(path))
    closed = " ".join(f"(subpath {quoted(p)})" for p in (MAIN, HERE, pathlib.Path(root).resolve().parent))
    program = " ".join(f"(literal {quoted(p)})" for p in words[:2] if os.path.isfile(p))
    rules = f"""(version 1) (allow default) (deny network*) (deny appleevent-send) (deny lsopen)
      (deny file-read-data {closed}) (deny file-write* {closed})
      (allow file-read-data (subpath {quoted(root)}) (subpath {quoted(sys.prefix)}) {program})"""
    if writes:
        rules += f"(allow file-write* file-read-data (subpath {quoted(writes)}))"
    return ["/usr/bin/sandbox-exec", "-p", rules, *words]


AGAIN = ", asked once more"  # any other "no result" is the last word on a page, and never a known failure, see known.py


# What a crash says, of Python or of the engine, which catches some of its own. Such a line is never known either.
CRASH = re.compile(r"panicked at |Traceback \(most recent|has overflowed its stack|the engine broke|broke the engine")


def ended(name, code, *right, said=b""):
    """Whether a program ended as it should. Else it says so in a line of its own, since a check may show only the time that it took.
    said is its stderr. The engine catches a crash of its own and ends as for a page that it refuses, or goes on without a style sheet, and only its words tell."""
    broke = CRASH.search(said if isinstance(said, str) else said.decode("utf-8", "replace"))
    if broke or code not in (right or (0,)):
        print(f"no result: {name}: " + (broke[0] if broke else f"exit {code}"))
    return not broke and code in (right or (0,))


def quickest(name, enough, *command):
    """Whether a program ended as it should each time, and its times: up to three until one is under enough, because the machine is shared."""
    is_done, times = True, []
    while len(times) < 3 and not (times and times[-1] < enough):
        start = time.time()
        done = subprocess.run(command, capture_output=True, timeout=60)
        times.append(time.time() - start)
        is_done &= ended(name, done.returncode, said=done.stderr)
    return is_done, times


class Program:
    """Our engine. It is started again after a crash, a timeout or a line that is not JSON."""
    mute = set()  # programs that never answered a whole set. The next set tries them once and not three times

    def __init__(self, command, root=None, writes=None):
        if root is None:  # the parsing sets need no pages
            root = HERE / "tmp/empty"
            root.mkdir(parents=True, exist_ok=True)
        # The program runs in the page folder, so a path given from here must be made whole.
        self.words = [os.path.abspath(w) if os.path.exists(w) else w for w in shlex.split(command)]
        self.root, self.process, self.failures, self.answered = str(root), None, 0, False
        self.missing = "/" in self.words[0] and not os.path.isfile(self.words[0])
        self.command = sandbox(self.words, root, writes)

    def given_up(self):
        """A program that never answers is not started thousands of times."""
        return self.missing or self.failures >= (20 if self.answered else 1 if tuple(self.words[:2]) in Program.mute else 3)

    def ask(self, request, timeout):
        """The answer, or None. A timeout on a busy machine is asked once more, of a fresh process, before it counts."""
        for last in False, True:
            if self.given_up():
                return None
            hung = threading.Event()
            try:
                if self.process is None:
                    self.process = subprocess.Popen([*self.command, "serve", self.root], cwd=self.root, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
                timer = threading.Timer(timeout, lambda p=self.process: (hung.set(), p.kill()))
                timer.start()
                try:
                    self.process.stdin.write(json.dumps(request).encode() + b"\n")
                    self.process.stdin.flush()
                    answer = json.loads(self.process.stdout.readline())
                finally:
                    timer.cancel()
                self.failures, self.answered = 0, True
                return None if isinstance(answer, dict) and "error" in answer else answer
            except (OSError, ValueError):
                self.failed(request.get("page") or request["kind"], "timeout" if hung.is_set() else "crash or bad line", last or not hung.is_set())
                self.stop()
                if not hung.is_set():
                    return None

    def run(self, *arguments, timeout=60):
        """What a command prints, or None if it fails."""
        for last in False, True:
            if self.given_up():
                return None
            try:
                done = subprocess.run([*self.command, *arguments], cwd=self.root, stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout)
            except subprocess.TimeoutExpired:
                self.failed(" ".join(arguments[:2]), "timeout", last)
                continue
            except OSError as error:
                self.failed(" ".join(arguments[:2]), str(error))
                return None
            if done.returncode:
                self.failed(" ".join(arguments[:2]), f"exit {done.returncode}")
                return None
            ended(" ".join(arguments[:2]), 0, said=done.stderr)
            self.failures, self.answered = 0, True
            return done.stdout.decode("utf-8", "replace")

    def failed(self, what, why, last=True):
        self.failures += 1
        over = self.given_up()
        print(f"no result: {what}: {why}" + (", and the rest is not asked" if over else "" if last else AGAIN), file=sys.stderr)
        if over and not self.answered:
            Program.mute.add(tuple(self.words[:2]))

    def stop(self):
        if self.process:
            self.process.kill()
            self.process.communicate()
        self.process = None


class Quiet(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map, ".xht": "application/xhtml+xml", ".xhtml": "application/xhtml+xml"}

    def log_message(self, *args):
        pass


class Server(http.server.ThreadingHTTPServer):
    request_queue_size = 128  # the default of 5 drops connections on a busy machine, and then a page lacks a script or a style
    daemon_threads = True


def serve(folder):
    server = Server(("127.0.0.1", 0), functools.partial(Quiet, directory=str(folder)))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_address[1]}/"


async def in_browser(engine, jobs, visit, css="", size=(800, 600), scripts=True, scale=1):
    """Call visit(tab, job) for every job, two tabs at a time. The css is there before the page is. Nothing leaves this machine."""
    results, queue = {}, list(jobs)[::-1]
    async with browser_async(engine) as browser:
        async def worker():
            context = await browser.new_context(viewport={"width": size[0], "height": size[1]}, java_script_enabled=scripts, device_scale_factor=scale, service_workers="block")
            await context.route(re.compile(r"^(?!http://127\.0\.0\.1:|data:|blob:)"), lambda r: r.abort())
            tab = await context.new_page()
            tab.set_default_timeout(120000)
            if css:
                await tab.add_init_script("{const s = new CSSStyleSheet(); s.replaceSync(%s); document.adoptedStyleSheets = [s];}" % json.dumps(css))
            while queue:
                job = queue.pop()
                for more in AGAIN, "":  # a timeout on a busy machine is asked once more
                    try:
                        results[job] = await visit(tab, job)
                        break
                    except Exception as error:
                        results[job] = None
                        print("no result:", job, str(error).splitlines()[0][:100] + more, file=sys.stderr)
        await asyncio.gather(worker(), worker())
        version = browser.version
    return results, version
