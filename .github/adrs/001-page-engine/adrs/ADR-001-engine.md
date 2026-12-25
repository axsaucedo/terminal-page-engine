# ADR-001: the engine

Status: accepted on 2026-12-24.

What turns a page into boxes and pixels.

**Own code, no crates.** Parser, style, layout and painting are ours, in Rust. From outside come Core Text for glyphs, widths and font metrics, ImageIO for decoding pictures, CoreFoundation for rare encodings, the system calls for raw terminal mode and window size, and the `curl` program. All these calls stand in one file, the only one with `unsafe`. Building the hard part is the point of the project, and with no crates nothing can sneak in.

**A straight line of steps.** Bytes to tree, tree to styles, styles to boxes, boxes to pixels. Plain functions and data. Each step reads the results before it and changes none of them. A page is laid out whole each time, also after a resize.

**Directions from the first day.** Each box is laid out in its own inline and block directions. One small module holds the mapping. It is used in two places: when a parent reads the size or baseline of a child with another direction, and at the end for left and top. It covers `direction: rtl` for boxes. Reordering of mixed right-to-left text is not in version 1.

**Lengths** are `f32` pixels that always hold a whole number of 1/64 pixels, as Chromium reports them. They are snapped where a length is born: percentages, `fr` shares and `calc` round down, measured text widths round up. Sums are then exact up to 262,144 pixels, and positions are relative to the parent. Plain `f32` is not enough, because wrapping is all or nothing: three thirds of a width are often a hair more than the whole.

**Styles.**

- In version 1: selectors up to `:has()`, nesting, `@layer`, `@media`, `@supports`, `@import`, `@font-face`, `@namespace`, `@property`, `var()`, the math functions `calc`, `min`, `max` and `clamp`, and all colour notations with `color-mix()` and `light-dark()`. Not in version 1: `@container`, `@scope`, typed `attr()`, `if()`, animations and transitions. What is not in version 1 is skipped as an unknown rule or value.
- The standard decides, and a published test counts as its reading. Where neither speaks clearly or browsers differ, Chromium decides, because it is what the pages are judged by. This holds for layout too.
- `@supports` gives Chromium's answer, also for what comes in a later phase or never. A page then takes the same branch as in Chromium, and the two stay comparable.
- Media features have fixed values, whatever the terminal is: `screen`, 1 pixel per CSS pixel, 8 bit colour, light, no preference for motion or contrast, no forced colours, hover and a fine pointer, no scripting. An `em` in a media query is 16 pixels. The size is the viewport.
- Every link with an `href` is `:link`, and none is `:visited`. States that the markup sets, such as `:checked` and `:disabled`, follow it. `:hover`, `:focus`, `:active` and `:target` match nothing.
- The default style sheet is written by us from section 15 of the HTML standard. What that leaves out, such as the fonts of form controls, may be measured from Chromium's computed values. Its style sheet is not read or copied.
- `ex` and `ch` come from the real font, so Core Text gives font metrics from phase 3 on. A font that is not installed is skipped for them, and stays in the printed `font-family`.
- Computed values are printed as Chromium prints them, fonts in the order written and colours in Chromium's form for each notation.
- A style sheet's encoding is its byte order mark, the HTTP header, `@charset`, then the encoding of the page. The first titled sheet sets the preferred title, and sheets with another title do not count. A sheet that fails to load, or an `@import` that goes in a circle, is left out and the rest counts. A local style sheet needs no type. Under `serve ROOT` an address that starts with `/` begins at ROOT.
- The style of a pseudo-element never shows in the answer for its element. `serve` does not report pseudo-elements. They are judged through their boxes in phase 5b.

**One function lays out any box that starts its own formatting context.**

- In: for each axis the available space (a length, min-content or max-content), a forced size if the parent has set one, and the percentage basis or none; and the parent's writing mode.
- Out: size, first and last baseline or none, the end of what flows in the box, placed children, and the absolute boxes still waiting for their containing block, each with its static position: a point and the edge kept there on each axis. Overflow, sticky shifts and transforms are worked out in one pass after layout, because they need final places.
- Blocks inside one block formatting context are laid out by the block code itself, which passes floats and open margins along. Those never cross this interface.
- Minimum and maximum size are this same function with min-content or max-content space.

**Text.**

- Core Text gives glyphs, widths, metrics and fallback fonts. The generic families are those the text spike measured. `-apple-system` is unknown and the next name counts, as in Chromium. The `lang` attribute helps to choose a fallback font.
- With a normal line height a fallback font makes its line grow. With any other line height it does not. Kerning and ligatures are on, and letter spacing turns ligatures off. Bold that has no font of its own is drawn thicker and stays as wide.
- Lines break as UAX 14 says, and as Chromium where the two differ, such as in addresses.
- In version 1: soft hyphens, `text-wrap: balance` and `line-clamp`. Not in version 1: automatic hyphens, dictionary breaks for Thai and its neighbours, `::first-letter`, `::first-line`, columns, ruby, `text-wrap: pretty`, `text-box` and hanging punctuation.
- Words in right-to-left scripts are measured and broken into lines, so blocks have the right size. They are not reordered inside a line, so inline boxes in such a line may stand in the wrong place. Boxes and left-to-right words in an `rtl` block are placed from the right.
- An inline box reports 0 for its client and scroll sizes, `br` has an `offsetLeft` of 0, and `wbr` has no box.
- Web fonts are always waited for, whatever `font-display` says, up to the time limit of the page. A picture that is missing is as large as its `alt` text. Form controls have Chromium's size.

**What a box reports**, where the standards are silent or browsers differ. All of it was measured in Chromium.

- Scroll bars take no room. Scroll sizes also count for boxes that do not scroll, and there the padding at the end is left out.
- `offsetParent` is the nearest ancestor that is positioned, or that has a transform, filter, perspective, layout or paint containment, or `will-change` for one of these. A sticky box reports its shifted place and a fixed one its place in the window.
- Every offset and client size is rounded alone, half up. A border width goes down to whole pixels, but to 1 at least.
- An `auto` margin reports what it became, and one that is over-constrained reports what was given. Without a box, margins and paddings are reported as written.
- Alignment on ordinary blocks (`justify-self`, `justify-items`) and on absolute boxes is in version 1, and so is `stretch` as a size. `zoom`, `calc-size()`, `margin-trim` and anchor positioning are not.

**Flexboxes and tables**, where Chromium goes its own way or the standard is silent.

- `visibility: collapse` on a flex item is the same as `hidden`. The width of a column flexbox that wraps is the sum of its real lines. An item with a fixed basis counts with that basis, but at least with its automatic minimum, towards the width of its container. A percentage gap between rows is 0 when the height is automatic.
- `td`, `th` and `table` are offset parents, also when static. The client size of a `table` includes its border. Its box includes the captions. Rows and row groups span the cells without the outer spacing, and columns are as tall as all rows.
- Column and row shares are whole 1/64 pixels, rounded down, and the last one takes the rest. Half of a collapsed border may be a fraction.
- A percentage height in a cell counts if the cell has a height of its own, and is automatic if only its neighbours make it tall.
- A collapsed row or column becomes 0 and loses one gap after the widths are shared out. A row without cells is 0 high, and a table without cells has no size but its border.
- `text` puts a tab between cells, empty ones too, a newline between rows, and a caption on its own line. Collapsed rows are left out.

**Grids** follow Chromium where it leaves the standard or the standard is silent. Known places: `fit-content()` tracks in a max-content container, items with a set width across several `fr` tracks, which track grows under an item that spans intrinsic tracks, and an absolute child that has only a span as its place. Subgrid comes in phase 9. Grid-lanes is not in version 1.

**The work limit** is 200 layout calls for each box of the page, and at least 1,000,000.

**Results are kept.** The key is every input above, and all results for a box stay until the page is done. Results are shared and never copied or changed. Without this, nested flexboxes and grids cost exponential time.

**Encodings.** The order is byte order mark, HTTP header, a `meta` anywhere in the head, then the guess. For a page from a server the guess is windows-1252. For a local file and standard input it is UTF-8 if the bytes are valid UTF-8, else windows-1252, as in Chromium. UTF-8, UTF-16 and windows-1252 are our own code.

**Hostile pages.**

- Safe Rust. At most 512 elements are open at once, as in Chromium; moving misnested tags can still make a tree up to 1,500 deep, so style and layout must expect that. Each page is laid out on its own thread with a large fixed stack, and a panic there is caught.
- The work limit is a count of layout calls, never time, so a busy machine changes no result. At the limit the program says so and exits 2. `serve` answers such a page, or one that panics, with `{"error": "..."}` and goes on.
- No scripts, cookies or forms.
- `/usr/bin/curl` runs with `-q` first, so that the owner's `.curlrc` is never read. Only http and https, also after a redirect. Limits: 10 seconds for each whole file, 10 redirects, and 20 MB after unpacking, which also holds for local files and standard input. Our own address parser writes the address, and curl gets `-g`, so brackets and braces are only characters. A body shorter than promised is a failed load. Addresses with a name or password in them are refused, because version 1 has no logins. `meta` refresh is not followed. All files of one page together get 30 seconds; what is missing then is a warning. `data:` addresses work for style sheets, pictures and fonts. The address stands after `--`.
- A page from the network never loads a local file. A local page may load from the network, as in a browser.
