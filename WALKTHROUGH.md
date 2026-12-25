# Walkthrough

This describes the state of main at commit `21b17a1` of 2026-12-25, when grid had just landed. **The pane is not built yet.** You can read a page as text and ask where each box is, but you cannot see a page drawn. The tour gets the pane at the close of the run, and all pictures are then made again. Numbers that move are in `STATUS.md`.

## What it is

page-engine is a small browser engine for static pages, written from nothing in Rust. It reads HTML and CSS, works out where every box and every line of text goes, and answers with the text or with the boxes as JSON. It is for you, reading a report or a documentation page beside your agents, and for the agents, which can ask where something stands without starting a browser. It is checked against the published tests of the web standards and against Chromium, which runs live beside it.

## How it is built

![The parts of page-engine. A page goes through load.rs, parse, style and layout, and the commands text, boxes and serve read the results. Paint and pane are not built yet. The suite asks serve.](docs/walkthrough/00-architecture.svg)

*Drawn by `docs/walkthrough/render.py diagram`.*

A page goes through a straight line of steps: bytes to a tree, tree to styles, styles to boxes. Each step reads the results before it and changes none of them. The whole page is laid out again each time, and nothing is kept between two runs.

The program uses no crates. It asks macOS for fonts, glyph widths and picture decoding, all in `src/mac.rs`, and calls `curl` for pages from the web. It writes no files.

The checks are Python in `suite/` and not part of the program. They compare its answers with published tests and with Chromium. The list of what passes is in `suite/passed/`, and everything temporary is in `tmp/`.

Left out on purpose: scripts, cookies, logins and sending forms.

## Set up

Already needed: macOS, git, make, curl and Rust with `cargo` (tried with 1.95). `python3` is needed from step 16 on.

```sh
git clone https://github.com/axsaucedo/page-engine.git
cd page-engine
make build
```

The clone was tried from the checkout on this Mac and took under a second; from GitHub it was not tried and takes longer. `make build` takes about a minute (38 to 66 seconds, while the Mac was busy with other runs). **This is enough for steps 1 to 16.**

Steps 17 to 20 compare with real browsers. They need Python with Playwright, and the test data. `make setup` is meant to make both, but it fails here after 3 seconds: the package index set on this Mac has no `playwright`, and the last lines say `the Python packages could not be installed, so there is no tmp/venv`. Borrow both from the first checkout instead, which takes no time:

```sh
mkdir -p tmp
ln -s ~/Programming/agentic/page-engine/tmp/venv tmp/venv
ln -s ~/Programming/agentic/page-engine/tmp/data tmp/data
```

So keep `tmp/venv` in the first checkout. If you work in that checkout and not in a clone, both folders are there already and you skip this.

Every command below is typed in the root of the clone.
