# elpdf

Read PDF files into clean, structured text. Part of
[Eryzan readers](https://github.com/eryzanlabs/readers).

A PDF stores characters at positions on a page, not paragraphs or tables. elpdf rebuilds
the structure from the layout and returns an [`eldoc`](../eldoc) document: headings,
paragraphs, nested lists and tables, in reading order, with the page number on every
block and the file's title, author and date. Where it cannot be sure, it says so with a
flag instead of guessing: scanned pages, layouts with many columns, and tables whose rows
do not line up.

## PDFium

elpdf reads PDFs with [PDFium](https://pdfium.googlesource.com/pdfium/), the PDF engine
of Chromium, which it loads at run time. Download the library for your system from
[pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (for example
`pdfium-mac-arm64.tgz` or `pdfium-linux-x64.tgz`) and either:

- set `ELPDF_PDFIUM` to the library file (`libpdfium.dylib`, `libpdfium.so` or
  `pdfium.dll`) or to its folder;
- put the library next to your program, or in a `lib` folder beside it;
- or call `elpdf::set_library(path)` before reading the first PDF.

## Example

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

**Reading order.** Characters are grouped into lines and words by position. Clear gutters
between blocks of text mark columns, which are read one after the other; full-width
headings and text above or below the columns stay in place. A sentence that runs from
the foot of one column to the top of the next, or onto the next page, stays one
paragraph. Words hyphenated at line ends are mended.

**Structure.** Headings come from font size: the largest size is level 1, and short bold
lines at body size are the lowest level. Lines starting with bullets, numbers, letters or
roman numerals become lists, nested by indent; a numbered line in heading-sized type
stays a heading. Rows of short, separate pieces of text that line up become tables. Bold,
italic and monospaced text is kept inline, and blocks set entirely in a monospaced font
become code.

**Clean-up.** Page numbers and lines repeated at the top or bottom of most pages are left
out (keep them with `headers_footers`). Superscript citation numbers stay in their
sentence. Ligatures such as "fi" and "tt" are read as their letters. Rotated text, such as
labels along a chart axis, is left out.

**Flags.** A page that is mostly a picture with little or no text is flagged `scanned`, so
it can be sent to OCR. A page with three or more columns, or mostly rotated text, is
flagged `complex_layout`. A table whose rows have different numbers of cells is flagged
`broken_table`.

## Quality and speed

Checked on documents written with python-docx and turned into PDFs by LibreOffice: every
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

elpdf times include starting the command and loading PDFium. See [bench/](../../bench) to
reproduce them.

## Scope

Text is read from the PDF's text layer; elpdf does no OCR. Scanned pages are flagged so
they can be sent to an OCR tool. Tables are found from text alignment, so tables without
clear columns, or with cells that wrap onto several lines, may come out as paragraphs or
be flagged. Text in pictures, form fields and annotations is not read. Right-to-left and
vertical scripts are not ordered yet.

## License

Licensed under either of [Apache License 2.0](../../LICENSE-APACHE) or [MIT](../../LICENSE-MIT), at your option.
PDFium is distributed under its own BSD-style licence.
