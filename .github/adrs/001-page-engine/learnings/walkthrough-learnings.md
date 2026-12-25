# Learnings: walkthrough

A worker who knew nothing about the project followed `WALKTHROUGH.md` in a fresh clone, step by step.

- 2026-12-25. All 20 steps ran as written, and every number in the `Right` lines was right. The build took 42 seconds. What failed was outside the tour: `make compare PAGE=~/...` ends with "no such file", because zsh does not expand `~` after an equals sign. The text now has `$HOME`. The author had tried the command with another kind of path or not at all, so a command with a placeholder needs a real try too.
- 2026-12-25. The first run after Firefox starts gives 41 of 298 equal boxes on the SQLite page and not 176, but not each time: here it gave 176 on the first start and 41 on the second. The boxes are 4 pixels wider and the lines fewer. The cause is not known. A check that relies on Firefox should not trust the first page after a start.
- 2026-12-25. The list of `make compare ENGINE=firefox` has the title "against Chromium" and does not name Firefox, so it looks like a list of our own mistakes.
- 2026-12-25. `make score` ends its list with "--all names them", but a reader who uses make needs `ALL=1`, as `make compare` says.
- 2026-12-25. A page that needs scripts gives its `noscript` text or almost nothing, with exit 0 and no note. The text says so now.
- 2026-12-25. The program says "the view in the pane comes later" and its help offers to open a page in the pane, although the run ends without it.
- 2026-12-25. The step for `serve` claimed that a bad line does not stop it, but sent that line alone. A claim about going on needs something that comes after.
- 2026-12-25. The claims about safety hold. With all writing to files forbidden by `sandbox-exec`, `text` and `boxes` still work on a local page, a page from the web and a web font. A local test server saw no cookie sent back and no `.curlrc` used. An address with a name or a password is refused, and a page from the web may neither load a local file nor redirect to one.
- 2026-12-25. A second worker ran all 24 blocks of the version with whole paths, each in a new `zsh -f` that starts in `/` with only HOME, PATH, TERM and LANG. The full `make test` was only checked with `make -n`, and the line with `open` was left out. All exit with 0, and three of them run again in another order. Every number in the `Right` lines is right.
- 2026-12-25. Step 17 called the SQLite page live, but `compare` fetches an address only once and then judges its copy in `tmp/saved`. The text says so now. A tool that keeps a copy should print the age of it.
- 2026-12-25. `make score` answers in 0.3 seconds from stored results and does not say that it ran nothing. The text says so now.
- 2026-12-25. Step 15 needs a real terminal. With its output in a pipe the first command prints the page and exits with 0, as the help says, and not with 2. A check of a walkthrough needs both a pipe and a terminal.
- 2026-12-25. Firefox gave 41 of 298 again on the first run after a start, and 176 on the second.
