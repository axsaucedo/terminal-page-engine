"""Write the named character references as a Rust table, sorted by bytes for a binary search.

  entities.py entities.json > src/parse/entities.rs

Source of truth: https://html.spec.whatwg.org/entities.json, the table of the HTML standard. It never changes, so this runs once.
"""
import json, sys

with open(sys.argv[1], encoding="utf-8") as f:
    table = json.load(f)
quote = lambda s: "".join(c if " " < c < "\x7f" and c not in '"\\' else "\\u{%X}" % ord(c) for c in s)
print("//! Made by suite/entities.py from https://html.spec.whatwg.org/entities.json. Do not edit.\n")
print("/// Names without the ampersand, in the order of their bytes, and the characters they stand for.")
print("#[rustfmt::skip]\npub static ENTITIES: &[(&str, &str)] = &[")
line = ""
for name in sorted(table):
    entry = f'("{name[1:]}", "{quote(table[name]["characters"])}"), '
    if len(line + entry) > 118:
        print("    " + line.rstrip())
        line = ""
    line += entry
print("    " + line.rstrip() + "\n];")
