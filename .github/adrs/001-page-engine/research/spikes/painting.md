# The painting trial

**Question.** How far is the parked painter on the local branch `pane` (`d43d7af`) from a page on the screen?

**Answer.** Close. It had 8 compile errors, all small. After that it painted 7 of our own pages and all 19 saved real pages that I gave it, with no crash. Tried on 2026-12-27 in a throwaway copy under `tmp/page-plan-check`. No branch was changed.

[first-pixels.patch](painting/first-pixels.patch) is everything the copy changed, to start from. Its stub for SVG, its printed times and its leaked memory in `whole` are for the trial only.

## The errors

| Where, on the branch | What | In the trial |
|---|---|---|
| `src/paint/mod.rs:737`, `739`, `759`, `src/paint/decor.rs:485` | `svg.rs` does not exist | a file that draws nothing |
| `src/paint/words.rs:245` | `Font::size` is missing | one call to Core Text |
| `src/paint/mod.rs:414` | the list is read while it changes | collected first |
| `src/paint/decor.rs:527` | a `static` that cannot be one | leaked, needs a proper form |
| `src/paint/mod.rs:737` | `Path::moved` is missing | left out, so `clip-path: path()` is in the wrong place |

`main.rs` did not name the module and `serve` had no request `paint`. Both are in the patch.

## Faults that show

| Fault | Cause | How sure |
|---|---|---|
| Letters of the wrong size with web fonts, on `redis-set` and `ghpages-nlohmann` | `words.rs:247` keeps drawn letters by the address of their font. The font is freed after each line, and a new one gets the same address | Proven: with the fonts kept alive both pages are right |
| A select box draws all its options over each other, on `openbsd-ls` and our form page | Not looked for. The options have boxes, and all are painted | Seen, cause open |
| "Collapse" runs down the page as single letters on `rustdoc-vec` | Not looked for. It may be right without scripts: compare with Chromium first | Open |
| Empty places for icons and diagrams | SVG | Certain |
| Painting one view of `rustdoc-vec`, 159,000 pixels high, takes 1.2 s, and again 1.2 s the second time. Most pages take 10 to 50 ms, `docker-file` 170 | Not looked for. It grows with the page and not with the view | Measured on a Mac with a load of 82, so the numbers are too high |

Found by reading, not tried: a huge `text-shadow` or `box-shadow` blur asks for memory without a limit (`words.rs:109`, `decor.rs:204`), and a text shadow in a turned box is turned twice (`words.rs:107`).

## Sizes from memory

Measure these in Chromium: bullets (`decor.rs:723`), dashes and dots (`decor.rs:651`), the dark sides of borders (`decor.rs:95`), underlines (`words.rs:309`), made-up italic and bold (`words.rs:237`, `246`) and controls (`decor.rs:756`).

## What else could draw it

- **`md-editor`** breaks lines with `CTTypesetter`, which `FORBIDDEN.md` rules out, and its pages are Markdown only.
- **`engine-2d`** is a program and no library, needs Skia, and lays out text with Skia's paragraphs. Nothing in it takes letters at given places.
- **`md-editor/src/term.rs`** can be copied: the `unsafe` calls go into `src/mac.rs` without `libc`, base64 is a few lines, and `ROWS` is 8, as ADR-002 says. The file comes from ph view, so name its origin.

## Not checked

- **Whether a box moved.** The layout score was not run on the branch, because the Mac was too busy. It is the first check of step 1.
- **Whether it looks like Chromium.** I looked at the pictures and compared them with nothing.
- **The picture tests.** Not run, so there is no count.
- **The viewer.** Nothing of it was tried in Rust. The `pane` spike showed pictures in ph with Python.
