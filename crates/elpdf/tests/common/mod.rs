//! Builds small PDFs in memory for the tests.
//!
//! Tests that read PDFs need the PDFium library. They run when the
//! `ELPDF_PDFIUM` environment variable names it, and are skipped otherwise.

#![allow(dead_code)]

/// Text placed on a page: x and y from the bottom left, in points.
pub struct Text<'a> {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub bold: bool,
    /// Invisible Courier text, as OCR software lays over a scan.
    pub hidden: bool,
    pub text: &'a str,
}

pub fn t(x: f32, y: f32, size: f32, text: &str) -> Text<'_> {
    Text {
        x,
        y,
        size,
        bold: false,
        hidden: false,
        text,
    }
}

/// Invisible Courier text, as OCR software lays over a scan.
pub fn h(x: f32, y: f32, size: f32, text: &str) -> Text<'_> {
    Text {
        hidden: true,
        ..t(x, y, size, text)
    }
}

pub fn b(x: f32, y: f32, size: f32, text: &str) -> Text<'_> {
    Text {
        x,
        y,
        size,
        bold: true,
        hidden: false,
        text,
    }
}

/// True when the PDFium library is available to the tests.
pub fn pdfium() -> bool {
    let found = std::env::var_os("ELPDF_PDFIUM").is_some();
    if !found {
        eprintln!("skipped: set ELPDF_PDFIUM to the PDFium library to run this test");
    }
    found
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
        // WinAnsi codes, written as octal escapes.
        .replace('•', "\\225")
        .replace('–', "\\226")
}

/// A PDF with one US Letter page per entry, and an optional title.
pub fn pdf(pages: &[Vec<Text>], title: Option<&str>) -> Vec<u8> {
    let pages: Vec<(&[Text], &[[f32; 4]])> =
        pages.iter().map(|p| (p.as_slice(), &[][..])).collect();
    pdf_with_lines(&pages, title)
}

/// Like `pdf`, with straight lines drawn on each page, each given as
/// `[x0, y0, x1, y1]` from the bottom left.
pub fn pdf_with_lines(pages: &[(&[Text], &[[f32; 4]])], title: Option<&str>) -> Vec<u8> {
    build(pages, title, None, &[])
}

/// A one-page PDF whose content is laid out on a landscape page (792 by
/// 612 points) and printed sideways on a portrait page, reading upwards.
pub fn pdf_sideways(page: &[Text]) -> Vec<u8> {
    build(&[(page, &[][..])], None, Some("0 1 -1 0 612 0"), &[])
}

/// A page whose content is turned by a few degrees about its centre, as on
/// a crooked scan.
pub fn pdf_tilted(page: &[Text], degrees: f32) -> Vec<u8> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (cx, cy) = (306.0, 396.0);
    let matrix = format!(
        "{cos} {sin} {} {cos} {} {}",
        -sin,
        cx - cx * cos + cy * sin,
        cy - cx * sin - cy * cos
    );
    build(&[(page, &[][..])], None, Some(&matrix), &[])
}

/// Like `pdf`, with bookmarks: `(title, depth, page index)`, in order.
pub fn pdf_with_outline(pages: &[Vec<Text>], outline: &[(&str, u8, usize)]) -> Vec<u8> {
    let pages: Vec<(&[Text], &[[f32; 4]])> =
        pages.iter().map(|p| (p.as_slice(), &[][..])).collect();
    build(&pages, None, None, outline)
}

fn build(
    pages: &[(&[Text], &[[f32; 4]])],
    title: Option<&str>,
    matrix: Option<&str>,
    outline: &[(&str, u8, usize)],
) -> Vec<u8> {
    let mut objects: Vec<String> = Vec::new();
    // 1 catalog, 2 pages, 3 regular font, 4 bold font, 5 info, 6 Courier,
    // then a page and its content for each page.
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 7 + i * 2))
        .collect();
    let outline_root = 7 + pages.len() * 2;
    objects.push(if outline.is_empty() {
        "<< /Type /Catalog /Pages 2 0 R >>".into()
    } else {
        format!("<< /Type /Catalog /Pages 2 0 R /Outlines {outline_root} 0 R >>")
    });
    objects.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        pages.len()
    ));
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    );
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .into(),
    );
    objects.push(match title {
        Some(t) => format!(
            "<< /Title ({}) /Author (Asha Rao) /CreationDate (D:20260305120000Z) >>",
            escape(t)
        ),
        None => "<< >>".into(),
    });
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".into(),
    );
    for (i, (page, lines)) in pages.iter().enumerate() {
        let drawn: String = lines
            .iter()
            .map(|[x0, y0, x1, y1]| format!("0.5 w {x0} {y0} m {x1} {y1} l S\n"))
            .collect();
        let content: String = page
            .iter()
            .map(|t| {
                format!(
                    "BT {}/{} {} Tf {} {} Td ({}) Tj ET\n",
                    if t.hidden { "3 Tr " } else { "" },
                    if t.hidden {
                        "F3"
                    } else if t.bold {
                        "F2"
                    } else {
                        "F1"
                    },
                    t.size,
                    t.x,
                    t.y,
                    escape(t.text)
                )
            })
            .collect::<String>()
            + &drawn;
        let content = match matrix {
            Some(m) => format!("q {m} cm\n{content}Q\n"),
            None => content,
        };
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 6 0 R >> >> /Contents {} 0 R >>",
            8 + i * 2
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            content
        ));
    }

    if !outline.is_empty() {
        // Each item's parent is the nearest earlier item one level up.
        let id = |i: usize| outline_root + 1 + i;
        let parent: Vec<Option<usize>> = (0..outline.len())
            .map(|i| (0..i).rev().find(|&j| outline[j].1 + 1 == outline[i].1))
            .collect();
        let children = |p: Option<usize>| -> Vec<usize> {
            (0..outline.len()).filter(|&i| parent[i] == p).collect()
        };
        let top = children(None);
        objects.push(format!(
            "<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {} >>",
            id(top[0]),
            id(*top.last().unwrap()),
            outline.len()
        ));
        for (i, (title, _, page)) in outline.iter().enumerate() {
            let siblings = children(parent[i]);
            let at = siblings.iter().position(|&k| k == i).unwrap();
            let mut item = format!(
                "<< /Title ({}) /Parent {} 0 R /Dest [{} 0 R /Fit]",
                escape(title),
                parent[i].map_or(outline_root, id),
                7 + page * 2
            );
            if at > 0 {
                item += &format!(" /Prev {} 0 R", id(siblings[at - 1]));
            }
            if let Some(next) = siblings.get(at + 1) {
                item += &format!(" /Next {} 0 R", id(*next));
            }
            let kids = children(Some(i));
            if !kids.is_empty() {
                item += &format!(
                    " /First {} 0 R /Last {} 0 R /Count {}",
                    id(kids[0]),
                    id(*kids.last().unwrap()),
                    kids.len()
                );
            }
            objects.push(item + " >>");
        }
    }

    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{}\nendobj\n", i + 1, object).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 5 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    out
}
