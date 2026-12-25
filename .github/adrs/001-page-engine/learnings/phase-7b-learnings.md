# Learnings of phase 7b: painting and the pane

The phase was stopped on the day it began, before anything was painted. No picture was made and no check was run, so nothing here is proven by a picture.

- 2026-12-25: The tree of placed boxes and the tree of boxes answer two different questions. What cuts a box off follows the box it is placed in. The order of layers and opacity follow the box it is written in. A painter needs both, because an absolute box and the text in an inline box have different parents in the two.
- 2026-12-25: Layout forgets what a painter needs. A bullet, a picture from `content` and the sign for a missing picture were boxes with a size and no word of what they show. Collapsed borders kept their widths and lost style and colour. Background pictures were never loaded, and the bytes of all pictures were thrown away once their size was known. The parked commit keeps all of these.
- 2026-12-25: Core Text gives a new font object each time it finds a font for a letter that the first one lacks. A store of drawn glyphs by font therefore needs one object for each name and size, or it never finds anything again.
- 2026-12-25: `CGAffineTransform` must be passed as a `repr(C)` struct. An array of six numbers by value compiles with only a warning, and it is not what C expects.
- 2026-12-25: The picture tests hide text from the comparison but not the test font Ahem. Its squares have to match to the pixel, so where a glyph starts within a pixel matters even there. This is read from `suite/pictures.py` and not tried.
- 2026-12-25: Fields of forms have no words in their boxes, neither value nor placeholder. Layout has to put them there before a painter can show them.
- 2026-12-25: These numbers in the parked painter come from memory and not from a measurement: the place and size of bullets, the length of dashes and dots, how dark the shaded sides of a border are, the place of underlines, the slant and thickness of made-up italic and bold, and the colours of controls. Measure each in Chromium before relying on it. The rules forbid taking them from its source.
