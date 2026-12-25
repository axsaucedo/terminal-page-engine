"""Tables, against Chromium 159 run live, scripts off. That is the source of truth of every check but those named RULE.

  tables.py [--engine PROGRAM] [--only WORD] [--cases N] [--first SEED] [--keep DIR]

report and old   written pages as people make them, each at three widths: every number of every box
short            one table for each rule, with and without a doctype where that matters
random           plain random tables with a fixed seed
text             the words of the same pages, against innerText
long             5,000 rows of 5 cells in under a second (RULE)
"""
import argparse, pathlib, random, re, subprocess, sys, tempfile, time

from blocks import CHROMIUM, COUNT, RULE, WRONG, check, compare
from engine import DEFAULT, HERE
from reference import browser

REPORT = """<!doctype html><title>Report</title><style>
 body { font: 15px/1.4 Arial, sans-serif; margin: 24px } table { border-collapse: collapse; width: 100%; margin: 16px 0 } caption { text-align: left; font-weight: bold; padding: 6px 0 } .under caption { caption-side: bottom }
 th, td { border: 1px solid #ccc; padding: 6px 10px; text-align: left; vertical-align: top } thead th { background: #eee; border-bottom: 2px solid } .n { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap }
 tfoot td { border-top: 2px solid; font-weight: bold } tr:nth-child(even) td { background: #fafafa } .narrow { width: auto } .scroll { overflow-x: auto; border: 1px solid; padding: 4px } .scroll table { min-width: 900px }
 .plain { border-collapse: separate; border-spacing: 0 4px } .plain td { border: 0; padding: 2px 8px } .plain td:first-child { width: 30% } .badge { display: inline-block; padding: 1px 6px; border: 1px solid; font-size: 12px }
</style><h1>Load by service</h1><p>Numbers are from the last seven days.</p>
<table><caption>Table 1. Requests and errors by service</caption><colgroup><col style="width: 22%"><col span=4></colgroup><thead><tr><th rowspan=2>Service<th colspan=2>Requests<th colspan=2>Errors<th rowspan=2>Notes</tr><tr><th class=n>Mean<th class=n>Peak<th class=n>Count<th class=n>Share</tr></thead>
<tbody>""" + "".join(f"<tr><td>{name}<td class=n>{mean:,}<td class=n>{mean * 3:,}<td class=n>{errors}<td class=n>{errors / mean:.3%}<td>{note}</tr>" for name, mean, errors, note in (
    ("checkout-api", 18250, 12, "Two short peaks on Monday morning, both from one client that sends everything twice."), ("search", 240118, 3, ""), ("order-events-consumer", 912, 41, "<span class=badge>watch</span> The queue was full for eleven minutes."), ("img", 1200345, 0, "ok"))) + """</tbody>
<tfoot><tr><td>All<td class=n>1,459,625<td class=n>4,378,875<td class=n>56<td class=n>0.004%<td></tr></tfoot></table>
<table class="narrow under"><caption>Table 2. A small table with a longer caption below it</caption><tr><th>Day<th>Hours<tr><td>Monday<td class=n>7.5<tr><td>Tuesday<td class=n>10<tr><td colspan=2>Wednesday to Friday are free</table>
<div class=scroll><table><tr><th>A<th>B<th>C<th>D<tr><td>one<td>two words<td>three words here<td>a cell with quite a few more words in it than the others have</table></div>
<table class=plain><tr><td>Owner<td>The team that is on call<tr><td>Since<td>2019<tr><td>Links<td><a href=x>Runbook</a>, <a href=y>dashboard</a></table>"""

OLD = """<html><head><title>Old</title></head><body bgcolor=#ffffff leftmargin=0 topmargin=0><table width="100%" border=0 cellspacing=0 cellpadding=4 bgcolor=#336699><tr><td width=160><font color=white size=5><b>The Site</b></font></td><td align=right valign=bottom><font size=2><a href=a>Home</a> | <a href=b>News</a> | <a href=c>Links</a></font></td></tr></table>
<table width="100%" cellspacing=0 cellpadding=8><tr valign=top><td width=160 bgcolor=#eeeeee nowrap><a href=1>First page</a><br><a href=2>The second page</a><br><a href=3>Third</a><hr><img src=none.gif width=88 height=31></td><td>
<h2>Welcome</h2><p>This page is laid out by tables, as pages were in 1998. The column on the left is as wide as it says, and this one takes the rest of the window.</p>
<center><table border=1 cellpadding=3 width=80%><tr bgcolor=#cccccc><th>Name<th>Size<th>Date</tr><tr><td><a href=f>file-one.tar.gz</a><td align=right>120 K<td nowrap>1998-03-01</tr><tr><td>readme<td align=right>2 K<td nowrap>1998-02-11</tr><tr><td colspan=3 align=center><small>All files are as they are.</small></tr></table></center>
<table border=5 cellspacing=3 align=center><tr><td height=40 valign=middle>tall<td rowspan=2 width=100>two rows<tr><td>short</table><p>More text after the tables.</p>
<table border=1 rules=rows frame=hsides><tr><td>a<td>b<tr><td>c<td>d</table></td>
<td width=120 bgcolor=#ffffcc><table width=100% cellpadding=2 cellspacing=1 bgcolor=black><tr><td bgcolor=white><b>News</b></td></tr><tr><td bgcolor=white><font size=2>Nothing is new today, but there may be something tomorrow.</font></td></tr></table></td></tr>
<tr><td colspan=3 align=center bgcolor=#336699 height=30><font size=1 color=white>Made with a text editor</font></td></tr></table></body></html>"""

PAGES = {"report": REPORT, "old": OLD}

# One line for each: a name, and what stands in the body. [50] is a box of 50 by 10 pixels in the line, and [50x30] one of 50 by 30.
# A name that ends in "old" has no doctype.
SHORT = """
parts stray cell: <div style="display: table-cell">[50]</div>
parts stray cells and text: before <div style="display: table-cell">[50]</div> <div style="display: table-cell">[30x20]</div> after
parts stray in a line: <span>text <span style="display: table-cell">[50]</span> <span style="display: table-row">[20]</span> more</span>
parts text in a table: <div style="display: table; border-spacing: 5px">words <b>bold</b> <div style="display: table-row">[40]</div> tail</div>
parts text in a row: <div style="display: table"><div style="display: table-row">one <div style="display: table-cell">[40]</div> two <p>three</p></div></div>
parts group without rows: <div style="display: table"><div style="display: table-row-group">[60]<div style="display: table-cell">[40]</div></div></div>
parts groups in their places: <table><tfoot><tr><td>[10]</tfoot><tbody><tr><td>[20]</tbody><thead><tr><td>[30]</thead><thead><tr><td>[40]</thead></table>
parts inline-table: text <table style="display: inline-table"><tr><td>[50x30]</table> text
parts css table: <div style="display: table; width: 300px"><div style="display: table-cell; width: 100px">[50]</div><div style="display: table-cell">[50x40]</div></div>
parts absolute in a row: <table><tr><td>[50]<div style="position: absolute">[9]</div><td>[20]</table>
parts absolute between cells: <div style="display: table"><div style="display: table-cell">[50]</div><div style="position: absolute">[9]</div><div style="display: table-cell">[50]</div></div>
parts clearfix: <style>.c::before, .c::after { content: " "; display: table }</style><div class=c><p>one</p></div>
parts cell in a flexbox: <div style="display: flex"><div style="display: table-cell">[50]</div><table><tr><td>[40]</table></div>
parts picture as a cell: <div style="display: table"><img style="display: table-cell; width: 30px; height: 20px"><div style="display: table-cell">[50]</div></div>
grid spans: <table border=1><tr><td colspan=2>[90]<td rowspan=2>[20x60]<tr><td>[20]<td>[30]<tr><td colspan=3>[10]</table>
grid overlap: <table border=1><tr><td>[20]<td rowspan=2>[20x50]<tr><td colspan=2>[90]</table>
grid rowspan of nothing: <table border=1><tbody><tr><td rowspan=0>[20]<td>[20]<tr><td>[20]<tr><td>[20]<tbody><tr><td>[20]</table>
grid rowspan too long: <table border=1><tbody><tr><td rowspan=9>[20x80]<td>[20]<tr><td>[20]<tbody><tr><td>[20]</table>
grid short rows: <table border=1><tr><td>[20]<tr><td>[20]<td>[20]<td>[20]<tr></table>
grid colspan with nothing under it: <table border=1><tr><td colspan=5>[60]<td>[20]</table>
grid colspan past the end: <table border=1><tr><td>[60]<td colspan=4>[20]<tr><td>[1]<td>[1]</table>
grid empty: <table border=1></table><table style="width: 60px; height: 30px"></table><table><tr></table><table><tr><td></table><table border=4 cellspacing=9><tbody></table>
grid empty rows with a size: <table style="border-spacing: 10px; height: 100px; width: 50px"><tr><tr></table>
cols more than cells: <table border=1><col width=30><col width=40><col width=50><tr><td>[10]</table>
cols without cells: <table border=1><col width=30><col width=40></table>
cols and groups: <table><colgroup span=2 width=70><colgroup><col width=30><col span=2></colgroup><tr><td>[9]<td>[9]<td>[9]<td>[9]<td>[9]</table>
cols collapse: <table border=1 cellspacing=4><col><col style="visibility: collapse"><col><tr><td>[20]<td>[30]<td>[40]<tr><td colspan=2>[10]<td>[10]</table>
rows collapse: <table border=1 cellspacing=4><tr><td>[20x20]<tr style="visibility: collapse"><td>[20x30]<tr><td>[20x40]</table>
rows collapse in a group: <table border=1 cellspacing=4><tr><td>[20x20]<tbody style="visibility: collapse"><tr><td>[20x30]<tr><td>[20x30]<tbody><tr><td rowspan=2>[20x40]<td>[5]<tr style="visibility: collapse"><td>[5x50]</table>
width by content: <table><tr><td>[50][100]<td>[20][20]<tr><td>[70]<td>[90]</table>
width given: <table style="width: 400px"><tr><td>[50]<td>[150]<td></table>
width too small: <table style="width: 40px"><tr><td>[50][50]<td>[150]</table>
width in percent: <table style="width: 50%"><tr><td>[50]<td>[150]</table>
width of cells: <table><tr><td width=100>[50]<td width=30>[50]<td style="width: 25%">[10]</table>
width of cells in a wide table: <table width=500><tr><td width=100>[50]<td width=50>[50]<td style="width: 25%">[10]</table>
width of cells that are not enough: <table width=500><tr><td width=100>[50]<td width=50>[50]</table>
width percent alone: <table><tr><td width=20%>[50]<td>[30]</table>
width percent of all: <table><tr><td width=100%>[50]<td>[30]</table>
width percent over all: <table width=400><tr><td width=60%>[5]<td width=70%>[5]<td width=10%>[5]<td>[30]</table>
width least and most: <table><tr><td style="min-width: 100px">[5]<td style="max-width: 40px">[30][30]<td style="max-width: 20px; overflow: hidden">[90]</table>
width least of the table: <table style="min-width: 300px"><tr><td>[5]<td>[15]</table><table style="max-width: 100px"><tr><td>[80][80]<td>[15]</table><table style="max-width: 50px"><tr><td>[80]</table>
width span shares: <table border=1><tr><td colspan=2>[200]<tr><td>[20]<td>[60]</table>
width span over fixed: <table border=1><tr><td colspan=3>[300]<tr><td width=50>[20]<td>[60]<td width=20%>[1]</table>
width span over nothing: <table border=1><tr><td colspan=2>[200]<tr><td><td></table>
width span in percent: <table border=1 width=400><tr><td colspan=2 width=50%>[20]<td>[20]<tr><td>[20]<td>[60]<td>[10]</table>
width spans in spans: <table border=1><tr><td colspan=2>[100]<td colspan=2>[200]<tr><td>[20]<td colspan=2>[150]<td>[5]<tr><td>[1]<td>[1]<td>[1]<td>[1]</table>
width box-sizing: <table style="box-sizing: content-box; width: 200px; border: 5px solid; padding: 7px"><tr><td style="box-sizing: border-box; width: 100px; padding: 10px">[5]<td style="width: 50px; padding: 10px">[5]</table>
width css table with an edge: <div style="display: table; width: 200px; border: 5px solid; padding: 7px"><div style="display: table-cell">[5]</div></div>
width words: <table style="width: min-content"><tr><td>[50][50]<td width=30%>[9]</table><table style="width: max-content"><tr><td>[50][50]<td width=30%>[9]</table><table style="width: fit-content"><tr><td>[50][50]<td width=30%>[9]</table>
width nowrap: <table width=50><tr><td nowrap>[50][50]<td nowrap width=40>[30][30]</table>
width nowrap old: <table width=50><tr><td nowrap>[50][50]<td nowrap width=40>[30][30]</table>
width auto margins: <table style="margin: auto"><tr><td>[50]</table><table align=right><tr><td>[50]</table><div align=center><table><tr><td>[50]</table></div>
fixed plain: <table style="table-layout: fixed; width: 400px"><tr><td width=100>[5]<td>[200]<td>[5]<tr><td width=300>[5]</table>
fixed percent: <table style="table-layout: fixed; width: 400px"><tr><td width=25%>[5]<td>[200]<td width=50>[5]</table>
fixed cols: <table style="table-layout: fixed; width: 400px" border=1><col width=50><col><tr><td colspan=2 width=100>[5]<td colspan=2 width=100>[20]</table>
fixed auto width: <table style="table-layout: fixed"><tr><td width=100>[5]<td>[200]<td>[5]</table>
fixed too much: <table style="table-layout: fixed; width: 100px"><tr><td width=100>[5]<td width=80>[20]<td>[30]</table>
fixed full: <table style="table-layout: fixed; width: 100%"><tr><td>[5]<td colspan=2>[20]<td width=10%>[30]</table>
borders one: <table style="border-collapse: collapse; border: 3px solid"><tr><td style="border: 1px solid">[20]<td style="border: 5px solid">[20]<tr><td style="border: 2px solid">[20]<td>[20]</table>
borders none: <table style="border-collapse: collapse; border: 3px solid"><tr><td>[20]<td>[20]</table>
borders old: <table border=1 style="border-collapse: collapse"><tr><td>[20]<td>[20]<tr><td colspan=2>[20]</table>
borders hidden: <table style="border-collapse: collapse; border: 4px solid"><tr><td style="border: 9px hidden">[20]<td style="border: 6px double">[20]</table>
borders of parts: <table style="border-collapse: collapse"><colgroup style="border: 8px solid"><col><col style="border: 3px solid"></colgroup><tbody style="border: 5px solid"><tr style="border: 7px solid"><td>[20]<td>[20]<tr><td>[20]<td style="border: 2px dotted">[20]</table>
borders wide on one row: <table style="border-collapse: collapse"><tr><td style="border: 1px solid">[20]<tr><td style="border-left: 21px solid; border-right: 11px solid">[20]</table>
borders spans: <table style="border-collapse: collapse"><tr><td rowspan=2 style="border: 6px solid">[20]<td style="border: 2px solid">[20]<tr><td style="border: 4px solid">[20]<tr><td colspan=2 style="border: 1px solid">[90]</table>
borders and padding: <table style="border-collapse: collapse; padding: 20px; width: 200px; border: 5px solid"><tr><td style="padding: 3px; border: 3px solid">[20]</table>
borders with rules: <table rules=all border=2><tr><td>[20]<td>[20]</table><table rules=groups><colgroup span=1><colgroup><tbody><tr><td>[20]<td>[20]<tbody><tr><td>[20]<td>[20]</table><table rules=cols frame=vsides><tr><td>[20]<td>[20]</table>
spacing two: <table style="border-spacing: 10px 3px; border: 2px solid; padding: 5px"><tr><td>[20]<td>[20]<tr><td>[20]</table>
padding attribute: <table cellpadding=7 cellspacing=0 border=3><tr><td>[20]<td>[20]</table>
padding in percent: <table style="width: 300px"><tr><td style="padding: 10%">[20]<td>[20]</table>
height given: <table style="height: 200px"><tr><td>[20x20]<tr><td>[20x60]<tr><td></table>
height of rows: <table style="height: 200px"><tr height=50><td>[20x20]<tr><td>[20x60]<tr style="height: 25%"><td>[9]</table>
height of cells: <table><tr><td height=50>[20x20]<td>[9]<tr><td style="height: 5px">[20x60]</table>
height rows fixed only: <table style="height: 200px"><tr height=50><td>[20]<tr height=20><td>[20]</table>
height of groups: <table><thead style="height: 60px"><tr><td>[20]<tbody style="height: 100px"><tr><td>[20]<tr><td>[20x30]</table>
height over groups: <table style="height: 300px"><thead><tr><td>[20]<tbody><tr><td>[20x30]<tbody><tr><td>[20]<tfoot><tr><td>[20]</table>
height least and most: <table style="min-height: 100px"><tr><td>[20]</table><table style="max-height: 20px"><tr><td>[20x50]</table><table style="height: 100px; max-height: 50px"><tr><td>[20]</table>
height in percent: <div style="height: 200px"><table style="height: 50%"><tr><td>[20]</table></div>
height in percent inside: <table style="height: 100px"><tr><td><div style="height: 50%; width: 9px"></div><td style="height: 60px"><div style="height: 50%; width: 9px"></div></table>
height full inside: <table><tr><td><div style="height: 100%; width: 9px; background: red">x</div><td>[9x90]<td style="height: 1px"><div style="height: 100%; width: 9px">x</div></table>
height span shares: <table border=1><tr><td rowspan=2>[20x100]<td>[20]<tr><td>[20x30]</table>
height span and fixed: <table border=1><tr height=20><td rowspan=3>[20x200]<td>[20]<tr><td>[20x30]<tr height=30%><td>[20]</table>
height span and empty rows: <table border=1><tr><td rowspan=3>[20x100]<tr><tr></table><table border=1><tr><td rowspan=3>[20x100]<td>[1]<tr><tr><td>[1]</table>
height box-sizing: <table><tr><td style="height: 50px; padding: 10px">[20]<td style="height: 50px; padding: 10px; box-sizing: border-box">[20]</table>
height box-sizing old: <table><tr><td style="height: 50px; padding: 10px">[20]<td style="height: 50px; padding: 10px; box-sizing: border-box">[20]</table>
place middle: <table><tr><td>[20]<td>[20x51]<td valign=top>[20]<td valign=bottom>[20]<td style="align-content: end">[20]</table>
place baselines: <table><tr valign=baseline><td>one<td style="font-size: 30px; line-height: 40px">two<td style="padding-top: 25px">three<td>[20x40]<td></table>
place baselines on two rows: <table><tr><td rowspan=2 style="vertical-align: baseline; padding-top: 30px">one<br>two<td style="vertical-align: baseline">x<tr><td>[9x9]</table>
place other words: <table><tr><td style="vertical-align: 5px">x<td style="vertical-align: sub">[9x60]<td style="vertical-align: text-top">y</table>
baseline of a table: text <table style="display: inline-table"><tr><td>[9x30]<br>low<tr><td>x</table> <table style="display: inline-table"></table> <table style="display: inline-table"><caption>c</caption><tr><td style="vertical-align: baseline">low</table> <div style="display: inline-block"><table><tr><td>in</table></div>
caption above and below: <table border=1><caption>top</caption><caption style="caption-side: bottom">low</caption><tr><td>[80]</table>
caption wide: <table border=1><caption>[120][60]</caption><tr><td>[80]</table>
caption with margins: <table border=1 style="width: 200px; margin: 10px"><caption style="margin: 5px 20px; border: 2px solid">top</caption><tr><td>[80]</table>
caption in a high table: <table border=1 style="height: 100px"><caption style="height: 30px">top</caption><tr><td>[80]</table>
placed parts: <table style="position: relative; top: 5px"><tr style="position: relative; left: 7px"><td style="position: relative; top: 3px">[20]<td>[20]<tr><td>[20]</table>
placed in a cell: <table><tr><td style="position: relative; padding: 10px">[50x50]<div style="position: absolute; right: 0; bottom: 0">[9]</div><td>[20]</table>
placed in a row: <table><tr><td>[5]<tr style="position: relative"><td>[50x50]<div style="position: absolute; inset: 0">[9]</div><td>[20]</table>
placed by static place: <table style="height: 100px"><tr><td>[20]<div style="position: absolute">[9]</div></table>
placed table: <div style="position: relative; width: 300px; height: 200px"><table style="position: absolute; right: 5px; bottom: 5px"><tr><td>[20]</table><table style="position: absolute; inset: 10px"><tr><td>[20]</table><table style="position: absolute; left: 0; width: 50%; height: 50%"><tr><td>[20]</table></div>
overflow of cells: <table style="overflow: hidden; width: 50px; height: 20px"><tr><td style="overflow: auto; max-width: 30px">[90x9]<td>[20x60]</table>
overflow past a table: <div style="width: 60px; height: 30px; overflow: auto"><table><tr><td>[90x90]</table></div>
in a flexbox: <div style="display: flex; width: 400px"><table style="flex: 1"><tr><td>[20]<td>[60]</table><table><tr><td>[20][20]</table><table style="flex: 0 1 10px"><tr><td>[50]</table></div>
in a column: <div style="display: flex; flex-direction: column; width: 400px; height: 200px"><table style="flex: 1"><tr><td>[20]<td>[60]</table><table><tr><td>[20][20]</table></div>
in a table: <table border=1><tr><td><table border=1 width=100%><tr><td>[20]<td>[60]</table><td><table><tr><td width=50%>[20][20]<td>[30]</table></table>
in a small box: <div style="width: 100px"><table><tr><td>[60][60]<td>[70]</table></div>
rtl: <table dir=rtl border=1 style="border-spacing: 3px 1px"><caption style="width: 50px">c</caption><tr><td>[20]<td colspan=2>[40]<tr><td>[30]<td>[10]<td>[5]</table>
rtl borders: <table dir=rtl style="border-collapse: collapse"><tr><td style="border-left: 8px solid">[20]<td style="border-right: 2px solid; border-left: 5px solid">[40]</table>
upright: <table style="writing-mode: vertical-rl" border=1><caption>c</caption><tr><td>[20x50]<td>[30x20]<tr><td colspan=2>[10x99]</table>
upright from the left: <table style="writing-mode: vertical-lr; height: 200px" border=1><tr><td>[20x50]<td height=50>[30x20]</table>
upright cell: <table border=1><tr><td style="writing-mode: vertical-rl">[20x50][20x50]<td>[30x20]</table>
quirks page old: <table height=100% border=1><tr><td height=50%><div style="height: 50%">x</div><td>[9]</table>
quirks page: <table height=100% border=1><tr><td height=50%><div style="height: 50%">x</div><td>[9]</table>
between blocks: <p>one</p><table style="margin: 30px 0"><tr><td><p>two</p></table><p>three</p>
"""


def boxes(text):
    return re.sub(r"\[(\d+)(?:x(\d+))?\]", lambda m: f'<i style="display: inline-block; width: {m[1]}px; height: {m[2] or 10}px"></i>', text)


def short_pages():
    head = "<style>body { font: 16px/20px Arial }</style>"
    rows = [line.split(": ", 1) for line in SHORT.strip().splitlines()]
    return {name: ("" if name.endswith("old") else "<!doctype html>") + head + boxes(text) for name, text in rows}


def random_page(rng):
    """Only what people write: sizes in pixels and percent on the table, its rows and cells, spans, spacing, borders and places."""
    pick = lambda *of: rng.choice(of)
    px = lambda low, high: f"{rng.randint(low, high)}px"

    def style(*rows):
        return "; ".join(f"{name}: {value()}" for name, chance, value in rows if rng.random() < chance)

    def cell():
        inside = "".join(f"[{rng.randint(1, 80)}x{rng.randint(1, 40)}]" for _ in range(rng.randint(0, 3)))
        spans = (f" colspan={rng.randint(2, 3)}" if rng.random() < .1 else "") + (f" rowspan={rng.randint(2, 3)}" if rng.random() < .1 else "")
        return f"<td{spans} style='" + style(("width", .2, lambda: pick(px(5, 150), px(5, 150), f"{rng.randint(5, 50)}%")), ("height", .1, lambda: px(5, 80)), ("padding", .2, lambda: px(0, 12)), ("border", .25, lambda: px(0, 7) + " solid"),
                ("vertical-align", .3, lambda: pick("top", "bottom", "baseline", "middle")), ("box-sizing", .08, lambda: "border-box"), ("text-align", .1, lambda: "right")) + f"'>{inside}"

    def table():
        rows = ["<tr style='" + style(("height", .15, lambda: px(5, 90))) + "'>" + "".join(cell() for _ in range(rng.randint(1, 4))) for _ in range(rng.randint(1, 5))]
        cut = rng.randint(0, len(rows))
        head = "<thead>" + "".join(rows[:cut]) + "</thead>" if cut and rng.random() < .3 else "".join(rows[:cut])
        cols = "".join(f"<col style='width: {pick(px(10, 100), 'auto', '20%')}'>" for _ in range(rng.randint(1, 3))) if rng.random() < .15 else ""
        caption = f"<caption style='caption-side: {pick('top', 'bottom')}'>{boxes('[40][30]')}</caption>" if rng.random() < .15 else ""
        return "<table style='" + style(("width", .4, lambda: pick(px(50, 600), "100%", "50%")), ("height", .2, lambda: px(50, 400)), ("border-collapse", .35, lambda: "collapse"), ("border-spacing", .3, lambda: pick("0", px(0, 12), px(0, 12) + " " + px(0, 12))),
                ("border", .3, lambda: px(1, 9) + " solid"), ("padding", .1, lambda: px(1, 15)), ("table-layout", .1, lambda: "fixed"), ("margin", .1, lambda: pick("auto", px(0, 20)))) + f"'{pick('', '', '', '', ' dir=rtl')}>{caption}{cols}{head}{''.join(rows[cut:])}</table>"
    return "<!doctype html><style>body { font: 16px/20px Arial }</style>" + boxes(table() + table())


def text(o, folder, files):
    """Line by line with runs of spaces made one, but the tabs between cells stay, as ADR-003 says."""
    clean = lambda text: [line for line in (re.sub(r" *\t *", "\t", re.sub(r"[ \xa0]+", " ", line)).strip(" ") for line in text.splitlines()) if line.strip()]
    with browser("chromium") as one:
        context = one.new_context(java_script_enabled=False)
        tab = context.new_page()
        for name, page in files.items():
            tab.set_content(page)
            right = clean(tab.evaluate("document.body.innerText"))
            path = folder / f"{name.replace(' ', '-')}.html"
            path.write_text(page)
            ours = clean(subprocess.run([o.engine, "text", path], capture_output=True, text=True, timeout=60).stdout)
            check(CHROMIUM, f"text of {name}", right == ours, next(((a, b) for a, b in zip(right, ours) if a != b), (len(right), len(ours))))
        context.close()


def long(o, folder):
    page = "<!doctype html><table border=1>" + "".join(f"<tr><td>{i}<td>name {i % 97}<td>some words in a cell<td align=right>{i * 37 % 1000}<td>ok" for i in range(5000)) + "</table>"
    (folder / "long.html").write_text(page)
    times = []
    for _ in range(3):  # the best of three, because the machine is shared
        start = time.time()
        code = subprocess.run([o.engine, "boxes", folder / "long.html", "table"], capture_output=True, timeout=60).returncode
        times.append(time.time() - start)
    check(RULE, "long: 5,000 rows of 5 cells in under a second", code == 0 and min(times) < 1, times)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--engine", default=DEFAULT)
    ap.add_argument("--only", default="")
    ap.add_argument("--cases", type=int, default=200, help="how many random pages")
    ap.add_argument("--first", type=int, default=0, help="the first seed")
    ap.add_argument("--keep", type=pathlib.Path, help="write the pages here and keep them")
    o = ap.parse_args()
    wants = lambda kind: o.only in ("", kind)
    (HERE / "tmp").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=HERE / "tmp") as folder:
        folder = o.keep.resolve() if o.keep else pathlib.Path(folder).resolve()
        folder.mkdir(exist_ok=True)
        written = {name: page for name, page in PAGES.items() if wants(name)}
        for width in (1000, 700, 360) if written else ():
            compare(o, folder, {f"{name} at {width}": page for name, page in written.items()}, (width, 700))
        if wants("short"):
            compare(o, folder, short_pages())
        if wants("random"):
            compare(o, folder, {f"random {seed}": random_page(random.Random(seed)) for seed in range(o.first, o.first + o.cases)})
        if wants("text"):
            text(o, folder, {**PAGES, **{name: page for name, page in short_pages().items() if name.startswith(("parts", "grid", "rows", "cols", "caption"))},
                             "words in cells": "<!doctype html><table><caption>The caption</caption><tr><td>a<td>b<td><tr><td><td>c<tr style='visibility: collapse'><td>gone<tr><td>d<p>e</p><td>f<tfoot><tr><td>last</table>after"})
        if wants("long"):
            long(o, folder)
    print("\n".join(f"{n:,} checks by {truth}" for truth, n in COUNT.items()))
    print(f"{len(WRONG)} wrong" if WRONG else "tables are Chromium's")
    return bool(WRONG)


if __name__ == "__main__":
    sys.exit(main())
