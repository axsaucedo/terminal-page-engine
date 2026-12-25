"""Make src/text/break_table.rs from the published Unicode data: which class of UAX 14 each character has.

  linebreaks.py [--check]

The data comes with the perl of macOS, so nothing is fetched. It is Unicode 13; the characters added since then count as letters.
Each entry is a letter for the class and how many characters have it, one after the other from U+0000. Hangul syllables are worked out by rule.
"""
import argparse, pathlib, subprocess, sys

OUT = pathlib.Path(__file__).resolve().parent.parent / "src/text/break_table.rs"
LETTER = dict(BA="B", BB="b", B2="T", BK="K", CB="C", CJ="J", CL="c", CP="d", CM="M", CR="R", EB="E", EM="m", EX="X", GL="G", HL="H", HY="h", ID="i",
              IN="n", IS="s", LF="L", NL="K", NS="N", NU="U", OP="O", PO="P", PR="p", QU="Q", RI="r", SP="S", SY="Y", WJ="W", ZW="Z", ZWJ="z", JL="j", JT="t", JV="v", H2="i", H3="i")
PERL = r"""use Unicode::UCD qw(prop_invmap); for my $p ("Line_Break", "East_Asian_Width", "General_Category", "Extended_Pictographic") {
  my ($from, $to) = prop_invmap($p); print join(" ", $p, map { "$from->[$_]:$to->[$_]" } 0 .. $#$from), "\n"; }"""


def table():
    out = subprocess.run(["/usr/bin/perl", "-e", PERL], capture_output=True, text=True, check=True).stdout
    maps = {}
    for line in out.splitlines():
        name, *ranges = line.split()
        maps[name] = values = []
        starts = [r.split(":") for r in ranges] + [["1114112", ""]]
        for (start, value), (end, _) in zip(starts, starts[1:]):
            values += [value] * (int(end) - int(start))
    runs = []
    for lb, wide, kind, picture in zip(*(maps[n] for n in ("Line_Break", "East_Asian_Width", "General_Category", "Extended_Pictographic"))):
        letter = LETTER.get(lb, "A")  # AI, AL, SG and what has no class. SA would need a dictionary.
        if lb == "SA" and kind in ("Mn", "Mc"):
            letter = "M"
        elif lb == "QU" and kind in ("Pi", "Pf"):  # quotes that open and close
            letter = {"Pi": "q", "Pf": "f"}[kind]
        elif wide in ("F", "W", "H") and letter in "Od":  # brackets of East Asia
            letter = {"O": "o", "d": "D"}[letter]
        elif picture == "Y" and kind == "Cn":
            letter = "E"
        if runs and runs[-1][0] == letter:
            runs[-1][1] += 1
        else:
            runs.append([letter, 1])
    while runs[-1][0] == "A":
        runs.pop()
    text = "".join(f"{letter}{count if count > 1 else ''}" for letter, count in runs)
    lines = [text[i:i + 128] for i in range(0, len(text), 128)]
    return "//! Made by suite/linebreaks.py from the data of Unicode 13. Do not edit.\n\npub const CLASSES: &str = \"\\\n" + "\\\n".join(lines) + "\";\n"


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="only see that the file is what this script makes")
    if ap.parse_args().check:
        sys.exit(OUT.read_text() != table() and "src/text/break_table.rs is not what the script makes")
    OUT.write_text(table())
    print(f"{len(OUT.read_text()):,} characters")
