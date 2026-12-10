//! Excel workbooks (.xlsx).
//!
//! Each visible sheet becomes a heading with the sheet's name and a table of
//! its used cells. The first row is the header. Long sheets are split into
//! several tables that repeat the header row.

use std::collections::{BTreeMap, HashMap};

use eldoc::{Block, BlockKind, Cell, Document, Inline, Origin, Table};

use crate::package::Package;
use crate::xml::Element;
use crate::{Error, Options};

/// Built-in number formats that show dates or times.
const DATE_FORMATS: &[u32] = &[
    14, 15, 16, 17, 18, 19, 20, 21, 22, 27, 30, 36, 45, 46, 47, 50, 57,
];
/// Built-in number formats that show percentages.
const PERCENT_FORMATS: &[u32] = &[9, 10];

pub(crate) fn read(
    pkg: &mut Package,
    main: &str,
    media_type: &str,
    options: &Options,
) -> Result<Document, Error> {
    let workbook = pkg.required(main)?;
    let rels = pkg.rels(main)?;
    let part = |kind: &str| {
        rels.values()
            .find(|r| r.kind == kind)
            .map(|r| r.target.clone())
    };

    let shared = match part("sharedStrings") {
        Some(p) => pkg.xml(&p)?.map(|s| read_shared(&s)).unwrap_or_default(),
        None => Vec::new(),
    };
    let formats = match part("styles") {
        Some(p) => pkg.xml(&p)?.map(|s| read_formats(&s)).unwrap_or_default(),
        None => Vec::new(),
    };
    let date1904 = workbook
        .child("workbookPr")
        .is_some_and(|p| matches!(p.attr("date1904"), Some("1" | "true")));

    let book = Book {
        shared,
        formats,
        date1904,
        options,
    };

    let mut blocks = Vec::new();
    let sheets = workbook
        .child("sheets")
        .map(|s| s.children("sheet").collect::<Vec<_>>());
    for sheet in sheets.unwrap_or_default() {
        let name = sheet.attr("name").unwrap_or("Sheet").to_owned();
        if !options.hidden && matches!(sheet.attr("state"), Some("hidden" | "veryHidden")) {
            continue;
        }
        let Some(rel) = sheet.attr("r:id").and_then(|id| rels.get(id)) else {
            continue;
        };
        // Chart sheets and dialog sheets have no cells.
        if rel.kind != "worksheet" {
            continue;
        }
        let Some(xml) = pkg.xml(&rel.target)? else {
            continue;
        };
        book.sheet(&name, &xml, &mut blocks);
    }

    let meta = pkg.metadata(media_type)?;
    Ok(Document { meta, blocks })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Format {
    General,
    Date,
    Percent,
}

struct Book<'a> {
    shared: Vec<String>,
    /// Number format kind for each cell style index.
    formats: Vec<Format>,
    date1904: bool,
    options: &'a Options,
}

impl Book<'_> {
    fn sheet(&self, name: &str, xml: &Element, out: &mut Vec<Block>) {
        // Cells by (row, column), both from zero.
        let mut cells: BTreeMap<(u32, u32), String> = BTreeMap::new();
        if let Some(data) = xml.child("sheetData") {
            let mut next_row = 0;
            for row in data.children("row") {
                let r = row
                    .attr("r")
                    .and_then(|v| v.parse::<u32>().ok())
                    .map_or(next_row, |v| v.saturating_sub(1));
                next_row = r + 1;
                let mut next_col = 0;
                for c in row.children("c") {
                    let col = c
                        .attr("r")
                        .and_then(|a| parse_ref(a).map(|(_, col)| col))
                        .unwrap_or(next_col);
                    next_col = col + 1;
                    let value = self.value(c);
                    if !value.trim().is_empty() {
                        cells.insert((r, col), value);
                    }
                }
            }
        }
        if cells.is_empty() {
            return;
        }

        let first_col = cells.keys().map(|(_, c)| *c).min().unwrap_or(0);
        let last_col = cells.keys().map(|(_, c)| *c).max().unwrap_or(0);
        let width = (last_col - first_col + 1) as usize;

        // Merged ranges: the top-left cell spans, the others are left out.
        let mut spans: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
        let mut covered: HashMap<(u32, u32), ()> = HashMap::new();
        if let Some(merges) = xml.child("mergeCells") {
            for m in merges.children("mergeCell") {
                let Some((start, end)) = m.attr("ref").and_then(|r| r.split_once(':')) else {
                    continue;
                };
                let (Some((r1, c1)), Some((r2, c2))) = (parse_ref(start), parse_ref(end)) else {
                    continue;
                };
                spans.insert((r1, c1), (r2 - r1 + 1, c2 - c1 + 1));
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        if (r, c) != (r1, c1) {
                            covered.insert((r, c), ());
                        }
                    }
                }
            }
        }

        // Rows with any content, in order.
        let mut rows: Vec<(u32, Vec<Cell>)> = Vec::new();
        let row_numbers: Vec<u32> = {
            let mut v: Vec<u32> = cells.keys().map(|(r, _)| *r).collect();
            v.dedup();
            v
        };
        for r in row_numbers {
            let mut row = Vec::with_capacity(width);
            for c in first_col..=last_col {
                if covered.contains_key(&(r, c)) {
                    continue;
                }
                let text = cells.get(&(r, c)).cloned().unwrap_or_default();
                let (row_span, col_span) = spans.get(&(r, c)).copied().unwrap_or((1, 1));
                row.push(Cell {
                    content: if text.is_empty() {
                        Vec::new()
                    } else {
                        vec![Inline::text(text)]
                    },
                    col_span,
                    row_span,
                });
            }
            rows.push((r, row));
        }

        let range_of = |first: u32, last: u32| {
            format!(
                "{}{}:{}{}",
                column_name(first_col),
                first + 1,
                column_name(last_col),
                last + 1
            )
        };
        let first_row = rows.first().map_or(0, |(r, _)| *r);
        let last_row = rows.last().map_or(0, |(r, _)| *r);
        out.push(
            Block::new(BlockKind::Heading {
                level: 1,
                content: vec![Inline::text(name)],
            })
            .at(Origin::Cells {
                sheet: name.to_owned(),
                range: range_of(first_row, last_row),
            }),
        );

        let (header_number, header) = rows.remove(0);
        let max_rows = self.options.max_rows.max(1);
        if rows.is_empty() {
            out.push(table(
                vec![header],
                0,
                name,
                range_of(header_number, header_number),
            ));
            return;
        }
        for chunk in rows.chunks(max_rows) {
            let start = chunk.first().map_or(header_number, |(r, _)| *r);
            let end = chunk.last().map_or(header_number, |(r, _)| *r);
            let range = if chunk.len() == rows.len() {
                range_of(header_number, end)
            } else {
                range_of(start, end)
            };
            let mut table_rows = vec![header.clone()];
            table_rows.extend(chunk.iter().map(|(_, row)| row.clone()));
            out.push(table(table_rows, 1, name, range));
        }
    }

    /// The text shown for a cell.
    fn value(&self, c: &Element) -> String {
        if self.options.formulas
            && let Some(f) = c.child("f")
        {
            let formula = f.own_text();
            if !formula.trim().is_empty() {
                return format!("={}", formula.trim());
            }
        }
        let raw = c.child("v").map(|v| v.own_text()).unwrap_or_default();
        match c.attr("t") {
            Some("s") => raw
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| self.shared.get(i).cloned())
                .unwrap_or_default(),
            Some("inlineStr") => c.child("is").map(string_item).unwrap_or_default(),
            Some("str" | "e" | "d") => raw,
            Some("b") => match raw.trim() {
                "1" => "TRUE".to_owned(),
                "0" => "FALSE".to_owned(),
                _ => raw,
            },
            _ => {
                let Ok(number) = raw.trim().parse::<f64>() else {
                    return raw;
                };
                let format = c
                    .attr("s")
                    .and_then(|s| s.parse::<usize>().ok())
                    .and_then(|s| self.formats.get(s).copied())
                    .unwrap_or(Format::General);
                match format {
                    Format::Date => {
                        date(number, self.date1904).unwrap_or_else(|| show_number(number))
                    }
                    Format::Percent => format!("{}%", show_number(number * 100.0)),
                    Format::General => show_number(number),
                }
            }
        }
    }
}

fn table(rows: Vec<Vec<Cell>>, header_rows: usize, sheet: &str, range: String) -> Block {
    Block::new(BlockKind::Table(Table { header_rows, rows })).at(Origin::Cells {
        sheet: sheet.to_owned(),
        range,
    })
}

/// The text of a shared or inline string, leaving out phonetic guides.
fn string_item(si: &Element) -> String {
    let mut text = String::new();
    for child in si.elements() {
        match child.name.as_str() {
            "t" => text.push_str(&child.own_text()),
            "r" => {
                if let Some(t) = child.child("t") {
                    text.push_str(&t.own_text());
                }
            }
            _ => {}
        }
    }
    text
}

fn read_shared(root: &Element) -> Vec<String> {
    root.children("si").map(string_item).collect()
}

/// The number format kind of each cell style (`cellXfs`), by index.
fn read_formats(root: &Element) -> Vec<Format> {
    let custom: HashMap<u32, Format> = root
        .child("numFmts")
        .map(|n| {
            n.children("numFmt")
                .filter_map(|f| {
                    let id = f.attr("numFmtId")?.parse().ok()?;
                    Some((id, classify(f.attr("formatCode")?)))
                })
                .collect()
        })
        .unwrap_or_default();
    root.child("cellXfs")
        .map(|x| {
            x.children("xf")
                .map(|xf| {
                    let id: u32 = xf
                        .attr("numFmtId")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    if let Some(format) = custom.get(&id) {
                        *format
                    } else if DATE_FORMATS.contains(&id) {
                        Format::Date
                    } else if PERCENT_FORMATS.contains(&id) {
                        Format::Percent
                    } else {
                        Format::General
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Tells a custom number format's kind from its code.
fn classify(code: &str) -> Format {
    // Leave out quoted text, escaped characters and [colour] or [condition] parts.
    let mut plain = String::new();
    let mut chars = code.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                for d in chars.by_ref() {
                    if d == '"' {
                        break;
                    }
                }
            }
            '\\' => {
                chars.next();
            }
            '[' => {
                for d in chars.by_ref() {
                    if d == ']' {
                        break;
                    }
                }
            }
            _ => plain.push(c.to_ascii_lowercase()),
        }
    }
    let section = plain.split(';').next().unwrap_or("");
    if section.contains('%') {
        Format::Percent
    } else if section.contains('y')
        || section.contains('d')
        || (section.contains('h') && section.contains('m'))
    {
        Format::Date
    } else {
        Format::General
    }
}

/// A number as Excel shows it in a General cell: at most 15 significant
/// digits, so `0.1 + 0.2` shows as `0.3`.
fn show_number(n: f64) -> String {
    if !n.is_finite() {
        return n.to_string();
    }
    let rounded: f64 = format!("{n:.14e}").parse().unwrap_or(n);
    if rounded == rounded.trunc() && rounded.abs() < 1e15 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

/// A date serial number as `YYYY-MM-DD`, with `HH:MM` when it has a time.
fn date(serial: f64, date1904: bool) -> Option<String> {
    if !(0.0..2_958_466.0).contains(&serial) {
        return None;
    }
    let mut days = serial.trunc() as i64;
    let fraction = serial - serial.trunc();
    if date1904 {
        days += 1462;
    } else if days < 60 {
        // Excel counts 1900 as a leap year; serials before 1 March 1900 are
        // one day ahead.
        days += 1;
    }
    // Serial 25569 is 1 January 1970.
    let (y, m, d) = civil(days - 25569)?;
    let minutes = (fraction * 24.0 * 60.0).round().min(24.0 * 60.0 - 1.0) as i64;
    let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    // In the 1900 system, a serial below 1 is a time with no date.
    if serial < 1.0 && !date1904 {
        return (minutes > 0).then_some(time);
    }
    if minutes == 0 {
        Some(format!("{y:04}-{m:02}-{d:02}"))
    } else {
        Some(format!("{y:04}-{m:02}-{d:02} {time}"))
    }
}

/// Converts days since 1970-01-01 to a calendar date.
fn civil(days: i64) -> Option<(i64, u32, u32)> {
    // Howard Hinnant's days-to-civil algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    Some((y, m, d))
}

/// Parses a cell reference such as `B3` into (row, column), both from zero.
fn parse_ref(reference: &str) -> Option<(u32, u32)> {
    let reference = reference.trim().trim_start_matches('$');
    let split = reference.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = reference.split_at(split);
    let letters = letters.trim_end_matches('$');
    if letters.is_empty() {
        return None;
    }
    let mut col: u32 = 0;
    for c in letters.chars() {
        if !c.is_ascii_alphabetic() {
            return None;
        }
        col = col.checked_mul(26)? + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
    }
    let row: u32 = digits.parse().ok()?;
    Some((row.checked_sub(1)?, col - 1))
}

/// The letters of a column, from zero: 0 is `A`, 26 is `AA`.
fn column_name(mut col: u32) -> String {
    let mut name = Vec::new();
    loop {
        name.push(b'A' + (col % 26) as u8);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    name.reverse();
    String::from_utf8(name).expect("ASCII letters")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_references() {
        assert_eq!(parse_ref("A1"), Some((0, 0)));
        assert_eq!(parse_ref("B3"), Some((2, 1)));
        assert_eq!(parse_ref("AA10"), Some((9, 26)));
        assert_eq!(parse_ref("$C$4"), Some((3, 2)));
        assert_eq!(parse_ref("A0"), None);
        assert_eq!(column_name(0), "A");
        assert_eq!(column_name(25), "Z");
        assert_eq!(column_name(26), "AA");
        assert_eq!(column_name(701), "ZZ");
        assert_eq!(column_name(702), "AAA");
    }

    #[test]
    fn dates_and_times() {
        assert_eq!(date(1.0, false).as_deref(), Some("1900-01-01"));
        assert_eq!(date(59.0, false).as_deref(), Some("1900-02-28"));
        assert_eq!(date(61.0, false).as_deref(), Some("1900-03-01"));
        assert_eq!(date(45_352.0, false).as_deref(), Some("2024-03-01"));
        assert_eq!(date(45_352.5, false).as_deref(), Some("2024-03-01 12:00"));
        assert_eq!(date(0.75, false).as_deref(), Some("18:00"));
        assert_eq!(date(0.0, true).as_deref(), Some("1904-01-01"));
    }

    #[test]
    fn numbers_as_excel_shows_them() {
        assert_eq!(show_number(0.1 + 0.2), "0.3");
        assert_eq!(show_number(42.0), "42");
        assert_eq!(show_number(-3.5), "-3.5");
        assert_eq!(show_number(1e20), "100000000000000000000");
    }

    #[test]
    fn custom_formats() {
        assert_eq!(classify("yyyy-mm-dd"), Format::Date);
        assert_eq!(classify("[$-409]d-mmm-yy;@"), Format::Date);
        assert_eq!(classify("h:mm AM/PM"), Format::Date);
        assert_eq!(classify("0.0%"), Format::Percent);
        assert_eq!(classify(r#"#,##0 "days""#), Format::General);
        assert_eq!(classify("[Red]#,##0.00"), Format::General);
    }
}
