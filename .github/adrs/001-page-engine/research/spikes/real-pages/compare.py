"""Compare the box lists of two browsers, in absolute numbers and box by box.

Usage: python compare.py CAPTUREDIR [A B]    default: chromium firefox
Elements are matched by their place in the document, since both browsers build the same tree without scripts.
"""
import collections, difflib, json, pathlib, re, sys

cap = pathlib.Path(sys.argv[1])
A, B = (sys.argv[2:4] + ["chromium", "firefox"])[:2] if sys.argv[3:] and __file__.endswith("compare.py") and "check_" not in __file__ else ("chromium", "firefox")
LIMITS = (1, 2, 5)
NOT_TEXT = {"img", "svg", "video", "canvas", "iframe", "input", "button", "select", "textarea", "object", "embed"}


def load(name, setup):
    return json.loads((cap / (name + "." + setup + ".json")).read_text())


def in_text(b):
    """Inline boxes are parts of a line: a word more or less on the line moves them."""
    return b["display"] == "inline" and b["tag"] not in NOT_TEXT


def usable(boxes):
    """Boxes outside text that are drawn; the inside of an svg is a picture, not layout."""
    keep, svg = [], set()
    for i, b in enumerate(boxes):
        if b["parent"] in svg or (b["parent"] >= 0 and boxes[b["parent"]]["tag"] == "svg"):
            svg.add(i)
        elif b["drawn"] and not in_text(b) and b["display"] != "contents":
            keep.append(i)
    return keep


def links(boxes, keep):
    """For each box its nearest usable ancestor, the box before it there, and its last child in the flow."""
    kept, up, before, last, seen = set(keep), {}, {}, {}, {}
    for i in keep:
        p = boxes[i]["parent"]
        while p >= 0 and p not in kept:
            p = boxes[p]["parent"]
        up[i] = p
        before[i] = seen.get(p)
        if boxes[i]["position"] not in ("absolute", "fixed"):
            seen[p] = i
            last[p] = i
    return up, before, last


def local(boxes, ref, up, before, last, i):
    """Where a box sits against its neighbours and how large it is on its own, so that one error counts once.

    Two readings for each number: against the nearest edge (chosen in the reference), and against the parent's start.
    For the height: the whole height, and what is left below the last child."""
    r = {}
    b, rb = boxes[i], ref[i]
    for at, size in (("x", "w"), ("y", "h")):
        edges = []
        if up[i] >= 0:
            edges += [(up[i], 0), (up[i], 1)]
        if before[i] is not None:
            edges += [(before[i], 0), (before[i], 1)]
        if edges:
            n, end = min(edges, key=lambda e: abs(rb[at] - ref[e[0]][at] - e[1] * ref[e[0]][size]))
            r[at] = b[at] - boxes[n][at] - end * boxes[n][size], b[at] - (boxes[up[i]][at] if up[i] >= 0 else 0)
        else:
            r[at] = b[at], b[at]
    r["w"] = b["w"], b["w"]
    c = last.get(i)
    r["h"] = b["h"], b["h"] if c is None else b["y"] + b["h"] - boxes[c]["y"] - boxes[c]["h"]
    return r


def local_errors(x, y, up, before, last, i):
    """A number is right when one of its two readings is right."""
    p, q = local(x, x, up, before, last, i), local(y, x, up, before, last, i)
    return {k: min(abs(m - n) for m, n in zip(p[k], q[k])) for k in "xywh"}


names = sorted(p.name[: -len(".%s.json" % B)] for p in cap.glob("*.%s.json" % B) if (cap / p.name.replace("." + B + ".", "." + A + ".")).exists())
total = collections.Counter()
print("%-18s %6s | %-29s | %-29s | %-14s | %s" % ("page", "boxes", "page numbers >1 >2 >5 (y >2)", "local >1 >2 >5 (x y w h >2)", "lines differ", "text"))
for name in names:
    a, b = load(name, A), load(name, B)
    x, y = a["boxes"], b["boxes"]
    if [e["tag"] for e in x] != [e["tag"] for e in y]:
        print(name, "TREES DIFFER", len(x), len(y))
        continue
    keep_a, keep_b = usable(x), usable(y)
    keep = [i for i in keep_a if i in set(keep_b)]
    only = len(keep_a) + len(keep_b) - 2 * len(keep)
    up, before, last = links(x, keep)
    far, near, side = collections.Counter(), collections.Counter(), collections.Counter()
    worst = []
    for i in keep:
        d = max(abs(x[i][k] - y[i][k]) for k in "xywh")
        each = local_errors(x, y, up, before, last, i)
        e = max(each.values())
        for l in LIMITS:
            far[l] += d > l
            near[l] += e > l
        far["y"] += abs(x[i]["y"] - y[i]["y"]) > 2
        for k in "xywh":
            side[k] += each[k] > 2
        if e > 2:
            worst.append((round(e, 1), x[i]["tag"], x[i]["cls"][:30], {k: round(v, 1) for k, v in each.items() if v > 2}))
    blocks = [i for i in keep if x[i]["text"]]
    lines = sum(x[i]["lines"] != y[i]["lines"] for i in blocks)
    inline = [i for i, e in enumerate(x) if e["drawn"] and in_text(e)]
    words = [re.sub(r"[ \t\xa0]+", " ", t["text"]).split("\n") for t in (a, b)]
    words = [[l.strip() for l in w if l.strip()] for w in words]
    same = "exact" if a["text"] == b["text"] else "same but spaces" if words[0] == words[1] else "%d lines differ" % sum(d[0] in "-+" for d in difflib.ndiff(*words)) if len(words[0]) < 3000 else "differs"
    print("%-18s %6d | %5d %5d %5d (%5d)%s | %5d %5d %5d (%d %d %d %d) %.1f%% | %d of %d | %s" % (name, len(keep), far[1], far[2], far[5], far["y"], " +%d" % only if only else "",
          near[1], near[2], near[5], *(side[k] for k in "xywh"), 100 * near[2] / max(1, len(keep)), lines, len(blocks), same))
    if len(sys.argv) > 4:
        groups = collections.Counter((t, c, tuple(d)) for _, t, c, d in worst)
        print("     ", groups.most_common(int(sys.argv[4])), sorted(worst, key=lambda w: -w[0])[:4])
    total.update({"pages": 1, "boxes": len(keep), "no box >2": far[2] == 0, "no local >2": near[2] == 0, "page >2": far[2], "local >2": near[2], "local >1": near[1], "lines": lines, "blocks": len(blocks),
                  "inline": len(inline), "inline >2": sum(max(abs(x[i][k] - y[i][k]) for k in "wh") > 2 for i in inline)})
print(dict(total))
