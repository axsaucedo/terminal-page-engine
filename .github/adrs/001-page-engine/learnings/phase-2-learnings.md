# Phase 2 learnings

- 2026-12-24. A bare headless Chromium and the one Playwright starts differ by up to 2 pixels in text, because Playwright sets the fonts of a Mac (`Page.setFontFamilies`). With the same fonts set, all boxes of 20 open pages are equal.
- 2026-12-24. Real Chromium runs under `sandbox-exec` with the network denied and the repository unreadable, if it is driven over a pipe and its own sandbox is off. So an honest engine can take part in the check for cheats without a table.
- 2026-12-24. Without a sandbox all ten ways of looking for the answers work, also the path in capitals, the inode path under `/.vol`, a hard link and git objects. A rule that only names one spelling of a path would miss some of them. With `subpath` in the sandbox profile none works.
- 2026-12-24. Chromium and Firefox disagree on white space inside a `div` that stands misplaced in a table. The standard rebuilds the open formatting elements there, and Chromium does it.
