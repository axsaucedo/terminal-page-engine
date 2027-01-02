# Commands

Scope: `src/main.rs`, `src/pane.rs`, `src/term.rs`, `src/boxes.rs`, `src/serve.rs`, `src/json.rs`

What a person or an agent can ask of the program. `page-engine --help` prints the same list. `make compare` and `make score` belong to the repository and not to the program, so the program never starts a browser.

| Command | What it does |
|---|---|
| `page-engine text PAGE` | the page as plain text in reading order |
| `page-engine boxes PAGE SELECTOR` | position and size of every match as JSON |
| `page-engine serve ROOT` | one JSON request per line in, one line out |
| `page-engine PAGE` | shows the page in the terminal, or prints its text if the output is no terminal |

PAGE is a file, an http, https or file address, or `-` for HTML from standard input. A name such as `example.com` that is no file is opened with https, and one of this Mac such as `localhost:8000` with http. `--width N` and `--height N` set the window, 1000 by 800 if not given.

## Exit codes say what happened

0 is done, 1 is a selector that matched nothing, 2 is something that could not be done. An error is one line on stderr, and stdout stays empty. An error page such as a 404 is shown, with a note on stderr and exit 0.

Why: a script can tell "nothing there" from "could not look" without reading words.

## Text is what a reader sees

`text` follows Chromium's `innerText`, and adds the words of folded parts, pictures, drawings, fields and buttons: no `script`, `style` or hidden words, an empty line between paragraphs, a tab between the cells of a table row. Control characters other than newline and tab are left out.

Why: a page must not be able to drive the terminal.

## A box is one line of JSON

Each match has `tag`, `id`, `class`, `text` with the first 80 characters of its content, where each run of white space is one space, and `box` with `x`, `y`, `width` and `height` in CSS pixels after transforms, from the top left of the page. `box` is `null` for an element that is not displayed. Each object stands on a line of its own inside the array, so `head` and `grep` work. Control characters are written as escapes, also those from U+007F to U+009F. An empty or invalid selector is exit 2 and never `[]`.

## Serve is for programs

`serve ROOT` answers requests of the kinds `tokens`, `tree`, `url`, `style`, `boxes` and `paint`. A bad line or a page that breaks the engine gets `{"error": "..."}` and the next line is still answered. The end of input ends it with exit 0. The exact form of each request is at the top of the runners in `suite/`, which are its main user.

## The viewer draws strips and needs a terminal that shows pictures

The page is laid out as wide as the window and painted into pictures 8 rows high. Each goes out once, by the kitty graphics protocol, and placeholder characters say where it stands. The program asks the terminal first what it can show. Without pictures it shows the text of the page with the same keys. `--help` lists the keys.

- A change of size lays the page out again and keeps the place. A key that is pressed during a movement counts from where the movement goes.
- While a page from the web loads, the last line says so, and `q` leaves. The page is drawn without its pictures and fonts, and after 600 ms also without its style sheets. It is laid out again when they are there, in its place, and the last line counts what is still loading.
- Fixed and sticky boxes are painted once, where they stand at the top of the page, because each strip is sent once.
- The last line shows the title, errors, what is typed in a search, and what is left out: `script`, `form`, `video`, `canvas`, `frame`, `drawing`, the number of missing files, and `hidden parts shown` for a page that would be almost blank without its scripts.
- `q`, control-C, a signal and a panic all put the terminal back as it was and remove the picture files.

## The viewer takes nothing from the web

A page from this Mac loads no style sheet, font or picture over http or https. Each counts as missing. A link to the web is not opened, and the last line shows its address. An address that is typed as PAGE is opened. `text` and `boxes` load as a browser does.

## The look of our own output

What the repository prints around a page, such as tables of the score, follows `suite/look.py`: purple, blue and hot pink on a dark ground in a terminal, plain text in a pipe. In a pane of phactory, where `PH_PANE` is set, it uses the two colours that its shader lights up. Text and JSON from a page have no colours.
