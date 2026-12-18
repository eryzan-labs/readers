//! Reading whole PDFs through PDFium.

mod common;

use common::*;
use eldoc::{BlockKind, Origin};
use elpdf::{Error, Options};

fn report() -> Vec<u8> {
    pdf(
        &[
            vec![
                b(72.0, 700.0, 22.0, "River Report"),
                t(
                    72.0,
                    660.0,
                    11.0,
                    "Water levels were measured at twelve stations along the",
                ),
                t(72.0, 646.0, 11.0, "river during the spring of the year."),
                b(72.0, 610.0, 15.0, "Method"),
                t(72.0, 585.0, 11.0, "• Collect samples at dawn"),
                t(72.0, 571.0, 11.0, "• Measure the flow"),
                t(300.0, 40.0, 9.0, "1"),
            ],
            vec![
                b(72.0, 700.0, 15.0, "Results"),
                t(72.0, 670.0, 11.0, "Station"),
                t(220.0, 670.0, 11.0, "Flow"),
                t(320.0, 670.0, 11.0, "Clarity"),
                t(72.0, 655.0, 11.0, "Upper"),
                t(220.0, 655.0, 11.0, "12.5"),
                t(320.0, 655.0, 11.0, "Clear"),
                t(72.0, 640.0, 11.0, "Lower"),
                t(220.0, 640.0, 11.0, "7.1"),
                t(320.0, 640.0, 11.0, "Muddy"),
                t(300.0, 40.0, 9.0, "2"),
            ],
        ],
        Some("River Report"),
    )
}

#[test]
fn reads_structure_in_order() {
    if !pdfium() {
        return;
    }
    let doc = elpdf::read(&report()).unwrap();
    assert_eq!(
        doc.to_markdown(),
        "# River Report\n\n\
         Water levels were measured at twelve stations along the river during the spring of the year.\n\n\
         ## Method\n\n\
         - Collect samples at dawn\n\
         - Measure the flow\n\n\
         ## Results\n\n\
         | Station | Flow | Clarity |\n\
         | --- | --- | --- |\n\
         | Upper | 12.5 | Clear |\n\
         | Lower | 7.1 | Muddy |\n"
    );
}

#[test]
fn metadata_and_page_origins() {
    if !pdfium() {
        return;
    }
    let doc = elpdf::read(&report()).unwrap();
    assert_eq!(doc.meta.title.as_deref(), Some("River Report"));
    assert_eq!(doc.meta.author.as_deref(), Some("Asha Rao"));
    assert_eq!(doc.meta.date.as_deref(), Some("2026-03-05"));
    assert_eq!(doc.meta.media_type.as_deref(), Some("application/pdf"));
    let pages: Vec<u32> = doc
        .blocks
        .iter()
        .map(|b| match b.origin {
            Some(Origin::Page { page }) => page,
            _ => 0,
        })
        .collect();
    assert_eq!(pages, vec![1, 1, 1, 1, 2, 2]);
    assert!(matches!(doc.blocks[5].kind, BlockKind::Table(_)));
}

#[test]
fn page_range_and_page_numbers() {
    if !pdfium() {
        return;
    }
    let mut options = Options::default();
    options.pages = Some((2, 2));
    let doc = elpdf::read_with(&report(), &options).unwrap();
    assert!(
        doc.to_markdown().starts_with("## Results") || doc.to_markdown().starts_with("# Results")
    );

    options.pages = Some((1, 1));
    options.headers_footers = true;
    let md = elpdf::read_with(&report(), &options).unwrap().to_markdown();
    assert!(md.ends_with("\n\n1\n"), "{md}");
}

#[test]
fn empty_and_broken_input() {
    assert!(matches!(elpdf::read(b"hello"), Err(Error::NotPdf)));
    if !pdfium() {
        return;
    }
    let doc = elpdf::read(&pdf(&[vec![]], None)).unwrap();
    assert!(doc.blocks.is_empty());
    let mut broken = report();
    broken.truncate(200);
    assert!(elpdf::read(&broken).is_err());
}

#[test]
fn reads_a_file_and_keeps_its_name() {
    if !pdfium() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("elpdf-read-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("report.pdf");
    std::fs::write(&path, report()).unwrap();
    let doc = elpdf::read_file(&path).unwrap();
    assert_eq!(doc.meta.source.as_deref(), Some(path.to_str().unwrap()));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn ruled_table_with_wrapped_and_merged_cells() {
    if !pdfium() {
        return;
    }
    let text = [
        t(
            72.0,
            730.0,
            10.0,
            "Repairs made during the spring inspection of the plant.",
        ),
        b(80.0, 686.0, 10.0, "Item"),
        b(168.0, 686.0, 10.0, "Notes"),
        t(80.0, 666.0, 10.0, "Pump"),
        t(168.0, 666.0, 10.0, "Replaced the seal"),
        t(168.0, 652.0, 10.0, "and cleaned the filter"),
        t(80.0, 626.0, 10.0, "Valve"),
        t(168.0, 626.0, 10.0, "Checked"),
        t(80.0, 606.0, 10.0, "Pipe"),
        t(168.0, 606.0, 10.0, "Bent"),
        t(168.0, 586.0, 10.0, "Straightened"),
    ];
    let mut lines: Vec<[f32; 4]> = [700.0, 680.0, 640.0, 620.0, 580.0]
        .iter()
        .map(|&y| [72.0, y, 400.0, y])
        .collect();
    // No line under "Pipe": its cell spans two rows.
    lines.push([160.0, 600.0, 400.0, 600.0]);
    lines.extend([72.0, 160.0, 400.0].iter().map(|&x| [x, 580.0, x, 700.0]));
    let doc = elpdf::read(&pdf_with_lines(&[(&text, &lines)], None)).unwrap();
    let md = doc.to_markdown();
    assert!(md.contains("<tr><th>Item</th><th>Notes</th></tr>"), "{md}");
    assert!(
        md.contains("<tr><td>Pump</td><td>Replaced the seal and cleaned the filter</td></tr>"),
        "{md}"
    );
    assert!(
        md.contains("<tr><td>Valve</td><td>Checked</td></tr>"),
        "{md}"
    );
    assert!(
        md.contains("<tr><td rowspan=\"2\">Pipe</td><td>Bent</td></tr>"),
        "{md}"
    );
    assert!(md.contains("<tr><td>Straightened</td></tr>"), "{md}");
}

#[test]
fn a_table_printed_sideways_is_read() {
    if !pdfium() {
        return;
    }
    let mut text = vec![t(
        72.0,
        560.0,
        11.0,
        "Opening hours of the branch libraries in the city.",
    )];
    for (i, (a, b, c)) in [
        ("Branch", "Weekdays", "Saturday"),
        ("Central", "9 to 8", "10 to 4"),
        ("Riverside", "10 to 6", "Closed"),
        ("Hilltop", "9 to 5", "9 to 1"),
    ]
    .iter()
    .enumerate()
    {
        let y = 520.0 - i as f32 * 18.0;
        text.push(t(72.0, y, 10.0, a));
        text.push(t(300.0, y, 10.0, b));
        text.push(t(500.0, y, 10.0, c));
    }
    let doc = elpdf::read(&pdf_sideways(&text)).unwrap();
    let md = doc.to_markdown();
    assert!(
        md.starts_with("Opening hours of the branch libraries in the city."),
        "{md}"
    );
    assert!(md.contains("| Branch | Weekdays | Saturday |"), "{md}");
    assert!(md.contains("| Riverside | 10 to 6 | Closed |"), "{md}");
}

#[test]
fn a_crooked_scan_is_read_level() {
    if !pdfium() {
        return;
    }
    let lines = [
        "The text layer of a scanned page follows the page as it",
        "lay on the scanner, so when the page went in a little",
        "crooked every line of the text runs a little uphill.",
    ];
    let text: Vec<Text> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| h(72.0, 700.0 - i as f32 * 14.0, 11.0, l))
        .collect();
    let md = elpdf::read(&pdf_tilted(&text, 4.0)).unwrap().to_markdown();
    assert_eq!(md, format!("{}\n", lines.join(" ")));
}

#[test]
fn hidden_text_over_a_scan_is_not_code() {
    if !pdfium() {
        return;
    }
    let text = vec![
        h(72.0, 700.0, 11.0, "Courier is the usual face of the hidden"),
        h(
            72.0,
            686.0,
            11.0,
            "text that OCR software lays over a scan.",
        ),
    ];
    let md = elpdf::read(&pdf(&[text], None)).unwrap().to_markdown();
    assert_eq!(
        md,
        "Courier is the usual face of the hidden text that OCR software lays over a scan.\n"
    );
}

#[test]
fn bookmarks_set_the_heading_levels() {
    if !pdfium() {
        return;
    }
    // By size, "Methods" (14 pt) would be a level below "Introduction"
    // (16 pt) and "Results" (14 pt) would match it; the bookmarks put
    // Results back at the top level.
    let pages = [
        vec![
            t(72.0, 700.0, 16.0, "Introduction"),
            t(
                72.0,
                670.0,
                10.0,
                "The opening text of the report, in a sentence.",
            ),
            t(72.0, 640.0, 14.0, "Methods"),
            t(
                72.0,
                610.0,
                10.0,
                "How the work was done, in another sentence.",
            ),
        ],
        vec![
            t(72.0, 700.0, 14.0, "Results"),
            t(
                72.0,
                670.0,
                10.0,
                "What was found, in a last sentence here.",
            ),
        ],
    ];
    let bytes = pdf_with_outline(
        &pages,
        &[("Introduction", 0, 0), ("Methods", 1, 0), ("Results", 0, 1)],
    );
    let md = elpdf::read(&bytes).unwrap().to_markdown();
    assert!(md.contains("# Introduction\n"), "{md}");
    assert!(md.contains("\n## Methods\n"), "{md}");
    assert!(md.contains("\n# Results\n"), "{md}");
}
