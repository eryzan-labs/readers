//! Turns runs of formatted text into eldoc inline content.
//!
//! Word and PowerPoint split text into runs whenever formatting changes, and
//! often when it does not. Runs are collected first and merged afterwards, so
//! `**a****b**` comes out as `**ab**`.

use eldoc::Inline;

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

#[derive(Debug)]
enum Piece {
    Text(String, Style),
    Break,
}

#[derive(Debug, Default)]
pub(crate) struct Runs {
    pieces: Vec<Piece>,
}

impl Runs {
    pub fn text(&mut self, text: &str, style: &Style) {
        if text.is_empty() {
            return;
        }
        if let Some(Piece::Text(last, last_style)) = self.pieces.last_mut()
            && last_style == style
        {
            last.push_str(text);
            return;
        }
        self.pieces
            .push(Piece::Text(text.to_owned(), style.clone()));
    }

    pub fn line_break(&mut self) {
        self.pieces.push(Piece::Break);
    }

    pub fn is_blank(&self) -> bool {
        self.pieces.iter().all(|p| match p {
            Piece::Text(t, _) => t.trim().is_empty(),
            Piece::Break => true,
        })
    }

    /// Plain text of all runs, with line breaks as `\n`.
    pub fn plain(&self) -> String {
        self.pieces
            .iter()
            .map(|p| match p {
                Piece::Text(t, _) => t.as_str(),
                Piece::Break => "\n",
            })
            .collect()
    }

    /// The runs as inline content, trimmed at both ends.
    pub fn finish(mut self) -> Vec<Inline> {
        trim(&mut self.pieces);
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.pieces.len() {
            match &self.pieces[i] {
                Piece::Break => {
                    out.push(Inline::LineBreak);
                    i += 1;
                }
                Piece::Text(_, style) => match &style.link {
                    Some(url) => {
                        // Consecutive runs with the same link become one link.
                        let url = url.clone();
                        let mut content = Vec::new();
                        while let Some(Piece::Text(text, s)) = self.pieces.get(i)
                            && s.link.as_deref() == Some(url.as_str())
                        {
                            styled(&mut content, text, s);
                            i += 1;
                        }
                        out.push(Inline::Link { content, url });
                    }
                    None => {
                        if let Piece::Text(text, s) = &self.pieces[i] {
                            styled(&mut out, text, s);
                        }
                        i += 1;
                    }
                },
            }
        }
        out
    }
}

/// Pushes text with its formatting. Spaces at the edges are kept outside the
/// formatting, so ` bold ` becomes ` **bold** ` rather than `** bold **`.
fn styled(out: &mut Vec<Inline>, text: &str, style: &Style) {
    if !(style.bold || style.italic || style.code) {
        push_text(out, text);
        return;
    }
    let core = text.trim();
    if core.is_empty() {
        push_text(out, text);
        return;
    }
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len();
    push_text(out, &text[..start]);
    let mut inline = if style.code {
        Inline::Code {
            code: core.to_owned(),
        }
    } else {
        Inline::text(core)
    };
    if style.italic && !style.code {
        inline = Inline::Emphasis {
            content: vec![inline],
        };
    }
    if style.bold && !style.code {
        inline = Inline::Strong {
            content: vec![inline],
        };
    }
    out.push(inline);
    push_text(out, &text[end..]);
}

fn push_text(out: &mut Vec<Inline>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text { text: last }) = out.last_mut() {
        last.push_str(text);
    } else {
        out.push(Inline::text(text));
    }
}

fn trim(pieces: &mut Vec<Piece>) {
    while matches!(pieces.first(), Some(Piece::Break)) {
        pieces.remove(0);
    }
    while matches!(pieces.last(), Some(Piece::Break)) {
        pieces.pop();
    }
    if let Some(Piece::Text(t, _)) = pieces.first_mut() {
        *t = t.trim_start().to_owned();
    }
    if let Some(Piece::Text(t, _)) = pieces.last_mut() {
        *t = t.trim_end().to_owned();
    }
    pieces.retain(|p| !matches!(p, Piece::Text(t, _) if t.is_empty()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> Style {
        Style {
            bold: true,
            ..Style::default()
        }
    }

    #[test]
    fn merges_runs_with_the_same_style() {
        let mut runs = Runs::default();
        runs.text("Hello ", &Style::default());
        runs.text("big", &bold());
        runs.text(" world", &bold());
        runs.text("!", &Style::default());
        assert_eq!(
            runs.finish(),
            vec![
                Inline::text("Hello "),
                Inline::Strong {
                    content: vec![Inline::text("big world")]
                },
                Inline::text("!"),
            ]
        );
    }

    #[test]
    fn keeps_edge_spaces_outside_formatting() {
        let mut runs = Runs::default();
        runs.text("a", &Style::default());
        runs.text(" b ", &bold());
        runs.text("c", &Style::default());
        assert_eq!(
            runs.finish(),
            vec![
                Inline::text("a "),
                Inline::Strong {
                    content: vec![Inline::text("b")]
                },
                Inline::text(" c"),
            ]
        );
    }

    #[test]
    fn joins_link_runs_and_trims() {
        let link = Style {
            link: Some("https://example.com".into()),
            ..Style::default()
        };
        let mut runs = Runs::default();
        runs.line_break();
        runs.text("  See ", &Style::default());
        runs.text("the ", &link);
        runs.text(
            "site",
            &Style {
                bold: true,
                ..link.clone()
            },
        );
        runs.line_break();
        assert_eq!(
            runs.finish(),
            vec![
                Inline::text("See "),
                Inline::Link {
                    url: "https://example.com".into(),
                    content: vec![
                        Inline::text("the "),
                        Inline::Strong {
                            content: vec![Inline::text("site")]
                        }
                    ],
                },
            ]
        );
    }
}
