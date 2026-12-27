# Brief: the stored pictures

You write the check that says whether a page looks right. You do not build or mend the engine.

**First, a pause.** The owner needs the Mac for a trial. Until you get a message that says GO, about 17:30 UTC: no build, no test, no browser. Read, and write the code and the checks. Commit what you write, and say in the body that it is not built yet. If you have nothing left to write before GO, end your turn: the message wakes you.

- Worktree: .github/worktrees/looks, branch `looks`. Work only there.

Read tmp/briefs/common.md first, then .github/copilot-instructions.md in your worktree. Both bind you. Two things are newer than common.md: put `ph heavy` before every build and every check that takes more than some seconds, because the Mac is overloaded (load above 100), and you may use `ph` for a pane of your own as `ph skill` says. No download, no install, no push, no merge. Do not start other agents. Never open anything under a folder named holdout, here or in the main checkout.

**What the owner wants, in their list:** it opens an HTML file from this Mac and shows it in the terminal; headings, text, lists, tables, links and pictures look right compared with stored pictures; one scrolls with Vim's keys and a link opens the next page; no JavaScript, no forms, nothing from the web; somebody new gets it running from the front page alone.

**Commit each small step** on your branch, with a subject, a body that says why and how it was checked, and the last line `Run: 2026-12-24-page-engine`.

**How you end:** your last message begins with Done, Stuck or Question, and your last command is `ph done "COMMIT and what shows it"`, or `ph needs "QUESTION"` if you are stuck. Say apart what you ran, what you only read, and what nobody ran. If a step fails three times, write it down and go on. After 90 minutes stop adding, commit what holds, and report.

## What to make

1. **Eight local pages** in `suite/looks/`, small and written by us, together covering headings, paragraphs, bold, italic, code, nested and numbered lists, tables with collapsed and separate borders, links, backgrounds, borders with round corners, floats, a flex row, a grid, and PNG and JPEG pictures as `img` and as background. Start from docs/walkthrough/pages (article, table, cards) and the three reports in .github/adrs/001-page-engine/research/spikes/real-pages/reports. No SVG, no scripts, nothing from the web. Two of the pages link to each other, for the viewer. Make the picture files yourself with Pillow, and keep them small.
2. **Their pictures from Chromium**, through suite/reference.py, 900 CSS pixels wide, at 2 pixels per point, the whole page, as PNG beside the pages. Record the version and how to make them again.
3. **`suite/looks.py`**: asks our program for the same picture and compares. It needs only the venv's Python and the stored files, no browser. Ask through `page-engine serve ROOT` with `{"kind": "paint", "page": ..., "width": ..., "height": ..., "scale": 2, "file": ...}`; see `paint` in src/serve.rs. With a wrong page it writes ours, theirs and the difference side by side into tmp/looks. It takes `--engine` like the other scripts, prints through suite/look.py, exits 1 if a page is wrong, and is part of `make test` in suite/score.py.

## The rule for "looks right"

Letters are drawn a little differently by every program, so equal pixels are too much to ask. **Set the rule from Chromium alone, before you look at what our engine paints,** and commit it before you run our engine:

- Chromium's picture taken again passes.
- These changed copies of the pages, painted by Chromium, each fail: one table line missing, one word changed, one link without its underline, one bullet missing, one colour changed a little (such as #0969d9 to #2b7fe0), a picture moved by 3 points, a heading 2 points smaller, a picture left out.
- Write down what Firefox gets by the rule. It is a different program with the same fonts, so it shows how strict the rule is.

Keep the rule simple enough to say in two sentences at the top of the script. The changed copies stay as a check of the check, `looks.py --prove`, which uses Chromium.

## At the end

Run our engine once and report which pages fail and what differs, with the paths of the pictures. Do not change the rule after that. Build with `ph heavy make -C .github/worktrees/looks build`.
