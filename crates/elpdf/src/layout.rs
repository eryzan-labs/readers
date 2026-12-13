//! Turns the characters of one page into blocks in reading order.
//!
//! 1. Characters on the same baseline form a row.
//! 2. Large gaps split a row into spans (column text, table cells).
//! 3. Runs of rows made of short, separate spans are tables.
//! 4. The rest is cut into bands at full-width lines and tables; inside a
//!    band, clear vertical gutters mark columns, read one after the other.
//! 5. Lines become paragraphs and list items by spacing, indent and markers.

use crate::page::{Glyph, GlyphStyle, Page};

/// A gap wider than this many font sizes splits a row into spans.
const SPLIT_GAP: f32 = 0.9;
/// A gap wider than this many font sizes is a space between words.
const WORD_GAP: f32 = 0.18;
/// A span at least this share of the text width is full-width.
const WIDE: f32 = 0.55;
/// Narrowest gutter between columns, in points.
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

    pub fn width(&self) -> f32 {
        self.x1 - self.x0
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
    let mut glyphs: Vec<&Glyph> = page.glyphs.iter().collect();
    glyphs.sort_by(|a, b| {
        a.center_y()
            .total_cmp(&b.center_y())
            .then(a.x0.total_cmp(&b.x0))
    });

    // Group characters whose vertical centres are close.
    let mut lines: Vec<(f32, f32, Vec<Glyph>)> = Vec::new();
    for g in glyphs {
        let c = g.center_y();
        let h = g.height();
        let found = lines
            .iter_mut()
            .rev()
            .take(4)
            .find(|(lc, lh, _)| (c - *lc).abs() <= 0.35 * h.min(*lh));
        match found {
            Some((_, _, members)) => members.push(g.clone()),
            None => lines.push((c, h, vec![g.clone()])),
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let lines = attach_superscripts(lines);

    let mut rows = Vec::new();
    for (_, _, mut members) in lines {
        members.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        // Some PDFs draw bold text twice, slightly offset.
        // Ligatures such as "tt" give two characters in one box, but next
        // to each other in content order; drawn-twice text does not.
        members.dedup_by(|b, a| {
            b.c == a.c && (b.x0 - a.x0).abs() < 0.15 * a.size && b.index.abs_diff(a.index) > 1
        });

        let mut spans = Vec::new();
        let mut start = 0;
        let mut last_x1: Option<f32> = None;
        for (i, g) in members.iter().enumerate() {
            if g.is_space() {
                continue;
            }
            if let Some(x1) = last_x1
                && g.x0 - x1 > SPLIT_GAP * g.size
            {
                spans.extend(Span::from_glyphs(&members[start..i]));
                start = i;
            }
            last_x1 = Some(g.x1);
        }
        spans.extend(Span::from_glyphs(&members[start..]));

        // A bullet or number standing apart belongs to the text after it.
        let mut merged: Vec<Span> = Vec::new();
        for span in spans {
            match merged.last_mut() {
                Some(prev) if marker(&prev.text()).is_some_and(|m| m.rest.is_empty()) => {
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
    /// Table rows, each a list of cells with their column span.
    Table {
        rows: Vec<Vec<(String, u32)>>,
        irregular: bool,
    },
}

/// One page's blocks in reading order, and whether its layout is hard to
/// read reliably.
pub(crate) fn blocks(rows: Vec<Vec<Span>>) -> (Vec<Raw>, bool) {
    if rows.is_empty() {
        return (Vec::new(), false);
    }
    let left = rows.iter().flatten().map(|s| s.x0).fold(f32::MAX, f32::min);
    let right = rows.iter().flatten().map(|s| s.x1).fold(f32::MIN, f32::max);
    let text_width = (right - left).max(1.0);

    // Find tables first, so their columns are not read as page columns.
    let tabular: Vec<bool> = rows.iter().map(|r| is_tabular(r)).collect();
    let mut elements: Vec<Element> = Vec::new();
    let mut i = 0;
    while i < rows.len() {
        if tabular[i] {
            let mut j = i + 1;
            while j < rows.len() && tabular[j] && close(&rows[j - 1], &rows[j]) {
                j += 1;
            }
            if j - i >= 2 {
                elements.push(Element::Table(rows[i..j].to_vec()));
                i = j;
                continue;
            }
        }
        for span in &rows[i] {
            elements.push(Element::Span(span.clone()));
        }
        i += 1;
    }

    // Cut into bands at full-width spans and tables. Full-width lines and
    // bands without columns share one key, so a paragraph whose last line is
    // short is still read as one paragraph.
    let mut out = Vec::new();
    let mut complex = false;
    let mut band: Vec<Span> = Vec::new();
    let mut keys = Keys::default();
    for element in elements {
        match element {
            Element::Table(rows) => {
                complex |= flush(&mut band, &mut keys, &mut out);
                out.push(Ordered::Table(rows));
            }
            Element::Span(span) if span.width() >= WIDE * text_width => {
                complex |= flush(&mut band, &mut keys, &mut out);
                out.push(Ordered::Line(span, (keys.flow, 0)));
            }
            Element::Span(span) => band.push(span),
        }
    }
    complex |= flush(&mut band, &mut keys, &mut out);

    (group(out, right), complex)
}

enum Element {
    Span(Span),
    Table(Vec<Vec<Span>>),
}

/// Text in reading order. Lines carry a (band, column) key: a change of key
/// ends a paragraph.
enum Ordered {
    Line(Span, (usize, usize)),
    Table(Vec<Vec<Span>>),
}

/// Rows of short separate pieces of text, like table cells.
fn is_tabular(row: &[Span]) -> bool {
    if row.len() < 2 {
        return false;
    }
    let chars: Vec<usize> = row.iter().map(Span::chars).collect();
    let average = chars.iter().sum::<usize>() as f32 / chars.len() as f32;
    average <= CELL_CHARS && chars.iter().all(|c| *c <= 60)
}

/// True when two rows are near enough to belong to one table.
fn close(a: &[Span], b: &[Span]) -> bool {
    let a_bottom = a.iter().map(|s| s.bottom).fold(f32::MIN, f32::max);
    let b_top = b.iter().map(|s| s.top).fold(f32::MAX, f32::min);
    let height = a.iter().map(|s| s.bottom - s.top).fold(0.0, f32::max);
    b_top - a_bottom <= 2.5 * height
}

/// Keys that tell paragraphs in different columns apart.
#[derive(Default)]
struct Keys {
    /// Key of the current single-column text.
    flow: usize,
    next: usize,
}

impl Keys {
    fn fresh(&mut self) -> usize {
        self.next += 1;
        self.next
    }
}

/// Orders the spans of one band, column by column. Returns true when the
/// band has more columns than elpdf reads reliably.
fn flush(band: &mut Vec<Span>, keys: &mut Keys, out: &mut Vec<Ordered>) -> bool {
    if band.is_empty() {
        return false;
    }
    let spans = std::mem::take(band);
    let gutters = gutters(&spans);
    let id = if gutters.is_empty() {
        keys.flow
    } else {
        let id = keys.fresh();
        keys.flow = keys.fresh();
        id
    };
    let column = |s: &Span| gutters.iter().filter(|g| **g < (s.x0 + s.x1) / 2.0).count();
    let mut keyed: Vec<(usize, Span)> = spans.into_iter().map(|s| (column(&s), s)).collect();
    keyed.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.top.total_cmp(&b.1.top))
            .then(a.1.x0.total_cmp(&b.1.x0))
    });
    for (col, span) in keyed {
        out.push(Ordered::Line(span, (id, col)));
    }
    gutters.len() >= 3
}

/// The x positions of clear vertical gaps between columns of text.
fn gutters(spans: &[Span]) -> Vec<f32> {
    let left = spans.iter().map(|s| s.x0).fold(f32::MAX, f32::min);
    let right = spans.iter().map(|s| s.x1).fold(f32::MIN, f32::max);
    if right - left < 3.0 * MIN_GUTTER {
        return Vec::new();
    }
    let mut covered: Vec<(f32, f32)> = spans.iter().map(|s| (s.x0, s.x1)).collect();
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut gaps = Vec::new();
    let mut reach = covered[0].1;
    for (x0, x1) in covered.iter().skip(1) {
        if *x0 - reach >= MIN_GUTTER {
            gaps.push((reach + *x0) / 2.0);
        }
        reach = reach.max(*x1);
    }
    // A real column has text on several rows on each side of the gutter.
    let rows_on = |pred: &dyn Fn(&Span) -> bool| {
        let mut tops: Vec<i32> = spans
            .iter()
            .filter(|s| pred(s))
            .map(|s| s.top.round() as i32)
            .collect();
        tops.dedup();
        tops.len()
    };
    gaps.into_iter()
        .filter(|g| rows_on(&|s: &Span| s.x1 <= *g) >= 3 && rows_on(&|s: &Span| s.x0 >= *g) >= 3)
        .collect()
}

/// Groups ordered lines into paragraphs and list items.
fn group(ordered: Vec<Ordered>, right: f32) -> Vec<Raw> {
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
    let mut out: Vec<(f32, f32, Vec<Glyph>)> = Vec::new();
    let mut pending: Option<(f32, f32, Vec<Glyph>)> = None;
    for line in lines {
        // A small line waiting for the line below it.
        if let Some(small) = pending.take() {
            let (st, sb) = extent(&small.2);
            let (lt, lb) = extent(&line.2);
            if size(&small.2) < 0.8 * size(&line.2) && sb > lt && st < lb {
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
            if small_size < 0.8 * size(&prev.2) && lt < pb && lb > pt {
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

/// Builds a table from aligned rows.
fn table(rows: Vec<Vec<Span>>) -> Raw {
    // Column anchors: left edges that line up across rows.
    let mut anchors: Vec<f32> = Vec::new();
    for span in rows.iter().flatten() {
        if !anchors
            .iter()
            .any(|a| (a - span.x0).abs() <= 0.8 * span.size)
        {
            anchors.push(span.x0);
        }
    }
    anchors.sort_by(f32::total_cmp);
    let column = |x: f32| anchors.iter().rposition(|a| *a <= x + 2.0).unwrap_or(0);

    let width = anchors.len();
    let mut irregular = false;
    let mut out: Vec<Vec<(String, u32)>> = Vec::new();
    for row in rows {
        let mut cells: Vec<String> = vec![String::new(); width];
        let mut spans: Vec<(usize, u32)> = Vec::new();
        for span in &row {
            let start = column(span.x0);
            let end = column(span.x1 - 1.0).max(start);
            if !cells[start].is_empty() {
                cells[start].push(' ');
            }
            cells[start].push_str(span.text().trim());
            spans.push((start, (end - start + 1) as u32));
        }
        if row.len() < width {
            irregular = true;
        }
        let mut built = Vec::new();
        let mut c = 0;
        while c < width {
            let span = spans.iter().find(|(s, _)| *s == c).map_or(1, |(_, n)| *n);
            built.push((std::mem::take(&mut cells[c]), span));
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
                            .map(|(t, _)| t.as_str())
                            .collect::<Vec<_>>()
                            .join("|"))
                        .collect::<Vec<_>>()
                        .join(" ; ")
                ),
            })
            .collect()
    }

    fn read(lines: Vec<Vec<Glyph>>) -> Vec<String> {
        texts(&blocks(rows(&page(1, lines))).0)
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
