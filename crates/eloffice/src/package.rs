//! The zip package that holds an Office file's parts.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use eldoc::Metadata;
use zip::ZipArchive;

use crate::Error;
use crate::xml::{self, Element};

/// Largest part that will be read, to protect against zip bombs.
const MAX_PART: u64 = 512 * 1024 * 1024;

pub(crate) struct Package<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
}

/// A relationship from one part to another part or to an outside address.
#[derive(Debug, Clone)]
pub(crate) struct Rel {
    pub kind: String,
    /// A part path inside the package, or an outside address when `external`.
    pub target: String,
    pub external: bool,
}

impl<'a> Package<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            return Err(Error::LegacyOrEncrypted);
        }
        if !bytes.starts_with(b"PK") {
            return Err(Error::NotOffice);
        }
        let archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| Error::NotOffice)?;
        Ok(Self { archive })
    }

    /// The text of a part, or `None` if the package has no such part.
    pub fn text(&mut self, name: &str) -> Result<Option<String>, Error> {
        let name = name.trim_start_matches('/');
        let Ok(file) = self.archive.by_name(name) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        file.take(MAX_PART + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| Error::Part {
                part: name.to_owned(),
                message: e.to_string(),
            })?;
        if bytes.len() as u64 > MAX_PART {
            return Err(Error::Part {
                part: name.to_owned(),
                message: "part is too large".to_owned(),
            });
        }
        // Parts are UTF-8; some writers add a byte order mark.
        let text = String::from_utf8_lossy(&bytes);
        Ok(Some(text.trim_start_matches('\u{feff}').to_owned()))
    }

    /// A part parsed as XML, or `None` if the package has no such part.
    pub fn xml(&mut self, name: &str) -> Result<Option<Element>, Error> {
        let Some(text) = self.text(name)? else {
            return Ok(None);
        };
        xml::parse(&text).map(Some).map_err(|message| Error::Part {
            part: name.trim_start_matches('/').to_owned(),
            message,
        })
    }

    /// A part that must exist.
    pub fn required(&mut self, name: &str) -> Result<Element, Error> {
        self.xml(name)?
            .ok_or_else(|| Error::MissingPart(name.trim_start_matches('/').to_owned()))
    }

    /// The relationships of a part (`""` for the package itself), by id.
    pub fn rels(&mut self, part: &str) -> Result<HashMap<String, Rel>, Error> {
        let part = part.trim_start_matches('/');
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let rels_path = if dir.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{dir}/_rels/{file}.rels")
        };
        let Some(root) = self.xml(&rels_path)? else {
            return Ok(HashMap::new());
        };
        Ok(root
            .children("Relationship")
            .filter_map(|r| {
                let id = r.attr("Id")?.to_owned();
                let target = r.attr("Target")?;
                let external = r.attr("TargetMode") == Some("External");
                let target = if external {
                    target.to_owned()
                } else {
                    resolve(dir, target)
                };
                let kind = r
                    .attr("Type")
                    .unwrap_or("")
                    .rsplit('/')
                    .next()
                    .unwrap_or("");
                Some((
                    id,
                    Rel {
                        kind: kind.to_owned(),
                        target,
                        external,
                    },
                ))
            })
            .collect())
    }

    /// The main part and its content type, from the package relationships.
    pub fn main_part(&mut self) -> Result<(String, String), Error> {
        let rels = self.rels("")?;
        let main = rels
            .values()
            .find(|r| r.kind == "officeDocument" && !r.external)
            .map(|r| r.target.clone())
            .ok_or(Error::NotOffice)?;
        let types = self.required("[Content_Types].xml")?;
        let ext = main.rsplit('.').next().unwrap_or("");
        let content_type = types
            .children("Override")
            .find(|o| o.attr("PartName").map(|p| p.trim_start_matches('/')) == Some(main.as_str()))
            .or_else(|| {
                types
                    .children("Default")
                    .find(|d| d.attr("Extension") == Some(ext))
            })
            .and_then(|o| o.attr("ContentType"))
            .unwrap_or("")
            .to_owned();
        Ok((main, content_type))
    }

    /// Title, author, date and language from the package's core properties.
    pub fn metadata(&mut self, media_type: &str) -> Result<Metadata, Error> {
        let mut meta = Metadata {
            media_type: Some(media_type.to_owned()),
            ..Metadata::default()
        };
        let rels = self.rels("")?;
        let core_path = rels
            .values()
            .find(|r| r.kind == "core-properties")
            .map_or("docProps/core.xml".to_owned(), |r| r.target.clone());
        let Some(core) = self.xml(&core_path)? else {
            return Ok(meta);
        };
        let field = |name: &str| {
            core.child(name)
                .map(|e| e.own_text().trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        meta.title = field("title");
        meta.author = field("creator");
        meta.date = field("created").map(|d| d.chars().take(10).collect());
        meta.language = field("language");
        Ok(meta)
    }
}

/// Resolves a relationship target against the folder of its source part.
fn resolve(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        dir.split('/').filter(|p| !p.is_empty()).collect()
    };
    for piece in target.split('/') {
        match piece {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn resolves_relative_targets() {
        assert_eq!(resolve("word", "media/a.png"), "word/media/a.png");
        assert_eq!(resolve("ppt/slides", "../media/b.png"), "ppt/media/b.png");
        assert_eq!(resolve("ppt/slides", "/ppt/media/c.png"), "ppt/media/c.png");
        assert_eq!(resolve("", "word/document.xml"), "word/document.xml");
    }
}
