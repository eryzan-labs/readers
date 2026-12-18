//! JSON output and input. Enabled by the `json` feature (on by default).
//!
//! The format is described in `FORMAT.md`. Every file starts with
//! `"format": "eldoc"` and a `"version"`, so readers can check what they load.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::model::Document;

/// The JSON format version written by this crate.
pub const FORMAT_VERSION: u32 = 1;

const FORMAT_NAME: &str = "eldoc";

#[derive(Serialize)]
struct EnvelopeRef<'a> {
    format: &'static str,
    version: u32,
    #[serde(flatten)]
    doc: &'a Document,
}

#[derive(Deserialize)]
struct Envelope {
    format: String,
    version: u32,
    #[serde(flatten)]
    doc: Document,
}

impl Document {
    /// The document as pretty-printed JSON.
    pub fn to_json(&self) -> String {
        let envelope = EnvelopeRef {
            format: FORMAT_NAME,
            version: FORMAT_VERSION,
            doc: self,
        };
        // Every type in the model serializes to plain JSON values, so this cannot fail.
        serde_json::to_string_pretty(&envelope).expect("an eldoc Document always serializes")
    }

    /// The document as JSON on one line, for JSON Lines files (one document a
    /// line). [`Document::from_json`] reads it back.
    pub fn to_json_line(&self) -> String {
        let envelope = EnvelopeRef {
            format: FORMAT_NAME,
            version: FORMAT_VERSION,
            doc: self,
        };
        serde_json::to_string(&envelope).expect("an eldoc Document always serializes")
    }

    /// Reads a document from JSON written by [`Document::to_json`] or
    /// [`Document::to_json_line`].
    pub fn from_json(json: &str) -> Result<Self, JsonError> {
        let envelope: Envelope = serde_json::from_str(json).map_err(JsonError::Parse)?;
        if envelope.format != FORMAT_NAME {
            return Err(JsonError::WrongFormat(envelope.format));
        }
        if envelope.version != FORMAT_VERSION {
            return Err(JsonError::UnsupportedVersion(envelope.version));
        }
        Ok(envelope.doc)
    }
}

/// Why a JSON document could not be read.
#[derive(Debug)]
#[non_exhaustive]
pub enum JsonError {
    /// The text is not valid JSON, or does not match the eldoc structure.
    Parse(serde_json::Error),
    /// The `format` field is not `"eldoc"`.
    WrongFormat(String),
    /// The `version` field is one this release does not support.
    UnsupportedVersion(u32),
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonError::Parse(e) => write!(f, "invalid eldoc JSON: {e}"),
            JsonError::WrongFormat(name) => {
                write!(f, "expected format \"{FORMAT_NAME}\", found \"{name}\"")
            }
            JsonError::UnsupportedVersion(v) => write!(
                f,
                "eldoc JSON version {v} is not supported (this release reads version {FORMAT_VERSION})"
            ),
        }
    }
}

impl std::error::Error for JsonError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            JsonError::Parse(e) => Some(e),
            _ => None,
        }
    }
}
