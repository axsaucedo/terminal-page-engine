# Research learnings

- 2026-12-24. The short WPT commit id does not resolve through the GitHub API. The full one is `7b578f6372269ffbc590c59e89072c7aaacaf017`.
- 2026-12-24. The orchestrator ran two setup commands in parallel and one counted on a folder the other made. Its `cd` failed and a `git checkout` of html5lib-tests ran in our own repository, which left the main checkout on a foreign commit. Nothing was lost or pushed. Commands that change a repository now use `git -C` with a full path.
- 2026-12-24. The reviewer found that a judge which always says "pass" would agree with Chromium on about 95% of set A. Agreement has to be shown on failures.
- 2026-12-24. 70% of set A cannot be reached without sideways text. Chromium itself gets 64% with sideways and right-to-left switched off, and 69.8% with only sideways off.
- 2026-12-24. Python's web server queues five connections. On a busy machine it drops some, a page loads without a script or a style, and a good result looks like a failure. This is the likely reason for 10,238 against 10,260.
- 2026-12-24. WPT's harness adds an element to the page while it tests. Firefox then moves boxes in four sideways grid files, so the page's own judge can change what it measures.
- 2026-12-24. Removing a `title` attribute from a `style` element changes which styles apply. Prose about a test and meaning can share one attribute name.
