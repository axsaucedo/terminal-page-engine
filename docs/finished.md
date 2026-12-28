# page-engine shows pages now

**All five points work, one with a small gap. It is not merged:** the full test is not all green, so the merge is yours.

Try it in Ghostty. `f` then `a` opens the first link, `H` goes back, `j` and `k` scroll, `q` quits.

```sh
target/release/page-engine suite/looks/cards.html
```

![The viewer](docs/viewer.png)

| Your point | State | Proof, 28 December |
|---|---|---|
| 1. Opens a file from this Mac | works | all 44 checks of real pages pass |
| 2. Looks right against stored pictures | 7 of 8 pages | the 8th has a photo that macOS decodes a little differently from Chromium |
| 3. Vim's keys, links open the next page | works | 288 of 288 viewer checks, and 124 of 126 written by somebody else |
| 4. No JavaScript, no forms, nothing from the web | holds | a link to the web only shows its address. Fields are drawn, but cannot be used |
| 5. Somebody new gets it running | works | a helper who knew only the [front page](README.md) built it, opened a page and followed a link |

## What stays red

| Check | Red | Why |
|---|---|---|
| Grids | 8 of 395 | random pages with odd rules, 71 before |
| Flexboxes | 6 of 373 | the same, 16 before |
| Blocks | 11 of 667 | one rule for right-to-left text, where Chromium and the public tests disagree |
| Words | 5 of 83 | rounding of Apple's fonts, and how words are counted |
| Floats | 4 of 245 | three random pages, and the size of an empty canvas |
| Pictures | 1 of 8 | the photo above |
| Public layout tests | 23 passed once and fail now | most are masonry, a layout left out on purpose. 7,812 of 8,435 pass |

Tables are green. **The checks that no builder sees are stricter:** real pages with tables are right there in 39 of 39 cases, but odd random tables only in 85 of 300. All of them: [the learnings](.github/adrs/001-page-engine/learnings/finish-learnings.md).

## Not proven

- Nobody has looked at it on a real screen yet. The checks play the terminal, and one try ran in a hidden pane of ph. The mouse is checked only that way.

## Yours to decide

1. **Merge?** I would: `main` cannot show a page at all, and the red checks are odd cases. Nothing is pushed by it.

   ```sh
   git -C page-engine merge --no-ff finish && make -C page-engine build
   ```

2. **The photo.** I would store it in better quality, then the 8th page should pass too. I left it, because changing a check so that it passes is your call.
