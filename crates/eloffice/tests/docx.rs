mod common;

use common::*;

fn md(bytes: &[u8]) -> String {
    eloffice::read(bytes).expect("reads").to_markdown()
}

#[test]
fn headings_from_styles_and_outline_levels() {
    let body = [
        para("Title", "Annual report"),
        para("Heading1", "Summary"),
        para("Normal", "Sales grew."),
        para("Heading2", "By region"),
        para("Berschrift3", "North"),
    ]
    .concat();
    assert_eq!(
        md(&docx(&body, &[], &[])),
        "# Annual report\n\n# Summary\n\nSales grew.\n\n## By region\n\n### North\n"
    );
}

#[test]
fn metadata_from_core_properties() {
    let bytes = docx(
        &para("Normal", "Text."),
        &[],
        &[("docProps/core.xml", core("Plan &amp; budget", "Asha Rao"))],
    );
    let doc = eloffice::read(&bytes).unwrap();
    assert_eq!(doc.meta.title.as_deref(), Some("Plan & budget"));
    assert_eq!(doc.meta.author.as_deref(), Some("Asha Rao"));
    assert_eq!(doc.meta.date.as_deref(), Some("2026-03-02"));
    assert_eq!(doc.meta.language.as_deref(), Some("en-GB"));
    assert_eq!(
        doc.meta.media_type.as_deref(),
        Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
    );
}

#[test]
fn title_falls_back_to_first_heading() {
    let doc = eloffice::read(&docx(&para("Heading1", "Fallback title"), &[], &[])).unwrap();
    assert_eq!(doc.meta.title.as_deref(), Some("Fallback title"));
}

#[test]
fn runs_are_merged_with_bold_italic_and_links() {
    let body = r#"<w:p>
        <w:r><w:t xml:space="preserve">Read </w:t></w:r>
        <w:r><w:rPr><w:b/></w:rPr><w:t>the</w:t></w:r>
        <w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve"> guide </w:t></w:r>
        <w:r><w:rPr><w:i/></w:rPr><w:t>now</w:t></w:r>
        <w:r><w:t xml:space="preserve">, at </w:t></w:r>
        <w:hyperlink r:id="rIdLink"><w:r><w:t>our site</w:t></w:r></w:hyperlink>
        <w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t>.</w:t></w:r>
        <w:r><w:rPr><w:rFonts w:ascii="Consolas"/></w:rPr><w:t xml:space="preserve"> cargo run</w:t></w:r>
    </w:p>"#;
    let bytes = docx(
        body,
        &[("rIdLink", "hyperlink", "https://example.com/guide")],
        &[],
    );
    assert_eq!(
        md(&bytes),
        "Read **the guide** *now*, at [our site](https://example.com/guide). `cargo run`\n"
    );
}

#[test]
fn deleted_and_hidden_text_and_field_codes_are_left_out() {
    let body = r#"<w:p>
        <w:r><w:t xml:space="preserve">Kept </w:t></w:r>
        <w:del><w:r><w:delText>deleted </w:delText></w:r></w:del>
        <w:ins><w:r><w:t xml:space="preserve">inserted </w:t></w:r></w:ins>
        <w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden </w:t></w:r>
        <w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>
        <w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>
    </w:p>"#;
    assert_eq!(md(&docx(body, &[], &[])), "Kept inserted 7\n");
}

#[test]
fn nested_bullet_and_numbered_lists() {
    let body = [
        para("Normal", "Steps:"),
        item(2, 0, "Install"),
        item(2, 0, "Configure"),
        item(1, 1, "Set the key"),
        item(1, 1, "Set the region"),
        item(2, 0, "Run"),
        para("Normal", "Done."),
        para("ListBullet", "Styled bullet"),
    ]
    .concat();
    assert_eq!(
        md(&docx(&body, &[], &[])),
        "Steps:\n\n1. Install\n2. Configure\n   - Set the key\n   - Set the region\n3. Run\n\nDone.\n\n- Styled bullet\n"
    );
}

#[test]
fn tables_with_merged_cells_and_header_row() {
    let cell = |text: &str, props: &str| {
        format!(r#"<w:tc><w:tcPr>{props}</w:tcPr><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:tc>"#)
    };
    let body = format!(
        "<w:tbl><w:tr><w:trPr><w:tblHeader/></w:trPr>{}{}</w:tr><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr><w:tr>{}</w:tr></w:tbl>",
        cell("Region", ""),
        cell("Sales", ""),
        cell("North", r#"<w:vMerge w:val="restart"/>"#),
        cell("10", ""),
        cell("", "<w:vMerge/>"),
        cell("12", ""),
        cell("Total 22", r#"<w:gridSpan w:val="2"/>"#),
    );
    let doc = eloffice::read(&docx(&body, &[], &[])).unwrap();
    let eldoc::BlockKind::Table(table) = &doc.blocks[0].kind else {
        panic!("expected a table, got {:?}", doc.blocks[0].kind);
    };
    assert_eq!(table.header_rows, 1);
    assert_eq!(table.rows.len(), 4);
    assert_eq!(table.rows[1][0].row_span, 2);
    assert_eq!(table.rows[2].len(), 1, "the merged cell is not repeated");
    assert_eq!(table.rows[3][0].col_span, 2);
}

#[test]
fn one_column_layout_table_becomes_text() {
    let body = r#"<w:tbl><w:tr><w:tc><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Inside</w:t></w:r></w:p><w:p><w:r><w:t>A boxed note.</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
    assert_eq!(md(&docx(body, &[], &[])), "# Inside\n\nA boxed note.\n");
}

#[test]
fn footnotes_are_numbered_and_listed_at_the_end() {
    let body = r#"<w:p><w:r><w:t>Claim</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r><w:r><w:t xml:space="preserve"> and more.</w:t></w:r></w:p>"#;
    let notes = format!(
        r#"<w:footnotes {W}><w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:id="2"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space="preserve"> Source: annual survey.</w:t></w:r></w:p></w:footnote></w:footnotes>"#
    );
    let bytes = docx(
        body,
        &[("rIdFn", "footnotes", "footnotes.xml")],
        &[("word/footnotes.xml", notes)],
    );
    assert_eq!(
        md(&bytes),
        "Claim[1] and more.\n\n[1] Source: annual survey.\n"
    );
}

#[test]
fn comments_are_listed_at_the_end_when_asked() {
    let body = r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Refunds take five days</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:r><w:t xml:space="preserve"> to arrive.</w:t></w:r></w:p><w:p><w:r><w:t>More text</w:t></w:r><w:r><w:commentReference w:id="7"/></w:r></w:p>"#;
    let comments = format!(
        r#"<w:comments {W}><w:comment w:id="0" w:author="Asha Rao" w:date="2026-03-02T10:00:00Z"><w:p><w:r><w:annotationRef/></w:r><w:r><w:t>Is it five or seven?</w:t></w:r></w:p></w:comment><w:comment w:id="7" w:author=""><w:p><w:r><w:t>Check this.</w:t></w:r></w:p></w:comment></w:comments>"#
    );
    let bytes = docx(
        body,
        &[("rIdCm", "comments", "comments.xml")],
        &[("word/comments.xml", comments)],
    );
    assert_eq!(
        md(&bytes),
        "Refunds take five days to arrive.\n\nMore text\n"
    );

    let mut options = eloffice::Options::default();
    options.comments = true;
    let with = eloffice::read_with(&bytes, &options).unwrap().to_markdown();
    assert_eq!(
        with,
        "Refunds take five days[c1] to arrive.\n\nMore text[c2]\n\n\
         [c1] Asha Rao: Is it five or seven?\n\n[c2] Check this.\n"
    );
}

#[test]
fn images_keep_alt_text_and_part_path() {
    let body = r#"<w:p><w:r><w:drawing><wp:inline xmlns:wp="wp"><wp:docPr id="1" name="Picture 1" descr="Sales chart"/><a:graphic xmlns:a="a"><a:graphicData><pic:pic xmlns:pic="pic"><pic:blipFill><a:blip r:embed="rIdImg"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
    let bytes = docx(body, &[("rIdImg", "image", "media/image1.png")], &[]);
    assert_eq!(md(&bytes), "![Sales chart](word/media/image1.png)\n");
}

#[test]
fn text_boxes_are_read_once() {
    let text_box = |kind: &str| {
        format!(r#"<w:txbxContent><w:p><w:r><w:t>Boxed {kind}</w:t></w:r></w:p></w:txbxContent>"#)
    };
    let body = format!(
        r#"<w:p><w:r><w:t>Before.</w:t></w:r><w:r><mc:AlternateContent xmlns:mc="mc"><mc:Choice Requires="wps"><w:drawing><wps:txbx xmlns:wps="wps">{}</wps:txbx></w:drawing></mc:Choice><mc:Fallback><w:pict><v:textbox xmlns:v="v">{}</v:textbox></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>"#,
        text_box("text"),
        text_box("text"),
    );
    assert_eq!(md(&docx(&body, &[], &[])), "Before.\n\nBoxed text\n");
}

#[test]
fn quote_and_code_styles() {
    let body = [
        para("Quote", "To be or not to be."),
        para("Quote", "That is the question."),
        para("Code", "fn main() {"),
        para("Code", "}"),
    ]
    .concat();
    assert_eq!(
        md(&docx(&body, &[], &[])),
        "> To be or not to be.\n>\n> That is the question.\n\n```\nfn main() {\n}\n```\n"
    );
}

#[test]
fn line_breaks_and_tabs() {
    let body =
        r#"<w:p><w:r><w:t>Line one</w:t><w:br/><w:t>Line</w:t><w:tab/><w:t>two</w:t></w:r></w:p>"#;
    assert_eq!(md(&docx(body, &[], &[])), "Line one\\\nLine two\n");
}

#[test]
fn numbered_list_after_bullets_is_a_new_list_and_list_styles_nest() {
    let styles_extra = r#"<w:style w:type="paragraph" w:styleId="ListBullet2"><w:name w:val="List Bullet 2"/><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style>"#;
    let body = [
        item(1, 0, "Bullet"),
        para("ListBullet2", "Deeper by style"),
        item(2, 0, "Numbered"),
        item(2, 0, "Numbered again"),
    ]
    .concat();
    let styles = STYLES.replace("</w:styles>", &format!("{styles_extra}</w:styles>"));
    let mut bytes = docx(&body, &[], &[]);
    // Swap in the extended styles part.
    bytes = {
        let mut parts = vec![];
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).unwrap();
            let name = f.name().unwrap().into_owned();
            let mut text = String::new();
            std::io::Read::read_to_string(&mut f, &mut text).unwrap();
            if name == "word/styles.xml" {
                text = styles.clone();
            }
            parts.push((name, text));
        }
        let parts: Vec<(&str, String)> =
            parts.iter().map(|(n, t)| (n.as_str(), t.clone())).collect();
        zip(&parts)
    };
    assert_eq!(
        md(&bytes),
        "- Bullet\n  - Deeper by style\n\n1. Numbered\n2. Numbered again\n"
    );
}
