# Walkthrough

**Since 2026-12-28 the program also shows pages in the terminal.** [README.md](README.md) says how. What follows is the state of 25 December: the steps still hold, but where it says that painting or the pane is missing, it is out of date.

This describes the state of main at commit `21b17a1` of 2026-12-25, when grid had just landed. The program has not changed since. **The pane is not built, and this run ends without it.** You can read a page as text and ask where each box is, but you cannot see a page drawn. Numbers that move are in `STATUS.md`.

## What it is

page-engine is a small browser engine for static pages, written from nothing in Rust. It reads HTML and CSS, works out where every box and every line of text goes, and answers with the text or with the boxes as JSON. It is for you, reading a report or a documentation page beside your agents, and for the agents, which can ask where something stands without starting a browser. It is checked against the published tests of the web standards and against Chromium, which runs live beside it.

## How it is built

![The parts of page-engine. A page goes through load.rs, parse, style and layout, and the commands text, boxes and serve read the results. Paint and pane are not built. The suite asks serve.](docs/walkthrough/00-architecture.svg)

*File: `docs/walkthrough/00-architecture.svg`. Drawn by `docs/walkthrough/render.py diagram`.*

A page goes through a straight line of steps: bytes to a tree, tree to styles, styles to boxes. Each step reads the results before it and changes none of them. The whole page is laid out again each time, and nothing is kept between two runs.

The program uses no crates. It asks macOS for fonts, glyph widths and picture decoding, all in `src/mac.rs`, and calls `curl` for pages from the web. It writes no files.

The checks are Python in `suite/` and not part of the program. They compare its answers with published tests and with Chromium. The list of what passes is in `suite/passed/`, and everything temporary is in `tmp/`.

Left out on purpose: scripts, cookies, logins and sending forms.

## Set up

Everything here uses the checkout that is already on this Mac, `page-engine`. Every block can be pasted into a new shell in any folder, and none needs the one before it, only the built program.

Already needed: macOS, git, make, curl and Rust with `cargo` (tried with 1.95). `python3` is needed from step 16 on.

```sh
make -C page-engine build
```

It is built already, so this takes less than a second. From nothing it takes about a minute (38 to 66 seconds, while the Mac was busy with other runs). **This is enough for steps 1 to 16.**

Steps 17 to 20 compare with real browsers. They need Python with Playwright in `tmp/venv`, and the test data in `tmp/data`. Both are there. Do not delete `tmp/venv`: the package index set on this Mac has no `playwright`, so `make -C page-engine setup` cannot make it again.

On another machine: `git clone https://github.com/axsaucedo/page-engine.git ~/page-engine && make -C ~/page-engine build`.Cloning from GitHub was not tried.

## Feature tour

In a ph pane the titles and names in our own output have one purple, `#b82cff`, which the shader lights up. In the pictures they turn from purple to blue to pink, as in a terminal without the shader. Text and JSON from a page have no colours. Steps 4 to 11 print JSON, and the picture there shows what the numbers mean.

### 1. Read a live page as text

```sh
target/release/page-engine text https://sqlite.org/lang_select.html | head -n 8
```

![The first eight lines of the SQLite page about SELECT as plain text](docs/walkthrough/01-text.svg)

*File: `docs/walkthrough/01-text.svg`. A terminal 100 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** the words of the page as it is today, in reading order, after about three seconds. Without `head` you get all of it, and `| less` works too.
- **Broken:** tags, style rules or scripts between the words, or menus that a browser hides.

### 2. Ask where something stands

This is what an agent uses. It gets the place and size of every match in pixels, without a browser.

```sh
target/release/page-engine boxes https://sqlite.org/lang_select.html h1 | head -n 4
```

![Three headings of the SQLite page as JSON, each with its box](docs/walkthrough/02-boxes.svg)

*File: `docs/walkthrough/02-boxes.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** one JSON object for each heading, on a line of its own. Each `y` is larger than the one before, and the widths are 984, which is 1000 less the margins.
- **Broken:** boxes of width 0, or two headings at the same `y`. Step 17 judges the numbers.

### 3. Read a report with a table

```sh
target/release/page-engine text .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-tests.html
```

![A test report as text, with its table separated by tabs](docs/walkthrough/03-report.svg)

*File: `docs/walkthrough/03-report.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** the cells of a row stand on one line with a tab between them, so the table can be pasted into a sheet.
- **Broken:** cells of one row on several lines, or a row that runs into the next one. Long rows wrap in a narrow pane, and that is only the terminal.

### 4. See the layout of a whole report

The page has a header, a side bar and three cards, on grid.

```sh
target/release/page-engine boxes .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html .box
```

![Outlines of the 38 boxes of a review report beside the same page in Chromium](docs/walkthrough/04-review.png)

*File: `docs/walkthrough/04-review.png`. Left: every box that the program really gives at 1000 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint. Right: Chromium's screenshot of the same page at the same width.* The command prints the three cards in the middle.

- **Right:** three boxes, 217.328125 wide, all at `y` 382.265625. In the picture every outline has its text or frame on the right.
- **Broken:** cards below each other, or an outline with nothing in its place on the right.

### 5. Grid: areas and a gallery

A header and a footer over both columns, a side bar of a fixed width, and cards that fill the rest.

```sh
target/release/page-engine boxes docs/walkthrough/pages/areas.html '.page > *' --width 700
```

![Outlines of a page with header, side bar, gallery and footer beside the same page in Chromium](docs/walkthrough/05-grid.png)

*File: `docs/walkthrough/05-grid.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** `header` and `footer` are 652 wide, `nav` is 160 wide, and `nav` and `main` have the same `y` and height. In the picture card two takes two columns.
- **Broken:** the side bar above the content, or two boxes that overlap.

### 6. The same page on a narrow screen

The style sheet has a rule for windows up to 600 pixels.

```sh
target/release/page-engine boxes docs/walkthrough/pages/areas.html '.page > *' --width 400
```

![The same page at 400 pixels: header, gallery, side bar and footer below each other](docs/walkthrough/06-narrow.png)

*File: `docs/walkthrough/06-narrow.png`. Left: every box that the program really gives at 400 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** all four boxes are 352 wide, and `nav` now stands below `main`: 442 against 82.
- **Broken:** `nav` is still 160 wide. Then the media rule is not followed.

### 7. Flexbox

```sh
target/release/page-engine boxes docs/walkthrough/pages/cards.html .card
```

![Outlines of three cards in a row beside the same page in Chromium](docs/walkthrough/07-flexbox.png)

*File: `docs/walkthrough/07-flexbox.png`. Left: every box that the program really gives at 1000 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** three cards in one row, 236.5, 447 and 236.5 wide and all 184 high, although their texts differ in length.
- **Broken:** cards of different heights, or a middle card as narrow as the others.

### 8. Tables

Cells over two rows and two columns, shared borders, and columns that take their width from the words.

```sh
target/release/page-engine boxes docs/walkthrough/pages/table.html th --width 700
```

![Outlines of a table with merged cells beside the same table in Chromium](docs/walkthrough/08-table.png)

*File: `docs/walkthrough/08-table.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint. Right: Chromium's screenshot of the same page at the same width.* Rows are boxes too, so a line also runs through the cells that cover two rows.

- **Right:** `Project` is 74 high, two rows of 37. `Checks` is 133.25 wide, which is `Right` and `Wrong` together.
- **Broken:** columns of equal width, or a sum that does not fit.

### 9. Floats, lists and text from the style sheet

```sh
target/release/page-engine boxes docs/walkthrough/pages/article.html 'aside, .drop' --width 700
```

![Outlines of an article with a floating box, a large first letter and a nested list beside the same page in Chromium](docs/walkthrough/09-floats.png)

*File: `docs/walkthrough/09-floats.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** `aside` ends at 676, the right edge of the text: 434 and 242. The paragraph in the picture is seven lines high, because the lines beside the floats are shorter.
- **Broken:** a paragraph that starts below the floating box, or a footer that overlaps it.

### 10. Form controls

They have the size Chromium gives them. You cannot type into them.

```sh
target/release/page-engine boxes docs/walkthrough/pages/form.html 'input, select, button' --width 700
```

![Outlines of text fields, a list, check boxes, buttons and a progress bar beside the same form in Chromium](docs/walkthrough/10-form.png)

*File: `docs/walkthrough/10-form.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** the first field is 153 by 21, and check boxes and radio buttons are 13 by 13. In the picture the two groups begin higher on the left, because the outline includes the title, and Chromium draws the frame through its middle.
- **Broken:** controls of width 0, or a button as wide as the page.

### 11. Web fonts

The test font Ahem draws each letter as a square. So a word of five letters at 40 pixels must be 200 wide, and you can check that in your head.

```sh
target/release/page-engine boxes docs/walkthrough/pages/font.html span
```

![Outlines of the same word in the web font and in Helvetica beside the page in Chromium](docs/walkthrough/11-font.png)

*File: `docs/walkthrough/11-font.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. The engine does not paint. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** the first box is exactly 200 by 40. The second has the same word in Helvetica and is 115.59375 wide.
- **Broken:** both boxes equally wide. Then the font file is not used.

### 12. Pipes

Any program can write HTML into it. Without a command and without a terminal it prints the text.

```sh
printf '<h1>Hi</h1><p>one<p>two <b>bold</b>' | target/release/page-engine text -
printf '<h1>Hi</h1><p>one<p>two <b>bold</b>' | target/release/page-engine boxes - p
target/release/page-engine docs/walkthrough/pages/table.html | cat
```

![HTML from standard input as text and as boxes, and a page printed through a pipe](docs/walkthrough/12-pipe.svg)

*File: `docs/walkthrough/12-pipe.svg`. A terminal 110 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** the paragraphs are closed although the HTML never closes them, and the third command prints the table.
- **Broken:** `one` and `two bold` on one line.

### 13. Many questions, one process

`serve` reads one JSON request per line and answers each with one line. The checks use it, and so can an agent. It ends when its input ends.

```sh
echo '{"kind": "tree", "input": "<p>one<p>two"}' | target/release/page-engine serve docs/walkthrough/pages
echo '{"kind": "url", "input": "../b c?q", "base": "https://a.example/x/y/z"}' | target/release/page-engine serve docs/walkthrough/pages
echo '{"kind": "boxes", "page": "font.html", "width": 700, "height": 800}' | target/release/page-engine serve docs/walkthrough/pages | cut -c 1-300
printf '%s\n' 'no json' '{"kind": "url", "input": "x", "base": "https://a.example/"}' | target/release/page-engine serve docs/walkthrough/pages
```

![A tree, an address, the start of a list of boxes, and an error followed by one more address, each as one line of JSON](docs/walkthrough/13-serve.svg)

*File: `docs/walkthrough/13-serve.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** one line for each request. The last command sends two: the bad line gets an `error`, and the good one after it still gets its answer.
- **Broken:** no answer, or a stack trace. The kinds are `tokens`, `tree`, `url`, `style` and `boxes`.

### 14. Mistakes get one clear line

```sh
target/release/page-engine text tmp/nothere.html; echo "exit $?"
target/release/page-engine text example.com/a.html; echo "exit $?"
target/release/page-engine text https://sqlite.org/nothere.html | head -n 1
target/release/page-engine boxes docs/walkthrough/pages/cards.html h5; echo "exit $?"
target/release/page-engine boxes docs/walkthrough/pages/cards.html 'h1,,h2'; echo "exit $?"
target/release/page-engine text --colour docs/walkthrough/pages/cards.html; echo "exit $?"
target/release/page-engine text docs/walkthrough/pages/cards.html --width 0; echo "exit $?"
```

![Seven mistakes, each with one line of answer and its exit code](docs/walkthrough/14-errors.svg)

*File: `docs/walkthrough/14-errors.svg`. A terminal 110 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** exit 2 for what cannot be done and exit 1 for a selector that finds nothing. A page with status 404 is shown, with a note.
- **Broken:** an empty answer with exit 0, or several lines of internals.

### 15. A page in the pane: not built

This is the main thing that is missing. The program still says that it comes later, but nobody builds it in this run.

```sh
target/release/page-engine docs/walkthrough/pages/cards.html; echo "exit $?"
target/release/page-engine --help
```

![The program says that the view in the pane comes later, and then prints its help](docs/walkthrough/15-pane.svg)

*File: `docs/walkthrough/15-pane.svg`. A terminal 100 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** it says that the view in the pane comes later, and exits with 2.
- **Broken:** it hangs or leaves the terminal in a strange state.

### 16. The look, the borrowing rule and the count

These need only `python3`.

```sh
make -C page-engine lint
make -C page-engine count
make -C page-engine look
```

![No forbidden dependency, the commits by kind, and the colours of the project](docs/walkthrough/16-look.svg)

*File: `docs/walkthrough/16-look.svg`. A terminal 100 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** `nothing forbidden`, and at the end `the look is right`. The numbers of commits grow with the run.
- **Broken:** a name from `FORBIDDEN.md`, or a line about a colour that is not ours. Only you can judge whether it looks good in your pane.

### 17. Compare a page with Chromium

From here on you need the Python and the data from "Set up", which are on this Mac. Compare opens the same bytes in Chromium and in our engine and names every box that differs by more than 2 pixels. The first run starts a browser that nobody sees.

```sh
make -C page-engine compare PAGE=https://sqlite.org/lang_select.html
make -C page-engine compare PAGE=.github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html ALL=1
```

![Every box of the live SQLite page and of the review report equals Chromium](docs/walkthrough/17-compare.svg)

*File: `docs/walkthrough/17-compare.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** `every box right`. Both together take about 10 seconds. The first run saves the web page in `tmp/saved`, and every later run judges that copy. It is there already, from 25 December. To judge the page as it is today, delete that folder first. The number of boxes may then change.
- **Broken:** a list of boxes with what is wrong, such as `height +18`. Boxes that are only a part of a line of text are not counted.

### 18. The same question to Firefox

How hard is it to equal Chromium? Firefox does not on this page. Run it twice, because the first run after Firefox starts may give other numbers: 41 of 298 in three of four tries, and 176 in one. The runs after it all gave 176. Nobody has looked into the cause.

```sh
make -C page-engine compare PAGE=https://sqlite.org/lang_select.html ENGINE=firefox
```

![Firefox differs from Chromium in 122 of 298 boxes of the same page](docs/walkthrough/18-firefox.svg)

*File: `docs/walkthrough/18-firefox.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** a list of boxes, worst first, under a title that does not name Firefox, and a last line with the count: 176 of 298 from the second run on. Mostly the lines have another height. `ALL=1` prints the whole list.
- **Broken:** no list at all. That means that the command compares Chromium with itself.

### 19. Run the checks of the parser

8,797 published cases and the trees of real pages, in about 20 seconds.

```sh
make -C page-engine test SETS=tokens,tree
```

![The tokenizer passes 6,817 of 6,824 cases and the tree builder 1,963 of 1,973](docs/walkthrough/19-test.svg)

*File: `docs/walkthrough/19-test.svg`. A terminal 100 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** three lines that start with `right`, and `nothing is lost`.
- **Broken:** a line that starts with `wrong`, or a list of names under `lost`.

### 20. The score of the layout

8,435 published layout checks. `make -C page-engine score` counts and does not fail. It keeps its last results, so it answers at once here. It runs a set again only after the program or the suite changes.

```sh
make -C page-engine score SETS=tokens,tree,url,layout
```

![The counts of all sets, layout at 7,810 of 8,435, and 23 checks that are lost](docs/walkthrough/20-score.svg)

*File: `docs/walkthrough/20-score.svg`. A terminal 110 columns wide. A rendering of the program's real output and not a photograph of a window. The shader of ph is not in it.*

- **Right:** the total of the layout is far above the floors printed below it. Version 1 needs 7,182 together with the held files, which only the run itself counts. 23 checks count as lost, because they passed while less was built: 16 are masonry, and 7 are about baselines and balance. `make -C page-engine score SETS=layout ALL=1` names them.
- **Broken:** a total below the one in the picture, or more than 23 lost checks.

## Try it on your own things

The first line copies a report of this repository to `tmp/walkthrough/mine.html`, so that the block works as it is. For a report of your own, put its absolute path in the place of that file and leave out the first line.

```sh
mkdir -p tmp/walkthrough && cp .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html tmp/walkthrough/mine.html
target/release/page-engine boxes tmp/walkthrough/mine.html 'h1, h2'
target/release/page-engine text tmp/walkthrough/mine.html | less
```

- **What it reads:** the file, and the style sheets, fonts and pictures that it names. A local page may name files on the web, and then `curl` fetches them, as a browser would. It sends no cookies and does not read your `.curlrc`.
- **What it writes:** nothing. There is nothing to undo.

To judge the layout of your page, compare it with Chromium, and draw its boxes:

```sh
mkdir -p tmp/walkthrough && cp .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html tmp/walkthrough/mine.html
make -C page-engine compare PAGE=tmp/walkthrough/mine.html
tmp/venv/bin/python docs/walkthrough/render.py boxes tmp/walkthrough/mine.png tmp/walkthrough/mine.html 1000
open tmp/walkthrough/mine.png
```

After `PAGE=` write the whole path or `$HOME`, and not `~`, which the shell leaves as it is there. These write only into `tmp`. For an address, `compare` keeps a copy of the page in `tmp/saved`. To undo it, delete that folder and `tmp/walkthrough`. `make -C page-engine stop-browsers` stops the two hidden browsers at once; they also stop after 20 minutes without use.

**Never tried:** your own reports, notes and repositories, and any page behind a login. It has no logins, and an address with a password in it is refused. It has been tried on 24 saved pages of documentation, on the three reports in the repository, on the pages of this tour and on published tests.

## What is not there

- **The pane.** It is not built. No page is drawn, in ph or anywhere else. With it are missing: painting, colours and pictures, scrolling, search with `/`, following links with `f` and going back with `H`.
- **Two kinds of grid:** subgrid, and masonry, which the standard calls grid lanes.
- **Text:** automatic hyphens, columns, `::first-letter` and `::first-line`, line breaks inside Thai words, and the order of words in right-to-left lines.
- **Styles:** `@container`, `@scope`, animations and `zoom`.
- **Left out on purpose:** scripts, cookies, logins, sending forms, video. A page that builds itself with scripts stays empty or half empty, and the program does not say why. `text` shows only the words in the HTML, often just a line that asks you to turn on scripts.
- `text` prints the words of a link and not its address.
- `compare` always uses a window of 1000 by 800. The pictures at 700 and 400 pixels were judged by eye.
- It runs on macOS only, because it uses its fonts.

**Only you can judge** whether the text view is pleasant to read, whether the JSON is what your agents want, and how the purple looks under ph's shader. No picture here shows the shader.

## If something looks wrong

The checks are in `suite/`. This one command runs them all:

```sh
make -C page-engine test
```

It takes about six minutes, and **the final run of 25 December ended with an error, for known reasons**. So read `REPORT.md` first: its table under "The checks" says what is red and what is known about it. For one page, `make -C page-engine compare PAGE=...` is quicker and names the boxes that are wrong.

For the short sets the same holds: `make -C page-engine test SETS=tokens,tree` is green, and `SETS=url` and `SETS=text` end with an error for reasons that are written down. In the code, start at `src/main.rs`, and then `src/layout/` for boxes or `src/load.rs` for pages that do not open.
