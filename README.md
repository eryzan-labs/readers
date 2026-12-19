# Eryzan Labs readers

[![CI](https://github.com/eryzan-labs/readers/actions/workflows/ci.yml/badge.svg)](https://github.com/eryzan-labs/readers/actions/workflows/ci.yml)

Fast, dependable document readers in Rust. They turn web pages, Office files and PDFs
into clean, structured text for AI, search and data tools.

| Crate | What it does | Package |
|---|---|---|
| [`eldoc`](crates/eldoc) | Shared document format: headings, paragraphs, lists, tables, sources | [crates.io](https://crates.io/crates/eldoc) |
| [`elweb`](crates/elweb) | Clean main text from web pages, as a library and a command | [crates.io](https://crates.io/crates/elweb) |
| [`eloffice`](crates/eloffice) | Word, Excel and PowerPoint files, as a library and a command | [crates.io](https://crates.io/crates/eloffice) |
| [`elpdf`](crates/elpdf) | PDFs in reading order, with hard pages flagged, as a library and a command | [crates.io](https://crates.io/crates/elpdf) |

## Download

The commands `elweb`, `eloffice` and `elpdf` are ready to run for Linux, macOS and
Windows (x86-64 and ARM) on the [releases page](https://github.com/eryzan-labs/readers/releases/latest). Each download holds all three
commands and the PDFium library elpdf needs; keep them in the same folder.

```bash
tar -xzf readers-0.3.0-aarch64-apple-darwin.tar.gz
cd readers-0.3.0-aarch64-apple-darwin
./elpdf report.pdf > report.md
```

On macOS, files downloaded with a browser are blocked until you allow them; run
`xattr -dr com.apple.quarantine readers-*` on the unpacked folder first. Each release
lists the SHA-256 checksums of its files in `SHA256SUMS.txt`.

## Install with Cargo

```bash
cargo install elweb eloffice elpdf     # the commands
cargo add elpdf                        # a reader as a library in your project
```

elpdf needs the PDFium library at run time; the downloads above include it, and the
[elpdf README](crates/elpdf) explains where else to get it.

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
