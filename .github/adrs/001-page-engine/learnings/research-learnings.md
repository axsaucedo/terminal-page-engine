# Research learnings

- 2026-12-24. The short WPT commit id does not resolve through the GitHub API. The full one is `7b578f6372269ffbc590c59e89072c7aaacaf017`.
- 2026-12-24. The orchestrator ran two setup commands in parallel and one counted on a folder the other made. Its `cd` failed and a `git checkout` of html5lib-tests ran in our own repository, which left the main checkout on a foreign commit. Nothing was lost or pushed. Commands that change a repository now use `git -C` with a full path.
- 2026-12-24. The reviewer found that a judge which always says "pass" would agree with Chromium on about 95% of set A. Agreement has to be shown on failures.
- 2026-12-24. Chromium and Firefox are more than 2 pixels apart on 78% of the boxes of real pages. Three quarters of the real errors behind that are `line-height: normal`, which Chromium rounds to a whole pixel and Firefox does not. A page goal has to compare each box with its neighbours, or it judges only the first error on the page.
- 2026-12-24. The two browsers disagree on what `monospace` is (Courier in Chromium, Menlo in Firefox) and each knows only one of `-apple-system` and `BlinkMacSystemFont`. Firefox is no second opinion on text.
- 2026-12-24. Playwright's `add_style_tag` hangs with JavaScript off, because it waits for a load event. `page.evaluate` works in both browsers.
- 2026-12-24. The network drops connections under load. Four hosts timed out in one pass and came through on a second try alone. A fetch script needs retries and a list of what is missing.
