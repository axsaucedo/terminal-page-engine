# Brief: the painter's faults

You mend what page-engine paints, until our eight pages look right.

- Worktree: .github/worktrees/paint, branch `paint`. Work only there. Another worker builds the viewer in src/pane.rs, src/main.rs and src/mac.rs, so keep changes there small.

Read tmp/briefs/common.md first, then .github/copilot-instructions.md in your worktree. Both bind you. Two things are newer than common.md: put `ph heavy` before every build and every check that takes more than some seconds, because the Mac is overloaded (load above 100), and you may use `ph` for a pane of your own as `ph skill` says. No download, no install, no push, no merge. Do not start other agents. Never open anything under a folder named holdout, here or in the main checkout.

**What the owner wants, in their list:** it opens an HTML file from this Mac and shows it in the terminal; headings, text, lists, tables, links and pictures look right compared with stored pictures; one scrolls with Vim's keys and a link opens the next page; no JavaScript, no forms, nothing from the web; somebody new gets it running from the front page alone.

**Commit each small step** on your branch, with a subject, a body that says why and how it was checked, and the last line `Run: 2026-12-24-page-engine`.

**How you end:** your last message begins with Done, Stuck or Question, and your last command is `ph done "COMMIT and what shows it"`, or `ph needs "QUESTION"` if you are stuck. Say apart what you ran, what you only read, and what nobody ran. If a step fails three times, write it down and go on. After 90 minutes stop adding, commit what holds, and report.

## Read

.github/adrs/001-page-engine/research/spikes/painting.md says what is known, with files and lines. The check is `suite/looks.py`. Its rule is fixed: do not change it, its pages or its pictures. If you think it is wrong, say so in your report.

## The order

1. All eight pages pass `suite/looks.py`.
2. A select box shows only the option that is chosen. Seen on tmp/data/pages/openbsd-ls in the main checkout and on docs/walkthrough/pages/form.html.
3. Painting a strip costs what the strip shows and not what the page holds. Today one view of rustdoc-vec (159,000 pixels high, tmp/data/pages in the main checkout) takes more than a second, also the second time. The goal is under 50 ms for a strip of 8 rows at 2 pixels per point, on a calm Mac. Measure processor time, since the Mac is busy.
4. The sizes that were written from memory are measured in live Chromium, through suite/reference.py: bullets, dashes and dots, the dark sides of borders, underlines, made-up italic and bold. The page lists the lines.
5. A huge blur of a shadow asks for memory without a limit. Limit it. A text shadow in a turned box is turned twice.
6. "Collapse" runs down rustdoc-vec as single letters. Compare with Chromium, scripts off, and mend it if Chromium differs.

SVG stays out. After each step the open layout tests are still 7,810 of 8,435: `ph heavy make -C .github/worktrees/paint score SETS=layout`. Build with `ph heavy make -C .github/worktrees/paint build`. What surprised you goes into .github/adrs/001-page-engine/learnings/finish-learnings.md.
