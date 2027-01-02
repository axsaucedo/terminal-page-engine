<h1 align="center"><img src="docs/banner.png" alt="terminal-page-engine: HTML and CSS for a terminal" width="820"></h1>

A small browser engine for the terminal. It opens an HTML file and shows it as a page: headings, text, lists, tables, links and pictures, with the fonts of your Mac. The keys are Vim's, and a link opens the next page.

![A film of the program. A shell opens an HTML file, and three cards appear in the terminal as a page. d scrolls half a page, ? names the keys in the last line, g goes back to the start, f puts a letter on each link, and a opens the first one, an article. Space goes a page down and H back to the cards. A search for "card" marks the first match, n goes to the next, and q returns to the shell.](docs/film.webp)

It is written in Rust without a single crate: the parser, the styles, the layout and the painter are all in `src/`.

## Start

You need a Mac, [Rust](https://rustup.rs) 1.88 or newer, and a terminal that shows pictures by characters, such as [Ghostty](https://ghostty.org) or [kitty](https://sw.kovidgoyal.net/kitty/). In any other terminal you see the text of the page, with the same keys.

```sh
git clone https://github.com/axsaucedo/terminal-page-engine
cd terminal-page-engine
cargo build --release
./target/release/page-engine suite/looks/cards.html
```

The program is called `page-engine`. The build downloads nothing and takes a minute or two. Press `f` and then `a` to follow the first link, and `H` to come back. Then try a page of your own.

## Keys

| Key | What it does |
|---|---|
| `j` `k`, arrows, the wheel | a line down or up |
| space, `b` | a page down or up, as `Ctrl-F`, `Ctrl-B`, `PageDown` and `PageUp` |
| `d` `u` | half a page, as `Ctrl-D` and `Ctrl-U` |
| `{` `}` | to the heading before, or the next one |
| `10j`, `50%` | ten lines down, to the middle |
| `g` `G` | to the start or the end |
| `f` | puts letters on the links and on the titles of folded parts: type them to open one, or to close a part again. A click does the same |
| `H`, Backspace | back to the page before, where you were |
| `/` `n` `N` | search, the next match, the one before |
| `?` | names the keys |
| `q`, `:q`, `ZZ` | quit |

A page that fits into the window does not move, and the last line says so. A key that does nothing says so too. In tmux `Ctrl-B` belongs to tmux, so take `b`. The last line also says what is skipped: `script`, `form`, `video`, `canvas`, `frame` and `drawing` for what the page has and we do not run or draw, `hidden parts shown` for a page that would be almost blank without its scripts, and `1 missing` for a picture, a font or a style sheet that is not there. In a terminal without pictures neither a picture nor a font is loaded, so none counts as missing.

## For scripts and agents

```sh
./target/release/page-engine text suite/looks/article.html        # the words, as you would read them
./target/release/page-engine boxes suite/looks/article.html h1    # where each match stands, as JSON
```

These two also take a web address, with or without `https://`, and `-` for a page from a pipe. `--help` lists all options.

## What it skips

**What it does not know it skips, but never its words.** An unknown element shows its text, and an unknown property is left out.

- **No scripts and no forms.** `noscript` is shown, fields show what stands in them, and nothing can be typed. A page that is almost blank without its scripts shows its hidden parts.
- **No drawings (SVG), no canvas, no video.** Their words or their name stand in their place, if the page gives any.
- **Nothing moves.** What an animation fades in is there from the start.
- **Masks:** gradients and pictures are cut. One that we can't cut is left out, and an empty frame goes with it, so that it covers nothing.
- **Not there:** masonry, subgrid, container rules, several columns of text, old encodings other than Windows-1252, and web addresses in other letters. A page that asks with `@supports` gets an honest answer.
- **Nothing from the web in the viewer.** A page on your Mac loads no file from the web, and a link to the web only shows its address.
- **Only on a Mac.** Letters and picture files come from macOS.

## If you write pages for it

One sentence for agents and people: **put all text into the page so that it can be read without scripts, and fold with `details`.**

## How it is checked

`make test` compares the engine with published tests of the web standards and with a live Chromium. These are the counts of 1 January 2027:

| What | Right | Judged by |
|---|---|---|
| Layout | 7,823 of 8,435 | web-platform-tests |
| Broken HTML | 1,963 of 1,973 | web-platform-tests |
| Painted pages | 973 of 1,154 | web-platform-tests, drawn by Chromium |
| Real pages and reports | 44 of 44 checks | Chromium |
| Keys, links and search | all | a script that plays the terminal |

**`make test` ends with an error.** 86 of the cases that we wrote differ from Chromium, and 144 published cases that passed once fail now, 94 of them web addresses in other letters, which are left out on purpose. The other misses in the table are known and count as no error. [The list](adrs/checks.md#what-is-red) says how many in each set, and why. None of the checks uses a real window on a real screen.

## Working on it

```sh
make            # lists what there is
make lint       # faults in the source and forbidden dependencies: needs clippy, ruff and shellcheck
make setup      # once: Python packages, two browsers and the published tests, about 1 GB
make test       # everything, or SETS=tokens,tree for a part
make test-all   # that and the checks in holdout/, all counted
```

What fails in `make test-all` and stands in `suite/known.txt` is known, and only a new failure makes it red.

The real pages are other people's content and are not in this repository, so their checks are left out in a new clone. [WALKTHROUGH.md](WALKTHROUGH.md) goes through everything in 20 steps, [adrs/](adrs/README.md) says how the engine is built, and [FORBIDDEN.md](FORBIDDEN.md) what it may not borrow.

## Licence

[Apache 2.0](LICENSE). page-engine is not part of any browser project. [NOTICE](NOTICE) says what comes from others.
