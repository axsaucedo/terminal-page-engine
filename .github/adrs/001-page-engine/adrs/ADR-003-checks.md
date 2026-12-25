# ADR-003: how we know it is right

Status: accepted on 2026-12-24.

**The score** is the number of subtests passed of 10,260, open and held files together. Beside it stand tokenizer, trees, addresses, pictures and real pages, each with its own count and never added up. The floors are printed too: 362 for boxes of size zero, 3,567 for Chromium with every element a block.

**Nothing may be lost.** `suite/passed/` lists every open check that passes. `make test` fails if one of them fails now, and `make score` shows what is new and what is lost since the last commit. A timeout is asked once more, of a fresh process, before it counts.

**Holdouts.**

- One file in five of the layout and picture sets, and five of the 24 real pages picked by hash. The list of held checks that pass is `holdout/passed/`, used only by the orchestrator, who writes the full score to `STATUS.md`.
- Builder worktrees leave out `holdout/` by sparse checkout. Briefs name the prepared folder and never the WPT checkout.
- The held gap is the mean share passed per file, compared folder by folder and weighted by the held files. It may be at most 5 points, about two standard deviations of chance. The raw gap is printed too.
- A separate worker writes checks from the intents before each phase starts.

**The engine cannot read the answers.** The runner takes them out of the page. It starts the engine under `/usr/bin/sandbox-exec`, with reads of the repository denied except the page folder and the program, and no network. A second run renames every page and adds a style that changes sizes, with Chromium live on the same changed pages as the truth. The share of matching boxes is printed beside the score, and a large drop fails the check. Two cheats prove it: one that opens the answers, and one that carries a table.

**Real pages.** Chromium 159 is the only reference, scripts off, 1000 by 800. The goal: on 20 of 24 pages 95% of boxes outside text within 2 pixels against their neighbours and 98% of text blocks with the same number of lines, and 100% on our three reports.

**Pictures** are made by Chromium when the check runs and are not committed. A test passes only if the picture is also right with its colours exchanged.

**Snapped lengths are checked by wrapping.** Three thirds in a row, and a shrink-to-fit box around its own text, at 200 widths against Chromium.

**Cost is checked by counting.** 40 nested flexboxes, 20 nested grids and a mix of both are laid out, and the check fails if the number of layout calls grows faster than the square of the depth.

## The check for each intent

| Intent | Source of truth |
|---|---|
| 1. Open a file or address | Chromium's tree of the same bytes; a server on 127.0.0.1 with a redirect to another folder, one to `file:`, a 404, a slow answer and a gzip body; four encodings |
| 2. Broken HTML | the tokenizer and tree sets |
| 3. Style sheets | Chromium's computed styles on the real pages |
| 4. Blocks and lines | real pages, both counts |
| 5 to 7. Flexbox, grid, tables and positioned boxes | their folders in the layout set, each with its own count |
| 8. Picture in a pane | a pseudo-terminal that decodes what was sent, compared with our painted page; the picture set |
| 9. Plain text | Chromium's `innerText` without `select` and `svg`, line by line with runs of spaces made one, and empty lines left out. That includes the words of buttons and labels, a tab between table cells, and no typed text, closed `details`, list markers or generated content. The exact spaces and empty lines are checked apart and are no condition for a gate |
| 10. Boxes by selector | `boxes PAGE '*'` against Chromium's `getBoundingClientRect` plus scroll on the real pages |
| 11. Keys, search, links, back | real key presses in a pseudo-terminal; our own rule |
| 12. Compare | boxes broken on purpose are all named |
| 13. Score | one check made to fail and one made to pass are both named; our own rule |

**Version 1 is done** at 70% of the layout set (7,182), 95% of tokenizer, trees and addresses, the held gap within its limit, the real page goal, and a passing check for each intent. Pictures have a count and no goal. Real type and whether it is pleasant only the owner can judge.
