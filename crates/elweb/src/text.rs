//! Small text helpers shared by the other modules.

use scraper::ElementRef;

/// Collapses every run of whitespace to one space and trims the ends.
pub(crate) fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Length in characters of an element's text after whitespace is collapsed.
pub(crate) fn collapsed_len(el: ElementRef) -> usize {
    let mut len = 0;
    let mut in_space = true;
    for part in el.text() {
        for ch in part.chars() {
            if ch.is_whitespace() {
                if !in_space {
                    len += 1;
                    in_space = true;
                }
            } else {
                len += 1;
                in_space = false;
            }
        }
    }
    if in_space && len > 0 { len - 1 } else { len }
}
