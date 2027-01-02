# Walkthrough

A tour of everything that works, in 20 steps, with pictures of the real program. To see a page drawn, go to [step 15](#15-see-a-page-in-the-terminal) first. The other steps show what stands behind it: the text, the boxes and the checks. What is known to be wrong is in [adrs/checks.md](adrs/checks.md#what-is-red).

## What it is

page-engine is a small browser engine for static pages, written from nothing in Rust. It reads HTML and CSS, works out where every box and every line of text goes, and shows the page in the terminal, or answers with the text or with the boxes as JSON. It is for you, reading a report or a documentation page beside your agents, and for the agents, which can ask where something stands without starting a browser. It is checked against the published tests of the web standards and against Chromium, which runs live beside it.

## How it is built

![The parts of page-engine. A page goes through load.rs, parse, style and layout, and the viewer and the commands text, boxes and serve read the results. The suite asks serve.](docs/walkthrough/00-architecture.svg)

*File: `docs/walkthrough/00-architecture.svg`. Drawn by `docs/walkthrough/render.py diagram`.*

A page goes through a straight line of steps: bytes to a tree, tree to styles, styles to boxes, boxes to pixels. Each step reads the results before it and changes none of them. The whole page is laid out again each time, and nothing is kept between two runs.

The program uses no crates. It asks macOS for fonts, glyph widths and picture decoding, all in `src/mac.rs`, and calls `curl` for pages from the web. Only the viewer writes files: the pictures for the terminal, which it removes at the end.

The checks are Python in `suite/` and not part of the program. They compare its answers with published tests and with Chromium. The list of what passes is in `suite/passed/`, and everything temporary is in `tmp/`.

Left out on purpose: scripts, cookies, logins and sending forms.

## Set up

Every command here runs in the root folder of a clone. No block needs the one before it, only the built program.

Already needed: macOS, git, make, curl and Rust with `cargo` (tried with 1.95). `python3` is needed from step 16 on.

```sh
git clone https://github.com/axsaucedo/terminal-page-engine
cd terminal-page-engine
make build
```

The build takes about a minute. **This is enough for steps 1 to 16.**

Steps 17 to 20 compare with real browsers. They need Python with Playwright in `tmp/venv`, and the test data in `tmp/data`. This makes both, and fetches about 350 MB of published tests and two browsers:

```sh
make setup
```

## Feature tour

The titles and names in our own output turn from purple to blue to pink. In a pane of phactory (`ph`), a terminal multiplexer, they have one purple instead, `#b82cff`, which its shader lights up. No picture here shows that. Text and JSON from a page have no colours. Steps 4 to 11 print JSON, and the picture there shows what the numbers mean.

### 1. Read a live page as text

```sh
target/release/page-engine text https://sqlite.org/lang_select.html | head -n 8
```

![The first eight lines of the SQLite page about SELECT as plain text](docs/walkthrough/01-text.svg)

*File: `docs/walkthrough/01-text.svg`. A terminal 100 columns wide. A rendering of the program's real output and not a photograph of a window. Taken on 27 December 2026, since it asks a page of the web.*

- **Right:** the words of the page as it is today, in reading order, after about three seconds. Without `head` you get all of it, and `| less` works too.
- **Broken:** tags, style rules or scripts between the words, or menus that a browser hides.

### 2. Ask where something stands

This is what an agent uses. It gets the place and size of every match in pixels, without a browser.

```sh
target/release/page-engine boxes https://sqlite.org/lang_select.html h1 | head -n 4
```

![Three headings of the SQLite page as JSON, each with its box](docs/walkthrough/02-boxes.svg)

*File: `docs/walkthrough/02-boxes.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window. Taken on 27 December 2026, since it asks a page of the web.*

- **Right:** one JSON object for each heading, on a line of its own. Each `y` is larger than the one before, and the widths are 984, which is 1000 less the margins.
- **Broken:** boxes of width 0, or two headings at the same `y`. Step 17 judges the numbers.

### 3. Read a report with a table

```sh
target/release/page-engine text .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-tests.html
```

![A test report as text, with its table separated by tabs](docs/walkthrough/03-report.svg)

*File: `docs/walkthrough/03-report.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window.*

- **Right:** the cells of a row stand on one line with a tab between them, so the table can be pasted into a sheet.
- **Broken:** cells of one row on several lines, or a row that runs into the next one. Long rows wrap in a narrow pane, and that is only the terminal.

### 4. See the layout of a whole report

The page has a header, a side bar and three cards, on grid.

```sh
target/release/page-engine boxes .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html .box
```

![Outlines of the 38 boxes of a review report beside the same page in Chromium](docs/walkthrough/04-review.png)

*File: `docs/walkthrough/04-review.png`. Left: every box that the program really gives at 1000 pixels, drawn as outlines by `docs/walkthrough/render.py`. Right: Chromium's screenshot of the same page at the same width.* The command prints the three cards in the middle.

- **Right:** three boxes, 217.328125 wide, all at `y` 382.265625. In the picture every outline has its text or frame on the right.
- **Broken:** cards below each other, or an outline with nothing in its place on the right.

### 5. Grid: areas and a gallery

A header and a footer over both columns, a side bar of a fixed width, and cards that fill the rest.

```sh
target/release/page-engine boxes docs/walkthrough/pages/areas.html '.page > *' --width 700
```

![Outlines of a page with header, side bar, gallery and footer beside the same page in Chromium](docs/walkthrough/05-grid.png)

*File: `docs/walkthrough/05-grid.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** `header` and `footer` are 652 wide, `nav` is 160 wide, and `nav` and `main` have the same `y` and height. In the picture card two takes two columns.
- **Broken:** the side bar above the content, or two boxes that overlap.

### 6. The same page on a narrow screen

The style sheet has a rule for windows up to 600 pixels.

```sh
target/release/page-engine boxes docs/walkthrough/pages/areas.html '.page > *' --width 400
```

![The same page at 400 pixels: header, gallery, side bar and footer below each other](docs/walkthrough/06-narrow.png)

*File: `docs/walkthrough/06-narrow.png`. Left: every box that the program really gives at 400 pixels, drawn as outlines by `docs/walkthrough/render.py`. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** all four boxes are 352 wide, and `nav` now stands below `main`: 442 against 82.
- **Broken:** `nav` is still 160 wide. Then the media rule is not followed.

### 7. Flexbox

```sh
target/release/page-engine boxes docs/walkthrough/pages/cards.html .card
```

![Outlines of three cards in a row beside the same page in Chromium](docs/walkthrough/07-flexbox.png)

*File: `docs/walkthrough/07-flexbox.png`. Left: every box that the program really gives at 1000 pixels, drawn as outlines by `docs/walkthrough/render.py`. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** three cards in one row, 236.5, 447 and 236.5 wide and all 184 high, although their texts differ in length.
- **Broken:** cards of different heights, or a middle card as narrow as the others.

### 8. Tables

Cells over two rows and two columns, shared borders, and columns that take their width from the words.

```sh
target/release/page-engine boxes docs/walkthrough/pages/table.html th --width 700
```

![Outlines of a table with merged cells beside the same table in Chromium](docs/walkthrough/08-table.png)

*File: `docs/walkthrough/08-table.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. Right: Chromium's screenshot of the same page at the same width.* Rows are boxes too, so a line also runs through the cells that cover two rows.

- **Right:** `Project` is 74 high, two rows of 37. `Checks` is 133.25 wide, which is `Right` and `Wrong` together.
- **Broken:** columns of equal width, or a sum that does not fit.

### 9. Floats, lists and text from the style sheet

```sh
target/release/page-engine boxes docs/walkthrough/pages/article.html 'aside, .drop' --width 700
```

![Outlines of an article with a floating box, a large first letter and a nested list beside the same page in Chromium](docs/walkthrough/09-floats.png)

*File: `docs/walkthrough/09-floats.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** `aside` ends at 676, the right edge of the text: 434 and 242. The paragraph in the picture is seven lines high, because the lines beside the floats are shorter.
- **Broken:** a paragraph that starts below the floating box, or a footer that overlaps it.

### 10. Form controls

They have the size Chromium gives them. You cannot type into them.

```sh
target/release/page-engine boxes docs/walkthrough/pages/form.html 'input, select, button' --width 700
```

![Outlines of text fields, a list, check boxes, buttons and a progress bar beside the same form in Chromium](docs/walkthrough/10-form.png)

*File: `docs/walkthrough/10-form.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. Right: Chromium's screenshot of the same page at the same width.*

- **Right:** the first field is 153 by 21, and check boxes and radio buttons are 13 by 13. In the picture the two groups begin higher on the left, because the outline includes the title, and Chromium draws the frame through its middle.
- **Broken:** controls of width 0, or a button as wide as the page.

### 11. Web fonts

The test font Ahem draws each letter as a square. So a word of five letters at 40 pixels must be 200 wide, and you can check that in your head.

```sh
target/release/page-engine boxes docs/walkthrough/pages/font.html span
```

![Outlines of the same word in the web font and in Helvetica beside the page in Chromium](docs/walkthrough/11-font.png)

*File: `docs/walkthrough/11-font.png`. Left: every box that the program really gives at 700 pixels, drawn as outlines by `docs/walkthrough/render.py`. Right: Chromium's screenshot of the same page at the same width.*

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

*File: `docs/walkthrough/12-pipe.svg`. A terminal 110 columns wide. A rendering of the program's real output and not a photograph of a window.*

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

*File: `docs/walkthrough/13-serve.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window.*

- **Right:** one line for each request. The last command sends two: the bad line gets an `error`, and the good one after it still gets its answer.
- **Broken:** no answer, or a stack trace. The kinds are `tokens`, `tree`, `url`, `style` and `boxes`.

### 14. Mistakes get one clear line

```sh
target/release/page-engine text tmp/nothere.html; echo "exit $?"
target/release/page-engine text example.invalid/a.html; echo "exit $?"
target/release/page-engine text https://sqlite.org/nothere.html | head -n 1
target/release/page-engine boxes docs/walkthrough/pages/cards.html h5; echo "exit $?"
target/release/page-engine boxes docs/walkthrough/pages/cards.html 'h1,,h2'; echo "exit $?"
target/release/page-engine text --colour docs/walkthrough/pages/cards.html; echo "exit $?"
target/release/page-engine text docs/walkthrough/pages/cards.html --width 0; echo "exit $?"
```

![Seven mistakes, each with one line of answer and its exit code](docs/walkthrough/14-errors.svg)

*File: `docs/walkthrough/14-errors.svg`. A terminal 110 columns wide. A rendering of the program's real output and not a photograph of a window. Taken on 2 January 2027, since it asks a page of the web.*

- **Right:** exit 2 for what cannot be done and exit 1 for a selector that finds nothing. A page with status 404 is shown, with a note.
- **Broken:** an empty answer with exit 0, or several lines of internals.

### 15. See a page in the terminal

This needs a terminal that shows pictures by characters, such as Ghostty or kitty. In any other terminal you see the text of the page, with the same keys.

```sh
target/release/page-engine suite/looks/cards.html
```

![A page with three cards, and a letter on each link](docs/viewer.png)

*File: `docs/viewer.png`. What the viewer sends to a terminal of 96 columns, after `f` was pressed. Drawn by `make film`.*

Press `f` and then `a` to open the first link, `j` and `k` to scroll, `/` to search, `H` to go back and `q` to quit. `target/release/page-engine --help` lists all keys.

- **Right:** the page in its own colours, and after `q` the terminal as it was before.
- **Broken:** strange characters in place of the page, or a prompt that does not show what you type.

### 16. The look, the borrowing rule and the count

These need only `python3`.

```sh
make lint
make count
make look
```

![No forbidden dependency, the commits by kind, and the colours of the project](docs/walkthrough/16-look.svg)

*File: `docs/walkthrough/16-look.svg`. A terminal 100 columns wide. A rendering of the program's real output and not a photograph of a window.*

- **Right:** `nothing forbidden`, and at the end `the look is right`. The numbers of commits grow with the project.
- **Broken:** a name from `FORBIDDEN.md`, or a line about a colour that is not ours.

### 17. Compare a page with Chromium

From here on you need the Python and the data from "Set up". Compare opens the same bytes in Chromium and in our engine and names every box that differs by more than 2 pixels. The first run starts a browser that nobody sees.

```sh
make compare PAGE=https://sqlite.org/lang_select.html
make compare PAGE=.github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html ALL=1
```

![Every box of the live SQLite page and of the review report equals Chromium](docs/walkthrough/17-compare.svg)

*File: `docs/walkthrough/17-compare.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window.*

- **Right:** `every box right`. Both together take about 10 seconds. The first run saves the web page in `tmp/saved`, and every later run judges that copy. To judge the page as it is today, delete that folder first. The number of boxes may then change.
- **Broken:** a list of boxes with what is wrong, such as `height +18`. Boxes that are only a part of a line of text are not counted.

### 18. The same question to Firefox

How hard is it to equal Chromium? Firefox does not on this page. Run it twice, because the first run after Firefox starts may give other numbers: 41 of 298 in three of four tries, and 176 in one. The runs after it all gave 176. Nobody has looked into the cause.

```sh
make compare PAGE=https://sqlite.org/lang_select.html ENGINE=firefox
```

![Firefox differs from Chromium in 122 of 298 boxes of the same page](docs/walkthrough/18-firefox.svg)

*File: `docs/walkthrough/18-firefox.svg`. A terminal 120 columns wide. A rendering of the program's real output and not a photograph of a window.*

- **Right:** a list of boxes, worst first, under a title that does not name Firefox, and a last line with the count: 176 of 298 from the second run on. Mostly the lines have another height. `ALL=1` prints the whole list.
- **Broken:** no list at all. That means that the command compares Chromium with itself.

### 19. Run the checks of the parser

8,797 published cases and the trees of real pages, in about 20 seconds.

```sh
make test SETS=tokens,tree
```

![The tokenizer passes 6,817 of 6,824 cases and the tree builder 1,963 of 1,973](docs/walkthrough/19-test.svg)

*File: `docs/walkthrough/19-test.svg`. A terminal 100 columns wide. A rendering of the program's real output and not a photograph of a window.*

- **Right:** three lines that start with `right`, and `nothing is lost`.
- **Broken:** a line that starts with `wrong`, or a list of names under `lost`.

### 20. The score of the layout

8,435 published layout checks. `make score` counts and does not fail. It keeps its last results and runs a set again only after the program or the suite changes. The first run takes about ten seconds.

```sh
make score SETS=tokens,tree,url,layout
```

![The counts of all sets, layout at 7,812 of 8,435, and 23 checks that are lost](docs/walkthrough/20-score.svg)

*File: `docs/walkthrough/20-score.svg`. A terminal 110 columns wide. A rendering of the program's real output and not a photograph of a window.*

- **Right:** the total of the layout is far above the floors printed below it. Version 1 needs 7,182 together with the held files, which this command does not count. 23 checks count as lost, because they passed while less was built: 16 are masonry, and 7 are about baselines and balance. `make score SETS=layout ALL=1` names them.
- **Broken:** a total below the one in the picture, or more than 23 lost checks.

## Try it on your own things

The first line copies a report of this repository to `tmp/walkthrough/mine.html`, so that the block works as it is. For a report of your own, put its path in the place of that file and leave out the first line.

```sh
mkdir -p tmp/walkthrough && cp .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html tmp/walkthrough/mine.html
target/release/page-engine boxes tmp/walkthrough/mine.html 'h1, h2'
target/release/page-engine text tmp/walkthrough/mine.html | less
```

- **What it reads:** the file, and the style sheets, fonts and pictures that it names. A local page may name files on the web, and then `curl` fetches them, as a browser would. It sends no cookies and does not read your `.curlrc`.
- **What it writes:** nothing. The viewer keeps its pictures in a temporary folder and removes it at the end.

To judge the layout of your page, compare it with Chromium, and draw its boxes:

```sh
mkdir -p tmp/walkthrough && cp .github/adrs/001-page-engine/research/spikes/real-pages/reports/report-review.html tmp/walkthrough/mine.html
make compare PAGE=tmp/walkthrough/mine.html
tmp/venv/bin/python docs/walkthrough/render.py boxes tmp/walkthrough/mine.png tmp/walkthrough/mine.html 1000
open tmp/walkthrough/mine.png
```

After `PAGE=` write `$HOME` and not `~`, which the shell leaves as it is there. These write only into `tmp`. For an address, `compare` keeps a copy of the page in `tmp/saved`. To undo it, delete that folder and `tmp/walkthrough`. `make stop-browsers` stops the two hidden browsers at once; they also stop after 20 minutes without use.

**Never tried:** your own reports, notes and repositories, and any page behind a login. It has no logins, and an address with a password in it is refused. It has been tried on 24 saved pages of documentation, on the three reports in the repository, on the pages of this tour and on published tests.

## What is not there

- **In the viewer:** anything from the web, SVG pictures, and fields that you can fill in.
- **Two kinds of grid:** subgrid, and masonry, which the standard calls grid lanes.
- **Text:** automatic hyphens, columns, `::first-letter` and `::first-line`, line breaks inside Thai words, and the order of words in right-to-left lines.
- **Styles:** `@container`, `@scope`, animations and `zoom`.
- **Left out on purpose:** scripts, cookies, logins, sending forms, video. A page that builds itself with scripts stays empty or half empty. The last line of the viewer then says `script`. `text` shows only the words in the HTML, often just a line that asks you to turn on scripts.
- `text` prints the words of a link and not its address.
- `compare` always uses a window of 1000 by 800. The pictures at 700 and 400 pixels were judged by eye.
- It runs on macOS only, because it uses its fonts.

## If something looks wrong

The checks are in `suite/`. This one command runs them all:

```sh
make test
```

It takes from six to over twenty minutes, as busy as the machine is, and **it ends with an error, for known reasons**. [adrs/checks.md](adrs/checks.md#what-is-red) says what is red and why. For one page, `make compare PAGE=...` is quicker and names the boxes that are wrong. `make test SETS=tokens,tree` is short and green.

In the code, start at `src/main.rs`, and then `src/layout/` for boxes or `src/load.rs` for pages that do not open.
