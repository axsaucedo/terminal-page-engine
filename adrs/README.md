# Architecture

These files are the architecture as it is now, one per area, and the single source of truth. Read them first. A change that alters a decision edits its file in the same change, and git has the history. Where a file and the code disagree, the code wins and the file is fixed.

page-engine is a small browser engine for static pages, written in Rust without crates. It reads HTML and CSS, works out where every box and every line of text goes, and answers with the text of the page or with its boxes as JSON. A set of checks in Python compares it with the published tests of the web standards and with a live Chromium. Painting and the view in a terminal pane are designed and not built.

| File | Covers |
|---|---|
| [engine.md](engine.md) | The program inside: loading, parsing, styles, layout, text, and what it does with a hostile page |
| [commands.md](commands.md) | What the program offers: `text`, `boxes`, `serve`, exit codes, and the pane that is not built |
| [checks.md](checks.md) | Who decides what is right, how the score is counted, the holdouts, and how cheating is ruled out |

The design record of the first version, with its research, spikes and what each phase taught, is in `.github/adrs/001-page-engine/`. It is a record of that work and is not kept current.

## What runs

One process for each command, `page-engine text PAGE` or `page-engine boxes PAGE SELECTOR`, which writes no files and keeps nothing between two runs. `page-engine serve ROOT` is the same program as a long-running process that answers one line of JSON for each line it reads. For a page from the web the program starts `/usr/bin/curl`. The checks start one Chromium and one Firefox, hidden, which all check scripts share and which stop after 20 minutes without use.

## How to run it

`make` lists all commands. The ones to know:

```sh
make build                 # the program, in target/release/page-engine
make run PAGE=page.html    # print a page as text
make lint                  # no forbidden dependency
make setup                 # once: the Python of the checks, two browsers and the published tests
make test                  # every check, or SETS=tokens,tree for some
make score                 # the counts, and what is new or lost
make compare PAGE=...      # the boxes of one page that differ from Chromium
```

The program needs macOS, because it asks Core Text for fonts. `make test`, `make score` and `make compare` need `make setup` first.

## Where things are

| Folder | What is in it |
|---|---|
| `src/` | the program: `src/main.rs` and the commands, `src/load.rs`, `src/parse/`, `src/style/`, `src/layout/`, `src/text/`, and `src/mac.rs` for every call into macOS |
| `suite/` | the checks, in Python, and `suite/passed/` with the list of what passes |
| `holdout/` | checks written apart from the code they judge |
| `docs/` | the pictures and pages of the walkthrough, the film, and dated records |
| `tmp/` | made by `make setup` and the checks: Python, test data, saved pages. Not in git |
| `FORBIDDEN.md` | what may not be used, read by `make lint` |
