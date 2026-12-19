# eldoc

A shared document format for AI, search and data tools. Part of [Eryzan Labs readers](https://github.com/eryzan-labs/readers).

Every Eryzan Labs reader (web pages, Office files, PDFs) produces an `eldoc::Document`, so any tool
can use any reader and get the same structure: headings, paragraphs, lists, tables, code,
quotes and images, with where each block came from and warnings for content that could not be
read with confidence.

## Example

Add it to your project with `cargo add eldoc`.

```rust
use eldoc::{Block, BlockKind, Document, Table};

let doc = Document::new()
    .titled("Refund policy")
    .with(Block::heading(1, "Refund policy"))
    .with(Block::paragraph("Refunds above 50,000 need approval from finance."))
    .with(Block::list(false, ["Within 30 days", "Original receipt"]))
    .with(Block::new(BlockKind::Table(Table::from_rows([
        ["Amount", "Approver"],
        ["Up to 50,000", "Team lead"],
    ]))));

println!("{}", doc.to_markdown());
```

Output:

```markdown
# Refund policy

Refunds above 50,000 need approval from finance.

- Within 30 days
- Original receipt

| Amount | Approver |
| --- | --- |
| Up to 50,000 | Team lead |
```

## Outputs

| Method | Output |
|---|---|
| `to_markdown()` | GitHub-flavoured Markdown, with tables (HTML tables when a merged cell holds text) |
| `to_text()` | Plain text, no formatting marks |
| `to_json()` / `from_json()` | Versioned JSON, described in [FORMAT.md](https://github.com/eryzan-labs/readers/blob/main/crates/eldoc/FORMAT.md) |
| `to_json_line()` | The same JSON on one line, for JSON Lines files |
| `chunks()` | Search-ready pieces labelled with their heading path, such as `Handbook › Refunds › Limits` |

## Features

| Feature | Default | What it adds |
|---|---|---|
| `json` | yes | `to_json` and `from_json` (uses `serde_json`) |
| `serde` | with `json` | `Serialize` and `Deserialize` for every type |

To use eldoc without any dependencies: `eldoc = { version = "0.2", default-features = false }`.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.
