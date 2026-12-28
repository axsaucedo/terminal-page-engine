# Brief: the red layout checks

You mend what page-engine lays out differently from Chromium, as far as the night allows.

- Worktree: .github/worktrees/words, branch `words`, made from `finish`. Work only there. Another worker changes src/paint, so stay in src/layout, src/text and src/style.

Read tmp/briefs/common.md first, then .github/copilot-instructions.md in your worktree. Both bind you, and what follows is newer. No download, no install, no push, no merge. Do not start other agents. Never open anything under a folder named holdout, here or in the main checkout. Do not touch `ph kill-server`.

**One run at a time over all sessions of this project.** Every build, every check and everything with a browser runs as `tmp/turn.sh COMMAND`. It waits for its turn and works offline. Keep each run short and never hold the turn while you think. Run the narrowest set: every script takes `--only`, and most take `--cases` and `--first`.

**Commit each mended cause at once** on your branch: a subject, a body that says why and how it was checked, and the last line `Run: 2026-12-24-page-engine`.

## What is red

Red in the last full run, out of all checks of each script: suite/text.py 24 of 83, suite/floats.py 13 of 245, suite/blocks.py 11 of 667, suite/flexbox.py 16 of 373, suite/tables.py 24 of 356, suite/grid.py 71 of 395, and 23 public layout checks that passed once. Lines 230 to 1380 of tmp/v/final.txt name each with the first differences. Read parts of it, not all.

`tmp/probe.py FILE` takes a file with one snippet of HTML per line and prints every box and word that differs from Chromium. It runs the program of the worktree `finish`, so copy it into your own tmp and change its path.

## The order

1. You take suite/text.py, suite/floats.py and suite/blocks.py, in this order, and nothing else: another worker, `pe-layout`, has grid.py, tables.py and flexbox.py on the branch `layout`, and changes src/layout/grid.rs, table.rs and flex.rs. Look for causes that several checks share, most checks first. In text.py the words `x=y;日本語` are 1.2 pixels too wide in a slanting or changed font, in nine cases, and the words of nested quotes are kerned across elements in Chromium.
2. For each cause: make the smallest page that shows it, compare with Chromium, mend it, run that script, then `make score SETS=layout` in your worktree. The public count is 7,810 of 8,435 and must never fall.
3. If a cause takes more than 25 minutes, or Chromium contradicts itself or the public tests, write one line about it into .github/adrs/001-page-engine/learnings/finish-learnings.md and go to the next.

Do not change a check to make it pass. If one is wrong, say so with the proof. Known and settled: an empty `<canvas>` keeps its size (DECISIONS.md), so "other boxes from outside" stays red.

## How you end

Stop at 04:15 UTC at the latest. Your last message begins with Done, Stuck or Question. It holds, for each script, how many are red before and after, from one last full run of each, and for the red ones that stay the causes in plain words. Your last command is `ph done "COMMIT and the counts"`.
