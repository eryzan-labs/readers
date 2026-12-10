//! Puts list paragraphs together into nested lists.

use eldoc::{Block, BlockKind, ListItem};

/// A body item before lists are put together.
pub(crate) enum Item {
    Block(Block),
    List {
        level: u8,
        ordered: bool,
        blocks: Vec<Block>,
    },
}

/// Puts list paragraphs together into nested lists.
pub(crate) fn finish(items: Vec<Item>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut stack: Vec<(u8, bool, Vec<ListItem>)> = Vec::new();
    for item in items {
        match item {
            Item::Block(block) => {
                close_lists(&mut stack, &mut out, None);
                out.push(block);
            }
            Item::List {
                level,
                ordered,
                blocks,
            } => {
                close_lists(&mut stack, &mut out, Some(level));
                // A numbered list right after a bulleted one (or the other way
                // round) at the same level is a new list.
                if stack
                    .last()
                    .is_some_and(|(l, o, _)| *l == level && *o != ordered)
                {
                    close_top(&mut stack, &mut out);
                }
                if stack.last().is_none_or(|(l, _, _)| *l < level) {
                    stack.push((level, ordered, Vec::new()));
                }
                let top = stack.last_mut().expect("pushed above");
                top.2.push(ListItem { blocks });
            }
        }
    }
    close_lists(&mut stack, &mut out, None);
    merge_adjacent(out)
}

/// Closes open lists deeper than `level` (all of them for `None`).
fn close_lists(
    stack: &mut Vec<(u8, bool, Vec<ListItem>)>,
    out: &mut Vec<Block>,
    level: Option<u8>,
) {
    while stack
        .last()
        .is_some_and(|(l, _, _)| level.is_none_or(|level| *l > level))
    {
        close_top(stack, out);
    }
}

/// Closes the innermost open list, putting it inside its parent's last item.
fn close_top(stack: &mut Vec<(u8, bool, Vec<ListItem>)>, out: &mut Vec<Block>) {
    let Some((_, ordered, items)) = stack.pop() else {
        return;
    };
    let list = Block::new(BlockKind::List { ordered, items });
    match stack.last_mut() {
        Some((_, _, parent)) => match parent.last_mut() {
            Some(item) => item.blocks.push(list),
            None => parent.push(ListItem { blocks: vec![list] }),
        },
        None => out.push(list),
    }
}

/// Joins consecutive code paragraphs into one code block, and consecutive
/// quote paragraphs into one quote.
fn merge_adjacent(blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for block in blocks {
        match (out.last_mut().map(|b| &mut b.kind), block.kind) {
            (
                Some(BlockKind::Code { text, .. }),
                BlockKind::Code {
                    text: more,
                    language: None,
                },
            ) => {
                text.push('\n');
                text.push_str(&more);
            }
            (Some(BlockKind::Quote { blocks }), BlockKind::Quote { blocks: more }) => {
                blocks.extend(more);
            }
            (_, kind) => out.push(Block {
                kind,
                origin: block.origin,
                flags: block.flags,
            }),
        }
    }
    out
}
