# Learnings of phase 1, the harness

- 2026-12-24. A border drawn by lot on every element tells a table from an engine without a doubt. On the boxes that it changes, honest engines do no worse than on the untouched pages: Chromium 95% and then 100%, Firefox 88% and 92%, Chromium as plain blocks 31% and 34%. An engine that replays Chromium's own answers falls from 95% to 0%.
- 2026-12-24. Chromium differs from itself in two picture tests, `hyphens-none-014` and `-015`, in about one run of ten, by 82 and 144 pixels at the edge of Ahem letters. Turning off coloured letter edges does not help. A near miss is now painted once more by Chromium.
- 2026-12-24. Checking the prepared picture pages against the originals was worth it. A pattern that stopped at a ">" inside a quoted title had spilled words into three pages, and both engines would have agreed on the wrong page.
- 2026-12-24. With scripts off Firefox never settles a promise, so `document.fonts.ready` hangs for ever and `evaluate` has no time limit. The runner asks for `document.fonts.status` again and again.
- 2026-12-24. Removing the `type` attribute of a `link` loads its style sheet again. The bare page then had its styles back, at random, on some pages: 574,866 judged values in one run and more in the next. With links left alone it is 618,803 every time.
- 2026-12-24. An engine that hangs costs more than one that crashes. Three timeouts in each of nine sets: the run was at five sets after almost nine minutes, when it was stopped. A program that never answered in one set now gets one try in the next.
- 2026-12-24. A stand-in program of one file, which carries recorded answers for every request, proves the exchange format from end to end without an engine. It is not kept, because it is also the perfect cheat.
