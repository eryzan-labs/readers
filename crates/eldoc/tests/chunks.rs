use eldoc::{Block, ChunkOptions, Document, Origin};

#[test]
fn chunks_follow_headings_and_carry_labels() {
    let doc = Document::new()
        .titled("Handbook")
        .with(Block::paragraph("Welcome."))
        .with(Block::heading(1, "Refunds"))
        .with(Block::paragraph("Refunds need approval."))
        .with(Block::heading(2, "Limits"))
        .with(Block::paragraph("Up to 50,000.").at(Origin::Page { page: 7 }))
        .with(Block::heading(1, "Travel"))
        .with(Block::paragraph("Book through the portal."));

    let chunks = doc.chunks();
    let labels: Vec<&str> = chunks.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Handbook",
            "Handbook › Refunds",
            "Handbook › Refunds › Limits",
            "Handbook › Travel",
        ]
    );
    assert_eq!(chunks[2].path, ["Refunds", "Limits"]);
    assert_eq!(chunks[2].text, "Up to 50,000.");
    assert_eq!(chunks[2].origin, Some(Origin::Page { page: 7 }));
}

#[test]
fn title_is_not_repeated_when_it_matches_the_first_heading() {
    let doc = Document::new()
        .titled("Refunds")
        .with(Block::heading(1, "Refunds"))
        .with(Block::paragraph("Text."));
    assert_eq!(doc.chunks()[0].label, "Refunds");
}

#[test]
fn headings_without_content_make_no_chunk() {
    let doc = Document::new()
        .with(Block::heading(1, "Empty"))
        .with(Block::heading(1, "Full"))
        .with(Block::paragraph("Text."));
    let chunks = doc.chunks();
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].label, "Full");
}

#[test]
fn long_sections_split_between_blocks() {
    let doc = Document::new()
        .with(Block::heading(1, "Long"))
        .with(Block::paragraph("a".repeat(30)))
        .with(Block::paragraph("b".repeat(30)))
        .with(Block::paragraph("c".repeat(30)));
    let chunks = doc.chunks_with(&ChunkOptions::max_chars(70));
    let texts: Vec<&str> = chunks.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            format!("{}\n\n{}", "a".repeat(30), "b".repeat(30)).as_str(),
            "c".repeat(30).as_str(),
        ]
    );
    assert!(chunks.iter().all(|c| c.label == "Long"));
}

#[test]
fn an_oversized_block_stays_whole() {
    let doc = Document::new().with(Block::paragraph("x".repeat(100)));
    let chunks = doc.chunks_with(&ChunkOptions::max_chars(10));
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].text.len(), 100);
}
