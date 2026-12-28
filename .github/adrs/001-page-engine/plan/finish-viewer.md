# Brief: the viewer in the terminal

You build `page-engine PAGE` in a terminal: the page as a picture, with Vim's keys and links.

**First, a pause.** The owner needs the Mac for a trial. Until you get a message that says GO, about 17:30 UTC: no build, no test, no browser. Read, and write the code and the checks. Commit what you write, and say in the body that it is not built yet. If you have nothing left to write before GO, end your turn: the message wakes you.

- Worktree: .github/worktrees/viewer, branch `viewer`. Work only there. Another worker mends what is painted, in src/paint and src/layout, so stay out of those. If you need something from them, add the smallest function and say so.

Read tmp/briefs/common.md first, then .github/copilot-instructions.md in your worktree. Both bind you. Two things are newer than common.md: put `ph heavy` before every build and every check that takes more than some seconds, because the Mac is overloaded (load above 100), and you may use `ph` for a pane of your own as `ph skill` says. No download, no install, no push, no merge. Do not start other agents. Never open anything under a folder named holdout, here or in the main checkout.

**What the owner wants, in their list:** it opens an HTML file from this Mac and shows it in the terminal; headings, text, lists, tables, links and pictures look right compared with stored pictures; one scrolls with Vim's keys and a link opens the next page; no JavaScript, no forms, nothing from the web; somebody new gets it running from the front page alone.

**Commit each small step** on your branch, with a subject, a body that says why and how it was checked, and the last line `Run: 2026-12-24-page-engine`.

**How you end:** your last message begins with Done, Stuck or Question, and your last command is `ph done "COMMIT and what shows it"`, or `ph needs "QUESTION"` if you are stuck. Say apart what you ran, what you only read, and what nobody ran. If a step fails three times, write it down and go on. After 90 minutes stop adding, commit what holds, and report.

## Read

- ADR-002, the part "The pane": it is the design, and all of it counts.
- .github/adrs/001-page-engine/research/spikes/pane.md: what ph takes and what it refuses, measured. Its scripts are beside it.
- src/term.rs and screen.rs, read only. They are the owner's own code. Copy term.rs instead of writing it again, and name its origin (ph view, by the same owner) in the first line. Leave out what we do not need. screen.rs shows how strips are sent and cleaned up.
- src/paint/mod.rs: `Scene::paint(area, scale)` paints any part of the page. `paint` in src/serve.rs shows the way from a file to a Scene. `Scene::span` in src/paint/words.rs gives the place of a range of letters, for search.

## Rules that are easy to break here

- **No crates.** `libc` and `base64` are crates: declare the few system calls by hand in src/mac.rs, the only file with `unsafe`, and write base64 in a few lines.
- Eight rows to a strip. A picture goes out once, as a file. ph says OK for a file that does not exist, so write it first. Remove files 2 seconds after their picture is deleted, and the folder at the end.
- For ph each picture comes with its words, so that `ph read` works.
- Nothing from the web for a page on this Mac, as ADR-002 says.
- After `q`, control-C, SIGTERM, SIGHUP and a panic the terminal is as before, and no file is left.
- What a page puts into the title or the status line must not drive the terminal.

## The order, with the check before the code

Write `suite/pane.py` first: it plays the terminal through a pseudo-terminal, answers its questions, decodes the picture files, puts the screen together from the placeholder characters, and compares it with the same part of the page from `serve` and its `paint`. It shall fail before each step and pass after.

1. Open, first screen, `q`, and leaving in every way listed above.
2. `j` `k` arrows, space `b`, `g` `G`, control-D control-U by half a screen, the wheel of the mouse, and a change of size that keeps the first visible element in place.
3. Links: `f` with letters, and a click. `#part` inside a page, the next local page, a missing file, `mailto:`, a web address. `H` and Backspace go back to the page and to its place.
4. The status line.
5. Search: `/` `n` `N`.
6. The movement in 200 ms, last. If it costs too much time, leave it out and say so.
7. Without pictures: the text view with the same keys.

**Then the real thing:** open a page in a hidden pane of ph of your own (`ph new --hidden`), press keys with `ph send`, and read it with `ph read`. Close the pane at the end. Report what ph did that you did not expect.

Pages to try: docs/walkthrough/pages and .github/adrs/001-page-engine/research/spikes/real-pages/reports. A long one: tmp/data/pages/rustdoc-vec/index.html, read only. Its painting is slow, and the other worker sees to that.

Update `--help`, and put suite/pane.py into `make test` in suite/score.py. Build with `ph heavy make -C .github/worktrees/viewer build`.
