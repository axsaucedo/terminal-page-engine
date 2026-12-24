# Round 1 findings

Status: done on 2026-12-24. No second round is needed. The orchestrator reran the main check of every spike on the merged result and got the same numbers.

## What held

- **The layout set judges soundly.** 884 files, 10,260 subtests. Our judge outside the page gives the same verdict as WPT's own script on every subtest in Chromium (9,728 pass) and Firefox (8,919), also with boxes broken on purpose. [reference.md](spikes/reference.md)
- **The parsing sets hold.** 6,824 tokenizer, 1,973 tree and 987 address cases. 95% of each is a fair goal, although browsers reach only 90% to 93% on addresses, because the expected answers follow the standard. [parsing-sets.md](spikes/parsing-sets.md)
- **Core Text is close enough.** 540 of 540 paragraphs break where Chromium breaks them. Chromium's line height rule is known exactly. [text.md](spikes/text.md)
- **A page scrolls as pictures in a ph pane,** 2 to 3 ms and 17 KB a step, and a script can prove what was sent. [pane.md](spikes/pane.md)

## What broke

- **No box more than 2 pixels off on real pages.** Two real browsers fail it on 25 of 27 pages. The goal is now a share of boxes measured against their neighbours. [real-pages.md](spikes/real-pages.md)
- **Sideways text last.** Chromium itself gets 69.8% of the layout set without it, and the goal is 70%. Layout works in inline and block directions from the first day. [slice-inventory.md](spikes/slice-inventory.md)
- **1,839 picture tests.** The rule behind that number is lost. By our own rule 1,448 are fit. [pictures.md](spikes/pictures.md)
- **10,238 against 10,260 subtests.** A test server that drops connections, not a difference in the set.

## What this means for the design

- One engine process serves many pages, one JSON line in and one out, for all sets.
- An engine that draws nothing, or one green square, must not score. Blank pages fail every fit picture test, and the page must also be right with its colours exchanged.
- The floors to print beside the score: 362 for boxes of size zero, 3,567 when Chromium makes every element a block, and 222 of 1,448 pictures for the same trick.
- Real pages ask for blocks, inline text and lists first, then positioning and floats, flexbox, tables and grid. The layout set asks for grid and flexbox first. The plan has to serve both.
- No crate is needed. Core Text is called through about 100 lines of our own, it opens web fonts as they are, and macOS decodes pictures.

## Not known yet

How the pane looks to the owner. Right-to-left text and the widths of web fonts against Chromium. How fast an engine of ours is on a long page.
