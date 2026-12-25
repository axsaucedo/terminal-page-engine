# Phase 5a learnings

- 2026-12-25. Firefox under Playwright closed itself once after about 700 pages in one session, and every later page had no result. The same pages passed when asked again in smaller groups. A run in which all pages after one point fail says nothing about those pages.
- 2026-12-25. Two runs of one browser check overlapped again, because a tool started the second before the first had ended. This time the status of each page showed it: 23 pages gave a 404 and counted as failed, not as right.
- 2026-12-25. Core Text waits without an end for some fonts that macOS could fetch from Apple, such as STHeiti. Only names in the list of installed fonts are asked for now. macOS leaves Times and Courier out of that list, so both are added by hand.
- 2026-12-25. No text test of WPT can be judged without web fonts: nearly all measure with Ahem, which comes through a `@font-face`. Loading it moved css-text from 36 to 182 of 209 in one step. The plan has web fonts in phase 5b, and that was too late.
- 2026-12-25. Core Text reads woff and woff2 files from bytes itself, so no decoder is needed.
- 2026-12-25. The tokenizer cannot give back a `unicode-range`: U+1E00 becomes the number 1. The descriptor is kept as it is written.
- 2026-12-25. Grid, flex and table tests that passed by chance get lost when the text in them gets its right size, because these layouts do not exist yet. 31 were lost that way.
- 2026-12-25. Fonts with the old table `kern` give half of each pair to both letters in Chromium, and newer fonts all of it to the first. It shows only at the ends of lines and in the place of single words.
- 2026-12-25. Spaces that hang never count for the least width of a `pre-wrap` text, but they do for the largest.
- 2026-12-25. `innerText` needs no layout, only boxes and folded spaces, so the command `text` loads no fonts and lays nothing out.
- 2026-12-25. Narrowing a case of an own check that was already committed looked like tidying and was not. The case went back in, and what differs is named instead.
