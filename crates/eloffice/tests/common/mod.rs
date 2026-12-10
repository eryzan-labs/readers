//! Builds small Office files in memory for tests, so each test shows the XML
//! it reads.

#![allow(dead_code)]

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;

pub const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
pub const P: &str = r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
pub const S: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Zips the given parts.
pub fn zip(parts: &[(&str, String)]) -> Vec<u8> {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in parts {
        out.start_file(*name, SimpleFileOptions::default()).unwrap();
        out.write_all(text.as_bytes()).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// A relationships part. Each entry is (id, type, target); targets starting
/// with `http` are external.
pub fn rels(entries: &[(&str, &str, &str)]) -> String {
    let body: String = entries
        .iter()
        .map(|(id, kind, target)| {
            let mode = if target.starts_with("http") {
                r#" TargetMode="External""#
            } else {
                ""
            };
            format!(r#"<Relationship Id="{id}" Type="{REL}/{kind}" Target="{target}"{mode}/>"#)
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#
    )
}

fn content_types(main: &str, main_type: &str, overrides: &[(&str, &str)]) -> String {
    let mut body = format!(r#"<Override PartName="/{main}" ContentType="{main_type}"/>"#);
    for (part, kind) in overrides {
        body.push_str(&format!(
            r#"<Override PartName="/{part}" ContentType="{kind}"/>"#
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{body}</Types>"#
    )
}

pub fn core(title: &str, author: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/"><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator><dcterms:created>2026-03-02T10:00:00Z</dcterms:created><dc:language>en-GB</dc:language></cp:coreProperties>"#
    )
}

/// The standard heading, quote and code styles, as Word writes them.
pub const STYLES: &str = r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="1"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Berschrift3"><w:name w:val="Überschrift 3"/><w:pPr><w:outlineLvl w:val="2"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/></w:style>
<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/></w:style>
<w:style w:type="paragraph" w:styleId="ListBullet"><w:name w:val="List Bullet"/><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style>
</w:styles>"#;

/// numId 1 is a bullet list (nested levels bullets too); numId 2 is numbered.
pub const NUMBERING: &str = r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="lowerLetter"/></w:lvl></w:abstractNum>
<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
<w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#;

/// A Word file with the given body XML, standard styles and numbering, and
/// extra parts and document relationships.
pub fn docx(body: &str, doc_rels: &[(&str, &str, &str)], extra: &[(&str, String)]) -> Vec<u8> {
    let mut all_rels = vec![
        ("rIdStyles", "styles", "styles.xml"),
        ("rIdNum", "numbering", "numbering.xml"),
    ];
    all_rels.extend_from_slice(doc_rels);
    let mut parts = vec![
        (
            "[Content_Types].xml",
            content_types(
                "word/document.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
                &[],
            ),
        ),
        (
            "_rels/.rels",
            rels(&[
                ("rId1", "officeDocument", "word/document.xml"),
                ("rId2", "metadata/core-properties", "docProps/core.xml"),
            ]),
        ),
        (
            "word/document.xml",
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{body}<w:sectPr/></w:body></w:document>"#
            ),
        ),
        ("word/_rels/document.xml.rels", rels(&all_rels)),
        ("word/styles.xml", STYLES.to_owned()),
        ("word/numbering.xml", NUMBERING.to_owned()),
    ];
    parts.extend(extra.iter().map(|(n, t)| (*n, t.clone())));
    zip(&parts)
}

/// Shorthand for a paragraph with a style and plain text.
pub fn para(style: &str, text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

/// Shorthand for a list paragraph.
pub fn item(num_id: u32, level: u32, text: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num_id}"/></w:numPr></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
    )
}

/// An Excel file. `sheets` holds (name, state, sheet XML body), where state
/// is `visible` or `hidden`; `shared` holds the shared strings.
pub fn xlsx(sheets: &[(&str, &str, &str)], shared: &[&str]) -> Vec<u8> {
    xlsx_styled(sheets, shared, None)
}

/// An Excel file with a styles part.
pub fn xlsx_styled(
    sheets: &[(&str, &str, &str)],
    shared: &[&str],
    styles: Option<&str>,
) -> Vec<u8> {
    let mut wb_sheets = String::new();
    let mut wb_rels = vec![("rIdS", "sharedStrings", "sharedStrings.xml".to_owned())];
    let mut parts = Vec::new();
    for (i, (name, state, body)) in sheets.iter().enumerate() {
        let n = i + 1;
        wb_sheets.push_str(&format!(
            r#"<sheet name="{name}" sheetId="{n}" state="{state}" r:id="rId{n}"/>"#
        ));
        wb_rels.push(("", "worksheet", format!("worksheets/sheet{n}.xml")));
        parts.push((
            format!("xl/worksheets/sheet{n}.xml"),
            format!(r#"<worksheet {S}><sheetData>{body}</sheetData></worksheet>"#),
        ));
    }
    let mut ids: Vec<String> = (0..wb_rels.len())
        .map(|i| {
            if i == 0 {
                "rIdS".to_owned()
            } else {
                format!("rId{i}")
            }
        })
        .collect();
    if let Some(styles) = styles {
        wb_rels.push(("", "styles", "styles.xml".to_owned()));
        ids.push("rIdSt".to_owned());
        parts.push(("xl/styles.xml".to_owned(), styles.to_owned()));
    }
    let rel_entries: Vec<(&str, &str, &str)> = wb_rels
        .iter()
        .zip(&ids)
        .map(|((_, kind, target), id)| (id.as_str(), *kind, target.as_str()))
        .collect();
    let strings: String = shared
        .iter()
        .map(|s| format!("<si><t>{s}</t></si>"))
        .collect();
    let mut all = vec![
        (
            "[Content_Types].xml".to_owned(),
            content_types(
                "xl/workbook.xml",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
                &[],
            ),
        ),
        (
            "_rels/.rels".to_owned(),
            rels(&[("rId1", "officeDocument", "xl/workbook.xml")]),
        ),
        (
            "xl/workbook.xml".to_owned(),
            format!(r#"<workbook {S}><sheets>{wb_sheets}</sheets></workbook>"#),
        ),
        ("xl/_rels/workbook.xml.rels".to_owned(), rels(&rel_entries)),
        (
            "xl/sharedStrings.xml".to_owned(),
            format!(r#"<sst {S}>{strings}</sst>"#),
        ),
    ];
    all.extend(parts);
    let borrowed: Vec<(&str, String)> = all.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
    zip(&borrowed)
}

/// A PowerPoint file. Each slide is (shapes XML, notes text, hidden).
pub fn pptx(slides: &[(&str, &str, bool)]) -> Vec<u8> {
    let mut ids = String::new();
    let mut pres_rels = Vec::new();
    let mut parts: Vec<(String, String)> = Vec::new();
    for (i, (shapes, notes, hidden)) in slides.iter().enumerate() {
        let n = i + 1;
        ids.push_str(&format!(r#"<p:sldId id="{}" r:id="rId{n}"/>"#, 255 + n));
        pres_rels.push((format!("rId{n}"), format!("slides/slide{n}.xml")));
        let show = if *hidden { r#" show="0""# } else { "" };
        parts.push((
            format!("ppt/slides/slide{n}.xml"),
            format!(r#"<p:sld {P}{show}><p:cSld><p:spTree>{shapes}</p:spTree></p:cSld></p:sld>"#),
        ));
        let mut slide_rels = vec![(
            "rIdL".to_owned(),
            "slideLayout".to_owned(),
            "../slideLayouts/slideLayout1.xml".to_owned(),
        )];
        if !notes.is_empty() {
            slide_rels.push((
                "rIdN".to_owned(),
                "notesSlide".to_owned(),
                format!("../notesSlides/notesSlide{n}.xml"),
            ));
            parts.push((
                format!("ppt/notesSlides/notesSlide{n}.xml"),
                format!(
                    r#"<p:notes {P}><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image"/><p:cNvSpPr/><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>{notes}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#
                ),
            ));
        }
        let entries: Vec<(&str, &str, &str)> = slide_rels
            .iter()
            .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str()))
            .collect();
        parts.push((
            format!("ppt/slides/_rels/slide{n}.xml.rels"),
            rels(&entries),
        ));
    }
    let entries: Vec<(&str, &str, &str)> = pres_rels
        .iter()
        .map(|(a, b)| (a.as_str(), "slide", b.as_str()))
        .collect();
    let mut all = vec![
        (
            "[Content_Types].xml".to_owned(),
            content_types(
                "ppt/presentation.xml",
                "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
                &[],
            ),
        ),
        (
            "_rels/.rels".to_owned(),
            rels(&[("rId1", "officeDocument", "ppt/presentation.xml")]),
        ),
        (
            "ppt/presentation.xml".to_owned(),
            format!(r#"<p:presentation {P}><p:sldIdLst>{ids}</p:sldIdLst></p:presentation>"#),
        ),
        ("ppt/_rels/presentation.xml.rels".to_owned(), rels(&entries)),
    ];
    all.extend(parts);
    let borrowed: Vec<(&str, String)> = all.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
    zip(&borrowed)
}

/// A PowerPoint text shape. `kind` is a placeholder type (`title`,
/// `ctrTitle`, `body`) or empty for a plain text box.
pub fn shape(kind: &str, y: i64, paragraphs: &[&str]) -> String {
    let ph = if kind.is_empty() {
        String::new()
    } else {
        format!(r#"<p:ph type="{kind}"/>"#)
    };
    let paras: String = paragraphs
        .iter()
        .map(|p| format!("<a:p><a:r><a:t>{p}</a:t></a:r></a:p>"))
        .collect();
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{y}" name="Shape"/><p:cNvSpPr/><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="{y}"/><a:ext cx="100" cy="100"/></a:xfrm></p:spPr><p:txBody>{paras}</p:txBody></p:sp>"#
    )
}
