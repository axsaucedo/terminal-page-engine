"""Run the three parsing sets against an engine: our program, or a real browser.

  parsing.py [--engine CMD|chromium|firefox] [--refs DIR] [--fails] [--passed FILE] [tokens] [tree] [url]

Source of truth: published test data. html5lib-tests/tokenizer, WPT html/syntax/parsing/resources/*.dat and
WPT url/resources/urltestdata.json, all under --refs. The engine never sees an expected answer.

A command engine is one process for all cases. It reads one JSON request per line and answers each with one line of JSON:

  {"kind": "tokens", "input": "...", "state": "RCDATA state", "last-start-tag": "xmp"}   a list of tokens, as in html5lib-tests
  {"kind": "tree", "input": "...", "fragment": "svg path", "scripting": true}            the #document dump of the .dat files as a string
  {"kind": "url", "input": "...", "base": "..."}                                         an object with href and its parts, or "failure"

Keys that a case does not need are left out. On a crash, a hang or a line that is not JSON the case fails and the engine is started again.
"""
import argparse, collections, glob, json, os, re, shlex, subprocess, sys, threading

Case = collections.namedtuple("Case", "id input options expected")
SECTIONS = "#description #data #errors #new-errors #document-fragment #script-on #script-off #document".split()
TIMEOUT = 10  # seconds an engine gets for one case
UNASKED = object()  # a browser cannot answer this case
URL_KEYS = "href origin protocol username password host hostname port pathname search hash".split()


def unescape(value):
    """The second round of unescaping that doubleEscaped asks for, on every string inside value."""
    if isinstance(value, str):
        return re.sub(r"\\u([0-9A-Fa-f]{4})", lambda m: chr(int(m[1], 16)), value)
    if isinstance(value, list):
        return [unescape(v) for v in value]
    if isinstance(value, dict):
        return {unescape(k): unescape(v) for k, v in value.items()}
    return value


def join_text(tokens):
    """Neighbouring Character tokens count as one, so an engine may emit them one by one."""
    out = []
    for token in tokens:
        if out and token[0] == "Character" == out[-1][0]:
            out[-1] = ["Character", out[-1][1] + token[1]]
        else:
            out.append(token)
    return out


def token_cases(refs):
    for path in sorted(glob.glob(refs + "/html5lib-tests/tokenizer/*.test")):
        with open(path, encoding="utf-8") as f:
            tests = next(iter(json.load(f).values()))
        for n, t in enumerate(tests):
            if t.get("doubleEscaped"):
                t = {**t, "input": unescape(t["input"]), "output": unescape(t["output"])}
            for state in t.get("initialStates", ["Data state"]):
                options = {"state": state}
                if "lastStartTag" in t:
                    options["last-start-tag"] = t["lastStartTag"]
                # A case with several states has one id: it passes only if every state does.
                yield Case(f"tokens/{os.path.basename(path)}#{n}", t["input"], options, join_text(t["output"]))


def tree_cases(refs):
    for path in sorted(glob.glob(refs + "/wpt/html/syntax/parsing/resources/*.dat")):
        # newline="" because some inputs hold a carriage return on purpose.
        with open(path, encoding="utf-8", newline="") as f:
            lines = re.sub(r"\n\n\Z", "\n", f.read()).split("\n")
        tests, key = [], None
        for line in lines:
            if line in SECTIONS:
                if line == "#description" or (line == "#data" and key != "#description"):
                    tests.append({})
                key = line
                tests[-1][key] = []
            else:
                tests[-1][key].append(line)
        for n, t in enumerate(tests):
            options = {}
            if "#document-fragment" in t:
                options["fragment"] = t["#document-fragment"][0]
            if "#script-on" in t:
                options["scripting"] = True
            # The last line is the blank one between two tests.
            yield Case(f"tree/{os.path.basename(path)}#{n}", "\n".join(t["#data"]), options, "\n".join(t["#document"][:-1]))


def url_cases(refs):
    with open(refs + "/wpt/url/resources/urltestdata.json", encoding="utf-8") as f:
        tests = [t for t in json.load(f) if isinstance(t, dict)]
    for n, t in enumerate(tests):
        expected = "failure" if t.get("failure") else {k: t[k] for k in URL_KEYS if k in t}
        yield Case(f"url/{n}", t["input"], {} if t["base"] is None else {"base": t["base"]}, expected)


def verdict(kind, case, output):
    """True, False, or None if this engine cannot be asked the question."""
    if output is UNASKED:
        return None
    try:
        if kind == "tokens":
            return join_text(output) == case.expected
        if kind == "tree" or "failure" in (case.expected, output):
            return output == case.expected
        return all(output.get(k) == v for k, v in case.expected.items())
    except (TypeError, AttributeError, LookupError):
        return False


def ask_command(command, kind, cases):
    out, process, silent = [], None, 0
    for case in cases:
        request = json.dumps({"kind": kind, "input": case.input, **case.options}).encode() + b"\n"
        answer = None
        # A timeout on a busy machine is asked once more, of a fresh process, before it counts.
        for attempt in range(2):
            if silent >= 20:
                break  # an engine that never answers is not started thousands of times
            if process is None:
                process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            timer = threading.Timer(TIMEOUT, process.kill)
            timer.start()
            try:
                process.stdin.write(request)
                process.stdin.flush()
                answer, silent = json.loads(process.stdout.readline()), 0
                break
            except (OSError, ValueError):
                silent += 1
                hung = timer.finished.is_set()
                process = stop(process)
                print(f"no result: {case.id} {'timeout' if hung else 'crash or bad line'}", file=sys.stderr)
                if not hung:
                    break
            finally:
                timer.cancel()
        out.append(answer)
    stop(process)
    return out


def stop(process):
    if process:
        process.kill()
        process.communicate()


# A browser has no way to ask for its tokens. In a fragment the context element sets the tokenizer's first state,
# so cases whose tokens are only text and comments can still be read off the children.
BROWSER_JS = r"""
async ([kind, cases]) => {
  const NS = {"http://www.w3.org/2000/svg": "svg ", "http://www.w3.org/1998/Math/MathML": "math ",
              "http://www.w3.org/1999/xlink": "xlink ", "http://www.w3.org/XML/1998/namespace": "xml ", "http://www.w3.org/2000/xmlns/": "xmlns "};
  const STATE = {"Data state": "div", "RCDATA state": "textarea", "RAWTEXT state": "style", "Script data state": "script", "PLAINTEXT state": "plaintext"};
  const dump = (node, depth, out) => {
    const pad = "| " + "  ".repeat(depth);
    for (const c of node.childNodes) {
      if (c.nodeType == 10) out.push(pad + "<!DOCTYPE " + c.name + (c.publicId || c.systemId ? ' "' + c.publicId + '" "' + c.systemId + '"' : "") + ">");
      else if (c.nodeType == 8) out.push(pad + "<!-- " + c.data + " -->");
      else if (c.nodeType == 7) out.push(pad + "<?" + c.target + " " + c.data + "?>");
      else if (c.nodeType == 3) out.push(pad + '"' + c.data + '"');
      else {
        out.push(pad + "<" + (NS[c.namespaceURI] || "") + c.localName + ">");
        const attrs = [...c.attributes].map(a => [(NS[a.namespaceURI] || "") + a.localName, a.value]);
        for (const [k, v] of attrs.sort((a, b) => a[0] < b[0] ? -1 : 1)) out.push(pad + "  " + k + '="' + v + '"');
        if (c.localName == "template" && !NS[c.namespaceURI]) {
          out.push(pad + "  content");
          dump(c.content, depth + 2, out);
        }
        dump(c, depth + 1, out);
      }
    }
    return out;
  };
  // A document of its own without a window has scripting off, as our engine has.
  const context = (name, scripting) => {
    const doc = scripting ? document : document.implementation.createHTMLDocument("");
    const [ns, local] = name.includes(" ") ? name.split(" ") : [null, name];
    return ns ? doc.createElementNS(Object.keys(NS).find(k => NS[k] == ns + " "), local) : doc.createElement(local);
  };
  const ask = {
    async tokens(input, o) {
      if (!STATE[o.state] || o["last-start-tag"]) return null;
      const el = context(STATE[o.state]);
      el.innerHTML = input;
      return [...el.childNodes].map(c => [c.nodeType == 3 ? "Character" : c.nodeType == 8 ? "Comment" : "other", c.data ?? ""]);
    },
    async tree(input, o) {
      if (o.fragment) {
        const el = context(o.fragment, o.scripting);
        el.innerHTML = input;
        const root = el.content && o.fragment == "template" ? el.content : el;
        root.normalize();
        return dump(root, 0, []).join("\n");
      }
      const frame = document.createElement("iframe");
      if (!o.scripting) frame.sandbox = "allow-same-origin";
      frame.src = URL.createObjectURL(new Blob([input], {type: "text/html;charset=utf-8"}));
      const loaded = new Promise(done => { frame.onload = done; setTimeout(done, 10000); });
      document.body.append(frame);
      await loaded;
      frame.contentDocument.normalize();
      const out = dump(frame.contentDocument, 0, []).join("\n");
      frame.remove();
      return out;
    },
    async url(input, o) {
      let u;
      try { u = new URL(input, o.base); } catch { return "failure"; }
      return Object.fromEntries(%s.map(k => [k, u[k]]));
    },
  };
  const out = [];
  for (const [input, options] of cases) out.push(await ask[kind](input, options));
  return out;
}
""" % json.dumps(URL_KEYS)


def ask_browser(name, kind, cases):
    from playwright.sync_api import sync_playwright
    out = []
    with sync_playwright() as p:
        browser = getattr(p, name).launch()
        page = browser.new_page()
        # Nothing leaves the machine: one empty page is served, every other request is dropped.
        page.route("**", lambda r: r.fulfill(content_type="text/html", body="<!DOCTYPE html><body>") if r.request.url == "http://suite.test/" else r.abort())
        page.goto("http://suite.test/")
        for i in range(0, len(cases), 100):
            out += page.evaluate(BROWSER_JS, [kind, [[c.input, c.options] for c in cases[i:i + 100]]])
        browser.close()
    if kind == "tokens":
        readable = lambda c: all(t[0] in ("Character", "Comment") and "\0" not in t[1] for t in c.expected)
        out = [o if readable(c) and o is not None else UNASKED for c, o in zip(cases, out)]
    return out


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=root + "/target/release/page-engine")
    ap.add_argument("--refs", default=root + "/tmp/refs")
    ap.add_argument("--fails", action="store_true", help="print input, expected and actual of every failure")
    ap.add_argument("--passed", help="write the ids that pass to this file")
    ap.add_argument("sets", nargs="*", default=[], help="tokens, tree, url (default: all)")
    args = ap.parse_args()
    readers = {"tokens": token_cases, "tree": tree_cases, "url": url_cases}
    passed = []
    for kind in args.sets or readers:
        cases = list(readers[kind](args.refs))
        browser = args.engine in ("chromium", "firefox")
        outputs = ask_browser(args.engine, kind, cases) if browser else ask_command(shlex.split(args.engine), kind, cases)
        results = collections.defaultdict(list)
        for case, output in zip(cases, outputs):
            results[case.id].append(verdict(kind, case, output))
            if args.fails and results[case.id][-1] is False:
                print(f"FAIL {case.id} {case.options}\n  input    {case.input!r}\n  expected {case.expected!r}\n  actual   {output!r}")
        good = [i for i, r in results.items() if all(r)]
        unasked = sum(None in r for r in results.values())
        passed += good
        print(f"{kind}: {len(good)} of {len(results)} pass" + (f", {unasked} cannot be asked" if unasked else ""))
    if args.passed:
        with open(args.passed, "w") as f:
            f.write("".join(i + "\n" for i in passed))


if __name__ == "__main__":
    sys.exit(main())
