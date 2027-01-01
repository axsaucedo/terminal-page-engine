"""The cases that are known to fail, in suite/known.txt. They run in make test-all like all others, and one that is not in the list fails it.

  known.py shorter   take off the list what was right in the last whole run of make test-all. It never adds a line

A new line needs a yes of the person whose project this is. Each has the piece of make test-all and the case behind a tab. Of the held checks there is
only a code, since whoever builds a feature may not see those cases. A case with a crash, a check that did not end and one that says nothing of its
cases are never known, whatever stands in the list.
"""
import collections, hashlib, json, re, subprocess, sys

import score
from engine import AGAIN, CRASH, HERE

LIST, OUT = HERE / "suite/known.txt", HERE / "tmp/test-all"
BROKEN = re.compile(r"panicked|Traceback \(most recent|stack overflow|core dumped|did not end|timed out|TimeoutError|TimeoutExpired|(?-i:SIG[A-Z]{3,})|exit(?:ed|s)?(?: code| status)?:? (?:-\d|1[0-9][0-9])", re.I)
NEVER = "never known: "


def code(piece, case):
    return hashlib.sha256(f"{piece}\t{case}".encode()).hexdigest()[:16]


def held(piece, text):
    """The held cases that are wrong, each as its code. One of several with the same name has its place among all of them, right or wrong."""
    out, before = [], []
    for state, line in re.findall(r"^(ok|FAIL) +(?:\[[^]]*\] )?(.*)$", text, re.M):
        if state == "FAIL":
            parts = line.split(": ")
            # The case ends at the first colon, or at the second behind the name of a group, which is one or a few plain words.
            case = ": ".join(parts[:2]) if len(parts) > 2 and re.fullmatch(r"[a-z ]+", parts[0]) else parts[0]
            place = 1 + sum(i == case or i.startswith(case + ": ") for i in before)
            out.append((NEVER if BROKEN.search(line) else "") + code(piece, f"{case} ({place})"))
        before.append(line)
    return out


def own(text):
    """What our own checks name as wrong, by script. One that is wrong and does not name as many cases as it counts is wrong as a whole."""
    out = []
    for part in re.split(r"^(?=(?:right|wrong)  )", text, flags=re.M):
        if not part.startswith("wrong  "):
            continue
        name, _, rest = part.partition("\n")
        name, cases, said = name[7:], re.findall(r"^wrong: (.*)$", rest, re.M), re.findall(r"^(\d+) wrong\b", rest, re.M)
        if BROKEN.search(rest) or not cases or said and int(said[-1]) != len(cases) or not said:
            out.append(NEVER + name)
        # A name that is wrong twice cannot say which of the 2 is known. look.numbered keeps them apart.
        out += [f"{name}: {case}" if n == 1 else f"{NEVER}{name}: {case}, {n} times" for case, n in collections.Counter(cases).items()]
    return out


def wrong(piece, kind, text, results):
    """Every case of a piece that make test-all counts as wrong, as it stands in the list."""
    if kind is None:
        return []
    if kind == "held":
        cases = held(piece, text)
    else:
        kept = json.loads(results.read_text())["sets"] if kind else {}
        cases = [] if piece == "held-sets" else own(text)
        for name in kind:
            now = kept[name]["results"]
            if piece == "held-sets":
                cases += [code(piece, f"{name} {i}") for i, right in now.items() if not right]
            else:
                cases += [f"{name}: {i}" for i in score.listed(HERE / "suite/passed", name) if not now.get(i)]
    # Not only at the start of a line, since what a check prints and what it says of an error reach the file by 2 ways.
    # The last word on a page or a program that gave no answer. It can stand behind a known case, so it counts for itself.
    gone = [NEVER + i for i in sorted(set(re.findall(r"no result: .*", text))) if not i.endswith(AGAIN)]
    return [f"{piece}\t{c}" for c in cases + gone + ([NEVER + "a crash in its output"] if CRASH.search(text) else [])]


def listed():
    return score.lines(LIST.read_text()) if LIST.exists() else set()


def added():
    """The lines that main does not have, or none if main has no list yet."""
    old = subprocess.run(["git", "-C", HERE, "show", "main:suite/known.txt"], capture_output=True, text=True)
    return listed() - score.lines(old.stdout) if not old.returncode else set()


def compare(found, whole):
    """How many are known, the new ones, and the lines of the list that are right now. Only pieces that ran to their end, and in which nothing broke,
    say that one is right."""
    old = {i for i in listed() if NEVER not in i}
    whole = set(whole) - {i.split("\t")[0] for i in found if NEVER in i}
    return len(found & old), sorted(found - old), sorted(i for i in old - found if i.split("\t")[0] in whole)


def say(new):
    """A new one of our own by its name, of the held ones only how many there are."""
    ours = [i for i in new if not i.startswith("held-")]
    behind = collections.Counter(i.split("\t")[0] for i in new if i.startswith("held-"))
    broken = collections.Counter(i.split("\t")[0] for i in new if i.startswith("held-") and NEVER in i)
    return [f"new: {i.replace(chr(9), ', ')}" for i in ours] + [f"new: {n} of {p}" + (f", {broken[p]} of them a crash or one that did not end" if broken[p] else "") for p, n in behind.items()]


def main():
    if sys.argv[1:] != ["shorter"]:
        sys.exit(__doc__)
    last = OUT / "right-now.txt"
    if not last.exists():
        sys.exit("there is no whole run yet: run make test-all")
    gone, old = score.lines(last.read_text()), listed()
    LIST.write_text("".join(i + "\n" for i in sorted(old - gone)))
    print(f"{len(old & gone)} taken off the list, {len(old - gone):,} are left")


if __name__ == "__main__":
    main()
