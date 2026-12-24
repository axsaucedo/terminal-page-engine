# Spikes 1 and 2: the judge and the floor

Run on 2026-12-24 with WPT at `7b578f6`, Playwright 1.65.2, Chromium 159.0.8154.6 and Firefox 159.0, window 800 by 600. Everything here was run unless it says otherwise. Held files appear only in totals.

## Answer

**The gate passes.** A judge outside the page gives the same verdict as WPT's own script on all 10,260 subtests, in both browsers. With boxes broken on purpose in five ways, both judges still agree on every subtest in both browsers. The set holds 884 files and 10,260 subtests. An engine whose boxes are all 0 by 0 scores 362. A page where every element is a block scores 3,567 in Chromium.

| | passes | fails | verdicts that differ from WPT's script |
|---|---|---|---|
| Chromium | 9,728 | 532 | 0 |
| Firefox | 8,919 | 1,341 | 0 |

Both pass 8,912, both fail 525, only Chromium passes 816, only Firefox 7. 696 files (7,543 subtests) pass completely in both; 541 of those files are open.

## Broken on purpose

The same extra style goes into the untouched page, judged by WPT's script, and into the stripped page, judged by ours.

| Extra style | fail in Chromium | fail in Firefox | verdicts that differ |
|---|---|---|---|
| none | 532 | 1,341 | 0 |
| `* {margin-left: 3px}` | 5,588 | 6,122 | 0 |
| `:nth-child(odd) {width: 37px; padding: 2px 3px 4px 5px}` | 9,174 | 9,284 | 0 |
| `:nth-child(even) {display: inline-block}` | 3,616 | 4,245 | 0 |
| `:nth-child(odd) {position: relative; left: 0.6px; top: 1.4px}` | 5,980 | 6,389 | 0 |
| `:nth-child(3n) {transform: scale(1.5); overflow: scroll; border: 2px solid}` | 2,963 | 3,568 | 0 |

Nearly all of these carry `!important`; it is left out of the table. Together they produce wrong values for all 20 kinds of answer. `data-expected-display` occurs only twice in the whole set, so it is the least tested rule.

## Three things that looked like differences

- **10,238 against 10,260.** The total is 10,260. The older script lost results on a busy machine and then counted the file as having no subtests. Python's web server queues five connections and drops the rest, so a page can load without a script or a style. The older script, run again with two tabs, reported 10,254 with 9,716 passing. With a queue of 128 and nothing else changed it reports 10,260 with 9,728 passing. We did not see the exact 10,238 again, because its six tabs are over the load limit. Our runner has the longer queue and counts a lost file as failed.
- **Ten subtests differed in Firefox at first.** They were in four grid files with sideways text. WPT's harness adds a `#log` element to the page when the first test starts, and Firefox then moves boxes. With the harness output off, none differ. That WPT's own runs also turn it off is from memory, not checked. So Firefox's answer in those files depends on what happened to the page before.
- **Two files have no subtests at all**, `css/css-align/content-distribution/baseline/align-content-block-002.html` and `-003.html`. They never call the script. The set has 882 files that count.

No page has a script that changes the layout. Each has only the three harness files and calls to `setup` and `checkLayout`.

**Boxes before and after stripping** are the same, value for value, for every element. For 880 files this compares the instant before WPT's script reads the page. Two more, `caption.html` and `td-box-sizing-003.html` in `css-tables/tentative`, call the script while the page still loads, probably before the font is there. Those two and the two without subtests are the same when both versions are read after loading (Chromium only).

## The rules

- A subtest is one element picked by the page's selector. It covers the element, everything inside it, and the answers on its parent.
- Sizes and offsets pass when they are less than 1 pixel off. An empty attribute is not checked. A value that does not exist, such as `offsetWidth` of an `svg`, fails.
- Padding and margin compare as text: `"10px"` without its unit must equal the attribute. Display compares as text.
- An unknown `data-` attribute fails the subtest. The set has none.
- Three subtests hold no answer and always pass, if the engine returns the right list of elements.

## The exchange format

The runner starts the engine once, in the folder of stripped pages. That folder is also the root for addresses such as `/fonts/ahem.css`. The window is 800 by 600. The runner writes one line per page and reads one line back:

```
{"kind": "boxes", "page": "css/css-flexbox/0a1b2c3d4e5f.html", "width": 800, "height": 600}
[{"tag": "html", "offsetLeft": 0, ...}, {"tag": "head", ...}, ...]
```

The answer has one object per element, in document order, `html` and `head` included and hidden elements too:

- `tag`: the local name, in lower case for HTML.
- `offsetLeft`, `offsetTop`, `offsetWidth`, `offsetHeight`, `clientLeft`, `clientTop`, `clientWidth`, `clientHeight`, `scrollWidth`, `scrollHeight`: numbers as the DOM gives them, which means whole pixels, and offsets from the offset parent. `null` where the DOM has none.
- `rectWidth`, `rectHeight`: the bounding rectangle after transforms, with fractions.
- `display`, `paddingTop` and the other three, `marginTop` and the other three: text as `getComputedStyle` gives it, such as `"10px"`.

Elements match answers by position alone. The list of tags must be the same as a browser's, or the whole file fails. So a wrong tree is a failure and not a shift. The engine is told nothing about which elements count.

A crash, 30 seconds without an answer, or a line that is not JSON fails all subtests of that page, and the engine starts again for the next. This was tried with a stand-in engine that replays Chromium's boxes: it gets 9,728, and when it misbehaves on 88 passing files, exactly those 88 change.

## The strip list

Removed from every page: all `script` elements, all HTML comments, comments in styles, the text of `title`, every attribute that starts with `data-` or `on`, `title` attributes (except on `style` and `link`, where they name a set of styles), `content` of `meta` with a name other than `viewport`, and `href` of `link` that is not a style sheet. Page files are renamed to a hash. Only files a page names are copied beside it. `prepare` stops if a real parser sees any other change in elements, attributes or visible text. No page asks for a file that is missing.

**Where answers can still leak.** Counted on the 698 open files, as pages where a number of two digits or more equals one of their own answers:

| Place | before | after |
|---|---|---|
| Comments | 28 | 0 |
| Page title | 2 | 0 |
| `meta`, help and author links | 7 | 0 |
| Visible text | 71 | 71 |
| Ids and class names | 34 | 34 |

The last two cannot go, because they are part of the layout. Many are chance or an ordinary style such as a class for 50%. For the worker who writes the leak check:

- `expected.json` lies one folder above the pages. An engine could open it, or the WPT checkout. Run the engine where it cannot read them, or search its source for such paths.
- The hash comes from the path, so an engine could carry a table of answers. Rename the pages, or change a size in a page, and see that the boxes follow.
- Folder names and the names of pictures still name the feature.

## The floor (spike 2)

| | total | open | held |
|---|---|---|---|
| Every box 0 by 0 | 362 | 314 | 48 |
| `* { display: block !important }` in Chromium | 3,567 | 2,924 | 643 |
| The same for `body` and below only | 3,776 | 3,078 | 698 |

The second line is not cheap to reach: it is Chromium's own block layout, with positioning, floats, sizing keywords and sideways text. It says that about a third of the score needs no flexbox, grid or tables. In that run css-align gives 1,452 of 1,599 and css-sizing 980 of 1,100, against 329 of 4,377 in css-grid.

## Run it again

`PY` is the shared Python, `S` is `.github/adrs/001-page-engine/research/spikes/reference-scripts`. Everything uses two tabs at most. One browser takes about a minute on a busy machine.

```
PY suite/layout.py prepare --wpt WPT --list suite/set-a.txt --out tmp/open
PY suite/layout.py run --engine chromium --out tmp/open
PY suite/layout.py run --engine "/full/path/engine" --out tmp/open --results tmp/verdicts.json
PY S/official.py WPT OUT firefox                 the gate
PY S/official.py WPT OUT firefox "CSS"           the gate with boxes broken
PY S/official.py WPT OUT firefox "" same         boxes before and after stripping
PY S/leaks.py WPT OUT
PY S/zero.py                                     the 0 by 0 engine. It reads the answers, so the sandbox now stops it
```

`prepare` needs Chromium, as the parser that finds the elements and applies the selectors. `run` with our own engine needs no browser. The totals above need both lists: add `--list holdout/set-a.txt`, for the orchestrator only. With `--results` a run over held files writes their names, so keep that file in `tmp/`.
