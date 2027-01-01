"""make test-all: run every check there is, the held ones too, and count them. Fails if one fails, or if one did not run.

  everything.py [--engine ENGINE] [--turn COMMAND]

make test runs in three pieces and each held script is a piece of its own. COMMAND is put before every piece, for a machine where the browser
has to be shared. The output of each piece is kept in tmp/test-all. The cases of the open sets that never passed are let through, as in make test, and
stand as a number of their own. In the held sets and scripts every case that is wrong counts as failed.

What fails and stands in suite/known.txt is known (see known.py): it is counted, and does not make this fail. A case that is not in it does, and so do
a crash, a piece that was cut off and one that ended with an error that no case explains.
"""
import argparse, hashlib, os, re, shlex, subprocess, sys, time

import known, look, score
from engine import DATA, DEFAULT, HERE, MAIN

REFS, HELD_DATA, OUT, HOLDOUT = MAIN / "tmp/refs", MAIN / "tmp/held", HERE / "tmp/test-all", HERE / "holdout"
# The last one measures time. Nothing runs beside it, or beside any other.
HELD = {"broken": ["--refs", REFS], "opening": ["--refs", REFS], "style": ["--pages", REFS / "pages", "--held", HELD_DATA / "pages"],
        "blocks": [], "flow": [], "flex": [], "tables": [], "grid": [], "pane": []}
HELPERS = {"standin", "viewer"}
TWICE = "no forbidden dependency", "the look"  # these run in every piece of make test and count once


def missing():
    """What the checks need and do not find. Without it some of them would be left out without a word."""
    data = [DATA / n for n in ("parsing", "layout", "pages", "pictures")] + [REFS / "wpt", REFS / "pages"]
    out = [f"{p} is not there: run make setup" for p in data if not p.is_dir()]
    out += [f"{HELD_DATA / n} is not there: run make setup LISTS=holdout OUT={HELD_DATA}" for n in ("layout", "pages", "pictures") if not (HELD_DATA / n).is_dir()]
    for lists, made in (HERE / "suite", DATA), (HOLDOUT, HELD_DATA):
        gone = [p for p in (lists / "pages.txt").read_text().split() if not (made / "pages" / p).is_dir()]
        out += [f"{len(gone)} of the saved pages in {lists.name}/pages.txt are not in {made}/pages"] if gone else []
    for lists, made in (HERE / "suite", DATA), (HOLDOUT, HELD_DATA):  # a list can grow after its data was made
        for name, source in ("layout", "set-a.txt"), ("pictures", "set-e.txt"):
            mark = made / name / "made-from"
            if mark.parent.is_dir() and (not mark.exists() or mark.read_text() != hashlib.sha256((lists / source).read_bytes()).hexdigest()):
                out.append(f"{made / name} was made from another {lists.name}/{source}: run make setup" + (f" LISTS=holdout OUT={HELD_DATA}" if lists == HOLDOUT else ""))
    out += [f"holdout/{p.name} is not known to suite/everything.py" for p in sorted(HOLDOUT.glob("*.py")) if p.stem not in HELD.keys() | HELPERS]
    out += [f"the program {p} is missing" for p in ("/usr/bin/curl", "/usr/bin/perl", "/usr/bin/sandbox-exec") if not os.access(p, os.X_OK)]
    from playwright.sync_api import sync_playwright
    with sync_playwright() as p:
        out += [f"the browser {b.name} is missing: run {sys.executable} -m playwright install {b.name}" for b in (p.chromium, p.firefox) if not os.path.exists(b.executable_path)]
    return out


def pieces(engine):
    """Name, command, and how its output is counted."""
    py, suite, own = sys.executable, HERE / "suite", {"layout", "pictures"}
    tested = [py, suite / "score.py", "test", "--engine", engine, "--sets"]
    for sets in [n for n in score.SETS if n not in own], ["layout"], ["pictures"]:
        yield "test-" + ("others" if len(sets) > 1 else sets[0]), [*tested, ",".join(sets)], sets
    yield "cheating engines are caught", [py, suite / "cheat.py", "--wpt", REFS / "wpt"], None
    yield "make setup touches only its own folders", [py, suite / "setup_test.py"], None
    yield "the list of known failures lets nothing else through", [py, suite / "known_test.py"], None
    results = OUT / "held.json"
    results.unlink(missing_ok=True)
    yield "held-sets", [py, suite / "score.py", "score", "--engine", engine, "--data", HELD_DATA, "--passed", OUT / "none", "--results", results], ["layout", "pages", "style", "text", "boxes", "pictures"]
    yield "the open files do at most 5 points better than the held ones", [py, suite / "score.py", "gap", HERE / "tmp/results.json", results], None
    for name, words in HELD.items():
        yield "held-" + name, [py, HOLDOUT / f"{name}.py", "--engine", engine, *words], "held"


def count(name, kind, text, code):
    """Three dictionaries, right, wrong and never right: a count for each set, script or group of our own checks. And what gave no result."""
    number = lambda s: int(s.replace(",", ""))
    good, bad, never, none = {}, {}, {}, []
    if kind is None:
        (bad if code else good)[name] = 1
    elif kind == "held":
        if total := re.findall(r"^(?:all|live Chromium) (\d+) of (\d+)$", text, re.M):
            good[name], bad[name] = int(total[-1][0]), int(total[-1][1]) - int(total[-1][0])
            none += [] if int(total[-1][1]) else [name]
        else:
            good[name], bad[name] = len(re.findall(r"^ok  ", text, re.M)), len(re.findall(r"^FAIL", text, re.M))
            none.append(f"{name} was cut off, so the rest of it")
    else:
        prefix = "held " if name == "held-sets" else ""
        rows = dict((n, (number(a), number(b))) for n, a, b in re.findall(r"^(\w+) ([\d,]+) of ([\d,]+)$", text, re.M))
        for n in kind:
            if n in rows and rows[n][1]:
                good[prefix + n], bad[prefix + n] = rows[n][0], rows[n][1] - rows[n][0]
                if not prefix:  # score.py names what is lost, and the rest was never right
                    lost = re.search(rf"^lost in {n}: ([\d,]+)$", text, re.M)
                    lost = number(lost[1]) if lost else 0
                    bad[n], never[n] = lost, max(0, bad[n] - lost)  # a lost case can be gone from the set
            else:
                none.append(f"the set {prefix}{n}")
        if name.startswith("test-"):
            if own := re.search(r"^(\d+) more checks by .*, (\d+) wrong$", text, re.M):
                again = [] if name == "test-others" else TWICE
                wrong = int(own[2]) - sum(bool(re.search(f"^wrong  {n}$", text, re.M)) for n in again)
                good["own checks of " + name], bad["own checks of " + name] = int(own[1]) - len(again) - wrong, wrong
            else:
                none.append(f"{name} was cut off, so the rest of it")
    return good, bad, never, none


def judge(name, kind, text, code, results):
    """What count says, and the cases that are wrong. A piece whose end no case explains did not run."""
    good, bad, never, none = count(name, kind, text, code)
    if code and not none and not sum(bad.values()):
        none = [f"{name} ended with an error, so its count is not whole and it"]
    # 1 is how a check says that a case is wrong. Any other number is the end of a program that could not go on.
    cases = known.wrong(name, kind, text, results) if not none and code in (0, 1) else []
    if not none and (code not in (0, 1) or len(cases) != len(set(cases)) or kind and len(cases) < sum(bad.values())):
        none = [f"{name} ended with {code} and names {len(set(cases))} wrong cases of {sum(bad.values())}, so it"]
    return good, bad, never, none, cases


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--turn", default="")
    o = ap.parse_args()
    if gone := missing():
        print(*gone, sep="\n")
        sys.exit("so not every check can run, and none was started")
    OUT.mkdir(parents=True, exist_ok=True)
    good, bad, never, none, found, whole, begun = {}, {}, {}, [], set(), set(), time.time()
    (OUT / "right-now.txt").unlink(missing_ok=True)
    alone = []  # the pieces that are 1 check each, and never known
    for name, command, kind in pieces(o.engine):
        alone += [] if kind else [name]
        log, start = OUT / (re.sub(r"\W+", "-", name) + ".txt"), time.time()
        with open(log, "w") as f:
            code = subprocess.run([*shlex.split(o.turn), *map(str, command)], stdout=f, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL).returncode
        said = log.read_text(errors="replace")
        if code and (dead := re.search(r"^RuntimeError: (\w+ does not start), see .*$", said, re.M)):  # each piece that needs it would wait 3 minutes
            sys.exit(f"{name}: {dead[1]}, so the run ends here, and this piece and all behind it did not run. See {log}")
        g, b, v, n, cases = judge(name, kind, said, code, OUT / "held.json" if name == "held-sets" else HERE / "tmp/results.json")
        good, bad, never, none = good | g, bad | b, never | v, none + n
        found |= set(cases)
        whole |= set() if n else {name}
        new = known.compare(set(cases), whole)[1]
        red = n or new or kind is None and code
        print(look.ink(*(("wrong  ", look.ERROR) if red else ("right  ", look.DONE))) + f"{name}: {time.time() - start:.0f} seconds, exit {code}, {len(cases) - len(new)} known, {len(new)} new, {log}", flush=True)
    total = lambda n: good.get(n, 0) + bad.get(n, 0) + never.get(n, 0)
    print(look.table("every check", [(n, f"{good.get(n, 0):,} of {total(n):,}") for n in good | bad]))
    print(*(f"{n} did not run" for n in none), sep="\n", end="\n" if none else "")
    old, new, right = known.compare(found, whole)
    failed = sum(bad.get(n, 0) for n in alone)
    print(*known.say(new), sep="\n", end="\n" if new else "")
    if right:
        (OUT / "right-now.txt").write_text("".join(i + "\n" for i in right))
        print(f"{len(right)} of the known ones are right now: take them off the list with {sys.executable} suite/known.py shorter")
    if more := known.added():
        print(f"{len(more)} lines of suite/known.txt are not in main's: each needs a yes")
    print(f"{sum(good.values()):,} passed, {sum(never.values()):,} never passed, {len(none)} did not run, in {(time.time() - begun) / 60:.0f} minutes")
    print(f"{old:,} known, {len(new) + failed:,} new")
    return int(bool(none or new or failed))


if __name__ == "__main__":
    sys.exit(main())
