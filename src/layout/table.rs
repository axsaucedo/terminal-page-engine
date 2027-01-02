//! Tables: which cell stands where, how wide the columns are, how high the rows, and which border wins where two meet.

use super::geometry::{Axes, Flow};
use super::position::{Edge, Waiting, moved};
use super::sizes::asked;
use super::tree::{BoxId, BoxTree, Kind, is_away};
use super::{At, Available, Frame, Inner, Layout, Placed, Space, Work, scrolls};
use crate::parse::names as n;
use crate::parse::tree::Tree;
use crate::style::properties::{
    BorderCollapse, BoxSizing, CaptionSide, Computed, Display, Line as Stroke, Pair, Px, Size, TableLayout,
    VerticalAlign, Visibility,
};
use crate::style::values::{Color, Ink, Length, snap};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

/// The parts of a table by their places. It hangs only on the page and never on a size.
#[derive(Default)]
pub struct Grid {
    /// Above and below.
    captions: [Vec<BoxId>; 2],
    groups: Vec<Group>,
    rows: Vec<Row>,
    /// Row by row.
    cells: Vec<Cell>,
    columns: Vec<Column>,
    /// For each column whether nothing starts in it, so that it has neither a width nor a gap.
    is_merged: Vec<bool>,
    away: Away,
}

/// The absolute boxes among the parts, each with the number of the part it would stand before.
type Away = Vec<(BoxId, usize)>;

struct Group {
    id: BoxId,
    rows: Range<usize>,
    away: Away,
}

struct Row {
    id: BoxId,
    cells: Range<usize>,
    away: Away,
}

struct Cell {
    id: BoxId,
    rows: Range<usize>,
    columns: Range<usize>,
}

/// The box of a column or of a group of columns. A column in a group comes right after it.
struct Column {
    id: BoxId,
    columns: Range<usize>,
    group: Option<usize>,
}

/// What a column asks for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Track {
    least: f32,
    most: f32,
    percent: Option<f32>,
    is_fixed: bool,
    /// Whether no cell has said anything about it yet.
    is_bare: bool,
}

/// Columns or rows with their gaps, from the first gap on.
struct Line {
    at: Vec<f32>,
    size: Vec<f32>,
    is_gone: Vec<bool>,
    end: f32,
    gap: f32,
}

impl Line {
    /// A whole group that is gone still keeps one gap, from its first track on. The bare ones have a size but no gap.
    fn new(size: Vec<f32>, is_gone: Vec<bool>, gap: f32, keeps_gap: &[usize], bare: &[usize]) -> Line {
        let mut end = gap;
        let at = size.iter().zip(&is_gone).enumerate().map(|(at, (size, is_gone))| {
            end += if keeps_gap.contains(&at) { gap } else { 0.0 };
            // What is gone keeps to the end of what stands before it.
            let is_bare = bare.contains(&at);
            let at = if *is_gone || is_bare { (end - gap).max(gap) } else { end };
            end += if *is_gone { 0.0 } else { size + if is_bare { 0.0 } else { gap } };
            at
        });
        let at = at.collect();
        Line { at, size, is_gone, end, gap }
    }

    /// Where these tracks start, and how long they are together.
    fn span(&self, tracks: &Range<usize>) -> (f32, f32) {
        let mut shown = tracks.clone().filter(|track| !self.is_gone[*track]);
        let Some(first) = shown.next() else {
            let at = self.at.get(tracks.start).copied().unwrap_or(self.end);
            return (if tracks.is_empty() { at - self.gap } else { at }, 0.0);
        };
        let last = shown.next_back().unwrap_or(first);
        (self.at[first], self.at[last] + self.size[last] - self.at[first])
    }

    /// The same for all of them.
    fn whole(&self) -> (f32, f32) {
        self.span(&(0..self.size.len()))
    }
}

/// What is known of the height of a row while the heights are shared out.
#[derive(Clone, Copy, Default)]
struct Height {
    size: f32,
    percent: Option<f32>,
    is_fixed: bool,
    /// Whether a cell that goes on in the next row starts here.
    starts_span: bool,
    baseline: Option<f32>,
}

/// The number in an attribute of an element, as HTML reads it.
fn number(tree: &Tree, boxes: &BoxTree, id: BoxId, name: n::Name) -> Option<usize> {
    let text = tree.attr(boxes.boxes[id].node?, name)?.trim_ascii_start();
    let text = text.strip_prefix('+').unwrap_or(text);
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    (end > 0).then(|| text[..end].parse().unwrap_or(usize::MAX))
}

/// The grids of all tables, and the halves of the borders that win for each cell and each table whose borders collapse.
pub fn grids(tree: &Tree, boxes: &mut BoxTree) -> (HashMap<BoxId, Rc<Grid>>, HashMap<BoxId, [f32; 4]>) {
    let (mut grids, mut borders) = (HashMap::new(), HashMap::new());
    for id in 0..boxes.boxes.len() {
        if boxes.boxes[id].kind != Kind::Table {
            continue;
        }
        let grid = grid(tree, boxes, id);
        let style = boxes.boxes[id].style.clone();
        if style.list.border_collapse == BorderCollapse::Collapse {
            let edges = collapse(boxes, id, &grid, &mut borders);
            boxes.edges.extend(edges);
        }
        // All parts run as the table does, whatever they say themselves.
        let parts = grid.groups.iter().map(|group| group.id).chain(grid.rows.iter().map(|row| row.id));
        for part in parts.chain(grid.columns.iter().map(|column| column.id)) {
            let own = &mut boxes.boxes[part].style;
            if Flow::of(own) != Flow::of(&style) {
                let text = Rc::make_mut(&mut Rc::make_mut(own).text);
                (text.writing_mode, text.direction) = (style.text.writing_mode, style.text.direction);
            }
        }
        grids.insert(id, Rc::new(grid));
    }
    (grids, borders)
}

/// Two sets that go by where a box stands. First the tables that ask their parent for so much width that the percentages of their columns are
/// met: in a cell or a flexbox none does. Then the boxes that scroll and are a part of the height of a cell: they do not make it higher.
pub fn standing(boxes: &BoxTree) -> [HashSet<BoxId>; 2] {
    let [mut wide, mut short] = [HashSet::new(), HashSet::new()];
    let has_height = |id: BoxId| matches!(asked(&boxes.boxes[id].style).block[0], Size::Length(Length::Px(_)));
    let mut open: Vec<(BoxId, bool, bool)> = boxes.root.iter().map(|root| (*root, false, false)).collect();
    while let Some((id, is_held, is_known)) = open.pop() {
        let boxed = &boxes.boxes[id];
        let is_held = is_held && !is_away(&boxed.style);
        let is_cell = boxed.style.layout.display == Display::TableCell;
        if boxed.kind == Kind::Table && !is_held && !matches!(asked(&boxed.style).inline[0], Size::MinContent | Size::MaxContent) {
            wide.insert(id);
        }
        let is_known = match boxed.kind {
            Kind::Table => has_height(id),
            Kind::TablePart => is_known,
            _ => is_cell && (is_known || has_height(id)),
        };
        for &child in &boxed.children {
            let style = &boxes.boxes[child].style;
            if is_cell && is_known && scrolls(style) && matches!(asked(style).block[0], Size::Length(Length::Percent(_))) {
                short.insert(child);
            }
            open.push((child, is_held || is_cell || boxed.kind == Kind::Flex, is_known));
        }
    }
    [wide, short]
}

fn grid(tree: &Tree, boxes: &BoxTree, id: BoxId) -> Grid {
    let display = |id: BoxId| boxes.boxes[id].style.layout.display;
    let children = |id: BoxId| boxes.boxes[id].children.iter().copied();
    let mut grid = Grid::default();
    let mut groups = Vec::new();
    let (mut has_head, mut has_foot, mut columns) = (false, false, 0);
    for child in children(id) {
        if is_away(&boxes.boxes[child].style) {
            grid.away.push((child, groups.len()));
            continue;
        }
        match display(child) {
            Display::TableCaption => {
                let is_below = boxes.boxes[child].style.list.caption_side == CaptionSide::Bottom;
                grid.captions[is_below as usize].push(child);
            }
            Display::TableColumn | Display::TableColumnGroup => {
                let start = columns;
                let group = grid.columns.len();
                let mut add = |id: BoxId, group| {
                    let span = number(tree, boxes, id, n::SPAN).unwrap_or(1).clamp(1, 1000);
                    grid.columns.push(Column { id, columns: columns..columns + span, group });
                    columns += span;
                };
                add(child, None);
                if boxes.boxes[child].children.iter().any(|child| display(*child) == Display::TableColumn) {
                    columns = start;
                    for column in children(child) {
                        let span = number(tree, boxes, column, n::SPAN).unwrap_or(1).clamp(1, 1000);
                        grid.columns.push(Column { id: column, columns: columns..columns + span, group: Some(group) });
                        columns += span;
                    }
                    grid.columns[group].columns = start..columns;
                }
            }
            kind => {
                // The first head and the first foot go to their ends, and any other is a group like all.
                let place = match kind {
                    Display::TableHeaderGroup if !std::mem::replace(&mut has_head, true) => 0,
                    Display::TableFooterGroup if !std::mem::replace(&mut has_foot, true) => 2,
                    _ => 1,
                };
                groups.push((place, child));
            }
        }
    }
    groups.sort_by_key(|(place, _)| *place);
    // A column that nothing starts in counts if it says how wide it is.
    let has_width = |column: &Column| {
        let own = |id: BoxId| *asked(&boxes.boxes[id].style).inline[0] != Size::Auto;
        own(column.id) || column.group.is_some_and(|group| own(grid.columns[group].id))
    };
    let mut starts: Vec<bool> = vec![false; columns];
    for column in &grid.columns {
        if has_width(column) {
            starts[column.columns.clone()].fill(true);
        }
    }
    for (_, group) in groups {
        let first = grid.rows.len();
        let rows: Vec<BoxId> = children(group).filter(|row| !is_away(&boxes.boxes[*row].style)).collect();
        let end = first + rows.len();
        // For each column the rows that a cell from above still covers, with this one.
        let mut covered: Vec<usize> = Vec::new();
        let mut row = first;
        let mut away = Vec::new();
        for child in children(group) {
            if is_away(&boxes.boxes[child].style) {
                away.push((child, row));
                continue;
            }
            let first_cell = grid.cells.len();
            let mut column = 0;
            let mut away = Vec::new();
            for cell in children(child) {
                while covered.get(column).is_some_and(|rows| *rows > 0) {
                    column += 1;
                }
                if is_away(&boxes.boxes[cell].style) {
                    away.push((cell, column));
                    continue;
                }
                let is_cell = boxes.boxes[cell]
                    .node
                    .and_then(|node| tree.element(node))
                    .is_some_and(|e| e.name == n::TD || e.name == n::TH);
                let span = |name| number(tree, boxes, cell, name).filter(|_| is_cell).unwrap_or(1);
                let columns = column..column + span(n::COLSPAN).clamp(1, 1000);
                let rows = match span(n::ROWSPAN) {
                    0 => end - row,
                    rows => rows.min(end - row),
                };
                if covered.len() < columns.end {
                    covered.resize(columns.end, 0);
                }
                if starts.len() < columns.end {
                    starts.resize(columns.end, false);
                }
                starts[column] = true;
                // A wide cell can lie over one from above that goes on further down.
                covered[columns.clone()].iter_mut().for_each(|covered| *covered = rows.max(*covered));
                column = columns.end;
                grid.cells.push(Cell { id: cell, rows: row..row + rows, columns });
            }
            covered.iter_mut().for_each(|rows| *rows = rows.saturating_sub(1));
            grid.rows.push(Row { id: child, cells: first_cell..grid.cells.len(), away });
            row += 1;
        }
        // A group without rows can still be high. The height is that of a row which is no box.
        if first == end && *asked(&boxes.boxes[group].style).block[0] != Size::Auto {
            grid.rows.push(Row { id: group, cells: grid.cells.len()..grid.cells.len(), away: Away::new() });
            grid.groups.push(Group { id: group, rows: first..first + 1, away });
            continue;
        }
        grid.groups.push(Group { id: group, rows: first..end, away });
    }
    let is_fixed = is_fixed(&boxes.boxes[id].style);
    grid.is_merged = starts.into_iter().map(|starts| !starts && !is_fixed).collect();
    grid
}

/// Whether only the first row and the columns say how wide the columns are.
fn is_fixed(style: &Computed) -> bool {
    style.layout.table_layout == TableLayout::Fixed && !matches!(asked(style).inline[0], Size::Auto | Size::MaxContent)
}

/// The most places of a table, rows times columns, whose borders collapse.
const MOST_PLACES: usize = 4_000_000;

/// The widest border wins at each edge between two cells, and one that is hidden wins over all. Each side takes half of it.
fn collapse(boxes: &BoxTree, id: BoxId, grid: &Grid, out: &mut HashMap<BoxId, [f32; 4]>) -> HashMap<BoxId, [Option<super::tree::Edge>; 4]> {
    let flow = Flow::of(&boxes.boxes[id].style);
    // What nothing starts in at the end is no part of the table.
    let columns = grid.is_merged.iter().rposition(|is_merged| !is_merged).map_or(0, |last| last + 1);
    let rows = grid.rows.len();
    if rows * columns > MOST_PLACES {
        return HashMap::new();
    }
    let within = |c: &Range<usize>| c.start.min(columns)..c.end.min(columns);
    // A width of infinity stands for hidden.
    let sides = |id: BoxId| {
        let style = &boxes.boxes[id].style;
        let b = &style.border;
        let kind = match style.layout.display {
            Display::TableCell => 5,
            Display::TableRow => 4,
            Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => 3,
            Display::TableColumn => 2,
            Display::TableColumnGroup => 1,
            _ => 0,
        };
        let side = |Px(width): Px, line: Stroke, ink: Ink| {
            let width = if line == Stroke::Hidden { f32::INFINITY } else { width };
            let order = [Stroke::Inset, Stroke::Groove, Stroke::Outset, Stroke::Ridge, Stroke::Dotted, Stroke::Dashed, Stroke::Solid, Stroke::Double];
            let rank = order.iter().position(|other| *other == line).map_or(0, |at| at + 1);
            Winner { width, rank, kind, line, color: ink.color(style.text.color) }
        };
        flow.sides([
            side(b.border_top_width, b.border_top_style, b.border_top_color),
            side(b.border_right_width, b.border_right_style, b.border_right_color),
            side(b.border_bottom_width, b.border_bottom_style, b.border_bottom_color),
            side(b.border_left_width, b.border_left_style, b.border_left_color),
        ])
    };
    const NONE: Winner = Winner { width: 0.0, rank: 0, kind: 0, line: Stroke::None, color: Color::BLACK };
    let mut across = vec![NONE; (rows + 1) * columns];
    let mut along = vec![NONE; rows * (columns + 1)];
    let mut put = |id: BoxId, r: &Range<usize>, c: &Range<usize>| {
        if r.is_empty() || c.is_empty() {
            return;
        }
        let sides = sides(id);
        for column in c.clone() {
            for (row, width) in [(r.start, sides.block_start), (r.end, sides.block_end)] {
                across[row * columns + column].meet(width);
            }
        }
        for row in r.clone() {
            for (column, width) in [(c.start, sides.inline_start), (c.end, sides.inline_end)] {
                along[row * (columns + 1) + column].meet(width);
            }
        }
    };
    put(id, &(0..rows), &(0..columns));
    for column in &grid.columns {
        put(column.id, &(0..rows), &within(&column.columns));
    }
    for group in &grid.groups {
        put(group.id, &group.rows, &(0..columns));
    }
    for (at, row) in grid.rows.iter().enumerate() {
        put(row.id, &(at..at + 1), &(0..columns));
    }
    for cell in &grid.cells {
        put(cell.id, &cell.rows, &within(&cell.columns));
    }
    // Chromium keeps the edges of all rows in one list, and each row is only as long there as the last column of a cell that spans or of a part with a border says. The end
    // of a longer row is read past that, so it is an edge of a later row. That is a fault of it, but every page with borders at only some of its
    // cells is laid out by it.
    let is_drawn = |id: BoxId| {
        let sides = sides(id);
        [sides.inline_start, sides.inline_end, sides.block_start, sides.block_end].map(|side| side.rank > 0 || !side.width.is_finite())
    };
    // The start of a row, a group or the table is known without how long they are.
    let long = |id: BoxId| match is_drawn(id) {
        [_, end, start, below] if end || start || below => columns,
        [starts, ..] => starts as usize,
    };
    let wide = |id: BoxId, end: usize| if is_drawn(id).contains(&true) { end.min(columns) } else { 0 };
    let parts = [id].into_iter().chain(grid.groups.iter().map(|group| group.id)).chain(grid.rows.iter().map(|row| row.id)).map(long);
    let parts = parts.chain(grid.columns.iter().map(|column| wide(column.id, column.columns.end)));
    let known = parts.chain(grid.cells.iter().map(|cell| if cell.rows.len() + within(&cell.columns).len() > 2 { cell.columns.end.min(columns) } else { wide(cell.id, cell.columns.end) })).max().unwrap_or(0) + 1;
    let end = |row: usize, column: usize| {
        let at = row * known + column;
        let (row, column) = (at / known, at % known);
        if row < rows { along[row * (columns + 1) + column] } else { NONE }
    };
    let half = |sides: &mut dyn Iterator<Item = Winner>| {
        sides.map(|side| if side.width.is_finite() { side.width / 2.0 } else { 0.0 }).fold(0.0, f32::max)
    };
    let most = |sides: &mut dyn Iterator<Item = Winner>| {
        let most = sides.reduce(|a, b| if b.width > a.width { b } else { a }).filter(|side| side.width.is_finite() && side.width > 0.0);
        most.map(|side| super::tree::Edge { width: side.width, line: side.line, color: side.color })
    };
    let edges = |r: &Range<usize>, sides: &Range<usize>, c: &Range<usize>| super::geometry::Sides {
        inline_start: half(&mut sides.clone().map(|row| along[row * (columns + 1) + c.start])),
        inline_end: half(&mut sides.clone().map(|row| if c.start < known { end(row, c.end) } else { NONE })),
        block_start: half(&mut c.clone().map(|column| across[r.start * columns + column])),
        block_end: half(&mut c.clone().map(|column| across[r.end * columns + column])),
    };
    let mut drawn = HashMap::new();
    for cell in &grid.cells {
        let (r, c) = (&cell.rows, &within(&cell.columns));
        out.insert(cell.id, flow.edges(edges(r, r, c)));
        drawn.insert(cell.id, flow.edges(super::geometry::Sides {
            inline_start: most(&mut r.clone().map(|row| along[row * (columns + 1) + c.start])),
            inline_end: most(&mut r.clone().map(|row| along[row * (columns + 1) + c.end])),
            block_start: most(&mut c.clone().map(|column| across[r.start * columns + column])),
            block_end: most(&mut c.clone().map(|column| across[r.end * columns + column])),
        }));
    }
    let own = if rows == 0 || columns == 0 { [0.0; 4] } else { flow.edges(edges(&(0..rows), &(0..rows), &(0..columns))) };
    out.insert(id, own);
    drawn
}

/// A border on its way to win against the others at the same edge.
#[derive(Clone, Copy)]
struct Winner {
    width: f32,
    /// By the kind of its line, and by the part of the table that it belongs to.
    rank: usize,
    kind: usize,
    line: Stroke,
    color: Color,
}

impl Winner {
    /// The wider one wins, then the stronger line, then the inner part of the table, and then the one that came first.
    fn meet(&mut self, other: Winner) {
        if (other.width, other.rank, other.kind) > (self.width, self.rank, self.kind) {
            *self = other;
        }
    }
}

/// Adds the room to the sizes by weight, in whole 1/64 pixels. The last that takes anything takes the rest.
fn spread(sizes: &mut [f32], weights: &[f32], room: f32) {
    let sum: f64 = weights.iter().map(|weight| *weight as f64).sum();
    let Some(last) = weights.iter().rposition(|weight| *weight > 0.0) else { return };
    let mut left = room;
    for (at, weight) in weights.iter().enumerate().take(last) {
        let share = snap(room as f64 * *weight as f64 / sum);
        sizes[at] += share;
        left -= share;
    }
    sizes[last] += left;
}

/// The percentages, cut where they come to more than 100 together.
fn percents(tracks: &[Track]) -> Vec<Option<f32>> {
    let mut left = 100.0f32;
    let cut = |track: &Track| {
        let percent = track.percent?.min(left);
        left -= percent;
        Some(percent)
    };
    tracks.iter().map(cut).collect()
}

/// Shares a width among columns: first each has its least, then the percentages are met, then the widths that are given, then all have their most.
/// A cell that spans columns takes what they do not have from those without a width first, and widens those with one only if it must.
fn share(tracks: &[Track], width: f32, span: Option<bool>, is_least: bool) -> Vec<f32> {
    let percents = percents(tracks);
    let guess = |step: usize| -> Vec<f32> {
        let one = |(track, percent): (&Track, &Option<f32>)| match percent {
            Some(percent) if step >= 1 => snap(width as f64 * *percent as f64 / 100.0).max(track.least),
            None if step >= if track.is_fixed { 2 } else { 3 } => track.most,
            _ => track.least,
        };
        tracks.iter().zip(&percents).map(one).collect()
    };
    let mut sizes = guess(0);
    for step in 1..4 {
        let room = width - sizes.iter().sum::<f32>();
        if room <= 0.0 {
            return sizes;
        }
        let next = guess(step);
        if next.iter().sum::<f32>() >= width {
            let mut weights: Vec<f32> = next.iter().zip(&sizes).map(|(next, size)| next - size).collect();
            // The rest that rounding leaves goes to the last of the kind that grows, also if it has all it wants.
            let grows = |track: &Track| step == if track.percent.is_some() { 1 } else if track.is_fixed { 2 } else { 3 };
            if let Some(last) = tracks.iter().rposition(grows) {
                weights[last] = weights[last].max(f32::MIN_POSITIVE);
            }
            spread(&mut sizes, &weights, room);
            return sizes;
        }
        sizes = next;
    }
    let pick = |takes: &dyn Fn(usize) -> f32| -> Option<Vec<f32>> {
        let weights: Vec<f32> = (0..tracks.len()).map(takes).collect();
        weights.iter().any(|weight| *weight > 0.0).then_some(weights)
    };
    let of = |is_fixed: bool| {
        move |at: usize| if tracks[at].percent.is_none() && tracks[at].is_fixed == is_fixed { tracks[at].most } else { 0.0 }
    };
    let open = |at: usize| if tracks[at].percent.is_none() && !tracks[at].is_fixed { 1.0 } else { 0.0 };
    let part = |at: usize| percents[at].unwrap_or(0.0);
    let weights = match span {
        None => pick(&of(false)).or_else(|| pick(&of(true))).or_else(|| pick(&open)).or_else(|| pick(&part)),
        // The least of a cell makes given widths larger before it makes parts of the whole larger, which would make the whole wider still. Where a
        // column is still empty, all of a cell goes there first.
        Some(_) if is_least && pick(&of(true)).is_some() || tracks.iter().any(|track| track.is_bare) => pick(&of(false)).or_else(|| pick(&open)).or_else(|| pick(&of(true))).or_else(|| pick(&part)),
        Some(_) => pick(&of(false)).or_else(|| pick(&part)).or_else(|| pick(&open)).or_else(|| pick(&of(true))),
    };
    if span == Some(false) && tracks.iter().all(|track| track.percent.is_none() && track.is_fixed) {
        return sizes;
    }
    let weights = weights.unwrap_or_else(|| vec![1.0; tracks.len()]);
    let room = width - sizes.iter().sum::<f32>();
    spread(&mut sizes, &weights, room);
    sizes
}

/// The same where only widths that are given count: what is left goes to the columns without any.
fn share_fixed(tracks: &[Track], width: f32) -> Vec<f32> {
    let mut sizes: Vec<f32> = tracks.iter().map(|track| if track.percent.is_none() { track.most } else { 0.0 }).collect();
    let room = (width - sizes.iter().sum::<f32>()).max(0.0);
    let percent: Vec<f32> =
        tracks.iter().map(|track| track.percent.map_or(0.0, |percent| width * percent / 100.0 + track.least)).collect();
    let sum: f32 = percent.iter().sum();
    spread(&mut sizes, &percent, snap(sum.min(room) as f64));
    let room = width - sizes.iter().sum::<f32>();
    if room <= 0.0 {
        return sizes;
    }
    let is_open = |track: &Track| track.percent.is_none() && !track.is_fixed;
    let mut weights: Vec<f32> = tracks.iter().map(|track| if is_open(track) { 1.0 } else { 0.0 }).collect();
    if !tracks.iter().any(is_open) {
        weights = tracks.iter().map(|track| if track.percent.is_none() { track.most } else { 0.0 }).collect();
        if weights.iter().all(|weight| *weight == 0.0) {
            weights = percent;
        }
        if weights.iter().all(|weight| *weight == 0.0) {
            weights = vec![1.0; tracks.len()];
        }
    }
    spread(&mut sizes, &weights, room);
    sizes
}

/// Makes rows higher until they fill the target together with the gaps between them.
fn grow(heights: &mut [Height], rows: &[usize], room: f32, basis: Option<f32>, is_span: bool) {
    let room = to_percent(heights, rows, room, basis);
    if room <= 0.0 {
        return;
    }
    let is_open = |row: &Height| !row.is_fixed && (row.percent.is_none() || basis.is_none());
    if is_span {
        // The first row starts this cell itself. Where others start further down, the height may be needed anyway.
        let starts: Vec<usize> = rows.iter().copied().skip(1).filter(|row| heights[*row].starts_span).collect();
        if !starts.is_empty() {
            let mut sizes: Vec<f32> = starts.iter().map(|row| heights[*row].size).collect();
            spread(&mut sizes, &vec![1.0; starts.len()], room);
            starts.iter().zip(sizes).for_each(|(row, size)| heights[*row].size = size);
            return;
        }
    }
    let mut pick = |takes: &dyn Fn(&Height) -> f32| {
        let weights: Vec<f32> = rows.iter().map(|row| takes(&heights[*row])).collect();
        let is_any = weights.iter().any(|weight| *weight > 0.0);
        if is_any {
            let mut sizes: Vec<f32> = rows.iter().map(|row| heights[*row].size).collect();
            spread(&mut sizes, &weights, room);
            rows.iter().zip(sizes).for_each(|(row, size)| heights[*row].size = size);
        }
        is_any
    };
    let _ = pick(&|row| if is_open(row) { row.size } else { 0.0 })
        || !is_span && pick(&|row| if is_open(row) { 1.0 } else { 0.0 })
        || pick(&|row| row.size)
        || {
            if is_span {
                if let Some(last) = rows.last() {
                    heights[*last].size += room;
                }
                true
            } else {
                pick(&|_| 1.0)
            }
        };
}

/// Gives rows with a percentage what they miss, as far as there is room. Gives back the room that is left.
fn to_percent(heights: &mut [Height], rows: &[usize], room: f32, basis: Option<f32>) -> f32 {
    let Some(basis) = basis.filter(|_| room > 0.0) else { return room };
    let missing = |row: &Height| row.percent.map_or(0.0, |percent| snap((basis * percent / 100.0) as f64) - row.size);
    let weights: Vec<f32> = rows.iter().map(|row| missing(&heights[*row]).max(0.0)).collect();
    let given = weights.iter().sum::<f32>().min(room);
    let mut sizes: Vec<f32> = rows.iter().map(|row| heights[*row].size).collect();
    spread(&mut sizes, &weights, given);
    rows.iter().zip(sizes).for_each(|(row, size)| heights[*row].size = size);
    room - given
}

impl Work<'_> {
    fn grid(&self, id: BoxId) -> Rc<Grid> {
        self.grids.get(&id).cloned().unwrap_or_default()
    }

    /// The gaps between columns and between rows.
    fn gaps(&self, id: BoxId) -> Axes<f32> {
        let list = &self.style(id).list;
        let Pair(Px(inline), Px(block)) = list.border_spacing;
        if list.border_collapse == BorderCollapse::Collapse { Axes::default() } else { Axes::new(inline, block) }
    }

    /// What a cell or a column asks for along the lines of the table.
    fn track_of(&mut self, id: BoxId, table: BoxId) -> Track {
        let style = self.boxes.boxes[id].style.clone();
        let flow = Flow::of(self.style(table));
        let is_cell = style.layout.display == Display::TableCell;
        let is_across = is_cell && Flow::of(&style).is_across(flow);
        let space = Space::unknown(flow.mode).turned(is_across);
        let frame = self.frame(id, &space);
        let edge = match () {
            _ if !is_cell => 0.0,
            _ if is_across => frame.edge.block(),
            _ => frame.edge.inline(),
        };
        let (mut least, mut most) = match () {
            _ if !is_cell => (0.0, 0.0),
            _ if is_across => {
                let size = self.lay(id, &space).size.block;
                (size, size)
            }
            _ => (self.content_size(id, &space, &frame, false), self.content_size(id, &space, &frame, true)),
        };
        let is_border = style.layout.box_sizing == BoxSizing::BorderBox;
        let length = |size: &Size| match size {
            Size::Length(Length::Px(px)) => {
                Some(if is_border { snap(*px as f64).max(edge) } else { snap(*px as f64) + edge })
            }
            _ => None,
        };
        let sizes = if is_cell { asked(&style).turned(is_across).inline } else { along(&style, flow).inline };
        let [size, min, max] = sizes;
        if let Some(max) = length(max) {
            (least, most) = (least.min(max), most.min(max));
        }
        if let Some(min) = length(min) {
            (least, most) = (least.max(min), most.max(min));
        }
        let percent = if let Size::Length(Length::Percent(percent)) = size { Some(*percent) } else { None };
        // No part at all is no wish.
        let percent = percent.filter(|percent| *percent > 0.0);
        let fixed = length(size).map(|size| length(max).map_or(size, |max| size.min(max)));
        // An old page that forbids breaks and gives a width gets it, however little room there is.
        let has = |name| self.boxes.boxes[id].node.is_some_and(|node| self.tree.attr(node, name).is_some());
        if let Some(fixed) = fixed.filter(|_| is_cell && has(n::NOWRAP) && has(n::WIDTH)) {
            least = least.max(fixed);
        }
        if is_fixed(self.style(table)) {
            // Only what is given counts, and a percentage is of the content.
            let edge = if percent.is_some() && !is_border { edge } else { 0.0 };
            return Track { least: edge, most: fixed.unwrap_or(0.0), percent, is_fixed: fixed.is_some(), is_bare: false };
        }
        Track { least, most: fixed.map_or(most, |fixed| fixed.max(least)), percent, is_fixed: fixed.is_some(), is_bare: false }
    }

    /// The columns with what all cells ask of them. The same for every width of the table.
    fn tracks(&mut self, id: BoxId, grid: &Grid) -> Rc<Vec<Track>> {
        if let Some(known) = self.tracks.get(&id) {
            return known.clone();
        }
        let gap = self.gaps(id).inline;
        let is_fixed = is_fixed(self.style(id));
        let mut tracks = vec![Track { is_bare: true, ..Track::default() }; grid.is_merged.len()];
        for column in &grid.columns {
            let has_columns = grid.columns.iter().any(|other| other.group.is_some_and(|at| grid.columns[at].id == column.id));
            if has_columns {
                continue;
            }
            let mut own = self.track_of(column.id, id);
            if let Some(group) = column.group.filter(|_| !own.is_fixed && own.percent.is_none()) {
                let least = own.least;
                own = self.track_of(grid.columns[group].id, id);
                own.least = own.least.max(least);
            }
            tracks[column.columns.clone()].fill(Track { is_bare: true, ..own });
        }
        if is_fixed {
            for cell in &grid.cells[grid.rows.first().map_or(0..0, |row| row.cells.clone())] {
                let own = self.track_of(cell.id, id);
                let count = cell.columns.len() as f32;
                let size = snap(((own.most - gap * (count - 1.0)) / count).max(0.0) as f64);
                for track in &mut tracks[cell.columns.clone()] {
                    if !track.is_fixed && track.percent.is_none() && (own.is_fixed || own.percent.is_some()) {
                        *track = Track {
                            is_bare: false,
                            least: if count == 1.0 { own.least } else { 0.0 },
                            most: size,
                            percent: own.percent.map(|percent| percent / count),
                            is_fixed: own.is_fixed,
                        };
                    }
                }
            }
            for track in &mut tracks {
                track.most = if track.is_fixed { track.most } else { 0.0 };
                if track.percent.is_none() {
                    track.least = track.most;
                }
            }
            let tracks = Rc::new(tracks);
            self.tracks.insert(id, tracks.clone());
            return tracks;
        }
        let shown = |cell: &Cell| -> Vec<usize> { cell.columns.clone().filter(|at| !grid.is_merged[*at]).collect() };
        let mut spans = Vec::new();
        for cell in &grid.cells {
            if self.is_over() {
                break;
            }
            let own = self.track_of(cell.id, id);
            if cell.columns.len() > 1 {
                spans.push((cell.columns.len(), shown(cell), own));
                continue;
            }
            let track = &mut tracks[cell.columns.start];
            track.is_bare = false;
            track.least = track.least.max(own.least);
            track.percent = match (track.percent, own.percent) {
                (Some(one), Some(other)) => Some(one.max(other)),
                (one, other) => one.or(other),
            };
            // A width that is given counts more than any content.
            if own.is_fixed == track.is_fixed {
                track.most = track.most.max(own.most);
            } else if own.is_fixed {
                (track.most, track.is_fixed) = (own.most, true);
            }
        }
        tracks.iter_mut().for_each(|track| track.most = track.most.max(track.least));
        // The order goes by the columns that a cell names, also those that nothing starts in.
        spans.sort_by_key(|(count, columns, _)| (*count, columns.first().copied()));
        for (_, columns, own) in spans {
            let mut inside: Vec<Track> = columns.iter().map(|at| tracks[*at]).collect();
            if let Some(percent) = own.percent {
                let left = percent - inside.iter().filter_map(|track| track.percent).sum::<f32>();
                let mut weights: Vec<f32> =
                    inside.iter().map(|track| if track.percent.is_none() { track.most } else { 0.0 }).collect();
                if weights.iter().all(|weight| *weight == 0.0) {
                    weights = inside.iter().map(|track| if track.percent.is_none() { 1.0 } else { 0.0 }).collect();
                }
                let sum: f32 = weights.iter().sum();
                for (track, weight) in inside.iter_mut().zip(weights) {
                    // One without any content has a part of 0 from then on, and does not grow with the table.
                    if left > 0.0 && track.percent.is_none() {
                        track.percent = Some(left * weight / sum);
                    }
                }
            }
            let gaps = gap * (columns.len() as f32 - 1.0);
            let least = share(&inside, own.least - gaps, Some(true), true);
            inside.iter_mut().zip(least).for_each(|(track, least)| track.least = track.least.max(least));
            inside.iter_mut().for_each(|track| track.most = track.most.max(track.least));
            let most = share(&inside, own.most - gaps, Some(own.is_fixed), false);
            inside.iter_mut().zip(most).for_each(|(track, most)| track.most = track.most.max(most));
            columns.into_iter().zip(inside).for_each(|(at, track)| tracks[at] = Track { is_bare: false, ..track });
        }
        let tracks = Rc::new(tracks);
        self.tracks.insert(id, tracks.clone());
        tracks
    }

    /// The gaps around and between the columns of a table.
    fn gaps_inline(&self, id: BoxId, grid: &Grid) -> f32 {
        let count = grid.is_merged.iter().filter(|is_merged| !**is_merged).count();
        if count == 0 { 0.0 } else { self.gaps(id).inline * (count + 1) as f32 }
    }

    /// The width of a table without its border and padding: the least, or the most, which can be so wide that all percentages are met.
    pub fn width_of_table(&mut self, id: BoxId, is_widest: bool, meets_percents: bool) -> f32 {
        let grid = self.grid(id);
        let tracks = self.tracks(id, &grid);
        let mut width: f32 = tracks.iter().map(|track| if is_widest { track.most } else { track.least }).sum();
        if is_widest && meets_percents {
            let percents = percents(&tracks);
            let (mut rest, mut left) = (0.0, 100.0);
            for (track, percent) in tracks.iter().zip(percents) {
                match percent {
                    Some(percent) if percent > 0.0 => {
                        width = width.max(snap(track.most as f64 * 100.0 / percent as f64));
                        left -= percent;
                    }
                    _ => rest += track.most,
                }
            }
            if rest > 0.0 && left < 100.0 {
                width = width.max(if left > 0.0 { snap(rest as f64 * 100.0 / left as f64) } else { WIDEST });
            }
            width = width.min(WIDEST);
        }
        width += self.gaps_inline(id, &grid);
        let space = Space::unknown(Flow::of(self.style(id)).mode);
        let edge = self.frame(id, &space).edge.inline();
        for caption in grid.captions.iter().flatten() {
            width = width.max(self.outer_width(*caption, id, [None, None], false) - edge);
        }
        width
    }

    /// The space of a cell with these sizes in the axes of the table. Without a height the cell says how high it is.
    fn cell(&mut self, id: BoxId, flow: Flow, size: Axes<Option<f32>>, basis: f32, is_loose: bool, shift: f32) -> Rc<Layout> {
        let is_across = Flow::of(self.style(id)).is_across(flow);
        let available = |size: Option<f32>| size.map_or(Available::Max, Available::Length);
        let space = Space {
            available: Axes::new(available(size.inline), available(size.block)),
            forced: size,
            basis: Axes::new(Some(basis), None),
            is_loose: is_loose && !is_across,
            is_by_ratio: false,
            shift,
            ..Space::unknown(flow.mode)
        };
        self.lay(id, &space.turned(is_across))
    }

    /// The least height that the style of a part gives, and its percentage.
    fn part_height(&self, id: BoxId, flow: Flow, edge: f32) -> (Option<f32>, Option<f32>) {
        let style = self.style(id);
        let is_cell = style.layout.display == Display::TableCell;
        // Without a doctype the height of a cell is that of its border box.
        let is_border = style.layout.box_sizing == BoxSizing::BorderBox
            || self.quirks && (self.is_page_part(id, n::TD) || self.is_page_part(id, n::TH));
        let [size, least, _] = if is_cell {
            asked(style).turned(Flow::of(style).is_across(flow)).block
        } else {
            along(style, flow).block
        };
        let length = |size: &Size| match size {
            Size::Length(Length::Px(px)) => {
                Some(if is_border { snap(*px as f64) } else { snap(*px as f64) + edge })
            }
            _ => None,
        };
        let percent = if let Size::Length(Length::Percent(percent)) = size { Some(*percent) } else { None };
        (length(size).into_iter().chain(length(least).filter(|least| *least > 0.0)).reduce(f32::max), percent)
    }

    /// Lays out a table of a known width.
    pub fn table(&mut self, id: BoxId, space: &Space, frame: &Frame, inline: f32) -> Rc<Layout> {
        self.calls += 1;
        let grid = self.grid(id);
        let style = self.boxes.boxes[id].style.clone();
        let (flow, edge, gap) = (Flow::of(&style), frame.edge, self.gaps(id));
        let boxes = self.boxes;
        let is_hidden = |id: BoxId| boxes.boxes[id].style.text.visibility == Visibility::Collapse;

        // The columns.
        let tracks = self.tracks(id, &grid);
        let shown: Vec<usize> = (0..tracks.len()).filter(|at| !grid.is_merged[*at]).collect();
        let own: Vec<Track> = shown.iter().map(|at| tracks[*at]).collect();
        let room = inline - edge.inline() - self.gaps_inline(id, &grid);
        let widths = if is_fixed(&style) { share_fixed(&own, room) } else { share(&own, room, None, false) };
        let mut sizes = vec![0.0; tracks.len()];
        shown.iter().zip(widths).for_each(|(at, width)| sizes[*at] = width);
        let full = Line::new(sizes.clone(), grid.is_merged.clone(), gap.inline, &[], &[]);
        let mut is_gone = grid.is_merged.clone();
        for column in grid.columns.iter().filter(|column| is_hidden(column.id)) {
            is_gone[column.columns.clone()].fill(true);
        }
        let across = Line::new(sizes, is_gone, gap.inline, &[], &[]);
        let inline = if shown.is_empty() { inline } else { inline - (full.end - across.end) };
        let basis = full.whole().1;

        // The captions.
        let around = Inner {
            flow,
            origin: Axes::default(),
            inline,
            block: None,
            basis: None,
            most: None,
            least: 0.0,
            grows: true,
            joins: (false, false),
            at: At::default(),
        };
        // Their margins do not touch each other.
        let [(above, first), (below, second)] = [0, 1].map(|side| {
            let (mut all, mut height) = (Holding::default(), 0.0);
            for caption in &grid.captions[side] {
                let one = self.blocks(&[*caption], Some(id), &around, None);
                let end = height + one.block + one.open.sum();
                all.gather(Holding { children: one.children, waiting: one.waiting }, height);
                height = end;
            }
            (all, height)
        });
        let captions = [first, second];
        // A height that the parent has settled holds the captions too.
        let mut own_space = *space;
        own_space.forced.block = space.forced.block.map(|block| (block - captions[0] - captions[1]).max(0.0));
        let settled = self.block_size(id, &own_space, frame, Some(inline), None);

        // The rows, first each for itself.
        let mut heights = vec![Height::default(); grid.rows.len()];
        let mut asked_by = Vec::with_capacity(grid.cells.len());
        for (at, row) in grid.rows.iter().enumerate() {
            let (least, percent) = self.part_height(row.id, flow, 0.0);
            let mut height = Height { percent, is_fixed: least.is_some(), ..Height::default() };
            let mut below = 0.0f32;
            for cell in &grid.cells[row.cells.clone()] {
                if self.is_over() {
                    return Rc::default();
                }
                let width = full.span(&cell.columns).1;
                // Percentages count the outer gaps here, and later they do not.
                let basis = inline - edge.inline();
                let layout = self.cell(cell.id, flow, Axes::new(Some(width), None), basis, true, 0.0);
                let is_across = Flow::of(self.style(cell.id)).is_across(flow);
                let natural = if is_across { layout.size.inline } else { layout.natural };
                let space = Space { basis: Axes::new(Some(basis), None), ..Space::unknown(flow.mode) };
                let sides = self.frame(cell.id, &space.turned(is_across)).edge;
                let sides = if is_across { sides.turned() } else { sides };
                let (least, percent) = self.part_height(cell.id, flow, sides.block());
                let is_single = cell.rows.len() == 1;
                // A cell with nothing in it has no line to stand on, and does not move its neighbours.
                let is_bare = layout.children.is_empty() && layout.waiting.is_empty();
                let baseline = (self.stands_on_line(cell.id) && !is_bare).then(|| {
                    layout.baselines[0].filter(|_| !is_across).unwrap_or(natural - sides.block_end)
                });
                if let Some(baseline) = baseline {
                    height.baseline = Some(height.baseline.unwrap_or(0.0).max(baseline));
                }
                if is_single {
                    height.size = height.size.max(natural).max(least.unwrap_or(0.0));
                    height.is_fixed |= least.is_some();
                    height.percent = height.percent.into_iter().chain(percent).reduce(f32::max);
                    if let Some(baseline) = baseline {
                        below = below.max(natural - baseline);
                    }
                } else {
                    height.starts_span = true;
                }
                asked_by.push((natural, least, baseline, sides.block_end));
            }
            height.size = height.size.max(height.baseline.unwrap_or(0.0) + below).max(least.unwrap_or(0.0));
            heights[at] = height;
        }
        let has_columns = !shown.is_empty();
        let outer = if heights.is_empty() { 0.0 } else { gap.block };
        let known = settled.filter(|_| !space.is_loose).map(|block| block - edge.block() - 2.0 * outer);
        let shift_of = |heights: &[Height], cell: &Cell, baseline: Option<f32>| {
            baseline.map_or(0.0, |own| heights[cell.rows.start].baseline.unwrap_or(own) - own)
        };
        let mut spans: Vec<(&Cell, f32)> = Vec::new();
        for (cell, (natural, least, baseline, _)) in grid.cells.iter().zip(&asked_by) {
            if cell.rows.len() > 1 {
                let height = natural + shift_of(&heights, cell, *baseline);
                spans.push((cell, height.max(least.unwrap_or(0.0))));
            }
        }
        spans.sort_by(|(one, a), (other, b)| {
            // Those inside others come first.
            one.rows.end.cmp(&other.rows.end).then(other.rows.start.cmp(&one.rows.start)).then(b.total_cmp(a))
        });
        let is_bare = |group: &&Group| grid.rows.get(group.rows.start).is_some_and(|row| row.id == group.id);
        let bare: Vec<usize> = grid.groups.iter().filter(is_bare).map(|group| group.rows.start).collect();
        let sum = |heights: &[Height], rows: &Range<usize>| {
            let count = rows.len() - bare.iter().filter(|row| rows.contains(row)).count();
            heights[rows.clone()].iter().map(|row| row.size).sum::<f32>() + gap.block * count.saturating_sub(1) as f32
        };
        for (cell, height) in spans {
            let rows: Vec<usize> = cell.rows.clone().collect();
            let room = height - sum(&heights, &cell.rows);
            grow(&mut heights, &rows, room, None, true);
        }
        for group in &grid.groups {
            let (least, percent) = self.part_height(group.id, flow, 0.0);
            let percent = percent.zip(known).map(|(percent, known)| snap((known * percent / 100.0) as f64));
            if let Some(least) = least.into_iter().chain(percent).reduce(f32::max) {
                let rows: Vec<usize> = group.rows.clone().collect();
                let room = least - sum(&heights, &group.rows);
                grow(&mut heights, &rows, room, Some(least), false);
            }
        }

        // The height of the table, and what it leaves for the rows.
        let all = 0..heights.len();
        let gaps = (sum(&heights, &all) + 2.0 * outer + edge.block(), heights.iter().map(|row| row.size).sum::<f32>());
        // Without a column the gaps take room but make no height.
        let natural = if has_columns { gaps.0 } else { gaps.1 + edge.block() };
        let gaps = gaps.0;
        let mut block = self.block_size(id, &own_space, frame, Some(inline), Some(natural)).unwrap_or(natural).max(natural);
        let rows: Vec<usize> = all.clone().collect();
        let room = to_percent(&mut heights, &rows, block - gaps, known);
        let is_body = |group: &&Group| {
            let display = boxes.boxes[group.id].style.layout.display;
            !matches!(display, Display::TableHeaderGroup | Display::TableFooterGroup)
        };
        let body: Vec<usize> = grid.groups.iter().filter(is_body).flat_map(|group| group.rows.clone()).collect();
        grow(&mut heights, if body.is_empty() { &rows } else { &body }, room, known, false);
        let sizes: Vec<f32> = heights.iter().map(|row| row.size).collect();
        let mut is_gone = vec![false; heights.len()];
        let mut keeps_gap = Vec::new();
        for group in &grid.groups {
            if is_hidden(group.id) && !group.rows.is_empty() {
                keeps_gap.push(group.rows.start);
            }
            for row in group.rows.clone() {
                is_gone[row] = is_hidden(group.id) || is_hidden(grid.rows[row].id);
            }
        }
        let has_gone = is_gone.iter().any(|is_gone| *is_gone);
        let down = Line::new(sizes, is_gone, if has_columns { gap.block } else { 0.0 }, &keeps_gap, &bare);
        if has_gone {
            block = down.end + edge.block();
        }

        // Everything at its place.
        let origin = Axes::new(edge.inline_start, captions[0] + edge.block_start);
        let (row_start, row_width) = across.whole();
        let row_width = if has_columns { row_width } else { inline - edge.inline() };
        let row_start = if has_columns { row_start } else { 0.0 };
        let part_basis = Axes::new(Some(inline - edge.inline()), known);
        let mut content = Holding::default();
        content.gather(above, 0.0);
        let mut column_boxes: Vec<(usize, Holding)> = Vec::new();
        let is_merged = |columns: Range<usize>| grid.is_merged[columns].iter().all(|merged| *merged);
        // Without a row a column is as high as the table if no column is wide, and without any height otherwise.
        let (has_width, has_rows) = (!is_merged(0..grid.is_merged.len()), !grid.rows.is_empty());
        let (rows_start, rows_height) = match down.whole() {
            (start, height) if height > 0.0 => (if row_width > 0.0 { origin.block + start } else { captions[0] }, height),
            _ => (captions[0], if has_width || has_rows { 0.0 } else { (block - edge.block()).max(0.0) }),
        };
        // Those at the end in which nothing starts have no height, and stand at the left of the table, or at the top if lines run down.
        let is_past = |column: &Column| is_merged(column.columns.start..grid.is_merged.len());
        let column_height = |column: &Column| if has_rows && has_width && is_past(column) { 0.0 } else { rows_height };
        let column_span = |column: &Column| match is_past(column) {
            true if !has_width => (-origin.inline, 0.0),
            true if flow.far().inline => (row_start + row_width, 0.0),
            true => (gap.inline, 0.0),
            false => across.span(&column.columns),
        };
        for (at, column) in grid.columns.iter().enumerate() {
            if column.group.is_none() {
                column_boxes.push((at, Holding::default()));
            } else if let Some((group, holding)) = column_boxes.last_mut() {
                let start = column_span(&grid.columns[*group]).0;
                let (from, width) = column_span(column);
                let layout = Layout { size: Axes::new(width, column_height(column)), ..Layout::default() };
                holding.children.push(placed(column.id, Axes::new(from - start, 0.0), Axes::default(), layout));
            }
        }
        for (at, holding) in column_boxes {
            let column = &grid.columns[at];
            let (from, width) = column_span(column);
            let layout =
                Layout { size: Axes::new(width, column_height(column)), children: holding.children, ..Layout::default() };
            // Where nothing is wide they stand in the corner of the table.
            let offset = Axes::new(origin.inline + from, if has_width { rows_start } else { 0.0 });
            content.children.push(placed(column.id, offset, Axes::default(), layout));
        }
        let mut baselines = [None, None];
        let waits = |id: BoxId, offset: Axes<f32>| Waiting { id, offset, edge: Axes::new(Edge::Start, Edge::Start), area: None, is_in_column: false };
        let mut cells = grid.cells.iter().zip(&asked_by);
        for group in &grid.groups {
            let (group_top, group_height) = down.span(&group.rows);
            let group_offset = origin.plus(Axes::new(row_start, group_top));
            let mut in_group = Holding::default();
            for row in group.rows.clone().filter(|row| grid.rows[*row].id != group.id) {
                let (top, height) = down.span(&(row..row + 1));
                let row_offset = Axes::new(0.0, top - group_top);
                let mut in_row = Holding::default();
                let mut ends = 0.0f32;
                for (cell, (_, least, baseline, below)) in cells.by_ref().take(grid.rows[row].cells.len()) {
                    let (from, width) = across.span(&cell.columns);
                    let height = if down.is_gone[row] { 0.0 } else { down.span(&cell.rows).1 };
                    let is_loose = known.is_none() && least.is_none();
                    let shift = shift_of(&heights, cell, *baseline);
                    let layout =
                        self.cell(cell.id, flow, Axes::new(Some(width), Some(height)), basis, is_loose, shift);
                    if cell.rows.len() == 1 {
                        ends = ends.max(height - below);
                    }
                    let offset = Axes::new(from - row_start, 0.0);
                    let by = moved(self.style(cell.id), flow, part_basis);
                    in_row.add(self.boxes, flow, Placed { layout, ..placed(cell.id, offset, by, Layout::default()) });
                }
                in_row.waiting.extend(grid.rows[row].away.iter().map(|(id, column)| {
                    let at = across.at.get(*column).copied().unwrap_or(across.end);
                    waits(*id, Axes::new(at - row_start, 0.0))
                }));
                // Without a line it is where the content of the cells ends.
                let line = origin.block + top + heights[row].baseline.unwrap_or(ends);
                baselines = [baselines[0].or(Some(line)), Some(line)];
                in_group.part(self, grid.rows[row].id, flow, (row_offset, Axes::new(row_width, height)), part_basis, in_row);
            }
            in_group.waiting.extend(group.away.iter().map(|(id, row)| {
                let at = down.at.get(*row).copied().unwrap_or(down.end);
                waits(*id, Axes::new(0.0, at - group_top))
            }));
            content.part(self, group.id, flow, (group_offset, Axes::new(row_width, group_height)), part_basis, in_group);
        }
        content.waiting.extend(grid.away.iter().map(|(id, group)| {
            let row = grid.groups.get(*group).map(|group| group.rows.start);
            let at = row.and_then(|row| down.at.get(row).copied()).unwrap_or(down.end);
            waits(*id, origin.plus(Axes::new(row_start, at)))
        }));
        content.gather(below, captions[0] + block);
        let border = flow.sides(frame.border);
        let room = (
            Axes::new(border.inline_start, captions[0] + border.block_start),
            Axes::new(inline - border.inline(), block - border.block()),
        );
        let waiting = self.place_waiting(Some(id), flow, room, content.waiting, &mut content.children);
        let whole = block + captions[0] + captions[1];
        Rc::new(Layout {
            size: Axes::new(inline, whole),
            baselines: [baselines[0], baselines[1], baselines[1]],
            reach: whole,
            tracks: Axes::default(),
            lines: None,
            hangs: true,
            has_across: false,
            natural: natural + captions[0] + captions[1],
            children: content.children,
            waiting,
            border: frame.border,
            padding: frame.padding,
            text: None,
        })
    }

    /// How much of the height of a table its captions take, with their margins. It is 0 for any other box.
    pub fn caption_height(&mut self, id: BoxId, space: &Space) -> f32 {
        let grid = self.grid(id);
        if grid.captions.iter().all(Vec::is_empty) {
            return 0.0;
        }
        let flow = Flow::of(self.style(id));
        let layout = self.lay(id, &Space { forced: Axes::new(space.forced.inline, None), is_loose: true, ..*space });
        let captions = layout.children.iter().filter(|child| grid.captions.iter().flatten().any(|caption| *caption == child.id));
        captions
            .map(|caption| {
                let size = caption.layout.size.turned(Flow::of(self.style(caption.id)).is_across(flow));
                size.block + flow.sides(caption.margin).block()
            })
            .sum()
    }

    /// Whether the first line of a cell stands on the same height as those of its neighbours.
    fn stands_on_line(&self, id: BoxId) -> bool {
        !matches!(self.style(id).layout.vertical_align, VerticalAlign::Top | VerticalAlign::Middle | VerticalAlign::Bottom)
    }
}

/// A width that no window has, for a table whose percentages leave nothing for the rest.
const WIDEST: f32 = 1_000_000.0;

/// The sizes of a part of a table in the axes of that table.
fn along(style: &Computed, flow: Flow) -> Axes<[&Size; 3]> {
    let l = &style.layout;
    Axes::new([&l.width, &l.min_width, &l.max_width], [&l.height, &l.min_height, &l.max_height])
        .turned(flow.is_vertical())
}

fn placed(id: BoxId, offset: Axes<f32>, moved: Axes<f32>, layout: Layout) -> Placed {
    Placed { id, offset: offset.plus(moved), moved, margin: [0.0; 4], layout: Rc::new(layout) }
}

/// What stands in a part of a table so far.
#[derive(Default)]
struct Holding {
    children: Vec<Placed>,
    waiting: Vec<Waiting>,
}

impl Holding {
    /// Takes over what stands in another, so much lower.
    fn gather(&mut self, other: Holding, down: f32) {
        let lower = |offset: Axes<f32>| Axes::new(offset.inline, offset.block + down);
        self.children.extend(other.children.into_iter().map(|c| Placed { offset: lower(c.offset), ..c }));
        self.waiting.extend(other.waiting.into_iter().map(|w| Waiting { offset: lower(w.offset), ..w }));
    }

    fn add(&mut self, boxes: &BoxTree, flow: Flow, child: Placed) {
        let own = Flow::of(&boxes.boxes[child.id].style);
        let (layout, offset) = (&child.layout, child.offset);
        self.waiting.extend(layout.waiting.iter().map(|w| w.lifted(own, layout.size, offset, flow)));
        self.children.push(child);
    }

    /// Closes a row or a group: what it holds is placed, and it becomes a child here.
    fn part(
        &mut self,
        work: &mut Work,
        id: BoxId,
        flow: Flow,
        (offset, size): (Axes<f32>, Axes<f32>),
        basis: Axes<Option<f32>>,
        mut inside: Holding,
    ) {
        let waiting = work.place_waiting(Some(id), flow, (Axes::default(), size), inside.waiting, &mut inside.children);
        let layout = Layout { size, reach: size.block, children: inside.children, waiting, ..Layout::default() };
        let by = moved(work.style(id), flow, basis);
        self.add(work.boxes, flow, placed(id, offset, by, layout));
    }
}
