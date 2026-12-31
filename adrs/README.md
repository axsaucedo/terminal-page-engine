# Architecture

These files are the architecture as it is now, one per area, and the single source of truth. Read them first. A change that alters a decision edits its file in the same change, and git has the history. Where a file and the code disagree, the code wins and the file is fixed.

page-engine is a small browser engine for static pages, written in Rust without crates. It reads HTML and CSS, works out where every box and every line of text goes, and shows the page in the terminal. It also answers with the text of a page or with its boxes as JSON. A set of checks in Python compares it with the published tests of the web standards and with a live Chromium.
| File | Covers |
|---|---|
| [engine.md](engine.md) | The program inside: loading, parsing, styles, layout, text, painting, and what it does with a hostile page |
| [commands.md](commands.md) | What the program offers: the viewer and its keys, `text`, `boxes`, `serve` and exit codes |
| [checks.md](checks.md) | Who decides what is right, how the score is counted, the holdouts, how cheating is ruled out, and which checks are red |

The design record of the first version, with its research, spikes and what each phase taught, is in `.github/adrs/001-page-engine/`. It is a record of that work and is not kept current.

## What runs

One process for each command, `page-engine PAGE`, `page-engine text PAGE` or `page-engine boxes PAGE SELECTOR`, which keeps nothing between two runs. Only the viewer writes files: the pictures that it hands to the terminal, which it removes at the end. `page-engine serve ROOT` is the same program as a long-running process that answers one line of JSON for each line it reads. For a page from the web the program starts `/usr/bin/curl`. The checks start one Chromium and one Firefox, hidden, which all check scripts share and which stop after 20 minutes without use.

## How to run it

`make` lists all commands. The ones to know:

```sh
make build                 # the program, in target/release/page-engine
make run PAGE=page.html    # show a page in the terminal
make lint                  # faults in the source, and no forbidden dependency
make setup                 # once: the Python of the checks, two browsers and the published tests
make test                  # every check, or SETS=tokens,tree for some
make test-all              # those and the checks in holdout/
make score                 # the counts, and what is new or lost
make compare PAGE=...      # the boxes of one page that differ from Chromium
```

The program needs macOS, because it asks Core Text for fonts. `make test`, `make score` and `make compare` need `make setup` first.

## Where things are

| Folder | What is in it |
|---|---|
| `src/` | the program: `src/main.rs` and the commands, `src/load.rs`, `src/parse/`, `src/style/`, `src/layout/`, `src/text/`, `src/paint/`, the viewer in `src/pane.rs` and `src/term.rs`, and `src/mac.rs` for every call into macOS |
| `suite/` | the checks, in Python, and `suite/passed/` with the list of what passes |
| `holdout/` | checks written apart from the code they judge |
| `docs/` | the pictures of the front page, and the pictures and pages of the walkthrough |
| `tmp/` | made by `make setup` and the checks: Python, test data, saved pages. Not in git |
| `FORBIDDEN.md` | what may not be used, read by `make lint` |
