# Research learnings

- 2026-12-24. The short WPT commit id does not resolve through the GitHub API. The full one is `7b578f6372269ffbc590c59e89072c7aaacaf017`.
- 2026-12-24. The orchestrator ran two setup commands in parallel and one counted on a folder the other made. Its `cd` failed and a `git checkout` of html5lib-tests ran in our own repository, which left the main checkout on a foreign commit. Nothing was lost or pushed. Commands that change a repository now use `git -C` with a full path.
- 2026-12-24. The reviewer found that a judge which always says "pass" would agree with Chromium on about 95% of set A. Agreement has to be shown on failures.
