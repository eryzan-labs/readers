//! # eldoc
//!
//! A shared document format for AI, search and data tools. Every Eryzan Labs
//! reader (web, Office, PDF) turns its input into an [`eldoc::Document`](Document),
//! so any tool can use any reader.
//!
//! ```
//! use eldoc::{Block, BlockKind, Document, Table};
//!
//! let doc = Document::new()
//!     .titled("Refund policy")
//!     .with(Block::heading(1, "Refund policy"))
//!     .with(Block::paragraph("Refunds above 50,000 need approval from finance."))
//!     .with(Block::list(false, ["Within 30 days", "Original receipt"]))
//!     .with(Block::new(BlockKind::Table(Table::from_rows([
//!         ["Amount", "Approver"],
//!         ["Up to 50,000", "Team lead"],
//!     ]))));
//!
//! assert!(doc.to_markdown().starts_with("# Refund policy\n\nRefunds above"));
//! assert!(doc.to_text().contains("- Within 30 days"));
//! assert_eq!(doc.chunks()[0].label, "Refund policy");
//! ```
//!
//! ## Features
//!
//! - `json` (default): [`Document::to_json`] and [`Document::from_json`].
//! - `serde`: `Serialize` and `Deserialize` for every type, for other formats.

mod chunk;
#[cfg(feature = "json")]
mod json;
mod markdown;
mod model;
mod text;

pub use chunk::{Chunk, ChunkOptions, LABEL_SEPARATOR};
#[cfg(feature = "json")]
pub use json::{FORMAT_VERSION, JsonError};
pub use model::{
    Block, BlockKind, Cell, Document, Flag, Inline, ListItem, Metadata, Origin, Table,
};

/// The version of this crate, handy for logs and output files.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
