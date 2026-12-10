//! Finding the main content: score text blocks and give the points to the
//! elements that contain them. The container with the most real text, and
//! the fewest links, wins.

use std::collections::HashMap;

use scraper::ElementRef;
use scraper::node::Node;

use crate::clean::{class_weight, is_boilerplate};
use crate::text::collapsed_len;

/// Minimum length, in characters, of a text block that counts as content.
const MIN_TEXT: usize = 25;

/// Tags whose text is scored.
const SCORED: &[&str] = &["p", "pre", "td", "blockquote"];

/// Block-level tags; a `div` holding none of these is scored like a paragraph.
const BLOCK_CHILDREN: &[&str] = &[
    "p",
    "div",
    "section",
    "article",
    "table",
    "ul",
    "ol",
    "dl",
    "pre",
    "blockquote",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "figure",
];

/// Returns the element that most likely holds the page's main content.
pub(crate) fn find_root(body: ElementRef<'_>) -> ElementRef<'_> {
    let mut scores: HashMap<_, (ElementRef, f32)> = HashMap::new();
    let mut scored = Vec::new();
    collect_scored(body, &mut scored);

    for el in scored {
        let len = collapsed_len(el);
        if len < MIN_TEXT {
            continue;
        }
        let text: String = el.text().collect();
        let commas = text
            .chars()
            .filter(|c| matches!(c, ',' | '،' | '，'))
            .count();
        let points = 1.0 + commas as f32 + (len as f32 / 100.0).min(3.0);

        let mut ancestor = el.parent().and_then(ElementRef::wrap);
        for level in 0..3 {
            let Some(a) = ancestor else { break };
            let divider = match level {
                0 => 1.0,
                1 => 2.0,
                _ => level as f32 * 3.0,
            };
            scores.entry(a.id()).or_insert_with(|| (a, base_score(a))).1 += points / divider;
            if a.id() == body.id() {
                break;
            }
            ancestor = a.parent().and_then(ElementRef::wrap);
        }
    }

    let mut best: Option<(ElementRef, f32)> = None;
    for (el, score) in scores.values() {
        let final_score = score * (1.0 - link_density(*el));
        if best.is_none_or(|(_, s)| final_score > s) {
            best = Some((*el, final_score));
        }
    }
    let Some((top, top_score)) = best else {
        return body;
    };

    // Content is sometimes split across sibling containers. If a sibling also
    // scores well, use the shared parent instead.
    let threshold = (top_score * 0.2).max(10.0);
    let strong_sibling = scores.values().any(|(el, score)| {
        el.id() != top.id()
            && el.parent().map(|p| p.id()) == top.parent().map(|p| p.id())
            && score * (1.0 - link_density(*el)) >= threshold
    });
    if strong_sibling && let Some(parent) = top.parent().and_then(ElementRef::wrap) {
        return parent;
    }
    top
}

/// Collects elements whose text should be scored, skipping boilerplate.
fn collect_scored<'a>(el: ElementRef<'a>, out: &mut Vec<ElementRef<'a>>) {
    for child in el.children().filter_map(ElementRef::wrap) {
        if is_boilerplate(child) {
            continue;
        }
        let name = child.value().name();
        let text_only_div = (name == "div" || name == "section") && !has_block_child(child);
        if SCORED.contains(&name) || text_only_div {
            out.push(child);
        } else {
            collect_scored(child, out);
        }
    }
}

fn has_block_child(el: ElementRef) -> bool {
    el.children()
        .filter_map(ElementRef::wrap)
        .any(|c| BLOCK_CHILDREN.contains(&c.value().name()))
}

/// Starting score for a container, from its tag and its class and id names.
fn base_score(el: ElementRef) -> f32 {
    let tag = match el.value().name() {
        "article" | "main" => 10.0,
        "div" | "section" => 5.0,
        "pre" | "td" | "blockquote" => 3.0,
        "address" | "ol" | "ul" | "dl" | "dd" | "dt" | "li" | "form" => -3.0,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "th" => -5.0,
        _ => 0.0,
    };
    tag + class_weight(el)
}

/// Share of an element's text that sits inside links, from 0 to 1.
pub(crate) fn link_density(el: ElementRef) -> f32 {
    let total = collapsed_len(el);
    if total == 0 {
        return 0.0;
    }
    let mut linked = 0;
    for node in el.descendants() {
        if let Node::Element(e) = node.value()
            && e.name() == "a"
            && let Some(a) = ElementRef::wrap(node)
        {
            linked += collapsed_len(a);
        }
    }
    (linked as f32 / total as f32).min(1.0)
}
