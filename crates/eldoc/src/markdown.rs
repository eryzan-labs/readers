//! Turn a [`Document`] into Markdown (GitHub-flavoured, with tables).

use crate::model::{Block, BlockKind, Document, Inline, ListItem, Table};

impl Document {
    /// The document's content as Markdown. Metadata is not included.
    pub fn to_markdown(&self) -> String {
        let mut out = blocks_md(&self.blocks, "\n\n");
        out.push('\n');
        out
    }
}

fn blocks_md(blocks: &[Block], sep: &str) -> String {
    blocks
        .iter()
        .map(block_md)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

/// One block as Markdown. Used by chunking.
pub(crate) fn block_md(block: &Block) -> String {
    match &block.kind {
        BlockKind::Heading { level, content } => {
            let level = (*level).clamp(1, 6) as usize;
            format!(
                "{} {}",
                "#".repeat(level),
                inlines_md(content).replace('\n', " ")
            )
        }
        BlockKind::Paragraph { content } => escape_line_start(&inlines_md(content)),
        BlockKind::List { ordered, items } => list_md(*ordered, items),
        BlockKind::Table(table) => table_md(table),
        BlockKind::Code { language, text } => {
            let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
            let lang = language.as_deref().unwrap_or("");
            format!("{fence}{lang}\n{}\n{fence}", text.trim_end_matches('\n'))
        }
        BlockKind::Quote { blocks } => blocks_md(blocks, "\n\n")
            .lines()
            .map(|l| {
                if l.is_empty() {
                    ">".to_owned()
                } else {
                    format!("> {l}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        // An image with nothing to show (such as the placeholder for a
        // scanned page) is left out.
        BlockKind::Image {
            alt,
            src: None,
            caption: None,
        } if alt.trim().is_empty() => String::new(),
        BlockKind::Image { alt, src, caption } => {
            let image = format!("![{}]({})", escape_text(alt), src.as_deref().unwrap_or(""));
            match caption.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                Some(caption) => format!("{image}\n*{}*", escape_text(caption)),
                None => image,
            }
        }
        BlockKind::PageBreak => "---".to_owned(),
    }
}

fn list_md(ordered: bool, items: &[ListItem]) -> String {
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let marker = if ordered {
                format!("{}. ", i + 1)
            } else {
                "- ".to_owned()
            };
            let pad = " ".repeat(marker.len());
            let body = blocks_md(&item.blocks, "\n");
            let mut lines = body.lines();
            let mut out = format!("{marker}{}", lines.next().unwrap_or(""));
            for line in lines {
                out.push('\n');
                if !line.is_empty() {
                    out.push_str(&pad);
                    out.push_str(line);
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn table_md(table: &Table) -> String {
    let cols = table.rows.iter().map(Vec::len).max().unwrap_or(0);
    if cols == 0 {
        return String::new();
    }
    let cell_text = |row: &[crate::model::Cell], c: usize| -> String {
        row.get(c)
            .map(|cell| {
                inlines_md(&cell.content)
                    .replace('|', "\\|")
                    .replace('\n', "<br>")
            })
            .unwrap_or_default()
    };
    let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));

    let (header, body): (Vec<String>, &[Vec<crate::model::Cell>]) = if table.header_rows > 0 {
        let first = &table.rows[0];
        (
            (0..cols).map(|c| cell_text(first, c)).collect(),
            &table.rows[1..],
        )
    } else {
        (vec![String::new(); cols], &table.rows[..])
    };

    let mut out = vec![line(header), line(vec!["---".to_owned(); cols])];
    out.extend(
        body.iter()
            .map(|row| line((0..cols).map(|c| cell_text(row, c)).collect())),
    );
    out.join("\n")
}

fn inlines_md(inlines: &[Inline]) -> String {
    inlines.iter().map(inline_md).collect()
}

fn inline_md(inline: &Inline) -> String {
    match inline {
        Inline::Text { text } => escape_text(text),
        Inline::Strong { content } => format!("**{}**", inlines_md(content)),
        Inline::Emphasis { content } => format!("*{}*", inlines_md(content)),
        Inline::Code { code } => {
            let ticks = "`".repeat(longest_run(code, '`') + 1);
            let pad = if code.starts_with('`') || code.ends_with('`') {
                " "
            } else {
                ""
            };
            format!("{ticks}{pad}{code}{pad}{ticks}")
        }
        Inline::Link { content, url } => format!("[{}]({})", inlines_md(content), url),
        Inline::LineBreak => "\\\n".to_owned(),
    }
}

/// Escapes characters that Markdown would otherwise treat as formatting.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Stops a paragraph that starts with `#`, `-`, `+`, `=` or `1.` from turning
/// into a heading or a list.
fn escape_line_start(text: &str) -> String {
    if text.starts_with(['#', '-', '+', '=']) {
        return format!("\\{text}");
    }
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && text[digits..].starts_with(['.', ')']) {
        return format!("{}\\{}", &text[..digits], &text[digits..]);
    }
    text.to_owned()
}

fn longest_run(text: &str, ch: char) -> usize {
    let (mut best, mut cur) = (0, 0);
    for c in text.chars() {
        cur = if c == ch { cur + 1 } else { 0 };
        best = best.max(cur);
    }
    best
}
