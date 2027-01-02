"""Run every set, count what passes, and see that nothing is lost.

  score.py test    run the sets, lint, the look and the check of the compare command. Fails if a check in the passed lists fails now
  score.py score   print the counts, what is new and what is lost since the last commit. Runs only the sets whose last result is out of date
  score.py accept  add what passes now to the passed lists. It never removes a line
  score.py gap OPEN HELD   how much better the open files do than the held ones, from two files written with --results

  --engine ENGINE   our program, chromium or firefox       --sets a,b       only these sets
  --data DIR        what setup.py made                     --passed DIR     the lists of what must pass
  --results FILE    where the verdicts are kept            --all            print every name
"""
import argparse, asyncio, collections, hashlib, json, os, pathlib, shlex, subprocess, sys, time

import layout, look, pages, parsing, pictures
from engine import CRASH, DATA, DEFAULT, HERE, MAIN
from reference import DEAD

SPEC, LIVE, OURS = "a published specification or its tests", "a real program run live", "our own rule"
SETS = {"tokens": SPEC, "tree": SPEC, "url": SPEC, "layout": SPEC, "pages": LIVE, "style": LIVE, "text": LIVE, "boxes": LIVE, "pictures": LIVE}
# What needs no engine worth the name, measured on the open lists. Shown next to the count, and only for those lists.
FLOORS = {"tokens": ["an empty list for every case passes 40"],
          "layout": ["boxes of size zero pass 314 of the open files, 362 of all", "Chromium with every element a block passes 2,924 of the open files, 3,567 of all"],
          "pictures": ["Chromium with every element a block passes 222 of all 1,448"]}
ROWS = 20


def run_set(name, engine, data):
    """The verdicts by id, and lines to print."""
    if name in parsing.READERS:
        return parsing.run(name, engine, data / "parsing"), []
    if name == "layout":
        verdicts = asyncio.run(layout.run(engine, data / "layout"))
        return {f"{path}#{n}": v for path, tests in verdicts.items() for n, v in enumerate(tests, 1)}, []
    if name == "pictures":
        return asyncio.run(pictures.run(engine, data / "pictures")), []
    return asyncio.run(pages.run(name, engine, data / "pages"))


def stamp(engine):
    """Changes when the program or the suite does."""
    files = [w for w in shlex.split(engine)[:2] if os.path.isfile(w)] + sorted(map(str, (HERE / "suite").glob("*.py")))
    return hashlib.sha256(b"".join([engine.encode(), *(open(f, "rb").read() for f in files)])).hexdigest()


def lines(text):
    return set(text.splitlines()) - {""}


def listed(folder, name):
    path = folder / f"{name}.txt"
    return lines(path.read_text()) if path.exists() else set()


def committed(folder, name):
    done = subprocess.run(["git", "-C", folder, "show", f"HEAD:./{name}.txt"], capture_output=True, text=True) if folder.is_dir() else None
    return lines(done.stdout) if done and done.returncode == 0 else set()


def show(o, kept, sets, before):
    rows, by_source, news = [], collections.Counter(), []
    for name in sets:
        results = kept[name]["results"]
        rows.append((name, f"{sum(results.values()):,} of {len(results):,}"))
        by_source[SETS[name]] += len(results)
        old, now = before(name), {i for i, v in results.items() if v}
        news += [(name, "new", sorted(now - old), look.DONE), (name, "lost", sorted(old - now), look.ERROR)]
    print(look.table("score", rows))
    if o.passed == HERE / "suite/passed":
        print("\n".join(look.ink(f"floor of {n}: {f}", look.DIM) for n in sets for f in FLOORS.get(n, [])))
    print(look.table("checks by source of truth", [(s, f"{n:,}") for s, n in by_source.items()]))
    for name, what, ids, colour in news:
        if ids:
            print(look.ink(f"{what} in {name}: {len(ids):,}", colour))
            print("\n".join("  " + i for i in (ids if o.all else ids[:ROWS])) + ("" if o.all or len(ids) <= ROWS else f"\n  and {len(ids) - ROWS:,} more, --all names them"))
    return sum(len(ids) for _, what, ids, _ in news if what == "lost")


def own_checks(o, sets):
    """The checks of the suite itself and of the rules of this repository."""
    py, here = sys.executable, str(HERE / "suite")
    todo = {"no forbidden dependency": [here + "/forbidden.py", str(HERE)], "the look": [here + "/look.py", "check", py, here + "/look.py"],
            "the limits of a page": [here + "/limits.py"]}
    if "tree" in sets:
        todo["trees of real, damaged and deep pages equal Chromium's"] = [here + "/trees.py", "--pages", str(o.data / "pages")]
    if "url" in sets:
        todo["pages open as in Chromium, and the commands keep their rules"] = [here + "/opening.py", "--pages", str(o.data / "pages")]
        todo["the look of the help"] = [here + "/look.py", "check", DEFAULT, "--help"]
    if "style" in sets:
        todo["computed styles equal Chromium's, at three widths, by parts, by value and at random"] = [here + "/style.py", "--pages", str(o.data / "pages")]
    if "text" in sets:
        todo["text and lines equal Chromium's, on a real page, by rule and at random"] = [here + "/text.py", "--pages", str(o.data / "pages")]
        todo["the table of line breaks is that of the published data"] = [here + "/linebreaks.py", "--check"]
    if "layout" in sets:
        todo["floats, lists, pictures and controls equal Chromium's, in an article, by rule and at random"] = [here + "/floats.py"]
        todo["blocks and the command boxes equal Chromium's, on real pages and at random"] = [here + "/blocks.py", "--pages", str(o.data / "pages")]
        todo["flexboxes equal Chromium's, on written pages, at random and 40 deep"] = [here + "/flexbox.py"]
        todo["tables equal Chromium's, on written pages, by rule and at random"] = [here + "/tables.py"]
        todo["grids equal Chromium's, on written pages, by rule, at random, 20 deep and with 2,000 items"] = [here + "/grid.py"]
        todo["the look of the score"] = [here + "/look.py", "check", py, here + "/score.py", "score", *o.same, "--sets", ",".join(sets)]
    if "pictures" in sets:
        todo["our own pages look like Chromium's stored pictures"] = [here + "/looks.py", "--engine", o.engine]
        todo["the rule for looking right fails pages that are changed a little"] = [here + "/looks.py", "--prove"]
        todo["small things and shadows look like Chromium's"] = [here + "/details.py", "--engine", o.engine]
        todo["the look of looks"] = [here + "/look.py", "check", py, here + "/looks.py", "--engine", o.engine, "table.html"]
    if not o.sets:  # a minute and a half, so only in the full form
        todo["cheating engines are caught"] = [here + "/cheat.py", "--wpt", str(MAIN / "tmp/refs/wpt")]
    if "pages" in sets:
        page = str(HERE / ".github/adrs/001-page-engine/research/spikes/real-pages/reports/report-plain.html")
        todo["compare names broken boxes"] = [here + "/compare.py", "check"]
        todo["the viewer shows, scrolls, follows, searches and leaves the terminal as it was"] = [here + "/pane.py"]
        todo["what the engine does not know is skipped, and never its words"] = [here + "/rest.py", "--engine", o.engine]
        todo["the look of compare"] = [here + "/look.py", "check", py, here + "/compare.py", page, "--engine", "chromium"]
    failed = []
    for name, command in todo.items():
        done = subprocess.run([py, *command], capture_output=True, text=True)
        print(look.ink("right  " if done.returncode == 0 else "wrong  ", look.ERROR if done.returncode else look.DONE) + name)
        if done.returncode:
            failed.append(name)
            print(done.stdout + done.stderr)
            if dead := DEAD.search(done.stderr):
                sys.exit(f"{dead[1]}, so the checks end here")
        else:  # a check can be right although the engine died behind its answer
            print(*(line for line in (done.stdout + done.stderr).splitlines(True) if "no result: " in line or CRASH.search(line)), sep="", end="")
    return failed, len(todo)


def gap(files):
    """ADR-003: the mean share passed per file, compared folder by folder and weighted by the held files. At most 5 points."""
    worst = 0
    opened, held = ({n: s["results"] for n, s in json.load(open(f))["sets"].items()} for f in files)
    for name in "layout", "pictures":
        if name not in opened or name not in held:
            continue
        sides = []
        for results in opened[name], held[name]:
            files_of = collections.defaultdict(lambda: collections.defaultdict(list))
            for i, v in results.items():
                path = i.split("#")[0]
                files_of[path.split("/")[1]][path].append(v)
            sides.append({folder: [sum(v) / len(v) for v in f.values()] for folder, f in files_of.items()})
        a, b = sides
        both = [f for f in b if f in a]
        count = sum(len(b[f]) for f in both)
        mean = lambda s: sum(s) / len(s)
        points = 100 * sum((mean(a[f]) - mean(b[f])) * len(b[f]) for f in both) / count
        raw = 100 * (mean(list(opened[name].values())) - mean(list(held[name].values())))
        print(look.table(f"held gap of {name}", [("per file, by folder", f"{points:+.1f} points"), ("limit", "+5.0 points"), ("raw", f"{raw:+.1f} points")]))
        if set(b) - set(both):
            print("no open files, so not counted:", *sorted(set(b) - set(both)))
        worst = max(worst, points)
    return worst > 5


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("do", choices=["test", "score", "accept", "gap"])
    ap.add_argument("files", nargs="*", help="for gap: the open results and the held results")
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--data", type=pathlib.Path, default=DATA)
    ap.add_argument("--passed", type=pathlib.Path, default=HERE / "suite/passed")
    ap.add_argument("--results", type=pathlib.Path, default=HERE / "tmp/results.json")
    ap.add_argument("--sets", default="")
    ap.add_argument("--all", action="store_true")
    o = ap.parse_args()
    if o.do == "gap":
        return gap(o.files)
    # The program runs elsewhere, so its path is made whole here.
    o.engine = shlex.join(os.path.abspath(w) if os.path.isfile(w) else w for w in shlex.split(o.engine))
    o.data, o.passed, o.results = o.data.resolve(), o.passed.resolve(), o.results.resolve()
    o.same = ["--engine", o.engine, "--data", str(o.data), "--passed", str(o.passed), "--results", str(o.results)]
    there = [n for n in SETS if (o.data / {"tokens": "parsing", "tree": "parsing", "url": "parsing", "layout": "layout", "pictures": "pictures"}.get(n, "pages")).is_dir()]
    if not there:
        sys.exit(f"no test data in {o.data}: run make setup")
    sets = o.sets.split(",") if o.sets else there
    if set(sets) - set(there):
        sys.exit(f"no such set here: {', '.join(sorted(set(sets) - set(there)))}. There are {', '.join(there)}")
    word = shlex.split(o.engine)[0]
    if "/" in word and not os.path.isfile(word):
        print(look.ink(f"there is no engine yet: {word}. Everything counts 0", look.BLOCKED))
    kept = json.load(open(o.results))["sets"] if o.results.exists() else {}
    now = stamp(o.engine)
    for name in sets:
        if o.do == "test" or kept.get(name, {}).get("stamp") != now:
            if o.do == "accept":
                sys.exit(f"the last run of {name} was with another program or suite: run make test first")
            start = time.time()
            results, notes = run_set(name, o.engine, o.data)
            kept[name] = {"stamp": now, "results": results}
            print(look.ink(f"{name}: {time.time() - start:.0f} seconds", look.DIM), *["  " + n for n in notes], sep="\n", flush=True)
            o.results.parent.mkdir(parents=True, exist_ok=True)
            json.dump({"sets": kept}, open(o.results, "w"))
    if o.do == "accept":
        o.passed.mkdir(parents=True, exist_ok=True)
        for name in sets:
            old, passes = listed(o.passed, name), {i for i, v in kept[name]["results"].items() if v}
            (o.passed / f"{name}.txt").write_text("".join(i + "\n" for i in sorted(old | passes)))
            print(name, f"{len(passes - old)} added")
        return 0
    if o.do == "score":
        show(o, kept, sets, lambda name: committed(o.passed, name))
        return 0
    lost = show(o, kept, sets, lambda name: listed(o.passed, name))
    failed, count = own_checks(o, sets)
    fair = True
    if "layout" in sets and any(kept["layout"]["results"].values()):
        fair = asyncio.run(layout.changed(o.engine, o.data / "layout"))
        print(end="" if fair else look.ink("wrong  ", look.ERROR) + "the question with changed pages\n")
    print(f"{count} more checks by {OURS}, {len(failed)} wrong")
    print(look.ink("nothing is lost" if not lost else f"{lost} checks that passed fail now", look.DONE if not lost else look.ERROR))
    return bool(lost or failed or not fair)


if __name__ == "__main__":
    sys.exit(main())
