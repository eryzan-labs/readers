//! What elpdf takes from each PDF page: characters with their positions and
//! fonts, and how much of the page is covered by pictures. Coordinates are in
//! points, with y growing downwards from the top of the page.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GlyphStyle {
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Glyph {
    pub c: char,
    /// Position in the page's content order.
    pub index: usize,
    pub x0: f32,
    pub x1: f32,
    pub top: f32,
    pub bottom: f32,
    /// Font size in points.
    pub size: f32,
    pub style: GlyphStyle,
}

impl Glyph {
    pub fn center_y(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }

    pub fn height(&self) -> f32 {
        (self.bottom - self.top).max(0.1)
    }

    pub fn is_space(&self) -> bool {
        self.c.is_whitespace()
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Page {
    /// Page number, from 1.
    pub number: u32,
    pub height: f32,
    /// Horizontal characters, in content order.
    pub glyphs: Vec<Glyph>,
    /// Share of the page area covered by pictures, from 0 to 1.
    pub image_cover: f32,
    /// Characters running another way than most of the page's text, which
    /// elpdf leaves out.
    pub rotated: usize,
    /// Straight horizontal and vertical lines drawn on the page.
    pub rules: Vec<Rule>,
}

/// A drawn horizontal or vertical line, such as a table border.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rule {
    pub x0: f32,
    pub x1: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Rule {
    pub fn is_horizontal(&self) -> bool {
        self.x1 - self.x0 >= self.bottom - self.top
    }
}

#[cfg(test)]
pub(crate) mod build {
    //! Helpers that lay out text on a test page.

    use super::*;

    /// A line of text starting at `x`, with each character `size / 2` wide.
    pub fn text(x: f32, top: f32, size: f32, text: &str, style: GlyphStyle) -> Vec<Glyph> {
        let width = size / 2.0;
        text.chars()
            .enumerate()
            .map(|(i, c)| Glyph {
                c,
                index: (top * 1000.0) as usize + i,
                x0: x + i as f32 * width,
                x1: x + (i + 1) as f32 * width,
                top,
                bottom: top + size * 1.2,
                size,
                style,
            })
            .collect()
    }

    pub fn plain(x: f32, top: f32, size: f32, s: &str) -> Vec<Glyph> {
        text(x, top, size, s, GlyphStyle::default())
    }

    pub fn bold(x: f32, top: f32, size: f32, s: &str) -> Vec<Glyph> {
        text(
            x,
            top,
            size,
            s,
            GlyphStyle {
                bold: true,
                ..GlyphStyle::default()
            },
        )
    }

    pub fn page(number: u32, lines: Vec<Vec<Glyph>>) -> Page {
        Page {
            number,
            height: 792.0,
            glyphs: lines.into_iter().flatten().collect(),
            image_cover: 0.0,
            rotated: 0,
            rules: Vec::new(),
        }
    }
}
