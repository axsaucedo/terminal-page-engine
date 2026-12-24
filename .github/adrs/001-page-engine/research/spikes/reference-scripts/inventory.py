"""Count what the layout tests use, by files and by subtests, and which feature groups are worth building first.

  inventory.py OUT CHROMIUM.json FIREFOX.json

OUT is a folder made by "layout.py prepare" from both lists. The two JSON files are results of "layout.py run" in it.
Names and tables come from the open files alone. Held files are in the totals marked "all" and nowhere else.
"""
import asyncio, collections, itertools, json, os, re, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../../../../suite"))
import layout

# A group is something one would build as one piece. The pattern is looked for in a page's own CSS, linked CSS and tags.
GROUPS = {
    "flex": r"display:\s*(inline-)?flex|<flex", "grid": r"display:\s*(inline-)?grid\b(?!-lanes)", "grid-lanes": r"grid-lanes|masonry",
    "subgrid": r"subgrid", "table": r"<table|display:\s*(inline-)?table", "absolute": r"position:\s*(absolute|fixed)", "sticky": r"position:\s*sticky",
    "float": r"float:\s*(left|right|inline)", "sideways": r"writing-mode:\s*(vertical|sideways|tb)", "rtl": r"direction:\s*rtl|dir=.?rtl",
    "baseline": r"(align|justify)-(items|self|content)[^;}]*baseline|place-[a-z]+:[^;}]*baseline", "alignment": r"(align|justify|place)-(items|self|content)\s*:",
    "aspect-ratio": r"aspect-ratio", "replaced": r"<(img|svg|canvas|iframe|video|object)", "form controls": r"<(button|input|select|textarea|fieldset)",
    "content sizes": r"(min|max|fit)-content", "stretch size": r"(width|height|block-size|inline-size|flex-basis|flex)\s*:[^;}]*(stretch|fill-available)",
    "calc": r"calc\(|\b(min|max|clamp)\(", "var": r"var\(", "containment": r"contain(er)?(-[a-z-]+)?\s*:", "columns": r"column-(count|width)\s*:|(?<![\w-])columns\s*:",
    "zoom": r"zoom\s*:", "line-clamp": r"line-clamp", "scrolling": r"overflow(-[xy])?\s*:\s*[^;}]*(auto|scroll)", "box-sizing": r"box-sizing",
    "inline-block": r"display:\s*inline-block", "anchor": r"anchor\(|position-area|position-anchor", "list-item": r"list-item|<li\b",
}
TOTALS = {"rtl", "sideways"}

# What each subtest really sits in: the computed values of the element, all inside it, its parent and everything above.
USED = """(tests) => {
  const all = [...document.querySelectorAll('*')], style = all.map(e => getComputedStyle(e));
  return tests.map(t => {
    const seen = new Set(t.nodes); for (let e = all[t.nodes[0]]; e; e = e.parentElement) seen.add(all.indexOf(e));
    const rows = [...seen].map(i => style[i]), has = (k, f) => rows.some(s => f(s[k]));
    return {display: [...new Set(rows.map(s => s.display))], rtl: has('direction', v => v == 'rtl'), sideways: has('writingMode', v => v != 'horizontal-tb'),
            fonts: [...new Set([...seen].filter(i => [...all[i].childNodes].some(n => n.nodeType == 3 && n.data.trim())).map(i => style[i].fontFamily))]};
  });
}"""


def css_of(pages, name, text):
    """The page's style blocks, style attributes and linked sheets, as one text, plus its other markup."""
    css = " ".join(re.findall(r"<style\b[^>]*>(.*?)</style", text, re.S | re.I))
    inline = [a or b for a, b in re.findall(r"""\sstyle\s*=\s*(?:"([^"]*)"|'([^']*)')""", text)]
    linked = [u for tag in re.findall(r"<link\b[^>]*>", text, re.I) if "stylesheet" in tag for u in re.findall(r"""href\s*=\s*["']?([^"'\s>]+)""", tag)]
    linked += re.findall(r"""@import\s+(?:url\()?["']?([^"')\s;]+)""", css)
    files = [os.path.normpath(u[1:] if u[0] == "/" else os.path.join(os.path.dirname(name), u)) for u in linked]
    sheets = {f: open(os.path.join(pages, f), encoding="utf-8").read() for f in files if os.path.isfile(os.path.join(pages, f))}
    return css, inline, sheets


def table(title, counts, top=60):
    print(f"\n## {title}\n")
    for key, (files, subtests) in sorted(counts.items(), key=lambda kv: (-kv[1][1], kv[0]))[:top]:
        print(f"{key:44} {files:4} files {subtests:6} subtests")


async def main(out, chromium, firefox):
    expected, pages = json.load(open(os.path.join(out, "expected.json"))), os.path.join(out, "pages")
    chrome, fire = json.load(open(chromium)), json.load(open(firefox))
    opened = set(open(os.path.join(os.path.dirname(layout.__file__), "set-a.txt")).read().split())
    base = layout.serve(pages)

    async def visit(tab, path):
        await tab.goto(base + expected[path]["page"], timeout=60000)
        await tab.evaluate("document.fonts.ready.then(() => 0)")
        return await tab.evaluate(USED, expected[path]["tests"])
    used, _ = await layout.in_browser("chromium", expected, visit)

    kinds = collections.defaultdict(lambda: collections.defaultdict(lambda: [0, 0]))
    needs, answers = {}, collections.Counter()
    totals = collections.Counter()
    for path, want in expected.items():
        text = open(os.path.join(pages, want["page"]), encoding="utf-8").read()
        css, inline, sheets = css_of(pages, want["page"], text)
        # A shared sheet holds many classes a page never uses, so only its rules whose class names the page mentions count.
        rules = re.findall(r"([^{}]+)\{([^{}]*)\}", css) + [(s, b) for sheet in sheets.values() for s, b in re.findall(r"([^{}]+)\{([^{}]*)\}", sheet)
                                                            if any(re.search(r"\b%s\b" % re.escape(c), text) for c in re.findall(r"\.([\w-]+)", s))]
        bodies = [b for _, b in rules] + inline
        whole = " ".join("{" + b + "}" for b in bodies) + re.sub(r"<style\b.*?</style>", "", text, flags=re.S | re.I)
        n, open_file = len(want["tests"]), path in opened
        page_needs = {g for g, rx in GROUPS.items() if g not in TOTALS and re.search(rx, whole, re.I)}
        needs[path] = [page_needs | {k for k in TOTALS if u[k]} for u in used[path]]
        for u, c, f in zip(used[path], chrome[path], fire[path]):
            for scope in ("all", "open") if open_file else ("all",):
                totals[scope, "rtl and sideways"] += u["rtl"] and u["sideways"]
                totals[scope, "subtests"] += 1
                totals[scope, "rtl"] += u["rtl"]
                totals[scope, "sideways"] += u["sideways"]
                totals[scope, "rtl or sideways"] += u["rtl"] or u["sideways"]
                totals[scope, "neither, and Chromium passes"] += c and not (u["rtl"] or u["sideways"])
                totals[scope, "neither, and both pass"] += c and f and not (u["rtl"] or u["sideways"])
                totals[scope, "both browsers fail"] += not c and not f
                totals[scope, "both browsers pass"] += c and f
        for scope in ("all", "open") if open_file else ("all",):
            totals[scope, "files"] += 1
            totals[scope, "files with rtl or sideways"] += any(u["rtl"] or u["sideways"] for u in used[path])
            totals[scope, "files with those words in their CSS"] += bool(re.search(GROUPS["rtl"] + "|" + GROUPS["sideways"], whole, re.I))
        if not open_file:
            continue
        found = collections.defaultdict(set)
        for name, value in re.findall(r"([a-z-]+)\s*:\s*([^;{}]+)", " ; ".join(bodies), re.I):
            value = re.sub(r"\s+", " ", value.replace("!important", "")).strip().lower()
            found["property"].add(name.lower())
            for unit in re.findall(r"(?<![\w#-])[\d.]+(%|[a-z]+)", value):
                found["unit"].add(unit)
            for word in re.findall(r"(?<![\w.-])[a-z-]*[a-z](?:\(|(?![\w-]))", re.sub(r"url\([^)]*\)|\"[^\"]*\"|'[^']*'", "", value)):
                if not re.search("color|background|font-family|^font$|^--|area", name):
                    found["value"].add(name.lower() + ": " + word)
        found["outside file"] = set(sheets) | {os.path.basename(u) for u in re.findall(r"""src\s*=\s*["']?([^"'\s>]+)""", text)}
        found["group"] = page_needs
        found["at-rule or selector part"] = set(re.findall(r"@[a-z-]+", css)) | set(re.findall(r"::?[a-z-]+(?=[^{}]*\{)", " ".join(s + "{" for s, _ in rules)))
        found["tag"] = {t.lower() for t in re.findall(r"<([a-zA-Z][\w-]*)", text)}
        found["doctype"] = {"standards mode" if re.search(r"<!doctype html", text, re.I) else "quirks mode"}
        for kind, keys in found.items():
            for key in keys:
                kinds[kind][key][0] += 1
                kinds[kind][key][1] += n
        for key in ("display", "fonts"):  # computed, per subtest
            hit = collections.Counter(v for u in used[path] for v in u[key])
            for v, c in hit.items():
                kinds["computed " + key][v][0] += 1
                kinds["computed " + key][v][1] += c
    for kind in kinds:
        table(kind, kinds[kind], 90 if kind in ("property", "value") else 40)

    print("\n## totals\n")
    for (scope, key), n in sorted(totals.items()):
        print(f"{scope:5} {key:40} {n}")

    print("\n## build order: each step adds the group that completes the most open subtests; columns: open, all\n")
    todo = collections.Counter(frozenset(s) for p in opened for s in needs[p])
    every = collections.Counter(frozenset(s) for sets in needs.values() for s in sets)

    def reach(have, counts=todo):
        return sum(n for s, n in counts.items() if s <= have)
    for title, last in ("free order", set()), ("right-to-left and sideways last", TOTALS):
        have = set()
        print(f"{title}\n{'  (blocks, inlines, text, units)':54} {reach(have):6} {reach(have, every):6}")
        while reach(have) < sum(todo.values()):
            left = sorted(set(GROUPS) - have - last) or sorted(set(GROUPS) - have)
            # Up to three at once, by gain per group. One at a time never picks a group that only pays together with another.
            steps = [set(c) for size in (1, 2, 3) for c in itertools.combinations(left, size)]
            best = max(steps, key=lambda c: ((reach(have | c) - reach(have)) / len(c), -len(c)))
            if reach(have | best) == reach(have):
                last = set()
                if not set(GROUPS) - have - best:
                    break
            have |= best
            print(f"  + {' + '.join(sorted(best)):50} {reach(have):6} {reach(have, every):6}")

    print("\n## open files with subtests that both browsers fail\n")
    for path in sorted(opened):
        both = [i + 1 for i, (c, f) in enumerate(zip(chrome[path], fire[path])) if not c and not f]
        if both:
            print(path, f"{len(both)} of {len(chrome[path])}:", *both)

asyncio.run(main(*sys.argv[1:]))
