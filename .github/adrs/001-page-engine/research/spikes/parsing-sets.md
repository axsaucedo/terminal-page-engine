# Parsing sets (spike 6)

**Question.** Are the counts for the tokenizer, tree building and address sets right, what must our program print, and can the sets be trusted?

**Answer.** The counts hold: 6,824, 1,973 and 987. `suite/parsing.py` runs all three against our program or a real browser. The expected answers follow the published standards, also where both browsers fail them. 95% stays a fair goal for each set. Measured on 2026-12-24 with Chromium 159 and Firefox 159.

## What each case holds

| Set | Cases | Input and options | Expected answer |
|---|---|---|---|
| Tokenizer | 6,824 (7,050 runs: 70 cases name several start states) | a string, the start state, the last start tag (32 cases) | a list of tokens. 1,800 also list parse errors |
| Tree building | 1,973 in 62 files | HTML, a context element (206 fragments), scripting on (14) or off (28) | a dump of the tree |
| Addresses | 987 (305 expected failures) | a string and in 346 cases a base address | `href` and its parts, or failure |

The engine is one process for all cases. It reads one JSON request per line and answers with one JSON line: a list of tokens, the tree dump as a string, or an object with the parts of the address. The exact form is at the top of the runner. A crash, a hang or a bad line costs one case and the engine is started again. A hang is asked once more before it counts.

## Awkward cases

- **Start states.** A case with several states passes only if all of them pass.
- **Double escaping.** 10 tokenizer cases need a second round of unescaping, in input and output. The runner does it.
- **Half surrogates.** 4 of those hold half of a surrogate pair. A Rust string cannot, so we fail them. A web page cannot contain them either.
- **XML rules.** 3 of the 4 cases in `xmlViolation.test` ask for changes that HTML does not make. Both browsers fail those 3. We fail them too, on purpose: 6,817 is the most a normal engine reaches.
- **Scripts.** Of the 14 cases with scripting on, only 6 run a script. The other 8 only need the parser's scripting flag, because it changes `noscript`. So 1,967 trees are in reach without JavaScript.
- **Selected content.** 4 cases in `webkit02.dat` want an `option` copied into `selectedcontent`. That is more than parsing.
- **Processing instructions.** 124 cases follow a recent change in the standard: `<?x y?>` is now a node of its own and no longer a comment.
- **Parse errors** are not judged. WPT does not judge them either.
- **Address extras.** `searchParams` (9 cases) and `relativeTo` (18) are not judged. They test JavaScript interfaces.
- **International host names.** 43 passing cases have a host that is not plain ASCII or starts with `xn--`. An engine that refuses them all could still reach 944 (counted by a pattern, so a few off).

## The browsers as engines

| Passes | Chromium | Firefox |
|---|---|---|
| Tree building | 1,956 | 1,873 |
| Addresses | 893 (90.5%) | 914 (92.6%) |
| Tokenizer, of the 5,426 that can be asked | 5,422 | 5,395 |

A browser has no way to print its tokens. Cases whose tokens are only text and comments can be read off a fragment. The other 1,398 are not checked against a browser.

- **Trees, both fail 4.** Two put a NUL character in a `textarea` or `title` fragment, two nest forms in a `template` fragment.
- **Trees, only Chromium: 13.** The `search` element (5), U+FFFD before a frameset (4), NUL (3), `select` (1).
- **Trees, only Firefox: 96.** 84 of its 100 failures are in the processing instruction file, and in all 84 it still makes a comment. The same holds for its 25 failures in `test3.test`.
- **Addresses, both fail 21.** Chromium alone fails 73, mostly `file:` addresses and spaces in hosts. Firefox alone fails 52, mostly because it drops the host of a `file:` address.

### Are the 21 shared address failures clear in the standard?

Yes, all of them. I read the rules in the URL standard, updated 8 December 2026:

| Cases | Rule |
|---|---|
| 5: spaces at the end of an opaque path | "opaque path state": a space before `?` or `#` becomes `%20` |
| 11: Windows drive letters in `file:` addresses with a base | "file state", "file slash state" and "shorten a path" |
| 2: `|` in a path stays as it is | it is in the userinfo set, not in the path set |
| 3: a backslash with a base that is not special | "relative state" treats it as a slash only for special schemes |

The same was read for the 4 trees that both fail: the RCDATA state turns NUL into U+FFFD, and a parser whose context is a `template` ignores the rule against nested forms. So the browsers miss 95%, but the answers are not in doubt. **Keep the goal: 938 of 987.** The room is 49 cases, so the `file:` rules must be done with care if international host names are left out.

## How the runner was proven

- A stand-in engine that replays the right answers passes all 9,784 cases, in 8 seconds.
- One that crashes, hangs, prints rubbish or answers wrongly in 31 chosen cases loses exactly 31.
- One that answers every request with an empty list passes 40 tokenizer cases. That is the floor. The other sets have a floor of 0.
- WPT's own page for the tree cases gives the same failures per file in both browsers. It skips the 28 cases with scripting off, and Firefox fails one of those.

A full run takes about 30 seconds in Chromium and 60 in Firefox on a busy machine.

~~~sh
python suite/parsing.py --engine chromium --refs tmp/refs --fails
python suite/parsing.py --engine "target/release/page-engine" --refs tmp/refs tree
~~~

## What broke, and a correction

- The first runner started a process per case, about 10,000 of them. It now starts one.
- The first check against WPT's page timed out. My script could attach its hook after the page had finished. With the hook in place before the page runs, it passes.
- The message of commit 222a832 says every difference was read. That was too much: at that time I had read all address differences, but only samples of Firefox's failures in the processing instruction file and in `test3.test`. Both groups have been sorted in full since, by a script, with the result above.
