//! # eloffice
//!
//! Reads Word (`.docx`), Excel (`.xlsx`) and PowerPoint (`.pptx`) files into
//! an [`eldoc::Document`]: headings, paragraphs, lists, tables, links and
//! images, with the slide or sheet each block came from.
//!
//! ```no_run
//! let doc = eloffice::read_file("report.docx")?;
//! println!("{}", doc.to_markdown());
//! # Ok::<(), eloffice::Error>(())
//! ```
//!
//! Only the modern formats are read. Old binary files (`.doc`, `.xls`,
//! `.ppt`) and password-protected files return
//! [`Error::LegacyOrEncrypted`]; convert them with LibreOffice first.

use std::fmt;
use std::path::Path;

use eldoc::Document;

mod docx;
mod inline;
mod lists;
mod package;
mod pptx;
mod xlsx;
mod xml;

use package::Package;

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The kind of Office file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// A Word document (`.docx`, `.docm`, `.dotx`).
    Word,
    /// An Excel workbook (`.xlsx`, `.xlsm`, `.xltx`).
    Excel,
    /// A PowerPoint presentation (`.pptx`, `.pptm`, `.potx`, `.ppsx`).
    PowerPoint,
}

/// Choices for reading. Start from [`Options::default`] and change fields:
///
/// ```
/// let mut options = eloffice::Options::default();
/// options.formulas = true;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    /// Excel: show a formula (`=SUM(A1:A3)`) instead of its saved value.
    /// Default `false`.
    pub formulas: bool,
    /// Excel: the most rows in one table block. Longer sheets are split into
    /// several tables, each repeating the header row. Default 500.
    pub max_rows: usize,
    /// PowerPoint: include speaker notes. Default `true`.
    pub notes: bool,
    /// Excel and PowerPoint: include hidden sheets and slides. Default `false`.
    pub hidden: bool,
    /// Word: include comments, marked `[c1]` in the text and listed at the
    /// end with their authors. Default `false`.
    pub comments: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            formulas: false,
            max_rows: 500,
            notes: true,
            hidden: false,
            comments: false,
        }
    }
}

/// Why a file could not be read.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The file could not be opened or read.
    Io(std::io::Error),
    /// The file is not a Word, Excel or PowerPoint file.
    NotOffice,
    /// An old binary file (`.doc`, `.xls`, `.ppt`) or a password-protected
    /// file. Both use a format this crate does not read.
    LegacyOrEncrypted,
    /// A part the file needs is missing.
    MissingPart(String),
    /// A part of the file could not be read.
    Part {
        /// The part's path inside the file, such as `word/document.xml`.
        part: String,
        /// What went wrong.
        message: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "cannot read file: {e}"),
            Error::NotOffice => f.write_str("not a Word, Excel or PowerPoint file"),
            Error::LegacyOrEncrypted => f.write_str(
                "old binary Office file (.doc, .xls, .ppt) or password-protected file; \
                 save it as .docx, .xlsx or .pptx first",
            ),
            Error::MissingPart(part) => write!(f, "the file has no {part}"),
            Error::Part { part, message } => write!(f, "cannot read {part}: {message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// Reads an Office file from memory with default options.
pub fn read(bytes: &[u8]) -> Result<Document, Error> {
    read_with(bytes, &Options::default())
}

/// Reads an Office file from memory.
pub fn read_with(bytes: &[u8], options: &Options) -> Result<Document, Error> {
    let mut pkg = Package::open(bytes)?;
    let (main, content_type) = pkg.main_part()?;
    let media_type = media_type(&content_type);
    match kind_of(&content_type).ok_or(Error::NotOffice)? {
        Kind::Word => docx::read(&mut pkg, &main, media_type, options),
        Kind::Excel => xlsx::read(&mut pkg, &main, media_type, options),
        Kind::PowerPoint => pptx::read(&mut pkg, &main, media_type, options),
    }
}

/// Reads an Office file from disk with default options. The file name is
/// kept as the document's source.
pub fn read_file(path: impl AsRef<Path>) -> Result<Document, Error> {
    read_file_with(path, &Options::default())
}

/// Reads an Office file from disk. The file name is kept as the document's
/// source.
pub fn read_file_with(path: impl AsRef<Path>, options: &Options) -> Result<Document, Error> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let mut doc = read_with(&bytes, options)?;
    doc.meta.source = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    Ok(doc)
}

/// Tells which kind of Office file the bytes hold, without reading it all.
pub fn detect(bytes: &[u8]) -> Result<Kind, Error> {
    let mut pkg = Package::open(bytes)?;
    let (_, content_type) = pkg.main_part()?;
    kind_of(&content_type).ok_or(Error::NotOffice)
}

fn kind_of(content_type: &str) -> Option<Kind> {
    let t = content_type.to_ascii_lowercase();
    if t.contains("wordprocessingml") || t.contains("ms-word") {
        Some(Kind::Word)
    } else if t.contains("spreadsheetml") || t.contains("ms-excel") {
        Some(Kind::Excel)
    } else if t.contains("presentationml") || t.contains("ms-powerpoint") {
        Some(Kind::PowerPoint)
    } else {
        None
    }
}

/// The standard media type for each kind, whatever variant (macro-enabled,
/// template, slide show) the file is.
fn media_type(content_type: &str) -> &'static str {
    match kind_of(content_type) {
        Some(Kind::Excel) => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some(Kind::PowerPoint) => {
            "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        }
        _ => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    }
}
