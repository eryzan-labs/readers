//! Reading pages from a small local web server.
#![cfg(feature = "fetch")]

mod common;

use std::time::{Duration, Instant};

use common::serve;
use elweb::{FetchError, Fetcher};

#[test]
fn a_page_is_read_and_cleaned() {
    let (site, _) = serve();
    let mut fetcher = Fetcher::new().delay(Duration::ZERO);
    let doc = fetcher.read(&format!("{site}/post")).unwrap();
    let md = doc.to_markdown();
    assert!(md.starts_with("# A post"), "{md}");
    assert!(!md.contains("Footer"));
    assert_eq!(doc.meta.source.as_deref(), Some(&*format!("{site}/post")));
}

#[test]
fn the_charset_of_a_page_is_used() {
    let (site, _) = serve();
    let doc = Fetcher::new()
        .delay(Duration::ZERO)
        .read(&format!("{site}/latin"))
        .unwrap();
    assert!(doc.to_markdown().starts_with("# Café"));
}

#[test]
fn robots_txt_is_obeyed() {
    let (site, log) = serve();
    let mut fetcher = Fetcher::new().delay(Duration::ZERO);
    let err = fetcher.page(&format!("{site}/secret")).unwrap_err();
    assert!(matches!(err, FetchError::Disallowed(_)), "{err}");
    assert!(!fetcher.allowed(&format!("{site}/secret/x")).unwrap());
    assert!(fetcher.allowed(&format!("{site}/post")).unwrap());
    let paths: Vec<String> = log.lock().unwrap().iter().map(|(p, _)| p.clone()).collect();
    assert_eq!(
        paths,
        ["/robots.txt"],
        "robots.txt is read once and /secret never"
    );
}

#[test]
fn errors_say_what_went_wrong() {
    let (site, _) = serve();
    let mut fetcher = Fetcher::new().delay(Duration::ZERO);
    let missing = fetcher.page(&format!("{site}/missing")).unwrap_err();
    assert!(
        matches!(missing, FetchError::Status { status: 404, .. }),
        "{missing}"
    );
    let data = fetcher.page(&format!("{site}/data")).unwrap_err();
    assert!(matches!(data, FetchError::NotHtml { .. }), "{data}");
}

#[test]
fn sitemaps_are_followed_to_their_pages() {
    let (site, _) = serve();
    let mut fetcher = Fetcher::new().delay(Duration::ZERO);
    let sitemaps = fetcher.sitemaps(&site).unwrap();
    assert_eq!(sitemaps, [format!("{site}/index.xml")]);
    let pages = fetcher.sitemap(&sitemaps[0]).unwrap();
    assert_eq!(pages, [format!("{site}/post"), format!("{site}/latin")]);
}

#[test]
fn requests_to_a_site_are_spaced_out() {
    let (site, log) = serve();
    let mut fetcher = Fetcher::new().delay(Duration::from_millis(150));
    fetcher.page(&format!("{site}/post")).unwrap();
    fetcher.page(&format!("{site}/latin")).unwrap();
    let times: Vec<Instant> = log.lock().unwrap().iter().map(|(_, t)| *t).collect();
    assert_eq!(times.len(), 3, "robots.txt and two pages");
    for pair in times.windows(2) {
        assert!(
            pair[1] - pair[0] >= Duration::from_millis(140),
            "{:?}",
            pair[1] - pair[0]
        );
    }
}
