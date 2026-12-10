//! PowerPoint presentations (.pptx).
//!
//! Each slide's title becomes a heading. Text boxes, tables and pictures
//! follow in reading order: top to bottom, then left to right. Speaker notes
//! come last, as a quote. Every block carries its slide number, and slides
//! are separated by page breaks.

use std::collections::HashMap;

use eldoc::{Block, BlockKind, Cell, Document, Inline, Origin, Table};

use crate::inline::{Runs, Style};
use crate::lists::{Item, finish};
use crate::package::{Package, Rel};
use crate::xml::Element;
use crate::{Error, Options};

/// Placeholder types that hold the slide title.
const TITLE_TYPES: &[&str] = &["title", "ctrTitle"];
/// Placeholder types whose paragraphs are bulleted unless they say otherwise.
const BULLET_TYPES: &[&str] = &["body", "obj"];
/// Placeholder types that repeat on every slide and are not content.
const SKIP_TYPES: &[&str] = &["dt", "ftr", "sldNum", "hdr", "sldImg"];

pub(crate) fn read(
    pkg: &mut Package,
    main: &str,
    media_type: &str,
    options: &Options,
) -> Result<Document, Error> {
    let presentation = pkg.required(main)?;
    let rels = pkg.rels(main)?;
    let slide_ids: Vec<&str> = presentation
        .child("sldIdLst")
        .map(|l| l.children("sldId").filter_map(|s| s.attr("r:id")).collect())
        .unwrap_or_default();

    let mut blocks: Vec<Block> = Vec::new();
    for (index, id) in slide_ids.iter().enumerate() {
        let number = index as u32 + 1;
        let Some(rel) = rels.get(*id).filter(|r| r.kind == "slide") else {
            continue;
        };
        let Some(slide) = pkg.xml(&rel.target)? else {
            continue;
        };
        if !options.hidden && matches!(slide.attr("show"), Some("0" | "false")) {
            continue;
        }
        let slide_rels = pkg.rels(&rel.target)?;
        let layout = match slide_rels.values().find(|r| r.kind == "slideLayout") {
            Some(r) => pkg.xml(&r.target)?,
            None => None,
        };
        let notes = match slide_rels.values().find(|r| r.kind == "notesSlide") {
            Some(r) if options.notes => pkg.xml(&r.target)?,
            _ => None,
        };

        let reader = SlideReader {
            rels: &slide_rels,
            layout: layout.as_ref(),
        };
        let mut slide_blocks = reader.slide(&slide);
        if let Some(notes) = notes {
            let note_blocks = notes_blocks(&notes);
            if !note_blocks.is_empty() {
                slide_blocks.push(Block::new(BlockKind::Quote {
                    blocks: note_blocks,
                }));
            }
        }
        if slide_blocks.is_empty() {
            continue;
        }
        if !blocks.is_empty() {
            blocks.push(Block::new(BlockKind::PageBreak).at(Origin::Slide { slide: number }));
        }
        blocks.extend(
            slide_blocks
                .into_iter()
                .map(|b| b.at(Origin::Slide { slide: number })),
        );
    }

    let mut meta = pkg.metadata(media_type)?;
    if meta.title.is_none() {
        meta.title = blocks.iter().find_map(|b| match &b.kind {
            BlockKind::Heading { content, .. } => Some(plain(content)),
            _ => None,
        });
    }
    Ok(Document { meta, blocks })
}

/// A shape's content and position on the slide.
struct Placed {
    y: i64,
    x: i64,
    title: bool,
    items: Vec<Item>,
}

struct SlideReader<'a> {
    rels: &'a HashMap<String, Rel>,
    layout: Option<&'a Element>,
}

impl SlideReader<'_> {
    fn slide(&self, slide: &Element) -> Vec<Block> {
        let Some(tree) = slide.path(&["cSld", "spTree"]) else {
            return Vec::new();
        };
        let mut placed = Vec::new();
        self.shapes(tree, &mut placed);
        // Titles first, then top to bottom and left to right.
        placed.sort_by_key(|p| (!p.title, p.y, p.x));
        finish(placed.into_iter().flat_map(|p| p.items).collect())
    }

    fn shapes(&self, tree: &Element, out: &mut Vec<Placed>) {
        for shape in tree.elements() {
            match shape.name.as_str() {
                "sp" => self.text_shape(shape, out),
                "grpSp" => self.shapes(shape, out),
                "graphicFrame" => {
                    if let Some(tbl) = shape.descendants("tbl").first() {
                        let (y, x) = self.position(shape, None);
                        out.push(Placed {
                            y,
                            x,
                            title: false,
                            items: table(tbl, self.rels).into_iter().map(Item::Block).collect(),
                        });
                    }
                }
                "pic" => {
                    let alt = shape
                        .descendants("cNvPr")
                        .first()
                        .and_then(|c| c.attr("descr").filter(|d| !d.trim().is_empty()))
                        .unwrap_or("")
                        .trim()
                        .to_owned();
                    let src = shape
                        .descendants("blip")
                        .first()
                        .and_then(|b| b.attr("r:embed"))
                        .and_then(|id| self.rels.get(id))
                        .map(|r| r.target.clone());
                    if src.is_some() || !alt.is_empty() {
                        let (y, x) = self.position(shape, None);
                        out.push(Placed {
                            y,
                            x,
                            title: false,
                            items: vec![Item::Block(Block::new(BlockKind::Image {
                                alt,
                                src,
                                caption: None,
                            }))],
                        });
                    }
                }
                "AlternateContent" => {
                    if let Some(choice) = shape.child("Choice") {
                        self.shapes(choice, out);
                    }
                }
                _ => {}
            }
        }
    }

    fn text_shape(&self, shape: &Element, out: &mut Vec<Placed>) {
        let placeholder = shape.path(&["nvSpPr", "nvPr", "ph"]);
        // A placeholder with no type is a body placeholder.
        let kind = placeholder.map(|ph| ph.attr("type").unwrap_or("body"));
        if kind.is_some_and(|k| SKIP_TYPES.contains(&k)) {
            return;
        }
        let Some(body) = shape.child("txBody") else {
            return;
        };
        let title = kind.is_some_and(|k| TITLE_TYPES.contains(&k));
        let bulleted = kind.is_some_and(|k| BULLET_TYPES.contains(&k));

        let mut items = Vec::new();
        if title {
            let mut runs = Runs::default();
            for (i, p) in body.children("p").enumerate() {
                if i > 0 {
                    runs.line_break();
                }
                paragraph_runs(p, self.rels, &mut runs);
            }
            if !runs.is_blank() {
                items.push(Item::Block(Block::new(BlockKind::Heading {
                    level: 1,
                    content: runs.finish(),
                })));
            }
        } else {
            items = text_body(body, self.rels, bulleted);
        }
        if items.is_empty() {
            return;
        }
        let (y, x) = self.position(shape, placeholder);
        out.push(Placed { y, x, title, items });
    }

    /// A shape's top-left corner. Placeholders often take their position
    /// from the slide layout.
    fn position(&self, shape: &Element, placeholder: Option<&Element>) -> (i64, i64) {
        if let Some(pos) = offset(shape) {
            return pos;
        }
        if let (Some(ph), Some(layout)) = (placeholder, self.layout) {
            let idx = ph.attr("idx");
            let kind = ph.attr("type").unwrap_or("body");
            for candidate in layout.descendants("sp") {
                let Some(other) = candidate.path(&["nvSpPr", "nvPr", "ph"]) else {
                    continue;
                };
                let same = match (idx, other.attr("idx")) {
                    (Some(a), Some(b)) => a == b,
                    _ => other.attr("type").unwrap_or("body") == kind,
                };
                if same && let Some(pos) = offset(candidate) {
                    return pos;
                }
            }
        }
        // Unknown position: keep document order after positioned shapes.
        (i64::MAX, i64::MAX)
    }
}

/// The offset in a shape's transform (`a:xfrm/a:off`), as (y, x).
fn offset(shape: &Element) -> Option<(i64, i64)> {
    let xfrm = shape
        .path(&["spPr", "xfrm"])
        .or_else(|| shape.path(&["grpSpPr", "xfrm"]))
        .or_else(|| shape.child("xfrm"))?;
    let off = xfrm.child("off")?;
    Some((off.attr("y")?.parse().ok()?, off.attr("x")?.parse().ok()?))
}

/// The paragraphs of a text body. In body placeholders paragraphs are
/// bullets unless marked `buNone`; elsewhere only marked paragraphs are.
fn text_body(body: &Element, rels: &HashMap<String, Rel>, bulleted: bool) -> Vec<Item> {
    let mut items = Vec::new();
    for p in body.children("p") {
        let mut runs = Runs::default();
        paragraph_runs(p, rels, &mut runs);
        if runs.is_blank() {
            continue;
        }
        let props = p.child("pPr");
        let level: u8 = props
            .and_then(|pr| pr.attr("lvl"))
            .and_then(|l| l.parse().ok())
            .unwrap_or(0);
        let numbered = props.is_some_and(|pr| pr.child("buAutoNum").is_some());
        let marked = numbered || props.is_some_and(|pr| pr.child("buChar").is_some());
        let no_bullet = props.is_some_and(|pr| pr.child("buNone").is_some());
        let paragraph = Block::new(BlockKind::Paragraph {
            content: runs.finish(),
        });
        if (bulleted && !no_bullet) || marked {
            items.push(Item::List {
                level,
                ordered: numbered,
                blocks: vec![paragraph],
            });
        } else {
            items.push(Item::Block(paragraph));
        }
    }
    items
}

fn paragraph_runs(p: &Element, rels: &HashMap<String, Rel>, runs: &mut Runs) {
    for child in p.elements() {
        match child.name.as_str() {
            "r" | "fld" => {
                let mut style = Style::default();
                if let Some(props) = child.child("rPr") {
                    style.bold = matches!(props.attr("b"), Some("1" | "true"));
                    style.italic = matches!(props.attr("i"), Some("1" | "true"));
                    style.link = props
                        .child("hlinkClick")
                        .and_then(|h| h.attr("r:id"))
                        .and_then(|id| rels.get(id))
                        .filter(|r| r.external)
                        .map(|r| r.target.clone());
                    let font = props.child("latin").and_then(|l| l.attr("typeface"));
                    style.code = font.is_some_and(|f| {
                        let f = f.to_lowercase();
                        f.contains("courier") || f.contains("consolas") || f.contains("mono")
                    });
                }
                if let Some(t) = child.child("t") {
                    runs.text(&t.own_text(), &style);
                }
            }
            "br" => runs.line_break(),
            _ => {}
        }
    }
}

fn table(tbl: &Element, rels: &HashMap<String, Rel>) -> Option<Block> {
    let mut rows = Vec::new();
    for tr in tbl.children("tr") {
        let mut row = Vec::new();
        for tc in tr.children("tc") {
            // Cells covered by a merge are marked and left out.
            if matches!(tc.attr("hMerge"), Some("1" | "true"))
                || matches!(tc.attr("vMerge"), Some("1" | "true"))
            {
                continue;
            }
            let span = |name: &str| {
                tc.attr(name)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1u32)
                    .max(1)
            };
            let mut content = Vec::new();
            if let Some(body) = tc.child("txBody") {
                for p in body.children("p") {
                    let mut runs = Runs::default();
                    paragraph_runs(p, rels, &mut runs);
                    if runs.is_blank() {
                        continue;
                    }
                    if !content.is_empty() {
                        content.push(Inline::LineBreak);
                    }
                    content.extend(runs.finish());
                }
            }
            row.push(Cell {
                content,
                col_span: span("gridSpan"),
                row_span: span("rowSpan"),
            });
        }
        rows.push(row);
    }
    if rows.iter().all(|r| r.iter().all(|c| c.content.is_empty())) {
        return None;
    }
    let header_rows = usize::from(rows.len() > 1);
    Some(Block::new(BlockKind::Table(Table { header_rows, rows })))
}

/// The speaker notes of a notes slide: the text of its body placeholder.
fn notes_blocks(notes: &Element) -> Vec<Block> {
    let Some(tree) = notes.path(&["cSld", "spTree"]) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for shape in tree.descendants("sp") {
        let kind = shape
            .path(&["nvSpPr", "nvPr", "ph"])
            .map(|ph| ph.attr("type").unwrap_or("body"));
        if kind != Some("body") {
            continue;
        }
        if let Some(body) = shape.child("txBody") {
            items.extend(text_body(body, &HashMap::new(), false));
        }
    }
    finish(items)
}

fn plain(content: &[Inline]) -> String {
    content
        .iter()
        .map(|i| match i {
            Inline::Text { text } => text.clone(),
            Inline::Code { code } => code.clone(),
            Inline::Strong { content }
            | Inline::Emphasis { content }
            | Inline::Link { content, .. } => plain(content),
            Inline::LineBreak => " ".to_owned(),
            _ => String::new(),
        })
        .collect()
}
