# Spike 5: real pages

**Question.** How far apart are Chromium and Firefox on real documentation pages, and what goal on such pages is fair and can be checked by a machine?

**Answer.** Two real browsers do not come near the present goal. On 24 public pages and 3 reports of our own, **78% of the boxes outside text are more than 2 pixels apart** (21,640 of 27,742), and only 2 pages, both our own reports, have no such box. But nearly all of that is one small error pushing everything below it down. Counted box by box against its neighbours, **5.0% differ** (1,390), and three quarters of those come from `line-height: normal`. With one line height forced on both browsers 1.2% differ. The two browsers break text into the same number of lines in 12,945 of 12,957 blocks.

Chromium against itself has no difference at all, in boxes and in text, on all 27 pages. So Chromium alone is the reference, and it is exact enough.

## Proposed goal

It replaces "20 saved documentation pages with no box more than 2 pixels off outside text".

> Compared with Chromium 159, scripts off, offline, window 1000 by 800:
> 1. On at least **20 of the 24** saved pages, at least **95% of the boxes outside text are within 2 pixels** in x, y, width and height, each measured against its neighbours. A box that one side does not have counts as wrong.
> 2. On the same pages at least **98% of the text blocks have the same number of lines**.
> 3. The three reports in `real-pages/reports` pass with 100% on both counts.

Why this is fair: Firefox reaches point 1 on 16 of 24 pages as it is, and on 22 of 24 once the line heights are the same. We know Chromium's line height rule exactly ([text.md](text.md)), so we are owed no allowance for it. Firefox passes point 2 on all 24 pages; its lowest are pep8 and docusaurus with 98.8%, 3 and 2 blocks off. An engine that puts every box at 0 with no size gets 0.8% of the boxes right and passes no page. The page-wide count should still be printed, but not judged.

Report the share for each page, so that the number can rise a little at each phase before a page passes.

## How boxes are taken and matched

- `getBoundingClientRect` for every element, with the scroll position added. `page.evaluate` works with JavaScript off in Chromium **and in Firefox**. `page.add_style_tag` does not: it waits for an event that never comes. A style element added through `evaluate` works.
- Elements are matched by their place in the document. The tags were the same in the same order on all 27 pages in both browsers.
- **Outside text** means: drawn, not `display: inline` (pictures and form controls do count), not `contents`, and not inside an `svg`. That gives 27,742 boxes. The 37,791 inline boxes are left out.
- **Against its neighbours** means: x and y are right if the distance to the nearest edge of the parent or of the box before it is right, or the distance to the parent's start. The width is the width. The height is right if the whole height is right or the space left below the last child is. So one paragraph that is a line too tall is one error and not one for each box below and around it.
- Does it still see errors? `check_compare.py` moved or resized 600 boxes on four pages by 6 pixels. All 600 were named, with 1 to 3 boxes flagged for each.

## The numbers, Chromium against Firefox

| Page | Boxes | Page numbers over 2 px | Over 1 px, by neighbours | Over 2 px | Over 5 px | Share over 2 px | Page height |
|---|---|---|---|---|---|---|---|
| bash-params | 141 | 137 | 102 | 43 | 15 | 30.5% | +7.5% |
| css21-box | 583 | 577 | 64 | 22 | 3 | 3.8% | -2.8% |
| curl-manpage | 3158 | 3148 | 2483 | 890 | 84 | 28.2% | +3.8% |
| docker-file | 5057 | 4782 | 30 | 1 | 0 | 0.0% | +0.1% |
| docusaurus | 388 | 106 | 6 | 4 | 4 | 1.0% | +0.6% |
| effective-go | 691 | 562 | 31 | 5 | 3 | 0.7% | -0.2% |
| ghpages-nlohmann | 1894 | 57 | 35 | 32 | 0 | 1.7% | 0.0% |
| git-rebase | 1110 | 1059 | 82 | 31 | 3 | 2.8% | +1.1% |
| k8s-pods | 331 | 235 | 7 | 1 | 1 | 0.3% | +0.2% |
| kernel-style | 547 | 376 | 29 | 2 | 0 | 0.4% | +0.4% |
| lua-manual | 2536 | 2524 | 463 | 99 | 6 | 3.9% | +1.4% |
| man7-open | 71 | 61 | 18 | 15 | 11 | 21.1% | +4.8% |
| mdn-flexbox | 371 | 307 | 21 | 2 | 0 | 0.5% | -0.3% |
| nginx-guide | 132 | 85 | 28 | 16 | 4 | 12.1% | -1.1% |
| openbsd-ls | 200 | 189 | 45 | 15 | 5 | 7.5% | -4.0% |
| pep8 | 696 | 550 | 6 | 4 | 3 | 0.6% | +0.3% |
| postgres-select | 427 | 361 | 106 | 23 | 1 | 5.4% | -0.8% |
| python-json | 510 | 460 | 24 | 13 | 3 | 2.5% | +0.6% |
| redis-set | 1992 | 201 | 15 | 15 | 11 | 0.8% | 0.0% |
| rfc8259 | 33 | 33 | 16 | 16 | 16 | 48.5% | +12.9% |
| rust-book | 176 | 158 | 17 | 0 | 0 | 0.0% | +0.4% |
| rustdoc-vec | 5706 | 4886 | 3 | 3 | 3 | 0.1% | 0.0% |
| sqlite-select | 298 | 296 | 176 | 122 | 63 | 40.9% | +5.6% |
| wikipedia-box | 583 | 451 | 32 | 9 | 1 | 1.5% | +0.8% |
| report-plain | 41 | 39 | 27 | 7 | 2 | 17.1% | -7.7% |
| report-review | 34 | 0 | 0 | 0 | 0 | 0.0% | 0.0% |
| report-tests | 36 | 0 | 0 | 0 | 0 | 0.0% | 0.0% |

Of the 1,390, heights are off in most, then widths; x and y hardly ever. The rest after line heights are form controls (buttons, inputs and selects are the browser's own drawing), and things sized by the width of text in another font. The different `monospace` font does not explain it: with Courier forced in Firefox the count goes up to 1,908, probably because at 16 pixels Firefox gives Courier lines of 17 where Chromium has 18.

## The pages

24 addresses, fetched with `curl` and a generic user agent: [pages.txt](real-pages/pages.txt). Date, SHA-256 of the HTML as served and size: [saved.tsv](real-pages/saved.tsv). None is empty without scripts, so none is dropped. The pages themselves are only in `tmp/pages` of this worktree and go away with it. **They cannot be fetched again byte for byte**, since sites change. Copy the folder (28 MB) to a place that stays before the worktree is removed.

- Two files are missing: one style sheet of bash-params (gnu.org timed out three times, also when asked alone) and one picture in docusaurus. Both browsers miss the same ones.
- 9 of 24 load web fonts. Core Text opens the saved WOFF2, WOFF and TTF files from memory as they are (one file of each tried), so we need no font decoder. Whether variable web fonts come out as wide as in Chromium was not checked.
- 2 of 24 are in quirks mode, 7 use old layout attributes such as `align` or `cellpadding`, 16 use `style` attributes.

## Plain text

`innerText` is a fair expected answer for the plain text command, from Chromium only. Both browsers give exactly the same text on 23 of 27 pages. On the other four, Chromium includes the choices of a `select` and the words inside an `svg` one a line; Firefox leaves the choices out and runs the words of an `svg` together. One line in openbsd-ls also differs by a space. **Leave out the text of `select` and `svg`** on both sides, and compare line by line with runs of spaces made one. A small test page gave the same answer in both: it leaves out what is not displayed or not visible and what is in a closed `details`, keeps text with `opacity: 0`, applies `text-transform`, puts a tab between table cells, follows the source and not the flex `order`, and gives no bullets, list numbers or `alt` texts. If our command prints any of those, the check has to remove them.

## CSS by number of pages

Of 24. A rule counts if it matches something on the page at this window size.

| Pages | What |
|---|---|
| 20 to 24 | `font-*`, `color`, `margin`, `padding`, `border`, `width`, `max-width`, `line-height`, `text-align`, `text-decoration`, `background-color`, `display: block`, `inline`, `list-item` and `none`; units `em`, `px`, `%` |
| 15 to 19 | `position: relative` and `absolute`, `box-sizing: border-box`, `white-space`, `vertical-align`, `height`, `min-width`, `overflow`, `overflow-wrap`, `float`, `display: flex`, `justify-content`, `list-style`, `::before` and `::after` with `content`, `@media`, custom properties with `var()`, `rem`, `>` |
| 10 to 14 | `position: fixed` and `sticky`, `inline-block`, tables, `border-collapse`, `clear`, `align-items`, `flex`, `gap`, `flex-wrap`, `min-height`, `max-height`, `visibility`, `text-transform`, `transform`, `calc()`, `vh`, `@font-face`, `:not()`, `:root`, `:first-child`, `:last-child`, `+`, attribute selectors |
| 5 to 9 | `display: grid` with `grid-template-columns`, `minmax()` and `fr`, `inline-flex`, `min()`, `text-indent`, `letter-spacing`, `text-overflow`, `padding-inline` and other logical properties, `order`, `vw`, `ch`, `tab-size`, `~`, `:is()`, `@supports`, counters |
| under 5 | `:where()`, `:has()`, `clamp()`, `max()`, nested rules, `@layer`, `@property`, `color-mix()`, `oklch()`, `writing-mode`, columns |

Elements: `pre` is on 23 pages, `img` 18, tables 11, `button` 11, `svg` 9, `input` 9, `details` 6.

**So the order real pages ask for is:** blocks, inline text and lists; then positioning, floats, `overflow` and generated content; then flexbox; then tables; then grid. Set A is mostly grid and flexbox, so its order is different. The full list comes from `features.py`. Its long tail of properties at 3 pages is `all: unset` written out, not real use.

## Run it again

```sh
cd .github/adrs/001-page-engine/research/spikes/real-pages
PYTHON fetch.py ROOT/tmp/pages > saved.tsv               # about 10 minutes here, the network was slow
PYTHON capture.py ROOT/tmp/pages ROOT/tmp/cap            # about 2 minutes, one page at a time
PYTHON compare.py ROOT/tmp/cap                           # or with two names: chromium chromium-again
PYTHON check_compare.py ROOT/tmp/cap rust-book python-json
PYTHON features.py ROOT/tmp/cap
```

## What nobody checked

- Other window sizes, dark mode, print, and zoom.
- The run with one line height for both was a changed copy of `capture.py` that adds `* { line-height: 20px !important }`. It is not kept.
- Boxes that are drawn but `visibility: hidden` are counted like the others (690 elements in all).
- The split of the first cause is measured. The causes of the remaining 342 were read from the lists of tags, not traced one by one.
