//! Recognising boilerplate: navigation, footers, banners, share buttons and
//! other content that is not part of the main text.

use scraper::ElementRef;

/// Elements that never hold main content.
const SKIP_TAGS: &[&str] = &[
    "script", "style", "noscript", "template", "iframe", "svg", "canvas", "button", "input",
    "select", "textarea", "nav", "aside", "footer", "object", "embed", "dialog", "menu", "head",
    "link", "meta",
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
    "trending",
    "readmore",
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
    "toolbar",
    "print",
    "tags",
    "recommend",
    "skip",
    "caption",
    "credit",
    "gallery",
    "carousel",
    "slideshow",
    "timestamp",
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

/// Class or id words that mark boilerplate only as whole words.
const EXACT_NEGATIVE: &[&str] = &[
    "pager",
    "pagination",
    "pages",
    "paging",
    "meta",
    "date",
    "time",
    "author",
    "authors",
    "published",
    "updated",
];

/// Words that mark comment sections. These are removed even when they hold
/// a lot of text, because comments are text-heavy by nature.
const COMMENT_WORDS: &[&str] = &["comment", "disqus"];

/// Tags whose meaning outranks any class name.
const CONTENT_TAGS: &[&str] = &["html", "body", "main", "article"];

/// Paragraphs of at least this many characters count as real prose.
const PROSE_CHARS: usize = 80;

/// An element with this many prose paragraphs is kept whatever its class says.
const PROSE_PARAGRAPHS: usize = 3;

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
    if CONTENT_TAGS.contains(&name) {
        return false;
    }
    // Some sites wrap the whole page in a form; only small forms are furniture.
    if name == "form" {
        return !holds_prose(el);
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
    if matches_any(&w, COMMENT_WORDS) {
        return true;
    }
    let negative = matches_any(&w, STRONG_NEGATIVE)
        || is_ad_word(&w)
        || w.iter().any(|word| EXACT_NEGATIVE.contains(&word.as_str()))
        || (matches_any(&w, WEAK_NEGATIVE) && !matches_any(&w, POSITIVE));
    // Class names are hints. A wrapper that holds real prose is content,
    // whatever it is called (`has-sidebar`, `page-ad-margins`, `widget-wrap`).
    negative && !holds_prose(el)
}

/// True when the element contains several paragraphs of real prose: long
/// `<p>` elements, or a long run of plain text with few links (posts written
/// with `<br>` instead of paragraphs).
fn holds_prose(el: ElementRef) -> bool {
    let paragraphs = el
        .descendants()
        .filter_map(ElementRef::wrap)
        .filter(|d| d.value().name() == "p")
        .filter(|p| crate::text::collapsed_len(*p) >= PROSE_CHARS)
        .take(PROSE_PARAGRAPHS)
        .count();
    paragraphs >= PROSE_PARAGRAPHS
        || (crate::text::collapsed_len(el) >= PROSE_CHARS * PROSE_PARAGRAPHS
            && crate::score::link_density(el) < 0.25
            && sentences(el) >= PROSE_PARAGRAPHS)
}

/// Counts sentence ends in the element's text.
fn sentences(el: ElementRef) -> usize {
    let text: String = el.text().collect();
    text.matches(['.', '!', '?', '。']).count()
}

/// True when the element contains any element with one of the given tag names.
pub(crate) fn has_descendant(el: ElementRef, names: &[&str]) -> bool {
    el.descendants()
        .filter_map(ElementRef::wrap)
        .skip(1)
        .any(|d| names.contains(&d.value().name()))
}

/// Containers checked for leftover furniture inside the main content.
const CONTAINERS: &[&str] = &["div", "section", "ul", "ol", "table", "form", "fieldset"];

/// True for a container inside the main content that looks like furniture
/// rather than text: link lists, galleries, forms, embeds and tiny fragments.
/// Adapted from the "clean conditionally" step of Readability.
pub(crate) fn is_junk_container(el: ElementRef) -> bool {
    let name = el.value().name();
    // A container holding real prose is part of the article, however many
    // links sit beside it (a page wrapper with a big menu, for example).
    if !CONTAINERS.contains(&name) || holds_prose(el) {
        return false;
    }
    let text: String = el.text().collect();
    if text
        .chars()
        .filter(|c| matches!(c, ',' | '،' | '，'))
        .count()
        >= 10
    {
        return false;
    }
    let count = |tags: &[&str]| {
        el.descendants()
            .filter_map(ElementRef::wrap)
            .filter(|d| tags.contains(&d.value().name()))
            .count()
    };
    let paragraphs = count(&["p"]);
    let images = count(&["img"]);
    let inputs = count(&["input", "select", "textarea", "button"]);
    let embeds = count(&["iframe", "video", "object", "embed"]);
    let len = crate::text::collapsed_len(el);
    let links = crate::score::link_density(el);
    let weight = class_weight(el);
    let is_list = name == "ul" || name == "ol";
    let holds_structure = has_descendant(el, &["h1", "h2", "h3", "h4", "h5", "h6", "pre", "table"]);

    (images > 1 && paragraphs * 2 < images)
        || (inputs > 0 && inputs * 3 > paragraphs)
        || (!is_list && len < 25 && (images == 0 || images > 2) && !holds_structure)
        || (!is_list && weight < 25.0 && links > 0.2)
        || (weight >= 25.0 && links > 0.5)
        || (is_list && links > 0.5)
        || (embeds == 1 && len < 75)
        || embeds > 1
}
