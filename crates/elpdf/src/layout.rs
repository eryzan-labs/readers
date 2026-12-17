//! Turns the characters of one page into blocks in reading order.
//!
//! 1. Characters that go on rightwards in content order form runs, and runs
//!    on the same baseline form a row.
//! 2. Large gaps, gutters and drawn vertical lines split a row into spans
//!    (column text, table cells).
//! 3. Text inside a grid of drawn lines is a table, read cell by cell.
//! 4. The rest is cut recursively: at clear column gutters, then at the
//!    widest horizontal gaps. Runs of rows made of short spans that line up
//!    in columns are tables; lines wrapped inside their cells join their row.
//! 5. Lines become paragraphs and list items by spacing, indent and markers.

use crate::accents;
use crate::grid::Grid;
use crate::page::{Glyph, GlyphStyle, Page, Rule};

/// A gap wider than this many font sizes splits a row into spans.
const SPLIT_GAP: f32 = 0.9;
/// A gap wider than this many font sizes is a space between words.
const WORD_GAP: f32 = 0.18;
/// Narrowest gutter between columns, in points, for text of usual size.
const MIN_GUTTER: f32 = 9.0;
/// Table cells hold at most this many characters on average.
const CELL_CHARS: f32 = 25.0;

/// A run of text on one row, with its formatting.
#[derive(Debug, Clone)]
pub(crate) struct Span {
    /// Text pieces and their style, in order.
    pub pieces: Vec<(String, GlyphStyle)>,
    pub x0: f32,
    pub x1: f32,
    pub top: f32,
    pub bottom: f32,
    /// The most common font size.
    pub size: f32,
    /// True when nearly all of the text is bold.
    pub bold: bool,
}

impl Span {
    pub fn text(&self) -> String {
        self.pieces.iter().map(|(t, _)| t.as_str()).collect()
    }

    pub fn chars(&self) -> usize {
        self.pieces.iter().map(|(t, _)| t.chars().count()).sum()
    }

    fn from_glyphs(glyphs: &[Glyph]) -> Option<Span> {
        let glyphs: Vec<&Glyph> = glyphs.iter().collect();
        let first = glyphs.iter().position(|g| !g.is_space())?;
        let last = glyphs.iter().rposition(|g| !g.is_space())?;
        let glyphs = &glyphs[first..=last];

        let mut pieces: Vec<(String, GlyphStyle)> = Vec::new();
        let mut push = |c: char, style: GlyphStyle| match pieces.last_mut() {
            Some((text, s)) if *s == style || c == ' ' => text.push(c),
            _ => pieces.push((c.to_string(), style)),
        };
        let mut last_x1: Option<f32> = None;
        let mut last_was_space = false;
        for g in glyphs {
            if g.is_space() {
                if !last_was_space {
                    push(' ', g.style);
                    last_was_space = true;
                }
                continue;
            }
            if let Some(x1) = last_x1
                && !last_was_space
                && g.x0 - x1 > WORD_GAP * g.size
            {
                push(' ', g.style);
            }
            push(g.c, g.style);
            last_x1 = Some(g.x1);
            last_was_space = false;
        }

        let visible: Vec<&&Glyph> = glyphs.iter().filter(|g| !g.is_space()).collect();
        let bold = visible.iter().filter(|g| g.style.bold).count() * 10 >= visible.len() * 9;
        Some(Span {
            pieces,
            x0: visible.iter().map(|g| g.x0).fold(f32::MAX, f32::min),
            x1: visible.iter().map(|g| g.x1).fold(f32::MIN, f32::max),
            top: visible.iter().map(|g| g.top).fold(f32::MAX, f32::min),
            bottom: visible.iter().map(|g| g.bottom).fold(f32::MIN, f32::max),
            size: common_size(visible.iter().map(|g| g.size)),
            bold,
        })
    }

    /// Joins the next piece of the same line.
    fn join(&mut self, next: Span) {
        let (a, b) = (self.chars(), next.chars());
        if let Some((text, _)) = self.pieces.last_mut() {
            text.push(' ');
        }
        if b > a {
            self.size = next.size;
        }
        self.bold = self.bold && next.bold;
        self.x1 = self.x1.max(next.x1);
        self.top = self.top.min(next.top);
        self.bottom = self.bottom.max(next.bottom);
        self.pieces.extend(next.pieces);
    }

    /// Joins a list marker span with the text span after it.
    fn absorb(&mut self, next: Span) {
        if let Some((text, _)) = self.pieces.last_mut() {
            text.push(' ');
        }
        self.pieces.extend(next.pieces);
        self.x1 = next.x1;
        self.top = self.top.min(next.top);
        self.bottom = self.bottom.max(next.bottom);
        self.size = next.size;
        self.bold = next.bold;
    }
}

/// The most common value, rounded to half a point.
pub(crate) fn common_size(sizes: impl Iterator<Item = f32>) -> f32 {
    let mut counts: Vec<(i32, usize)> = Vec::new();
    for s in sizes {
        let key = (s * 2.0).round() as i32;
        match counts.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += 1,
            None => counts.push((key, 1)),
        }
    }
    counts
        .iter()
        .max_by_key(|(k, n)| (*n, *k))
        .map_or(0.0, |(k, _)| *k as f32 / 2.0)
}

/// The rows of a page, top to bottom, each split into spans left to right.
pub(crate) fn rows(page: &Page) -> Vec<Vec<Span>> {
    // Group runs of characters whose vertical centres are close.
    let mut runs = runs(page);
    runs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lines: Vec<(f32, f32, Vec<Glyph>)> = Vec::new();
    for (c, h, run) in runs {
        let found = lines
            .iter_mut()
            .rev()
            .take(4)
            .find(|(lc, lh, _)| (c - *lc).abs() <= 0.35 * h.min(*lh));
        match found {
            Some((_, _, members)) => members.extend(run),
            None => lines.push((c, h, run)),
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let lines = attach_superscripts(lines);

    let walls: Vec<&Rule> = page.rules.iter().filter(|r| !r.is_horizontal()).collect();
    let empty = empty_strips(&lines);
    let mut rows = Vec::new();
    for (_, _, mut members) in lines {
        members.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        // Some PDFs draw bold text twice, slightly offset.
        // Ligatures such as "tt" give two characters in one box, but next
        // to each other in content order; drawn-twice text does not.
        members.dedup_by(|b, a| {
            b.c == a.c && (b.x0 - a.x0).abs() < 0.15 * a.size && b.index.abs_diff(a.index) > 1
        });
        join_accents(&mut members);

        // Pieces of text, each with whether a drawn line stands before it.
        let mut spans: Vec<(Span, bool)> = Vec::new();
        let mut start = 0;
        let mut walled = false;
        let mut last: Option<&Glyph> = None;
        for (i, g) in members.iter().enumerate() {
            if g.is_space() {
                continue;
            }
            if let Some(prev) = last {
                // A cell border between two characters always parts them.
                let wall = walls.iter().any(|w| {
                    let x = (w.x0 + w.x1) / 2.0;
                    x > prev.x1 - 0.5
                        && x < g.x0 + 0.5
                        && w.top < g.center_y()
                        && w.bottom > g.center_y()
                });
                let gap = g.x0 - prev.x1;
                // A narrow gutter, with line numbers in it, still parts columns.
                let gutter = gap > 0.3 * g.size
                    && empty.iter().any(|&(a, b)| {
                        a >= prev.x1 - 1.0 && b <= g.x0 + 1.0 && b - a >= 0.3 * g.size
                    });
                if wall || gap > SPLIT_GAP * g.size || gutter {
                    spans.extend(Span::from_glyphs(&members[start..i]).map(|s| (s, walled)));
                    start = i;
                    walled = wall;
                }
            }
            last = Some(g);
        }
        spans.extend(Span::from_glyphs(&members[start..]).map(|s| (s, walled)));

        // A bullet or number standing apart belongs to the text after it,
        // unless a drawn line parts them or it stands too far off, as a
        // dash in an empty table cell does.
        let mut merged: Vec<Span> = Vec::new();
        for (span, walled) in spans {
            match merged.last_mut() {
                Some(prev)
                    if !walled
                        && span.x0 - prev.x1 <= 4.0 * span.size
                        && marker(&prev.text()).is_some_and(|m| m.rest.is_empty()) =>
                {
                    prev.absorb(span)
                }
                _ => merged.push(span),
            }
        }
        if !merged.is_empty() {
            rows.push(merged);
        }
    }
    rows
}

/// Puts accents drawn as marks of their own onto the letter under them.
fn join_accents(members: &mut Vec<Glyph>) {
    let mut i = 0;
    while i < members.len() {
        let accent = members[i].c;
        if accents::is_accent(accent) {
            let mid = (members[i].x0 + members[i].x1) / 2.0;
            let under = [i.checked_sub(1), Some(i + 1)]
                .into_iter()
                .flatten()
                .filter(|&j| {
                    members
                        .get(j)
                        .is_some_and(|g| g.c.is_alphabetic() && g.x0 <= mid && mid <= g.x1)
                })
                .find_map(|j| Some((j, accents::compose(members[j].c, accent)?)));
            if let Some((j, c)) = under {
                members[j].c = c;
                members.remove(i);
                continue;
            }
        }
        i += 1;
    }
}

/// Upright strips, as (left, right), where almost no line of the page has
/// text and that have a column of text on each side: the gutters between
/// columns, even narrow ones with line numbers standing in them.
fn empty_strips(lines: &[(f32, f32, Vec<Glyph>)]) -> Vec<(f32, f32)> {
    let glyphs = || {
        lines
            .iter()
            .flat_map(|(_, _, members)| members.iter().filter(|g| !g.is_space()))
    };
    let right = glyphs().map(|g| g.x1).fold(0.0_f32, f32::max);
    if lines.len() < 10 || !(1.0..5000.0).contains(&right) {
        return Vec::new();
    }
    let size = common_size(glyphs().map(|g| g.size));
    let mut cover = vec![0usize; right.ceil() as usize + 1];
    for (_, _, members) in lines {
        let mut seen = vec![false; cover.len()];
        for g in members.iter().filter(|g| !g.is_space()) {
            let (a, b) = (g.x0.max(0.0).floor() as usize, g.x1.ceil() as usize);
            seen.iter_mut().take(b).skip(a).for_each(|s| *s = true);
        }
        for (c, s) in cover.iter_mut().zip(seen) {
            *c += s as usize;
        }
    }

    // Strips where at most one line in twenty has text.
    let quiet = lines.len() / 20;
    let mut strips: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (x, &c) in cover.iter().enumerate() {
        match (c <= quiet, start) {
            (true, None) => start = Some(x),
            (false, Some(a)) => {
                strips.push((a, x));
                start = None;
            }
            _ => {}
        }
    }
    // Strips with only sparse text between them, such as line numbers, make
    // one gutter.
    let sparse = lines.len() / 4;
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for &(a, b) in &strips {
        match groups.last_mut() {
            Some(g) if cover[g.1..a].iter().all(|&c| c <= sparse) => g.1 = b,
            _ => groups.push((a, b)),
        }
    }
    let first = cover.iter().position(|&c| c > quiet).unwrap_or(0);
    let last = cover.iter().rposition(|&c| c > quiet).unwrap_or(0);
    let wide = |&(a, b): &(usize, usize)| (b - a) as f32 >= 0.8 * size;
    let column = 6.0 * size;
    let gutters: Vec<(usize, usize)> = groups
        .iter()
        .filter(|&&(a, b)| {
            let left = groups
                .iter()
                .filter(|g| wide(g) && g.1 <= a)
                .map(|g| g.1)
                .max();
            let right = groups
                .iter()
                .filter(|g| wide(g) && g.0 >= b)
                .map(|g| g.0)
                .min();
            (a as f32 - left.unwrap_or(first) as f32) >= column
                && (right.unwrap_or(last) as f32 - b as f32) >= column
        })
        .copied()
        .collect();
    strips
        .into_iter()
        .filter(|&(a, b)| gutters.iter().any(|g| g.0 <= a && b <= g.1))
        .map(|(a, b)| (a as f32, b as f32))
        .collect()
}

/// Characters split into runs that go on rightwards in content order at
/// about the same height, each with its middle height and its character
/// height. A run is placed on a row as a whole, so a line that slopes a
/// little, as the text of a crooked scan does, is not split between rows.
fn runs(page: &Page) -> Vec<(f32, f32, Vec<Glyph>)> {
    let mut glyphs: Vec<&Glyph> = page.glyphs.iter().collect();
    glyphs.sort_by_key(|g| g.index);
    let mut runs: Vec<Vec<Glyph>> = Vec::new();
    let mut last: Option<&Glyph> = None;
    for g in glyphs {
        // A space only marks a word break; it goes on a run it lines up with.
        let goes_on = last.is_some_and(|p| {
            (g.center_y() - p.center_y()).abs() <= 0.35 * g.height().min(p.height())
                && (g.is_space() || g.x0 >= p.x0 && g.x0 - p.x1 < SPLIT_GAP * g.size)
        });
        match runs.last_mut() {
            Some(run) if goes_on => run.push(g.clone()),
            _ => runs.push(vec![g.clone()]),
        }
        if !g.is_space() {
            last = Some(g);
        }
    }
    runs.into_iter()
        .map(|run| {
            let mut middles: Vec<f32> = run
                .iter()
                .filter(|g| !g.is_space())
                .map(Glyph::center_y)
                .collect();
            let mut heights: Vec<f32> = run
                .iter()
                .filter(|g| !g.is_space())
                .map(Glyph::height)
                .collect();
            middles.sort_by(f32::total_cmp);
            heights.sort_by(f32::total_cmp);
            let middle = middles
                .get(middles.len() / 2)
                .copied()
                .unwrap_or_else(|| run[0].center_y());
            let height = heights
                .get(heights.len() / 2)
                .copied()
                .unwrap_or_else(|| run[0].height());
            (middle, height, run)
        })
        .collect()
}

/// A list marker at the start of a line.
#[derive(Debug, PartialEq)]
pub(crate) struct Marker<'a> {
    pub ordered: bool,
    /// The text after the marker.
    pub rest: &'a str,
}

const BULLETS: &[char] = &[
    '•', '◦', '▪', '▫', '‣', '⁃', '●', '○', '■', '□', '–', '-', '*', '·', '\u{f0b7}', '\u{f0a7}',
    '➢', '►', '▶', '✓', '✔', '❖',
];
const ROMAN: &[&str] = &[
    "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii",
];

pub(crate) fn marker(text: &str) -> Option<Marker<'_>> {
    let text = text.trim_start();
    let mut chars = text.char_indices();
    let (_, first) = chars.next()?;
    if BULLETS.contains(&first) {
        let rest = &text[first.len_utf8()..];
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            return Some(Marker {
                ordered: false,
                rest: rest.trim_start(),
            });
        }
        return None;
    }
    // "1." "12)" "a)" "iv."
    let end = text.find(['.', ')'])?;
    let label = &text[..end];
    let rest = &text[end + 1..];
    let numbered = (1..=3).contains(&label.len()) && label.chars().all(|c| c.is_ascii_digit());
    let lettered = label.len() == 1 && label.chars().all(|c| c.is_ascii_lowercase());
    let roman = ROMAN.contains(&label.to_ascii_lowercase().as_str());
    if (numbered || lettered || roman) && (rest.is_empty() || rest.starts_with(char::is_whitespace))
    {
        return Some(Marker {
            ordered: true,
            rest: rest.trim_start(),
        });
    }
    None
}

/// What a page holds, in reading order, before headings are decided.
#[derive(Debug)]
pub(crate) enum Raw {
    /// Lines of one paragraph (or heading).
    Text(Vec<Span>),
    /// A list item: its lines, nesting level and kind.
    Item {
        lines: Vec<Span>,
        level: u8,
        ordered: bool,
    },
    /// Table rows. Cells covered by a merged cell above are left out.
    Table {
        rows: Vec<Vec<RawCell>>,
        irregular: bool,
    },
}

/// A table cell's text and how many columns and rows it spans.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RawCell {
    pub text: String,
    pub cols: u32,
    pub rows: u32,
}

impl RawCell {
    fn new(text: String, cols: u32) -> Self {
        Self {
            text,
            cols,
            rows: 1,
        }
    }
}

/// One page's blocks in reading order, and whether its layout is hard to
/// read reliably.
pub(crate) fn blocks(rows: Vec<Vec<Span>>, grids: &[Grid]) -> (Vec<Raw>, bool) {
    if rows.is_empty() {
        return (Vec::new(), false);
    }
    let mut spans: Vec<Span> = rows.into_iter().flatten().collect();
    let right = spans.iter().map(|s| s.x1).fold(f32::MIN, f32::max);

    // Ruled tables are read from their grid. Each stands in the text as one
    // placeholder piece, so it keeps its place in the reading order.
    let mut tables = Vec::new();
    for grid in grids {
        let (inside, rest): (Vec<Span>, Vec<Span>) = spans
            .into_iter()
            .partition(|s| grid.contains((s.x0 + s.x1) / 2.0, (s.top + s.bottom) / 2.0));
        spans = rest;
        let size = common_size(inside.iter().map(|s| s.size));
        match grid_table(grid, &inside) {
            Some(rows) => {
                spans.push(Span {
                    pieces: vec![(
                        format!("{PLACEHOLDER}{}", tables.len()),
                        GlyphStyle::default(),
                    )],
                    x0: grid.x0(),
                    x1: grid.x1(),
                    top: grid.top(),
                    bottom: grid.bottom(),
                    size,
                    bold: false,
                });
                tables.push(Some(rows));
            }
            None => spans.extend(inside),
        }
    }

    // Reading order by recursive XY-cut: split at clear column gutters
    // first, then at the widest horizontal gaps. Tables are found in the
    // regions left at the end, so a table's columns are not read as page
    // columns and justified text is not read as a table.
    let mut out = Vec::new();
    let mut complex = false;
    let mut keys = 0;
    xy_cut(spans, (0, 0), &mut keys, &mut out, &mut complex);

    (group(out, right, tables), complex)
}

/// A table whose rows are ruled but whose columns are not: each ruled row's
/// text is gathered into pieces that stand apart, and the columns come from
/// how those pieces line up.
fn ruled_rows_table(grid: &Grid, spans: &[Span]) -> Option<Cells> {
    let mut bands: Vec<Vec<&Span>> = vec![Vec::new(); grid.ys.len() - 1];
    for s in spans {
        let (row, _, _) = grid.cell_at((s.x0 + s.x1) / 2.0, (s.top + s.bottom) / 2.0);
        bands[row].push(s);
    }
    let mut rows: Vec<Vec<Span>> = Vec::new();
    for mut band in bands.into_iter().filter(|b| !b.is_empty()) {
        band.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.x0.total_cmp(&b.x0)));
        // Lines of one cell overlap across; separate cells do not.
        let mut pieces: Vec<Span> = Vec::new();
        for s in band {
            match pieces
                .iter_mut()
                .find(|p| s.x0 < p.x1 + 0.5 * s.size && s.x1 > p.x0 - 0.5 * s.size)
            {
                Some(p) => p.join(s.clone()),
                None => pieces.push(s.clone()),
            }
        }
        pieces.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        rows.push(pieces);
    }
    if rows.len() < 2 || rows.iter().filter(|r| r.len() >= 2).count() * 2 < rows.len() {
        return None;
    }
    table_columns(&rows)?;
    match table(rows) {
        Raw::Table { rows, .. } => Some(rows),
        _ => None,
    }
}

/// Adds a line of a cell's text, mending a word split at the line end.
fn append(text: &mut String, more: &str) {
    if more.is_empty() {
        return;
    }
    if text.ends_with('-') && more.starts_with(char::is_lowercase) {
        text.pop();
    } else if !text.is_empty() {
        text.push(' ');
    }
    text.push_str(more);
}

/// Starts the text of a piece that stands for a ruled table.
const PLACEHOLDER: char = '\u{0}';

/// The ruled table a piece stands for.
fn placeholder(span: &Span) -> Option<usize> {
    span.pieces
        .first()?
        .0
        .strip_prefix(PLACEHOLDER)?
        .parse()
        .ok()
}

type Cells = Vec<Vec<RawCell>>;

/// Reads the text inside a grid into rows of cells. Returns None when the
/// grid holds prose or too little text to be a table.
fn grid_table(grid: &Grid, spans: &[Span]) -> Option<Cells> {
    if grid.xs.len() < 3 {
        return ruled_rows_table(grid, spans);
    }
    let lines = rows_of(spans);
    if lines.len() < 2 {
        return None;
    }

    // Text by grid row, then by line within it.
    let mut bands: Vec<Vec<Vec<(usize, &Span)>>> = vec![Vec::new(); grid.ys.len() - 1];
    for line in &lines {
        let mut by_band: std::collections::BTreeMap<usize, Vec<(usize, &Span)>> =
            Default::default();
        for s in line {
            let (row, first, _) = grid.cell_at((s.x0 + s.x1) / 2.0, (s.top + s.bottom) / 2.0);
            by_band.entry(row).or_default().push((first, s));
        }
        for (row, cells) in by_band {
            bands[row].push(cells);
        }
    }

    let prose = lines
        .iter()
        .filter(|r| r.iter().any(|s| s.chars() >= 60))
        .count();
    // Lines drawn between rows make a table even when its cells hold
    // sentences; a box split only into columns, or with one row holding
    // most of the text, may be a page layout.
    let crowded = lines.len() >= 10 && bands.iter().any(|b| b.len() * 2 > lines.len());
    let ruled = grid.ruled_rows && !crowded;
    if !ruled && prose * 2 > lines.len() {
        return None;
    }
    // Running text fills the width of its box on most lines; table cells
    // rarely do.
    let full = spans
        .iter()
        .filter(|s| {
            let (_, first, last) = grid.cell_at((s.x0 + s.x1) / 2.0, (s.top + s.bottom) / 2.0);
            let width = grid.xs[last + 1] - grid.xs[first];
            s.x1 - s.x0 >= 0.75 * width && s.chars() >= 15
        })
        .count();
    // Words split across lines are a mark of running text too.
    let split_words = spans
        .iter()
        .filter(|s| {
            let t = s.text();
            let mut end = t.trim_end().chars().rev();
            end.next() == Some('-') && end.next().is_some_and(char::is_alphabetic)
        })
        .count();
    if !ruled
        && lines.len() >= 6
        && (full * 3 >= spans.len() * 2 || split_words >= 3.max(spans.len() / 12))
    {
        return None;
    }

    let mut out: Cells = Vec::new();
    // For each first column, the cell that last started there: its row,
    // its place in the row and its last column.
    let mut above: std::collections::HashMap<usize, (usize, usize, usize)> = Default::default();
    for (row, band) in bands.iter().enumerate() {
        if band.is_empty() {
            continue;
        }
        let cells_of = |line: &Vec<(usize, &Span)>| {
            let mut c: Vec<usize> = line.iter().map(|(f, _)| *f).collect();
            c.dedup();
            c
        };
        // Rows drawn without lines between them: each line that fills
        // several cells, or the first, starts a row; other lines continue
        // the cells above.
        let split = band.len() >= 3
            && band.iter().filter(|l| cells_of(l).len() >= 2).count() * 10 >= band.len() * 6;
        let mut groups: Vec<Vec<(usize, &Span)>> = Vec::new();
        for line in band {
            let starts = cells_of(line).len() >= 2 || cells_of(line).contains(&0);
            match groups.last_mut() {
                Some(g) if !(split && starts) => g.extend(line.iter().copied()),
                _ => groups.push(line.clone()),
            }
        }
        let splits = &grid.splits[row];
        for (g, group) in groups.into_iter().enumerate() {
            // (first column, last column, text) for each cell of the row.
            let cells: Vec<(usize, usize, String)> = splits
                .windows(2)
                .map(|w| {
                    let mut text = String::new();
                    for (_, s) in group.iter().filter(|(f, _)| *f == w[0]) {
                        let t = s.text();
                        append(&mut text, t.trim());
                    }
                    (w[0], w[1] - 1, text)
                })
                .collect();
            // A cell with no line above it runs on from the cell above.
            let open = |first: usize, last: usize| {
                g == 0
                    && !grid.ruled_above(row, grid.xs[first], grid.xs[last + 1])
                    && above.get(&first).is_some_and(|a| a.2 == last)
            };
            let all_open = cells.iter().all(|(f, l, _)| open(*f, *l));
            let mut built = Vec::new();
            let mut starts = Vec::new();
            let mut merged = false;
            for (first, last, text) in cells {
                if open(first, last) {
                    let (r, i, _) = above[&first];
                    append(&mut out[r][i].text, &text);
                    if !all_open {
                        out[r][i].rows += 1;
                    }
                    merged = true;
                    continue;
                }
                starts.push((first, last));
                built.push(RawCell::new(text, (last - first + 1) as u32));
            }
            if all_open && merged {
                continue;
            }
            if !merged && built.iter().all(|c| c.text.is_empty()) {
                continue;
            }
            for (i, (first, last)) in starts.into_iter().enumerate() {
                above.insert(first, (out.len(), i, last));
            }
            out.push(built);
        }
    }
    let filled = |r: &Vec<RawCell>| r.iter().filter(|c| !c.text.is_empty()).count();
    (out.len() >= 2 && out.iter().any(|r| filled(r) >= 2)).then_some(out)
}

/// Text in reading order. Lines carry a (band, column) key: a change of key
/// ends a paragraph.
enum Ordered {
    Line(Span, (usize, usize)),
    Table(Vec<Vec<Span>>),
    /// A ruled table, by its index.
    Grid(usize),
}

/// Rows of short separate pieces of text, like table cells.
fn is_tabular(row: &[Span]) -> bool {
    if row.len() < 2 || row.iter().any(|s| placeholder(s).is_some()) {
        return false;
    }
    let chars: Vec<usize> = row.iter().map(Span::chars).collect();
    let average = chars.iter().sum::<usize>() as f32 / chars.len() as f32;
    average <= CELL_CHARS && chars.iter().all(|c| *c <= 60)
}

/// True when `row` holds only short lines set tight under text of the row
/// above, each under one piece of it, as when cells wrap onto a second line.
fn wraps(above: &[Span], row: &[Span]) -> bool {
    let bottom = above.iter().map(|s| s.bottom).fold(f32::MIN, f32::max);
    let top = row.iter().map(|s| s.top).fold(f32::MAX, f32::min);
    let height = row.iter().map(|s| s.bottom - s.top).fold(0.0, f32::max);
    !row.is_empty()
        && placeholder(&row[0]).is_none()
        && top - bottom <= 0.3 * height
        && row.iter().all(|s| {
            s.chars() <= 40 && above.iter().filter(|a| s.x0 < a.x1 && s.x1 > a.x0).count() == 1
        })
}

/// True when a row has two or more pieces, each starting in a different
/// one of `columns`, and all but its longest are short like cells.
fn in_columns(row: &[Span], columns: &[(f32, f32)]) -> bool {
    let mut chars: Vec<usize> = row.iter().map(Span::chars).collect();
    chars.sort_unstable();
    chars.pop();
    let mut used = Vec::new();
    row.len() >= 2
        && chars.iter().all(|c| *c as f32 <= CELL_CHARS)
        && row.iter().all(|s| {
            let found = columns
                .iter()
                .position(|c| s.x0 >= c.0 - 0.5 * s.size && s.x0 < c.1);
            match found {
                Some(c) if !used.contains(&c) => {
                    used.push(c);
                    true
                }
                _ => false,
            }
        })
}

/// True when two rows are near enough to belong to one table.
fn close(a: &[Span], b: &[Span]) -> bool {
    let a_bottom = a.iter().map(|s| s.bottom).fold(f32::MIN, f32::max);
    let b_top = b.iter().map(|s| s.top).fold(f32::MAX, f32::min);
    let height = a.iter().map(|s| s.bottom - s.top).fold(0.0, f32::max);
    b_top - a_bottom <= 2.5 * height
}

/// Orders a region: columns left to right when it has clear gutters, else
/// strips top to bottom at its widest gaps. A region whose strips are single
/// rows is read in flow: rows top to bottom, with tables found among them.
/// Lines in one column share a key; each column of a split gets its own.
fn xy_cut(
    spans: Vec<Span>,
    key: (usize, usize),
    keys: &mut usize,
    out: &mut Vec<Ordered>,
    complex: &mut bool,
) {
    if spans.len() > 1 {
        // A region made mostly of table rows is read whole, so the table
        // keeps its header and its columns.
        if is_table_region(&spans) {
            flow(spans, key, out);
            return;
        }
        if let Some(columns) = split_columns(&spans) {
            *keys += 1;
            let id = *keys;
            *complex |= columns.len() >= 3;
            for (i, part) in take_parts(spans, columns).into_iter().enumerate() {
                xy_cut(part, (id, i), keys, out, complex);
            }
            return;
        }
        if let Some(strips) = split_strips(&spans)
            && strips.iter().any(|s| row_count(&spans, s) > 1)
        {
            for part in take_parts(spans, strips) {
                xy_cut(part, key, keys, out, complex);
            }
            return;
        }
    }
    flow(spans, key, out);
}

/// Rows of a region, top to bottom, each sorted left to right.
fn rows_of<'a>(spans: impl IntoIterator<Item = &'a Span>) -> Vec<Vec<Span>> {
    let mut spans: Vec<&Span> = spans.into_iter().collect();
    spans.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.x0.total_cmp(&b.x0)));
    let mut rows: Vec<Vec<Span>> = Vec::new();
    for span in spans {
        match rows.last_mut() {
            Some(row) if same_row(&row[0], span) => row.push(span.clone()),
            _ => rows.push(vec![span.clone()]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    }
    rows
}

fn is_table_region(spans: &[Span]) -> bool {
    let rows = rows_of(spans);
    // Wrapped cell lines keep a table whole but do not make one.
    let own = rows.iter().filter(|r| is_tabular(r)).count();
    let wrapped = tabular_rows(&rows).into_iter().filter(|t| *t).count() - own;
    let counted = rows.len() - wrapped;
    rows.len() >= 3 && own * 10 >= counted * 7 && table_columns(&rows).is_some()
}

/// Which rows look like table rows. A cell's wrapped second line may stand
/// alone on its row; it still belongs to the table.
fn tabular_rows(rows: &[Vec<Span>]) -> Vec<bool> {
    let mut tabular: Vec<bool> = rows.iter().map(|r| is_tabular(r)).collect();
    for i in 1..rows.len() {
        if !tabular[i] && tabular[i - 1] && wraps(&rows[i - 1], &rows[i]) {
            tabular[i] = true;
        }
    }
    tabular
}

fn take_parts(spans: Vec<Span>, parts: Vec<Vec<usize>>) -> Vec<Vec<Span>> {
    let mut spans: Vec<Option<Span>> = spans.into_iter().map(Some).collect();
    parts
        .into_iter()
        .map(|members| {
            members
                .into_iter()
                .filter_map(|m| spans[m].take())
                .collect()
        })
        .collect()
}

fn row_count(spans: &[Span], members: &[usize]) -> usize {
    let mut tops: Vec<&Span> = members.iter().map(|m| &spans[*m]).collect();
    tops.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut rows = 0;
    let mut last: Option<&Span> = None;
    for s in tops {
        if !last.is_some_and(|l| same_row(l, s)) {
            rows += 1;
            last = Some(s);
        }
    }
    rows
}

/// Reads a region row by row: runs of rows that line up like a table become
/// a table, and the pieces of other rows are joined into lines.
fn flow(spans: Vec<Span>, key: (usize, usize), out: &mut Vec<Ordered>) {
    let mut rows = rows_of(&spans);

    let tabular = tabular_rows(&rows);
    let mut i = 0;
    while i < rows.len() {
        if rows[i].iter().any(|s| placeholder(s).is_some()) {
            for piece in std::mem::take(&mut rows[i]) {
                match placeholder(&piece) {
                    Some(n) => out.push(Ordered::Grid(n)),
                    None => out.push(Ordered::Line(piece, key)),
                }
            }
            i += 1;
            continue;
        }
        if tabular[i] {
            let mut j = i + 1;
            loop {
                while j < rows.len() && tabular[j] && close(&rows[j - 1], &rows[j]) {
                    j += 1;
                }
                // A row with a long cell still belongs to the table when its
                // pieces start in the table's columns and table rows follow.
                let resumes = j + 1 < rows.len()
                    && tabular[j + 1]
                    && close(&rows[j - 1], &rows[j])
                    && close(&rows[j], &rows[j + 1])
                    && table_columns(&rows[i..j]).is_some_and(|c| in_columns(&rows[j], &c));
                if !resumes {
                    break;
                }
                j += 1;
            }
            let own = rows[i..j].iter().filter(|r| is_tabular(r)).count();
            if own >= 2 && table_columns(&rows[i..j]).is_some() {
                out.push(Ordered::Table(rows[i..j].to_vec()));
                i = j;
                continue;
            }
        }
        let mut pieces = std::mem::take(&mut rows[i]).into_iter();
        if let Some(mut line) = pieces.next() {
            for piece in pieces {
                // A bullet or number in the middle of a row starts a new line.
                if marker(&piece.text()).is_some_and(|m| !m.rest.is_empty())
                    && piece.x0 > line.x1 + 2.0 * piece.size
                {
                    out.push(Ordered::Line(std::mem::replace(&mut line, piece), key));
                } else {
                    line.join(piece);
                }
            }
            out.push(Ordered::Line(line, key));
        }
        i += 1;
    }
}

/// True when two spans sit on the same line.
fn same_row(a: &Span, b: &Span) -> bool {
    let overlap = a.bottom.min(b.bottom) - a.top.max(b.top);
    overlap >= 0.5 * (a.bottom - a.top).min(b.bottom - b.top)
}

/// Splits at vertical gutters that run the full height of the region, with
/// lines of text, not just short cells, on each side. Returns span indexes
/// per column.
fn split_columns(spans: &[Span]) -> Option<Vec<Vec<usize>>> {
    // Line numbers standing in a gutter, as patents print them, leave it a
    // gutter.
    let mut order: Vec<usize> = (0..spans.len())
        .filter(|&i| !line_number(&spans[i]))
        .collect();
    if order.len() < 2 {
        return None;
    }
    order.sort_by(|a, b| spans[*a].x0.total_cmp(&spans[*b].x0));

    // Gutters as (left edge, right edge). Small print has narrow ones.
    let size = common_size(order.iter().map(|&i| spans[i].size));
    let min_gutter = MIN_GUTTER.min(0.6 * size);
    let mut gutters = Vec::new();
    let mut reach = spans[order[0]].x1;
    for &i in &order[1..] {
        if spans[i].x0 - reach >= min_gutter {
            gutters.push((reach, spans[i].x0));
        }
        reach = reach.max(spans[i].x1);
    }
    // Narrow gaps count only where there is no wide one, so labels standing
    // apart from their text, as in a numbered reference list, stay with it.
    if gutters.iter().any(|(a, b)| b - a >= MIN_GUTTER) {
        gutters.retain(|(a, b)| b - a >= MIN_GUTTER);
    }
    let cuts: Vec<f32> = gutters.iter().map(|(a, b)| (a + b) / 2.0).collect();
    let rows = |pred: &dyn Fn(&Span) -> bool, long: bool| {
        let mut tops: Vec<i32> = spans
            .iter()
            .filter(|s| pred(s) && (!long || s.chars() >= 12))
            .map(|s| s.top.round() as i32)
            .collect();
        tops.sort_unstable();
        tops.dedup();
        tops.len()
    };
    // Keep gutters with real columns of text on both sides.
    let mut kept: Vec<f32> = Vec::new();
    let mut kept_gutters = Vec::new();
    for (k, cut) in cuts.iter().enumerate() {
        let before = kept.last().copied().unwrap_or(f32::MIN);
        let after = cuts.get(k + 1).copied().unwrap_or(f32::MAX);
        let left = |s: &Span| s.x1 <= *cut && s.x0 >= before;
        let right = |s: &Span| s.x0 >= *cut && s.x1 <= after;
        if rows(&left, false) >= 3
            && rows(&right, false) >= 3
            && rows(&left, true) >= 2
            && rows(&right, true) >= 2
            && !table_across(spans, *cut)
        {
            kept.push(*cut);
            kept_gutters.push(gutters[k]);
        }
    }
    if kept.is_empty() {
        return None;
    }
    let mut columns = vec![Vec::new(); kept.len() + 1];
    for (i, s) in spans.iter().enumerate() {
        // Line numbers in a gutter are left out, like page numbers.
        let in_gutter = kept_gutters
            .iter()
            .any(|&(a, b)| s.x0 >= a - 1.0 && s.x1 <= b + 1.0);
        if line_number(s) && in_gutter {
            continue;
        }
        columns[kept.iter().filter(|c| **c < s.x0).count()].push(i);
    }
    Some(columns)
}

/// A number of at most three digits standing alone, such as a line number.
fn line_number(span: &Span) -> bool {
    let text = span.text();
    (1..=3).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// True when most rows with text on both sides of a gutter look like table
/// rows: then the gap is between table columns, not page columns.
fn table_across(spans: &[Span], cut: f32) -> bool {
    let rows = rows_of(spans);
    let across: Vec<&Vec<Span>> = rows
        .iter()
        .filter(|r| r.iter().any(|s| s.x1 <= cut) && r.iter().any(|s| s.x0 >= cut))
        .collect();
    let tabular = across.iter().filter(|r| is_tabular(r)).count();
    across.len() >= 3 && tabular * 2 >= across.len()
}

/// Splits at the widest horizontal gaps that run the full width of the
/// region. Cutting only at the widest gaps keeps rows of side-by-side columns
/// together until their gutter can be found.
fn split_strips(spans: &[Span]) -> Option<Vec<Vec<usize>>> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].top.total_cmp(&spans[*b].top));

    // Line boxes often touch, so a small overlap still counts as a gap.
    let mut gaps: Vec<(usize, f32)> = Vec::new();
    let mut reach = spans[order[0]].bottom;
    for (k, &i) in order.iter().enumerate().skip(1) {
        let height = spans[i].bottom - spans[i].top;
        let gap = spans[i].top - reach;
        if gap >= -0.15 * height {
            gaps.push((k, gap));
        }
        reach = reach.max(spans[i].bottom);
    }
    let widest = gaps.iter().map(|g| g.1).fold(f32::MIN, f32::max);
    let cuts: Vec<usize> = gaps
        .iter()
        .filter(|g| g.1 >= widest - 1.0)
        .map(|g| g.0)
        .collect();
    if cuts.is_empty() {
        return None;
    }
    let mut strips = Vec::new();
    let mut start = 0;
    for cut in cuts.into_iter().chain([order.len()]) {
        strips.push(order[start..cut].to_vec());
        start = cut;
    }
    Some(strips)
}

/// Groups ordered lines into paragraphs and list items.
fn group(ordered: Vec<Ordered>, right: f32, mut tables: Vec<Option<Cells>>) -> Vec<Raw> {
    let mut out: Vec<Raw> = Vec::new();
    let mut current: Option<(Raw, (usize, usize), f32)> = None;
    let mut column_left: f32 = f32::MAX;
    let mut column_right: std::collections::HashMap<(usize, usize), f32> = Default::default();
    for item in &ordered {
        if let Ordered::Line(span, key) = item {
            let edge = column_right.entry(*key).or_insert(span.x1);
            *edge = edge.max(span.x1);
        }
    }

    let close_current = |current: &mut Option<(Raw, (usize, usize), f32)>, out: &mut Vec<Raw>| {
        if let Some((raw, _, _)) = current.take() {
            out.push(raw);
        }
    };

    for item in ordered {
        let (span, key) = match item {
            Ordered::Table(rows) => {
                close_current(&mut current, &mut out);
                out.push(table(rows));
                continue;
            }
            Ordered::Grid(n) => {
                close_current(&mut current, &mut out);
                if let Some(rows) = tables.get_mut(n).and_then(Option::take) {
                    out.push(Raw::Table {
                        rows,
                        irregular: false,
                    });
                }
                continue;
            }
            Ordered::Line(span, key) => (span, key),
        };
        let text = span.text();
        let list_marker = marker(&text).map(|m| (m.ordered, m.rest.len()));

        if let Some((raw, prev_key, _)) = &current
            && *prev_key != key
        {
            let _ = raw;
            column_left = f32::MAX;
        }
        column_left = column_left.min(span.x0);

        // Text running from the foot of one column to the top of the next.
        let next_column = |raw: &Raw, prev_key: &(usize, usize)| {
            let Raw::Text(lines) = raw else { return false };
            let prev = lines.last().expect("blocks have lines");
            prev_key.0 == key.0
                && key.1 == prev_key.1 + 1
                && !prev.text().trim_end().ends_with(['.', '!', '?', ':'])
                && text.starts_with(char::is_lowercase)
                && (span.size - prev.size).abs() <= 1.0
                && span.bold == prev.bold
        };
        let continues = match &current {
            Some((raw, prev_key, _)) if list_marker.is_none() && next_column(raw, prev_key) => true,
            Some((raw, prev_key, _)) if *prev_key == key && list_marker.is_none() => {
                let lines = match raw {
                    Raw::Text(lines) | Raw::Item { lines, .. } => lines,
                    Raw::Table { .. } => unreachable!("tables are pushed directly"),
                };
                let prev = lines.last().expect("blocks have lines");
                let gap = span.top - prev.bottom;
                let in_item = matches!(raw, Raw::Item { .. });
                let same_font =
                    (span.size - prev.size).abs() <= 1.0 && (in_item || span.bold == prev.bold);
                let ends_sentence = prev.text().trim_end().ends_with(['.', '!', '?', ':']);
                let edge = column_right.get(&key).copied().unwrap_or(right);
                let short_line = prev.x1 < edge - 4.0 * prev.size;
                let indented = span.x0 > prev.x0 + 0.8 * prev.size;
                gap <= 0.6 * prev.size
                    && same_font
                    && !(ends_sentence && short_line && !in_item)
                    && !(indented && !in_item && lines.len() > 1)
                    && !(in_item && span.x0 < lines[0].x0 - 0.5 * prev.size)
            }
            _ => false,
        };

        if continues {
            if let Some((Raw::Text(lines) | Raw::Item { lines, .. }, _, _)) = &mut current {
                lines.push(span);
            }
            continue;
        }

        close_current(&mut current, &mut out);
        let raw = match list_marker {
            Some((ordered, _)) => {
                let indent = (span.x0 - column_left).max(0.0);
                let level = (indent / (1.5 * span.size)).round().min(6.0) as u8;
                Raw::Item {
                    lines: vec![span],
                    level,
                    ordered,
                }
            }
            None => Raw::Text(vec![span]),
        };
        current = Some((raw, key, 0.0));
    }
    close_current(&mut current, &mut out);
    out
}

/// Lines of small raised or lowered text (citation numbers, footnote marks)
/// that overlap a line of larger text become part of it.
fn attach_superscripts(lines: Vec<(f32, f32, Vec<Glyph>)>) -> Vec<(f32, f32, Vec<Glyph>)> {
    let size =
        |members: &[Glyph]| common_size(members.iter().filter(|g| !g.is_space()).map(|g| g.size));
    let extent = |members: &[Glyph]| {
        let top = members.iter().map(|g| g.top).fold(f32::MAX, f32::min);
        let bottom = members.iter().map(|g| g.bottom).fold(f32::MIN, f32::max);
        (top, bottom)
    };
    // Raised marks are few next to the text they sit in; a whole line of
    // smaller text is a line of its own.
    let few = |small: &[Glyph], line: &[Glyph]| {
        let count = |members: &[Glyph]| members.iter().filter(|g| !g.is_space()).count();
        2 * count(small) < count(line)
    };
    let mut out: Vec<(f32, f32, Vec<Glyph>)> = Vec::new();
    let mut pending: Option<(f32, f32, Vec<Glyph>)> = None;
    for line in lines {
        // A small line waiting for the line below it.
        if let Some(small) = pending.take() {
            let (st, sb) = extent(&small.2);
            let (lt, lb) = extent(&line.2);
            if size(&small.2) < 0.8 * size(&line.2) && sb > lt && st < lb && few(&small.2, &line.2)
            {
                let mut line = line;
                line.2.extend(small.2);
                out.push(line);
                continue;
            }
            out.push(small);
        }
        let small_size = size(&line.2);
        if let Some(prev) = out.last_mut() {
            let (pt, pb) = extent(&prev.2);
            let (lt, lb) = extent(&line.2);
            if small_size < 0.8 * size(&prev.2) && lt < pb && lb > pt && few(&line.2, &prev.2) {
                prev.2.extend(line.2);
                continue;
            }
        }
        if line.2.len() <= 12 {
            pending = Some(line);
        } else {
            out.push(line);
        }
    }
    out.extend(pending);
    out
}

/// Removes the list marker from the start of a span's text.
pub(crate) fn strip_marker(mut span: Span) -> Span {
    let text = span.text();
    let Some(m) = marker(&text) else {
        return span;
    };
    let mut drop = text.len() - m.rest.len();
    for (piece, _) in span.pieces.iter_mut() {
        if drop == 0 {
            break;
        }
        let n = drop.min(piece.len());
        let n = (0..=n)
            .rev()
            .find(|i| piece.is_char_boundary(*i))
            .unwrap_or(0);
        piece.drain(..n);
        drop -= n;
    }
    span.pieces.retain(|(t, _)| !t.is_empty());
    span
}

/// The columns of a table, as x ranges, or `None` when the rows do not
/// line up like a table. Columns are where the pieces of the fullest rows
/// overlap; each of those rows must have at most one piece per column. In
/// justified text the pieces of different rows overlap at random, so they
/// merge into few wide columns holding several pieces of one row.
fn table_columns(rows: &[Vec<Span>]) -> Option<Vec<(f32, f32)>> {
    let most = rows.iter().map(Vec::len).max()?;
    let full: Vec<&Vec<Span>> = rows
        .iter()
        .filter(|r| r.len() * 4 >= most * 3 && r.len() >= 2)
        .collect();
    let mut ranges: Vec<(f32, f32)> = full
        .iter()
        .flat_map(|r| r.iter().map(|s| (s.x0, s.x1)))
        .collect();
    ranges.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut columns: Vec<(f32, f32)> = Vec::new();
    for (x0, x1) in ranges {
        match columns.last_mut() {
            Some(last) if x0 < last.1 => last.1 = last.1.max(x1),
            _ => columns.push((x0, x1)),
        }
    }
    if columns.len() < 2 {
        return None;
    }
    let crowded = full
        .iter()
        .filter(|r| {
            columns
                .iter()
                .any(|c| r.iter().filter(|s| s.x0 < c.1 && s.x1 > c.0).count() > 1)
        })
        .count();
    (crowded * 5 <= full.len()).then_some(columns)
}

/// Joins table rows that continue the row above, when rows are spaced
/// further apart than that: lines set tight under the header, and lines set
/// tight under filled cells with nothing in the first column. Header and
/// cell text wrapped onto more lines then stays in one row. `column` gives
/// the column a piece starts in.
fn join_wrapped(rows: Vec<Vec<Span>>, column: impl Fn(&Span) -> usize) -> Vec<Vec<Span>> {
    let top = |r: &[Span]| r.iter().map(|s| s.top).fold(f32::MAX, f32::min);
    let bottom = |r: &[Span]| r.iter().map(|s| s.bottom).fold(f32::MIN, f32::max);
    let first_filled = |r: &[Span]| r.iter().any(|s| column(s) == 0);
    // The usual space before a row that starts in the first column.
    let mut gaps: Vec<f32> = (1..rows.len())
        .filter(|&i| first_filled(&rows[i]))
        .map(|i| top(&rows[i]) - bottom(&rows[i - 1]))
        .collect();
    if gaps.is_empty() {
        return rows;
    }
    gaps.sort_by(f32::total_cmp);
    let usual = gaps[gaps.len() / 2];

    let mut out: Vec<Vec<Span>> = Vec::new();
    let mut last_bottom = f32::MIN;
    for row in rows {
        let height = row.iter().map(|s| s.bottom - s.top).fold(0.0, f32::max);
        let gap = top(&row) - last_bottom;
        last_bottom = bottom(&row);
        // The header may wrap in any column; other rows continue filled
        // cells only. Wrapped text is words, not figures: a line of figures
        // under figures is a row of its own.
        let header = out.len() == 1 && !figures(&out[0]);
        let continues = out.last().is_some_and(|group: &Vec<Span>| {
            !figures(&row)
                && gap <= 0.3 * height
                && gap + 1.5 <= usual
                && (header
                    || !first_filled(&row)
                        && row
                            .iter()
                            .all(|s| group.iter().any(|g| column(g) == column(s))))
        });
        match out.last_mut() {
            Some(group) if continues => group.extend(row),
            _ => out.push(row),
        }
    }
    out
}

/// True when at least half the pieces of a row are mostly digits.
fn figures(row: &[Span]) -> bool {
    let numeric = row
        .iter()
        .filter(|s| {
            let t = s.text();
            let digits = t.chars().filter(char::is_ascii_digit).count();
            digits * 2 > t.chars().filter(|c| c.is_alphanumeric()).count()
        })
        .count();
    numeric * 2 >= row.len()
}

/// Builds a table from aligned rows.
fn table(rows: Vec<Vec<Span>>) -> Raw {
    let columns = table_columns(&rows).unwrap_or_else(|| {
        let mut c: Vec<(f32, f32)> = rows.iter().flatten().map(|s| (s.x0, s.x1)).collect();
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        c
    });
    // The first and last column a piece overlaps, or the nearest one.
    let reach = |s: &Span| {
        let hit: Vec<usize> = (0..columns.len())
            .filter(|&i| s.x0 < columns[i].1 && s.x1 > columns[i].0)
            .collect();
        match (hit.first(), hit.last()) {
            (Some(a), Some(b)) => (*a, *b),
            _ => {
                let mid = (s.x0 + s.x1) / 2.0;
                let near = (0..columns.len())
                    .min_by(|a, b| {
                        let d = |i: usize| ((columns[i].0 + columns[i].1) / 2.0 - mid).abs();
                        d(*a).total_cmp(&d(*b))
                    })
                    .unwrap_or(0);
                (near, near)
            }
        }
    };
    let width = columns.len();
    let rows = join_wrapped(rows, |s| reach(s).0);
    let mut irregular = false;
    let mut out: Vec<Vec<RawCell>> = Vec::new();
    for row in rows {
        let mut cells: Vec<String> = vec![String::new(); width];
        let mut spans: Vec<(usize, u32)> = Vec::new();
        for span in &row {
            let (start, end) = reach(span);
            append(&mut cells[start], span.text().trim());
            if !spans.iter().any(|(s, _)| *s == start) {
                spans.push((start, (end - start + 1) as u32));
            }
        }
        let starts = spans.len();
        if starts < width {
            irregular = true;
        }
        let mut built = Vec::new();
        let mut c = 0;
        while c < width {
            let span = spans.iter().find(|(s, _)| *s == c).map_or(1, |(_, n)| *n);
            built.push(RawCell::new(std::mem::take(&mut cells[c]), span));
            c += span as usize;
        }
        out.push(built);
    }
    let irregular = irregular && out.len() > 2;
    Raw::Table {
        rows: out,
        irregular,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::build::*;

    fn texts(raws: &[Raw]) -> Vec<String> {
        raws.iter()
            .map(|r| match r {
                Raw::Text(lines) => lines.iter().map(Span::text).collect::<Vec<_>>().join(" / "),
                Raw::Item {
                    lines,
                    level,
                    ordered,
                } => format!(
                    "[{}{level}] {}",
                    if *ordered { "#" } else { "-" },
                    lines.iter().map(Span::text).collect::<Vec<_>>().join(" / ")
                ),
                Raw::Table { rows, .. } => format!(
                    "TABLE {}",
                    rows.iter()
                        .map(|r| r
                            .iter()
                            .map(|c| c.text.as_str())
                            .collect::<Vec<_>>()
                            .join("|"))
                        .collect::<Vec<_>>()
                        .join(" ; ")
                ),
            })
            .collect()
    }

    fn read(lines: Vec<Vec<Glyph>>) -> Vec<String> {
        texts(&blocks(rows(&page(1, lines)), &[]).0)
    }

    #[test]
    fn line_numbers_in_a_narrow_gutter_are_left_out() {
        let mut lines = Vec::new();
        for i in 0..12 {
            let top = 100.0 + i as f32 * 12.0;
            // Each left line is 40 characters, ending at x = 272; word
            // breaks fall in different places on each line, as in prose.
            let left = format!(
                "Left{:02} {} {}",
                i + 1,
                "a".repeat(10 + i),
                "b".repeat(22 - i)
            );
            lines.push(plain(72.0, top, 10.0, &left));
            if i % 5 == 4 {
                lines.push(plain(276.0, top, 10.0, &format!("{}", i + 1)));
            }
            let right = format!(
                "Right{:02} {} {}",
                i + 1,
                "c".repeat(5 + i),
                "d".repeat(16 - i)
            );
            lines.push(plain(290.0, top, 10.0, &right));
        }
        // Content order: line by line, left to right.
        for (i, g) in lines.iter_mut().flatten().enumerate() {
            g.index = i;
        }
        let blocks = read(lines);
        assert_eq!(blocks.len(), 2, "{blocks:?}");
        assert!(blocks[0].starts_with("Left01 "), "{blocks:?}");
        assert!(blocks[0].contains(" / Left12 "), "{blocks:?}");
        assert!(blocks[1].starts_with("Right01 "), "{blocks:?}");
        assert!(
            !blocks
                .iter()
                .any(|b| b.contains(" 5 ") || b.contains(" 10 ")),
            "{blocks:?}"
        );
    }

    #[test]
    fn a_sloping_line_stays_whole() {
        // Two lines that each rise 7 points from start to end, as the text
        // of a crooked scan does, 9 points apart.
        let line = |top: f32, start: usize, text: &str| -> Vec<Glyph> {
            text.chars()
                .enumerate()
                .map(|(i, c)| Glyph {
                    c,
                    index: start + i,
                    x0: 72.0 + i as f32 * 5.0,
                    x1: 77.0 + i as f32 * 5.0,
                    top: top + i as f32 * 0.25,
                    bottom: top + i as f32 * 0.25 + 12.0,
                    size: 10.0,
                    style: GlyphStyle::default(),
                })
                .collect()
        };
        let r = rows(&page(
            1,
            vec![
                line(100.0, 0, "The first line slopes up as it goes"),
                line(109.0, 100, "and so does the second line below"),
            ],
        ));
        let texts: Vec<String> = r.iter().map(|row| row[0].text()).collect();
        assert_eq!(
            texts,
            vec![
                "The first line slopes up as it goes",
                "and so does the second line below"
            ]
        );
    }

    #[test]
    fn an_accent_drawn_apart_joins_its_letter() {
        let mut glyphs = plain(72.0, 100.0, 10.0, "Geociencias");
        // A circumflex drawn over the "e" (x 97 to 102), after it in content.
        let mut accent = glyphs[5].clone();
        accent.c = 'ˆ';
        accent.index = glyphs[5].index;
        accent.x0 = 98.0;
        accent.x1 = 101.0;
        glyphs.insert(6, accent);
        for (i, g) in glyphs.iter_mut().enumerate() {
            g.index = i;
        }
        let r = rows(&page(1, vec![glyphs]));
        assert_eq!(r[0][0].text(), "Geociências");
    }

    #[test]
    fn words_spaces_and_rows() {
        // Shuffled input order, a missing space glyph and a wide gap.
        let mut glyphs = plain(72.0, 100.0, 10.0, "Hello");
        glyphs.extend(plain(102.0, 100.0, 10.0, "world"));
        glyphs.reverse();
        let r = rows(&page(1, vec![glyphs]));
        assert_eq!(r.len(), 1);
        assert_eq!(r[0][0].text(), "Hello world");
    }

    #[test]
    fn paragraphs_split_on_spacing_and_short_lines() {
        let blocks = read(vec![
            plain(
                72.0,
                100.0,
                10.0,
                "The first paragraph runs across the whole",
            ),
            plain(72.0, 112.0, 10.0, "line and ends here."),
            plain(
                72.0,
                124.0,
                10.0,
                "A second paragraph starts right after it.",
            ),
            plain(72.0, 150.0, 10.0, "A third one after a gap."),
        ]);
        assert_eq!(
            blocks,
            vec![
                "The first paragraph runs across the whole / line and ends here.",
                "A second paragraph starts right after it.",
                "A third one after a gap.",
            ]
        );
    }

    #[test]
    fn two_columns_are_read_one_after_the_other() {
        let mut lines = vec![plain(
            72.0,
            60.0,
            10.0,
            "A title line that spans most of the page width",
        )];
        for i in 0..4 {
            let top = 100.0 + i as f32 * 12.0;
            lines.push(plain(
                72.0,
                top,
                10.0,
                &format!("Left column line {i} with enough words in it"),
            ));
            lines.push(plain(
                330.0,
                top,
                10.0,
                &format!("Right column line {i} with enough words in"),
            ));
        }
        let blocks = read(lines);
        assert_eq!(blocks[0], "A title line that spans most of the page width");
        assert_eq!(blocks.len(), 3, "{blocks:?}");
        assert!(
            blocks[1].starts_with("Left column line 0")
                && blocks[1].contains("/ Left column line 3"),
            "{blocks:?}"
        );
        assert!(
            blocks[2].starts_with("Right column line 0")
                && blocks[2].contains("/ Right column line 3"),
            "{blocks:?}"
        );
    }

    #[test]
    fn aligned_short_cells_make_a_table() {
        let mut lines = vec![plain(72.0, 60.0, 10.0, "Results for the year are below.")];
        for (i, (a, b, c)) in [
            ("Region", "Q1", "Q2"),
            ("North", "10", "12"),
            ("South", "7", "9"),
        ]
        .iter()
        .enumerate()
        {
            let top = 100.0 + i as f32 * 14.0;
            lines.push(plain(72.0, top, 10.0, a));
            lines.push(plain(200.0, top, 10.0, b));
            lines.push(plain(300.0, top, 10.0, c));
        }
        let blocks = read(lines);
        assert_eq!(
            blocks,
            vec![
                "Results for the year are below.",
                "TABLE Region|Q1|Q2 ; North|10|12 ; South|7|9"
            ]
        );
    }

    #[test]
    fn wrapped_header_and_cells_stay_in_their_rows() {
        let row = |top: f32, cells: &[(f32, &str)]| -> Vec<Vec<Glyph>> {
            cells.iter().map(|(x, t)| plain(*x, top, 10.0, t)).collect()
        };
        let mut lines = Vec::new();
        lines.extend(row(100.0, &[(200.0, "Weight"), (300.0, "Price")]));
        lines.extend(row(110.0, &[(200.0, "(kg)"), (300.0, "(USD)")]));
        lines.extend(row(124.0, &[(72.0, "Apple"), (200.0, "1.2"), (300.0, "3")]));
        // A dash marks an empty cell; it is not a bullet for the next one.
        lines.extend(row(138.0, &[(72.0, "Pear"), (200.0, "-"), (300.0, "4")]));
        lines.extend(row(
            152.0,
            &[(72.0, "Plum"), (200.0, "0.8"), (300.0, "Sold by the box")],
        ));
        lines.extend(row(162.0, &[(300.0, "in spring")]));
        lines.extend(row(176.0, &[(72.0, "Fig"), (200.0, "2"), (300.0, "5")]));
        assert_eq!(
            read(lines),
            vec![
                "TABLE |Weight (kg)|Price (USD) ; Apple|1.2|3 ; Pear|-|4 ; \
                 Plum|0.8|Sold by the box in spring ; Fig|2|5"
            ]
        );
    }

    #[test]
    fn a_row_with_a_long_cell_stays_in_the_table() {
        let mut lines = Vec::new();
        for (i, (a, b, c)) in [
            ("Case", "Onset", "Comment"),
            ("8", "3 days", "Birthweight 2690 g"),
            (
                "29",
                "3 days",
                "Antepartum haemorrhage with an irritable baby who was feeding poorly",
            ),
            ("34", "4 days", "Breech"),
            ("37", "5 days", "Induced"),
        ]
        .iter()
        .enumerate()
        {
            let top = 100.0 + i as f32 * 14.0;
            lines.push(plain(72.0, top, 10.0, a));
            lines.push(plain(150.0, top, 10.0, b));
            lines.push(plain(250.0, top, 10.0, c));
        }
        let blocks = read(lines);
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        assert!(blocks[0].contains("29|3 days|Antepartum"), "{blocks:?}");
    }

    #[test]
    fn bullets_numbers_and_nesting() {
        let blocks = read(vec![
            plain(72.0, 100.0, 10.0, "• First item"),
            plain(72.0, 112.0, 10.0, "• Second item that wraps onto"),
            plain(80.0, 124.0, 10.0, "a second line"),
            plain(90.0, 136.0, 10.0, "– Nested point"),
            plain(72.0, 148.0, 10.0, "1. Numbered"),
            plain(72.0, 160.0, 10.0, "iv) Roman"),
        ]);
        assert_eq!(
            blocks,
            vec![
                "[-0] • First item",
                "[-0] • Second item that wraps onto / a second line",
                "[-1] – Nested point",
                "[#0] 1. Numbered",
                "[#0] iv) Roman",
            ]
        );
    }

    #[test]
    fn detached_bullet_glyph_joins_its_text() {
        let mut row = plain(72.0, 100.0, 10.0, "•");
        row.extend(plain(90.0, 100.0, 10.0, "Item text here"));
        assert_eq!(read(vec![row]), vec!["[-0] • Item text here"]);
    }

    #[test]
    fn heading_lines_stay_separate() {
        let blocks = read(vec![
            bold(72.0, 100.0, 14.0, "Introduction"),
            plain(72.0, 118.0, 10.0, "Body text follows the heading."),
        ]);
        assert_eq!(
            blocks,
            vec!["Introduction", "Body text follows the heading."]
        );
    }

    #[test]
    fn list_item_with_bold_lead_keeps_its_second_line() {
        let mut first = plain(72.0, 100.0, 10.0, "• ");
        first.extend(bold(82.0, 100.0, 10.0, "Bold lead words here:"));
        first.extend(plain(187.0, 100.0, 10.0, " Two"));
        let blocks = read(vec![first, plain(82.0, 112.0, 10.0, "more words after.")]);
        assert_eq!(
            blocks,
            vec!["[-0] • Bold lead words here: Two / more words after."]
        );
    }

    #[test]
    fn markers() {
        assert_eq!(
            marker("• x"),
            Some(Marker {
                ordered: false,
                rest: "x"
            })
        );
        assert_eq!(marker("12. x").map(|m| m.ordered), Some(true));
        assert_eq!(marker("b) x").map(|m| m.ordered), Some(true));
        assert_eq!(marker("-5 degrees"), None);
        assert_eq!(marker("3.5 million"), None);
        assert_eq!(marker("e.g. this"), None);
        assert_eq!(marker("2024. A year"), None);
    }

    #[test]
    fn common_sizes() {
        assert_eq!(common_size([10.0, 10.1, 12.0, 9.9].into_iter()), 10.0);
    }
}
