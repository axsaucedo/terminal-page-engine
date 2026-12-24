# Plan

Status: approved on 2026-12-24 by the orchestrator, after a separate worker reviewed it and its ten findings were taken in.

Each phase ends in something that works, on main, with the counts printed. The run may use two workers at once. While one builds, the other builds a phase that touches other files or writes the held checks of the next one. There are no pull requests: the orchestrator merges each branch after running the checks on the merged result.

## Each phase

1. **Held checks first.** A worker who does not build writes them from the intents and the ADRs into `holdout/`, and lists every question the documents leave open.
2. **The orchestrator answers the questions in the ADR.** Then the builder starts.
3. **The builder** adds the open checks, sees them fail, and builds in small commits, one rule each. `suite/passed/` grows with every commit that gains something.
4. **The gate.** The orchestrator merges, runs `make test` and the held checks, updates `STATUS.md` with the counts and the time the phase took, pushes and removes the worktree. Builders hear only counts from the held side. Each gate raises at least one of the printed counts and lowers none.

A phase that does not reach its gate gets one more round, with the open failures and the held count. What is missing after that moves to phase 9.

## The phases

| | What it brings | Gate |
|---|---|---|
| 1. Harness | `make setup`, `test`, `score`, `compare`; runners for all sets and the real pages; the sandbox and both cheats | Chromium as the engine gets its known counts through every runner; both cheats are caught; a program that answers nothing gets 0 and breaks nothing |
| 2a. HTML | JSON, `serve`, tokenizer, tree | 95% of tokenizer and trees |
| 2b. Addresses and loading | addresses, network, encodings, the ordinary cases of ADR-002; `text` prints the words of the tree | 95% of addresses; the network, encoding and command checks |
| 3. Style | selectors, cascade, inheritance, values, `calc`, `var()`, `@media`, `@import`, `@supports`, `@font-face` rules, quirks mode, old layout attributes | 20 properties that need no layout, named in the check. Judged are the values that differ from Chromium's with the page's own styles removed: 98% of them equal on the open real pages |
| 4a. Blocks | blocks, margins, sizes, sizing keywords, `aspect-ratio`, directions, `boxes` | the box and sizing folders rise above the floor; `boxes PAGE '*'` agrees with Chromium on element order, on `null` for what is not displayed, and on the boxes of a page of plain blocks |
| 4b. Positioned boxes | absolute, relative, fixed and sticky boxes, static position, alignment in block boxes, `overflow` and scroll sizes, `transform` for boxes; then the trial below | 1,450 open subtests, half of what Chromium gets with every element a block |
| 5a. Text | Core Text, lines, inline-block, baselines, the full `text` command | `text` equals `innerText` on 20 of 24 pages |
| 5b. Flow | floats, lists, generated content, pictures and other replaced boxes, web fonts, the size of an `svg`, closed `details`, form controls as boxes of Chromium's size without function | 2,600 open subtests; 4 real pages |
| 6a. Flexbox | flexbox with shared alignment | 85% of the open flexbox subtests; 40 nested flexboxes |
| 6b. Tables | tables | 70% of the open table subtests. After 6a and 6b: 12 real pages, `report-plain` and `report-tests` |
| 7a. Grid | grid with intrinsic tracks | 75% of the open grid subtests without grid-lanes, 85% of css-align, 80% of css-sizing; 20 nested grids and a mix; 16 real pages and `report-review` |
| 7b. Paint and pane | pictures of pages, the viewer with its keys, search, links, back and the neon status line | the pseudo-terminal check; the look check; the first count for pictures |
| 9. Close | subgrid, and the longest lists of failures on real pages and in the layout set | version 1 as ADR-003 defines it |

2a runs beside 2b, 6a beside 6b, and 7a beside 7b. 4a and 4b follow each other, and so do 5a and 5b. Real pages are counted by the orchestrator, held ones included, and every gate prints the share for each page. From 6a on, `boxes PAGE '*'` is also held against Chromium on the open real pages, by the same neighbour rule as the page goal.

**The trial at the end of 4b.** At most half a day, on a branch that is not merged: a flex row with automatic minimum size, stretch and one sideways child, and a grid with two automatic tracks and one item over both. The children are plain blocks. Six open layout files that use only this are the check. Any input or output that is missing goes into ADR-001 before 5a starts. Blocks alone never force a size on a child or measure it several times, so without the trial a gap would show only after text and floats are built on it.

**Is the goal in reach?** 7,182 of all means about 5,905 of the 8,435 open subtests. The gates of 6a, 6b and 7a add up to about 6,121. Chromium's counts say that 7,369 open subtests are on pages that need nothing beyond these phases.

## When to change course

- **The trial shows that the layout interface lacks something.** Change ADR-001 first, then the code.
- **The held gap passes its limit.** The next brief goes to real pages and not to the set.
- **6a, 6b, 7a or 9 gains less than 100 subtests in a day.** Move on to the next one.
- **1 January.** All work goes to what version 1 still lacks. The run stops on 3 January at 17:57, 240 hours after its first commit, whatever state it is in.

## First files

```
src/main.rs    commands and errors        src/layout/   block, inline, flex, grid, table, position
src/parse/     tokenizer, tree, address   src/paint.rs  boxes to pixels
src/style/     css, selectors, cascade    src/pane.rs   viewer, keys, status line
src/mac.rs     every call into macOS      suite/        runners, lists, reference scripts
```
