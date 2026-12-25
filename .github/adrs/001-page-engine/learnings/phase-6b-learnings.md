# Phase 6b learnings

- 2026-12-25. Chromium and Firefox agree on far fewer tables than flexboxes, mostly in how rows share a height, in spans, and in what a table reports as its client size. Firefox is no second opinion on tables. Only Chromium decides.
- 2026-12-25: The brief for step 0 says Chromium turns `overflow: clip` beside `hidden` into `hidden`. Chromium 159 computes "clip hidden". The fault was ours: a flex item lost its automatic least size on both axes when only one of them scrolls.
- 2026-12-25: Chromium passes 317 of the 318 subtests of css-tables, so there it is a good second opinion. Ten of the open subtests use `zoom`, which version 1 leaves out.
- 2026-12-25: With collapsed borders Chromium takes the end of a row without a border for the start of a border in the next row, in some tables and not in others. A table whose cells have only a left border gets a right border by it. We follow it at the last column, where simple pages meet it. I found no rule for the rest, and about 15 of the 200 random tables stay wrong by it.
- 2026-12-25: The percentages of columns widen a table for its parent, but not in a cell, not in a flexbox and not if the table has a width word. The specification says nothing of this. One published test needs it.
- 2026-12-25: A scroller with a percentage height in a cell counts nothing while its row finds its height, but only if the cell or the table has a height in px.
- 2026-12-25: The shared Firefox hung after four hours: it took connections and opened no page. Only trees.py met it, and running that script alone is what told a fault of the harness from a failure.
- 2026-12-25: The attributes `nowrap` and `width` together make a least width in Chromium, in every mode. The same in CSS does not.
- 2026-12-25: A row group without rows keeps its CSS height and has no gap around it. Chromium counts a gap for it only where a table height is shared out, which we do not follow.
- 2026-12-25: A line height by a factor was cut to 1/64 px where Chromium has 21 px for 1.4 times 15 px. The product must be made in f32 first. The report pages were off by it in every line, and no check of phase 5 had such a pair.
