# Pictures (spike 7)

**Question.** Which picture tests can judge our engine, given that most show a green square and a blank page passes the WPT way of testing?

**Answer.** 1,448 of 1,743 candidates are fit. Their list is `suite/set-e.txt`. The two browsers draw them the same to the last pixel outside text. An engine that always draws the green square would pass 1,118 of them. If each test also runs with its colours exchanged and both must be right, that falls to 144. The pictures need not be committed: 34 different ones cover the whole set, and a script makes them again in one to three minutes. Measured on 2026-12-24 with Chromium 159 and Firefox 159 at 800 by 600.

## The candidates

The 1,839 of the research page cannot be made again, since its rule was not written down. The new rule: a page in one of its 12 CSS folders, without a script, that asks for "the same" as a reference page, and whose every reference page is one sentence and one filled square. By name these are `ref-filled-COLOUR-Npx-square` (also `-only`) and `pass_if_square_96px_black`. That gives **1,743**.

## What the browsers draw

| Pages | |
|---|---|
| Browsers agree on every pixel, text included | 0 |
| Browsers agree on every pixel outside text | 1,562 |
| of these, both show the same wrong picture | 113 |
| Equal to the reference page: Chromium | 1,538 |
| Equal to the reference page: Firefox | 1,389 |
| A blank page would pass | 3 |
| **Fit for use** | **1,448** |

A test is fit if the browsers agree on every pixel outside text, in both colourings, if the picture equals the reference page but for soft edges, and if a blank page fails.

- **The 113.** Both browsers lack the feature, mostly newer sizing keywords (55) and line breaking (22). Agreement alone would have made our engine copy their mistakes. So the reference page is needed as well as the browsers.
- **Soft edges.** 67 fit tests draw the square with letters of Ahem. Those have an edge one pixel wide that the reference lacks. In that one comparison a difference counts only if a solid block of 3 by 3 pixels differs.

| Folder | Fit | Folder | Fit |
|---|---|---|---|
| CSS2 | 381 | css-position | 43 |
| css-sizing | 316 | css-backgrounds | 24 |
| css-grid | 306 | css-text | 24 |
| css-flexbox | 272 | css-align | 16 |
| css-tables | 57 | css-display, css-box | 7, 2 |

What they need beside layout: 319 are XHTML pages, where `<div/>` closes itself and styles sit in CDATA. 205 name another file, mostly a PNG, or have an `img`. 30 have inline SVG, 120 use Ahem, 83 use sideways or right-to-left text, 25 test `grid-lanes`. These were counted by patterns.

## Tolerance: none, but two preparations

Compare the engine with Chromium's picture, allow **0 differing pixels**, and prepare the page first:

1. **Leave out the lines of text.** Letters never match between engines. The recorder saves the boxes of all text that is not in Ahem and paints them out, with 2 pixels more on each side. The weakness: something red under a line of text goes unseen.
2. **Fix the line height.** The normal line of Times is 18 pixels high in Chromium and 19 in Firefox. Every square below a sentence sat one pixel lower in Firefox, and only 3 pages agreed. The page server now adds `html{line-height:20px}` before the page's own styles. After that 1,562 agree. Our engine must be given the same prepared pages.

Our engine may still differ by a soft pixel at the edge of Ahem letters. That is for the build to measure. Do not allow more in advance: one pixel along the side of a square is a real layout error.

## How set E resists a green square

| An engine that | passes of 1,448 |
|---|---|
| draws nothing | 0 |
| always draws the 100 pixel green square | 1,118 |
| does so, and the exchanged colours must be right too | 144 |
| makes every element a plain block (Chromium with a style that does this) | 222 |

The page server exchanges green with red and black with blue in the styles, and the browsers draw that page as well. **A test counts only if both pictures are right.** This also needs no secret: an engine must read the colour from the page. The remaining 144 mostly take their colour from an image file, which the exchange does not touch.

Three more proposals:

- Print the floor of 222 next to the score of set E. Those tests say little about layout.
- Keep one in five of the list out of the builders' folder, by the same hash as for set A. The committed list is complete, so the orchestrator has to split it.
- Never add set E to set A. It has only 34 different pictures.

## Recording

One run of all candidates takes 48 to 86 seconds in Chromium and 98 to 170 in Firefox, with two pages at a time on a busy machine. For judging, Chromium's two runs are enough. The pictures of the fit tests take 11 MB for each run, but only 34 files (257 KB) differ, 61 (461 KB) with exchanged colours. They depend on the machine's fonts, so make them again and do not commit them.

~~~sh
R=.github/adrs/001-page-engine/research/spikes/pictures/record.py
for run in chromium firefox chromium-swap firefox-swap chromium-block; do python $R shoot tmp/refs/wpt tmp/pics $run; done
python $R judge tmp/refs/wpt tmp/pics      # prints the counts, writes tmp/pics/set-e.txt
~~~

## Not checked

Only six tests were looked at by eye. No third browser was asked. `mismatch` tests are left out. The recorder does not yet drive our engine: that belongs to the phase that paints.
