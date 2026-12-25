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

## Feature tour

In a ph pane the titles and names in our own output have one purple, `#b82cff`, which the shader lights up. In the pictures they turn from purple to blue to pink, as in a terminal without the shader. Text and JSON from a page have no colours yet. Steps 4 to 11 print JSON, and the picture there shows what the numbers mean.

### 1. Read a live page as text

```sh
target/release/page-engine text https://sqlite.org/lang_select.html | head -n 8
```

![The first eight lines of the SQLite page about SELECT as plain text](docs/walkthrough/01-text.svg)

*A terminal 100 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** the words of the page as it is today, in reading order, after about three seconds. Without `head` you get all of it, and `| less` works too.
- **Broken:** tags, style rules or scripts between the words, or menus that a browser hides.

### 2. Ask where something stands

This is what an agent uses. It gets the place and size of every match in pixels, without a browser.

```sh
target/release/page-engine boxes https://sqlite.org/lang_select.html h1 | head -n 4
```

![Three headings of the SQLite page as JSON, each with its box](docs/walkthrough/02-boxes.svg)

*A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** one JSON object for each heading, on a line of its own. Each `y` is larger than the one before, and the widths are 984, which is 1000 less the margins.
- **Broken:** boxes of width 0, or two headings at the same `y`. Step 17 judges the numbers.

### 3. Read a report with a table

```sh
target/release/page-engine text .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-tests.html
```

![A test report as text, with its table separated by tabs](docs/walkthrough/03-report.svg)

*A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** the cells of a row stand on one line with a tab between them, so the table can be pasted into a sheet.
- **Broken:** cells of one row on several lines, or a row that runs into the next one. Long rows wrap in a narrow pane, and that is only the terminal.

### 4. See the layout of a whole report

The page has a header, a side bar and three cards, on grid.

```sh
target/release/page-engine boxes .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html .box
```

![Outlines of the 38 boxes of a review report beside the same page in Chromium](docs/walkthrough/04-review.png)

*Left: the real numbers of `page-engine boxes PAGE '*'` at 1000 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint yet. Right: Chromium's screenshot of the same page at the same width.* The command prints the three cards in the middle.

- **Right:** three boxes, 217.328125 wide, all at `y` 382.265625. In the picture every outline has its text or frame on the right.
- **Broken:** cards below each other, or an outline with nothing in its place on the right.

### 5. Grid: areas and a gallery

A header and a footer over both columns, a side bar of a fixed width, and cards that fill the rest.

```sh
target/release/page-engine boxes docs/walkthrough/pages/areas.html '.page > *' --width 700
```

![Outlines of a page with header, side bar, gallery and footer beside the same page in Chromium](docs/walkthrough/05-grid.png)

*Left: the real numbers of `page-engine boxes PAGE '*'` at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint yet. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** `header` and `footer` are 652 wide, `nav` is 160 wide, and `nav` and `main` have the same `y` and height. In the picture card two takes two columns.
- **Broken:** the side bar above the content, or two boxes that overlap.

### 6. The same page on a narrow screen

The style sheet has a rule for windows up to 600 pixels.

```sh
target/release/page-engine boxes docs/walkthrough/pages/areas.html '.page > *' --width 400
```

![The same page at 400 pixels: header, gallery, side bar and footer below each other](docs/walkthrough/06-narrow.png)

*Left: the real numbers of `page-engine boxes PAGE '*'` at 400 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint yet. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** all four boxes are 352 wide, and `nav` now stands below `main`: 442 against 82.
- **Broken:** `nav` is still 160 wide. Then the media rule is not followed.

### 7. Flexbox

```sh
target/release/page-engine boxes docs/walkthrough/pages/cards.html .card
```

![Outlines of three cards in a row beside the same page in Chromium](docs/walkthrough/07-flexbox.png)

*Left: the real numbers of `page-engine boxes PAGE '*'` at 1000 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint yet. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** three cards in one row, 236.5, 447 and 236.5 wide and all 184 high, although their texts differ in length.
- **Broken:** cards of different heights, or a middle card as narrow as the others.

### 8. Tables

Cells over two rows and two columns, shared borders, and columns that take their width from the words.

```sh
target/release/page-engine boxes docs/walkthrough/pages/table.html th --width 700
```

![Outlines of a table with merged cells beside the same table in Chromium](docs/walkthrough/08-table.png)

*Left: the real numbers of `page-engine boxes PAGE '*'` at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint yet. Right: Chromium's screenshot of the same page at the same width.* Rows are boxes too, so a line also runs through the cells that cover two rows.

- **Right:** `Project` is 74 high, two rows of 37. `Checks` is 133.25 wide, which is `Right` and `Wrong` together.
- **Broken:** columns of equal width, or a sum that does not fit.

### 9. Floats, lists and text from the style sheet

```sh
target/release/page-engine boxes docs/walkthrough/pages/article.html 'aside, .drop' --width 700
```

![Outlines of an article with a floating box, a large first letter and a nested list beside the same page in Chromium](docs/walkthrough/09-floats.png)

*Left: the real numbers of `page-engine boxes PAGE '*'` at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint yet. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** `aside` ends at 676, the right edge of the text: 434 and 242. The paragraph in the picture is seven lines high, because the lines beside the floats are shorter.
- **Broken:** a paragraph that starts below the floating box, or a footer that overlaps it.

### 10. Form controls

They have the size Chromium gives them. You cannot type into them.

```sh
target/release/page-engine boxes docs/walkthrough/pages/form.html 'input, select, button' --width 700
```

![Outlines of text fields, a list, check boxes, buttons and a progress bar beside the same form in Chromium](docs/walkthrough/10-form.png)

*Left: the real numbers of `page-engine boxes PAGE '*'` at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint yet. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** the first field is 153 by 21, and check boxes and radio buttons are 13 by 13.
- **Broken:** controls of width 0, or a button as wide as the page.

### 11. Web fonts

The test font Ahem draws each letter as a square. So a word of five letters at 40 pixels must be 200 wide, and you can check that in your head.

```sh
target/release/page-engine boxes docs/walkthrough/pages/font.html span
```

![Outlines of the same word in the web font and in Helvetica beside the page in Chromium](docs/walkthrough/11-font.png)

*Left: the real numbers of `page-engine boxes PAGE '*'` at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint yet. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** the first box is exactly 200 by 40. The second has the same word in Helvetica and is 115.59375 wide.
- **Broken:** both boxes equally wide. Then the font file is not used.
