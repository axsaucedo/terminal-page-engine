"""Which CSS the saved pages use, by number of pages. Only rules that match something at this window size.

Usage: python features.py CAPTUREDIR
"""
import collections, json, pathlib, sys

files = [f for f in sorted(pathlib.Path(sys.argv[1]).glob("*.chromium.json")) if not f.name.startswith("report-")]
pages = [json.loads(f.read_text()) for f in files]
print(len(pages), "pages")
for part in ("props", "values", "functions", "units", "selectors", "at"):
    n = collections.Counter(k for p in pages for k in p["css"][part])
    print("\n" + part + ":", ", ".join("%s %d" % (k, v) for k, v in n.most_common() if v > 1 or part not in ("props", "values")))
for what in ("display", "position", "float"):
    n = collections.Counter(v for p in pages for v in {b[what] for b in p["boxes"] if b["drawn"]})
    print("\ncomputed", what + ":", dict(n.most_common()))
tags = collections.Counter(t for p in pages for t in {b["tag"] for b in p["boxes"] if b["drawn"]})
print("\ntags:", ", ".join("%s %d" % t for t in tags.most_common(70)))
print("\npages with style attributes", sum(p["css"]["style_attributes"] > 0 for p in pages), "with old layout attributes", sum(p["css"]["old_attributes"] > 0 for p in pages), "in quirks mode", sum(p["mode"] == "BackCompat" for p in pages))
print("web fonts loaded:", {f.name.split(".")[0]: sorted({x.rsplit(" ", 2)[0].strip('"') for x in p["fonts"]}) for f, p in zip(files, pages) if p["fonts"]})
