mod common;

use common::*;
use eldoc::{BlockKind, Origin};

#[test]
fn titles_text_in_reading_order_notes_and_breaks() {
    let slide1 = [
        shape("", 3000, &["Bottom note"]),
        shape("body", 1000, &["First point", "Second point"]),
        shape("ctrTitle", 500, &["Quarterly review"]),
    ]
    .concat();
    let slide2 = shape("title", 0, &["Next steps"]);
    let bytes = pptx(&[
        (&slide1, "Mention the new office.", false),
        (&slide2, "", false),
    ]);
    let doc = eloffice::read(&bytes).unwrap();
    assert_eq!(
        doc.to_markdown(),
        "# Quarterly review\n\n- First point\n- Second point\n\nBottom note\n\n> Mention the new office.\n\n---\n\n# Next steps\n"
    );
    assert_eq!(doc.meta.title.as_deref(), Some("Quarterly review"));
    assert!(
        doc.blocks[..4]
            .iter()
            .all(|b| b.origin == Some(Origin::Slide { slide: 1 }))
    );
    assert_eq!(
        doc.blocks.last().unwrap().origin,
        Some(Origin::Slide { slide: 2 })
    );
}

#[test]
fn hidden_slides_keep_their_numbers() {
    let bytes = pptx(&[
        (&shape("title", 0, &["One"]), "", false),
        (&shape("title", 0, &["Two"]), "", true),
        (&shape("title", 0, &["Three"]), "", false),
    ]);
    let doc = eloffice::read(&bytes).unwrap();
    let md = doc.to_markdown();
    assert!(!md.contains("Two"));
    assert_eq!(
        doc.blocks.last().unwrap().origin,
        Some(Origin::Slide { slide: 3 })
    );
}

#[test]
fn notes_option_and_footer_placeholders() {
    let shapes = [
        shape("title", 0, &["Hello"]),
        shape("ftr", 900, &["Company confidential"]),
        shape("sldNum", 900, &["4"]),
    ]
    .concat();
    let bytes = pptx(&[(&shapes, "Say hello.", false)]);
    let mut options = eloffice::Options::default();
    options.notes = false;
    assert_eq!(
        eloffice::read_with(&bytes, &options).unwrap().to_markdown(),
        "# Hello\n"
    );
}

#[test]
fn nested_and_numbered_bullets_and_formatting() {
    let body = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Body"/><p:cNvSpPr/><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody>
        <a:p><a:r><a:rPr b="1"/><a:t>Bold</a:t></a:r><a:r><a:t xml:space="preserve"> start</a:t></a:r></a:p>
        <a:p><a:pPr lvl="1"/><a:r><a:t>Nested</a:t></a:r></a:p>
        <a:p><a:pPr><a:buNone/></a:pPr><a:r><a:t>Plain line</a:t></a:r></a:p>
        <a:p><a:pPr><a:buAutoNum type="arabicPeriod"/></a:pPr><a:r><a:t>Numbered</a:t></a:r></a:p>
    </p:txBody></p:sp>"#;
    let bytes = pptx(&[(body, "", false)]);
    assert_eq!(
        eloffice::read(&bytes).unwrap().to_markdown(),
        "- **Bold** start\n  - Nested\n\nPlain line\n\n1. Numbered\n"
    );
}

#[test]
fn tables_with_merged_cells() {
    let cell = |t: &str, attrs: &str| {
        format!(r#"<a:tc{attrs}><a:txBody><a:p><a:r><a:t>{t}</a:t></a:r></a:p></a:txBody></a:tc>"#)
    };
    let frame = format!(
        r#"<p:graphicFrame><p:xfrm><a:off x="0" y="100"/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tr>{}{}</a:tr><a:tr>{}{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
        cell("Team", r#" gridSpan="2""#),
        cell("", r#" hMerge="1""#),
        cell("A", ""),
        cell("B", ""),
    );
    let bytes = pptx(&[(&frame, "", false)]);
    let doc = eloffice::read(&bytes).unwrap();
    let BlockKind::Table(table) = &doc.blocks[0].kind else {
        panic!()
    };
    assert_eq!(table.rows[0].len(), 1);
    assert_eq!(table.rows[0][0].col_span, 2);
    assert_eq!(table.rows[1].len(), 2);
}

#[test]
fn old_and_unknown_files_are_refused_clearly() {
    let mut legacy = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    legacy.resize(512, 0);
    assert!(matches!(
        eloffice::read(&legacy),
        Err(eloffice::Error::LegacyOrEncrypted)
    ));
    assert!(matches!(
        eloffice::read(b"hello"),
        Err(eloffice::Error::NotOffice)
    ));
    let not_office = zip(&[("hello.txt", "hi".to_owned())]);
    assert!(matches!(
        eloffice::read(&not_office),
        Err(eloffice::Error::NotOffice)
    ));
}
