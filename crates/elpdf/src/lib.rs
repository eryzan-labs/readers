//! Reads PDF files into an [`eldoc::Document`]: text in reading order, with
//! headings, paragraphs, lists and tables, and a page number on every block.
//!
//! PDFs do not store paragraphs or tables, only characters at positions.
//! elpdf rebuilds the structure from the layout, and flags what it cannot
//! read reliably instead of guessing: scanned pages, layouts with many
//! columns, and tables whose rows do not line up.
//!
//! elpdf uses [PDFium](https://pdfium.googlesource.com/pdfium/), the PDF
//! engine of Chromium, which is loaded at run time. Prebuilt libraries are
//! published at <https://github.com/bblanchon/pdfium-binaries>. elpdf looks
//! for the library in this order:
//!
//! 1. the path given to [`set_library`];
//! 2. the path in the `ELPDF_PDFIUM` environment variable (a file or folder);
//! 3. next to the running program, or in a `lib` folder beside it;
//! 4. the current folder, then the system's library path.
//!
//! ```no_run
//! let doc = elpdf::read_file("report.pdf")?;
//! println!("{}", doc.to_markdown());
//! # Ok::<(), elpdf::Error>(())
//! ```

mod accents;
mod build;
mod grid;
mod layout;
mod page;
mod pdf;

use std::fmt;
use std::path::Path;

pub use eldoc::Document;
pub use pdf::{LIBRARY_VAR, set_library};

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What to read, and how.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Options {
    /// Password for an encrypted PDF.
    pub password: Option<String>,
    /// First and last page to read, counted from 1. `None` reads them all.
    pub pages: Option<(u32, u32)>,
    /// Keep page numbers and lines repeated at the top or bottom of pages.
    pub headers_footers: bool,
}

impl Options {
    fn wants(&self, page: u32) -> bool {
        self.pages
            .is_none_or(|(first, last)| (first..=last).contains(&page))
    }
}

/// Why a PDF could not be read.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    Io(std::io::Error),
    /// The PDFium library could not be found or loaded.
    Library(String),
    /// The file is not a PDF, or is too damaged to open.
    NotPdf,
    /// The PDF is encrypted and the password is missing or wrong.
    Password,
    /// PDFium reported another problem.
    Pdf(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Library(m) => f.write_str(m),
            Error::NotPdf => f.write_str("not a PDF file, or too damaged to open"),
            Error::Password => f.write_str("the PDF is encrypted: a password is needed"),
            Error::Pdf(m) => write!(f, "could not read the PDF: {m}"),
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

/// Reads a PDF from memory.
pub fn read(bytes: &[u8]) -> Result<Document, Error> {
    read_with(bytes, &Options::default())
}

/// Reads a PDF from memory, with options.
pub fn read_with(bytes: &[u8], options: &Options) -> Result<Document, Error> {
    if !bytes.starts_with(b"%PDF")
        && !bytes[..bytes.len().min(1024)]
            .windows(4)
            .any(|w| w == b"%PDF")
    {
        return Err(Error::NotPdf);
    }
    let (info, pages) = pdf::read(bytes, options)?;
    Ok(build::document(info, pages, options))
}

/// Reads a PDF file.
pub fn read_file(path: impl AsRef<Path>) -> Result<Document, Error> {
    read_file_with(path, &Options::default())
}

/// Reads a PDF file, with options. The file name is kept as the source.
pub fn read_file_with(path: impl AsRef<Path>, options: &Options) -> Result<Document, Error> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    let mut doc = read_with(&bytes, options)?;
    doc.meta.source = Some(path.display().to_string());
    Ok(doc)
}
