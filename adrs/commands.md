# Commands

Scope: `src/main.rs`, `src/boxes.rs`, `src/serve.rs`, `src/json.rs`

What a person or an agent can ask of the program. `page-engine --help` prints the same list. `make compare` and `make score` belong to the repository and not to the program, so the program never starts a browser.

| Command | What it does |
|---|---|
| `page-engine text PAGE` | the page as plain text in reading order |
| `page-engine boxes PAGE SELECTOR` | position and size of every match as JSON |
| `page-engine serve ROOT` | one JSON request per line in, one line out |
| `page-engine PAGE` | the text if the output is no terminal. In a terminal it says that the pane comes later and exits with 2 |

PAGE is a file, an http, https or file address, or `-` for HTML from standard input. `--width N` and `--height N` set the window, 1000 by 800 if not given.

## Exit codes say what happened

0 is done, 1 is a selector that matched nothing, 2 is something that could not be done. An error is one line on stderr, and stdout stays empty. An error page such as a 404 is shown, with a note on stderr and exit 0.

Why: a script can tell "nothing there" from "could not look" without reading words.

## Text is what a reader sees

`text` follows Chromium's `innerText`: no `script`, `style` or hidden words, an empty line between paragraphs, a tab between the cells of a table row. Control characters other than newline and tab are left out.

Why: a page must not be able to drive the terminal.

## A box is one line of JSON

Each match has `tag`, `id`, `class`, `text` with the first 80 characters of its content, where each run of white space is one space, and `box` with `x`, `y`, `width` and `height` in CSS pixels after transforms, from the top left of the page. `box` is `null` for an element that is not displayed. Each object stands on a line of its own inside the array, so `head` and `grep` work. An empty or invalid selector is exit 2 and never `[]`.

## Serve is for programs

`serve ROOT` answers requests of the kinds `tokens`, `tree`, `url`, `style` and `boxes`. A bad line or a page that breaks the engine gets `{"error": "..."}` and the next line is still answered. The end of input ends it with exit 0. The exact form of each request is at the top of the runners in `suite/`, which are its main user.

## The pane is designed and not built

The plan is to draw the page as pictures in a pane of phactory, a terminal multiplexer, with keys to scroll, search and follow links. Nothing of it is in `src/`. The design is in `.github/adrs/001-page-engine/adrs/ADR-002-commands.md`, and `holdout/pane.py` and `holdout/viewer.py` hold checks that were written for it ahead of time.

## The look of our own output

What the repository prints around a page, such as tables of the score, follows `suite/look.py`: purple, blue and hot pink on a dark ground in a terminal, plain text in a pipe. In a pane of phactory, where `PH_PANE` is set, it uses the two colours that its shader lights up. Text and JSON from a page have no colours.
