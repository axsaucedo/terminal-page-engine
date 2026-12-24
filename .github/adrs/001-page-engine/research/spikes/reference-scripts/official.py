"""Run WPT's own check-layout-th.js on the untouched pages and compare its verdicts with those of suite/layout.py.

  official.py WPT OUT ENGINE [CSS [same]]

OUT is a folder made by "layout.py prepare". CSS is added to both sides, to break boxes on purpose.
"same" judges the boxes of the untouched page, taken in the instant before the script looks at them. That tests the judging
alone. Without it our boxes come from the stripped page in a load of its own, as they will for our engine.
"""
import asyncio, collections, json, os, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../../../../suite"))
import layout

# This stands in for testharnessreport.js, which is where WPT lets a runner take the results.
# Its output is off, as in WPT's own runs. Left on, it adds a #log element when the first test starts, and Firefox then moves
# boxes in a few sideways grids before the script reads them.
REPORT = """setup({output: false});
add_completion_callback((tests, status) => {
  window.__result = {tests: tests.map(t => [t.name, t.status, t.message]), status: status.status, message: status.message};
});"""


# Runs our box reader first, each time the page calls checkLayout.
HOOK = """
{const check = window.checkLayout; window.checkLayout = (...a) => {
  window.__boxes = (%s)().filter(b => b.tag != 'script'); return check(...a);
}}""" % layout.BOXES


async def official(wpt, engine, paths, css="", same=False):
    script = open(os.path.join(wpt, "resources/check-layout-th.js")).read() + HOOK
    base = layout.serve(wpt)

    async def visit(tab, path):
        await tab.route("**/resources/testharnessreport.js", lambda r: r.fulfill(body=REPORT, content_type="text/javascript"))
        if same:
            await tab.route("**/resources/check-layout-th.js", lambda r: r.fulfill(body=script, content_type="text/javascript"))
        await tab.goto(base + path, timeout=60000)
        await tab.wait_for_function("window.__result", timeout=30000)
        return await tab.evaluate("({...window.__result, boxes: window.__boxes})")
    return await layout.in_browser(engine, paths, visit, css)


async def main(wpt, out, engine, css="", same=""):
    expected = json.load(open(os.path.join(out, "expected.json")))
    theirs, version = await official(wpt, engine, expected, css, bool(same))
    open_files = set(open(os.path.join(os.path.dirname(layout.__file__), "set-a.txt")).read().split())
    boxes = await layout.boxes_from(engine, os.path.join(out, "pages"), [e["page"] for e in expected.values()], css)
    if same:
        before = {e["page"]: theirs[path] and theirs[path].get("boxes") for path, e in expected.items()}
        moved = {p: [k for a, b in zip(before[p], boxes[p]) for k in a if a[k] != b[k]] or [len(before[p]), len(boxes[p])]
                 for p in boxes if before[p] and before[p] != boxes[p]}
        names = {e["page"]: path if path in open_files else "(held file)" for path, e in expected.items()}
        print("pages with a box that differs before and after stripping:", len(moved))
        for page, keys in list(moved.items())[:30]:
            print(" ", names[page], collections.Counter(keys).most_common(4))
        boxes = before
    count, broken = collections.Counter(), 0
    for path, want in expected.items():
        name = path if path in open_files else "(held file)"
        ours, result = layout.judge(want, boxes[want["page"]]), theirs[path]
        tests = result["tests"] if result else []
        if len(tests) != len(ours):
            print("count differs:", name, "script", len(tests), "ours", len(ours), result and result["message"])
        elif result["status"]:
            print("harness status", result["status"], name, result["message"])
        for i, verdict in enumerate(ours):
            other = tests[i][1] == 0 if i < len(tests) else None
            count[other, verdict] += 1
            if other is not None and other != verdict:
                broken += 1
                if broken <= 40:
                    print("differs:", name, i + 1, "script", other, "ours", verdict, (tests[i][2] or "")[-120:].replace("\n", " ") if name == path else "")
    wrong = collections.Counter(name for want in expected.values() for i, d in want["data"].items() for name, value in d.items()
                                if value and boxes[want["page"]] and name in layout.VALUES and not layout.right(name, boxes[want["page"]][int(i)], value))
    print(engine, version, "css:", css or "none", "boxes of the same instant" if same else "boxes of the stripped page")
    for (other, verdict), n in sorted(count.items(), key=str):
        print(f"  script {str(other):5} ours {str(verdict):5} {n}")
    print("  wrong values:", ", ".join(f"{name[5:]} {n}" for name, n in wrong.most_common()))

if __name__ == "__main__":
    asyncio.run(main(*sys.argv[1:]))
