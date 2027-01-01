# Checks

Scope: `suite/`, `holdout/`, `Makefile`

How we know that the engine is right. Every check drives the real program from outside, and every check names where its expected answer comes from: a published specification or its tests, a real program run live, or only our own rule. `make test` prints the count of each, and `make test-all` runs the checks in `holdout/` too, one piece after the other, since there is one browser for all.

## The score is a count of published subtests

The layout score is the number of subtests passed out of 10,260 in 884 files of web-platform-tests that need no script engine. `suite/set-a.txt` lists the 698 open files and `holdout/set-a.txt` the 186 held ones. Beside it stand the tokenizer, trees, addresses, real pages and pictures, each with its own count and never added up. The score also prints floors: what boxes of size zero pass, and what Chromium passes with every element a block.

## Nothing may be lost

`suite/passed/` lists every open check that passes. `make test` fails if one of them fails now, `make score` shows what is new and what is lost since the last commit, and `make accept` adds what passes. A timeout is asked once more, of a fresh process, before it counts.

## A list of known failures that only gets shorter

`make test-all` still runs what is red, and is green when nothing fails that isn't in `suite/known.txt`. One that is right again is named, and `suite/known.py shorter` takes it off the list, which never adds a line. A held check stands there by a code alone. A crash, a check that did not end and a piece that was cut off are never known. A browser that doesn't start ends the whole run at once, and red.

## Chromium is the reference, run live

Real pages, computed styles, text and the random pages of the scripts in `suite/` are judged against Chromium with scripts off, at 1000 by 800. `suite/reference.py` keeps one Chromium and one Firefox for all scripts and gives them to one script at a time. Firefox is a second opinion: it shows how far two real browsers are apart.

Where a published test and Chromium differ, the test counts.

## The engine cannot read the answers

The expected numbers of a layout test sit in the test page. The runner takes them out before the engine sees the page, and starts the engine under `/usr/bin/sandbox-exec`, with no network and no reading of the repository but the page folder and the program. A second run renames every page and adds a style that changes sizes, with Chromium live on the changed pages as the truth. `suite/cheat.py` proves the guard with engines that cheat.

## Holdouts are written apart

One layout and picture file in five, and five of the 24 real pages, are held out by hash. The scripts in `holdout/` are checks written from the intents by somebody who did not build the feature, before it was built. Whoever builds a feature does not read or edit them. A held check that looks wrong stays and counts as failed until its writer has judged it.

Why: checks that the builder can see get fitted to, and the gap between open and held files shows how much.

## Real pages

24 saved pages of public documentation, named in `suite/pages.txt` and `holdout/pages.txt`. A page passes if 95% of its boxes outside text are within 2 pixels, measured against their neighbours, and 98% of its text blocks have the same number of lines. The pages are other people's content and are not in the repository, and `make setup` cannot fetch them byte for byte again, so their checks are left out where the saved copies are missing.

## Cost is checked by counting

Nested flexboxes and grids are laid out, and the check fails if the number of layout calls grows faster than the square of the depth.

## Three kinds of commit are counted

`make count` prints the commits that touch the product, its checks, or only records.

## The viewer is checked by a script that plays the terminal

`suite/pane.py` starts the program in a pseudo-terminal, answers its questions, presses keys, decodes the pictures it names and puts the screen together again. That is compared with our own painter, and the painter with Chromium: `suite/pictures.py` on published tests, `suite/looks.py` on eight pages of our own beside stored pictures of Chromium, and `suite/details.py` on small things.

None of these checks uses a real window on a real screen.

## What is red

As of 28 December 2026 `make test` ends with an error. These checks fail, and each stays as it is until the engine does better:

| Check | Red | Why |
|---|---|---|
| Grids, `suite/grid.py` | 8 of 395 | random pages with odd rules |
| Flexboxes, `suite/flexbox.py` | 6 of 373 | the same |
| Blocks, `suite/blocks.py` | 11 of 667 | one rule for right-to-left text, where Chromium contradicts the published tests. The tests count |
| Words, `suite/text.py` | 5 of 83 | rounding of Apple's fonts, and how words are counted |
| Floats, `suite/floats.py` | 4 of 245 | three random pages, and the size of an empty canvas |
| Published layout tests | 23 passed once and fail now | most are grid lanes, a layout that is left out on purpose. 7,812 of 8,435 pass |

The other sets on the same day: tokenizer 6,817 of 6,824, trees 1,963 of 1,973, addresses 986 of 987, pictures of published tests 956 of 1,154, real pages 44 of 44, our own pages beside stored pictures of Chromium 8 of 8, and the viewer 341 of 341.

The checks in `holdout/` are stricter: tables 1,554 of 1,960, grids 2,684 of 2,992, text and floats 1,425 of 1,696, flexboxes 2,052 of 2,137, blocks 1,705 of 1,716, styles 602 of 604, opening pages 126 of 127, broken pages 79 of 80 and the viewer 124 of 126. Whole documents with tables are right in 39 of 39 cases, odd random tables in 85 of 300.
