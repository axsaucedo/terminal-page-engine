# The pane (spike 8)

**Question.** Can a program show a picture in a ph pane with the kitty picture protocol, and replace it when scrolling?

**Answer.** Yes, and the gate passes. Cut the page into pictures of 8 rows, send each once as a file, and let characters say where it is. A scroll step then costs 17 KB and about 2 ms. Measured on 2026-12-24 with a real page, a chapter of the Rust book from Chromium at 2x density.

## How it works in ph

ph shows only pictures that **placeholder characters** stand for (`U=1`, character U+10EEEE). A picture placed at the cursor is refused. The colour of the characters is the picture's number, and two marks on the first one say the row and the column. To ph this is text, so it scrolls, clips and covers it.

1. **Ask first.** Send `CSI 16 t` (cell size in pixels), a query `a=q,U=1` (are pictures shown?) and `CSI c`, which every terminal answers and so ends the wait. In the ph pane all three answers came: 16 by 33 pixels, OK, done.
2. **Do not ask the window size call for pixels.** `TIOCGWINSZ` gives 0 by 0 pixels in ph. `CSI 16 t` is right there. Use the call for columns and rows, and for pixels only if the terminal ignores `CSI 16 t`.
3. **No OK, no pictures.** Then show the page as text. That is the plain text view we build anyway. No blocks of coloured characters: they would be a second painter for little gain.
4. **Draw.** Send new pictures, then the rows of characters inside synchronised output, then delete what is no longer shown.

## The gate

`gate.py` plays the terminal through a pseudo-terminal. It decodes the pictures `show.py` sends, puts the screen together from the characters and compares it with the page. It does so at the start, after each of 12 real key presses of one row, and after a page. **All 8 ways were equal every time.** With a terminal that does not say OK, the program sends no picture.

A pane of 118 by 36 cells of 16 by 33 pixels, so 1,888 by 1,155 pixels of page:

| Way | First screen, bytes | One row, bytes | One row, median ms | worst | One page, bytes | ms |
|---|---|---|---|---|---|---|
| whole view, raw | 11,673,102 | 11,673,122 | 515 | 1,316 | 11,673,160 | 917 |
| whole view, zlib | 344,326 | 399,227 | 53 | 75 | 524,904 | 47 |
| whole view, PNG | 481,741 | 549,185 | 62 | 172 | 710,474 | 72 |
| whole view, file | 17,611 | 17,631 | 6.4 | 15 | 17,669 | 5 |
| strips, raw | 13,338,361 | 17,416 | 2.4 | 344 | 13,338,374 | 1,160 |
| strips, zlib | 401,937 | 17,416 | 2.4 | 28 | 611,397 | 52 |
| strips, PNG | 557,671 | 17,416 | 2.2 | 32 | 826,434 | 73 |
| **strips, file** | **18,381** | **17,416** | **1.9** | **10** | **18,394** | **15** |

The time is from the key press to the end of the frame at the pseudo-terminal, on a busy machine and with a program in Python. It leaves out what ph and Ghostty do. The worst of a strip is the step that needs a new one. The 17 KB are the characters, 4 bytes for each cell.

## What ph takes

Tried in a ph pane that this run opened and closed again:

| Sent | ph says |
|---|---|
| data in the command (`t=d`), raw or zlib | OK. A raw view takes 460 to 920 ms to hand over, zlib 83 |
| a file that stays (`t=f`) | OK in 0.1 ms |
| a temporary file (`t=t`), shared memory (`t=s`) | refused, says why |
| placed at the cursor, or moving pictures | refused, says why |

- **ph keeps 32 MB for a pane, and a file counts as its name.** After three raw views the oldest pictures were gone, a small one sent as a file among them.
- **The file has to stay** until its picture is deleted, since a window that attaches later reads it again. ph's own page viewer waits 2 seconds more before it removes a file. Do the same, and remove the folder at the end.
- **ph says OK for a file that does not exist.** Check that the file is written before naming it.
- **Tell ph the words.** `ESC _ ph;NUMBER;TEXT ESC \` with the text of each row in base64 makes `ph read`, copy and search work on the picture. It worked. Without it an agent reads blank rows. Another terminal should ignore it.

## Neon beside a picture

Run in the pane: neon text in the same row as a picture is accepted, and a picture whose number is a colour one step off neon still names the right picture.

Read in ph's source, not seen on a screen:

- **ph does not dim a picture,** also not in a pane that is not in front, and also not in a row with neon. The page keeps its colours.
- **The shader does take pixels of a picture for neon, but only in rows with neon or close beside them, and only that exact hue.** I ran the shader's formula over the test page: 32 of 18 million pixels. None of the named web colours is hit, nor the usual purple of a visited link (`#551a8b`). Darker shades of the neon hue itself, such as `#5b1580`, are.
- **So use neon in the status line and a top line, and draw no neon line down the sides.** A side line puts neon in every row, and then the whole picture is searched. ph draws its own line round the pane already.
- A faint light from the status line can fall on the last few pixels of the page. A page with a white ground will show it most.

## For the owner

Only he can judge how it looks in Ghostty: whether letters are sharp, whether scrolling flickers, and the neon status line under a white page.

~~~sh
ph new --right python .github/adrs/001-page-engine/research/spikes/pane/show.py tmp/page.png    # j, k, space, q
python .github/adrs/001-page-engine/research/spikes/pane/gate.py tmp/page.png                  # the gate, about 9 minutes
~~~

`tmp/page.png` is any screenshot at least 1,888 pixels wide and 4,700 high.

## Not checked

What the window really shows. A change of size while the program runs. The time from ph to the screen. A terminal other than ph and the pretended one. A pane narrower than the picture, where ph shows the words instead (read, not tried).
