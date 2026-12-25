# Phase 5a learnings

- 2026-12-25. Firefox under Playwright closed itself once after about 700 pages in one session, and every later page had no result. The same pages passed when asked again in smaller groups. A run in which all pages after one point fail says nothing about those pages.
- 2026-12-25. Two runs of one browser check overlapped again, because a tool started the second before the first had ended. This time the status of each page showed it: 23 pages gave a 404 and counted as failed, not as right.
