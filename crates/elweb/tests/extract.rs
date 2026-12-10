use eldoc::{BlockKind, Document};

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"))
}

fn blog() -> Document {
    elweb::extract_from(
        &fixture("blog.html"),
        "https://example.com/blog/build-times",
    )
}

#[test]
fn blog_keeps_the_article() {
    let md = blog().to_markdown();
    assert!(md.starts_with("# How we cut build times in half\n"));
    for expected in [
        "taking almost **forty minutes** per run",
        "## What we changed",
        "2. Split the test suite into *four parallel jobs*.",
        "| Dependencies | 18 min | 2 min |",
        "```yaml\nkey: deps-${{ hashFiles('Cargo.lock') }}\nrestore-keys: deps-\n```",
        "> Measure first, then optimise.",
        "![Build time chart](https://example.com/img/chart.png)",
        "Build time over six weeks.",
        "[CI guide](https://example.com/docs/ci)",
    ] {
        assert!(md.contains(expected), "missing {expected:?} in:\n{md}");
    }
}

#[test]
fn blog_drops_page_furniture() {
    let md = blog().to_markdown();
    for unwanted in [
        "cookies",
        "Accept all",
        "Careers",
        "Share on",
        "Related posts",
        "Faster Docker builds",
        "3 comments",
        "Great post",
        "newsletter",
        "All rights reserved",
        "dataLayer",
        "pixel.gif",
        "By Asha Rao",
    ] {
        assert!(!md.contains(unwanted), "unexpected {unwanted:?} in:\n{md}");
    }
}

#[test]
fn blog_metadata() {
    let meta = blog().meta;
    assert_eq!(
        meta.title.as_deref(),
        Some("How we cut build times in half")
    );
    assert_eq!(meta.author.as_deref(), Some("Asha Rao"));
    assert_eq!(meta.date.as_deref(), Some("2026-03-02"));
    assert_eq!(meta.language.as_deref(), Some("en-GB"));
    assert_eq!(
        meta.source.as_deref(),
        Some("https://example.com/blog/build-times")
    );
    assert_eq!(meta.media_type.as_deref(), Some("text/html"));
}

#[test]
fn blog_table_has_a_header_row() {
    let doc = blog();
    let table = doc
        .blocks
        .iter()
        .find_map(|b| match &b.kind {
            BlockKind::Table(t) => Some(t),
            _ => None,
        })
        .expect("a table");
    assert_eq!(table.header_rows, 1);
    assert_eq!(table.rows.len(), 3);
}

#[test]
fn div_soup_page_finds_the_story() {
    let doc = elweb::extract(&fixture("divsoup.html"));
    let md = doc.to_markdown();
    assert!(md.starts_with("## City council approves new park plan\n"));
    assert!(md.contains("\n\nThe plan includes a walking path"));
    assert!(md.contains("\n\nConstruction is expected to begin"));
    for unwanted in [
        "Top story",
        "Most read",
        "Advertisement",
        "Copyright",
        "Weather",
    ] {
        assert!(!md.contains(unwanted), "unexpected {unwanted:?} in:\n{md}");
    }
}

#[test]
fn div_soup_metadata_from_json_ld_graph() {
    let meta = elweb::extract(&fixture("divsoup.html")).meta;
    assert_eq!(
        meta.title.as_deref(),
        Some("City council approves new park plan")
    );
    assert_eq!(meta.author.as_deref(), Some("Sam Lee, Noor Khan"));
    assert_eq!(meta.date.as_deref(), Some("2026-05-14"));
    assert_eq!(meta.language, None);
}

#[test]
fn title_falls_back_to_title_tag_without_site_name() {
    let html = r#"<html><head><title>Pricing | Acme</title>
        <meta property="og:site_name" content="Acme"></head>
        <body><p>Our plans start at ten dollars a month, billed yearly.</p></body></html>"#;
    assert_eq!(elweb::extract(html).meta.title.as_deref(), Some("Pricing"));
}

#[test]
fn whitespace_is_collapsed_like_a_browser() {
    let html = "<body><article><p>  Hello\n\n   <b> big </b>   world ,\tagain and again and again.  </p></article></body>";
    assert_eq!(
        elweb::extract(html).to_markdown(),
        "Hello **big** world , again and again and again.\n"
    );
}

#[test]
fn hidden_and_script_content_is_ignored() {
    let html = r#"<body><article>
        <p>Visible paragraph with enough text to be counted as content.</p>
        <p style="display: none">Hidden paragraph that should not appear anywhere.</p>
        <div hidden>Also hidden</div>
        <script>var secret = 1;</script>
    </article></body>"#;
    let md = elweb::extract(html).to_markdown();
    assert_eq!(
        md,
        "Visible paragraph with enough text to be counted as content.\n"
    );
}

#[test]
fn javascript_and_anchor_links_keep_only_their_text() {
    let html = r##"<body><article><p>Click <a href="javascript:void(0)">here</a> or
        <a href="#top">go up</a> or see <a href="/docs">the docs</a> for the details.</p></article></body>"##;
    let md = elweb::extract_from(html, "https://example.com/a/b").to_markdown();
    assert_eq!(
        md,
        "Click here or go up or see [the docs](https://example.com/docs) for the details.\n"
    );
}

#[test]
fn layout_tables_are_unwrapped() {
    let html = r#"<body><table><tr><td>
        <p>First paragraph inside a layout table, long enough to count.</p>
        <p>Second paragraph inside the same layout table cell here.</p>
    </td></tr></table></body>"#;
    let doc = elweb::extract(html);
    assert!(
        doc.blocks
            .iter()
            .all(|b| matches!(b.kind, BlockKind::Paragraph { .. }))
    );
    assert_eq!(doc.blocks.len(), 2);
}

#[test]
fn empty_page_gives_empty_document() {
    let doc = elweb::extract("");
    assert!(doc.blocks.is_empty());
}
