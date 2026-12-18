//! # elweb
//!
//! Clean main text from web pages. elweb finds the main content of an HTML
//! page, drops navigation, footers, banners, share buttons and other page
//! furniture, and returns an [`eldoc::Document`] with headings, paragraphs,
//! lists, tables, code, quotes, images and links, plus the page's title,
//! author, date and language.
//!
//! ```
//! let html = r#"
//!   <html lang="en"><head><title>Refunds | Example</title></head>
//!   <body>
//!     <nav><a href="/">Home</a> <a href="/about">About</a></nav>
//!     <article>
//!       <h1>Refund policy</h1>
//!       <p>Refunds above 50,000 need approval from the finance team, in writing.</p>
//!       <p>Requests are answered within five working days of receipt.</p>
//!     </article>
//!     <footer>© Example Inc</footer>
//!   </body></html>"#;
//!
//! let doc = elweb::extract(html);
//! assert_eq!(doc.meta.language.as_deref(), Some("en"));
//! assert!(doc.to_markdown().starts_with("# Refund policy"));
//! assert!(!doc.to_markdown().contains("About"));
//! ```
//!
//! With the `fetch` feature (on by default), [`Fetcher`] reads pages and
//! sitemaps from the web, obeying robots.txt and spacing out requests to the
//! same site. elweb does not run JavaScript: pages that build their content
//! with scripts need a browser first.

mod clean;
mod convert;
#[cfg(feature = "fetch")]
mod fetch;
mod meta;
#[cfg(feature = "fetch")]
mod robots;
mod score;
mod text;

#[cfg(feature = "fetch")]
pub use fetch::{DEFAULT_USER_AGENT, FetchError, Fetcher, Page};

use eldoc::{Block, Document};
use scraper::{Html, Selector};
use url::Url;

use crate::convert::Converter;

/// Minimum length of a declared article text (JSON-LD `articleBody`) before
/// it can replace the text found in the markup.
const DECLARED_MIN: usize = 500;

/// Extracts the main content of an HTML page.
pub fn extract(html: &str) -> Document {
    extract_inner(html, None)
}

/// Extracts the main content of an HTML page that was loaded from `url`.
///
/// The address is recorded as the document's source and used to turn
/// relative links and image paths into full URLs. If it is not a valid URL,
/// it is still recorded but links are left as they are.
pub fn extract_from(html: &str, url: &str) -> Document {
    let mut doc = extract_inner(html, Url::parse(url).ok().as_ref());
    doc.meta.source = Some(url.to_owned());
    doc
}

fn extract_inner(html: &str, base: Option<&Url>) -> Document {
    let page = Html::parse_document(html);
    let meta = meta::metadata(&page, base);

    let body_selector = Selector::parse("body").expect("valid selector");
    let body = page
        .select(&body_selector)
        .next()
        .unwrap_or_else(|| page.root_element());

    let converter = Converter { base };
    let content = score::find_content(body);
    let mut blocks: Vec<_> = content
        .iter()
        .flat_map(|el| converter.element(*el))
        .collect();
    if blocks.is_empty() && content.iter().all(|el| el.id() != body.id()) {
        blocks = converter.element(body);
    }

    // When the page's declared article text is much longer than what was
    // found in the markup, the markup was probably filled in by JavaScript.
    let declared = meta::article_body(&page);
    let declared_len: usize = declared.iter().map(|p| p.chars().count()).sum();
    if declared_len >= DECLARED_MIN {
        let found = Document {
            meta: Default::default(),
            blocks: blocks.clone(),
        };
        if declared_len > found.to_text().chars().count() * 2 {
            blocks = declared.into_iter().map(Block::paragraph).collect();
        }
    }

    Document { meta, blocks }
}
