# Proposed ADRs

Status: approved on 2026-12-24 by the orchestrator, after a separate worker reviewed it. Its 14 findings changed much, and the three ADR files beside this one hold what is decided. This file is kept for the options that were turned down.

## ADR-001: the engine

What turns a page into boxes and pixels.

1. **Own code or borrowed?** Our own parser, style, layout and painting in Rust with no crates at all. *Trade-off:* more to write, but the brief is to build the hard part, and nothing can sneak in. *Other:* allow small crates such as `serde_json`; saves about 150 lines and opens the door that `FORBIDDEN.md` guards. Three things are used from outside: Core Text for glyphs, widths and font metrics, ImageIO for decoding pictures, and the `curl` program for the network. All calls into macOS stand in one file, which is the only one with `unsafe`.
2. **The shape.** A straight line of plain functions and data: bytes to tree, tree to styles, styles to boxes, boxes to pixels. Each step is a module that knows only the one before. No traits for engines or painters, no incremental layout: a page is laid out whole each time. *Trade-off:* a resize lays out everything again, which is fine for documents. *Other:* incremental layout, which is where big engines get their bugs.
3. **Directions.** Layout computes in inline and block directions and turns to left, top, width and height in one place at the end. *Trade-off:* harder to read than x and y. *Other:* x and y with sideways added later, which means writing every layout mode twice.
4. **Numbers.** Lengths are `f32` pixels, rounded where Chromium shows them rounded. *Other:* whole 1/64 pixels as Chromium; exact, but every formula gets conversions. The judge allows 1 pixel, so `f32` will do.
5. **How layout modes talk.** One function lays out any box: given the available size, whether each size is fixed, and whether it is a measuring pass, it returns a fragment with size, baselines and placed children. Results are kept per box and input for one layout, because grid and flexbox measure the same box many times. *Other:* separate functions for minimum and maximum size; faster, but two sources of truth for one width.
6. **Hostile pages.** Safe Rust, tree depth capped at 512 as browsers do, a limit on work per page, and one page that breaks costs one answer and not the program. No scripts, no cookies, no forms. A page from the network may load only from the network, and never a local file.

## ADR-002: what the program offers

What the owner and his agents type.

1. **Commands.** `page-engine PAGE` opens the page in the pane. `page-engine text PAGE` prints it in reading order. `page-engine boxes PAGE SELECTOR` prints position and size as JSON. `page-engine serve` answers the test runners. PAGE is a file or an address. *Other:* one command with flags; shorter to write, harder to remember.
2. **Compare and score live in the repository, not in the program:** `make compare PAGE=...` and `make score`. *Trade-off:* they need the checkout. In return the program never starts a browser, and Python and Playwright stay out of it.
3. **The pane.** The page is drawn into strips 8 rows high, each sent once as a file, with placeholder characters that say where it is. It asks the terminal first, and without pictures it shows the text view. *Other:* blocks of coloured characters; a second painter for little gain.
4. **Keys.** `j` `k` and arrows by line, space and `b` by page, `g` `G` to the ends, `/` `n` `N` to search, `f` to put a letter on each link and follow it, `H` back, `q` quit. These are the keys of `less` and of the browser extensions for the keyboard.
5. **The look.** The page keeps the colours a browser gives it. The status line, search and link marks are neon, with none down the sides, because ph's shader would then search the whole picture. Movement takes 200 ms.
6. **The first screen says what is missing:** the status line names scripts, forms and video if the page has them.

## ADR-003: how we know it is right

1. **The score** is the number of subtests passed of 10,260, open and held files together. Beside it stand the tokenizer, trees, addresses, pictures and real pages, each with its own count and never added up. The floors are printed too.
2. **Nothing may be lost.** `suite/passed/` lists every check that passes. `make test` fails if one of them fails now. `make score` shows what is new and what is lost since the last commit. *Other:* only compare totals; hides ten lost behind twelve won.
3. **Holdouts.** One file in five of the layout and picture sets is in `holdout/`. Builders have the open files only, in a prepared folder without answers. The orchestrator runs all and tells builders only counts. In addition, a separate worker writes checks from the intents before each phase.
4. **The engine cannot read the answers.** The runner takes them out and keeps them outside the folder it hands over. A separate worker writes a check that a cheating engine is caught, one that opens files it was not given included.
5. **Real pages.** Chromium 159 is the only reference, scripts off, 1000 by 800. The goal: on 20 of 24 pages 95% of boxes outside text within 2 pixels against their neighbours and 98% of text blocks with the same number of lines, and 100% on our three reports.
6. **Pictures** are made by Chromium when the check runs, 34 different ones in about a minute, and not committed. A test passes only if the picture is also right with its colours exchanged.
7. **Version 1 is done** at 70% of the layout set, 95% of tokenizer, trees and addresses, held layout files within 3 points of the open ones, the real page goal, and a passing check for each of the 13 intents. Pictures have a count and no goal.
