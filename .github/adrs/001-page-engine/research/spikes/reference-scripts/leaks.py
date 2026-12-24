"""Where a page still says, or said, one of its own expected numbers outside the answer attributes.

  leaks.py WPT OUT

OUT is a folder made by "layout.py prepare". Only numbers of two digits or more count. Held files are not read.
"""
import collections, json, os, re, sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../../../../suite"))
import layout

wpt, out = sys.argv[1:]
expected = json.load(open(os.path.join(out, "expected.json")))
TAG = r"<(?:\"[^\"]*\"|'[^']*'|[^'\">])*>"


def places(text):
    bare = re.sub(r"<!--.*?-->|<(script|style|title)\b.*?</\1\s*>", " ", text, flags=re.S | re.I)
    return {
        "comments": " ".join(re.findall(r"<!--.*?-->|/\*.*?\*/", text, re.S)),
        "page title": " ".join(re.findall(r"<title\b[^>]*>(.*?)</title", text, re.S | re.I)),
        "meta, help and author": " ".join(t for t in re.findall(r"<(?:meta|link)\b[^>]*>", text, re.I) if "stylesheet" not in t),
        "title attributes": " ".join(re.findall(r"""\stitle\s*=\s*("[^"]*"|'[^']*')""", text)),
        "ids and class names": " ".join(re.findall(r"""\s(?:id|class)\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)""", bare)),
        "visible text": re.sub(TAG, " ", bare),
    }


found = {"original": collections.defaultdict(list), "stripped": collections.defaultdict(list)}
for path in open(os.path.join(os.path.dirname(layout.__file__), "set-a.txt")).read().split():
    answers = {v for d in expected[path]["data"].values() for v in d.values() if re.fullmatch(r"\d{2,}(\.\d+)?", v)}
    for side, file in ("original", os.path.join(wpt, path)), ("stripped", os.path.join(out, "pages", expected[path]["page"])):
        text = open(file, encoding="utf-8").read()
        assert side == "original" or not re.search(r"data-|<script|<!--|\son[a-z]+\s*=", text), path
        for place, words in {**places(text), "file name": os.path.basename(path) if side == "original" else ""}.items():
            if hits := answers & set(re.findall(r"\d+(?:\.\d+)?", words)):
                found[side][place].append((path, sorted(hits)))
for side, where in found.items():
    print(side)
    for place, files in where.items():
        print(f"  {place:24} {len(files):4} files")
        for path, hits in files[:40] if side == "stripped" else []:
            print("     ", path, *hits[:6])
