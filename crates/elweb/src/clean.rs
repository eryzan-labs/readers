//! Recognising boilerplate: navigation, footers, banners, share buttons and
//! other content that is not part of the main text.

use scraper::ElementRef;

/// Elements that never hold main content.
const SKIP_TAGS: &[&str] = &[
    "script", "style", "noscript", "template", "iframe", "svg", "canvas", "form", "button",
    "input", "select", "textarea", "nav", "aside", "footer", "object", "embed", "dialog", "menu",
    "head", "link", "meta",
];

/// ARIA roles that mark page furniture.
const SKIP_ROLES: &[&str] = &[
    "navigation",
    "banner",
    "contentinfo",
    "complementary",
    "search",
    "dialog",
    "alertdialog",
    "menu",
    "menubar",
];

/// Class or id words that always mark boilerplate.
const STRONG_NEGATIVE: &[&str] = &[
    "comment",
    "share",
    "sharing",
    "social",
    "related",
    "cookie",
    "consent",
    "gdpr",
    "newsletter",
    "subscribe",
    "advert",
    "sponsor",
    "promo",
    "breadcrumb",
    "byline",
    "dateline",
    "disqus",
    "outbrain",
    "taboola",
];

/// Class or id words that mark boilerplate unless a positive word is also present.
const WEAK_NEGATIVE: &[&str] = &[
    "nav",
    "menu",
    "footer",
    "sidebar",
    "widget",
    "banner",
    "popup",
    "modal",
    "masthead",
    "pagination",
    "pager",
    "toolbar",
    "print",
    "tags",
    "recommend",
    "skip",
];

/// Class or id words that suggest main content.
const POSITIVE: &[&str] = &[
    "article", "content", "entry", "post", "main", "body", "text", "story", "blog", "prose",
    "markdown",
];

/// Lower-case words from an element's `class` and `id` attributes.
fn words(el: ElementRef) -> Vec<String> {
    let mut s = String::new();
    for attr in ["class", "id"] {
        if let Some(v) = el.value().attr(attr) {
            s.push(' ');
            s.push_str(v);
        }
    }
    s.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn matches_any(words: &[String], list: &[&str]) -> bool {
    words
        .iter()
        .any(|w| list.iter().any(|item| w.starts_with(item)))
}

fn is_ad_word(words: &[String]) -> bool {
    words
        .iter()
        .any(|w| matches!(w.as_str(), "ad" | "ads" | "adsense" | "advertisement"))
}

/// Score adjustment from class and id names: positive for content, negative for furniture.
pub(crate) fn class_weight(el: ElementRef) -> f32 {
    let w = words(el);
    let mut weight = 0.0;
    if matches_any(&w, POSITIVE) {
        weight += 25.0;
    }
    if matches_any(&w, STRONG_NEGATIVE) || matches_any(&w, WEAK_NEGATIVE) || is_ad_word(&w) {
        weight -= 25.0;
    }
    weight
}

fn is_hidden(el: ElementRef) -> bool {
    let e = el.value();
    if e.attr("hidden").is_some() || e.attr("aria-hidden") == Some("true") {
        return true;
    }
    e.attr("style").is_some_and(|style| {
        let style: String = style
            .to_ascii_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        style.contains("display:none") || style.contains("visibility:hidden")
    })
}

/// True when the element and everything inside it should be left out.
pub(crate) fn is_boilerplate(el: ElementRef) -> bool {
    let e = el.value();
    let name = e.name();
    if SKIP_TAGS.contains(&name) || is_hidden(el) {
        return true;
    }
    if e.attr("role")
        .is_some_and(|r| SKIP_ROLES.contains(&r.to_ascii_lowercase().as_str()))
    {
        return true;
    }
    // A page header is furniture, but an article's own header holds its title.
    if name == "header" && !has_descendant(el, &["h1", "h2"]) {
        return true;
    }
    let w = words(el);
    if matches_any(&w, STRONG_NEGATIVE) || is_ad_word(&w) {
        return true;
    }
    matches_any(&w, WEAK_NEGATIVE) && !matches_any(&w, POSITIVE)
}

/// True when the element contains any element with one of the given tag names.
pub(crate) fn has_descendant(el: ElementRef, names: &[&str]) -> bool {
    el.descendants()
        .filter_map(ElementRef::wrap)
        .skip(1)
        .any(|d| names.contains(&d.value().name()))
}
