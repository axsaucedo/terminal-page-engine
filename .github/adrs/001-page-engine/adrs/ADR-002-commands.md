# ADR-002: what the program offers

Status: accepted on 2026-12-24.

| Command | What it does |
|---|---|
| `page-engine PAGE` | opens the page in the pane; prints the text view if the output is no terminal |
| `page-engine text PAGE` | the page as plain text in reading order |
| `page-engine boxes PAGE SELECTOR` | position and size of every match as JSON |
| `page-engine serve ROOT` | answers the test runners: one JSON request per line in, one line out. The request holds a `kind`: tokens, tree, url, style or boxes. The last two name a page, width and height |

`make compare PAGE=...` and `make score` belong to the repository and not to the program, so the program never starts a browser. Compare saves an address once and gives the same bytes to both engines, with scripts off.

## The ordinary cases

| Case | Rule |
|---|---|
| Exit codes | 0 done, 1 nothing matched, 2 could not do it. Errors are one line on stderr, and stdout stays empty |
| No arguments, `--help`, `--version` | usage; no arguments exits 2 |
| Missing file, folder, unreadable file | exit 2 with the path |
| `example.com` without a scheme, and no such file | exit 2, and suggest `https://example.com` |
| `-` as PAGE | HTML from standard input |
| `file://` address, `page.html#part`, spaces in the name | all work; `#part` scrolls there; an existing file with `#` in its name wins |
| Empty file | an empty page, exit 0 |
| Picture, PDF or other type | exit 2 and name the type; `text/plain` is shown as `pre` |
| `page-engine text PAGE \| head` | ends quietly |
| `--width N`, `--height N` | the viewport for `text` and `boxes`, default 1000 by 800; options may stand before or after PAGE |
| Selector matches nothing | `[]` and exit 1 |
| Selector is invalid or not supported | exit 2 and name the part, never `[]` |
| Selector matches many, or is a list `h1, h2` | all, in document order, each once |
| Matched but not displayed | listed with `"box": null` |
| Redirect | followed; the address after it is the base for links and files |
| Error page such as a 404 | shown, with its status on stderr or in the status line, exit 0 |
| Failed connection or time limit | exit 2 |
| Missing style sheet or picture | a warning, and the page is still shown |

**A box** has `tag`, `id`, `class`, the first 80 characters of its text, and `box` with `x`, `y`, `width` and `height` in CSS pixels from the top left of the document, after transforms. An inline element over several lines gives the rectangle around all of them. Each object stands on one line inside the array, so `head` and `grep` work.

## The pane

The page is drawn into strips 8 rows high. Each goes out once as a file, and placeholder characters say where it is. The program asks the terminal first. Without pictures it shows the text view with the same keys.

Keys: `j` `k` and arrows by line, space and `b` by page, `g` `G` to the ends, `/` `n` `N` to search, `f` to put a letter on each link and follow it, `H` back to the page before and its scroll position, `q` quit. A link that cannot be opened, such as `mailto:`, or a load that fails, says so in the status line and the page stays. A change of size lays the page out again and keeps the first visible element in place.

The page keeps the colours a browser gives it. The status line, search and link marks are neon, with none down the sides, because ph's shader would then search the whole picture. Movement takes 200 ms. The status line says if the page has scripts, forms or video, which version 1 does not run.
