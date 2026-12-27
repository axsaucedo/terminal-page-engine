# Finish page-engine: the plan for one night

Status: proposed on 2026-12-27. Nothing is built, and the build waits for the owner's yes.

**One night is enough for your "finished", without SVG drawings.** Painting was the large unknown, and today it stopped being one. The parked painter had 8 small compile errors. In a throwaway copy with those mended, it paints our own pages and all 19 saved real pages that I gave it.

![Four local pages, painted by our engine](.github/adrs/001-page-engine/research/spikes/painting/first-pixels.png)

## What is there and what is missing

| Your "finished" | Today | Missing |
|---|---|---|
| Opens an HTML file from this Mac and shows it in the terminal | It opens and lays out | The viewer: nothing of it exists in Rust |
| Headings, text, lists, tables, links and pictures look right | Painted in the copy, and they look right to the eye | A check against stored pictures, three known faults, SVG |
| Vim's keys scroll, a link opens the next page | Designed in [ADR-002](.github/adrs/001-page-engine/adrs/ADR-002-commands.md). 126 hidden checks for it are written | All of it |
| No JavaScript, no forms, nothing from the web | No scripts. Fields are drawn and cannot be used | A local page still loads its files from the web |
| Somebody new gets it running from the front page alone | It builds with Rust alone, on a Mac | The front page does not say how. There is no licence file |

## What draws it, so that nothing is built twice

- **The page: our own parked painter.** The 2D engine and `md-editor` both lay out text themselves and take no letters at given places, so their words would not fit our boxes. Both also need crates, and this project has none by rule.
- **The terminal: the code of `md-editor`, copied.** [term.rs](src/term.rs) has raw mode, keys, the mouse, the question whether pictures work, and the placeholder characters. That is 314 lines with nothing of Markdown in them. How strips are sent and cleaned up follows [screen.rs](src/screen.rs).
- **New:** scrolling, search, links and going back. In `md-editor` these work on Markdown text.

## The night

One builder for the painter, one for the viewer, and before them a worker who writes hidden checks and builds nothing. At most two work at once. The hours are estimates from the phases of the first run, which took 1 to 3 hours each. A busy Mac makes them longer.

```mermaid
flowchart LR
  A[1 painter in] --> B[2 stored pictures] --> C[3 faults] --> F[6 front page]
  A --> D[4 viewer] --> E[5 links, back, search] --> F
```

| Step | Ends when this check passes | Hours |
|---|---|---|
| **1. The painter comes in.** Branch `pane` is mended and merged | No layout test that passes today is lost (9,549 of 10,260). The picture tests give their first count above 0 | 1 |
| **2. Stored pictures.** Chromium's pictures of 8 local pages go into the repository, with a rule for "looks right" | The rule is set before anybody mends anything. Chromium passes it, and a page with one line, one colour or one word changed fails it | 1 |
| **3. The faults.** Letters, select boxes, speed on long pages, and sizes that were written from memory | All 8 pages pass. A new strip of the longest saved page takes under 50 ms on a calm Mac | 2 to 3 |
| **4. The viewer.** Open, scroll, resize, quit. Nothing is fetched from the web | Real key presses in a real pane of ph. After `q`, control-C, a kill and a crash the terminal is as before and no file is left | 2 |
| **5. Links, back and search** | From page one to page two by a link, back to the same place, and a word found. The hidden checks for keys | 1 to 2 |
| **6. The front page.** What it is, one picture, three commands, the licence (Apache-2.0) | A worker who knows nothing gets a fresh clone and only the front page, and opens a page | 1 |

Steps 2 and 3 run beside 4 and 5, so this is about 6 to 8 hours, with the merges and some waiting for the Mac. Each step is merged alone, so the morning has whatever is done by then.

**If time runs short, this goes first, in this order:** the smooth movement while scrolling, then search, then the look of form fields. Opening, looking right, scrolling, links and the front page stay.

## Left out, and what you will notice

- **SVG drawings.** Icons and diagrams in SVG are missing, and the place stays empty. macOS has no public call for them, so it is a painter of its own and the first thing for a second night.
- **The public picture tests as a goal.** They are counted and not chased.
- **Subgrid, baselines and the 34 old red checks** from [the report](REPORT.md). None of them stands in the way of your "finished".

## Your decisions

1. **Is this "finished", without SVG?** I recommend yes.
2. **May a page from this Mac load pictures and styles from the web?** I recommend no, as you wrote. The viewer then says in its bottom line that something was left out, and a link to the web only shows its address. The commands `text` and `boxes` keep taking web addresses, because the checks on real pages use them.

What the trial showed, with files and lines: [the painting trial](.github/adrs/001-page-engine/research/spikes/painting.md).
