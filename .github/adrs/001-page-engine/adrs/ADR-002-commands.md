# ADR-002: what the program offers

Status: accepted on 2026-12-24.

| Command | What it does |
|---|---|
| `page-engine PAGE` | opens the page in the pane; prints the text view if the output is no terminal |
| `page-engine text PAGE` | the page as plain text in reading order |
| `page-engine boxes PAGE SELECTOR` | position and size of every match as JSON |
| `page-engine serve ROOT` | answers the test runners: one JSON request per line in, one line out. A bad line or an unknown kind gets `{"error": "..."}`, and the end of input ends it with exit 0. The request holds a `kind`: tokens, tree, url, style, boxes or paint. The last three name a page, width and height, and paint also a file for the raw pixels. The exact form is at the top of the runners in `suite/` |

`make compare PAGE=...` and `make score` belong to the repository and not to the program, so the program never starts a browser. Compare saves an address once and gives the same bytes to both engines, with scripts off.

## The ordinary cases

| Case | Rule |
|---|---|
| Exit codes | 0 done, 1 nothing matched, 2 could not do it. Errors are one line on stderr, and stdout stays empty |
| `--help`, `-h`, `--version` | on stdout, exit 0 |
| No arguments, or a command without what it needs | usage on stderr, exit 2 |
| Two pages, an unknown command or option, a missing, zero, negative or non-numeric size | exit 2 and name it |
| `--width=500` | the same as `--width 500`; the last one given counts; `--` ends the options |
| Missing file, folder, unreadable file | exit 2 with the path |
| `example.com/a.html` without a scheme, and no such file | exit 2, and suggest the whole address with `https://`, or `http://` for `localhost` and numeric addresses |
| A local name | taken literally: `%20` and `?` belong to it. In a `file://` address they have their usual meaning |
| No ending and no type, a named pipe, `<(command)` | HTML if it starts like HTML, else plain text |
| XHTML | read as HTML |
| `-` as PAGE | HTML from standard input |
| `file://` address, `page.html#part`, spaces in the name | all work; `#part` scrolls there; an existing file with `#` in its name wins |
| Empty file | an empty page, exit 0 |
| Picture, PDF, archive or other binary type | exit 2 and name the type by a word such as `pdf` or `png` |
| `text/plain`, Markdown, JSON, CSS and other text | shown as `pre` |
| Type, name and content disagree | a clear signature such as PNG or PDF wins, then the header, then the ending, then the content |
| A style sheet that a server does not call `text/css` | refused with a warning, except in quirks mode |
| `page-engine text PAGE \| head` | ends quietly |
| `--width N`, `--height N` | the viewport for `text` and `boxes`, default 1000 by 800; options may stand before or after PAGE |
| Selector matches nothing | `[]` and exit 1 |
| Selector is empty, invalid or not supported, such as `h1,,h2` | exit 2 and name the part, never `[]` |
| Selector matches many, or is a list `h1, h2` | all, in document order, each once |
| Matched but not displayed | listed with `"box": null` |
| Redirect | followed; the address after it is the base for links and files |
| Error page such as a 404 | shown, with its status on stderr or in the status line, exit 0 |
| Failed connection or time limit | exit 2 |
| Missing style sheet or picture | a warning on stderr that names it, and the page is still shown. `text` loads no pictures and does not warn about them |
| What `text` leaves out | `script`, `style`, `title`, `template`, comments, and control characters other than newline and tab, because a page must not drive the terminal. `noscript` is shown, since nothing runs scripts. `foo<b>bar</b>` stays one word |

**A box** has `tag`, `id` and `class` (`""` if missing), `text` with the first 80 characters of its `textContent`, where each run of HTML white space is one space and none is at the ends (a no-break space stays), and `box` with `x`, `y`, `width` and `height` in CSS pixels, after transforms. They count from the top left of the window before any scrolling, so a box that sticks out to the left has a negative `x`. `#part` in the address changes nothing for `boxes`. `box` is `null` for `display: none` and `contents`, and not for `visibility: hidden`. An inline element over several lines gives the rectangle around all of them. Each object stands on one line inside the array, so `head` and `grep` work.

## The pane

The page is drawn into strips 8 rows high. Each goes out once as a file, and placeholder characters say where it is. The program asks the terminal first. Without pictures it shows the text view with the same keys.

**Nothing from the web.** In the pane a page from this Mac loads no style sheet, font or picture over http or https. Each counts as missing, and the status line says how many were left out. A link to the web is not opened, whatever page it stands on: the status line shows its address. An address that is typed after `page-engine` is still opened, and `text` and `boxes` load as they always do.

**Links** open with `f` and the letters, or with a click of the mouse.

Keys: `j` `k` and arrows by line, space and `b` by page, `g` `G` to the ends, `/` `n` `N` to search, `f` to put a letter on each link and follow it, `H` back to the page before and its scroll position, `q` quit. A link that cannot be opened, such as `mailto:`, or a load that fails, says so in the status line and the page stays. A change of size lays the page out again and keeps the first visible element in place.

**Sizes.** The page is as wide as the window: columns times the width of a cell in pixels, divided by 2 if a cell is at least 24 pixels high, because then the screen has two pixels per point. A page that is wider is cut off at the right. A line is one row of cells, and a page of scrolling is the view less one row.

**Status line.** One row at the bottom: the title of the page, the HTTP status if it is an error, what is typed in a search, errors, and the words `script`, `form` and `video` for what the page has and we do not run. The next key clears an error. The title of the terminal window is the page's title without control characters, and the old one comes back at the end.

**Keys.** A key pressed during a movement counts from where the movement goes, and none is lost. Escape leaves `f` and `/`. Search ignores capitals, finds parts of words in the text that is shown, also across elements in one line, and goes round at the ends. The match on show is marked in neon. Link letters stand in cells at the start of each visible link. With more than 26 links all labels have the same length. Keys come from `/dev/tty` if the page comes from standard input.

**Fixed and sticky boxes** are painted once, where they stand at the top of the page, because each strip is sent once.

**Leaving.** `q`, control-C, SIGTERM and SIGHUP put the terminal back as it was and remove the picture files. So does a panic. `q` ends with exit 0, control-C with 130, and a signal with 128 and its number, as shells expect. For ph, each picture comes with its words, so that `ph read` works.

The page keeps the colours a browser gives it. The status line, search and link marks are neon, with none down the sides, because ph's shader would then search the whole picture. Movement takes 200 ms. A jump further than one window starts one window before its goal, because what lies between is not painted. The status line says if the page has scripts, forms or video, which version 1 does not run.
