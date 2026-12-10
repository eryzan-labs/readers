//! Turning the chosen HTML element into eldoc blocks.

use eldoc::{Block, BlockKind, Cell, Inline, ListItem, Table};
use scraper::ElementRef;
use scraper::node::Node;
use url::Url;

use crate::clean::{has_descendant, is_boilerplate, is_junk_container};
use crate::text::collapse;

/// Tags that start a new block. Everything else is treated as inline text.
const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "section",
    "article",
    "main",
    "header",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "dl",
    "dt",
    "dd",
    "li",
    "table",
    "pre",
    "blockquote",
    "figure",
    "figcaption",
    "hr",
    "img",
    "address",
    "details",
    "summary",
    "center",
    "hgroup",
    "picture",
];

/// Share of link text above which a short paragraph is dropped.
const LINK_PARAGRAPH: f32 = 0.6;

pub(crate) struct Converter<'a> {
    pub(crate) base: Option<&'a Url>,
}

impl Converter<'_> {
    /// Converts `el` itself into blocks.
    pub(crate) fn element(&self, el: ElementRef) -> Vec<Block> {
        let mut out = Vec::new();
        self.block(el, &mut out);
        out
    }

    /// Converts the children of `el` into blocks.
    pub(crate) fn blocks(&self, el: ElementRef) -> Vec<Block> {
        let mut out = Vec::new();
        self.walk(el, &mut out);
        out
    }

    fn walk(&self, el: ElementRef, out: &mut Vec<Block>) {
        let mut inline = Vec::new();
        for child in el.children() {
            match child.value() {
                Node::Text(text) => inline.push(Inline::text(&**text)),
                Node::Element(_) => {
                    let Some(c) = ElementRef::wrap(child) else {
                        continue;
                    };
                    if is_boilerplate(c) || is_junk_container(c) {
                        continue;
                    }
                    if is_block(c) || has_descendant(c, BLOCK_TAGS) {
                        flush(&mut inline, out);
                        self.block(c, out);
                    } else if c.value().name() == "br" && ends_with_break(&inline) {
                        // Two line breaks in a row separate paragraphs on older pages.
                        flush(&mut inline, out);
                    } else {
                        self.inline(c, &mut inline);
                    }
                }
                _ => {}
            }
        }
        flush(&mut inline, out);
    }

    fn block(&self, el: ElementRef, out: &mut Vec<Block>) {
        let name = el.value().name();
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let content = normalize(self.inlines(el));
                if !content.is_empty() {
                    let level = name.as_bytes()[1] - b'0';
                    out.push(Block::new(BlockKind::Heading { level, content }));
                }
            }
            "ul" | "ol" => {
                let items: Vec<ListItem> = el
                    .children()
                    .filter_map(ElementRef::wrap)
                    .filter(|li| li.value().name() == "li" && !is_boilerplate(*li))
                    .map(|li| ListItem {
                        blocks: self.blocks(li),
                    })
                    .filter(|item| !item.blocks.is_empty())
                    .collect();
                if !items.is_empty() {
                    out.push(Block::new(BlockKind::List {
                        ordered: name == "ol",
                        items,
                    }));
                }
            }
            "dt" => {
                let content = normalize(self.inlines(el));
                if !content.is_empty() {
                    out.push(Block::new(BlockKind::Paragraph {
                        content: vec![Inline::Strong { content }],
                    }));
                }
            }
            "table" => self.table(el, out),
            "pre" => {
                let text: String = el.text().collect();
                let text = text.trim_matches('\n').to_owned();
                if !text.trim().is_empty() {
                    out.push(Block::code(code_language(el).as_deref(), text));
                }
            }
            "blockquote" => {
                let blocks = self.blocks(el);
                if !blocks.is_empty() {
                    out.push(Block::new(BlockKind::Quote { blocks }));
                }
            }
            "img" => {
                if let Some(block) = self.image(el, None) {
                    out.push(block);
                }
            }
            "figure" => self.figure(el, out),
            // A short paragraph that is mostly a link ("Read more: ...",
            // "See also: ...") points elsewhere and is not part of the text.
            "p" if crate::score::link_density(el) > LINK_PARAGRAPH
                && crate::text::collapsed_len(el) < 300 => {}
            "hr" => {}
            _ => self.walk(el, out),
        }
    }

    fn table(&self, el: ElementRef, out: &mut Vec<Block>) {
        let rows: Vec<ElementRef> = el
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|r| {
                r.value().name() == "tr" && closest_table(*r).map(|t| t.id()) == Some(el.id())
            })
            .collect();
        let cols = rows.iter().map(|r| cells(*r).count()).max().unwrap_or(0);

        // Tables used for page layout: one column, or tables inside tables.
        if cols <= 1 || has_descendant(el, &["table"]) {
            for row in rows {
                for cell in cells(row) {
                    self.walk(cell, out);
                }
            }
            return;
        }

        let mut header_rows = 0;
        let mut counting_header = true;
        let mut table = Vec::new();
        for row in rows {
            let row_cells: Vec<ElementRef> = cells(row).collect();
            let in_thead = row
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|p| p.value().name() == "thead");
            let all_th = row_cells.iter().all(|c| c.value().name() == "th");
            if counting_header && (in_thead || all_th) {
                header_rows += 1;
            } else {
                counting_header = false;
            }
            table.push(
                row_cells
                    .into_iter()
                    .map(|c| Cell {
                        content: normalize(self.inlines(c)),
                        col_span: span(c, "colspan"),
                        row_span: span(c, "rowspan"),
                    })
                    .collect(),
            );
        }
        if table
            .iter()
            .any(|r: &Vec<Cell>| r.iter().any(|c| !c.content.is_empty()))
        {
            out.push(Block::new(BlockKind::Table(Table {
                header_rows,
                rows: table,
            })));
        }
    }

    /// A figure with an image becomes one image block carrying its caption.
    /// Other figures (code listings, quotes, tables) are converted normally.
    fn figure(&self, el: ElementRef, out: &mut Vec<Block>) {
        let img = el
            .descendants()
            .filter_map(ElementRef::wrap)
            .find(|d| d.value().name() == "img");
        let Some(img) = img else {
            self.walk(el, out);
            return;
        };
        let caption = el
            .descendants()
            .filter_map(ElementRef::wrap)
            .find(|d| d.value().name() == "figcaption")
            .map(|c| collapse(&c.text().collect::<String>()))
            .filter(|c| !c.is_empty());
        if let Some(block) = self.image(img, caption) {
            out.push(block);
        }
    }

    fn image(&self, el: ElementRef, caption: Option<String>) -> Option<Block> {
        let e = el.value();
        let src = e
            .attr("src")
            .or_else(|| e.attr("data-src"))
            .filter(|s| !s.is_empty() && !s.starts_with("data:"))?;
        // Tracking pixels and spacers.
        if e.attr("width") == Some("1") || e.attr("height") == Some("1") {
            return None;
        }
        Some(Block::new(BlockKind::Image {
            alt: collapse(e.attr("alt").unwrap_or("")),
            src: Some(self.resolve(src)),
            caption,
        }))
    }

    /// Inline content of `el`, not yet normalized.
    fn inlines(&self, el: ElementRef) -> Vec<Inline> {
        let mut out = Vec::new();
        for child in el.children() {
            match child.value() {
                Node::Text(text) => out.push(Inline::text(&**text)),
                Node::Element(_) => {
                    if let Some(c) = ElementRef::wrap(child)
                        && !is_boilerplate(c)
                    {
                        self.inline(c, &mut out);
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn inline(&self, el: ElementRef, out: &mut Vec<Inline>) {
        match el.value().name() {
            "br" => out.push(Inline::LineBreak),
            "strong" | "b" => out.push(Inline::Strong {
                content: self.inlines(el),
            }),
            "em" | "i" => out.push(Inline::Emphasis {
                content: self.inlines(el),
            }),
            "code" | "kbd" | "samp" | "tt" => {
                let code: String = el.text().collect();
                out.push(Inline::Code { code });
            }
            "a" => {
                let href = el.value().attr("href").map(str::trim).unwrap_or("");
                let content = self.inlines(el);
                if href.is_empty()
                    || href.starts_with('#')
                    || href.to_ascii_lowercase().starts_with("javascript:")
                {
                    out.extend(content);
                } else {
                    out.push(Inline::Link {
                        content,
                        url: self.resolve(href),
                    });
                }
            }
            "img" | "wbr" => {}
            _ => out.extend(self.inlines(el)),
        }
    }

    fn resolve(&self, href: &str) -> String {
        match self.base {
            Some(base) => base
                .join(href)
                .map(String::from)
                .unwrap_or_else(|_| href.to_owned()),
            None => href.to_owned(),
        }
    }
}

fn is_block(el: ElementRef) -> bool {
    BLOCK_TAGS.contains(&el.value().name())
}

fn cells<'a>(row: ElementRef<'a>) -> impl Iterator<Item = ElementRef<'a>> {
    row.children()
        .filter_map(ElementRef::wrap)
        .filter(|c| matches!(c.value().name(), "td" | "th"))
}

fn closest_table(el: ElementRef<'_>) -> Option<ElementRef<'_>> {
    el.ancestors()
        .filter_map(ElementRef::wrap)
        .find(|a| a.value().name() == "table")
}

fn span(el: ElementRef, attr: &str) -> u32 {
    el.value()
        .attr(attr)
        .and_then(|v| v.trim().parse().ok())
        .filter(|n| (1..=1000).contains(n))
        .unwrap_or(1)
}

/// Language of a code block from `class="language-rust"` or `lang-rust`.
fn code_language(pre: ElementRef) -> Option<String> {
    let code = pre
        .children()
        .filter_map(ElementRef::wrap)
        .find(|c| c.value().name() == "code");
    [Some(pre), code]
        .into_iter()
        .flatten()
        .flat_map(|e| e.value().classes())
        .find_map(|class| {
            class
                .strip_prefix("language-")
                .or_else(|| class.strip_prefix("lang-"))
                .map(str::to_owned)
        })
}

/// True when the buffer ends with a line break, ignoring whitespace after it.
fn ends_with_break(inline: &[Inline]) -> bool {
    inline
        .iter()
        .rev()
        .find(|i| !matches!(i, Inline::Text { text } if text.trim().is_empty()))
        .is_some_and(|i| matches!(i, Inline::LineBreak))
}

/// Turns buffered inline content into a paragraph.
fn flush(inline: &mut Vec<Inline>, out: &mut Vec<Block>) {
    let content = normalize(std::mem::take(inline));
    if !content.is_empty() {
        out.push(Block::new(BlockKind::Paragraph { content }));
    }
}

/// Collapses whitespace the way a browser does, merges neighbouring text and
/// drops empty formatting.
pub(crate) fn normalize(items: Vec<Inline>) -> Vec<Inline> {
    let mut space = true;
    let mut out = norm(items, &mut space);
    trim_end(&mut out);
    out
}

fn norm(items: Vec<Inline>, space: &mut bool) -> Vec<Inline> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Inline::Text { text } => {
                let s = collapse_with(&text, space);
                push_text(&mut out, s);
            }
            Inline::LineBreak => {
                trim_end(&mut out);
                if !out.is_empty() {
                    out.push(Inline::LineBreak);
                }
                *space = true;
            }
            Inline::Strong { content } => wrap(&mut out, norm(content, space), |c| {
                Inline::Strong { content: c }
            }),
            Inline::Emphasis { content } => wrap(&mut out, norm(content, space), |c| {
                Inline::Emphasis { content: c }
            }),
            Inline::Link { content, url } => wrap(&mut out, norm(content, space), |c| {
                Inline::Link { content: c, url }
            }),
            Inline::Code { code } => {
                let code = collapse(&code);
                if !code.is_empty() {
                    out.push(Inline::Code { code });
                    *space = false;
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Keeps formatting that holds visible text; otherwise keeps only its spacing.
/// Spaces at the edges move outside the formatting, so `<b> big </b>` becomes
/// ` **big** ` rather than `** big **`, which Markdown would not render.
fn wrap(out: &mut Vec<Inline>, mut content: Vec<Inline>, make: impl FnOnce(Vec<Inline>) -> Inline) {
    if !has_text(&content) {
        if !content.is_empty() {
            push_text(out, " ".to_owned());
        }
        return;
    }
    if strip_edge_space(&mut content, true) {
        push_text(out, " ".to_owned());
    }
    let trailing = strip_edge_space(&mut content, false);
    out.push(make(content));
    if trailing {
        push_text(out, " ".to_owned());
    }
}

/// Removes one space from the start (or end) of the first (or last) text item.
fn strip_edge_space(content: &mut Vec<Inline>, start: bool) -> bool {
    let index = if start {
        0
    } else {
        content.len().saturating_sub(1)
    };
    let Some(Inline::Text { text }) = content.get_mut(index) else {
        return false;
    };
    let stripped = if start {
        text.strip_prefix(' ').map(str::to_owned)
    } else {
        text.strip_suffix(' ').map(str::to_owned)
    };
    let Some(rest) = stripped else { return false };
    if rest.is_empty() {
        content.remove(index);
    } else {
        *text = rest;
    }
    true
}

fn collapse_with(text: &str, space: &mut bool) -> String {
    let mut s = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !*space {
                s.push(' ');
                *space = true;
            }
        } else {
            s.push(ch);
            *space = false;
        }
    }
    s
}

fn push_text(out: &mut Vec<Inline>, s: String) {
    if s.is_empty() {
        return;
    }
    if let Some(Inline::Text { text }) = out.last_mut() {
        text.push_str(&s);
    } else {
        out.push(Inline::Text { text: s });
    }
}

fn has_text(items: &[Inline]) -> bool {
    items.iter().any(|i| match i {
        Inline::Text { text } => !text.trim().is_empty(),
        Inline::Strong { content }
        | Inline::Emphasis { content }
        | Inline::Link { content, .. } => has_text(content),
        Inline::LineBreak => false,
        _ => true,
    })
}

fn trim_end(items: &mut Vec<Inline>) {
    while let Some(last) = items.last_mut() {
        match last {
            Inline::Text { text } => {
                let trimmed = text.trim_end().len();
                text.truncate(trimmed);
                if text.is_empty() {
                    items.pop();
                    continue;
                }
            }
            Inline::LineBreak => {
                items.pop();
                continue;
            }
            Inline::Strong { content }
            | Inline::Emphasis { content }
            | Inline::Link { content, .. } => {
                trim_end(content);
                if content.is_empty() {
                    items.pop();
                    continue;
                }
            }
            _ => {}
        }
        break;
    }
}
