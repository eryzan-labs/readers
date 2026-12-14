//! The document model: what a document is made of.

#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

/// A whole document: facts about it, plus its content blocks in reading order.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Document {
    /// Facts about the document (title, author, source and so on).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Metadata::is_empty")
    )]
    pub meta: Metadata,
    /// The content, top to bottom.
    #[cfg_attr(feature = "serde", serde(default))]
    pub blocks: Vec<Block>,
}

/// Facts about a document. Every field is optional because readers
/// cannot always find them.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Metadata {
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub title: Option<String>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub author: Option<String>,
    /// Date as written in the source, ideally ISO 8601 (`2026-03-02`).
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub date: Option<String>,
    /// Where the document came from: a URL or a file path.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub source: Option<String>,
    /// Language code such as `en` or `ur`.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub language: Option<String>,
    /// File type, such as `text/html` or `application/pdf`.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub media_type: Option<String>,
}

/// One piece of content, with where it came from and any warnings.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Block {
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub kind: BlockKind,
    /// Where in the original file this block was found.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub origin: Option<Origin>,
    /// Warnings from the reader, such as "this page is a scan".
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub flags: Vec<Flag>,
}

/// The kinds of content a document can hold.
///
/// Marked `non_exhaustive` so new kinds can be added in a minor release.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum BlockKind {
    /// A heading. `level` 1 is the biggest, 6 the smallest.
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Paragraph {
        content: Vec<Inline>,
    },
    /// A list. Each item can hold several blocks, including nested lists.
    List {
        ordered: bool,
        items: Vec<ListItem>,
    },
    Table(Table),
    Code {
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        language: Option<String>,
        text: String,
    },
    /// A quotation, which can hold any other blocks.
    Quote {
        blocks: Vec<Block>,
    },
    /// An image. `alt` describes it; `caption` is the visible caption, if any.
    Image {
        alt: String,
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        src: Option<String>,
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        caption: Option<String>,
    },
    /// The end of a page, slide or sheet in the original.
    PageBreak,
}

/// One item of a list.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct ListItem {
    pub blocks: Vec<Block>,
}

/// A table. The first `header_rows` rows are headings.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Table {
    #[cfg_attr(feature = "serde", serde(default))]
    pub header_rows: usize,
    pub rows: Vec<Vec<Cell>>,
}

/// One table cell. Spans are 1 for a normal cell.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Cell {
    pub content: Vec<Inline>,
    #[cfg_attr(
        feature = "serde",
        serde(default = "one", skip_serializing_if = "is_one")
    )]
    pub col_span: u32,
    #[cfg_attr(
        feature = "serde",
        serde(default = "one", skip_serializing_if = "is_one")
    )]
    pub row_span: u32,
}

/// Text inside a block.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Inline {
    Text { text: String },
    Strong { content: Vec<Inline> },
    Emphasis { content: Vec<Inline> },
    Code { code: String },
    Link { content: Vec<Inline>, url: String },
    LineBreak,
}

/// Where a block came from in the original file.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Origin {
    /// Page number in a PDF, starting at 1.
    Page { page: u32 },
    /// Slide number in a presentation, starting at 1.
    Slide { slide: u32 },
    /// A sheet and cell range in a spreadsheet, such as `Sales` and `A1:D20`.
    Cells { sheet: String, range: String },
    /// A path to the element in a web page, such as `main > article > p:nth-of-type(3)`.
    Html { path: String },
    /// Line number in a text file, starting at 1.
    Line { line: u32 },
}

/// A warning about a block the reader could not handle with confidence.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type", rename_all = "snake_case"))]
#[non_exhaustive]
pub enum Flag {
    /// The page is an image with no text layer.
    Scanned,
    /// The layout was too complex to be sure of the reading order.
    ComplexLayout,
    /// The table structure may be wrong.
    BrokenTable,
    /// Anything else, described in words.
    Other { message: String },
}

#[cfg(feature = "serde")]
fn one() -> u32 {
    1
}

#[cfg(feature = "serde")]
fn is_one(n: &u32) -> bool {
    *n == 1
}

impl Document {
    /// An empty document.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a block and returns the document, for easy chaining.
    pub fn with(mut self, block: Block) -> Self {
        self.blocks.push(block);
        self
    }

    /// Sets the title and returns the document.
    pub fn titled(mut self, title: impl Into<String>) -> Self {
        self.meta.title = Some(title.into());
        self
    }
}

impl Metadata {
    /// True when no field is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Block {
    /// A block with no origin and no flags.
    pub fn new(kind: BlockKind) -> Self {
        Self {
            kind,
            origin: None,
            flags: Vec::new(),
        }
    }

    /// A heading made of plain text.
    pub fn heading(level: u8, text: impl Into<String>) -> Self {
        Self::new(BlockKind::Heading {
            level,
            content: vec![Inline::text(text)],
        })
    }

    /// A paragraph made of plain text.
    pub fn paragraph(text: impl Into<String>) -> Self {
        Self::new(BlockKind::Paragraph {
            content: vec![Inline::text(text)],
        })
    }

    /// A list where each item is one plain-text paragraph.
    pub fn list<S: Into<String>>(ordered: bool, items: impl IntoIterator<Item = S>) -> Self {
        Self::new(BlockKind::List {
            ordered,
            items: items
                .into_iter()
                .map(|s| ListItem {
                    blocks: vec![Block::paragraph(s)],
                })
                .collect(),
        })
    }

    /// A code block.
    pub fn code(language: Option<&str>, text: impl Into<String>) -> Self {
        Self::new(BlockKind::Code {
            language: language.map(str::to_owned),
            text: text.into(),
        })
    }

    /// Records where this block came from.
    pub fn at(mut self, origin: Origin) -> Self {
        self.origin = Some(origin);
        self
    }

    /// Adds a warning flag.
    pub fn flagged(mut self, flag: Flag) -> Self {
        self.flags.push(flag);
        self
    }
}

impl Table {
    /// A table from plain-text rows. The first row is the header.
    pub fn from_rows<R, S>(rows: impl IntoIterator<Item = R>) -> Self
    where
        R: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            header_rows: 1,
            rows: rows
                .into_iter()
                .map(|r| r.into_iter().map(Cell::text).collect())
                .collect(),
        }
    }

    /// True when some cell spans more than one row or column.
    pub fn has_merged_cells(&self) -> bool {
        self.rows
            .iter()
            .flatten()
            .any(|c| c.col_span > 1 || c.row_span > 1)
    }

    /// The table as a full grid, with the same number of positions in every
    /// row. A merged cell sits at its top-left position; the positions it
    /// covers, and positions no cell fills, are `None`.
    pub fn grid(&self) -> Vec<Vec<Option<&Cell>>> {
        let rows = self.rows.len();
        let mut out: Vec<Vec<Option<&Cell>>> = vec![Vec::new(); rows];
        let mut taken: Vec<Vec<bool>> = vec![Vec::new(); rows];
        for (r, row) in self.rows.iter().enumerate() {
            let mut c = 0;
            for cell in row {
                while taken[r].get(c).copied().unwrap_or(false) {
                    c += 1;
                }
                let (down, across) = (cell.row_span.max(1) as usize, cell.col_span.max(1) as usize);
                for rr in r..(r + down).min(rows) {
                    if taken[rr].len() < c + across {
                        taken[rr].resize(c + across, false);
                        out[rr].resize(c + across, None);
                    }
                    taken[rr][c..c + across].fill(true);
                }
                out[r][c] = Some(cell);
                c += across;
            }
        }
        let width = out.iter().map(Vec::len).max().unwrap_or(0);
        for row in &mut out {
            row.resize(width, None);
        }
        out
    }
}

impl Cell {
    /// A normal cell holding plain text.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            content: vec![Inline::text(text)],
            col_span: 1,
            row_span: 1,
        }
    }
}

impl Inline {
    /// Plain text.
    pub fn text(text: impl Into<String>) -> Self {
        Inline::Text { text: text.into() }
    }
}
