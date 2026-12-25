# Learnings of phase 6a: flexboxes

What the specification does not say was measured in Chromium with small pages. "Ours" is the engine of this branch.

- 2026-12-25. Chromium shares free space from the last item to the first. Each takes its part of what is left, in whole 1/64 pixels. The part of a sum of factors below 1 is cut, not rounded. Lines, gaps and auto margins are shared the other way: the ends are rounded, and what runs in reverse is rounded from its other end.
- 2026-12-25. Chromium does not lay an item out again if its size is the one it was measured with and nothing in it is a percentage of its height. A child with `height: stretch` shows it: it has no height in a column item that kept its size, and the full height in one that changed its width. We follow this where we found the rule. Pages where we did not are the largest group of random pages that still differ.
- 2026-12-25. A height that comes from `aspect-ratio` stays what percentages in a flexbox are of, also when the content makes the box higher.
- 2026-12-25. `min-height` and `max-height` with a word for the content on a stretched item: the content sees the height of the whole line, and what it then asks for is the limit. One size is for percentages and another for the box, so the space of a box got a field for it (`whole`).
- 2026-12-25. For the narrowest width of a flexbox on several lines an item counts without its flex basis. For the widest width of a column on several lines the lines break first, and then each counts what its items ask for, without the widths that ratios make.
- 2026-12-25. Across a row only lines of the same writing mode share a baseline, so `vertical-rl` and `sideways-rl` do not. An item whose lines run across the axis joins the first group. In a column of a `sideways-lr` box the side is turned round. A box without lines stands on its middle in the two upright vertical modes and on its lower edge elsewhere.
- 2026-12-25. Without a doctype a percentage height does not look past a flexbox.
- 2026-12-25. Two open tests ask for `overflow-x: clip` to stay beside `overflow-y: hidden` (`flex-minimum-size-single-axis-scroll-container.html`, and `grid-lanes-container-minimum-size-single-axis-scroll-container.html` by its name). Chromium 159 run live turns it into `hidden` and fails the first one too. We do as Chromium does.
- 2026-12-25. `flex-wrap: balance` is in CSS Flexbox 2 and not built. The three subtests of `balance-negative-margin-002.html` that fail need it.
- 2026-12-25. Sixteen subtests that passed while flexboxes were blocks are lost. They need words, breaks, floats, `balance` or the `clip` above. A stand-in passes tests by chance, so "nothing lost" cannot hold in the phase that replaces it.
- 2026-12-25. The random pages found nearly every rule above and the open tests almost none: the count of css-flexbox stood at 1,400 to 1,403 while the random pages that differ went from 124 to 16 of 300. Shrinking a page to one or two elements made each rule plain. That took a script of 60 lines.
- 2026-12-25. Pages with other seeds than ours still differ in about 1 of 15 (11 of 200 from seed 1000, 15 of 200 from seed 5000).
