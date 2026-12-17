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
                inlines_md(content, false).replace('\n', " ")
            )
        }
        BlockKind::Paragraph { content } => escape_line_start(&inlines_md(content, false)),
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
            let image = format!(
                "![{}]({})",
                escape_text(alt, Brackets::All),
                src.as_deref().unwrap_or("")
            );
            match caption.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                Some(caption) => format!("{image}\n*{}*", escape_text(caption, Brackets::Last)),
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

/// A pipe table, or an HTML table when a merged cell holds text, since pipe
/// tables cannot show merged cells. Empty merged cells become empty cells.
fn table_md(table: &Table) -> String {
    let merged_text = table.rows.iter().flatten().any(|c| {
        (c.col_span > 1 || c.row_span > 1) && !inlines_md(&c.content, false).trim().is_empty()
    });
    if merged_text {
        return table_html(table);
    }
    let grid = table.grid();
    let cols = grid.first().map_or(0, Vec::len);
    if cols == 0 {
        return String::new();
    }
    let cell_text = |cell: &Option<&crate::model::Cell>| -> String {
        cell.map(|cell| {
            inlines_md(&cell.content, false)
                .replace('|', "\\|")
                .replace('\n', "<br>")
        })
        .unwrap_or_default()
    };
    let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));

    let (header, body) = if table.header_rows > 0 {
        (grid[0].iter().map(cell_text).collect(), &grid[1..])
    } else {
        (vec![String::new(); cols], &grid[..])
    };

    let mut out = vec![line(header), line(vec!["---".to_owned(); cols])];
    out.extend(
        body.iter()
            .map(|row| line(row.iter().map(cell_text).collect())),
    );
    out.join("\n")
}

fn table_html(table: &Table) -> String {
    let mut out = vec!["<table>".to_owned()];
    for (r, row) in table.rows.iter().enumerate() {
        let tag = if r < table.header_rows { "th" } else { "td" };
        let mut line = String::from("<tr>");
        for cell in row {
            line.push('<');
            line.push_str(tag);
            if cell.col_span > 1 {
                line.push_str(&format!(" colspan=\"{}\"", cell.col_span));
            }
            if cell.row_span > 1 {
                line.push_str(&format!(" rowspan=\"{}\"", cell.row_span));
            }
            line.push('>');
            line.push_str(&inlines_html(&cell.content));
            line.push_str(&format!("</{tag}>"));
        }
        line.push_str("</tr>");
        out.push(line);
    }
    out.push("</table>".to_owned());
    out.join("\n")
}

fn inlines_html(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text { text } => escape_html(text),
            Inline::Strong { content } => format!("<strong>{}</strong>", inlines_html(content)),
            Inline::Emphasis { content } => format!("<em>{}</em>", inlines_html(content)),
            Inline::Code { code } => format!("<code>{}</code>", escape_html(code)),
            Inline::Link { content, url } => {
                format!(
                    "<a href=\"{}\">{}</a>",
                    escape_html(url),
                    inlines_html(content)
                )
            }
            Inline::LineBreak => "<br>".to_owned(),
        })
        .collect::<String>()
        // A blank line would end the HTML block.
        .replace('\n', "<br>")
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Writes inlines as Markdown. Inside a link's text every bracket is escaped,
/// since an unpaired one would end the link early.
fn inlines_md(inlines: &[Inline], in_link: bool) -> String {
    let last = inlines.len().saturating_sub(1);
    inlines
        .iter()
        .enumerate()
        .map(|(i, inline)| {
            let brackets = if in_link {
                Brackets::All
            } else if i == last {
                Brackets::Last
            } else {
                Brackets::Inner
            };
            inline_md(inline, brackets)
        })
        .collect()
}

fn inline_md(inline: &Inline, brackets: Brackets) -> String {
    let in_link = brackets == Brackets::All;
    match inline {
        Inline::Text { text } => escape_text(text, brackets),
        Inline::Strong { content } => format!("**{}**", inlines_md(content, in_link)),
        Inline::Emphasis { content } => format!("*{}*", inlines_md(content, in_link)),
        Inline::Code { code } => {
            let ticks = "`".repeat(longest_run(code, '`') + 1);
            let pad = if code.starts_with('`') || code.ends_with('`') {
                " "
            } else {
                ""
            };
            format!("{ticks}{pad}{code}{pad}{ticks}")
        }
        Inline::Link { content, url } => format!("[{}]({})", inlines_md(content, true), url),
        Inline::LineBreak => "\\\n".to_owned(),
    }
}

/// Where a piece of text sits, which decides which brackets need escaping.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Brackets {
    /// Inside a link's text or an image's alt text: escape all of them.
    All,
    /// More text may follow, so a bracket at the end is escaped.
    Inner,
    /// Nothing follows that could make a link.
    Last,
}

/// Escapes characters that Markdown would otherwise treat as formatting.
fn escape_text(text: &str, brackets: Brackets) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &ch) in chars.iter().enumerate() {
        let before = i.checked_sub(1).map(|j| chars[j]);
        let after = chars.get(i + 1).copied();
        let needed = match ch {
            '\\' | '`' | '*' => true,
            // `[1]` alone stays text: brackets only make a link before `(`,
            // `[` or `:`, and a checkbox as `[ ]` or `[x]`.
            ']' => match after {
                _ if brackets == Brackets::All => true,
                Some(c) => matches!(c, '(' | '[' | ':'),
                None => brackets == Brackets::Inner,
            },
            '[' => match (after, chars.get(i + 2)) {
                _ if brackets == Brackets::All => true,
                (Some(c), Some(']')) => matches!(c, ' ' | 'x' | 'X'),
                (Some(_), Some(_)) => false,
                _ => brackets == Brackets::Inner,
            },
            // Only where it could start a tag or an autolink.
            '<' => after.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')),
            // Inside a word, as in snake_case, it cannot mark emphasis.
            '_' => {
                !(before.is_some_and(char::is_alphanumeric)
                    && after.is_some_and(char::is_alphanumeric))
            }
            _ => false,
        };
        if needed {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Stops a paragraph that starts with `#`, `-`, `+`, `=` or `1.` from turning
/// into a heading or a list.
fn escape_line_start(text: &str) -> String {
    if text.starts_with(['#', '-', '+', '=', '>']) {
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
