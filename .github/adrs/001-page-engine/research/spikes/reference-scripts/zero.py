"""An engine that says every box is 0 by 0. It is the floor of the score, and the smallest example of the exchange format.

  layout.py run --out OUT --engine "python zero.py OUT/expected.json"   (absolute paths)

It reads the list of tags from the answers, which a real engine must never do.
"""
import json, sys

ZERO = ("offsetLeft offsetTop offsetWidth offsetHeight clientLeft clientTop clientWidth clientHeight "
        "scrollWidth scrollHeight rectWidth rectHeight").split()
BOX = {**dict.fromkeys(ZERO, 0), "display": "block", **{b + s: "0px" for b in ("padding", "margin") for s in ("Top", "Right", "Bottom", "Left")}}
tags = {e["page"]: e["tags"] for e in json.load(open(sys.argv[1])).values()}
for line in sys.stdin:
    print(json.dumps([{"tag": tag, **BOX} for tag in tags[json.loads(line)["page"]]]), flush=True)
