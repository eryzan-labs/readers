//! Turn a [`Document`] into plain text, with no formatting marks.

use crate::model::{Block, BlockKind, Document, Inline};

impl Document {
    /// The document's content as plain text: blocks separated by blank lines,
    /// list items starting with `- `, table cells separated by tabs. Images,
    /// with their descriptions and captions, are left out.
    pub fn to_text(&self) -> String {
        let mut out = blocks_text(&self.blocks, "\n\n");
        out.push('\n');
        out
    }
}

fn blocks_text(blocks: &[Block], sep: &str) -> String {
    blocks
        .iter()
        .map(block_text)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(sep)
}

fn block_text(block: &Block) -> String {
    match &block.kind {
        BlockKind::Heading { content, .. } | BlockKind::Paragraph { content } => {
            inlines_text(content)
        }
        BlockKind::List { items, .. } => items
            .iter()
            .map(|item| {
                let body = blocks_text(&item.blocks, "\n");
                format!("- {}", body.replace('\n', "\n  "))
            })
            .collect::<Vec<_>>()
            .join("\n"),
        // One tab-separated line per row; positions under merged cells
        // stay empty so columns line up.
        BlockKind::Table(table) => table
            .grid()
            .iter()
            .map(|row| {
                row.iter()
                    .map(|c| {
                        c.map_or(String::new(), |c| {
                            inlines_text(&c.content).replace(['\t', '\n'], " ")
                        })
                    })
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n"),
        BlockKind::Code { text, .. } => text.trim_end_matches('\n').to_owned(),
        BlockKind::Quote { blocks } => blocks_text(blocks, "\n\n"),
        // Images are not text; their descriptions and captions are left out.
        BlockKind::Image { .. } => String::new(),
        BlockKind::PageBreak => String::new(),
    }
}

/// Inline content as plain text. Used by chunking for heading labels.
pub(crate) fn inlines_text(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(|i| match i {
            Inline::Text { text: t } | Inline::Code { code: t } => t.clone(),
            Inline::Strong { content: c }
            | Inline::Emphasis { content: c }
            | Inline::Link { content: c, .. } => inlines_text(c),
            Inline::LineBreak => "\n".to_owned(),
        })
        .collect()
}
