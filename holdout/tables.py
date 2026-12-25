"""Held checks for phase 6b: tables, against live Chromium.

  tables.py [--engine CMD|chromium|firefox|zeros|blocks] [--css CSS] [--fails] [GROUP ...]

Groups: real, rules, random, mixed, text. No group: all of them. "mixed" puts tables, flexboxes, blocks, floats and text into each other.
"text" is the command "text" on pages with tables: a tab between cells and a newline between rows, as Chromium's innerText has them.
Pages stay in tmp/tables/pages. The options, the engines and how a page is judged are those of flex.py.
Source of truth: live Chromium, scripts off, on every check.
"""
import random, sys

import flex
from blocks import FITS, KEYWORDS, add, rules
from flow import ALIGN, ARIAL, FLAT, styled

# --- 1. whole documents, as a person or an agent writes them ---

REPORT = flex.BASE + """main{max-width:900px;margin:auto;padding:20px}table{border-collapse:collapse;width:100%;margin:16px 0}caption{text-align:left;font-weight:700;padding-bottom:6px}th,td{border:1px solid #ccc;padding:6px 10px;text-align:left;vertical-align:top}td.n,th.n{text-align:right;font-variant-numeric:tabular-nums}
thead th{background:#f4f4f4;border-bottom:2px solid}tbody tr:nth-child(even){background:#fafafa}tfoot td{font-weight:700;border-top:3px double}td code{white-space:nowrap}.wrap{overflow-x:auto}</style></head><body><main><h1>What the checks found</h1><div class=wrap><table><caption>Checks by phase, 24 December 2026</caption>
<thead><tr><th>Phase</th><th>What it checks</th><th class=n>Passed</th><th class=n>Total</th><th class=n>Share</th><th>Command</th></tr></thead><tbody><tr><td>4a</td><td>Blocks, their margins and sizes, in every direction, with and without a height of their own</td><td class=n>1,750</td><td class=n>1,750</td><td class=n>100.0%</td><td><code>make test SETS=boxes</code></td></tr>
<tr><td rowspan=2>5</td><td>Text and lines</td><td class=n>912</td><td class=n>1,004</td><td class=n>90.8%</td><td><code>make test SETS=text</code></td></tr><tr><td>Floats, lists, pictures, web fonts and everything else that stands in a line or beside it</td><td class=n>77</td><td class=n>1,204</td><td class=n>6.4%</td><td>-</td></tr></tbody>
<tfoot><tr><td colspan=2>All</td><td class=n>2,739</td><td class=n>3,958</td><td class=n>69.2%</td><td></td></tr></tfoot></table></div><p>The words above are longer than the numbers, so their column takes the room.</p></main></body></html>"""
MAN = """<!DOCTYPE html><html><head><style>body{margin:1em;font:14px/1.4 Menlo,monospace}table.head,table.foot{width:100%}td.head-rtitle,td.foot-os{text-align:right}td.head-vol{text-align:center}table.Bl-tag td{padding:0 1em .5em 0;vertical-align:top}table.colours{border-spacing:12px 2px}</style></head><body>
<table class=head><tr><td class=head-ltitle>HARBOUR(1)</td><td class=head-vol>General Commands Manual</td><td class=head-rtitle>HARBOUR(1)</td></tr></table><h1>NAME</h1><p>harbour - list the boats that are in</p><h1>OPTIONS</h1><table class=Bl-tag><tr><td><b>-a</b></td><td>All boats, also those under repair and those that have not been seen for a year.</td></tr>
<tr><td><b>--sort</b>=<i>name</i></td><td>Sort by <i>name</i>, which is one of:<table class=colours><tr><td>length</td><td>longest first</td></tr><tr><td>price</td><td>cheapest first, and those without a price at the end</td></tr></table></td></tr><tr><td><b>-q</b></td><td>Say nothing.</td></tr></table><table class=foot><tr><td>December 24, 2026</td><td class=foot-os>macOS</td></tr></table></body></html>"""
OLD = """<html><head><title>Harbour</title></head><body bgcolor=#ffffff topmargin=0 leftmargin=0 marginwidth=0 marginheight=0><table width=100% border=0 cellspacing=0 cellpadding=0><tr><td colspan=3 bgcolor=#003366 height=60 align=center><font color=white size=5 face=Verdana>The Harbour Home Page</font></td></tr>
<tr valign=top><td width=140 bgcolor=#ccddee><table width=100% cellpadding=5 cellspacing=1><tr><td bgcolor=white><a href=a>Boats</a></td></tr><tr><td bgcolor=white><a href=b>Weather and tides</a></td></tr><tr><td bgcolor=white nowrap><a href=c>Guest book (new!)</a></td></tr></table><br><center><img src=pic.png width=88 height=31></center></td>
<td width=10>&nbsp;</td><td><table align=right border=1 width=200 cellpadding=3><tr><th colspan=2>High water</th></tr><tr><td>Mon</td><td align=right>6:12</td></tr><tr><td>Tue</td><td align=right>7:01</td></tr></table><h2>Welcome!</h2><p>You are visitor number <b>000412</b>. The harbour has been on this page since 1997, and it looks best in a window of 800 by 600.<p>
<center><table border=5 cellspacing=4 cellpadding=8><tr><td>One</td><td rowspan=2 valign=middle>Two rows</td></tr><tr><td>Three</td></tr></table></center></td></tr><tr><td colspan=3 align=center><hr width=80%><font size=1>Last change: 3 March 1999</font></td></tr></table></body></html>"""
INVOICE = flex.BASE + """table{border-collapse:separate;border-spacing:0;width:100%;table-layout:fixed}td,th{padding:8px;border-bottom:1px solid #ddd;overflow-wrap:break-word}th{text-align:left;font-size:12px;text-transform:uppercase}col.what{width:45%}col.n{width:80px}.sum td{border:0}.sum td:last-child{border-top:2px solid}.num{text-align:right}
.meta{display:table;width:100%}.meta>div{display:table-cell;padding:10px;vertical-align:middle}.meta>div+div{text-align:right}@media(max-width:480px){col.n{width:50px}td,th{padding:4px}}</style></head><body style="padding:20px"><div class=meta><div><h2>Invoice 2026-117</h2>Harbour Ltd.<br>1 Quay</div><div>To: A. Keeper<br>24 December 2026</div></div>
<table><colgroup><col class=what><col class=n span=2><col></colgroup><tr><th>What</th><th class=num>Days</th><th class=num>Each</th><th class=num>Sum</th></tr><tr><td>Berth for one sailing boat, with water and light</td><td class=num>12</td><td class=num>9.50</td><td class=num>114.00</td></tr><tr><td>Repair_of_the_mast_and_the_rigging_after_the_storm</td><td class=num>1</td><td class=num>1,300.00</td><td class=num>1,300.00</td></tr>
<tr class=sum><td colspan=3 class=num>Sum</td><td class=num>1,414.00</td></tr></table></body></html>"""
CALENDAR = flex.BASE + """table{border-collapse:collapse;margin:0 auto}caption{caption-side:bottom;padding:8px;font-size:13px}td,th{border:1px solid;width:14.28%;height:64px;padding:4px;vertical-align:top}th{height:auto;background:#eef}td.off{border-style:dashed}td p{margin:4px 0;font-size:12px}td.long{background:#fee;vertical-align:middle;text-align:center}.key{display:inline-table;border-spacing:4px}
</style></head><body><table><caption>The harbour is closed on dashed days.</caption><thead><tr><th>Mon<th>Tue<th>Wed<th>Thu<th>Fri<th>Sat<th>Sun</tr></thead><tbody><tr><td class=off colspan=2><td>1<td>2<p>Net day</p><td>3<td>4<td>5<tr><td>6<td class=long colspan=3 rowspan=2>Regatta, three days, with music in the evening<td>10<td>11<td>12
<tr><td>13<td>17<td>18<p>The ferry does not run after six o'clock</p><td>19</table><p>Key: <span class=key><span style="display:table-row"><span style="display:table-cell">1</span><span style="display:table-cell">one day</span></span></span> and so on.</p></body></html>"""
DOCUMENTS = {"report": REPORT, "man page": MAN, "old page": OLD, "invoice": INVOICE, "calendar": CALENDAR}

# --- 2. one rule at a time, written as in blocks.py. The end tags of cells and rows are left out, as HTML allows ---

SHEET = FLAT + "th{font-weight:400}i{display:inline-block;width:30px;height:20px;font-style:normal}"
THREE = "<tr><td>X<td>XXXX XX<td>XXX XX XXXX<tr><td>XX XX<td>X<td>XX"
NINE = "<tr><td>X<td>XX<td>X<tr><td>XX<td>X<td>XX<tr><td>X<td>X<td>X"
WIDTHS = "", "width:100px", "width:200px", "width:333px", "width:100%"
CELLS = "", "width:50px", "width:0", "width:1px", "width:30%", "width:100%", "width:0%", "width:calc(10% + 5px)", "min-width:90px", "max-width:30px", "min-width:40%", "width:200px;max-width:60px", "width:60px;box-sizing:border-box;padding:0 20px", "white-space:nowrap"
BORDERS = "1px solid", "3px solid", "4px dashed", "4px double", "6px hidden", "0 none", "5px dotted", "2px solid"

TABLES = [
    ("*automatic widths", f"<table style='$'>{THREE}</table>", *WIDTHS, *(f"width:{k}" for k in KEYWORDS), "width:0", "width:50%", "min-width:300px", "max-width:90px", "max-width:200px", "inline-size:220px", "min-width:min-content;width:10px"),
    ("widths of cells", "<table style='$1'><tr><td style='$2'>XX XX<td>XXXX X XX<td>X<tr><td>X<td>X<td>XX X</table>", *(f"{t}~{c}" for t in ("", "width:300px", "width:90px") for c in CELLS)),
    ("mixed widths", "<table style='width:$1'><tr><td style='width:$2'>X<td style='width:$3'>XX X<td>XXX X<td style='width:$4'>X</table>", *(f"{t}~{c}" for t in ("auto", "400px", "120px") for c in ("50px~20%~90px", "60%~70%~10%", "10%~10%~10%", "50px~50px~50px", "20%~auto~30px", "0~100%~10px", "40%~40%~40%", "300px~5%~200px", "33.3%~33.3%~33.4%"))),
    ("columns", "<table style='$1'><colgroup $2><col $3><col span=2 $4></colgroup><tr><td>X<td>XX X<td>XXX<td>X<tr><td>X<td>X<td>X<td>XX X</table>", *(f"{t}~{c}" for t in ("", "width:300px", "table-layout:fixed;width:300px") for c in ("~style='width:90px'~", "style='width:70px'~~", "style='width:70px'~style='width:20px'~width=40", "~width=20%~width=10%", "~width=3*~width=1*", "~width=0*~", "span=2~~style='width:80px'", "~style='min-width:80px'~style='max-width:9px'",
      "~style='border:4px solid;padding:9px'~", "~style='width:calc(5% + 30px)'~", "~style='display:none'~", "~style='width:200px'~style='width:200px'"))),
    ("*fixed layout", "<table style='table-layout:fixed;width:$1'><tr><td style='$2'>XX XX<td>XXXX X XX<td style='$3'>X<tr><td style='width:200px'>X<td>XXXXXXXXXX<td>XX X</table>", *(f"{t}~{c}" for t in ("300px", "auto", "60px", "100%", "min-content", "max-content") for c in ("~", "width:50px~", "width:30%~width:40px", "width:200px~width:200px", "padding:0 20px;width:50px~width:calc(10% + 5px)"))),
    ("fixed layout and spans", "<table style='table-layout:fixed;width:301px;border-spacing:$1'><tr><td colspan=2 style='width:$2'>XX<td>X<td colspan=3>X<tr><td>X<td>X<td>X<td>X<td>X<td>X<td>X</table>", *(f"{s}~{w}" for s in ("0", "7px") for w in ("auto", "90px", "50%", "3px"))),
    ("cells over several columns", "<table style='$1'><tr><td colspan=2 style='$2'>XXXXX XXXXX<td>X<tr><td>X<td>XXX<td>XX X<tr><td colspan=3 style='$3'>XX</table>", *(f"{t}~{c}" for t in ("", "width:400px", "width:100px", "border-spacing:9px") for c in ("~", "width:200px~", "width:50%~", "~width:300px", "width:40px~width:350px", "min-width:180px~", "padding:0 30px~", "white-space:nowrap~"))),
    ("spans and given columns", "<table style='$1'><tr><td style='$2'>X<td style='$3'>X<td>X<tr><td colspan=2>XXXXXXXXXXXXXX<td>X<tr><td>X<td colspan=2>XXXXXXXXXXXX</table>", *(f"{t}~{c}" for t in ("", "width:500px") for c in ("~", "width:50px~", "width:30%~", "width:10%~width:20%", "width:50px~width:90px", "width:50px~width:30%"))),
    ("spans that reach too far", "<table border=1 cellspacing=3><tr><td colspan=$1>X<td>XX<tr><td>XXX<td rowspan=$2>X<td>X<tr><td>X</table>", "3~1", "0~2", "2~9", "1000~1", "1~0", "5~5", "-1~x", "2~65534"),
    ("cells over several rows", "<table style='$1'><tr><td rowspan=2 style='$2'>X<td>X<td>XX<tr><td>X<td rowspan=2>X X<tr style='$3'><td>X<td>X</table>", *(f"{t}~{c}" for t in ("", "height:200px", "border-spacing:11px") for c in ("~", "height:90px~", "height:90px~height:50px", "padding:30px~", "height:50%~", "vertical-align:bottom;height:110px~height:10%"))),
    ("rows without a cell of their own", "<table><tr><td rowspan=3 style='height:$1'>X<td rowspan=2>XX<tr><tr>$2<tr><td>X</table>", "auto~", "100px~", "100px~<td>X", "10px~<td>X X", "101px~<td style='height:20px'>X"),
    ("rowspan=0 and sections", "<table><thead><tr><td rowspan=$>X<td>X</thead><tbody><tr><td rowspan=$>X<td>X<tr><td>X<tr><td>X<tbody><tr><td>X<td>X</table>", "0", "1", "2", "3", "7"),
    ("cells on top of each other", "<table border=1><tr><td>X<td rowspan=2>XX<br>XX<br>XX<td>X<tr><td colspan=2>XXXXXX<td>X</table><table><tr><td rowspan=2>X<td rowspan=3>X<tr><td colspan=3 rowspan=2>XX<tr><td>X<td>X</table>"),
    ("gaps in the grid", "<table border=$ cellspacing=5><tr><td>X<tr><td>X<td>XX<td>XXX<tr><tr><td colspan=2>X</table>", "0", "1"),
    ("rounding of columns", "<table style='width:$1;table-layout:$2;border-spacing:$3'><tr><td><td><td><td><td><td><td><tr><td>X<td><td><td><td><td><td></table>", *(f"{w}~{l}~{s}" for w in ("200px", "201px", "205.5px", "333.3px") for l in ("auto", "fixed") for s in ("0", "1px", "2.5px"))),
    ("rounding of shares", "<table style='width:$1;border-spacing:0'><tr><td style='width:$2;padding:0'>X<td style='width:$2;padding:0'>X<td style='width:$2;padding:0'>XX<td style='padding:0'>X</table>", *(f"{w}~{c}" for w in ("100px", "101px", "103px", "250.7px") for c in ("auto", "10%", "33.33%", "7px", "7.4px"))),
    ("*spacing", f"<table style='border:3px solid;padding:$2;border-spacing:$1;width:$3'>{THREE}</table>", "0~0~auto", "5px~4px~auto", "5px 11px~0~300px", "0 7px~9px 3px~100px", "2.5px~1px~auto"),
    ("old attributes", f"<table $>{THREE}<tr><th>X<th>XX XX</table>", "border=1", "border", "border=4 cellspacing=0", "cellpadding=9", "cellpadding=0 cellspacing=0", "width=300", "width=50%", "height=200", "border=1 rules=all", "border=1 rules=rows frame=void", "border=1 frame=hsides", "border=2 rules=groups", "border=0 cellspacing=10",
     "width=0", "align=right", "align=center width=200", "style='margin:10px' cellpadding=5", "hspace=9 vspace=9"),
    ("*collapsed borders", f"<style>td{{$2}}</style><table style='border-collapse:collapse;$1'>{NINE}</table>", *(f"{t}~{c}" for t in ("", "border:7px solid", "width:200px;border:1px solid", "padding:9px;border-spacing:9px") for c in ("border:1px solid", "border:4px solid;border-left-width:9px", "border:3px solid;padding:5px", "", "border-bottom:5px solid"))),
    ("collapsed borders in conflict", f"<style>table{{border-collapse:collapse;border:$1}}tr+tr{{border:$2}}td{{border:1px solid}}td+td{{border:$3}}col{{border:$4}}</style><table><col><col><col>{NINE}</table>", *("~".join(BORDERS[(n * k + k // 2) % 8] for k in (1, 3, 5, 7)) for n in range(16))),
    ("collapsed borders on parts", f"<style>$1{{border:$2}}</style><table style='border-collapse:collapse'><colgroup><col></colgroup><col><col><thead>{NINE}<tbody>{NINE}<tfoot><tr><td colspan=3>X</table>", *(f"{p}~{b}" for p in ("thead", "tbody", "tfoot", "tr", "col", "colgroup", "td:first-child", "tr:nth-child(2)", "tr:nth-child(2) td:nth-child(2)", "table") for b in ("5px solid", "10px hidden", "3px double"))),
    ("collapsed borders and spans", "<style>td{border:$1 solid}td.w{border:9px solid}</style><table style='border-collapse:collapse;$2'><tr><td colspan=2>X<td class=w>X<tr><td class=w rowspan=2>X<td>X<td>X<tr><td>X<td>X<tr><td>X</table>", *(f"{b}~{t}" for b in ("1px", "4px") for t in ("", "width:300px;table-layout:fixed", "height:200px", "direction:rtl", "box-sizing:content-box;width:200px"))),
    ("empty cells", "<table style='empty-cells:$1;border-collapse:$2'><tr><td style='border:5px solid;padding:4px'><td style='border:1px solid'> <tr><td><td><tr><td>X<td><i></i></table>", "hide~separate", "show~separate", "hide~collapse"),
    ("*caption", f"<table style='$2'><caption style='$1'>XX XXXX XXX</caption>{THREE}</table>", *(f"{c}~{t}" for c in ("", "caption-side:bottom", "margin:9px 20px;padding:5px", "width:80px", "width:400px;caption-side:bottom", "white-space:nowrap;border:2px solid", "height:70px", "width:50%;margin:0 auto") for t in ("", "width:90px", "margin:12px;border:5px solid"))),
    ("captions", "<table style='height:$'><caption>X</caption><caption style='caption-side:bottom'>XX</caption><tr><td>X<caption>XXX</caption></table><table><caption>XXXX XXX</caption></table>", "auto", "150px", "50px"),
    ("*heights", "<table style='$1'><tr style='$2'><td style='$3'>X<td>X X<tr><td>XX<td>X<tr style='height:30%'><td>X</table>", *(f"{t}~{r}~{c}" for t in ("", "height:250px", "height:20px", "min-height:250px") for r, c in (("", ""), ("height:60px", ""), ("height:40%", ""), ("", "height:60px"), ("", "height:50%"), ("height:5px", "height:70px;padding:9px;box-sizing:border-box"), ("", "min-height:60px")))),
    ("heights shared by sections", f"<table style='height:$1;border:2px solid'><thead style='$2'>{THREE}<tbody style='$3'>{THREE}<tbody><tr style='height:40px'><td>X<tfoot><tr><td>X</table>", *(f"{h}~{p}" for h in ("auto", "400px", "401px", "calc(300px + 5%)") for p in ("~", "height:120px~", "~height:150px", "~height:50%", "height:10%~height:20%"))),
    ("percent table heights", "<div style='$1'><table style='height:$2'><tr><td>X<tr><td style='height:50%'>X</table></div>", "height:300px~50%", "height:300px~100%", "~50%", "min-height:300px~100%", "height:300px~stretch", "height:300px~min-content", "height:300px;overflow:auto~120%"),
    ("*percent heights in cells", "<table style='$1'><tr><td style='$2'><div style='height:$3;width:20px'><i></i></div><td>X<br>X<br>X</table>", *(f"{t}~{c}~{h}" for t in ("", "height:200px") for c in ("", "height:90px", "height:90px;padding:10px", "vertical-align:bottom") for h in ("100%", "50%", "calc(100% - 10px)"))),
    ("percent content of cells", "<table style='$1'><tr><td><$2 style='width:$3;height:$4'><td>XX</table>", *(f"{t}~{c}" for t in ("", "width:200px;height:150px", "table-layout:fixed;width:100px") for c in ("img src=pic.png~100%~auto", "img src=pic.png~auto~100%", "input~100%~auto", "div~50%~50%", "div class=o~90px~20px", "img src=pic.png~auto;max-width:100%~auto"))),
    ("*vertical-align", "<table style='height:140px'><tr><td style='vertical-align:$'>X<td style='font-size:40px;vertical-align:baseline'>X<td>X<br>X<td style='vertical-align:baseline;padding-top:15px'>X</table>", *(a for a in ALIGN), "inherit"),
    ("baselines of cells", "<table><tr style='vertical-align:baseline'><td>$1<td style='font-size:40px'>X<td rowspan=2 style='padding-top:$2'>XX<br>XX<br>X<tr style='vertical-align:baseline'><td style='height:70px'>X<td>$1</table>",
     *(f"{c}~{p}" for c in ("", "<i></i>", "<div style='height:30px'></div>", "<div style='height:9px'></div>X", "<table><tr><td>X</table>", "<div style='overflow:hidden'>X</div>", "<img src=dot.png>") for p in ("0", "40px"))),
    ("valign and align", "<table width=300 height=120 $1><tr $2><td $3>X<td><p>XX XX XX XX XX</p><tr><th>X</table>", "~~", "~valign=top~", "~valign=top~valign=bottom", "~~valign=baseline align=right", "~align=center~", "align=left~~align=justify"),
    ("cells without a table", "XX[display:table-cell;$1|XX X][display:table-cell;$2|X] XX [display:table-cell|X]", "~", "width:90px~", "padding:9px~vertical-align:bottom", "width:50%~height:60px"),
    ("*parts without their parents", "[width:300px;height:200px|X[display:$1|[display:$2|X[display:$3|XX]X]XX] XX]", *("~".join(f"table-{p}".removesuffix("-") for p in parts.split()) for parts in ("row cell cell", "row-group row cell", "row-group cell row", "cell row cell", "caption cell row", "header-group cell cell", "row row row", "column cell cell", "footer-group caption cell")), "table~table-row~block", "table~block~table-cell",
     "table~block~block", "table~table-cell~table-column", "inline-table~block~table-cell", "table~inline~table-cell", "table~table-row~inline", "inline~table-row~table-cell", "table~table-row-group~flow-root"),
    ("spaces between parts", "<div style='display:table;white-space:$'> <span style='display:table-cell'>X</span> <span style='display:table-cell'>X</span> <b>XX</b> <span style='display:table-row'>X</span> </div>", "normal", "pre", "pre-line"),
    ("text between rows", "<table> XX <tr> XX <td>X</td> XXX </tr> <div>X</div> </table>"),
    ("*a table made of other elements", "[display:table;$|[display:table-row|[display:table-cell;padding:3px|XX XXX][display:table-cell|X]]]", "", "width:200px;padding:9px;border:4px solid", "width:200px;padding:9px;border:4px solid;box-sizing:border-box", "margin:0 auto", "margin:10px 0 10px auto;width:90px", "height:100px;padding:9px;border:4px solid", "height:100px;padding:9px;box-sizing:border-box", "min-height:90px;width:50%"),
    ("the table element itself", "<table style='$'><tr><td>XX XXX<td>X</table>", "padding:9px;border:4px solid;width:200px", "padding:9px;border:4px solid;width:200px;box-sizing:content-box", "margin:0 auto", "margin:auto 0 auto auto;height:90px;padding:7px", "aspect-ratio:2", "aspect-ratio:1;width:150px", "display:block", "display:block;width:300px;overflow:auto", "display:flex", "display:inline-table", "display:contents", "overflow:hidden;width:50px", "overflow:hidden;table-layout:fixed;width:50px"),
    ("*inline tables", "XX <table style='display:inline-table;$'><tr><td>X<td style='font-size:40px'>X<tr><td>X</table> XX", "", "vertical-align:middle", "vertical-align:bottom", "margin:9px;border:3px solid", "vertical-align:last baseline", "height:120px", "width:50%"),
    ("the baseline of an inline table", "XX <table style='display:inline-table;border:2px solid'>$</table> XX", "", "<caption>X</caption><tr><td>XX", "<tr><td>", "<tr style='height:30px'>", "<tr><td style='vertical-align:top'>X<td style='font-size:9px'>X", "<tbody><tbody><tr><td>X"),
    ("positioned boxes in parts", "<table border=1 style='$1'><tbody style='$2'><tr style='$3'><td style='$4'>XX[position:absolute;right:5px;bottom:3px;width:50%;height:9px|]<td>XXX<br>X</table>", "~~~position:relative", "~~position:relative~", "~position:relative~~", "position:relative~~~", "~~~", "~~transform:translateX(5px)~", "~~~position:relative;vertical-align:bottom;top:9px"),
    ("static position in a cell", "<table border=1 style='position:relative;height:90px'><tr><td style='vertical-align:$'>XX[position:absolute;width:10px;height:9px|]<td>X<br>X</table>", "top", "middle", "bottom"),
    ("absolute parts", "<table border=1><tr style='$1'><td>X<td style='$2'>XX<td>XXX</table>", "~position:absolute", "~float:left", "position:absolute~", "~position:sticky;left:0", "~display:block", "~display:none", "display:none~", "display:contents~", "display:block~", "~display:contents"),
    ("overflow in parts", "<table style='$1;width:80px'><tr><td style='$2'>XXXXXX<td><div style='$3'>XXXXXXX XX</div></table>", "~~overflow:auto", "~overflow:hidden~", "table-layout:fixed~overflow:hidden~", "table-layout:fixed~~overflow:auto", "table-layout:fixed~overflow:hidden;text-overflow:ellipsis;white-space:nowrap~overflow:hidden;height:15px", "overflow:auto~max-width:30px;overflow:hidden~"),
    ("a table that scrolls", f"[overflow:auto;width:$1;height:$2;padding:5px|<table style='$3'>{THREE}</table>]", "100px~40px~", "100px~auto~width:100%", "100px~40px~width:300px;margin:9px", "300px~200px~height:100%", "min-content~auto~", "max-content~auto~width:50%"),
    ("sections in odd order", f"<table border=1>$</table>", "<tfoot><tr><td>X<tbody><tr><td>XX<thead><tr><td>XXX", "<tbody><tr><td>X<thead><tr><td>XX<thead><tr><td>XXX<tfoot><tr><td>X X<tfoot><tr><td>X", "<tr><td>X<col width=90><tr><td>X", "<tfoot><tbody><thead>", "<thead><tr><td rowspan=5>X<tbody><tr><td>X"),
    ("*visibility: collapse", f"<style>$1{{visibility:collapse}}</style><table style='$2'><colgroup><col><col></colgroup><col><thead>{NINE}<tbody><tr><td colspan=2>XXXX<td rowspan=2>X<br>X<br>X<tr><td>X<td>XX</table>", *(f"{p}~{t}" for p in ("tr:nth-child(2)", "col:nth-child(2)", "thead", "tbody", "colgroup", "td:first-child", "table") for t in ("", "width:300px;height:250px;border-spacing:7px"))),
    ("cells of another direction", "<table border=1 style='$1'><tr><td style='writing-mode:$2'>XX XXX<td>X XX<tr style='writing-mode:$2'><td>XXX<td>X</table>", *(f"{t}~{w}" for t in ("", "width:200px;height:200px", "writing-mode:vertical-lr") for w in ("vertical-rl", "vertical-lr;direction:rtl", "horizontal-tb"))),
    ("right to left by attribute", "<table dir=rtl border=1 width=$><col width=50><tr><td>X<td colspan=2>XX<tr><td dir=ltr>X X<td>X<td>XXX</table>", "auto", "300"),
    ("beside floats and margins", "[width:250px|[float:left;width:90px;height:30px|]<table style='$'><tr><td>XX XXX<td>XX</table>[margin:20px 0;height:9px|]]", "", "margin:12px 0", "width:100%", "width:70px", "float:right", "clear:left", "margin-left:30px"),
    ("shrink to fit", "[width:$2|[$1|<table style='$3'><tr><td style='$4'>XX XXX<td>XX</table>]]", *(f"{s}~{w}~{t}" for s in ("float:left", "display:inline-block", "position:absolute", "display:flex", "width:min-content") for w in ("90px", "400px") for t in ("~", "width:100%~", "~width:10%", "width:50%~width:100%"))),
    ("a table as an item", "[display:flex;$1;width:300px;height:150px|<table style='$2'><tr><td>XX XXX<td>XX</table>[flex:1|X]]", *(f"{f}~{t}" for f in ("", "flex-direction:column", "align-items:center") for t in ("", "flex:1", "width:100%", "min-width:0;flex:1 1 0", "height:50%", "align-self:stretch"))),
    ("an absolute table", "[position:relative;width:300px;height:150px|<table style='position:absolute;$'><tr><td>XX XXX<td>XX</table>]", "", "left:0;right:0", "inset:0", "inset:0;margin:auto", "right:5px;bottom:9px;width:50%;height:50%"),
    ("tables in tables", "<table style='width:$1' border=1><tr><td>X<td><table style='$2'><tr><td>XX XX<td style='width:50%'><table style='width:100%;height:100%'><tr><td>X XX<td>X</table></table><tr><td colspan=2 style='height:80px'><table style='height:100%'><tr><td>X</table></table>", *(f"{w}~{t}" for w in ("auto", "100%", "150px") for t in ("", "width:100%", "width:50%;height:100%", "table-layout:fixed;width:100%", "width:200px"))),
    ("what stands in cells", "<table border=1><tr><td>$<td>X</table>", "<ul><li>X<li>XX</ul>", "<p>X<p>XX", "[float:left|XX]", "[float:left|XX]XX XX", "[margin:20px|X]", "<img src=pic.png>", "<br>", "&nbsp;", "XX<br>", "<hr>", "[display:inline-flex|<i></i>X]", "<button>XX</button>", "<pre>X  X\nXX</pre>"),
    ("boxes of a table's parts", f"<table style='border:3px solid;border-spacing:4px 6px;margin:7px;padding:5px'><caption>XX</caption><colgroup span=2></colgroup><col style='width:70px'><thead style='padding:9px;margin:5px'>{NINE}<tbody style='height:200px'><tr style='width:9px;margin:9px;padding:9px;border:5px solid'><td style='margin:9px'>X</table>"),
    ("an empty table", "<table style='$1'>$2</table>[height:3px|]", "~", "border:3px solid;padding:4px~", "width:50px;height:30px~", "~<tr>", "border-spacing:9px~<tr><tr>", "~<tbody>", "~<col width=50>", "~<caption>X</caption>", "border-collapse:collapse;border:9px solid~", "~<tr><td>"),
]
QUIRKS = {
    "fonts and heights": "<body style='font:30px/40px Ahem'><style>@font-face{font-family:Ahem;src:url(Ahem.ttf)}</style><table height=50%><tr><td>X<td height=30>XX</table>XX", "nowrap": "<table width=100 border=1><tr><td nowrap width=60>one two three four<td>one two</table>",
    "pictures in cells": "<table border=1 cellspacing=0 cellpadding=0><tr><td><img src=dot.png><td><img src=dot.png><br><tr><td height=50 valign=bottom><img src=dot.png></table>", "percent heights": "<table style='height:100%;width:50%'><tr height=20%><td>a<tr><td><div style='height:50%;background:red'>b</div></table>",
    "box-sizing": "<table style='width:200px;height:100px;padding:10px;border:5px solid'><tr><td width=50 height=40 style='padding:10px'>a<td>b</table>", "centre": "<center><table width=300><tr><td><table><tr><td>a</table></table></center><div align=right><table><tr><td>b</table></div>",
    "a table in a paragraph": "<p>one<table><tr><td>two</table>three", "borders without a style": "<table border=1 bordercolor=red bgcolor=#eee><tr bgcolor=blue height=30><td background=dot.png width=10%>a<th width=0>b c</table>", "unitless widths": "<style>td{width:80;height:30}</style><table><tr><td>a<td>b</table>",
}
TEXTS = {
    "cells and rows": "<table><tr><td>a<td>b<td>c<tr><td>1<td><td>3<tr><td>x</table>after", "caption and sections": "before<table><tfoot><tr><td>foot<td>1</tfoot><caption>Cap <b>bold</b></caption><thead><tr><th>h1<th>h2</thead><tbody><tr><td>a<td>b</table>", "spans": "<table><tr><td colspan=2>wide<td>c<tr><td rowspan=2>tall<td>b<td>c<tr><td>b2<td>c2</table>",
    "blocks in cells": "<table><tr><td><p>one</p><p>two</p><td>b<br>c<td><ul><li>x<li>y</ul><tr><td>d<td>e</table>", "a table in a table": "<table><tr><td>a<td><table><tr><td>i<td>j<tr><td>k<td>l</table><td>z<tr><td>m</table>", "hidden cells": "<table><tr><td>a<td style='display:none'>no<td style='visibility:hidden'>no<td>d<tr style='visibility:collapse'><td>gone<tr style='display:none'><td>no<tr><td>e</table>",
    "other elements": "<div style='display:table'><div style='display:table-row'><div style='display:table-cell'>a</div><div style='display:table-cell'>b</div></div><div style='display:table-row'><span style='display:table-cell'>c</span></div></div>", "stray cells and inline tables": "x<span style='display:table-cell'>a</span> <span style='display:table-cell'>b</span>y <table style='display:inline-table'><tr><td>c<td>d<tr><td>e</table> z",
    "a table made of blocks": "<style>table,tr,td{display:block}</style><table><tr><td>a<td>b<tr><td>c</table>", "a table in a flexbox": "<div style='display:flex'><b>a</b><table><tr><td>b<td>c</table><i>d</i></div>",
}

# --- 3. generated pages ---

TABLE = {"width": (.4, ["100%", "50%", "300px", "120px", "min-content"]), "height": (.15, ["150px", "50%"]), "border-spacing": (.4, ["0", "5px", "3px 8px"]), "border-collapse": (.25, ["collapse"]), "table-layout": (.2, ["fixed"]), "border": (.3, ["1px solid", "5px solid"]), "padding": (.1, ["6px"]), "margin": (.2, ["8px", "0 auto", "-5px 10px"]),
         "direction": (.08, ["rtl"]), "writing-mode": (.04, ["vertical-rl"]), "caption-side": (.2, ["bottom"]), "display": (.08, ["inline-table"]), "vertical-align": (.1, ["top"]), "box-sizing": (.1, ["content-box"])}
ROW = {"height": (.12, ["40px", "20%", "0"]), "visibility": (.03, ["collapse"]), "vertical-align": (.2, ["top", "baseline", "bottom"]), "border": (.1, ["4px solid"]), "position": (.04, ["relative;left:4px"]), "display": (.02, ["none"])}
CELL = {"width": (.25, ["50px", "20%", "0", "35%", "110px"]), "height": (.12, ["40px", "30%"]), "min-width": (.05, ["80px"]), "max-width": (.05, ["40px"]), "padding": (.25, ["0", "7px", "2px 12px"]), "border": (.25, ["1px solid", "3px solid", "0 none", "6px double"]), "vertical-align": (.2, ["top", "baseline", "bottom", "middle"]), "white-space": (.08, ["nowrap"]),
        "font-size": (.1, ["10px", "33px"]), "writing-mode": (.03, ["vertical-lr"]), "display": (.02, ["none", "block"]), "overflow": (.04, ["hidden"]), "position": (.04, ["relative;top:5px"]), "box-sizing": (.08, ["border-box"])}


def some(r, values):
    """Most rows and cells are plain, as in real tables. With a style on each of them hardly a page would be right before all are."""
    return styled(r, values) if r.random() < .3 else ""


def row(r, columns, child):
    cells = "".join(f'<{r.choice(["td", "td", "td", "th"])} colspan={r.choice([1] * 7 + [2, 3])} rowspan={r.choice([1] * 7 + [2, 0])} style="{some(r, CELL)}">{child() if r.random() < .3 else " ".join("X" * r.randint(1, 5) for _ in range(r.randint(0, 4)))}' for _ in range(r.choice([columns] * 4 + [1, columns + 1])))
    return f'<tr style="{some(r, ROW)}">{cells}'


def table_box(r, style, child):
    """A table has a style of its own: the sizes of a flex item would hide most of what a table does."""
    columns, parts = r.randint(1, 4), []
    if r.random() < .25:
        parts.append(f"<caption>{'XX ' * r.randint(1, 5)}</caption>")
    if r.random() < .3:
        parts.append("".join(f'<col span={r.choice([1, 1, 2])} style="width:{r.choice(["auto", "40px", "15%", "90px"])}">' for _ in range(r.randint(1, columns))))
    for tag in r.choice([["tbody"], ["tbody"], ["thead", "tbody"], ["tfoot", "tbody", "tbody"]]):
        parts.append(f"\n<{tag}>" + "".join(row(r, columns, child) for _ in range(r.randint(1, 3))) + f"</{tag}>")
    return f'\n<table style="{styled(r, TABLE)}">{"".join(parts)}</table>'


def fill():
    flex.documents(DOCUMENTS)
    rules("rules", TABLES, SHEET)
    for name, html in QUIRKS.items():
        add("rules", f"quirks: {name}", f"<style>{ARIAL}</style>{html}" if "Ahem" not in html else html)
    flex.generated("random", 300, table_box)
    flex.generated("mixed", 200, table_box, flex.flex_box, flex.block_box, flex.float_box)
    for name, html in (TEXTS | DOCUMENTS).items():
        add("text", name, html if html[:1] == "<" and "<html" in html else f"<!DOCTYPE html><meta charset=utf-8>{html}")


if __name__ == "__main__":
    sys.exit(flex.run("tables", __doc__, fill))
