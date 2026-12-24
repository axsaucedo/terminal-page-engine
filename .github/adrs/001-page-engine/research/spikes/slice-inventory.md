# Spike 3: what the layout tests ask for

Run on 2026-12-24 with [inventory.py](reference-scripts/inventory.py) on the pages and verdicts of [spike 1](reference.md). Tables count the 698 open files and their 8,435 subtests. Lines marked "all" include the held files, as totals only.

## Answer

**70% cannot be reached without sideways text.** 70% of 10,260 is 7,182.

| All 10,260 subtests | |
|---|---|
| Sit in right-to-left or sideways boxes | 4,690 |
| of these: sideways / right-to-left / both | 3,936 / 2,178 / 1,424 |
| Sit in neither | 5,570 (54%) |
| **Chromium with both switched off** | **6,601 (64%)** |
| Chromium with only sideways switched off | 7,165 (69.8%) |
| Chromium with only right-to-left switched off | 8,740 (85%) |

"Sit in" means that the element, something inside it, its parent or something above it has that direction. The last three rows are measured: a style forces the direction, and the result is judged as usual. They are higher than 5,570 because some answers are the same either way. They are the ceiling for an engine as good as Chromium in everything else, so a young engine lands well below. 433 of the 884 files have such subtests, not 407.

**Recommendation: keep the 70% goal and bring sideways text forward.** Write block, flex and grid layout in terms of inline and block direction from the first day, so that sideways is a mapping at the edges and not a second engine. Right-to-left can follow later, as it costs at most 988 subtests on top. The alternative is a goal of about 50% without either.

## Order of the build

Each step adds up to three groups, those that complete the most open subtests per group. A subtest counts when every group its **page** uses is there. That is strict: one odd case in a page holds back the rest of it. Only right-to-left and sideways are counted per subtest. So the numbers order the work and do not predict the score. No step says how hard a group is.

| Free order | open | all |
|---|---|---|
| blocks, inlines, text, units | 18 | 19 |
| + grid | 392 | 458 |
| + alignment, right-to-left, sideways | 1,477 | 1,659 |
| + absolute, inline-block | 2,616 | 3,038 |
| + baseline, flex, float | 4,863 | 6,028 |
| + content sizes (`min-content` and others) | 5,604 | 6,999 |
| + stretch sizes | 6,079 | 7,494 |
| + replaced (`img`, `canvas`, `svg`) | 6,528 | 8,060 |
| + grid-lanes | 6,898 | 8,437 |
| + aspect-ratio, box-sizing, table | 7,605 | 9,254 |
| + calc, line-clamp, containment, list-item, subgrid | 8,197 | 9,956 |
| + columns, form controls, scrolling, zoom, sticky | 8,435 | 10,260 |

With right-to-left and sideways last, the same count stops at 4,608 open and 5,570 of all before they come in.

What this says for the plan:

- **Blocks alone complete almost nothing by this count**, but the block trick of spike 2 passes 3,567. Blocks, absolute position, sizing keywords and alignment in block boxes are the best first step: css-align and css-sizing are two thirds of it.
- **Alignment touches the most subtests**, 4,870 open ones in 407 files, across blocks, flex, grid and absolute boxes. Build it once and share it.
- **Leave grid-lanes out.** It has 449 open subtests, and both browsers fail 422 of them.
- Not worth it early: columns 122, line-clamp 122, subgrid 104, form controls 101, scrolling 54, zoom 21, sticky 2.

| Group | files | subtests | | Group | files | subtests |
|---|---|---|---|---|---|---|
| alignment | 407 | 4,870 | | table | 57 | 617 |
| grid | 343 | 3,542 | | grid-lanes | 25 | 449 |
| inline-block | 153 | 2,609 | | aspect-ratio | 26 | 436 |
| flex | 164 | 2,241 | | box-sizing | 33 | 366 |
| absolute | 176 | 2,127 | | calc, min, max | 13 | 203 |
| content sizes | 127 | 1,618 | | containment | 7 | 161 |
| baseline | 135 | 1,585 | | list-item | 12 | 139 |
| float | 96 | 1,473 | | subgrid | 14 | 104 |
| replaced | 53 | 829 | | form controls | 12 | 101 |

## Properties, values and units

A subtest counts for a property when its file uses it. The most used:

| Property | files | subtests | | Property | files | subtests |
|---|---|---|---|---|---|---|
| display | 639 | 7,996 | | min-width | 92 | 1,905 |
| width | 592 | 7,805 | | min-height | 99 | 1,629 |
| height | 530 | 7,037 | | float | 96 | 1,473 |
| border | 302 | 5,262 | | max-height | 69 | 1,430 |
| position | 448 | 4,801 | | align-self | 149 | 1,388 |
| margin | 228 | 3,877 | | justify-self | 140 | 1,287 |
| writing-mode | 308 | 3,797 | | align-items | 125 | 1,286 |
| padding | 186 | 3,154 | | align-content | 56 | 1,086 |
| direction | 189 | 2,864 | | clear | 52 | 1,018 |
| font | 220 | 2,512 | | flex | 56 | 1,000 |
| grid-row (grid-column is alike) | 239 | 2,017 | | justify-content | 73 | 994 |
| grid-template-columns | 212 | 1,943 | | flex-direction | 66 | 944 |
| grid-template-rows | 195 | 1,911 | | flex-wrap | 30 | 880 |

- **Values:** `position: relative` 4,786; `vertical-rl` 2,661 and `vertical-lr` 2,433; `direction: rtl` 2,864; `float: left` 1,435; `width: min-content` 852, `fit-content` 828, `max-content` 808; `align-items: baseline` 733; `stretch` as a size about 580, in files that also use the `-webkit-fill-available` and `-moz-available` spellings.
- **Units:** px 8,423, % 1,727, em 750, fr 249, rem 34, deg 24, ch 15, vh 1.
- **Selectors and rules:** `:nth-child` 1,374, `::before` 1,299, `:first-line` 183, `@import` 80. No `@media` was found.
- **Display types**, by subtest, as computed: block 8,435, grid 2,611, inline-block 2,460, flex 1,973, inline 978, inline-grid 741, table and its parts about 550, inline-flex 165, flow-root 69, none 62, list-item 45, contents 1.
- **Mode:** 690 files are in standards mode and 8 (135 subtests) in quirks mode.
- **Tags that need care:** `canvas` 544, `table` 539, `img` 343, `svg` 139, `video` 108, `iframe` 104, `button` 71.

## Fonts and outside files

By subtest, text in or around the checked box uses Ahem 1,831 times, the default serif font (Times) 468, monospace 25, Arial 2. **Real fonts matter in fewer than 6% of subtests.** 244 of the 698 files link `/fonts/ahem.css`.

The outside files are few: `fonts/ahem.css` and `Ahem.ttf`, `css/support/grid.css` (2,499 subtests), `css/support/alignment.css` (859), `width-keyword-classes.css` (347), `height-keyword-classes.css` (72), one flexbox sheet, two table sheets, and small pictures of one colour. The whole set copies 8 style sheets, 11 PNG files and one font. Some `svg` pictures are written into the address itself.

## Both browsers fail

525 subtests in all, 482 of them in the open files. 422 of the 482 are in grid-lanes, a new feature. We did not look into why each one fails. Numbers are the place of the subtest in its page. They go on the disputed list.

- `css/css-align/abspos/justify-self-static-position-htb-rtl-htb.html` 2 of 14: 6, 13
- `css/css-align/abspos/safe-align-self-vrl.html` 12 of 24: 1, 2, 3, 4, 5, 6, 13, 14, 15, 16, 17, 18
- `css/css-align/abspos/safe-justify-self-htb.html` 12 of 24: 1, 2, 3, 4, 5, 6, 13, 14, 15, 16, 17, 18
- `css/css-align/abspos/safe-justify-self-vlr.html` 12 of 24: 1, 2, 3, 4, 5, 6, 13, 14, 15, 16, 17, 18
- `css/css-align/abspos/safe-justify-self-vrl.html` 12 of 24: 1, 2, 3, 4, 5, 6, 13, 14, 15, 16, 17, 18
- `css/css-flexbox/flex-container-max-content-002.tentative.html` 2 of 24: 5, 6
- `css/css-flexbox/flex-container-min-content-002.tentative.html` 2 of 24: 5, 6
- `css/css-grid/grid-lanes/items/column-item-percentage-sizes-001.html` 42 of 49: 1, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 17, 18, 19, 20, 21, 22, 24, 25, 26, 27, 28, 29, 31, 32, 33, 34, 35, 36, 38, 39, 40, 41, 42, 43, 45, 46, 47, 48, 49
- `css/css-grid/grid-lanes/items/column-item-percentage-sizes-002.html` 42 of 49: 1, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 17, 18, 19, 20, 21, 22, 24, 25, 26, 27, 28, 29, 31, 32, 33, 34, 35, 36, 38, 39, 40, 41, 42, 43, 45, 46, 47, 48, 49
- `css/css-grid/grid-lanes/items/column-item-percentage-sizes-003.html` 42 of 49: 1, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 17, 18, 19, 20, 21, 22, 24, 25, 26, 27, 28, 29, 31, 32, 33, 34, 35, 36, 38, 39, 40, 41, 42, 43, 45, 46, 47, 48, 49
- `css/css-grid/grid-lanes/items/column-minimum-contribution-baseline-shim-vertical-lr.html` all 6
- `css/css-grid/grid-lanes/items/column-minimum-size-grid-items-002.html` all 45
- `css/css-grid/grid-lanes/items/column-minimum-size-grid-items-003.html` all 45
- `css/css-grid/grid-lanes/items/row-minimum-contribution-baseline-shim.html` all 6
- `css/css-grid/grid-lanes/items/row-minimum-size-grid-items-002.html` all 60
- `css/css-grid/grid-lanes/items/row-minimum-size-grid-items-003.html` all 60
- `css/css-grid/grid-lanes/tentative/intrinsic-sizing/grid-lanes-baseline-alignment-affects-intrinsic-size-006.html` all 1
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/column-auto-repeat-008.html` all 12
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/column-auto-repeat-009.html` all 3
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/column-auto-repeat-010.html` all 1
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/column-auto-repeat-011.html` all 4
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/column-auto-repeat-012.html` all 4
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/intrinsic-auto-repeat/column-auto-repeat-auto-009.html` all 8
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/intrinsic-auto-repeat/column-auto-repeat-auto-010.html` all 4
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/intrinsic-auto-repeat/row-auto-repeat-auto-009.html` all 8
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/intrinsic-auto-repeat/row-auto-repeat-auto-010.html` all 4
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/row-auto-repeat-007.html` all 12
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/row-auto-repeat-008.html` all 4
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/row-auto-repeat-009.html` all 1
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/row-auto-repeat-010.html` all 4
- `css/css-grid/grid-lanes/track-sizing/auto-repeat/row-auto-repeat-011.html` all 4
- `css/css-grid/grid-model/grid-gutters-and-flex-content-001.html` 2 of 8: 7, 8
- `css/css-sizing/fit-content-length-percentage-table-cell-min-width.html` 4 of 5: 1, 2, 3, 5

## Weak points

- The patterns for groups and values are plain text searches in CSS. They were read over by eye, not checked against a parser. From shared sheets only rules count whose class name the page mentions.
- The full lists of properties, values and tags are longer than shown. The script prints them:

```
PY suite/layout.py run --engine chromium --out OUT --results tmp/chromium.json
PY suite/layout.py run --engine firefox --out OUT --results tmp/firefox.json
PY .github/adrs/001-page-engine/research/spikes/reference-scripts/inventory.py OUT tmp/chromium.json tmp/firefox.json
PY suite/layout.py run --engine chromium --out OUT --css '* { writing-mode: horizontal-tb !important }'
```
