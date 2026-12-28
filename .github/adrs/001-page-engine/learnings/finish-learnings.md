# Learnings of the finish

- 2026-12-28: The first run of our engine on the eight pages of `suite/looks` had 4 right. Firefox has 1 right by the same rule: its lines of text stand more than a point elsewhere, and its dashes and greys of old table borders are its own.
- 2026-12-28: `pictures.html` stays red with 44 strays, limit 40. macOS decodes the JPEG `hills.jpg` up to 17 steps of brightness away from Chromium, which gives the plain values of the JPEG standard. Four public calls of macOS give the same smoothed values. Our scaling of the picture is the same as Chromium's. The owner can choose: leave it, store the picture with a higher quality (at 95 the decoders are nearly equal), or write a JPEG decoder. The rule, the page and the picture stay as they are, because our engine has been measured.
- 2026-12-28: Chromium's pictures with two device pixels a point have box edges on whole points. Whether a real window on a Retina screen does the same is not checked.
- 2026-12-28: A raised or sunk border without a colour of its own starts from `#eeeeee` in Chromium and not from the colour of the text, except on tables. List numbers have digits of equal width.
- 2026-12-28: The text of a transformed box was turned twice, with or without a shadow, because a piece of text carries the whole style of its element. No layout test saw it. A picture did.
- 2026-12-28: `overflow` was ignored on `::before` and `::after`. That was the "Collapse" on rustdoc-vec.
- 2026-12-28: The second letter of a kerned pair such as "Tu" stood up to 0.8 points beside its place in fonts with the old kern table. The widths were right, so the text checks passed it.
- 2026-12-28: Chromium makes no box shadow softer than about 133 device pixels. The old painter ran into the time limit of 60 seconds on the page of huge shadows.
- 2026-12-28: Still different from Chromium and not on the pages of `suite/details`: `text-underline-position: under` (1 to 3 points lower in ours), lines under text that runs down, kanji in such lines (about a point lower), the blurred shadow of skewed text, collapsed borders with groove or ridge, and Apple Chancery (a point to the side).
- 2026-12-28: `suite/text.py` has 24 of 83 wrong. The state before the painter's changes gives the same output, letter for letter.
- 2026-12-28: The first count of the picture tests is 942 of 1,154 open ones, taken shortly before the last changes to kerning and upright letters.
