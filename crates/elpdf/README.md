# elpdf

Read PDF files into clean, structured text. Part of
[Eryzan Labs readers](https://github.com/eryzan-labs/readers).

A PDF stores characters at positions on a page, not paragraphs or tables. elpdf rebuilds
the structure from the layout and returns an [`eldoc`](https://crates.io/crates/eldoc) document: headings,
paragraphs, nested lists and tables, in reading order, with the page number on every
block and the file's title, author and date. Where it cannot be sure, it says so with a
flag instead of guessing: scanned pages, layouts with many columns, and tables whose rows
do not line up.

## PDFium

elpdf reads PDFs with [PDFium](https://pdfium.googlesource.com/pdfium/), the PDF engine
of Chromium, which it loads at run time. The downloads on the
[releases page](https://github.com/eryzan-labs/readers/releases/latest) include it, next
to the command. To use your own, download the library for your system from
[pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (for example
`pdfium-mac-arm64.tgz` or `pdfium-linux-x64.tgz`) and either:

- set `ELPDF_PDFIUM` to the library file (`libpdfium.dylib`, `libpdfium.so` or
  `pdfium.dll`) or to its folder;
- put the library next to your program, or in a `lib` folder beside it;
- or call `elpdf::set_library(path)` before reading the first PDF.

## Example

Add it to your project with `cargo add elpdf`.

```rust
let doc = elpdf::read_file("report.pdf")?;
println!("{}", doc.to_markdown());

let mut options = elpdf::Options::default();
options.pages = Some((1, 5));
options.password = Some("secret".into());
let first_pages = elpdf::read_file_with("locked.pdf", &options)?;
# Ok::<(), elpdf::Error>(())
```

## Command line

Download the command for your system from the [releases page](https://github.com/eryzan-labs/readers/releases/latest), or install it with Cargo:

```bash
cargo install elpdf
```

```bash
elpdf report.pdf                         # Markdown
elpdf --pages 2-10 --format text paper.pdf
elpdf --format json scan.pdf             # eldoc JSON with metadata, pages and flags
elpdf --pdfium ./libpdfium.so report.pdf
```

| Option | Meaning |
|---|---|
| `-f`, `--format` | `markdown` (default), `text` or `json` |
| `-p`, `--pages <RANGE>` | pages to read, such as `3` or `2-10` |
| `--password <PASS>` | password of an encrypted PDF |
| `--headers-footers` | keep page numbers and running headers and footers |
| `--pdfium <PATH>` | the PDFium library file (or set `ELPDF_PDFIUM`) |

## What is read

**Reading order.** Characters are grouped into lines and words by position, and the page
is split recursively: at clear gutters between columns of text, which are read one after
the other, and at the widest gaps between blocks, so titles, columns and footnotes keep
their place. A narrow gutter counts too, with line numbers standing in it as patents
print them; the line numbers are left out. A sentence that runs from
the foot of one column to the top of the next, or onto the next page, stays one
paragraph. Words hyphenated at line ends are mended.

**Structure.** Headings come from font size: the largest size is level 1, and short bold
lines at body size are the lowest level. When the PDF has bookmarks, they set the levels
instead: a heading a bookmark points at takes the bookmark's depth, a short line a
bookmark points at becomes a heading, and other headings are placed by their size among
the bookmarked ones. Lines starting with bullets, numbers, letters or
roman numerals become lists, nested by indent; a numbered line in heading-sized type
stays a heading. Tables drawn with lines are read from their grid: text that wraps
inside a cell stays in that cell, and a cell with no line between it and the next row or
column becomes a merged cell. Tables without lines, or with lines only across them, are
found from rows of short pieces of text that line up in columns; justified text, whose
words spread out, does not count. Header and cell text wrapped onto more lines stays in
its row, and a dash in an empty cell stays in its column.
Bold,
italic and monospaced text is kept inline, and blocks set entirely in a monospaced font
become code; hidden text laid over a scan by OCR software is plain text, whatever its
font.

**Clean-up.** Page numbers, lines repeated at the top or bottom of most pages, and lines
in small type set apart at the top or bottom edge are left out; footnotes stay (keep
everything with `headers_footers`). Hyphens at line ends are kept or mended. Superscript citation numbers stay in their
sentence. Ligatures such as "fi" and "tt" are read as their letters, and accents drawn
apart from their letter, as TeX output often has them, join it ("ê", not "eˆ"). Each page is read in the
direction most of its text runs, so a page shown rotated, or a table printed sideways,
reads like any other. The text of a crooked scan is set straight first, so its lines stay
whole. Text running another way, such as labels along a chart axis, is left out.

**Flags.** A page that is mostly a picture with little or no text is flagged `scanned`, so
it can be sent to OCR. A page with three or more columns, or much text running
another way than the rest, is flagged `complex_layout`. A table whose rows have different numbers of cells is flagged
`broken_table`.

## Quality and speed

On [olmOCR-bench](https://huggingface.co/datasets/allenai/olmOCR-bench), 747 real PDF
pages with 3,108 checks written by people, scored with the benchmark's own code (the four
categories with a text layer; the others are scans and LaTeX maths):

| Category | elpdf | PyMuPDF 2.2 | pypdf 7.3 | pdfplumber 0.11 |
|---|---|---|---|---|
| Headers and footers left out | 62.5 | 39.3 | 39.6 | 42.2 |
| Columns in reading order | 65.3 | 55.4 | 54.6 | 10.0 |
| Small text read | 66.7 | 49.1 | 47.3 | 7.7 |
| Table cells next to the right neighbours | 54.5 | 0.1 | 0.1 | 0.1 |
| **Average** | **62.3** | **36.0** | **35.4** | **15.0** |

The rules were tuned on half of the pages; on the other half, held back, elpdf went from
38.8 to 58.2.

Also checked on documents written with python-docx and turned into PDFs by LibreOffice: every
expected heading, list, nested item, table row and column is found in the right form,
running headers and page numbers are removed, and a scanned page is flagged. Compared with
the Python libraries on the checks that apply to plain text, and on reading the text of a
56-page report on the same machine:

| | elpdf | pypdf 7.3 | pdfplumber 0.11 | PyMuPDF 2.2 |
|---|---|---|---|---|
| Columns in reading order | yes | yes | yes | yes |
| Running headers removed | yes | no | no | no |
| Page numbers removed | yes | no | no | no |
| Headings, lists and tables | yes | no | no | no |
| 56 pages | 108 ms | 569 ms | 1,571 ms | 117 ms |

elpdf times include starting the command and loading PDFium. See [bench/](https://github.com/eryzan-labs/readers/tree/main/bench) to
reproduce them.

## Scope

Text is read from the PDF's text layer; elpdf does no OCR. Scanned pages are flagged so
they can be sent to an OCR tool. Tables without drawn lines are found from text
alignment, so those without clear columns, or with cells that wrap onto several lines,
may come out as paragraphs or be flagged. Tables drawn as pictures are not read. Mathematical formulas come out as plain
text, not LaTeX. Text in pictures, form fields and annotations is not read. Right-to-left and
vertical scripts are not ordered yet.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
PDFium is distributed under its own BSD-style licence.
