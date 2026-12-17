use eldoc::{Block, BlockKind, Cell, Document, Flag, Inline, ListItem, Origin, Table};

fn sample() -> Document {
    Document::new()
        .titled("Handbook")
        .with(Block::heading(1, "Refunds"))
        .with(Block::new(BlockKind::Paragraph {
            content: vec![
                Inline::text("Refunds need "),
                Inline::Strong {
                    content: vec![Inline::text("finance")],
                },
                Inline::text(" approval. See "),
                Inline::Link {
                    content: vec![Inline::text("the policy")],
                    url: "https://example.com/policy".into(),
                },
                Inline::text("."),
            ],
        }))
        .with(Block::list(true, ["Check the receipt", "Approve"]))
        .with(Block::new(BlockKind::Table(Table::from_rows([
            ["Amount", "Approver"],
            ["Up to 50,000", "Team lead"],
        ]))))
        .with(Block::code(Some("sql"), "SELECT * FROM refunds;"))
}

#[test]
fn markdown_full_document() {
    let expected = "\
# Refunds

Refunds need **finance** approval. See [the policy](https://example.com/policy).

1. Check the receipt
2. Approve

| Amount | Approver |
| --- | --- |
| Up to 50,000 | Team lead |

```sql
SELECT * FROM refunds;
```
";
    assert_eq!(sample().to_markdown(), expected);
}

#[test]
fn text_full_document() {
    let expected = "\
Refunds

Refunds need finance approval. See the policy.

- Check the receipt
- Approve

Amount\tApprover
Up to 50,000\tTeam lead

SELECT * FROM refunds;
";
    assert_eq!(sample().to_text(), expected);
}

#[test]
fn nested_list_is_indented() {
    let inner = Block::list(false, ["Child"]);
    let doc = Document::new().with(Block::new(BlockKind::List {
        ordered: false,
        items: vec![ListItem {
            blocks: vec![Block::paragraph("Parent"), inner],
        }],
    }));
    assert_eq!(doc.to_markdown(), "- Parent\n  - Child\n");
}

#[test]
fn special_characters_are_escaped() {
    let doc = Document::new()
        .with(Block::paragraph("# not a heading"))
        .with(Block::paragraph("1. not a list"))
        .with(Block::paragraph("a *star* and [brackets]"))
        .with(Block::paragraph(
            "as in [1], [2] and [3](not a link), [x] or [4]: here",
        ));
    assert_eq!(
        doc.to_markdown(),
        "\\# not a heading\n\n1\\. not a list\n\na \\*star\\* and [brackets]\n\n\
         as in [1], [2] and [3\\](not a link), \\[x] or [4\\]: here\n"
    );
}

#[test]
fn table_pipes_are_escaped_and_short_rows_padded() {
    let table = Table {
        header_rows: 1,
        rows: vec![
            vec![Cell::text("a|b"), Cell::text("c")],
            vec![Cell::text("only one")],
        ],
    };
    let doc = Document::new().with(Block::new(BlockKind::Table(table)));
    assert_eq!(
        doc.to_markdown(),
        "| a\\|b | c |\n| --- | --- |\n| only one |  |\n"
    );
}

#[test]
fn code_fence_grows_when_code_contains_backticks() {
    let doc = Document::new().with(Block::code(None, "```\ninner\n```"));
    assert_eq!(doc.to_markdown(), "````\n```\ninner\n```\n````\n");
}

#[test]
fn quote_prefixes_every_line() {
    let doc = Document::new().with(Block::new(BlockKind::Quote {
        blocks: vec![Block::paragraph("One"), Block::paragraph("Two")],
    }));
    assert_eq!(doc.to_markdown(), "> One\n>\n> Two\n");
}

#[test]
fn origin_and_flags_are_kept() {
    let block = Block::paragraph("Scanned page")
        .at(Origin::Page { page: 4 })
        .flagged(Flag::Scanned);
    assert_eq!(block.origin, Some(Origin::Page { page: 4 }));
    assert_eq!(block.flags, vec![Flag::Scanned]);
}

#[test]
fn image_caption_in_markdown_but_not_in_text() {
    let doc = Document::new()
        .with(Block::paragraph("Before."))
        .with(Block::new(BlockKind::Image {
            alt: "Chart".into(),
            src: Some("chart.png".into()),
            caption: Some("Sales by month.".into()),
        }));
    assert_eq!(
        doc.to_markdown(),
        "Before.\n\n![Chart](chart.png)\n*Sales by month.*\n"
    );
    assert_eq!(doc.to_text(), "Before.\n");
}

#[test]
fn empty_image_placeholder_is_left_out_of_markdown() {
    let doc = Document::new()
        .with(Block::paragraph("Before."))
        .with(
            Block::new(BlockKind::Image {
                alt: String::new(),
                src: None,
                caption: None,
            })
            .flagged(Flag::Scanned),
        )
        .with(Block::paragraph("After."));
    assert_eq!(doc.to_markdown(), "Before.\n\nAfter.\n");
}

#[test]
fn markdown_escapes_only_where_needed() {
    let doc = Document::new()
        .with(Block::paragraph(
            "p < 0.05 and x_max, but <b> and _note_ and a*b",
        ))
        .with(Block::paragraph("> not a quote"));
    assert_eq!(
        doc.to_markdown(),
        "p < 0.05 and x_max, but \\<b> and \\_note\\_ and a\\*b\n\n\\> not a quote\n"
    );
}

#[test]
fn merged_cells_keep_their_columns() {
    let cell = |text: &str, col_span: u32, row_span: u32| Cell {
        content: vec![Inline::text(text)],
        col_span,
        row_span,
    };
    let table = Table {
        header_rows: 1,
        rows: vec![
            vec![cell("Group", 1, 1), cell("Name", 1, 1), cell("Value", 1, 1)],
            vec![cell("A", 1, 2), cell("one", 1, 1), cell("1", 1, 1)],
            vec![cell("two", 1, 1), cell("2", 1, 1)],
            vec![cell("Total", 2, 1), cell("3", 1, 1)],
        ],
    };
    let grid = table.grid();
    assert!(grid.iter().all(|row| row.len() == 3));
    assert!(grid[2][0].is_none());
    assert_eq!(
        grid[2][1].map(|c| &c.content),
        Some(&vec![Inline::text("two")])
    );

    let doc = Document::new().with(Block::new(BlockKind::Table(table)));
    let md = doc.to_markdown();
    assert!(md.starts_with("<table>\n<tr><th>Group</th>"), "{md}");
    assert!(md.contains("<td rowspan=\"2\">A</td>"), "{md}");
    assert!(md.contains("<tr><td>two</td><td>2</td></tr>"), "{md}");
    assert!(md.contains("<td colspan=\"2\">Total</td>"), "{md}");
    assert!(doc.to_text().contains("\ttwo\t2"), "{}", doc.to_text());
}

#[test]
fn empty_merged_cells_stay_in_a_pipe_table() {
    let mut total = Cell::text("");
    total.col_span = 2;
    let table = Table {
        header_rows: 1,
        rows: vec![
            vec![Cell::text("Item"), Cell::text("Cost"), Cell::text("Due")],
            vec![Cell::text("Total"), total],
        ],
    };
    let md = Document::new()
        .with(Block::new(BlockKind::Table(table)))
        .to_markdown();
    assert_eq!(
        md,
        "| Item | Cost | Due |\n| --- | --- | --- |\n| Total |  |  |\n"
    );
}
