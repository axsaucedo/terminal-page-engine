# Spike 4: text widths

**Question.** How close do widths and line heights from Core Text come to Chromium and Firefox, and is that close enough to break lines where they do?

**Answer.** Against Chromium, close enough to call it equal. **The gate passes: 540 of 540 paragraphs break where Chromium breaks them** (15 fonts, sizes 14, 16 and 17.6, widths 237, 420 and 655, four plain English paragraphs, greedy break at spaces, whole line shaped). Firefox agrees with Chromium on only 462 of the same 540, so Chromium is the reference for text and Firefox is not a second opinion on it. Line heights follow a short rule that holds in 192 of 192 cases for each browser. Write the Core Text calls by hand: 28 functions, no dependency.

Everything here is measured on macOS 27.3.1 with Chromium 159 and Firefox 159 from Playwright, unless it says otherwise. The rules were found by looking at the numbers and then tested on every row. No browser source was read.

## Widths

Largest difference from Core Text over 12 sizes from 10 to 48 pixels and six short Latin strings (words, kerning pairs, ligatures, code, digits):

| Font | Chromium | Firefox |
|---|---|---|
| Ahem | 0.08 | 0.00 |
| Times, Helvetica, Arial, Courier, Menlo, Georgia, Verdana and five more | 0.05 | up to 2.6 |
| Hoefler Text, Avenir | 0.04 | 20 and 11: another face or other features, not looked into |
| `system-ui` | 0.12 | 3.6 |

- Widths are fractional in both. Core Text gives them as they are. Chromium reports boxes in steps of 1/64 pixel.
- Kerning and the "fi" ligatures are on by default in both, as in Core Text. `letter-spacing` turns ligatures off in both.
- Firefox differs by up to 2.6 pixels at 48 pixels on a string with kerning around spaces ("Ty We."). It looks as if it shapes each word alone. Chromium and Core Text kern across the space.
- Odd sizes are a little narrower than asked: at 13.3333 pixels a line of 100 characters is 0.14 pixels short in Chromium, at 15.008 it is 0.34.
- Adding up word widths and spaces, which is cheaper than shaping each candidate line, breaks 533 of 540 as Chromium does. So shape the whole line when a word falls near the edge, and use sums only when the answer is clear.
- Bold and italic faces asked for by their own names match to 0.01 in Chromium (9 faces). Weights 500 and 600 of the system font are made by a variable font. Chromium uses them; we did not try to get them from Core Text.

## Line height

`a`, `d` and `g` are Core Text's ascent, descent and leading at the size. `round` is half up.

**Chromium**
1. `A = round(a)`, `D = round(d)`.
2. Only for Times, Helvetica and Courier: `A += round((A + D) * 0.15)`. Bold and italic too.
3. `line-height: normal` is `round(A + D + g)`.
4. An inline box is `A + D` high. Its baseline is `A + floor((line - A - D) / 2)` below the top of the line (192 of 192 rows).

**Firefox**
1. `A = ceil(a)`, `D = ceil(d)`.
2. `normal` is `A + D + g`, not rounded. If that is not larger than the font size, it is 1.2 times the font size. Ahem and Times at 16 show it: 17 and 19.2.

So a paragraph of Times at 16 pixels has lines of 18 in Chromium and 19.2 in Firefox, and Helvetica 18 and 17. Every page that leaves `line-height` alone drifts apart by a pixel a line.
A character from another font makes the line higher when `line-height` is normal: Times at 20 has a line of 23 in Chromium, 28 with a Chinese character and 29 with an emoji.

## Fonts by name

| Name | Chromium | Firefox |
|---|---|---|
| `serif`, no name, unknown name | Times | Times |
| `sans-serif` | Helvetica | Helvetica |
| `monospace` | **Courier** | **Menlo** |
| `system-ui` | SF (`.SFNS-Regular`) | SF |
| `-apple-system` | **unknown, goes to the next name** | SF |
| `BlinkMacSystemFont` | SF | **unknown** |
| `ui-monospace`, `ui-serif`, `ui-sans-serif`, `ui-rounded`, `emoji` | unknown | unknown |
| `cursive`, `fantasy` | Apple Chancery, Papyrus | the same |
| `math` | Times in the headless shell, STIX Two Math in the full Chromium | STIX Two Math |

`font-family: monospace` alone gives 13 pixels where the size is not set, and `monospace, monospace` gives 16. Both browsers do it. SF Mono is not installed here, so `SFMono-Regular` falls through. DejaVu Sans Mono is installed on this Mac and is not part of macOS, so pages that name it look different here than on a clean Mac.

## Missing glyphs

Core Text picks a fallback font by itself when a line is made. For 24 characters (Chinese, arrows, Arabic, Hebrew, Hindi, Korean, Thai, emoji, box lines, spaces and hyphens) it picks the same font as Chromium for all 24 from Times and from Menlo, and for 23 from Courier (Cyrillic differs). Two differences in width remain: an emoji is 1 pixel narrower in Chromium at most sizes, and 1 to 4 pixels in the system font; and a line with four fallback characters is up to 1 pixel off in most fonts, and 18 in Courier at 48, where the Cyrillic letter comes from another font.

## Where lines may break

Breaking at spaces alone is not enough for real pages. With no room at all, Chromium also breaks after a hyphen, before and after an em dash, and after "?" in an address. It does not break after "/". Firefox does break after "/". The published rules are UAX 14; Chromium is the reference where it leaves them.

## Honest tolerance

- **Against Chromium: 0.25 pixels for a line of Latin text**, twice what we saw, and 0 for line heights. A paragraph must have the same line breaks, not "about" the same.
- Lines with emoji: 1 pixel for each emoji, 3 in the system font.
- Against Firefox: do not compare text widths or line heights at all.

## Calling Core Text from Rust

The same small module was written three times: open a font by name, from bytes and the system font, metrics, shape a line, draw it. All three give the same numbers on 30 requests, but for the last digit of a floating point number. The drawing is the same to the byte by hand and with `objc2`; the `core-text` version draws into a grey buffer and not an alpha one, and its bytes differ.

| Way | Our lines | Crates pulled in | `unsafe` | Remarks |
|---|---|---|---|---|
| Extern declarations by hand | 96 | 0 | 10 places, all in one file | 28 functions and 3 constants declared by us. A wrong declaration would not be caught by the compiler. |
| `core-text` 22, `core-graphics`, `core-foundation` | 35 | 14 | 2 places | Safest to use. Version 21 did not compile with the newest `core-graphics`. Pulls in `syn` for one macro. |
| `objc2-core-text` 0.3 and two more | 44 | 12 | 8 places | Declarations are generated from Apple's headers. Calls are still mostly `unsafe`. |

**Recommendation: by hand.** It is 60 lines more, it never changes under us, and the surface is fixed and small. One type owns every reference and is the only place that releases. If the orchestrator prefers less `unsafe` of our own, `core-text` 22 is the second choice. The module is [text/coretext.rs](text/coretext.rs) and can be taken as it is.

It uses `CTLine` to shape one line and read its glyphs. `CTLine` does not break lines and is not on the forbidden list. `CTFramesetter`, `CTTypesetter` and `CTFrame` are not used.

## Drawing a glyph run into a pixel buffer

`Font::draw` in the same file. Make a `CGBitmapContext` over our own bytes with 8 bits a pixel and alpha only, so each byte is the coverage. Shape the line, add the pen position to each glyph position, and call `CTFontDrawGlyphs` for each run with that run's font. The origin is at the bottom left, so the baseline is `height - y`. We then blend colour over the page ourselves. The picture was looked at: "Hello AVATAR office" with two Chinese characters comes out right, kerned and with the ligature. Alpha only cannot hold emoji colours; those need a buffer with four channels. The pixels were not compared with a browser's.

## Run it again

```sh
cd .github/adrs/001-page-engine/research/spikes/text
rustc --edition 2021 -O probe.rs -o ROOT/tmp/probe
PYTHON measure.py ROOT/tmp/probe WPT/fonts/Ahem.ttf ROOT/tmp/text     # widths, heights, breaks: 30 seconds
PYTHON probe.py ROOT/tmp/probe ROOT/tmp/text                          # names, fallback, rules, break places
```

## What broke, and what nobody checked

- Comparing pictures to find a font fails when lines sit at fractions of a pixel. A fixed line height of 40 pixels fixes it.
- Not checked: right-to-left text, vertical text, justified text, tabs, soft hyphens in a paragraph, `font-size-adjust`, web fonts other than Ahem, and other versions of macOS.
