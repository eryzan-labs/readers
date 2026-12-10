//! Finding the main content: score text blocks and give the points to the
//! elements that contain them. The container with the most real text, and
//! the fewest links, wins.

use std::collections::HashMap;

use scraper::ElementRef;
use scraper::node::Node;

use crate::clean::{class_weight, is_boilerplate, is_junk_container};
use crate::text::collapsed_len;

/// How many strong candidates must share an ancestor for it to be chosen.
const MIN_SHARED: usize = 3;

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

/// Returns the elements that most likely hold the page's main content, in
/// document order: the best container and any siblings that continue it.
pub(crate) fn find_content(body: ElementRef<'_>) -> Vec<ElementRef<'_>> {
    let mut scores: HashMap<_, (ElementRef, f32)> = HashMap::new();
    let mut scored = Vec::new();
    collect_scored(body, &mut scored);

    // Real prose under each element, counted once for the whole page.
    let mut prose: HashMap<_, usize> = HashMap::new();
    for piece in &scored {
        if piece.len >= MIN_PROSE && piece.links < 0.25 {
            for a in std::iter::once(piece.owner)
                .chain(piece.owner.ancestors().filter_map(ElementRef::wrap))
            {
                *prose.entry(a.id()).or_default() += piece.len;
            }
        }
    }
    let prose_len = |el: ElementRef| prose.get(&el.id()).copied().unwrap_or(0);

    for piece in scored {
        if piece.len < MIN_TEXT {
            continue;
        }
        let points = 1.0 + piece.commas as f32 + (piece.len as f32 / 100.0).min(3.0);

        let mut ancestor = Some(piece.owner);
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

    let mut ranked: Vec<(ElementRef, f32)> = scores
        .values()
        .map(|(el, score)| (*el, score * (1.0 - link_density(*el))))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    // A promising class name on a box with no real prose (a date line in an
    // "article-meta" box, say) should not beat the text itself.
    if let Some(pos) = ranked.iter().take(5).position(|(el, _)| prose_len(*el) > 0)
        && pos > 0
    {
        ranked.drain(..pos);
    }
    let Some(&(mut top, top_score)) = ranked.first() else {
        return vec![body];
    };

    // When several strong candidates share an ancestor, the article is that
    // ancestor: sites often split one story across several containers.
    let alternatives: Vec<ElementRef> = ranked
        .iter()
        .skip(1)
        .take(4)
        .filter(|(_, s)| *s >= top_score * 0.75)
        .map(|(el, _)| *el)
        .collect();
    if alternatives.len() >= MIN_SHARED {
        let mut ancestor = top.parent().and_then(ElementRef::wrap);
        while let Some(a) = ancestor {
            if a.id() == body.id() {
                break;
            }
            let shared = alternatives
                .iter()
                .filter(|alt| is_ancestor(a, **alt))
                .count();
            if shared >= MIN_SHARED {
                top = a;
                break;
            }
            ancestor = a.parent().and_then(ElementRef::wrap);
        }
    }

    // A wrapper with nothing else in it adds nothing; look at its parent.
    while let Some(parent) = top.parent().and_then(ElementRef::wrap) {
        if parent.id() == body.id() || parent.children().filter_map(ElementRef::wrap).count() != 1 {
            break;
        }
        top = parent;
    }

    // Some sites put each paragraph in its own small box, so no single box
    // scores well. Climb while an ancestor holds clearly more real prose.
    // Wrappers that add no prose are climbed too, so that sibling blocks
    // of the article are found at the right level.
    let mut prose_here = prose_len(top);
    let mut ancestor = top.parent().and_then(ElementRef::wrap);
    while let Some(a) = ancestor {
        if a.id() == body.id() || link_density(a) > 0.35 {
            break;
        }
        let a_prose = prose_len(a);
        if (a_prose == prose_here && link_density(a) < 0.1)
            || a_prose as f32 >= prose_here as f32 * CLIMB_RATIO
        {
            top = a;
            prose_here = a_prose;
        } else {
            break;
        }
        ancestor = a.parent().and_then(ElementRef::wrap);
    }

    with_siblings(top, top_score, &scores)
}

/// How much more prose an ancestor must hold to replace the chosen container.
const CLIMB_RATIO: f32 = 1.6;

/// Minimum length of a block counted as prose when comparing containers.
const MIN_PROSE: usize = 60;

/// The top candidate plus siblings that look like part of the same article,
/// in document order.
fn with_siblings<'a>(
    top: ElementRef<'a>,
    top_score: f32,
    scores: &HashMap<ego_tree::NodeId, (ElementRef<'a>, f32)>,
) -> Vec<ElementRef<'a>> {
    let Some(parent) = top.parent().and_then(ElementRef::wrap) else {
        return vec![top];
    };
    let threshold = (top_score * 0.2).max(10.0);
    let top_class = top.value().attr("class").filter(|c| !c.is_empty());

    let siblings: Vec<ElementRef> = parent.children().filter_map(ElementRef::wrap).collect();
    let mut keep: Vec<bool> = siblings
        .iter()
        .map(|sib| {
            if sib.id() == top.id() {
                return true;
            }
            if is_boilerplate(*sib) || is_junk_container(*sib) {
                return false;
            }
            let mut score = scores.get(&sib.id()).map_or(0.0, |(_, s)| *s);
            if top_class.is_some() && sib.value().attr("class") == top_class {
                score += top_score * 0.2;
            }
            if score >= threshold {
                return true;
            }
            if sib.value().name() == "p" {
                let len = collapsed_len(*sib);
                let links = link_density(*sib);
                let text: String = sib.text().collect();
                let sentence = text.contains(". ") || text.trim_end().ends_with('.');
                return (len > 80 && links < 0.25) || (len > 0 && links == 0.0 && sentence);
            }
            false
        })
        .collect();

    // Keep a heading that introduces a kept block.
    for i in 0..siblings.len().saturating_sub(1) {
        let name = siblings[i].value().name();
        if !keep[i] && keep[i + 1] && matches!(name, "h2" | "h3" | "h4" | "h5" | "h6") {
            keep[i] = true;
        }
    }

    siblings
        .into_iter()
        .zip(keep)
        .filter_map(|(sib, k)| k.then_some(sib))
        .collect()
}

fn is_ancestor(ancestor: ElementRef, el: ElementRef) -> bool {
    el.ancestors().any(|a| a.id() == ancestor.id())
}

/// A run of text to score, and the element that receives its points first.
struct Piece<'a> {
    owner: ElementRef<'a>,
    len: usize,
    commas: usize,
    links: f32,
}

fn count_commas(text: &str) -> usize {
    text.chars()
        .filter(|c| matches!(c, ',' | '،' | '，'))
        .count()
}

/// Collects text to score, skipping boilerplate. Paragraph-like elements
/// give their points to their parent. Loose text sitting directly in a
/// container (not wrapped in `<p>`) counts as a paragraph of that container.
fn collect_scored<'a>(el: ElementRef<'a>, out: &mut Vec<Piece<'a>>) {
    let mut loose = String::new();
    for child in el.children() {
        match child.value() {
            Node::Text(text) => loose.push_str(text),
            Node::Element(_) => {
                let Some(child) = ElementRef::wrap(child) else {
                    continue;
                };
                if is_boilerplate(child) {
                    continue;
                }
                let name = child.value().name();
                let text_only_div = (name == "div" || name == "section") && !has_block_child(child);
                if SCORED.contains(&name) || text_only_div {
                    if let Some(parent) = child.parent().and_then(ElementRef::wrap) {
                        let text: String = child.text().collect();
                        out.push(Piece {
                            owner: parent,
                            len: collapsed_len(child),
                            commas: count_commas(&text),
                            links: link_density(child),
                        });
                    }
                } else if BLOCK_CHILDREN.contains(&name) || has_block_child(child) {
                    collect_scored(child, out);
                } else {
                    loose.extend(child.text());
                }
            }
            _ => {}
        }
    }
    let len = crate::text::collapse(&loose).chars().count();
    if len > 0 && has_block_child(el) {
        out.push(Piece {
            owner: el,
            len,
            commas: count_commas(&loose),
            links: 0.0,
        });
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
