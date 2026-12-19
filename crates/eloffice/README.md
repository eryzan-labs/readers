# eloffice

Read Word, Excel and PowerPoint files into clean, structured text. Part of
[Eryzan Labs readers](https://github.com/eryzan-labs/readers).

eloffice reads `.docx`, `.xlsx` and `.pptx` files and returns an [`eldoc`](https://crates.io/crates/eldoc)
document: headings, paragraphs, nested lists, tables with merged cells, links, images,
footnotes and speaker notes, plus the file's title, author, date and language. Every block
from a slide or sheet records where it came from, so search results can point back to
"slide 4" or "Budget!A1:D20".

## Example

Add it to your project with `cargo add eloffice`.

```rust
let doc = eloffice::read_file("report.docx")?;
println!("{}", doc.to_markdown());

let mut options = eloffice::Options::default();
options.formulas = true;
let sheet = eloffice::read_file_with("budget.xlsx", &options)?;
# Ok::<(), eloffice::Error>(())
```

## Command line

Download the command for your system from the [releases page](https://github.com/eryzan-labs/readers/releases/latest), or install it with Cargo:

```bash
cargo install eloffice
```

```bash
eloffice report.docx                     # Markdown
eloffice --format text slides.pptx       # plain text
eloffice --format json budget.xlsx       # eldoc JSON with metadata and origins
eloffice --formulas --max-rows 100 budget.xlsx
```

| Option | Meaning |
|---|---|
| `-f`, `--format` | `markdown` (default), `text` or `json` |
| `--formulas` | Excel: show formulas instead of their saved values |
| `--max-rows <N>` | Excel: rows per table before a sheet is split (default 500) |
| `--no-notes` | PowerPoint: leave out speaker notes |
| `--hidden` | include hidden sheets and slides |
| `--comments` | Word: include comments |

## What is read

**Word.** Headings come from paragraph styles (Title, Heading 1–6, and any style with an
outline level, in any language). Bulleted and numbered lists keep their nesting. Tables
keep merged cells; a one-column table used for page layout becomes plain text. Bold,
italic, code fonts and links are kept. Footnotes and endnotes are numbered `[1]` in the
text and listed at the end. Comments are left out unless asked for
(`Options::comments` or `--comments`); then they are marked `[c1]` in the text and listed
at the end with their authors. Text boxes are included. Deleted tracked changes, hidden text,
field codes, headers and footers are left out.

**Excel.** Each visible sheet becomes a heading with the sheet's name and a table of its
used cells, with the first row as header. Values appear as Excel shows them: dates as
`2026-03-01`, percentages as `12.5%`, numbers without floating-point noise. Formulas show
their saved value unless `formulas` is set. Merged cells span. Sheets longer than
`max_rows` are split into several tables that repeat the header row.

**PowerPoint.** Each slide's title becomes a heading. Text boxes, tables and pictures
follow in reading order, top to bottom and left to right. Bullets keep their levels.
Speaker notes follow the slide as a quote. Dates, footers and slide numbers are left out.
Slides are separated by page breaks, and every block records its slide number.

## Quality and speed

Checked on sample files written by python-docx, openpyxl and python-pptx, and the same
files saved again by LibreOffice: every expected heading, list, table row and note is
found in the right form. Reading the text of larger files, on the same machine:

| File | eloffice | Python library |
|---|---|---|
| Word, 400 sections | 7 ms | 37 ms (python-docx) |
| Excel, 50,000 rows | 257 ms | 662 ms (openpyxl, read-only) |
| PowerPoint, 300 slides | 16 ms | 61 ms (python-pptx) |

eloffice times include starting the command. See [bench/](https://github.com/eryzan-labs/readers/tree/main/bench) to reproduce them.

## Scope

Only the modern formats are read. Old binary files (`.doc`, `.xls`, `.ppt`) and
password-protected files return `Error::LegacyOrEncrypted`; save them as `.docx`,
`.xlsx` or `.pptx` first, for example with LibreOffice. Charts, SmartArt and text inside
images are not read. Formulas are not calculated: a formula cell shows the value the file
last saved.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
