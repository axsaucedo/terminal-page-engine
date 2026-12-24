# Proposed research

Status: proposed on 2026-12-24.

## The question

Can we build, from nothing, an engine that lays out static HTML and CSS closely enough to real browsers to be useful in a pane, and can a machine judge it without trusting us? The portfolio page says yes on both counts. This round checks the claims the build would rest on and finds the simplest design that works.

## What exists already

The portfolio page is the desk research: the options, the test sets, the other engines and a default for each decision. We do not repeat it. Two of its claims were looked at again before writing this. The pinned Web Platform Tests (WPT) commit is real, and its full id is `7b578f6372269ffbc590c59e89072c7aaacaf017`. Its counts come from pattern matching on page source, which it says can be off by a few files.

## Spikes

Each spike tests one thing with the smallest code that can, and ends in one findings file under `spikes/`. The code of a spike is thrown away. A script that made a number we rely on is kept beside its findings.

### Worker 1: the reference

1. **Layout numbers.** Does the slice hold 884 files and 10,260 subtests, and do Chromium and Firefox score as claimed? Then the real question: can a runner outside the page judge as the page's own script does? Strip the expected numbers, take the boxes out of Chromium, compare them in Python, and set each verdict beside the one from WPT's own `check-layout-th.js`. **Gate: the same verdict on every subtest, or each difference explained.** Nothing is built on this set before that.
2. **What a trivial engine scores.** Count what passes when every box is 0 by 0, and when every box is a plain block. That is the floor the score starts from.
3. **What the slice asks for.** Count files and subtests by CSS property, value, unit, display type, font and outside file. This orders the plan, and shows which files need right-to-left or sideways text.

### Worker 2: text and real pages

4. **Text widths.** Do Core Text widths, ascent, descent and line height match Chromium's for the same installed fonts and for Ahem, at several sizes? What tolerance do kerning, ligatures and rounding need? Find the thinnest way to call Core Text from Rust.
5. **Real pages.** Save about 20 public documentation pages with their styles. How far apart are Chromium and Firefox on them? If two real browsers differ by more than 2 pixels outside text, the goal of "no box more than 2 pixels off" has to change. Say how the box list is taken and matched. Check that `innerText` is a fair expected answer for our plain text.

### Worker 3: the other sets and the pane

6. **Parsing sets.** Confirm the counts for the HTML tokenizer (6,824), tree building (1,973, 14 of them with scripts) and addresses (987). Say what form of output each needs from our program.
7. **Pictures.** For the 1,839 picture tests, do Chromium and Firefox draw the same picture? Do both match the reference page? Only tests where they agree are fit to use. Measure how many a blank page passes.
8. **The pane.** Can a program show a picture in a ph pane and in plain Ghostty with the kitty picture protocol, and scroll it smoothly? How does a script check that from outside, with a pseudo-terminal and no person?

## What this round decides

- Whether set A is a sound judge, and what exactly the score counts.
- The tolerance for real fonts and real pages, measured and not guessed.
- The order of the build, from what the tests and real pages use.
- Which crates are allowed, and what goes into `FORBIDDEN.md`.

## Rules for the spikes

References run in a fresh Playwright profile through Python, never the owner's browsers. Test data is downloaded from the public repositories at pinned commits into `tmp/`. Workers read specifications and tests. They do not read the source of Servo, Stylo, Taffy or Blitz, so that nothing is copied by accident.

## When it is done

A `round-1-findings.md` says what held, what broke, and whether another round is needed.
