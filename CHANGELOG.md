# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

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
