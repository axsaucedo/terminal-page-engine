# Proposed plan

Status: proposed on 2026-12-24.

Nine phases. Each ends in something that works, on main, with the score printed. The run may use two workers at once, so while one builds a phase the other writes the held checks of the next. There are no pull requests: the orchestrator merges each branch after running the checks on the merged result.

## Each phase

1. **Held checks first.** A worker who does not build writes them from the intents and the ADRs into `holdout/`, and lists every question the documents leave open.
2. **The orchestrator answers the questions in the ADR.** Then the builder starts.
3. **The builder** adds the open checks, sees them fail, and builds in small commits, one rule each. `suite/passed/` grows with every commit that gains something.
4. **The gate.** The orchestrator merges, runs `make test` and the held checks, updates `STATUS.md` with the score and the time the phase took, pushes and removes the worktree. Builders hear only counts from the held side.

A phase that does not reach its gate gets one more round with the failures. After that what is missing moves to phase 9.

## The phases

| | What works at the end | Gate |
|---|---|---|
| 1. Harness | `make setup`, `test`, `score`, `compare`; the runners for all sets and the real pages; the sandbox and both cheats | Chromium as the engine gets its known counts through every runner; both cheats are caught; a program that answers nothing gets 0 and breaks nothing |
| 2. Parsing | `page-engine serve` answers tokens, trees and addresses; files, addresses, encodings and errors as in ADR-002; `text` prints the words of the tree | 95% of tokenizer, trees and addresses; the network and encoding checks |
| 3. Style | selectors, cascade, inheritance, values, `calc`, `var()`, `@media`, `@import` | computed styles of 20 properties equal Chromium's for 98% of the elements on the open real pages |
| 4. Blocks | block layout, margins, sizes and sizing keywords, absolute and relative boxes, all directions, `boxes` | above the floor of 362; the box and sizing folders rise |
| 5. Text | Core Text, lines, floats, inline-block, lists, pictures as boxes, generated content; the full `text` command | `text` equals `innerText` on 20 of 24 pages; the three reports of ours pass; the first real page passes |
| 6. Flexbox, with shared alignment | flexbox pages; the cost check for nesting | 85% of the open flexbox subtests |
| 7. Paint and pane | pictures of pages, the viewer with its keys, search, links, back and the neon status line | the pseudo-terminal check; the look check; the first count for pictures |
| 8. Grid and tables | grid with intrinsic tracks, subgrid last; tables | 70% of the open grid subtests without grid-lanes, 70% of tables |
| 9. Close | the longest lists of failures on real pages and in the layout set | version 1 as ADR-003 defines it |

Phases 6 and 7 touch different files and run side by side, as do the two halves of 8. Their held checks are written before both start.

The score should rise at every gate from phase 2 on. My guesses, which are not gates: 362 after phase 2, 1,500 after 4, 2,500 after 5, 4,000 after 6, 6,500 after 8.

## When to change course

- **Phase 4 shows that the layout interface lacks something.** Stop, change ADR-001 first, then the code. Flexbox and grid rest on it.
- **The held gap passes its limit.** The next brief goes to real pages and not to the set.
- **A phase gains less than 100 subtests in a day.** Move on to the next one.
- **The score stands at 60% or more on 1 January.** All work goes to what version 1 still lacks. The run stops on 3 January at 17:57, 240 hours after its first commit, whatever state it is in.

## First files

```
src/main.rs    commands and errors        src/layout/   block, inline, flex, grid, table, position
src/parse/     tokenizer, tree, address   src/paint.rs  boxes to pixels
src/style/     css, selectors, cascade    src/pane.rs   viewer, keys, status line
src/mac.rs     every call into macOS      suite/        runners, lists, reference scripts
```
