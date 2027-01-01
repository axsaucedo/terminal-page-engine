"""What make test-all may call known: only what stands in the list, and never a crash. All outputs here are made up."""
import contextlib, io, json, pathlib, subprocess, sys, tempfile, types
from unittest import mock

import engine, everything, known, pane, score

HELD = "ok   [1 ms] grid: one\nFAIL [2 ms] grid: two: it is 5\nFAIL [2 ms] alone: it is 7\nFAIL [2 ms] grid: two: again\nall 1 of 4\n"
OWN = "right  the look\nwrong  grids equal\nwrong: random 5 (as Chromium)\n  it is 5\nwrong: large\n1 lines\n2 wrong\nright  the end\n"


def main():
    wrong = []

    def check(name, right):
        print(("ok   " if right else "FAIL ") + name)
        wrong.extend([] if right else [name])

    with tempfile.TemporaryDirectory() as folder:
        known.LIST = pathlib.Path(folder) / "known.txt"
        results = pathlib.Path(folder) / "results.json"
        results.write_text(json.dumps({"sets": {"boxes": {"results": {"a": True, "b": False}}}}))
        held = set(known.wrong("held-grid", "held", HELD, None))
        own = set(known.wrong("test-layout", [], OWN, results))
        check("each held case is found, also a name that is there twice", len(held) == 3)
        check("each of our own is found, with the name of its script", own == {"test-layout\tgrids equal: random 5 (as Chromium)", "test-layout\tgrids equal: large"})
        check("a held set names what is wrong", len(known.wrong("held-sets", ["boxes"], "", results)) == 1)
        check("no name of a held case stands in the list", not any(w in i for i in held for w in ("two", "alone")))
        check("without a list all are new", len(known.compare(held | own, {"held-grid"})[1]) == 5)
        known.LIST.write_text("".join(i + "\n" for i in held | own))
        check("all in the list are known", known.compare(held | own, {"held-grid", "test-layout"}) == (5, [], []))
        more = set(known.wrong("held-grid", "held", HELD.replace("ok   [1 ms] grid: one", "FAIL [1 ms] grid: one: it is 3"), None))
        check("1 more is new, and is shown without its name", len(known.compare(more, set())[1]) == 1 and known.say(known.compare(more, set())[1]) == ["new: 1 of held-grid"])
        other = set(known.wrong("held-grid", "held", HELD.replace("it is 5", "it is 6"), None))
        check("the same case with another number is known", not known.compare(other, set())[1])
        check("a case that is right now is named, if its piece ran to the end", len(known.compare(own, {"held-grid", "test-layout"})[2]) == 3 and not known.compare(own, {"test-layout"})[2])
        for name, text in {"a crash in a known case": HELD.replace("it is 5", "thread 'main' panicked at src/a.rs"), "a crash beside the cases": HELD + "thread 'x' panicked at src/a.rs\n",
                           "a known case that did not end": HELD.replace("it is 5", "it did not end"), "a known case that was killed": HELD.replace("it is 5", "exit code -9")}.items():
            cases = set(known.wrong("held-grid", "held", text, None))
            known.LIST.write_text("".join(i + "\n" for i in held | cases))
            check(name + " is new, even if it stands in the list", len(known.compare(cases, set())[1]) >= 1)
        known.LIST.write_text("".join(i + "\n" for i in held))
        cases = set(known.wrong("held-grid", "held", HELD.replace("it is 5", "it did not end"), None))
        check("a known case that breaks is not taken for right", not known.compare(cases, {"held-grid"})[2])
        check("a word such as signed is no signal", not any(known.NEVER in i for i in known.wrong("held-grid", "held", HELD.replace("it is 5", "it is signed"), None)))
        known.LIST.write_text("".join(i + "\n" for i in own))
        cases = known.wrong("test-layout", [], "wrong  the viewer\nno result: step_scroll: AssertionError()\nscroll: 1 wrong, 2 seconds\n1 wrong\n", results)
        check("a step that breaks off names no case that could be known", len(cases) == 2 and all(known.NEVER in i for i in cases))
        for name, text in {"a script that names fewer cases than it counts": OWN.replace("2 wrong", "3 wrong"), "a script that names none": "wrong  grids equal\nit went wrong\n",
                           "a script that ended early": "wrong  grids equal\nwrong: large\n",
                           "a name that is wrong twice": OWN.replace("wrong: large", "wrong: random 5 (as Chromium)")}.items():
            check(name + " is new", known.compare(set(known.wrong("test-layout", [], text, results)), set())[1])
        for name, why in {"a page that hangs": "timeout", "a page that the engine dies on": "crash or bad line", "a timed check whose engine dies": "exit -6", "one with a panic": "exit 101"}.items():
            cases = set(known.wrong("test-layout", [], OWN + f"no result: large: {why}\n", results))
            known.LIST.write_text("".join(i + "\n" for i in own | cases))
            check(name + " is new behind a known case", len(known.compare(cases, set())[1]) == 1)
        cases = known.wrong("test-layout", [], "right  grids equal\nno result: large: exit 101\n0 wrong\n", results)
        check("a crash behind a script that is right is new", len(known.compare(set(cases), set())[1]) == 1)
        check("a crash in the middle of a line is new", len(known.compare(set(known.wrong("held-grid", "held", HELD.replace("alone", "alno result: p: timeout\none"), None)), set())[1]) >= 1)
        dies = pathlib.Path(folder) / "dies.sh"
        dies.write_text(f"echo x >> {folder}/runs\n[ $(wc -l < {folder}/runs) != 1 ] || exit 101\n")
        is_done, times = engine.quickest("made up", 0, "/bin/sh", dies)
        check("a program that dies only in the first of 3 runs did not end as it should", not is_done and len(times) == 3)
        broke = engine.ended("made up", 2, 0, 1, 2, said=b"page-engine: the engine broke on this page\n"), engine.ended("made up", 0, said="page-engine: a style sheet broke the engine\n")
        check("an engine that catches its own crash did not end as it should", broke == (False, False) and engine.ended("made up", 2, 0, 1, 2, said=b"page-engine: no such page\n"))
        heard = []
        for env in None, {"PAGE_ENGINE_PANIC": "1"}:
            with contextlib.redirect_stdout(io.StringIO()) as out:
                viewer = pane.Terminal(folder, ["/bin/sh", "-c", "echo page-engine: the engine broke on this page"], env=env)
                viewer.until(viewer.has_ended)
                viewer.pump()
            heard.append(out.getvalue())
        check("a viewer that breaks says so, but for the one that is meant to", heard == ["no result: the viewer: the engine broke\n", ""])
        check("one that is quick enough runs once", len(engine.quickest("made up", 60, "/bin/sh", "-c", "exit 0")[1]) == 1)
        check("a page that is asked once more is not", not known.compare(set(known.wrong("test-layout", [], OWN + f"no result: large: timeout{engine.AGAIN}\n", results)), set())[1])
        first, second = (set(known.wrong("held-grid", "held", f"{a} [1 ms] grid: twin{x}\n{b} [1 ms] grid: twin{y}\nall 1 of 2\n", None)) for a, b, x, y in (("FAIL", "ok  ", ": it is 1", ""), ("ok  ", "FAIL", "", ": it is 1")))
        check("of 2 cases with 1 name each is known for itself", len(first) == len(second) == 1 and first != second)
        text = HELD
        none = lambda code, text: everything.judge("held-grid", "held", text, code, None)[3]
        check("a piece with wrong cases may end with 1, and with nothing else", not none(1, text) and all(none(c, text) for c in (2, 101, -6, -9)))
        check("one that ends with 1 without a wrong case did not run", none(1, "ok   [1 ms] a\nall 1 of 1\n"))
        check("one without its last line did not run", none(0, text.replace("all 1 of 4\n", "")))
        check("one that counts more wrong cases than it names did not run", none(1, text.replace("1 of 4", "0 of 4")))
        ran = pathlib.Path(folder) / "ran"
        dead = "echo 'RuntimeError: chromium does not start, see x.log'; exit 1"
        made = lambda engine: [("first", ["/bin/sh", "-c", dead], None), ("second", ["/bin/sh", "-c", f"touch {ran}"], None)]
        with mock.patch.multiple(everything, missing=lambda: [], pieces=made, OUT=pathlib.Path(folder)), mock.patch.object(sys, "argv", ["everything.py"]):
            try:
                end = everything.main()
            except SystemExit as e:
                end = e.code
        check("a browser that does not start ends the run at once, and red", "chromium does not start" in str(end) and not ran.exists())
        dies = mock.Mock(return_value=subprocess.CompletedProcess([], 1, "", "RuntimeError: chromium does not start, see x.log\n"))
        o = types.SimpleNamespace(sets="layout", data=pathlib.Path(folder), same=[], engine="e")
        with mock.patch.object(score.subprocess, "run", dies), contextlib.redirect_stdout(io.StringIO()):
            try:
                end = score.own_checks(o, ["layout"])
            except SystemExit as e:
                end = e.code
        check("and so it does between the checks of 1 piece", "chromium does not start" in str(end) and dies.call_count == 1)
    print(f"{len(wrong)} wrong")
    return bool(wrong)


if __name__ == "__main__":
    sys.exit(main())
