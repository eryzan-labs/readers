//! Loading PDFium and reading pages through it.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use pdfium_render::prelude::*;

use crate::page::{Glyph, GlyphStyle, Page, Rule};
use crate::{Error, Options};

/// Environment variable naming the PDFium library file, or its folder.
pub const LIBRARY_VAR: &str = "ELPDF_PDFIUM";

static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();
static CHOSEN: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Chooses the PDFium library file to load. Must be called before the first
/// PDF is read.
pub fn set_library(path: impl Into<PathBuf>) -> Result<(), Error> {
    if PDFIUM.get().is_some() {
        return Err(Error::Library(
            "PDFium is already loaded; choose the library before reading".into(),
        ));
    }
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.into());
    Ok(())
}

fn pdfium() -> Result<&'static Pdfium, Error> {
    PDFIUM
        .get_or_init(load)
        .as_ref()
        .map_err(|e| Error::Library(e.clone()))
}

/// The places PDFium is looked for, in order.
fn candidates() -> Vec<PathBuf> {
    let name = Pdfium::pdfium_platform_library_name();
    let at = |dir: &Path| dir.join(&name);
    let mut out = Vec::new();
    if let Some(path) = CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return vec![if path.is_dir() { at(&path) } else { path }];
    }
    if let Some(value) = std::env::var_os(LIBRARY_VAR) {
        let path = PathBuf::from(value);
        return vec![if path.is_dir() { at(&path) } else { path }];
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        out.push(at(&dir));
        out.push(at(&dir.join("lib")));
        if let Some(up) = dir.parent() {
            out.push(at(&up.join("lib")));
        }
    }
    out.push(at(Path::new(".")));
    out
}

fn load() -> Result<Pdfium, String> {
    let mut tried = Vec::new();
    for path in candidates() {
        if !path.is_file() {
            tried.push(path.display().to_string());
            continue;
        }
        return Pdfium::bind_to_library(&path)
            .map(Pdfium::new)
            .map_err(|e| format!("could not load {}: {e}", path.display()));
    }
    if CHOSEN.lock().map(|c| c.is_none()).unwrap_or(true) && std::env::var_os(LIBRARY_VAR).is_none()
    {
        if let Ok(bindings) = Pdfium::bind_to_system_library() {
            return Ok(Pdfium::new(bindings));
        }
        tried.push("the system library path".into());
    }
    Err(format!(
        "PDFium library not found (looked in: {}). Download it from \
         https://github.com/bblanchon/pdfium-binaries and set {LIBRARY_VAR} to its path",
        tried.join(", ")
    ))
}

/// What the document says about itself.
#[derive(Debug, Default)]
pub(crate) struct Info {
    pub title: Option<String>,
    pub author: Option<String>,
    pub created: Option<String>,
}

/// Reads the pages of a PDF, as selected by the options.
pub(crate) fn read(bytes: &[u8], options: &Options) -> Result<(Info, Vec<Page>), Error> {
    let pdfium = pdfium()?;
    let doc = pdfium
        .load_pdf_from_byte_slice(bytes, options.password.as_deref())
        .map_err(open_error)?;

    let meta = doc.metadata();
    let tag = |t| {
        meta.get(t)
            .map(|v| v.value().trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let pages = doc.pages();
    let info = Info {
        title: tag(PdfDocumentMetadataTagType::Title),
        author: tag(PdfDocumentMetadataTagType::Author),
        created: tag(PdfDocumentMetadataTagType::CreationDate).and_then(|d| pdf_date(&d)),
    };

    let mut out = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let number = index as u32 + 1;
        if !options.wants(number) {
            continue;
        }
        out.push(read_page(&page, number).map_err(|e| Error::Pdf(format!("page {number}: {e}")))?);
    }
    Ok((info, out))
}

fn open_error(e: PdfiumError) -> Error {
    match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            Error::Password
        }
        PdfiumError::PdfiumLibraryInternalError(
            PdfiumInternalError::FormatError | PdfiumInternalError::FileError,
        ) => Error::NotPdf,
        other => Error::Pdf(other.to_string()),
    }
}

fn read_page(page: &PdfPage, number: u32) -> Result<Page, PdfiumError> {
    let width = page.width().value;
    let height = page.height().value;
    let mut glyphs = Vec::new();
    let mut misplaced = Vec::new();
    // Characters that PDFium found a word break before.
    let mut space_before = std::collections::HashSet::new();
    let mut rotated = 0;

    let text = page.text()?;
    for ch in text.chars().iter() {
        let Some(c) = ch.unicode_char() else { continue };
        // PDFium marks a hyphen at a line end with U+0002.
        let c = match c {
            '\u{2}' | '\u{ad}' => '-',
            c => c,
        };
        if c.is_control() || c == '\u{fffe}' || c == '\u{feff}' {
            continue;
        }
        // PDFium adds spaces and line ends of its own; spacing is worked out
        // from positions instead.
        if ch.is_generated().unwrap_or(false) {
            if c == ' ' {
                space_before.insert(glyphs.len());
            }
            continue;
        }
        let angle = ch.angle_degrees().unwrap_or(0.0).rem_euclid(360.0);
        if angle > 1.0 && angle < 359.0 {
            rotated += 1;
            continue;
        }
        let Ok(rect) = ch.loose_bounds() else {
            continue;
        };
        let size = ch.scaled_font_size().value;
        // Some ligature parts come with boxes far off the page.
        let off_page = rect.left().value < -2.0
            || rect.right().value > width + 2.0
            || rect.bottom().value < -2.0
            || rect.top().value > height + 2.0
            || rect.top().value - rect.bottom().value > 3.0 * size.max(1.0);
        let name = ch.font_name();
        // Picture fonts draw bullets with letters ("l", "u", "n").
        let c = if c.is_ascii_graphic()
            && ["Wingdings", "Webdings", "Dingbats", "ZapfDingbats"]
                .iter()
                .any(|f| name.contains(f))
        {
            '•'
        } else {
            c
        };
        let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
        let weight = match ch.font_weight() {
            Some(PdfFontWeight::Weight600)
            | Some(PdfFontWeight::Weight700Bold)
            | Some(PdfFontWeight::Weight800)
            | Some(PdfFontWeight::Weight900) => true,
            Some(PdfFontWeight::Custom(w)) => w >= 600,
            _ => false,
        };
        let style = GlyphStyle {
            bold: weight
                || ch.font_is_bold_reenforced()
                || has(&["Bold", "Black", "Heavy", "Semibold", "SemiBold", "Demi"]),
            italic: ch.font_is_italic() || has(&["Italic", "Oblique"]),
            mono: ch.font_is_fixed_pitch() || has(&["Mono", "Courier", "Consol", "Menlo"]),
        };
        glyphs.push(Glyph {
            c,
            index: ch.index(),
            x0: rect.left().value,
            x1: rect.right().value,
            top: height - rect.top().value,
            bottom: height - rect.bottom().value,
            size,
            style,
        });
        if off_page {
            misplaced.push(glyphs.len() - 1);
        }
    }

    place_between_neighbours(&mut glyphs, &misplaced, &space_before);

    let mut cover = 0.0;
    let mut rules = Vec::new();
    for object in page.objects().iter() {
        cover += image_area(&object);
        path_rules(&object, width, height, &mut rules);
    }
    let area = (width * height).max(1.0);
    Ok(Page {
        number,
        height,
        glyphs,
        image_cover: (cover / area).min(1.0),
        rotated,
        rules,
    })
}

/// Moves characters with broken boxes between the characters before and
/// after them in content order, or drops them when there are none.
fn place_between_neighbours(
    glyphs: &mut Vec<Glyph>,
    misplaced: &[usize],
    space_before: &std::collections::HashSet<usize>,
) {
    if misplaced.is_empty() {
        return;
    }
    let bad: std::collections::HashSet<usize> = misplaced.iter().copied().collect();
    let mut keep = vec![true; glyphs.len()];
    let mut i = 0;
    while i < glyphs.len() {
        if !bad.contains(&i) {
            i += 1;
            continue;
        }
        let start = i;
        while i < glyphs.len() && bad.contains(&i) {
            i += 1;
        }
        let run = start..i;
        let prev = (0..start)
            .rev()
            .find(|j| !bad.contains(j) && !glyphs[*j].is_space());
        let next = (i..glyphs.len()).find(|j| !bad.contains(j) && !glyphs[*j].is_space());
        let Some(p) = prev else {
            run.for_each(|j| keep[j] = false);
            continue;
        };
        let (mut left, mut right) = match next {
            Some(n)
                if (glyphs[n].center_y() - glyphs[p].center_y()).abs()
                    < glyphs[p].height() / 2.0
                    && glyphs[n].x0 > glyphs[p].x1 =>
            {
                (glyphs[p].x1, glyphs[n].x0)
            }
            _ => {
                let w = glyphs[p].size * 0.5 * run.len() as f32;
                (glyphs[p].x1, glyphs[p].x1 + w)
            }
        };
        // Keep word breaks on either side.
        let gap = 0.3 * glyphs[p].size;
        if space_before.contains(&start) && right - left > 2.0 * gap {
            left += gap;
        }
        if next.is_some_and(|n| space_before.contains(&n)) && right - left > 2.0 * gap {
            right -= gap;
        }
        let step = (right - left) / run.len() as f32;
        let (top, bottom) = (glyphs[p].top, glyphs[p].bottom);
        for (k, j) in run.enumerate() {
            let g = &mut glyphs[j];
            g.x0 = left + k as f32 * step;
            g.x1 = g.x0 + step;
            g.top = top;
            g.bottom = bottom;
        }
    }
    let mut k = 0;
    glyphs.retain(|_| {
        k += 1;
        keep[k - 1]
    });
}

/// Horizontal and vertical edges of a drawn path, such as table borders and
/// cell boxes. Curves, slanted edges and boxes as large as the page are left
/// out.
fn path_rules(object: &PdfPageObject, width: f32, height: f32, out: &mut Vec<Rule>) {
    let Some(path) = object.as_path_object() else {
        return;
    };
    let filled = path
        .fill_mode()
        .is_ok_and(|mode| mode != PdfPathFillMode::None);
    if !filled && !path.is_stroked().unwrap_or(false) {
        return;
    }
    if let Ok(b) = object.bounds() {
        let (w, h) = (
            (b.right().value - b.left().value).abs(),
            (b.top().value - b.bottom().value).abs(),
        );
        if w > 0.9 * width && h > 0.9 * height {
            return;
        }
    }
    let Ok(matrix) = path.matrix() else { return };
    let segments = path.segments().transform(matrix);
    let mut edge = |a: (f32, f32), b: (f32, f32)| {
        // Only the part on the page.
        let clamp = |p: (f32, f32)| (p.0.clamp(0.0, width), p.1.clamp(0.0, height));
        let off = |v: f32, max: f32| !(-1.0..=max + 1.0).contains(&v);
        if (off(a.0, width) && off(b.0, width) && (a.0 < 0.0) == (b.0 < 0.0))
            || (off(a.1, height) && off(b.1, height) && (a.1 < 0.0) == (b.1 < 0.0))
        {
            return;
        }
        let (a, b) = (clamp(a), clamp(b));
        let (dx, dy) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
        if (dy < 1.0 && dx > 2.0) || (dx < 1.0 && dy > 2.0) {
            out.push(Rule {
                x0: a.0.min(b.0),
                x1: a.0.max(b.0),
                top: height - a.1.max(b.1),
                bottom: height - a.1.min(b.1),
            });
        }
    };
    let mut start: Option<(f32, f32)> = None;
    let mut last: Option<(f32, f32)> = None;
    for segment in segments.iter() {
        let point = (segment.x().value, segment.y().value);
        match segment.segment_type() {
            PdfPathSegmentType::MoveTo => start = Some(point),
            PdfPathSegmentType::LineTo => {
                if let Some(from) = last {
                    edge(from, point);
                }
            }
            _ => {}
        }
        last = Some(point);
        if segment.is_close() {
            if let Some(s) = start {
                edge(point, s);
            }
            last = start;
        }
    }
}

/// Area covered by pictures in a page object, looking one level into forms.
fn image_area(object: &PdfPageObject) -> f32 {
    match object.object_type() {
        PdfPageObjectType::Image => object
            .bounds()
            .map(|b| {
                (b.right().value - b.left().value).abs() * (b.top().value - b.bottom().value).abs()
            })
            .unwrap_or(0.0),
        PdfPageObjectType::XObjectForm => object
            .as_x_object_form_object()
            .map(|form| {
                form.iter()
                    .filter(|o| o.object_type() == PdfPageObjectType::Image)
                    .map(|o| image_area(&o))
                    .sum()
            })
            .unwrap_or(0.0),
        _ => 0.0,
    }
}

/// `D:20240305141500+01'00'` to `2024-03-05`.
fn pdf_date(raw: &str) -> Option<String> {
    let digits: String = raw
        .trim_start_matches("D:")
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if digits.len() < 4 {
        return None;
    }
    let year = &digits[..4];
    match (digits.get(4..6), digits.get(6..8)) {
        (Some(m), Some(d)) if m != "00" && d != "00" => Some(format!("{year}-{m}-{d}")),
        (Some(m), None) if m != "00" => Some(format!("{year}-{m}")),
        _ => Some(year.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::pdf_date;

    #[test]
    fn dates() {
        assert_eq!(
            pdf_date("D:20240305141500+01'00'").as_deref(),
            Some("2024-03-05")
        );
        assert_eq!(pdf_date("D:2024").as_deref(), Some("2024"));
        assert_eq!(pdf_date("garbage"), None);
    }
}
