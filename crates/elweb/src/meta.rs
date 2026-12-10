//! Reading facts about the page: title, author, date, language and address.
//!
//! Sources are tried in order of reliability: Open Graph and article tags,
//! JSON-LD structured data, standard `<meta>` tags, then the page itself.

use eldoc::Metadata;
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

use crate::text::collapse;

pub(crate) fn metadata(html: &Html, base: Option<&Url>) -> Metadata {
    let ld = JsonLd::read(html);
    let site_name = meta(html, &["meta[property='og:site_name']"]);

    let title = meta(
        html,
        &["meta[property='og:title']", "meta[name='twitter:title']"],
    )
    .or_else(|| ld.text("headline"))
    .or_else(|| text(html, "title").map(|t| strip_site_name(&t, site_name.as_deref())))
    .or_else(|| text(html, "h1"));

    let author = meta(html, &["meta[name='author']", "meta[name='byl']"])
        .or_else(|| ld.author())
        .or_else(|| {
            meta(html, &["meta[property='article:author']"]).filter(|a| !a.starts_with("http"))
        })
        .or_else(|| text(html, "[rel='author'], [itemprop='author']"));

    let date = meta(
        html,
        &[
            "meta[property='article:published_time']",
            "meta[name='date']",
            "meta[name='dc.date']",
            "meta[itemprop='datePublished']",
        ],
    )
    .or_else(|| ld.text("datePublished"))
    .or_else(|| attr(html, "time[datetime]", "datetime"))
    .map(|d| short_date(&d));

    let language = attr(html, "html[lang]", "lang")
        .or_else(|| meta(html, &["meta[http-equiv='content-language']"]))
        .or_else(|| meta(html, &["meta[property='og:locale']"]).map(|l| l.replace('_', "-")));

    let source = base
        .map(|u| u.to_string())
        .or_else(|| attr(html, "link[rel='canonical']", "href"))
        .or_else(|| meta(html, &["meta[property='og:url']"]));

    Metadata {
        title,
        author,
        date,
        source,
        language,
        media_type: Some("text/html".to_owned()),
    }
}

fn select(selector: &str) -> Selector {
    Selector::parse(selector).expect("built-in selectors are valid")
}

/// The first non-empty `content` attribute among the given `<meta>` selectors.
fn meta(html: &Html, selectors: &[&str]) -> Option<String> {
    selectors.iter().find_map(|s| attr(html, s, "content"))
}

fn attr(html: &Html, selector: &str, name: &str) -> Option<String> {
    html.select(&select(selector))
        .filter_map(|e| e.value().attr(name))
        .map(collapse)
        .find(|v| !v.is_empty())
}

fn text(html: &Html, selector: &str) -> Option<String> {
    html.select(&select(selector))
        .map(|e| collapse(&e.text().collect::<String>()))
        .find(|v| !v.is_empty())
}

/// Removes a trailing " | Site name" or " - Site name" from a page title.
fn strip_site_name(title: &str, site: Option<&str>) -> String {
    if let Some(site) = site {
        for sep in [" | ", " - ", " — ", " – ", " · "] {
            if let Some(rest) = title.strip_suffix(&format!("{sep}{site}")) {
                return rest.trim().to_owned();
            }
        }
    }
    title.to_owned()
}

/// Keeps the date part of an ISO 8601 timestamp (`2026-03-02T10:00:00Z` → `2026-03-02`).
fn short_date(date: &str) -> String {
    let d = date.trim();
    let b = d.as_bytes();
    let iso = b.len() >= 10
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[7] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit);
    if iso {
        d[..10].to_owned()
    } else {
        d.to_owned()
    }
}

/// Objects found in `<script type="application/ld+json">` blocks.
/// The article text a page declares in its JSON-LD `articleBody`, split into
/// paragraphs. Pages that build their text with JavaScript often carry it
/// here.
pub(crate) fn article_body(html: &Html) -> Vec<String> {
    let ld = JsonLd::read(html);
    let body =
        ld.0.iter()
            .filter_map(|o| o.get("articleBody")?.as_str())
            .max_by_key(|b| b.len())
            .unwrap_or("");
    body.split("\n")
        .map(collapse)
        .filter(|p| !p.is_empty())
        .collect()
}

struct JsonLd(Vec<Value>);

impl JsonLd {
    fn read(html: &Html) -> Self {
        let mut objects = Vec::new();
        for script in html.select(&select("script[type='application/ld+json']")) {
            let raw: String = script.text().collect();
            if let Ok(value) = serde_json::from_str::<Value>(&raw) {
                flatten(value, &mut objects);
            }
        }
        JsonLd(objects)
    }

    fn text(&self, key: &str) -> Option<String> {
        self.0
            .iter()
            .filter_map(|o| o.get(key)?.as_str())
            .map(collapse)
            .find(|v| !v.is_empty())
    }

    fn author(&self) -> Option<String> {
        self.0.iter().find_map(|o| {
            let names = names(o.get("author")?);
            (!names.is_empty()).then(|| names.join(", "))
        })
    }
}

fn flatten(value: Value, out: &mut Vec<Value>) {
    match value {
        Value::Array(items) => items.into_iter().for_each(|v| flatten(v, out)),
        Value::Object(mut map) => {
            if let Some(graph) = map.remove("@graph") {
                flatten(graph, out);
            }
            out.push(Value::Object(map));
        }
        _ => {}
    }
}

fn names(author: &Value) -> Vec<String> {
    match author {
        Value::String(s) => vec![collapse(s)],
        Value::Object(o) => o
            .get("name")
            .and_then(Value::as_str)
            .map(|s| vec![collapse(s)])
            .unwrap_or_default(),
        Value::Array(items) => items.iter().flat_map(names).collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect()
}
