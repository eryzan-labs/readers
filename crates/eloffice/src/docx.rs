//! Word documents (.docx).

use std::collections::HashMap;

use eldoc::{Block, BlockKind, Cell, Document, Inline, Table};

use crate::inline::{Runs, Style};
use crate::lists::{Item, finish};
use crate::package::{Package, Rel};
use crate::xml::{Element, Node};
use crate::{Error, Options};

/// Paragraph styles that hold program code.
const CODE_STYLES: &[&str] = &["code", "html preformatted", "source code", "macro text"];
/// Paragraph styles that hold quotations.
const QUOTE_STYLES: &[&str] = &["quote", "intense quote", "block text"];
/// Fonts that mark text as code.
const MONO_FONTS: &[&str] = &[
    "courier",
    "courier new",
    "consolas",
    "menlo",
    "monaco",
    "lucida console",
    "source code pro",
    "cascadia code",
    "cascadia mono",
    "fira code",
    "jetbrains mono",
];

pub(crate) fn read(
    pkg: &mut Package,
    main: &str,
    media_type: &str,
    options: &Options,
) -> Result<Document, Error> {
    let document = pkg.required(main)?;
    let rels = pkg.rels(main)?;
    let part = |kind: &str| {
        rels.values()
            .find(|r| r.kind == kind)
            .map(|r| r.target.clone())
    };

    let styles = match part("styles") {
        Some(p) => pkg.xml(&p)?.map(|s| read_styles(&s)).unwrap_or_default(),
        None => HashMap::new(),
    };
    let numbering = match part("numbering") {
        Some(p) => pkg.xml(&p)?.map(|n| read_numbering(&n)).unwrap_or_default(),
        None => HashMap::new(),
    };
    let mut notes = HashMap::new();
    for kind in ["footnotes", "endnotes"] {
        if let Some(path) = part(kind)
            && let Some(root) = pkg.xml(&path)?
        {
            let note_rels = pkg.rels(&path)?;
            notes.insert(kind, (take_notes(root), note_rels));
        }
    }

    let mut comments = HashMap::new();
    if options.comments
        && let Some(path) = part("comments")
        && let Some(root) = pkg.xml(&path)?
    {
        let comment_rels = pkg.rels(&path)?;
        comments.insert("comments", (take_comments(root), comment_rels));
    }

    let mut reader = Reader {
        styles,
        numbering,
        rels,
        notes,
        cited: Vec::new(),
        comments,
        commented: Vec::new(),
    };
    let body = document.child("body").ok_or_else(|| Error::Part {
        part: main.to_owned(),
        message: "no document body".to_owned(),
    })?;
    let mut items = Vec::new();
    reader.body(body, &mut items);
    let mut blocks = finish(items);
    blocks.extend(reader.footnotes());
    blocks.extend(reader.comment_blocks());

    let mut meta = pkg.metadata(media_type)?;
    if meta.title.is_none() {
        meta.title = blocks.iter().find_map(|b| match &b.kind {
            BlockKind::Heading { level: 1, content } => Some(inline_text(content)),
            _ => None,
        });
    }
    Ok(Document { meta, blocks })
}

/// What a paragraph style says about its paragraphs.
#[derive(Debug, Default)]
struct ParaStyle {
    name: String,
    based_on: Option<String>,
    outline: Option<u8>,
    list: Option<(String, u8)>,
}

/// The notes of one notes part by id, with that part's relationships.
type NotesPart = (HashMap<String, Element>, HashMap<String, Rel>);

struct Reader {
    styles: HashMap<String, ParaStyle>,
    /// List definitions: numbering id, then level, then whether it is ordered.
    numbering: HashMap<String, HashMap<u8, bool>>,
    rels: HashMap<String, Rel>,
    /// Footnotes and endnotes by kind and id, with the rels of their part.
    notes: HashMap<&'static str, NotesPart>,
    /// Notes cited in the text, in order of first citation.
    cited: Vec<(&'static str, String)>,
    /// Comments by id, with the rels of their part, when they are wanted.
    comments: HashMap<&'static str, NotesPart>,
    /// Comments marked in the text, in order.
    commented: Vec<String>,
}

impl Reader {
    fn body(&mut self, el: &Element, out: &mut Vec<Item>) {
        for child in el.elements() {
            match child.name.as_str() {
                "p" => self.paragraph(child, out),
                "tbl" => self.table(child, out),
                "sdt" => {
                    if let Some(content) = child.child("sdtContent") {
                        self.body(content, out);
                    }
                }
                "customXml" | "ins" | "moveTo" => self.body(child, out),
                "AlternateContent" => {
                    if let Some(choice) = child.child("Choice") {
                        self.body(choice, out);
                    }
                }
                _ => {}
            }
        }
    }

    fn paragraph(&mut self, p: &Element, out: &mut Vec<Item>) {
        let props = p.child("pPr");
        let style_id = props.and_then(|pr| pr.child_val("pStyle"));
        let style_names = self.style_names(style_id);
        let has_style = |list: &[&str]| style_names.iter().any(|n| list.contains(&n.as_str()));

        let mut runs = Runs::default();
        let mut extra = Vec::new();
        self.inlines(p, &Style::default(), &mut runs, &mut extra);

        if !runs.is_blank() {
            let level = self
                .heading_level(style_id)
                .or_else(|| outline_level(props?));
            let list = props
                .and_then(|pr| pr.child("numPr"))
                .and_then(|n| Some((n.child_val("numId")?.to_owned(), level_of(n))))
                .or_else(|| self.style_list(style_id));
            let list = list.filter(|(id, _)| id != "0");

            if has_style(CODE_STYLES) {
                out.push(Item::Block(Block::code(None, runs.plain())));
            } else if let Some(level) = level {
                out.push(Item::Block(Block::new(BlockKind::Heading {
                    level,
                    content: runs.finish(),
                })));
            } else if let Some((id, level)) = list {
                let ordered = self
                    .numbering
                    .get(&id)
                    .and_then(|levels| levels.get(&level))
                    .copied()
                    .unwrap_or(false);
                // Word's "List Bullet 2" and "List Number 3" styles are separate
                // lists drawn further in; their number gives the depth.
                let level = level + style_depth(&style_names);
                let mut blocks = vec![Block::new(BlockKind::Paragraph {
                    content: runs.finish(),
                })];
                blocks.append(&mut extra);
                out.push(Item::List {
                    level,
                    ordered,
                    blocks,
                });
                return;
            } else {
                let para = Block::new(BlockKind::Paragraph {
                    content: runs.finish(),
                });
                let block = if has_style(QUOTE_STYLES) {
                    Block::new(BlockKind::Quote { blocks: vec![para] })
                } else {
                    para
                };
                out.push(Item::Block(block));
            }
        }
        out.extend(extra.into_iter().map(Item::Block));
    }

    /// Collects the text runs of a paragraph or hyperlink. Images and text
    /// boxes found along the way go to `extra`.
    fn inlines(&mut self, el: &Element, style: &Style, runs: &mut Runs, extra: &mut Vec<Block>) {
        for child in el.elements() {
            match child.name.as_str() {
                "r" => self.run(child, style, runs, extra),
                "hyperlink" => {
                    let link = child
                        .attr("r:id")
                        .and_then(|id| self.rels.get(id))
                        .filter(|r| r.external)
                        .map(|r| r.target.clone());
                    let style = Style {
                        link: link.or_else(|| style.link.clone()),
                        ..style.clone()
                    };
                    self.inlines(child, &style, runs, extra);
                }
                "ins" | "smartTag" | "customXml" | "fldSimple" | "sdtContent" | "dir" | "bdo"
                | "moveTo" => self.inlines(child, style, runs, extra),
                "sdt" => {
                    if let Some(content) = child.child("sdtContent") {
                        self.inlines(content, style, runs, extra);
                    }
                }
                "AlternateContent" => {
                    if let Some(choice) = child.child("Choice") {
                        self.inlines(choice, style, runs, extra);
                    }
                }
                _ => {}
            }
        }
    }

    fn run(&mut self, r: &Element, style: &Style, runs: &mut Runs, extra: &mut Vec<Block>) {
        let mut style = style.clone();
        if let Some(props) = r.child("rPr") {
            if props.flag("vanish") || props.flag("specVanish") {
                return;
            }
            style.bold |= props.flag("b");
            style.italic |= props.flag("i");
            let font = props
                .child("rFonts")
                .and_then(|f| f.attr("ascii").or_else(|| f.attr("hAnsi")))
                .map(str::to_lowercase);
            let char_style = props.child_val("rStyle").map(str::to_lowercase);
            style.code |= font.is_some_and(|f| MONO_FONTS.contains(&f.as_str()))
                || char_style.is_some_and(|s| s.contains("code"));
        }
        self.run_content(r, &style, runs, extra);
    }

    fn run_content(&mut self, r: &Element, style: &Style, runs: &mut Runs, extra: &mut Vec<Block>) {
        for child in r.elements() {
            match child.name.as_str() {
                "t" => runs.text(&child.own_text(), style),
                "tab" | "ptab" => runs.text(" ", style),
                "noBreakHyphen" => runs.text("-", style),
                "br" => match child.attr("type") {
                    Some("page" | "column") => runs.text(" ", style),
                    _ => runs.line_break(),
                },
                "cr" => runs.line_break(),
                "footnoteReference" | "endnoteReference" => {
                    let kind = if child.name == "footnoteReference" {
                        "footnotes"
                    } else {
                        "endnotes"
                    };
                    if let Some(id) = child.attr("id") {
                        let n = self.cite(kind, id);
                        runs.text(&format!("[{n}]"), &Style::default());
                    }
                }
                "commentReference" => {
                    if let Some(id) = child.attr("id")
                        && self
                            .comments
                            .get("comments")
                            .is_some_and(|(c, _)| c.contains_key(id))
                    {
                        let n = match self.commented.iter().position(|c| c == id) {
                            Some(pos) => pos + 1,
                            None => {
                                self.commented.push(id.to_owned());
                                self.commented.len()
                            }
                        };
                        runs.text(&format!("[c{n}]"), &Style::default());
                    }
                }
                "drawing" | "pict" | "object" => self.drawing(child, extra),
                "AlternateContent" => {
                    if let Some(choice) = child.child("Choice") {
                        self.run_content(choice, style, runs, extra);
                    }
                }
                _ => {}
            }
        }
    }

    /// An image or a text box inside a run.
    fn drawing(&mut self, el: &Element, extra: &mut Vec<Block>) {
        for text_box in el.descendants("txbxContent") {
            let mut items = Vec::new();
            self.body(text_box, &mut items);
            extra.extend(finish(items));
        }
        let image = el
            .descendants("blip")
            .into_iter()
            .find_map(|b| b.attr("r:embed").or_else(|| b.attr("r:link")))
            .or_else(|| {
                el.descendants("imagedata")
                    .into_iter()
                    .find_map(|i| i.attr("r:id"))
            })
            .and_then(|id| self.rels.get(id));
        if let Some(rel) = image {
            let alt = el
                .descendants("docPr")
                .first()
                .and_then(|d| {
                    d.attr("descr")
                        .filter(|s| !s.is_empty())
                        .or_else(|| d.attr("title"))
                })
                .unwrap_or("")
                .trim()
                .to_owned();
            extra.push(Block::new(BlockKind::Image {
                alt,
                src: Some(rel.target.clone()),
                caption: None,
            }));
        }
    }

    fn table(&mut self, tbl: &Element, out: &mut Vec<Item>) {
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        let mut header_rows = 0;
        let mut counting_header = true;
        // For each grid column, the cell a vertical merge started in.
        let mut merges: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut cols = 0;
        let mut layout_cells = Vec::new();

        for tr in tbl.children("tr") {
            let props = tr.child("trPr");
            if counting_header && props.is_some_and(|p| p.flag("tblHeader")) {
                header_rows += 1;
            } else {
                counting_header = false;
            }
            let mut col = props
                .and_then(|p| p.child_val("gridBefore"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let row_index = rows.len();
            let mut row = Vec::new();
            for tc in tr.children("tc") {
                layout_cells.push(tc);
                let tc_props = tc.child("tcPr");
                let span = tc_props
                    .and_then(|p| p.child_val("gridSpan"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1);
                let merge = tc_props
                    .and_then(|p| p.child("vMerge"))
                    .map(|m| m.attr("val").unwrap_or("continue"));
                match merge {
                    Some("continue") if merges.contains_key(&col) => {
                        let (r, c) = merges[&col];
                        rows[r][c].row_span += 1;
                    }
                    _ => {
                        if merge == Some("restart") {
                            merges.insert(col, (row_index, row.len()));
                        } else {
                            merges.remove(&col);
                        }
                        row.push(Cell {
                            content: self.cell_content(tc),
                            col_span: span,
                            row_span: 1,
                        });
                    }
                }
                col += span as usize;
            }
            cols = cols.max(col);
            rows.push(row);
        }

        // A one-column table is page layout, not data: keep its content as text.
        if cols <= 1 {
            for tc in layout_cells {
                self.body(tc, out);
            }
            return;
        }
        rows.retain(|r| !r.is_empty());
        if rows.is_empty() {
            return;
        }
        if header_rows == 0 && rows.len() > 1 {
            header_rows = 1;
        }
        out.push(Item::Block(Block::new(BlockKind::Table(Table {
            header_rows: header_rows.min(rows.len()),
            rows,
        }))));
    }

    /// The text of a table cell: its paragraphs joined by line breaks.
    fn cell_content(&mut self, tc: &Element) -> Vec<Inline> {
        let mut content = Vec::new();
        let mut items = Vec::new();
        self.body(tc, &mut items);
        for block in finish(items) {
            let inlines = block_inlines(block);
            if inlines.is_empty() {
                continue;
            }
            if !content.is_empty() {
                content.push(Inline::LineBreak);
            }
            content.extend(inlines);
        }
        content
    }

    /// Numbers a footnote or endnote the first time it is cited.
    fn cite(&mut self, kind: &'static str, id: &str) -> usize {
        if let Some(pos) = self.cited.iter().position(|(k, i)| *k == kind && i == id) {
            return pos + 1;
        }
        self.cited.push((kind, id.to_owned()));
        self.cited.len()
    }

    /// The cited notes as paragraphs, `[1] text`.
    fn footnotes(&mut self) -> Vec<Block> {
        let cited = std::mem::take(&mut self.cited);
        let mut notes = std::mem::take(&mut self.notes);
        let mut out = Vec::new();
        for (n, (kind, id)) in cited.iter().enumerate() {
            let Some((by_id, rels)) = notes.get_mut(kind) else {
                continue;
            };
            let Some(note) = by_id.remove(id) else {
                continue;
            };
            let saved = std::mem::replace(&mut self.rels, rels.clone());
            let mut runs = Runs::default();
            let mut extra = Vec::new();
            for (i, p) in note.children("p").enumerate() {
                if i > 0 {
                    runs.line_break();
                }
                self.inlines(p, &Style::default(), &mut runs, &mut extra);
            }
            self.rels = saved;
            let mut content = vec![Inline::text(format!("[{}] ", n + 1))];
            content.extend(runs.finish());
            out.push(Block::new(BlockKind::Paragraph { content }));
        }
        out
    }

    /// The marked comments as paragraphs, `[c1] Author: text`.
    fn comment_blocks(&mut self) -> Vec<Block> {
        let commented = std::mem::take(&mut self.commented);
        let Some((mut by_id, rels)) = self.comments.remove("comments") else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (n, id) in commented.iter().enumerate() {
            let Some(comment) = by_id.remove(id) else {
                continue;
            };
            let saved = std::mem::replace(&mut self.rels, rels.clone());
            let mut runs = Runs::default();
            let mut extra = Vec::new();
            for (i, p) in comment.children("p").enumerate() {
                if i > 0 {
                    runs.line_break();
                }
                self.inlines(p, &Style::default(), &mut runs, &mut extra);
            }
            self.rels = saved;
            let label = match comment
                .attr("author")
                .map(str::trim)
                .filter(|a| !a.is_empty())
            {
                Some(author) => format!("[c{}] {author}: ", n + 1),
                None => format!("[c{}] ", n + 1),
            };
            let mut content = vec![Inline::text(label)];
            content.extend(runs.finish());
            out.push(Block::new(BlockKind::Paragraph { content }));
        }
        out
    }

    /// The names of a style and the styles it is based on, lower case.
    fn style_names(&self, id: Option<&str>) -> Vec<String> {
        let mut names = Vec::new();
        let mut current = id;
        while let Some(id) = current
            && names.len() < 10
        {
            let Some(style) = self.styles.get(id) else {
                break;
            };
            names.push(style.name.to_lowercase());
            current = style.based_on.as_deref();
        }
        names
    }

    fn heading_level(&self, id: Option<&str>) -> Option<u8> {
        let mut current = id;
        for _ in 0..10 {
            let style = self.styles.get(current?)?;
            let name = style.name.to_lowercase();
            if name == "title" {
                return Some(1);
            }
            if let Some(n) = name
                .strip_prefix("heading ")
                .and_then(|n| n.trim().parse::<u8>().ok())
            {
                return Some(n.clamp(1, 6));
            }
            if let Some(level) = style.outline {
                return Some(level);
            }
            current = style.based_on.as_deref();
        }
        None
    }

    fn style_list(&self, id: Option<&str>) -> Option<(String, u8)> {
        let mut current = id;
        for _ in 0..10 {
            let style = self.styles.get(current?)?;
            if style.list.is_some() {
                return style.list.clone();
            }
            current = style.based_on.as_deref();
        }
        None
    }
}

/// The inline content of a block, for table cells.
fn block_inlines(block: Block) -> Vec<Inline> {
    match block.kind {
        BlockKind::Paragraph { content } | BlockKind::Heading { content, .. } => content,
        BlockKind::Code { text, .. } => vec![Inline::Code { code: text }],
        BlockKind::List { items, .. } => {
            let mut out = Vec::new();
            for item in items {
                for block in item.blocks {
                    let inlines = block_inlines(block);
                    if !inlines.is_empty() {
                        if !out.is_empty() {
                            out.push(Inline::LineBreak);
                        }
                        out.extend(inlines);
                    }
                }
            }
            out
        }
        BlockKind::Quote { blocks } => blocks.into_iter().flat_map(block_inlines).collect(),
        BlockKind::Table(table) => {
            let mut out = Vec::new();
            for row in table.rows {
                for cell in row {
                    if !cell.content.is_empty() {
                        if !out.is_empty() {
                            out.push(Inline::text(" "));
                        }
                        out.extend(cell.content);
                    }
                }
            }
            out
        }
        _ => Vec::new(),
    }
}

fn inline_text(content: &[Inline]) -> String {
    content
        .iter()
        .map(|i| match i {
            Inline::Text { text } => text.clone(),
            Inline::Code { code } => code.clone(),
            Inline::Strong { content }
            | Inline::Emphasis { content }
            | Inline::Link { content, .. } => inline_text(content),
            Inline::LineBreak => " ".to_owned(),
            _ => String::new(),
        })
        .collect()
}

/// The depth a built-in list style's name gives: 1 for "List Bullet 2".
fn style_depth(names: &[String]) -> u8 {
    names
        .iter()
        .find_map(|name| {
            let rest = name.strip_prefix("list ")?;
            let number = rest.rsplit(' ').next()?.parse::<u8>().ok()?;
            (2..=9).contains(&number).then(|| number - 1)
        })
        .unwrap_or(0)
}

fn outline_level(props: &Element) -> Option<u8> {
    let level: u8 = props.child_val("outlineLvl")?.parse().ok()?;
    (level < 9).then(|| (level + 1).min(6))
}

fn level_of(num_pr: &Element) -> u8 {
    num_pr
        .child_val("ilvl")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn read_styles(root: &Element) -> HashMap<String, ParaStyle> {
    root.children("style")
        .filter(|s| s.attr("type").is_none_or(|t| t == "paragraph"))
        .filter_map(|s| {
            let id = s.attr("styleId")?.to_owned();
            let props = s.child("pPr");
            Some((
                id,
                ParaStyle {
                    name: s.child_val("name").unwrap_or("").to_owned(),
                    based_on: s.child_val("basedOn").map(str::to_owned),
                    outline: props.and_then(outline_level),
                    list: props
                        .and_then(|p| p.child("numPr"))
                        .and_then(|n| Some((n.child_val("numId")?.to_owned(), level_of(n)))),
                },
            ))
        })
        .collect()
}

fn read_numbering(root: &Element) -> HashMap<String, HashMap<u8, bool>> {
    let abstracts: HashMap<&str, HashMap<u8, bool>> = root
        .children("abstractNum")
        .filter_map(|a| {
            let id = a.attr("abstractNumId")?;
            let levels = a
                .children("lvl")
                .filter_map(|l| {
                    let level: u8 = l.attr("ilvl")?.parse().ok()?;
                    let format = l.child_val("numFmt").unwrap_or("decimal");
                    Some((level, !matches!(format, "bullet" | "none")))
                })
                .collect();
            Some((id, levels))
        })
        .collect();
    root.children("num")
        .filter_map(|n| {
            let id = n.attr("numId")?.to_owned();
            let levels = abstracts.get(n.child_val("abstractNumId")?)?.clone();
            Some((id, levels))
        })
        .collect()
}

/// Comments by id.
fn take_comments(root: Element) -> HashMap<String, Element> {
    root.children
        .into_iter()
        .filter_map(|n| match n {
            Node::Element(e) if e.name == "comment" => Some(e),
            _ => None,
        })
        .filter_map(|e| Some((e.attr("id")?.to_owned(), e)))
        .collect()
}

/// Footnotes or endnotes by id, leaving out the separator notes Word adds.
fn take_notes(root: Element) -> HashMap<String, Element> {
    root.children
        .into_iter()
        .filter_map(|n| match n {
            Node::Element(e) if matches!(e.name.as_str(), "footnote" | "endnote") => Some(e),
            _ => None,
        })
        .filter(|e| e.attr("type").is_none_or(|t| t == "normal"))
        .filter_map(|e| Some((e.attr("id")?.to_owned(), e)))
        .collect()
}
