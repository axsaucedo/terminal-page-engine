# page-engine

A small browser engine for the terminal. It opens an HTML file and shows it as a page: headings, text, lists, tables, links and pictures, with the fonts of your Mac. The keys are Vim's, and a link opens the next page.

![Four pages, painted by page-engine](.github/adrs/001-page-engine/research/spikes/painting/first-pixels.png)

It is written in Rust without a single crate: the parser, the styles, the layout and the painter are all in `src/`.

## Start

You need a Mac, [Rust](https://rustup.rs) 1.88 or newer, and a terminal that shows pictures by characters, such as [Ghostty](https://ghostty.org) or [kitty](https://sw.kovidgoyal.net/kitty/). In any other terminal you see the text of the page, with the same keys.

```sh
git clone https://github.com/axsaucedo/page-engine
cd page-engine
cargo build --release
./target/release/page-engine suite/looks/article.html
```

The build downloads nothing and takes a minute or two. Press `f` and then `a` to follow the first link, and `H` to come back. Then try a page of your own.

## Keys

| Key | What it does |
|---|---|
| `j` `k`, arrows, the wheel | a line down or up |
| space, `b` | a page down or up |
| `Ctrl-D` `Ctrl-U` | half a page |
| `g` `G` | to the start or the end |
| `f` | puts letters on the links: type them to open one. A click does the same |
| `H`, Backspace | back to the page before, where you were |
| `/` `n` `N` | search, the next match, the one before |
| `q` | quit |

A page that fits into the window does not move, and says 100% at the right of the last line. That line also says what is left out: `script`, `form` and `video` for what the page has and we do not run, and `1 missing` for a picture, a font or a style sheet that is not there.

## For scripts and agents

```sh
./target/release/page-engine text suite/looks/article.html        # the words, as you would read them
./target/release/page-engine boxes suite/looks/article.html h1    # where each match stands, as JSON
```

These two also take a web address, and `-` for a page from a pipe. `--help` lists all options.

## What it does not do

- **No scripts and no forms.** Fields are drawn and cannot be filled in.
- **Nothing from the web in the viewer.** A page on your Mac loads no file from the web, and a link to the web only shows its address.
- **No SVG.** The place of such a picture stays empty.
- **Only on a Mac.** Letters and picture files come from macOS.

## Working on it

`make` lists what there is. `make test` compares the engine with published tests and with a live Chromium. It needs test data that `make setup` downloads. [The report](REPORT.md) says what was measured in the first run, and [the design](.github/adrs/001-page-engine/adrs/ADR-001-engine.md) why it is as it is.

## Licence

[Apache 2.0](LICENSE).
