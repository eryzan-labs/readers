#![cfg(feature = "json")]

use eldoc::{Block, BlockKind, Cell, Document, Flag, Inline, JsonError, Origin, Table};

fn sample() -> Document {
    let mut doc = Document::new()
        .titled("Handbook")
        .with(Block::heading(1, "Refunds").at(Origin::Page { page: 1 }))
        .with(Block::new(BlockKind::Paragraph {
            content: vec![
                Inline::text("Ask "),
                Inline::Link {
                    content: vec![Inline::Strong {
                        content: vec![Inline::text("finance")],
                    }],
                    url: "https://example.com".into(),
                },
            ],
        }))
        .with(Block::list(false, ["One", "Two"]))
        .with(Block::new(BlockKind::Table(Table {
            header_rows: 1,
            rows: vec![vec![
                Cell::text("Wide"),
                Cell {
                    col_span: 2,
                    ..Cell::text("Merged")
                },
            ]],
        })))
        .with(Block::code(Some("rust"), "fn main() {}"))
        .with(
            Block::paragraph("Scanned")
                .at(Origin::Cells {
                    sheet: "Sales".into(),
                    range: "A1:B2".into(),
                })
                .flagged(Flag::Scanned)
                .flagged(Flag::Other {
                    message: "low contrast".into(),
                }),
        )
        .with(Block::new(BlockKind::PageBreak));
    doc.meta.language = Some("en".into());
    doc
}

#[test]
fn round_trip_keeps_everything() {
    let doc = sample();
    let back = Document::from_json(&doc.to_json()).expect("valid JSON");
    assert_eq!(back, doc);
}

#[test]
fn json_shape_is_stable() {
    let doc = Document::new()
        .titled("T")
        .with(Block::heading(2, "Hi").at(Origin::Page { page: 3 }));
    let expected = r#"{
  "format": "eldoc",
  "version": 1,
  "meta": {
    "title": "T"
  },
  "blocks": [
    {
      "type": "heading",
      "level": 2,
      "content": [
        {
          "type": "text",
          "text": "Hi"
        }
      ],
      "origin": {
        "type": "page",
        "page": 3
      }
    }
  ]
}"#;
    assert_eq!(doc.to_json(), expected);
}

#[test]
fn empty_fields_are_left_out() {
    let json = Document::new().with(Block::paragraph("x")).to_json();
    assert!(!json.contains("meta"));
    assert!(!json.contains("origin"));
    assert!(!json.contains("flags"));
}

#[test]
fn rejects_other_formats_and_versions() {
    let wrong_format = r#"{"format": "other", "version": 1, "blocks": []}"#;
    assert!(matches!(
        Document::from_json(wrong_format),
        Err(JsonError::WrongFormat(name)) if name == "other"
    ));

    let future = r#"{"format": "eldoc", "version": 99, "blocks": []}"#;
    assert!(matches!(
        Document::from_json(future),
        Err(JsonError::UnsupportedVersion(99))
    ));

    assert!(matches!(
        Document::from_json("not json"),
        Err(JsonError::Parse(_))
    ));
}
