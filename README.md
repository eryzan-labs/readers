# Eryzan Labs readers

[![CI](https://github.com/eryzan-labs/readers/actions/workflows/ci.yml/badge.svg)](https://github.com/eryzan-labs/readers/actions/workflows/ci.yml)

Fast, dependable document readers in Rust. They turn web pages, Office files and PDFs
into clean, structured text for AI, search and data tools.

| Crate | What it does | Status |
|---|---|---|
| [`eldoc`](crates/eldoc) | Shared document format: headings, paragraphs, lists, tables, sources | Ready for review |
| [`elweb`](crates/elweb) | Clean main text from web pages, as a library and a command | Ready for review |
| [`eloffice`](crates/eloffice) | Word, Excel and PowerPoint files, as a library and a command | Ready for review |
| [`elpdf`](crates/elpdf) | PDFs in reading order, with hard pages flagged, as a library and a command | Ready for review |

## Build from source

```bash
cargo build
cargo test
```

## Contributing

Issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual
licensed as above, without any additional terms or conditions.
