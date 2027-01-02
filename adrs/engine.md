# Engine

Scope: `src/`, `Cargo.toml`, `FORBIDDEN.md`

The engine turns the bytes of a page into a tree, the tree into styles, the styles into boxes and the boxes into pixels. It is for static pages: no scripts, cookies, logins or forms. Chromium is the judge of its answers, so where a standard is silent or browsers differ it does what Chromium does.

## Own code, no crates

Parser, styles, layout and painting are written here, in Rust, and `Cargo.toml` has no dependencies. From outside come Core Text for glyphs, widths and font metrics, ImageIO for decoding pictures, CoreFoundation for the strings that these take and give, and the `curl` library of the system. All these calls stand in `src/mac.rs`, the only file with `unsafe`. `FORBIDDEN.md` lists the crates and system parts that may not be used, and `make lint` enforces it.

Why: building the hard part is the point of the project, and with no crates nothing can come in unseen.

## A straight line of steps

Bytes to tree (`src/load.rs`, `src/parse/`), tree to styles (`src/style/`), styles to boxes (`src/layout/`, `src/text/`), boxes to pixels (`src/paint/`). Plain functions and data. Each step reads the results before it and changes none of them. A page is laid out whole each time.

Why: nothing has to be kept in step with anything else, and every command reads the result it needs.

## Lengths are whole 64ths of a pixel

Lengths are `f32` pixels that always hold a whole number of 1/64 pixels, as Chromium reports them. They are snapped where a length is born: percentages, `fr` shares and `calc` round down, measured text widths round up.

Why: wrapping is all or nothing, and with plain `f32` three thirds of a width are often a hair more than the whole.

## Directions from the start

Each box is laid out in its own inline and block directions, and one module, `src/layout/geometry.rs`, maps them to left and top. This covers sideways text and `direction: rtl` for boxes. Words of right-to-left scripts are measured and broken into lines but not reordered inside a line.

## One function lays out any box that starts its own formatting context

It takes, for each axis, the available space (a length, min-content or max-content), a forced size if the parent set one, and the percentage basis. It gives back size, baselines, placed children and the absolute boxes that still wait for their containing block. Minimum and maximum sizes are the same function with min-content or max-content space. Blocks inside one block formatting context are laid out by the block code itself, which passes floats and open margins along.

Results are kept for the page, keyed by every input, and shared.

Why: without kept results, nested flexboxes and grids cost exponential time.

## What is not known is skipped, but never its words

- An unknown element shows its text. An unknown property is left out, and the line stands.
- What folds can be opened in the viewer, and `text` prints it.
- A mask that we cannot cut is left out, so that it covers nothing.
- A page that is almost blank without its scripts shows its hidden parts, and says so.
- Text that an animation fades in is there from the start.

Why: a reader who misses words cannot know it, and a plain page is still read.

## Styles

- The standard decides, and a published test counts as its reading. Where neither is clear, Chromium decides.
- `@supports` answers what we have and not what Chromium has, so that a page can take its own way out for a program without the feature. A few properties that change nothing on a still page count as known.
- Media features have fixed values, whatever the terminal is: a light screen, 1 pixel per CSS pixel, a fine pointer, no scripting.
- `src/style/default.css` is written from section 15 of the HTML standard. What that leaves out is measured from Chromium's computed values. No style sheet of a browser is read or copied.
- Not built: `@container`, `@scope`, animations, `zoom`, `margin-trim`, anchor positioning, subgrid, grid lanes, automatic hyphens, columns, ruby, `::first-letter` and `::first-line`. They are skipped as unknown rules or values.

## Text

Core Text gives glyphs, widths, metrics and fallback fonts. Lines break as UAX 14 says, and as Chromium where the two differ. `src/text/break_table.rs` is made by `suite/linebreaks.py` from the Unicode data. Web fonts are always waited for, whatever `font-display` says, but in the viewer they come in later.

## Painting

A scene is the list of all that is drawn, in its order, made once from the placed boxes. Any part of the page is painted from it. A shape becomes a mask, which says how much of each pixel it covers, and the mask is filled with a colour or a picture. SVG pictures, canvas and video are not painted: their words or their name stand in their place, if the page gives any.

## Files from the web

One thread has all connections, and the files of a page share them, at most 16 files at once and 6 connections to a server. Each file is fetched once, however often the page is laid out. The page itself has 30 seconds, and all of its files together have 30 more, and once more after a change of size.

Why: on a busy Mac a new connection takes up to 9 seconds, and a page such as an article of Wikipedia has 30 files. A second attempt beside a slow one doesn't help, since all of them wait at the same time.

## Encodings

The order is byte order mark, HTTP header, a `meta` in the head, then a guess: windows-1252 for a page from a server, and for a local file UTF-8 if the bytes are valid UTF-8. Old encodings other than windows-1252 are not read, and neither are web addresses in other letters or as bare numbers.

## Hostile pages

- Safe Rust outside `src/mac.rs`. Each page is laid out on its own thread with a large stack, and a panic there becomes one line of error.
- The work limit is a count of layout calls and never a time, so a busy machine changes no result. A grid has at most 10,000 tracks in each direction.
- A page has at most 500 imports of style sheets. The rest is left out, with a warning.
- Rules and at-rules of a style sheet count 500 blocks deep. What stands deeper is left out.
- Borders collapse in a table of at most 4 million places, rows times columns. In a larger one each cell draws its own.
- The `curl` library reads neither `.curlrc` nor `.netrc`. It gets only http and https, also after a redirect, and with limits on time, redirects and size. An address with a name or password in it is refused.
- A page from the network never loads a local file. A local page may load from the network for `text` and `boxes`, and never in the viewer.
