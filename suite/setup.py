"""Make what the checks need, if it is missing. All worktrees share it, in tmp/ of the main checkout.

  setup.py [--lists DIR] [--out DIR]

First the test suites at their pinned commits. Then the files that the lists name are prepared for the engine: layout pages without their answers,
picture tests in both colourings, real pages, and, with the open lists only, the parsing data and our own reports.
--lists holdout --out tmp/held prepares the held files. Only the orchestrator does that.
"""
import argparse, asyncio, glob, hashlib, os, pathlib, shutil, subprocess, sys

import layout, pictures
from engine import DATA, HERE, MAIN

REFS = MAIN / "tmp/refs"
WPT = "https://github.com/web-platform-tests/wpt.git", "7b578f6372269ffbc590c59e89072c7aaacaf017"
HTML5LIB = "https://github.com/html5lib/html5lib-tests.git", "c5495c539ca8a79c3c5107f5f14010bcff9a35d5"
FOLDERS = "/css/css-*/ /css/CSS2/ /css/support/ /css/reference/ /css/fonts/ /css/selectors/ /html/syntax/ /url/ /resources/ /fonts/ /images/ /LICENSE.md".split()
REPORTS = HERE / ".github/adrs/001-page-engine/research/spikes/real-pages/reports"


def fetch(target, address, commit, folders=()):
    if target.exists():
        return
    print("fetching", address, flush=True)
    new = target.with_name(target.name + ".new")
    shutil.rmtree(new, ignore_errors=True)
    git = lambda *a: subprocess.run(["git", "-C", new, *a], check=True)
    new.mkdir(parents=True)
    git("init", "--quiet")
    git("remote", "add", "origin", address)
    if folders:
        git("sparse-checkout", "set", "--no-cone", *folders)
    git("fetch", "--quiet", "--depth", "1", *(["--filter=blob:none"] if folders else []), "origin", commit)
    git("checkout", "--quiet", commit)
    new.rename(target)


def part(out, name, source, make):
    """Make one folder under another name first, so that a run that is stopped leaves nothing half done. It is made again if its list changes."""
    target, new = out / name, out / (name + ".new")
    mark = hashlib.sha256(source).hexdigest()
    if (target / "made-from").exists() and (target / "made-from").read_text() == mark:
        print(name, "is there")
        return
    if target.exists() and not (target / "made-from").exists():
        sys.exit(f"{target} is there and setup.py did not make it, so it stays. Give another --out, or move it away")
    shutil.rmtree(new, ignore_errors=True)
    new.mkdir(parents=True)
    make(new)
    (new / "made-from").write_text(mark)
    shutil.rmtree(target, ignore_errors=True)
    new.rename(target)


def parsing(new):
    for path in [*glob.glob(f"{REFS}/html5lib-tests/tokenizer/*.test"), *glob.glob(f"{REFS}/wpt/html/syntax/parsing/resources/*.dat"), f"{REFS}/wpt/url/resources/urltestdata.json"]:
        target = new / os.path.relpath(path, REFS)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(path, target)


def real(new, names, reports):
    for name in names:
        if (REFS / "pages" / name / "index.html").exists():
            shutil.copytree(REFS / "pages" / name, new / name)
        else:
            print(f"MISSING: the saved page {name}. It cannot be fetched again byte for byte, so its checks are left out", file=sys.stderr)
    for path in reports:
        (new / path.stem).mkdir()
        shutil.copy(path, new / path.stem / "index.html")


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--lists", type=pathlib.Path, default=HERE / "suite")
    ap.add_argument("--out", type=pathlib.Path, default=DATA)
    o = ap.parse_args()
    lists, out, ours = o.lists.resolve(), o.out.resolve(), o.lists.resolve() == HERE / "suite"
    fetch(REFS / "wpt", *WPT, FOLDERS)
    fetch(REFS / "html5lib-tests", *HTML5LIB)
    a, e, pages = lists / "set-a.txt", lists / "set-e.txt", lists / "pages.txt"
    part(out, "layout", a.read_bytes(), lambda new: asyncio.run(layout.prepare(REFS / "wpt", [a], new)))
    part(out, "pictures", e.read_bytes(), lambda new: pictures.prepare(REFS / "wpt", e, new))
    reports = sorted(REPORTS.glob("*.html")) if ours else []
    saved = [p for p in pages.read_text().split() if (REFS / "pages" / p).exists()]  # so that pages that turn up later are taken in
    part(out, "pages", " ".join(saved).encode() + b"".join(p.read_bytes() for p in reports), lambda new: real(new, pages.read_text().split(), reports))
    if ours:
        part(out, "parsing", "".join(WPT + HTML5LIB).encode(), parsing)
