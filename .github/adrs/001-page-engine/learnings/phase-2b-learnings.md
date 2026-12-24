# Phase 2b learnings

- 2026-12-24. CoreFoundation is not the Encoding standard. In eleven of its single-byte encodings it refuses or changes bytes that a browser reads, eight of them Persian and Urdu letters in windows-1256. Its EUC-JP takes `b8 3c` as one character and so swallows the `<` of a tag. EUC-JP now goes through the Shift_JIS table. Comparing every sequence of two bytes with `TextDecoder` in Chromium took one minute to write and found all of this.
- 2026-12-24. Four things in the check were wrong at its first run and not in the program: requests of type stylesheet hold `@import` too, a 404 still gives Chromium a sheet, alternate sheets are fetched and never applied, and control characters stay in Chromium's text.
- 2026-12-24. Chromium drops an odd last byte of a UTF-16 page. The Encoding standard asks for U+FFFD. We do as Chromium.
- 2026-12-24. Following redirects ourselves, one curl for each address, is simpler than `curl -L`: the rules for schemes and passwords hold for every step, and our parser writes the base.
- 2026-12-24. The mapping tables of UTS 46 matter for one published case and not for 43. Capitals, wide letters, invisible characters and refused spaces do the rest.
- 2026-12-24. Where random addresses differ from both browsers, the published cases agree with us: browsers still resolve `\\a` against `git://h/a` in their own way, and keep a space before `#` in an opaque path.
- 2026-12-24. `make test` could not find the pages for the tree comparison in a worktree, only in the main checkout.
- 2026-12-24. A page can name any number of style sheets that never answer, 10 seconds for each pair. No document sets a limit for a whole page.
