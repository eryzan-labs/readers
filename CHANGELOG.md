# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.3.0] - 2026-12-19

Reading from the web, PDF bookmarks and Word comments. First release on crates.io.

- elweb: reads pages from the web (`Fetcher`, and `elweb <URL>`), obeying robots.txt and
  waiting between requests to a site; reads sitemaps, sitemap indexes and a site's
  sitemaps from robots.txt (`elweb --sitemap`, with `--list`, `--out` and `--max-pages`).
  Pages are decoded from their declared character set. Network code is behind the
  `fetch` feature, on by default.
- elpdf: bookmarks set heading levels when a PDF has them, and turn the short lines they
  point at into headings.
- eloffice: Word comments can be included (`Options::comments`, `--comments`), marked
  `[c1]` in the text and listed at the end with their authors.
- eldoc: `Document::to_json_line` writes a document as JSON on one line.
- The crates are published on crates.io, each with its licence files; install the
  commands with `cargo install elweb eloffice elpdf`.
- Releases include ready-to-run commands for Linux, macOS and Windows on x86-64 and ARM,
  with PDFium bundled for elpdf and SHA-256 checksums.

## [0.2.0] - 2026-12-17

Better tables, rotated pages and reading order in elpdf.

- elpdf: pages are read in the direction most of their text runs, so pages shown
  rotated and tables printed sideways are read instead of left out.
- elpdf: Type 3 fonts that report a size near zero are read at the size of their glyphs.
- elpdf: in tables without lines, header and cell text wrapped onto more lines stays in
  its row; a row with one long cell no longer splits the table; a dash in an empty cell
  stays in its own column.
- elpdf: the text of a crooked scan is set straight before it is read, so tilted pages
  are read instead of left out and their lines stay whole.
- elpdf: lines are built from runs of text in content order, so a line that slopes a
  little no longer mixes with the next; smaller text is joined to a line as raised marks
  only when it is a few characters.
- elpdf: narrow column gutters are found, also with line numbers standing in them, as
  patents have; the line numbers are left out.
- elpdf: hidden text laid over a scan by OCR software is no longer read as code because
  of its Courier font.
- elpdf: accents drawn apart from their letter join it ("ê", not "eˆ").
- eldoc: Markdown output escapes `[` and `]` only where they would make a link or a
  checkbox, so references such as "[1]" stay as they are.
- Benchmarks: elpdf scores 62.3 on olmOCR-bench (was 58.6); columns in reading order
  65.3 (was 60.3), small text 66.7 (was 60.6), tables 54.5 (was 51.7).

## [0.1.0] - 2026-12-17

First release.

- Project set up: workspace, licences, contributing guide, CI.
- eldoc: document model (headings, paragraphs, lists, tables, code, quotes, images,
  page breaks, inline formatting, origins and flags).
- eldoc: Markdown and plain-text output.
- eldoc: versioned JSON output and input (`json` feature, on by default), documented in
  `crates/eldoc/FORMAT.md`.
- eldoc: `chunks()` splits a document into search-ready pieces labelled with their
  heading path.
- elweb: main-content extraction from HTML (boilerplate removal, text scoring,
  conversion to eldoc) with title, author, date, language and canonical URL from
  Open Graph, JSON-LD and meta tags.
- elweb: link lists, galleries, embeds and short fragments inside the article are removed;
  articles split across several containers are joined; figure captions stay with their
  image.
- eldoc: images carry an optional caption; plain-text output leaves images out.
- elweb: wrappers holding real prose are never removed, including posts written with
  `<br>` instead of `<p>`.
- elweb: articles split into one box per paragraph are found whole; short link-only
  lines ("Read more: ...") are dropped; a page's JSON-LD `articleBody` is used when the
  markup holds much less text.
- elweb: `elweb` command that prints a page's main text as Markdown, plain text or eldoc
  JSON, from a file or standard input.
- eloffice: reads Word, Excel and PowerPoint files into eldoc documents, with headings,
  nested lists, tables with merged cells, links, footnotes, speaker notes, and slide or
  sheet origins; `eloffice` command.
- elpdf: reads PDFs through PDFium into eldoc documents, in reading order across columns
  and pages, with headings by font size, nested lists, tables from aligned text, page
  origins, and `scanned`, `complex_layout` and `broken_table` flags; running headers and
  page numbers are removed; `elpdf` command.
- eldoc: an image with no description, caption or source is left out of Markdown.
- elpdf: reading order by recursive XY-cut, so titles crossing the columns no longer
  hide them; tables are found inside each region and must line up in columns, so
  justified text is no longer read as a table; small-type lines at page edges are
  removed while footnotes stay; line-end hyphens and picture-font bullets are read.
- elpdf: tables drawn with lines are read from their grid, so wrapped cell text stays in
  its cell and merged cells are kept; tables whose rows are ruled but whose columns are
  not are read too.
- eldoc: tables where a merged cell holds text are written to Markdown as HTML tables,
  and other tables and plain-text rows keep their columns; before, cells after a merged
  cell moved left. `Table::grid()`
  and `Table::has_merged_cells()` added.
- eldoc: Markdown escapes `<` and `_` only where they could start a tag or emphasis.
- Benchmarks: elpdf scores 58.6 on the four text-layer categories of olmOCR-bench
  (PyMuPDF 36.0, pypdf 35.4, pdfplumber 15.0); tables 51.7.
- Benchmarks (`bench/`): F1 0.965 on the Article Extraction Benchmark and 0.902 on the
  trafilatura evaluation set, at about 1.3 ms per page.

[Unreleased]: https://github.com/eryzan-labs/readers/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/eryzan-labs/readers/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/eryzan-labs/readers/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/eryzan-labs/readers/releases/tag/v0.1.0
