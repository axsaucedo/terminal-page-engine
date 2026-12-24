# ADR-001: the engine

Status: accepted on 2026-12-24.

What turns a page into boxes and pixels.

**Own code, no crates.** Parser, style, layout and painting are ours, in Rust. From outside come Core Text for glyphs, widths and font metrics, ImageIO for decoding pictures, CoreFoundation for rare encodings, the system calls for raw terminal mode and window size, and the `curl` program. All these calls stand in one file, the only one with `unsafe`. Building the hard part is the point of the project, and with no crates nothing can sneak in.

**A straight line of steps.** Bytes to tree, tree to styles, styles to boxes, boxes to pixels. Plain functions and data. Each step reads the results before it and changes none of them. A page is laid out whole each time, also after a resize.

**Directions from the first day.** Each box is laid out in its own inline and block directions. One small module holds the mapping. It is used in two places: when a parent reads the size or baseline of a child with another direction, and at the end for left and top. It covers `direction: rtl` for boxes. Reordering of mixed right-to-left text is not in version 1.

**Lengths** are `f32` pixels that always hold a whole number of 1/64 pixels, as Chromium reports them. They are snapped where a length is born: percentages, `fr` shares and `calc` round down, measured text widths round up. Sums are then exact up to 262,144 pixels, and positions are relative to the parent. Plain `f32` is not enough, because wrapping is all or nothing: three thirds of a width are often a hair more than the whole.

**One function lays out any box that starts its own formatting context.**

- In: for each axis the available space (a length, min-content or max-content), a forced size if the parent has set one, and the percentage basis or none; and the parent's writing mode.
- Out: size, first and last baseline or none, overflow size, placed children, and the absolute boxes still waiting for their containing block, each with its static position.
- Blocks inside one block formatting context are laid out by the block code itself, which passes floats and open margins along. Those never cross this interface.
- Minimum and maximum size are this same function with min-content or max-content space.

**Results are kept.** The key is every input above, and all results for a box stay until the page is done. Results are shared and never copied or changed. Without this, nested flexboxes and grids cost exponential time.

**Encodings.** The order is byte order mark, HTTP header, a `meta` anywhere in the head, then the guess. For a page from a server the guess is windows-1252. For a local file and standard input it is UTF-8 if the bytes are valid UTF-8, else windows-1252, as in Chromium. UTF-8, UTF-16 and windows-1252 are our own code.

**Hostile pages.**

- Safe Rust. At most 512 elements are open at once, as in Chromium; moving misnested tags can still make a tree up to 1,500 deep, so style and layout must expect that. Each page is laid out on its own thread with a large fixed stack, and a panic there is caught.
- The work limit is a count of layout calls, never time, so a busy machine changes no result. At the limit the program says so and exits 2. `serve` answers such a page, or one that panics, with `{"error": "..."}` and goes on.
- No scripts, cookies or forms.
- `/usr/bin/curl` runs with `-q` first, so that the owner's `.curlrc` is never read. Only http and https, also after a redirect. Limits: 10 seconds for each whole file, 10 redirects, and 20 MB after unpacking, which also holds for local files and standard input. Our own address parser writes the address, and curl gets `-g`, so brackets and braces are only characters. A body shorter than promised is a failed load. Addresses with a name or password in them are refused, because version 1 has no logins. `meta` refresh is not followed. All files of one page together get 30 seconds; what is missing then is a warning. `data:` addresses work for style sheets, pictures and fonts. The address stands after `--`.
- A page from the network never loads a local file. A local page may load from the network, as in a browser.
