# Learnings of phase 5b, flow

- 2026-12-25. Chromium moves a box with `vertical-align: top` or `bottom` together with a raised parent, and the line does not grow for it.
- 2026-12-25. `box-decoration-break: clone` keeps no room for the end edge when a line is broken.
- 2026-12-25. A marker outside stands off the border of its item, not off the padding. An item without lines is never lower than its marker.
- 2026-12-25. A list picture that is missing keeps its room when the marker is inside, and gives way to the bullet when it is outside.
- 2026-12-25. A missing picture in Chromium is a box with a 16 pixel sign and the words of `alt`. In a line it ignores a size that is given for one side only.
- 2026-12-25. Chromium shows the content of a `canvas` when scripts are off, but the web platform tests expect a replaced box. The engine follows the tests, so three own cases stay wrong.
- 2026-12-25. The width of a text field comes from the letter x and the ascent of its font. Times, Helvetica and Courier use the width of 0 instead.
- 2026-12-25. A percentage lets pictures shrink to nothing by `width` and by `max-width`, but fields and lists only by `width`, and buttons, checkboxes and radio buttons never.
- 2026-12-25. Pictures in the browser's cache change what it chooses from `srcset`. The first measurements were wrong until each address had its own query string.
- 2026-12-25. An isolate needs its start and end signs in the order of the line. Without them its neighbours of the same level merge in a line from the right.
- 2026-12-25. In a page without a doctype the usual margin at the end of the body, or of a table cell, does not count.
- 2026-12-25. `ascent-override`, `descent-override` and `line-gap-override` are shares of the size after `size-adjust`.
- 2026-12-25. The page rustdoc-vec has two pictures in its styles with quotes inside quotes. They are cut at the second quote, so the warning about them is right.
- 2026-12-25. Two flexbox subtests passed by luck before floats and missing pictures existed. `make test` counts 35 lost, and only these two were still right when this phase began.
