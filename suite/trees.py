"""Compare our trees with Chromium's on real pages, on the same pages damaged, on tag soup and on deep pages.

  trees.py --pages DIR [--engine CMD] [--soup N] [--seed N] [--show N]

Source of truth: Chromium 159 run live, scripts off. Where it differs from us, Firefox 159 is asked too, and a tree that equals
Firefox's is counted apart. Chromium alone is known to differ from the standard for `search`, for NUL and U+FFFD before a frameset
(research/spikes/parsing-sets.md), for an `a` or `b` with an attribute named `is`, for a table part after a `title` in a template, and for
</foreignObject> where an HTML element has that name. White space after </body> does not reopen formatting elements there. The soup leaves out
what it can of these, and processing instructions, which Firefox does not know yet.
"""
import argparse, difflib, os, random, shlex, sys
from parsing import Case, ask_browser, ask_command

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TAGS = """a b i em font nobr code p div span ul ol li dl dt dd h1 h2 table caption colgroup col tbody thead tr td th select option optgroup
button form input br hr img pre textarea style script template svg g path desc math mi mtext annotation-xml ruby rb rt
rtc rp object marquee section address body html head frameset frame noscript iframe plaintext x-y image details summary fieldset""".split()
EXTRAS = ["x", " ", "\n", "a b", "<!--c-->", "<!x>", "&amp;", "&copy", "&#x80;", "<![CDATA[q]]>", "<", "</", "<!DOCTYPE html>"]
ATTRIBUTES = ["", "", "", " id=1", " class='a b' id=2", " type=hidden", " size=4", "/", " encoding=text/html", " xlink:href=u viewbox=1"]


CONTEXTS = "div td tr tbody table caption colgroup body html frameset button svg:svg svg:foreignObject math:mi math:annotation-xml".split()


def soup(rng):
    """Mostly tags, and end tags of what is open, so that the odd rules meet each other."""
    kinds = rng.sample(TAGS, rng.randint(2, 9))
    out = [rng.choice(["", "<!DOCTYPE html>"])]
    for _ in range(rng.randint(3, 40)):
        roll, tag = rng.random(), rng.choice(kinds)
        out.append(f"<{tag}{rng.choice(ATTRIBUTES)}>" if roll < 0.5 else f"</{tag}>" if roll < 0.75 else rng.choice(EXTRAS))
    return "".join(out)


def damage(html, rng):
    """What goes wrong in real files: a part is lost, moved or doubled, and quotes, brackets and end tags are missing."""
    for _ in range(rng.randint(1, 5)):
        at, size = rng.randrange(len(html)), rng.randint(1, 3000)
        kind, part = rng.randrange(5), html[at:at + size]
        if kind == 0:
            html = html[:at] + html[at + size:]
        elif kind == 1:
            html = html[:at] + html[at + size:at + 2 * size] + part + html[at + 2 * size:]
        elif kind == 2:
            html = html[:at] + part + part + html[at + size:]
        elif kind == 3:
            html = html[:at] + part.replace(rng.choice(['"', ">", "</", "<"]), "", 5) + html[at + size:]
        else:
            html = html[:at] + f"<{'/' * rng.randrange(2)}{rng.choice(TAGS)}>" + html[at:]
    return html


def deep():
    """Around the depth of 512 where Chromium stops nesting."""
    insides = ["<div>x<p>y<img>z<!--c-->", "<table>f<tr><td>x<td>y<b>k</table>z", "<svg><g><g><path/><g>t</g></g></svg>z", "<b>1<i>2<p>3</b>4</i>5",
               "<ul><li>a<li>b</ul>z<br><input>", "<template><div><p>x</template>y", "<select><option>a<option>b</select>c<pre>\n\nd"]
    for inside in insides:
        for depth in list(range(502, 515)) + [600]:
            yield f"<!DOCTYPE html>{'<div>' * depth}{inside}{'</div>' * 5}w"


def shadows():
    """A template that is a declarative shadow root is no child of its parent. Which elements may have one, and what goes wrong."""
    root = "<template shadowrootmode=open><b>in</b><slot></slot></template>"
    hosts = ["article", "body", "div", "h3", "p", "section", "span", "x-y", "a", "table", "ul", "button", "pre", "font-face", "annotation-xml", "main"]
    pages = [f"<{host}>a{root}b</{host}>c" for host in hosts]
    pages += ["<div>" + root.replace("open", mode) + "x" for mode in ["CLOSED", "' open'", "''", "x", "open shadowrootdelegatesfocus shadowrootclonable"]]
    pages += [f"<div>{root}{root}x", f"{root}x", f"<body>{root}x", f"<head>{root}<p>x", f"<div><template>a{root}<p>{root}</p></template>x",
              f"<div><template shadowrootmode=open><p>{root}y</p>{root}</template>x", f"<svg><g>{root}</g><foreignObject><div>{root}z", f"<table><tr><td>{root}y<td><div>{root}",
              f"<table><div>{root}y", "<div><template shadowrootmode=open>never closed<p>x", "<div><b><template shadowrootmode=open></b><i></template>x</div>y",
              "<div><template shadowrootmode=open><tr><td>x</template>y", "<div>" * 508 + "<template shadowrootmode=open>" + "<i>k" * 6 + "</template>y<p>z"]
    return [f"{doctype}{page}" for page in pages for doctype in ("", "<!DOCTYPE html>")]


def short(dump):
    """The depth as a number, because a page 500 deep does not fit on a line."""
    return [f"{(len(line) - len(line[2:].lstrip()) - 2) // 2} {line[2:].lstrip()}" for line in dump.split("\n")]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--pages", default=ROOT + "/tmp/refs/pages")
    ap.add_argument("--engine", default=shlex.quote(ROOT + "/target/release/page-engine"))
    ap.add_argument("--soup", type=int, default=1000)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--show", type=int, default=3, help="print this many differences of each kind")
    args = ap.parse_args()
    rng = random.Random(args.seed)
    pages = {}
    with open(ROOT + "/suite/pages.txt") as f:
        for name in f.read().split():
            with open(f"{args.pages}/{name}/index.html", encoding="utf-8", errors="replace") as page:
                pages[name] = page.read().replace("\0", "")
    page = lambda name, html, options={}: Case(name, html, options, None)
    fragment = lambda: {"fragment": rng.choice(CONTEXTS).replace(":", " ")}
    kinds = {
        "real pages": [page(name, html) for name, html in pages.items()],
        "damaged pages": [page(f"{name}, damage {i}", damage(html, rng)) for name, html in pages.items() for i in range(3)],
        "deep pages": [page(f"deep {i}", html) for i, html in enumerate(deep())],
        "shadow roots": [page(f"shadow {i}", html) for i, html in enumerate(shadows())],
        "tag soup": [page(f"soup {i}", soup(rng)) for i in range(args.soup)],
        "soup in an element": [page(f"fragment {i}", soup(rng), fragment()) for i in range(args.soup // 2)],
    }
    failed = False
    for kind, cases in kinds.items():
        ours, theirs = ask_command(args.engine, "tree", cases), ask_browser("chromium", "tree", cases)
        differ = [(c, a, b) for c, a, b in zip(cases, ours, theirs) if a != b]
        second = ask_browser("firefox", "tree", [c for c, _, _ in differ]) if differ else []
        wrong = [d for d, f in zip(differ, second) if d[1] != f]
        failed |= bool(wrong)
        print(f"{kind}: {len(cases) - len(differ)} of {len(cases)} trees equal Chromium's, {len(differ) - len(wrong)} more equal Firefox's")
        for case, a, b in sorted(wrong, key=lambda w: len(w[0].input))[:args.show]:
            print(f"  {case.id} {case.options or ''} {case.input.replace('<div>' * 50, '...')[:400]!r}")
            lines = difflib.unified_diff(short(b), short(str(a)), "chromium", "ours", n=2, lineterm="")
            print("\n".join("    " + line[:160] for line in list(lines)[:25]))
    return failed


if __name__ == "__main__":
    sys.exit(main())