# Proposed research

Status: approved on 2026-12-24 by the orchestrator, after a separate worker reviewed it and its ten findings were taken in.

## The question

Can we build, from nothing, an engine that lays out static HTML and CSS closely enough to real browsers to be useful in a pane, and can a machine judge it without trusting us? The portfolio page says yes on both counts. This round checks the claims the build would rest on and finds the simplest design that works.

## What exists already

The portfolio page is the desk research: the options, the test sets, the other engines and a default for each decision. We do not repeat it. Two of its claims were looked at again before writing this. The pinned Web Platform Tests (WPT) commit is real, and its full id is `7b578f6372269ffbc590c59e89072c7aaacaf017`. Its rule for picking the layout files gives 884 again.

## Spikes

Each spike tests one thing with the smallest code that can, and ends in one findings file under `spikes/`. The code of a spike is thrown away. A script that made a number we rely on is kept beside its findings.

### Worker 1: the reference

1. **Layout numbers.** Does the slice hold 884 files and 10,260 subtests, and do Chromium and Firefox score as claimed? Then the real question: can a runner outside the page judge as the page's own script does? Strip the expected numbers, take the boxes out of Chromium, compare them in Python, and set each verdict beside the one from WPT's own `check-layout-th.js`. Copy the script's rules: a difference under 1 pixel passes; padding, margin and display must match exactly; one subtest covers the selected element, its whole subtree and its parent's own attributes. List every value the engine must report, including offsets from the offset parent, client and scroll sizes, padding, margin and display.
   Strip every attribute the script reads, `data-offset-x`, `data-offset-y`, `data-total-x` and `data-total-y` included, and all scripts. Look for answers left in comments, titles or visible text and list what is found. Show that Chromium's boxes are the same before and after stripping. List any file where another script changes the layout; it does not belong in a set that needs no JavaScript.
   **Gate: the same verdict on every subtest in Chromium and in Firefox, which fails over a thousand. Then shift or resize boxes on purpose: both judges must fail the same subtests.** Any difference left is listed by name, and its subtest counts as failed until fixed. Explain why Chromium reports 10,238 subtests and Firefox 10,260, and fix the total. Nothing is built on this set before the gate passes.
2. **What a trivial engine scores.** Count what passes when every box is 0 by 0, and when every box is a plain block. For the second, add `* { display: block !important }` to the page in Chromium and judge the result. Write no layout code. That is the floor the score starts from.
3. **What the slice asks for.** Count files and subtests by CSS property, value, unit, display type, font and outside file. This orders the plan. Say how many subtests remain without right-to-left and sideways text, and whether 70% can be reached without them. If not, the round proposes a new order or a new goal, recorded in `DECISIONS.md`.

### Worker 2: text and real pages

4. **Text widths.** Do Core Text widths, ascent, descent and line height match Chromium's for the same installed fonts and for Ahem, at several sizes? What tolerance do kerning, ligatures and rounding need? Find the thinnest way to call Core Text from Rust. Use it only for glyphs, widths and font metrics, never for line breaking or frames. Gate: with those widths and a simple greedy break at spaces, plain English paragraphs at three widths break where Chromium breaks them.
5. **Real pages.** Save about 20 public documentation pages with their styles, the HTML as served. Render them with JavaScript off, offline, at one fixed window size, in both browsers. Drop pages that are empty without scripts, and note which use web fonts. Pages stay in `tmp/`; only the list of addresses, dates and hashes is committed. How far apart are Chromium and Firefox on them? If two real browsers differ by more than 2 pixels outside text, the goal of "no box more than 2 pixels off" has to change. Say how the box list is taken and matched. Check that `innerText` is a fair expected answer for our plain text.

### Worker 3: the other sets and the pane

6. **Parsing sets.** Confirm the counts for the HTML tokenizer (6,824), tree building (1,973, 14 of them with scripts) and addresses (987). Say what form of output each needs from our program.
7. **Pictures.** For the 1,839 picture tests, do Chromium and Firefox draw the same picture? Do both match the reference page? A test is fit to use only if both browsers draw the same picture, within a stated pixel tolerance, and a blank page fails it.
8. **The pane.** Can a program show a picture in a ph pane that this run opened, with the kitty picture protocol, and replace it when scrolling? Gate: a script with a pseudo-terminal reads the bytes, decodes the picture and finds it equal to the one sent, before and after a scroll. Record the time per scroll step. Do not open or configure Ghostty: how it looks there goes under "Waiting on the owner".

## What this round decides

- Whether set A is a sound judge, and what exactly the score counts.
- The tolerance for real fonts and real pages, measured and not guessed.
- The order of the build, from what the tests and real pages use.
- The exact strip list, handed to the separate worker who writes the check that the engine cannot read the answers.
- Which crates are allowed. Parsers are our own unless an ADR says why not.

## Rules for the spikes

The orchestrator has fixed the holdout split before any spike, one file in five by a hash of the file path. Worker 1 may process all files, but findings and kept scripts name only open files. Held files appear only as totals. Worker 1 does not build features later. Builders get a copy of the open files only, never the full WPT checkout.

References run in a fresh Playwright profile through Python, never the owner's browsers. Test data is downloaded from the public repositories at pinned commits into `tmp/`. Workers read specifications and tests. They do not read the source of Servo, Stylo, Taffy or Blitz, so that nothing is copied by accident.

## When it is done

A `round-1-findings.md` says what held, what broke, and whether another round is needed.
