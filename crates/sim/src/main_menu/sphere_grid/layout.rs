//! The grid's layout (a45570): the clusters (the stone discs the nodes sit on), the nodes and the links between
//! them, out of menu/abmap/dat01–03 (set 0x25 files 9–11, by the settings' grid type). Each node keeps what the
//! grid does with it at run time: its panel (the save's), who activated it, the marks the screen sets, the moves
//! to it.

/// A cell of the grid's 20-wide index: (x + 0xa00) / 256 + (y + 0x920) / 256 · 20.
fn cell(x: i16, y: i16) -> i16 {
    ((i32::from(x) + 0xa00) / 256 + (i32::from(y) + 0x920) / 256 * 20) as i16
}

/// No panel (a removed node), and no link anchor.
pub const NONE: u16 = 0xffff;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cluster {
    pub x: i16,
    pub y: i16,
    /// The third word (the cluster's height).
    pub z: i16,
    /// The kind (its size and picture: 0–7).
    pub kind: u16,
}

/// A node (+0x808, 0x28 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub x: i16,
    pub y: i16,
    /// The file's third and fifth words (+4, +8).
    pub z: i16,
    pub word8: i16,
    /// +6: the panel (panel.bin record), [`NONE`] for no node.
    pub panel: u16,
    /// +0xa: the cell.
    pub cell: i16,
    /// +0xc: the links that end here (up to five, in the file's order).
    pub links: Vec<usize>,
    /// +0x21: the characters who activated it, one bit each.
    pub activated: u8,
    /// +0x22: the screen's marks (1 / 2 may be reached, 3 the two together; 4 / 8 …).
    pub marks: u8,
    /// +0x24: the moves it takes to get here (a474d0), 0xffff unreached.
    pub moves: u16,
    /// +0x26: the index counted from the last node, its ten bits reversed, << 6.
    pub order: u16,
}

/// A link (+0xa808, 0x14 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub a: u16,
    pub b: u16,
    /// +4: the node the curve bends around ([`NONE`]: straight).
    pub anchor: u16,
    pub word6: u16,
    /// +8 / +0xa: the ends' cells.
    pub cells: [i16; 2],
    /// +0xc: the characters who travelled it, one bit each.
    pub travelled: u8,
    /// +0xd: the points of its line.
    pub points: u8,
    /// +0xe: the screen's marks (1 / 4 on a path being weighed, 8 travelled this move; the high four kept).
    pub marks: u8,
    /// +0x10: where its line's points start in the line buffer.
    pub line: usize,
}

impl Link {
    /// The other end.
    pub fn other(&self, n: u16) -> u16 {
        if self.a == n { self.b } else { self.a }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub clusters: Vec<Cluster>,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

fn i16_at(d: &[u8], at: usize) -> i16 {
    d.get(at..at + 2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]]))
}

impl Layout {
    /// a45570: the file ('1', then the counts) and eiAbmStart's links per node. Links with equal ends or ends out
    /// of the nodes are left out. None when the file is not a layout.
    pub fn parse(d: &[u8]) -> Option<Layout> {
        if d.first() != Some(&b'1') {
            return None;
        }
        let count = |at| usize::try_from(i16_at(d, at)).unwrap_or(0);
        let (nc, nn, nl) = (count(2), count(4), count(6));
        let mut at = 0x10;
        let clusters = (0..nc)
            .map(|i| {
                let r = at + i * 16;
                Cluster {
                    x: i16_at(d, r),
                    y: i16_at(d, r + 2),
                    z: i16_at(d, r + 4),
                    kind: i16_at(d, r + 6) as u16,
                }
            })
            .collect();
        at += nc * 16;
        let nodes = (0..nn)
            .map(|i| {
                let r = at + i * 12;
                let (x, y) = (i16_at(d, r), i16_at(d, r + 2));
                // The ten bits reversed of the index counted from the last node.
                let i = (nn - 1 - i) as u32;
                let rev = (0..10).fold(0u16, |v, k| v | (u16::from(i >> k & 1 != 0) << (9 - k)));
                Node {
                    x,
                    y,
                    z: i16_at(d, r + 4),
                    panel: i16_at(d, r + 6) as u16,
                    word8: i16_at(d, r + 8),
                    cell: cell(x, y),
                    links: Vec::new(),
                    activated: 0,
                    marks: 0,
                    moves: 0,
                    order: rev << 6,
                }
            })
            .collect::<Vec<Node>>();
        at += nn * 12;
        let mut links = Vec::new();
        for i in 0..nl {
            let r = at + i * 8;
            let (a, b) = (i16_at(d, r) as u16, i16_at(d, r + 2) as u16);
            if a != b && usize::from(a) < nn && usize::from(b) < nn {
                let (na, nb) = (&nodes[usize::from(a)], &nodes[usize::from(b)]);
                links.push(Link {
                    a,
                    b,
                    anchor: i16_at(d, r + 4) as u16,
                    word6: i16_at(d, r + 6) as u16,
                    cells: [na.cell, nb.cell],
                    travelled: 0,
                    points: 0,
                    marks: 0,
                    line: 0,
                });
            }
        }
        let mut layout = Layout { clusters, nodes, links };
        layout.start();
        Some(layout)
    }

    /// eiAbmStart (a5b140): each node with a panel keeps the links that end at it (the first five).
    fn start(&mut self) {
        for (i, n) in self.nodes.iter_mut().enumerate() {
            if n.panel == NONE {
                continue;
            }
            n.links = self
                .links
                .iter()
                .enumerate()
                .filter(|(_, l)| usize::from(l.a) == i || usize::from(l.b) == i)
                .map(|(k, _)| k)
                .take(5)
                .collect();
        }
    }

    /// a5ae40: the clusters' bounds, each by half its size (`sizes` by kind): (min x, min y, max x, max y).
    pub fn bounds(&self, sizes: &[(i16, i16); 8]) -> [f32; 4] {
        let mut b = [0.0f32; 4];
        for c in &self.clusters {
            let (w, h) = sizes.get(usize::from(c.kind)).copied().unwrap_or((0, 0));
            let (w, h) = (i32::from(w) / 2, i32::from(h) / 2);
            let (x, y) = (i32::from(c.x), i32::from(c.y));
            b[0] = b[0].min((x - w) as f32);
            b[1] = b[1].min((y - h) as f32);
            b[2] = b[2].max((w + x) as f32);
            b[3] = b[3].max((h + y) as f32);
        }
        b
    }

    /// a59760: `f` of the node, then of each node a link joins it to, until one says so.
    pub fn node_and_neighbours(&self, n: u16, mut f: impl FnMut(usize) -> bool) {
        if f(usize::from(n)) {
            return;
        }
        for l in &self.links {
            let other = if l.a == n {
                l.b
            } else if l.b == n {
                l.a
            } else {
                continue;
            };
            if f(usize::from(other)) {
                return;
            }
        }
    }

    /// a56e00: from `to` back towards `from`, the next node of the fewest moves on the way (`moves` as a474d0
    /// left them), and the link taken; `from` itself when there.
    pub fn step_towards(&self, from: u16, to: u16) -> (u16, Option<usize>) {
        if from == to {
            return (from, None);
        }
        let mut target = to;
        let mut taken = None;
        loop {
            let (mut best, mut best_moves) = (NONE, NONE);
            for (k, l) in self.links.iter().enumerate() {
                let other = if l.a == target {
                    l.b
                } else if l.b == target {
                    l.a
                } else {
                    continue;
                };
                let m = self.nodes.get(usize::from(other)).map_or(NONE, |n| n.moves);
                if m < best_moves {
                    taken = Some(k);
                    best = other;
                    best_moves = m;
                }
            }
            if best == NONE {
                return (NONE, taken);
            }
            if best == from {
                return (target, taken);
            }
            target = best;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> Vec<u8> {
        let mut d = vec![b'1', 0];
        for v in [1i16, 3, 3] {
            d.extend(v.to_le_bytes());
        }
        d.resize(0x10, 0);
        // A cluster.
        for v in [10i16, 20, 0, 3, 0, 0, 0, 0] {
            d.extend(v.to_le_bytes());
        }
        // Three nodes in a row.
        for x in [0i16, 50, 100] {
            for v in [x, 0, 0, 1, 0, 0] {
                d.extend(v.to_le_bytes());
            }
        }
        // 0–1, 1–2, and one to itself (left out).
        for (a, b) in [(0i16, 1i16), (1, 2), (2, 2)] {
            for v in [a, b, -1, 0] {
                d.extend(v.to_le_bytes());
            }
        }
        d
    }

    #[test]
    fn links_join_nodes() {
        let l = Layout::parse(&file()).unwrap();
        assert_eq!(l.links.len(), 2);
        assert_eq!(l.nodes[1].links, [0, 1]);
        assert_eq!(l.nodes[0].cell, cell(0, 0));
        assert_eq!(l.nodes[1].order, 0x200 << 6);
        assert_eq!(l.nodes[0].order, 0x100 << 6);
    }

    #[test]
    fn the_way_back_takes_fewest_moves() {
        let mut l = Layout::parse(&file()).unwrap();
        for (n, m) in l.nodes.iter_mut().zip([0u16, 4, 8]) {
            n.moves = m;
        }
        // From 0 to 2: the first step is to 1, by the first link.
        assert_eq!(l.step_towards(0, 2), (1, Some(0)));
        assert_eq!(l.step_towards(1, 2), (2, Some(1)));
    }
}
