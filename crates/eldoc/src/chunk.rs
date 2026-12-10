//! Split a document into search-ready pieces, each labelled with its heading path.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

use crate::markdown::block_md;
use crate::model::{Block, BlockKind, Document, Origin};
use crate::text::inlines_text;

/// Separator used between parts of a chunk label.
pub const LABEL_SEPARATOR: &str = " › ";

/// Settings for [`Document::chunks_with`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ChunkOptions {
    /// Target maximum size of a chunk's text, in characters. A section longer
    /// than this is split between blocks. A single block longer than this
    /// becomes a chunk on its own and is not cut.
    pub max_chars: usize,
}

impl Default for ChunkOptions {
    fn default() -> Self {
        Self { max_chars: 2000 }
    }
}

impl ChunkOptions {
    /// Options with the given maximum chunk size.
    pub fn max_chars(max_chars: usize) -> Self {
        Self { max_chars }
    }
}

/// A piece of a document, ready to index for search.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Chunk {
    /// The headings above this chunk, outermost first.
    pub path: Vec<String>,
    /// Document title and heading path joined with ` › `, such as
    /// `Handbook › Refunds › Limits`.
    pub label: String,
    /// The chunk's content as Markdown, without its heading.
    pub text: String,
    /// Where the chunk's first located block came from, if known.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub origin: Option<Origin>,
}

impl Document {
    /// Splits the document into chunks with the default options.
    pub fn chunks(&self) -> Vec<Chunk> {
        self.chunks_with(&ChunkOptions::default())
    }

    /// Splits the document into chunks: a new chunk starts at every heading,
    /// and long sections are split between blocks.
    pub fn chunks_with(&self, options: &ChunkOptions) -> Vec<Chunk> {
        let mut builder = Builder {
            title: self.meta.title.as_deref(),
            max_chars: options.max_chars.max(1),
            path: Vec::new(),
            parts: Vec::new(),
            len: 0,
            out: Vec::new(),
        };
        for block in &self.blocks {
            builder.add(block);
        }
        builder.flush();
        builder.out
    }
}

struct Builder<'a> {
    title: Option<&'a str>,
    max_chars: usize,
    /// Current heading path as (level, text).
    path: Vec<(u8, String)>,
    /// Blocks collected for the current chunk, with their Markdown.
    parts: Vec<(&'a Block, String)>,
    /// Length in characters of the current chunk's text.
    len: usize,
    out: Vec<Chunk>,
}

impl<'a> Builder<'a> {
    fn add(&mut self, block: &'a Block) {
        match &block.kind {
            BlockKind::Heading { level, content } => {
                self.flush();
                let level = (*level).clamp(1, 6);
                while self.path.last().is_some_and(|(l, _)| *l >= level) {
                    self.path.pop();
                }
                let text = inlines_text(content)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                self.path.push((level, text));
            }
            BlockKind::PageBreak => {}
            _ => {
                let md = block_md(block);
                if md.is_empty() {
                    return;
                }
                let size = md.chars().count();
                let joined = if self.parts.is_empty() {
                    size
                } else {
                    self.len + 2 + size
                };
                if !self.parts.is_empty() && joined > self.max_chars {
                    self.flush();
                    self.len = size;
                } else {
                    self.len = joined;
                }
                self.parts.push((block, md));
            }
        }
    }

    fn flush(&mut self) {
        if self.parts.is_empty() {
            return;
        }
        let parts = std::mem::take(&mut self.parts);
        self.len = 0;

        let path: Vec<String> = self.path.iter().map(|(_, t)| t.clone()).collect();
        let mut label_parts: Vec<&str> = Vec::new();
        if let Some(title) = self
            .title
            .filter(|t| path.first().map(String::as_str) != Some(*t))
        {
            label_parts.push(title);
        }
        label_parts.extend(path.iter().map(String::as_str));

        self.out.push(Chunk {
            label: label_parts.join(LABEL_SEPARATOR),
            origin: parts.iter().find_map(|(b, _)| b.origin.clone()),
            text: parts
                .into_iter()
                .map(|(_, md)| md)
                .collect::<Vec<_>>()
                .join("\n\n"),
            path,
        });
    }
}
