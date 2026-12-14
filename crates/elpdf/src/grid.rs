//! Tables drawn as grids: rows and columns found from the lines drawn
//! around and between their cells.

use crate::page::Rule;

/// Lines whose positions differ by less than this are one line.
const SNAP: f32 = 2.0;
/// How far a line may stop short of a line it meets.
const REACH: f32 = 3.0;

/// The rows and columns of a ruled table.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Grid {
    /// Column edges, left to right.
    pub xs: Vec<f32>,
    /// Row edges, top to bottom.
    pub ys: Vec<f32>,
    /// For each row, the column edges drawn across it (indexes into `xs`,
    /// always with the first and last). Missing edges join cells.
    pub splits: Vec<Vec<usize>>,
    /// True when lines run across the grid between its rows, as in a
    /// table, rather than only around and down it.
    pub ruled_rows: bool,
    /// The horizontal lines.
    across: Vec<Line>,
}

impl Grid {
    pub fn x0(&self) -> f32 {
        self.xs[0]
    }

    pub fn x1(&self) -> f32 {
        self.xs[self.xs.len() - 1]
    }

    pub fn top(&self) -> f32 {
        self.ys[0]
    }

    pub fn bottom(&self) -> f32 {
        self.ys[self.ys.len() - 1]
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x > self.x0() && x < self.x1() && y > self.top() && y < self.bottom()
    }

    /// True when a line is drawn along the top of `row` between `x0` and `x1`.
    pub fn ruled_above(&self, row: usize, x0: f32, x1: f32) -> bool {
        let (y, mid) = (self.ys[row], (x0 + x1) / 2.0);
        self.across
            .iter()
            .any(|l| (l.at - y).abs() <= 2.0 * SNAP && l.from <= mid && l.to >= mid)
    }

    /// The row and the cell (its first and last column) at a point inside
    /// the grid.
    pub fn cell_at(&self, x: f32, y: f32) -> (usize, usize, usize) {
        let row = band(&self.ys, y);
        let col = band(&self.xs, x);
        let splits = &self.splits[row];
        let after = splits
            .iter()
            .position(|&s| s > col)
            .unwrap_or(splits.len() - 1);
        let first = splits[after.saturating_sub(1)];
        let last = splits[after].max(first + 1) - 1;
        (row, first, last)
    }
}

/// The band between two edges that holds `v`.
fn band(edges: &[f32], v: f32) -> usize {
    let i = edges.partition_point(|&e| e <= v);
    i.clamp(1, edges.len() - 1) - 1
}

/// A line: its position across, and where it starts and ends along.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Line {
    at: f32,
    from: f32,
    to: f32,
}

/// Joins lines that lie on top of each other or continue each other.
fn merge(mut lines: Vec<Line>) -> Vec<Line> {
    lines.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let mut j = i + 1;
        while j < lines.len() && lines[j].at - lines[j - 1].at <= SNAP {
            j += 1;
        }
        let mut group = lines[i..j].to_vec();
        let at = group.iter().map(|l| l.at).sum::<f32>() / group.len() as f32;
        group.sort_by(|a, b| a.from.total_cmp(&b.from));
        let mut current: Option<(f32, f32)> = None;
        for l in group {
            current = match current {
                Some((from, to)) if l.from <= to + SNAP => Some((from, to.max(l.to))),
                Some((from, to)) => {
                    out.push(Line { at, from, to });
                    Some((l.from, l.to))
                }
                None => Some((l.from, l.to)),
            };
        }
        if let Some((from, to)) = current {
            out.push(Line { at, from, to });
        }
        i = j;
    }
    out
}

fn crosses(h: &Line, v: &Line) -> bool {
    v.at >= h.from - REACH && v.at <= h.to + REACH && h.at >= v.from - REACH && h.at <= v.to + REACH
}

/// Positions with near ones merged, in order.
fn edges(mut values: Vec<f32>) -> Vec<f32> {
    values.sort_by(f32::total_cmp);
    let mut out: Vec<f32> = Vec::new();
    for v in values {
        match out.last() {
            Some(last) if v - last <= 2.0 * SNAP => {}
            _ => out.push(v),
        }
    }
    out
}

/// Grids of crossing lines with at least two columns, or with lines between
/// at least three rows.
pub(crate) fn find(rules: &[Rule]) -> Vec<Grid> {
    let mut hs = Vec::new();
    let mut vs = Vec::new();
    for r in rules {
        if r.is_horizontal() {
            hs.push(Line {
                at: (r.top + r.bottom) / 2.0,
                from: r.x0,
                to: r.x1,
            });
        } else {
            vs.push(Line {
                at: (r.x0 + r.x1) / 2.0,
                from: r.top,
                to: r.bottom,
            });
        }
    }
    let hs = merge(hs);
    let vs = merge(vs);
    if hs.is_empty() || vs.is_empty() {
        return Vec::new();
    }

    // Lines that meet, directly or through others, form one grid.
    let mut parent: Vec<usize> = (0..hs.len() + vs.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (i, h) in hs.iter().enumerate() {
        for (j, v) in vs.iter().enumerate() {
            if crosses(h, v) {
                let (a, b) = (root(&mut parent, i), root(&mut parent, hs.len() + j));
                parent[a] = b;
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, (Vec<Line>, Vec<Line>)> = Default::default();
    for (i, h) in hs.iter().enumerate() {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().0.push(*h);
    }
    for (j, v) in vs.iter().enumerate() {
        let r = root(&mut parent, hs.len() + j);
        groups.entry(r).or_default().1.push(*v);
    }

    let mut grids = Vec::new();
    for (h, v) in groups.into_values() {
        if h.is_empty() || v.is_empty() {
            continue;
        }
        let left = h.iter().map(|l| l.from).fold(f32::MAX, f32::min);
        let right = h.iter().map(|l| l.to).fold(f32::MIN, f32::max);
        let top = v.iter().map(|l| l.from).fold(f32::MAX, f32::min);
        let bottom = v.iter().map(|l| l.to).fold(f32::MIN, f32::max);
        let xs = edges(v.iter().map(|l| l.at).chain([left, right]).collect());
        let ys = edges(h.iter().map(|l| l.at).chain([top, bottom]).collect());
        if xs.len() < 2 || ys.len() < 2 || right - left < 30.0 || bottom - top < 8.0 {
            continue;
        }
        // Inner row edges with a line across most of the width.
        let across = ys[1..ys.len() - 1]
            .iter()
            .filter(|&&y| {
                h.iter()
                    .filter(|l| (l.at - y).abs() <= 2.0 * SNAP)
                    .map(|l| l.to - l.from)
                    .sum::<f32>()
                    >= 0.6 * (right - left)
            })
            .count();
        let ruled_rows = across >= 2;
        // A box with lines between its rows is a table even when its
        // columns are not drawn; a plain box is not.
        if xs.len() < 3 && !ruled_rows {
            continue;
        }
        let last = xs.len() - 1;
        let splits = ys
            .windows(2)
            .map(|w| {
                let mid = (w[0] + w[1]) / 2.0;
                (0..=last)
                    .filter(|&k| {
                        k == 0
                            || k == last
                            || v.iter().any(|l| {
                                (l.at - xs[k]).abs() <= 2.0 * SNAP
                                    && l.from <= mid + REACH
                                    && l.to >= mid - REACH
                            })
                    })
                    .collect()
            })
            .collect();
        grids.push(Grid {
            xs,
            ys,
            splits,
            ruled_rows,
            across: h,
        });
    }
    grids
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(y: f32, x0: f32, x1: f32) -> Rule {
        Rule {
            x0,
            x1,
            top: y - 0.25,
            bottom: y + 0.25,
        }
    }

    fn v(x: f32, top: f32, bottom: f32) -> Rule {
        Rule {
            x0: x - 0.25,
            x1: x + 0.25,
            top,
            bottom,
        }
    }

    #[test]
    fn full_grid() {
        let mut rules: Vec<Rule> = [100.0, 120.0, 140.0]
            .iter()
            .map(|&y| h(y, 50.0, 350.0))
            .collect();
        rules.extend([50.0, 150.0, 350.0].iter().map(|&x| v(x, 100.0, 140.0)));
        let grids = find(&rules);
        assert_eq!(grids.len(), 1);
        let g = &grids[0];
        assert_eq!(g.xs.len(), 3);
        assert_eq!(g.ys.len(), 3);
        assert_eq!(g.cell_at(200.0, 130.0), (1, 1, 1));
        assert_eq!(g.cell_at(60.0, 105.0), (0, 0, 0));
    }

    #[test]
    fn missing_edge_joins_cells() {
        // The middle line only crosses the second row.
        let mut rules: Vec<Rule> = [100.0, 120.0, 140.0]
            .iter()
            .map(|&y| h(y, 50.0, 350.0))
            .collect();
        rules.extend([
            v(50.0, 100.0, 140.0),
            v(150.0, 120.0, 140.0),
            v(350.0, 100.0, 140.0),
        ]);
        let g = &find(&rules)[0];
        assert_eq!(g.cell_at(200.0, 110.0), (0, 0, 1));
        assert_eq!(g.cell_at(200.0, 130.0), (1, 1, 1));
    }

    #[test]
    fn rows_ruled_without_columns() {
        let mut rules: Vec<Rule> = [100.0, 120.0, 140.0, 160.0]
            .iter()
            .map(|&y| h(y, 50.0, 350.0))
            .collect();
        rules.extend([v(50.0, 100.0, 160.0), v(350.0, 100.0, 160.0)]);
        let grids = find(&rules);
        assert_eq!(grids.len(), 1);
        assert_eq!(grids[0].xs.len(), 2);
        assert!(grids[0].ruled_rows);
    }

    #[test]
    fn a_box_is_not_a_table() {
        let rules = vec![
            h(100.0, 50.0, 350.0),
            h(200.0, 50.0, 350.0),
            v(50.0, 100.0, 200.0),
            v(350.0, 100.0, 200.0),
        ];
        assert!(find(&rules).is_empty());
    }

    #[test]
    fn lines_drawn_in_pieces_are_joined() {
        let mut rules = vec![
            h(100.0, 50.0, 150.0),
            h(100.2, 150.0, 350.0),
            h(140.0, 50.0, 350.0),
        ];
        rules.extend([50.0, 150.0, 350.0].iter().map(|&x| v(x, 100.0, 140.0)));
        let grids = find(&rules);
        assert_eq!(grids.len(), 1);
        assert_eq!(grids[0].ys.len(), 2);
    }
}
