# Learnings of phase 7a: grid

- 2026-12-25: `cargo fmt` changes 14 files that nobody touched here. Format one file with `rustfmt --config-path` and never the crate.
- 2026-12-25: Shrinking random pages against one browser session found nearly every rule that the specification leaves out. The published tests alone gave 94% while 281 of 300 random pages were wrong.
- 2026-12-25: Chromium reports auto margins of a grid item as 0 and moves the item all the same.
- 2026-12-25: Chromium keeps the height of the first rows as the height of the grid. When an item with a ratio makes the columns and then the rows come again, the rows can be higher than the grid.
- 2026-12-25: An item with a ratio fills down its lines only when nothing says its width. While the columns are measured its width comes from the height of its rows, so it can be wider than its column.
- 2026-12-25: Rows with shares that add up to less than 1 take only that part of what is left in the height that was found first. Two rows of 0.3fr under an item of 100 px are 100 and 9 high, in a grid of 130.
- 2026-12-25: The most height of a grid holds rows back only if one of them has a share. The specification asks it of every track.
- 2026-12-25: An empty template has no tracks. A line like -4 then makes only the tracks from the item to line 1, and none up to it if nothing stands there.
- 2026-12-25: The baseline of upright lines is their middle only with text-orientation mixed or upright. With sideways it is the edge under the letters. 40 subtests turned on it.
- 2026-12-25: An item whose lines cross those of the grid takes its least height, and not its most, when it shares a baseline in a row that goes by its content.
- 2026-12-25: The space that justify-content puts between columns is part of an area, and the rows are measured with that width.
- 2026-12-25: An absolute box gets a grid area also if it is not a child of the grid but only held by it. Its static place stays where it was written.
- 2026-12-25: A br stays the end of a line among grid and flex items, although its computed display is block.
- 2026-12-25: Without scripts Chromium takes a canvas for an ordinary box with a ratio, 0 by 0 at the start. The case "pictures" in `suite/grid.py` compares that with our picture and stays red. The layout set runs with scripts and wants a picture. An svg with a size agrees in both.
- 2026-12-25: The size words min-content, max-content and fit-content for min-height count as nothing for a row, but the same words for min-width count for a column.
- 2026-12-25: The merge with floats and lists met two functions named `settle` on Work. Each file adds methods to one type, so names have to be told apart across files.
- 2026-12-25: With an aspect ratio on the grid Chromium seems to share out align-content twice: two empty rows of a 200 px square start at 25 and not at 50. We do not follow.
- 2026-12-25: The line limit is 10,000,000 in Chromium and 10,000 here. The specification lets a program choose. The case "large line numbers" stays red, because the tracks between share out the rest of the width.
