//! Builds an [`eldoc::Document`] from the pages of a PDF.

use std::collections::HashMap;

use eldoc::{Block, BlockKind, Cell, Document, Flag, Inline, ListItem, Metadata, Origin, Table};

use crate::Options;
use crate::grid;
use crate::layout::{self, Raw, RawCell, Span};
use crate::page::{GlyphStyle, Page};
use crate::pdf::{Info, Mark};

/// Share of the page height, at the top and at the bottom, where running
/// headers and footers are looked for.
const EDGE: f32 = 0.1;
/// A page with fewer characters than this, mostly covered by pictures, is
/// taken to be scanned.
const SCANNED_CHARS: usize = 20;

pub(crate) fn document(info: Info, pages: Vec<Page>, options: &Options) -> Document {
    let mut page_rows: Vec<Vec<Vec<Span>>> = pages.iter().map(layout::rows).collect();
    if !options.headers_footers {
        let body = body_size(&page_rows);
        remove_running_lines(&pages, &mut page_rows, body);
    }
    let body = body_size(&page_rows);

    // Read every page, keeping headings by size until their levels are known.
    let mut pieces: Vec<Piece> = Vec::new();
    for (page, rows) in pages.iter().zip(page_rows) {
        let start = pieces.len();
        let visible = page.glyphs.iter().filter(|g| !g.is_space()).count();
        let (raws, complex) = layout::blocks(rows, &grid::find(&page.rules));
        read_page(raws, page.number, body, &mut pieces);

        let mut flags = Vec::new();
        if complex || page.rotated > visible.max(10) {
            flags.push(Flag::ComplexLayout);
        }
        if visible < SCANNED_CHARS && page.image_cover >= 0.5 {
            pieces.push(Piece {
                page: page.number,
                kind: PieceKind::Block(
                    Block::new(BlockKind::Image {
                        alt: String::new(),
                        src: None,
                        caption: None,
                    })
                    .flagged(Flag::Scanned),
                ),
            });
        }
        for piece in &mut pieces[start..] {
            for flag in &flags {
                piece.flag(flag.clone());
            }
        }
    }

    let by_size = heading_levels(&pieces);
    let marked = outline_levels(&mut pieces, &info.outline);
    let mut blocks: Vec<Block> = Vec::new();
    for (i, piece) in pieces.into_iter().enumerate() {
        let origin = Origin::Page { page: piece.page };
        let block = match piece.kind {
            PieceKind::Heading {
                size,
                content,
                flags,
            } => {
                let level = match &marked {
                    Some(m) => m.level(i, size),
                    None => by_size(size),
                };
                let mut b = Block::new(BlockKind::Heading { level, content });
                b.flags = flags;
                b
            }
            PieceKind::Block(b) => b,
        };
        let block = block.at(origin);
        if !join_across_pages(&mut blocks, &block) {
            blocks.push(block);
        }
    }

    let title = info
        .title
        .filter(|t| useful_title(t))
        .or_else(|| first_heading(&blocks));
    let mut doc = Document::new();
    doc.meta = Metadata {
        title,
        author: info.author,
        date: info.created,
        media_type: Some("application/pdf".into()),
        ..Metadata::default()
    };
    doc.blocks = blocks;
    doc
}

/// Something read from a page.
struct Piece {
    page: u32,
    kind: PieceKind,
}

enum PieceKind {
    /// A heading, by its font size in half points; bold body text is 0.
    Heading {
        size: i32,
        content: Vec<Inline>,
        flags: Vec<Flag>,
    },
    Block(Block),
}

impl Piece {
    fn flag(&mut self, flag: Flag) {
        match &mut self.kind {
            PieceKind::Heading { flags, .. } => {
                if !flags.contains(&flag) {
                    flags.push(flag)
                }
            }
            PieceKind::Block(b) => {
                if !b.flags.contains(&flag) {
                    b.flags.push(flag)
                }
            }
        }
    }
}

fn read_page(raws: Vec<Raw>, page: u32, body: f32, out: &mut Vec<Piece>) {
    let mut items: Vec<(u8, bool, Vec<Inline>)> = Vec::new();
    let push = |kind, out: &mut Vec<Piece>| out.push(Piece { page, kind });
    let flush = |items: &mut Vec<(u8, bool, Vec<Inline>)>, out: &mut Vec<Piece>| {
        for list in lists(std::mem::take(items)) {
            out.push(Piece {
                page,
                kind: PieceKind::Block(list),
            });
        }
    };

    for raw in raws {
        match raw {
            // A numbered line in heading-sized type is a heading.
            Raw::Item { lines, .. } if is_big(&lines, body) => {
                flush(&mut items, out);
                push(text_block(&lines, body), out);
            }
            Raw::Item {
                mut lines,
                level,
                ordered,
            } => {
                lines[0] = layout::strip_marker(lines[0].clone());
                items.push((level, ordered, inlines(join_lines(&lines))))
            }
            Raw::Text(lines) => {
                flush(&mut items, out);
                push(text_block(&lines, body), out);
            }
            Raw::Table { rows, irregular } => {
                flush(&mut items, out);
                push(PieceKind::Block(table(rows, irregular)), out);
            }
        }
    }
    flush(&mut items, out);
}

fn line_size(lines: &[Span]) -> f32 {
    layout::common_size(
        lines
            .iter()
            .flat_map(|l| std::iter::repeat_n(l.size, l.chars())),
    )
}

fn is_big(lines: &[Span], body: f32) -> bool {
    let size = line_size(lines);
    lines.len() <= 3 && size >= body * 1.15 && size >= body + 1.0
}

/// A paragraph, heading or code block from lines of text.
fn text_block(lines: &[Span], body: f32) -> PieceKind {
    let pieces = join_lines(lines);
    let text: String = pieces.iter().map(|(t, _)| t.as_str()).collect();
    let chars = text.chars().count();
    let size = line_size(lines);
    let bold = lines.iter().all(|l| l.bold);
    let has_letters = text.chars().any(char::is_alphabetic);

    let big = is_big(lines, body);
    let ends_sentence = text.trim_end().ends_with(['.', ',', ';']);
    if has_letters && lines.len() <= 3 && chars <= 200 && big {
        return PieceKind::Heading {
            size: (size * 2.0).round() as i32,
            content: vec![Inline::Text { text }],
            flags: Vec::new(),
        };
    }
    if has_letters
        && bold
        && lines.len() <= 2
        && chars <= 100
        && !ends_sentence
        && size >= body - 0.5
    {
        return PieceKind::Heading {
            size: 0,
            content: vec![Inline::Text { text }],
            flags: Vec::new(),
        };
    }
    if lines.len() >= 2 && pieces.iter().all(|(t, s)| s.mono || t.trim().is_empty()) {
        let code = lines.iter().map(Span::text).collect::<Vec<_>>().join("\n");
        return PieceKind::Block(Block::code(None, code));
    }
    PieceKind::Block(Block::new(BlockKind::Paragraph {
        content: inlines(pieces),
    }))
}

/// Joins the lines of a paragraph, mending words hyphenated at line ends.
fn join_lines(lines: &[Span]) -> Vec<(String, GlyphStyle)> {
    let mut out: Vec<(String, GlyphStyle)> = Vec::new();
    for line in lines {
        let next_starts_lower = line.text().chars().next().is_some_and(char::is_lowercase);
        if let Some((last, _)) = out.last_mut() {
            let hyphenated = {
                let mut tail = last.chars().rev();
                tail.next() == Some('-') && tail.next().is_some_and(char::is_alphabetic)
            };
            if hyphenated && next_starts_lower {
                last.pop();
            } else {
                last.push(' ');
            }
        }
        out.extend(line.pieces.iter().cloned());
    }
    out
}

/// Text pieces with styles to inlines. Spaces at the edges of a styled run
/// stay outside it.
fn inlines(pieces: Vec<(String, GlyphStyle)>) -> Vec<Inline> {
    // Merge runs of the same style.
    let mut runs: Vec<(String, GlyphStyle)> = Vec::new();
    for (text, style) in pieces {
        match runs.last_mut() {
            Some((t, s)) if *s == style || text.trim().is_empty() => t.push_str(&text),
            _ => runs.push((text, style)),
        }
    }
    let plain_all = runs.len() == 1;
    let mut out: Vec<Inline> = Vec::new();
    let push_text = |out: &mut Vec<Inline>, s: &str| {
        if s.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(Inline::Text { text }) => text.push_str(s),
            _ => out.push(Inline::Text {
                text: s.to_string(),
            }),
        }
    };
    for (text, style) in runs {
        // A paragraph entirely in one style is plain text.
        if plain_all || style == GlyphStyle::default() || text.trim().is_empty() {
            push_text(&mut out, &text);
            continue;
        }
        let lead = &text[..text.len() - text.trim_start().len()];
        let trail = &text[text.trim_end().len()..];
        let core = text.trim();
        push_text(&mut out, lead);
        let styled = if style.mono {
            Inline::Code {
                code: core.to_string(),
            }
        } else {
            let mut inner = vec![Inline::Text {
                text: core.to_string(),
            }];
            if style.italic {
                inner = vec![Inline::Emphasis { content: inner }];
            }
            if style.bold {
                inner = vec![Inline::Strong { content: inner }];
            }
            inner.remove(0)
        };
        out.push(styled);
        push_text(&mut out, trail);
    }
    if let Some(Inline::Text { text }) = out.first_mut() {
        *text = text.trim_start().to_string();
    }
    if let Some(Inline::Text { text }) = out.last_mut() {
        *text = text.trim_end().to_string();
    }
    out.retain(|i| !matches!(i, Inline::Text { text } if text.is_empty()));
    out
}

/// Nests list items by level.
fn lists(items: Vec<(u8, bool, Vec<Inline>)>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut stack: Vec<(u8, bool, Vec<ListItem>)> = Vec::new();

    fn close(stack: &mut Vec<(u8, bool, Vec<ListItem>)>, out: &mut Vec<Block>) {
        let Some((_, ordered, items)) = stack.pop() else {
            return;
        };
        let list = Block::new(BlockKind::List { ordered, items });
        match stack.last_mut() {
            Some((_, _, parent)) => match parent.last_mut() {
                Some(item) => item.blocks.push(list),
                None => parent.push(ListItem { blocks: vec![list] }),
            },
            None => out.push(list),
        }
    }

    for (level, ordered, content) in items {
        while stack.last().is_some_and(|(l, _, _)| level < *l) {
            close(&mut stack, &mut out);
        }
        if let Some((l, o, _)) = stack.last()
            && *l == level
            && *o != ordered
        {
            close(&mut stack, &mut out);
        }
        if stack.last().is_none_or(|(l, _, _)| level > *l) {
            stack.push((level, ordered, Vec::new()));
        }
        let paragraph = Block::new(BlockKind::Paragraph { content });
        if let Some((_, _, items)) = stack.last_mut() {
            items.push(ListItem {
                blocks: vec![paragraph],
            });
        }
    }
    while !stack.is_empty() {
        close(&mut stack, &mut out);
    }
    out
}

fn table(rows: Vec<Vec<RawCell>>, irregular: bool) -> Block {
    let rows = rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|c| {
                    let mut cell = Cell::text(c.text);
                    cell.col_span = c.cols;
                    cell.row_span = c.rows;
                    cell
                })
                .collect()
        })
        .collect();
    let block = Block::new(BlockKind::Table(Table {
        header_rows: 1,
        rows,
    }));
    if irregular {
        block.flagged(Flag::BrokenTable)
    } else {
        block
    }
}

/// The font size of most of the text.
fn body_size(pages: &[Vec<Vec<Span>>]) -> f32 {
    let size = layout::common_size(
        pages
            .iter()
            .flatten()
            .flatten()
            .flat_map(|s| std::iter::repeat_n(s.size, s.chars())),
    );
    if size > 0.0 { size } else { 10.0 }
}

/// Maps heading font sizes to levels: the largest size is level 1, bold
/// text at body size comes last.
fn heading_levels(pieces: &[Piece]) -> impl Fn(i32) -> u8 + use<> {
    let mut sizes: Vec<i32> = pieces
        .iter()
        .filter_map(|p| match p.kind {
            PieceKind::Heading { size, .. } if size > 0 => Some(size),
            _ => None,
        })
        .collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.dedup();
    move |size| {
        let rank = if size == 0 {
            sizes.len()
        } else {
            sizes.iter().position(|s| *s == size).unwrap_or(0)
        };
        (rank as u8 + 1).min(6)
    }
}

/// Heading levels taken from the document's bookmarks.
struct OutlineLevels {
    /// Level of each heading a bookmark points at, by piece index.
    fixed: HashMap<usize, u8>,
    /// Level of matched headings, by font size in half points.
    by_size: Vec<(i32, u8)>,
}

impl OutlineLevels {
    fn level(&self, index: usize, size: i32) -> u8 {
        if let Some(level) = self.fixed.get(&index) {
            return *level;
        }
        let deepest = self.by_size.iter().map(|(_, l)| *l).max().unwrap_or(1);
        if size <= 0 {
            return (deepest + 1).min(6);
        }
        if let Some((_, level)) = self.by_size.iter().find(|(s, _)| *s == size) {
            return *level;
        }
        // Under the nearest bigger size that has a level, or on top.
        let bigger = self
            .by_size
            .iter()
            .filter(|(s, _)| *s > size)
            .min_by_key(|(s, _)| *s);
        match bigger {
            Some((_, level)) => (level + 1).min(6),
            None => 1,
        }
    }
}

/// Finds the text each bookmark points at. A heading found there takes the
/// bookmark's depth as its level, and a short paragraph becomes a heading.
/// Returns `None` when no bookmark matches the text.
fn outline_levels(pieces: &mut [Piece], outline: &[Mark]) -> Option<OutlineLevels> {
    if outline.is_empty() {
        return None;
    }
    let mut on_page: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, piece) in pieces.iter().enumerate() {
        on_page.entry(piece.page).or_default().push(i);
    }
    let mut fixed = HashMap::new();
    let mut sizes: HashMap<i32, HashMap<u8, usize>> = HashMap::new();
    for mark in outline {
        let Some(candidates) = on_page.get(&mark.page) else {
            continue;
        };
        let title = Key::new(&mark.title);
        let found = candidates.iter().copied().find(|i| {
            !fixed.contains_key(i)
                && match &pieces[*i].kind {
                    PieceKind::Heading { content, .. } => title.matches(&plain_text(content)),
                    PieceKind::Block(Block {
                        kind: BlockKind::Paragraph { content },
                        ..
                    }) => {
                        let text = plain_text(content);
                        text.chars().count() <= 200 && title.matches(&text)
                    }
                    _ => false,
                }
        });
        let Some(i) = found else { continue };
        let level = (mark.depth + 1).min(6);
        fixed.insert(i, level);
        let piece = &mut pieces[i];
        match &mut piece.kind {
            PieceKind::Heading { size, .. } => {
                if *size > 0 {
                    *sizes.entry(*size).or_default().entry(level).or_default() += 1;
                }
            }
            PieceKind::Block(block) => {
                let BlockKind::Paragraph { content } = &mut block.kind else {
                    continue;
                };
                piece.kind = PieceKind::Heading {
                    size: 0,
                    content: std::mem::take(content),
                    flags: std::mem::take(&mut block.flags),
                };
            }
        }
    }
    if fixed.is_empty() {
        return None;
    }
    // A heading bigger than every bookmarked one, such as the document's
    // title, sits above the outline: bookmark levels move down one.
    let biggest = sizes.keys().copied().max().unwrap_or(0);
    let above = pieces.iter().enumerate().any(|(i, p)| {
        !fixed.contains_key(&i)
            && matches!(p.kind, PieceKind::Heading { size, .. } if size > biggest)
    });
    if above && biggest > 0 {
        for level in fixed.values_mut() {
            *level = (*level + 1).min(6);
        }
        for levels in sizes.values_mut() {
            *levels = levels.drain().map(|(l, n)| ((l + 1).min(6), n)).collect();
        }
    }
    let mut by_size: Vec<(i32, u8)> = sizes
        .into_iter()
        .map(|(size, levels)| {
            let level = levels
                .into_iter()
                .max_by_key(|(level, count)| (*count, std::cmp::Reverse(*level)))
                .map_or(1, |(level, _)| level);
            (size, level)
        })
        .collect();
    by_size.sort_unstable();
    Some(OutlineLevels { fixed, by_size })
}

/// Text compared loosely: letters and digits only, in lower case, and also
/// without a leading section number such as "2.1" or "IV".
struct Key {
    full: String,
    bare: String,
}

impl Key {
    fn new(text: &str) -> Self {
        let words: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        let numbering = |w: &String| {
            w.chars().all(|c| c.is_ascii_digit())
                || (w.len() <= 4 && w.chars().all(|c| matches!(c, 'i' | 'v' | 'x')))
                || (w.len() == 1 && words.len() > 1)
        };
        let bare_from = words
            .iter()
            .position(|w| !numbering(w) && w != "chapter" && w != "section" && w != "part")
            .unwrap_or(words.len());
        Key {
            full: words.join(" "),
            bare: words[bare_from..].join(" "),
        }
    }

    fn matches(&self, text: &str) -> bool {
        let other = Key::new(text);
        !self.full.is_empty()
            && (self.full == other.full || (!self.bare.is_empty() && self.bare == other.bare))
    }
}

/// Removes page numbers and lines repeated at the top or bottom of pages.
fn remove_running_lines(pages: &[Page], rows: &mut [Vec<Vec<Span>>], body: f32) {
    let key = |row: &[Span]| -> String {
        row.iter()
            .map(Span::text)
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .filter(|c| !c.is_whitespace())
            .collect()
    };
    let edges: Vec<Vec<bool>> = pages
        .iter()
        .zip(rows.iter())
        .map(|(p, r)| edge_rows(p, r))
        .collect();

    let mut seen: HashMap<String, usize> = HashMap::new();
    for (rows, edge) in rows.iter().zip(&edges) {
        let mut keys: Vec<String> = rows
            .iter()
            .zip(edge)
            .filter(|(_, e)| **e)
            .map(|(r, _)| key(r))
            .collect();
        keys.sort();
        keys.dedup();
        for k in keys {
            *seen.entry(k).or_default() += 1;
        }
    }
    let repeated = |k: &str| {
        pages.len() >= 3
            && seen
                .get(k)
                .is_some_and(|n| *n * 2 >= pages.len() && *n >= 2)
    };

    for (rows, edge) in rows.iter_mut().zip(edges) {
        let mut edge = edge.into_iter();
        rows.retain(|r| {
            let at_edge = edge.next().unwrap_or(false);
            !(at_edge
                && (repeated(&key(r)) || is_page_number(r) || (small(r, body) && !footnote(r))))
        });
    }
}

/// Rows that could be running headers or footers: near the top or bottom of
/// the page, and set apart from the body by a gap.
fn edge_rows(page: &Page, rows: &[Vec<Span>]) -> Vec<bool> {
    let top = |r: &[Span]| r.iter().map(|s| s.top).fold(f32::MAX, f32::min);
    let bottom = |r: &[Span]| r.iter().map(|s| s.bottom).fold(f32::MIN, f32::max);
    let height = |r: &[Span]| bottom(r) - top(r);
    let mut out = vec![false; rows.len()];

    // From the top down, while rows stay in the top zone.
    for i in 0..rows.len() {
        if top(&rows[i]) >= EDGE * page.height {
            break;
        }
        let apart = rows
            .get(i + 1)
            .is_none_or(|next| top(next) - bottom(&rows[i]) >= height(&rows[i]));
        if apart {
            for flag in &mut out[..=i] {
                *flag = true;
            }
        }
    }
    // From the bottom up.
    for i in (0..rows.len()).rev() {
        if bottom(&rows[i]) <= (1.0 - EDGE) * page.height {
            break;
        }
        let apart = i == 0 || top(&rows[i]) - bottom(&rows[i - 1]) >= height(&rows[i]);
        if apart {
            for flag in &mut out[i..] {
                *flag = true;
            }
        }
    }
    out
}

/// Text set smaller than the body, as running headers and footers usually are.
fn small(row: &[Span], body: f32) -> bool {
    let size = layout::common_size(
        row.iter()
            .flat_map(|s| std::iter::repeat_n(s.size, s.chars())),
    );
    size > 0.0 && size <= body * 0.92
}

/// A footnote line: a number or mark, then a sentence. Footnotes are
/// content, so small type alone does not remove them.
fn footnote(row: &[Span]) -> bool {
    let text: String = row.iter().map(Span::text).collect::<Vec<_>>().join(" ");
    let text = text.trim();
    let rest =
        text.trim_start_matches(|c: char| c.is_ascii_digit() || "*†‡§¹²³⁴⁵⁶⁷⁸⁹⁰".contains(c));
    let mark = text.chars().count() - rest.chars().count();
    (1..=3).contains(&mark) && rest.trim_start().chars().count() >= 40
}

/// "12", "- 12 -", "Page 3 of 10", "iv".
fn is_page_number(row: &[Span]) -> bool {
    let text: String = row
        .iter()
        .map(Span::text)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let stripped = text
        .replace("page", "")
        .replace("of", "")
        .replace(['/', '-', '–', '|', '.'], " ");
    let words: Vec<&str> = stripped.split_whitespace().collect();
    !words.is_empty()
        && words.len() <= 2
        && words.iter().all(|w| {
            w.chars().all(|c| c.is_ascii_digit())
                || (w.len() <= 6 && w.chars().all(|c| "ivxlc".contains(c)))
        })
}

fn plain_text(content: &[Inline]) -> String {
    content
        .iter()
        .map(|i| match i {
            Inline::Text { text } => text.clone(),
            Inline::Strong { content }
            | Inline::Emphasis { content }
            | Inline::Link { content, .. } => plain_text(content),
            Inline::Code { code } => code.clone(),
            _ => " ".into(),
        })
        .collect()
}

/// Joins a paragraph that runs on from the previous page.
fn join_across_pages(blocks: &mut [Block], next: &Block) -> bool {
    let (Some(last), BlockKind::Paragraph { content: more }) = (blocks.last_mut(), &next.kind)
    else {
        return false;
    };
    let same_page = last.origin == next.origin;
    let BlockKind::Paragraph { content } = &mut last.kind else {
        return false;
    };
    let before = plain_text(content);
    let after = plain_text(more);
    let open = !before
        .trim_end()
        .ends_with(['.', '!', '?', ':', ';', '"', '”', ')']);
    let lower = after.chars().next().is_some_and(char::is_lowercase);
    if same_page || !open || !lower || last.flags != next.flags {
        return false;
    }
    content.push(Inline::Text { text: " ".into() });
    content.extend(more.iter().cloned());
    true
}

/// Titles that word processors fill in by themselves are not useful.
fn useful_title(title: &str) -> bool {
    let t = title.to_lowercase();
    !(t.is_empty()
        || t == "untitled"
        || t.starts_with("microsoft word - ")
        || t.ends_with(".doc")
        || t.ends_with(".docx")
        || t.ends_with(".pdf"))
}

fn first_heading(blocks: &[Block]) -> Option<String> {
    blocks.iter().take(30).find_map(|b| match &b.kind {
        BlockKind::Heading { level: 1, content } => Some(plain_text(content)),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::build::*;

    fn md(pages: Vec<Page>) -> String {
        document(Info::default(), pages, &Options::default()).to_markdown()
    }

    #[test]
    fn headings_by_size_and_bold() {
        let doc = md(vec![page(
            1,
            vec![
                plain(72.0, 80.0, 20.0, "Annual Report"),
                plain(72.0, 120.0, 14.0, "Introduction"),
                plain(
                    72.0,
                    145.0,
                    10.0,
                    "This year went well for everyone involved.",
                ),
                bold(72.0, 170.0, 10.0, "Background"),
                plain(72.0, 190.0, 10.0, "Some history first."),
                plain(72.0, 215.0, 14.0, "Results"),
            ],
        )]);
        assert_eq!(
            doc,
            "# Annual Report\n\n## Introduction\n\nThis year went well for everyone involved.\n\n\
             ### Background\n\nSome history first.\n\n## Results\n"
        );
    }

    fn mark(title: &str, depth: u8, page: u32) -> Mark {
        Mark {
            title: title.into(),
            depth,
            page,
        }
    }

    #[test]
    fn bookmarks_set_heading_levels() {
        // By size alone, "Methods" and "Results" (same size as the title)
        // would be level 1 with "Introduction".
        let pages = vec![
            page(
                1,
                vec![
                    plain(72.0, 80.0, 16.0, "A Study of Things"),
                    plain(72.0, 120.0, 16.0, "1 Introduction"),
                    plain(72.0, 145.0, 10.0, "Text of the introduction, long enough."),
                    plain(72.0, 170.0, 10.0, "Scope of work"),
                    plain(72.0, 190.0, 10.0, "What the study covers, in a few words."),
                ],
            ),
            page(
                2,
                vec![
                    plain(72.0, 80.0, 13.0, "2.1 Methods"),
                    plain(72.0, 105.0, 10.0, "How the study was done, in some detail."),
                    plain(72.0, 130.0, 13.0, "Limits"),
                    plain(72.0, 155.0, 10.0, "What the study could not do, honestly."),
                ],
            ),
        ];
        let info = Info {
            outline: vec![
                mark("Introduction", 0, 1),
                mark("Scope of Work", 1, 1),
                mark("Methods", 1, 2),
                mark("Not in the text", 0, 2),
            ],
            ..Info::default()
        };
        let md = document(info, pages, &Options::default()).to_markdown();
        assert_eq!(
            md,
            "# A Study of Things\n\n# 1 Introduction\n\nText of the introduction, long enough.\n\n\
             ## Scope of work\n\nWhat the study covers, in a few words.\n\n## 2.1 Methods\n\n\
             How the study was done, in some detail.\n\n## Limits\n\n\
             What the study could not do, honestly.\n"
        );
    }

    #[test]
    fn a_title_above_the_bookmarks_stays_on_top() {
        let pages = vec![page(
            1,
            vec![
                plain(72.0, 80.0, 20.0, "Water Survey"),
                plain(72.0, 120.0, 14.0, "Introduction"),
                plain(72.0, 145.0, 10.0, "Text of the introduction, long enough."),
                plain(72.0, 170.0, 12.0, "Method"),
                plain(72.0, 190.0, 10.0, "How it was done, in a few words here."),
            ],
        )];
        let info = Info {
            outline: vec![mark("Introduction", 0, 1), mark("Method", 1, 1)],
            ..Info::default()
        };
        let md = document(info, pages, &Options::default()).to_markdown();
        assert!(
            md.starts_with("# Water Survey\n\n## Introduction\n"),
            "{md}"
        );
        assert!(md.contains("\n### Method\n"), "{md}");
    }

    #[test]
    fn page_numbers_and_running_headers_are_dropped() {
        let pages = (1..=3)
            .map(|n| {
                page(
                    n,
                    vec![
                        plain(72.0, 30.0, 9.0, "Company Handbook 2026"),
                        plain(72.0, 300.0, 10.0, &format!("Body text of page {n}.")),
                        plain(300.0, 760.0, 9.0, &format!("Page {n} of 3")),
                    ],
                )
            })
            .collect();
        assert_eq!(
            md(pages),
            "Body text of page 1.\n\nBody text of page 2.\n\nBody text of page 3.\n"
        );
    }

    #[test]
    fn paragraph_continues_on_next_page_and_hyphens_mend() {
        let doc = md(vec![
            page(
                1,
                vec![
                    plain(72.0, 100.0, 10.0, "The study looked at a long-"),
                    plain(72.0, 112.0, 10.0, "standing question about water and the"),
                ],
            ),
            page(2, vec![plain(72.0, 100.0, 10.0, "health of rivers.")]),
        ]);
        assert_eq!(
            doc,
            "The study looked at a longstanding question about water and the health of rivers.\n"
        );
    }

    #[test]
    fn small_edge_lines_go_but_footnotes_stay() {
        let mut lines = vec![plain(72.0, 30.0, 8.0, "Journal of Rivers, Volume 7, 2022")];
        for i in 0..20 {
            lines.push(plain(
                72.0,
                100.0 + i as f32 * 14.0,
                10.0,
                &format!("Body line {i} of the article goes on."),
            ));
        }
        lines.push(plain(
            72.0,
            735.0,
            8.0,
            "1 Samples were taken at dawn, before the sun warmed the water.",
        ));
        lines.push(plain(72.0, 760.0, 8.0, "Licensed under CC BY 4.0"));
        let doc = md(vec![page(1, lines)]);
        assert!(!doc.contains("Journal of Rivers"), "{doc}");
        assert!(!doc.contains("Licensed"), "{doc}");
        assert!(doc.contains("1 Samples were taken at dawn"), "{doc}");
        assert!(doc.contains("Body line 0"), "{doc}");
    }

    #[test]
    fn inline_styles() {
        let mut line = plain(72.0, 100.0, 10.0, "Use the ");
        line.extend(bold(112.0, 100.0, 10.0, "red"));
        line.extend(plain(127.0, 100.0, 10.0, " button."));
        assert_eq!(md(vec![page(1, vec![line])]), "Use the **red** button.\n");
    }

    #[test]
    fn nested_lists() {
        let doc = md(vec![page(
            1,
            vec![
                plain(72.0, 100.0, 10.0, "• Fruit"),
                plain(90.0, 112.0, 10.0, "– Apple"),
                plain(90.0, 124.0, 10.0, "– Pear"),
                plain(72.0, 136.0, 10.0, "• Bread"),
            ],
        )]);
        assert_eq!(doc, "- Fruit\n  - Apple\n  - Pear\n- Bread\n");
    }

    #[test]
    fn scanned_page_is_flagged() {
        let mut p = page(1, vec![]);
        p.image_cover = 0.95;
        let doc = document(Info::default(), vec![p], &Options::default());
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks[0].flags, vec![Flag::Scanned]);
        assert_eq!(doc.blocks[0].origin, Some(Origin::Page { page: 1 }));
        assert_eq!(doc.to_markdown(), "\n");
    }

    #[test]
    fn titles() {
        assert!(!useful_title("Microsoft Word - draft3.docx"));
        assert!(useful_title("Water Quality Report"));
        let info = Info {
            title: Some("untitled".into()),
            ..Info::default()
        };
        let doc = document(
            info,
            vec![page(
                1,
                vec![
                    plain(72.0, 80.0, 20.0, "Real Title"),
                    plain(
                        72.0,
                        120.0,
                        10.0,
                        "Body text that is longer than the title.",
                    ),
                ],
            )],
            &Options::default(),
        );
        assert_eq!(doc.meta.title.as_deref(), Some("Real Title"));
    }
}
