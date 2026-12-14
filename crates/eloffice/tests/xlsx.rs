mod common;

use common::*;
use eldoc::{BlockKind, Origin};

const SALES: &str = r#"
<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>2</v></c></row>
<row r="2"><c r="A2" t="s"><v>3</v></c><c r="B2"><v>10</v></c><c r="C2" t="b"><v>1</v></c></row>
<row r="3"><c r="A3" t="inlineStr"><is><t>South</t></is></c><c r="B3"><f>B2*1.5</f><v>15.000000000000002</v></c><c r="C3" t="b"><v>0</v></c></row>
"#;

#[test]
fn sheet_becomes_heading_and_table() {
    let bytes = xlsx(
        &[("Sales", "visible", SALES)],
        &["Region", "Units", "Shipped", "North"],
    );
    let doc = eloffice::read(&bytes).unwrap();
    assert_eq!(
        doc.to_markdown(),
        "# Sales\n\n| Region | Units | Shipped |\n| --- | --- | --- |\n| North | 10 | TRUE |\n| South | 15 | FALSE |\n"
    );
    assert_eq!(
        doc.blocks[1].origin,
        Some(Origin::Cells {
            sheet: "Sales".into(),
            range: "A1:C3".into()
        })
    );
}

#[test]
fn formulas_option_shows_formulas() {
    let bytes = xlsx(
        &[("Sales", "visible", SALES)],
        &["Region", "Units", "Shipped", "North"],
    );
    let mut options = eloffice::Options::default();
    options.formulas = true;
    let md = eloffice::read_with(&bytes, &options).unwrap().to_markdown();
    assert!(md.contains("| South | =B2\\*1.5 | FALSE |"), "{md}");
}

#[test]
fn hidden_sheets_are_skipped_unless_asked() {
    let one = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Visible</t></is></c></row>"#;
    let two = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Secret</t></is></c></row>"#;
    let bytes = xlsx(&[("One", "visible", one), ("Two", "hidden", two)], &[]);
    assert!(
        !eloffice::read(&bytes)
            .unwrap()
            .to_markdown()
            .contains("Secret")
    );
    let mut options = eloffice::Options::default();
    options.hidden = true;
    assert!(
        eloffice::read_with(&bytes, &options)
            .unwrap()
            .to_markdown()
            .contains("Secret")
    );
}

#[test]
fn long_sheets_are_split_with_the_header_repeated() {
    let mut rows =
        String::from(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>N</t></is></c></row>"#);
    for i in 2..=6 {
        rows.push_str(&format!(r#"<row r="{i}"><c r="A{i}"><v>{i}</v></c></row>"#));
    }
    let bytes = xlsx(&[("Data", "visible", &rows)], &[]);
    let mut options = eloffice::Options::default();
    options.max_rows = 2;
    let doc = eloffice::read_with(&bytes, &options).unwrap();
    let tables: Vec<_> = doc
        .blocks
        .iter()
        .filter_map(|b| match (&b.kind, &b.origin) {
            (BlockKind::Table(t), Some(Origin::Cells { range, .. })) => {
                Some((t.rows.len(), range.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        tables,
        vec![
            (3, "A2:A3".to_owned()),
            (3, "A4:A5".to_owned()),
            (2, "A6:A6".to_owned())
        ]
    );
}

#[test]
fn gaps_merged_cells_and_rich_text() {
    let rows = r#"
    <row r="2"><c r="B2" t="s"><v>0</v></c><c r="C2" t="inlineStr"><is><t>Q1</t></is></c></row>
    <row r="3"><c r="B3" t="inlineStr"><is><r><t>Bold</t></r><r><t xml:space="preserve"> name</t></r><rPh><t>ruby</t></rPh></is></c><c r="D3"><v>7</v></c></row>"#;
    let sheet = format!(
        r#"{rows}</sheetData><mergeCells count="1"><mergeCell ref="C2:D2"/></mergeCells><sheetData>"#
    );
    let bytes = xlsx(&[("Gaps", "visible", &sheet)], &["Name"]);
    let doc = eloffice::read(&bytes).unwrap();
    let BlockKind::Table(table) = &doc.blocks[1].kind else {
        panic!()
    };
    assert_eq!(table.rows[0].len(), 2, "C2:D2 is one cell");
    assert_eq!(table.rows[0][1].col_span, 2);
    assert_eq!(
        table.rows[1].len(),
        3,
        "the empty C3 is kept so columns line up"
    );
    // Merged cells make an HTML table, which keeps the columns lined up.
    let md = doc.to_markdown();
    assert!(md.contains("<th colspan=\"2\">Q1</th>"), "{md}");
    assert!(
        md.contains("<tr><td>Bold name</td><td></td><td>7</td></tr>"),
        "{md}"
    );
}

#[test]
fn dates_and_percentages_use_the_cell_format() {
    let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="dd/mm/yyyy"/></numFmts><cellXfs count="4"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="164"/><xf numFmtId="10"/></cellXfs></styleSheet>"#;
    let rows = r#"<row r="1"><c r="A1" s="1"><v>45352</v></c><c r="B1" s="2"><v>45352.25</v></c><c r="C1" s="3"><v>0.125</v></c><c r="D1"><v>45352</v></c></row>"#;
    let bytes = xlsx_styled(&[("D", "visible", rows)], &[], Some(styles));
    let md = eloffice::read(&bytes).unwrap().to_markdown();
    assert!(
        md.contains("| 2024-03-01 | 2024-03-01 06:00 | 12.5% | 45352 |"),
        "{md}"
    );
}

#[test]
fn detects_the_kind() {
    let bytes = xlsx(&[("S", "visible", SALES)], &["a", "b", "c", "d"]);
    assert_eq!(eloffice::detect(&bytes).unwrap(), eloffice::Kind::Excel);
    assert_eq!(
        eloffice::detect(&docx("", &[], &[])).unwrap(),
        eloffice::Kind::Word
    );
}
