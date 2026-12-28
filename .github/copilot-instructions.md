# Working in page-engine

A small browser engine for static pages, in Rust without crates. It shows an HTML file as a page in the terminal, with Vim's keys, and answers with the text of a page or with its boxes as JSON. The repository is `terminal-page-engine`. The program and its crate are `page-engine`.

## Architecture

- `adrs/` is the current architecture and the single source of truth. Read `adrs/README.md` first.
- A change that alters a decision updates its file in `adrs/` in the same change, and the commit or pull request names the file and decision.
- If `adrs/` disagrees with the code, the code wins: fix the file in the same change.
- `.github/adrs/001-page-engine/` is the design record of the first version: research, spikes, the accepted ADRs, the plan and what each phase taught. It is not kept current.

## Commands

Run everything through `make`, which lists the targets. `make build` builds the program, `make lint` checks the dependencies, and `make test SETS=...` runs the checks of one area, after `make setup` has made the Python and fetched the test data once. Run the narrowest set that answers the question, and the full `make test` before a change is called done. `make score` shows what a change won and lost.

The checks share one hidden Chromium and one Firefox through `suite/reference.py`. Never start a browser in another way, and run one check script at a time. A timeout on a busy machine is suspect: run that check again alone before calling it a failure.

`adrs/checks.md` lists the checks that are known to be red. A change is right if no other one turns red.

## Rules

- **Keep it simple.** The simplest thing that works: no frameworks, no abstractions for a future nobody asked for. Fewer files and fewer lines win.
- **No crates.** `FORBIDDEN.md` lists what may not be used, and no code is copied from a browser or a layout library. Read specifications and tests, not their sources. Measuring what a running browser computes is allowed.
- **Checks come before features.** A feature arrives with checks that fail before it and pass after. A check drives the real program from outside. No tests of one function alone unless something must be pinned, and then a comment says why.
- **Say where each expected answer comes from:** a real program run live, a published specification or its tests, or only our own rule. Prefer the first two.
- **The real thing first.** The first checks of a feature use a real page and a real browser. Generated cases come on top and never instead.
- **Never weaken, skip or delete a check to make it pass.** A check that you think is wrong stays red, and the commit or the pull request says why.
- **Do not read or edit `holdout/`** while you build the feature it checks. No file in `suite/` that others import may have the name of one in `holdout/`.
- **macOS calls stand in `src/mac.rs`,** the only file with `unsafe`.
- **The look.** What the repository prints around a page goes through `suite/look.py`, and anything new that draws gets a `suite/look.py check`. Output for a pipe and JSON stay plain. A page keeps the colours a browser gives it.
- **Temporary files** go in `./tmp`, which is not in git. Stop every process you start, and `make stop-browsers` at the end.
- **Commits.** Small, one logical change each, with a conventional subject and a body that says why and how it was verified.
- **Writing.** Short plain sentences, present tense, straight quotes, no em-dashes, no emojis, no hard-wrapped Markdown. Code comments say why, not what.

## Agent instruction files

`.github/copilot-instructions.md` is the one real file. `CLAUDE.md` and `AGENTS.md` at the root are symlinks to it. Only ever edit the real file.
