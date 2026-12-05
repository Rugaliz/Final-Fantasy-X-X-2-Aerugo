//! What a sphere may do where, and the moves (a474d0 / a47560, a49310 / a49440 / a5b400 / a5b490,
//! abmap_special_sphere_select_check a5d120).

use aerugo_formats::KernelTable;

use super::layout::{Layout, NONE};

/// A panel.bin record's fields.
pub mod panel {
    /// +8 its help, +0x10 what it raises (0x8000 a lock), +0x12 a command, +0x14 by how much, +0x16 its picture
    /// (the sphe0xx.an2 of it; 1 an empty node, 0x10–0x12 / 0 the locks).
    pub const RAISES: usize = 0x10;
    pub const COMMAND: usize = 0x12;
    pub const AMOUNT: usize = 0x14;
    pub const PICTURE: usize = 0x16;
    pub const LOCK: u16 = 0x8000;
}

/// A sphere.bin record's fields: +0xa (u16) what it activates (the panel's raise bits), +0xc 0x20 anywhere on the grid
/// (else the node and its neighbours), +0xd its special kind (0 none).
pub mod sphere {
    pub const ACTIVATES: usize = 0xa;
    pub const REACH: usize = 0xc;
    pub const SPECIAL: usize = 0xd;
    pub const ANYWHERE: u8 = 0x20;
}

/// The item.bin field that names an item's sphere.bin record (0xff: not a sphere).
pub const ITEM_SPHERE: usize = 0x5d;

pub fn rec(t: &KernelTable, id: u32) -> &[u8] {
    crate::battle::kernel_record(t, id & 0xfff).map_or(&[], |r| r.bytes)
}

pub fn byte(r: &[u8], at: usize) -> u8 {
    r.get(at).copied().unwrap_or(0)
}

pub fn word(r: &[u8], at: usize) -> u16 {
    r.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

/// The tables the rules read.
#[derive(Debug, Clone, Copy)]
pub struct Kernel<'a> {
    pub panel: &'a KernelTable,
    pub sphere: &'a KernelTable,
    pub items: &'a KernelTable,
}

/// A sphere the character means to use (the context a49440 weighs nodes by).
#[derive(Debug)]
pub struct Use<'a> {
    pub sphere: &'a [u8],
    pub chr: u8,
    /// The characters' nodes (abmap_get_chr_point: [`NONE`] for those not joined).
    pub points: [u16; 7],
    pub joined: u8,
}

/// The item's sphere record, if it is one held.
pub fn sphere_of<'a>(k: Kernel<'a>, save: &[u8], item: u16) -> Option<&'a [u8]> {
    if crate::items::item_count(save, item) == 0 {
        return None;
    }
    let i = byte(rec(k.items, u32::from(item)), ITEM_SPHERE);
    (i != 0xff).then(|| rec(k.sphere, u32::from(i))).filter(|r| !r.is_empty())
}

/// abmap_special_sphere_select_check (a5d120): whether a special sphere may be used on node `n`.
fn special_fits(kind: u8, layout: &Layout, n: usize, p: &[u8], u: &Use) -> bool {
    let picture = byte(p, panel::PICTURE);
    let activated = layout.nodes[n].activated;
    let mine = activated & (1 << u.chr) != 0;
    // abmap_check_getpanel_other: another joined character activated it.
    let others = (0..7u8).any(|c| c != u.chr && u.joined & (1 << c) != 0 && activated & (1 << c) != 0);
    let on_it = u.points[usize::from(u.chr)] == n as u16;
    match kind {
        1 => picture == 0x12,
        2 => picture == 0x11,
        3 => picture == 0,
        4 => picture == 0x10,
        5..=7 | 0x10..=0x16 => picture == 1,
        8 => !mine && picture == 0xf && others,
        9 => !mine && picture == 0xe && others,
        10 => !mine && picture == 0xc && others,
        0xb => !mine && picture == 0xd && others,
        0xc => !on_it && mine,
        0xd => !on_it && others,
        0xe => {
            !on_it
                && (0..7u8)
                    .any(|c| c != u.chr && u.joined & (1 << c) != 0 && u.points[usize::from(c)] == n as u16)
        }
        0xf => !on_it && word(p, panel::RAISES) & panel::LOCK == 0,
        0x17 => picture > 1 && picture < 0xc,
        0x18 => !mine && picture > 1 && picture < 0xc && others,
        _ => false,
    }
}

/// a49440: what the sphere would do at node `n` (non-zero: it may be used there).
pub fn fits(k: Kernel, layout: &Layout, n: usize, u: &Use) -> u32 {
    let node = &layout.nodes[n];
    let p = rec(k.panel, u32::from(node.panel));
    let special = byte(u.sphere, sphere::SPECIAL);
    if special != 0 {
        return u32::from(special_fits(special, layout, n, p, u));
    }
    let raises = word(p, panel::RAISES);
    if node.activated & (1 << u.chr) == 0 && raises & panel::LOCK == 0 {
        return u32::from(word(u.sphere, sphere::ACTIVATES) & raises);
    }
    0
}

/// The nodes the sphere reaches from `at`: the whole grid, or the node and its neighbours (a59710 / a59760).
fn reach(layout: &Layout, u: &Use, at: u16) -> Vec<usize> {
    if byte(u.sphere, sphere::REACH) == sphere::ANYWHERE {
        (0..layout.nodes.len()).filter(|&n| layout.nodes[n].panel != NONE).collect()
    } else {
        let mut out = Vec::new();
        layout.node_and_neighbours(at, |n| {
            out.push(n);
            false
        });
        out
    }
}

/// a49310: whether the character may use the sphere anywhere from node `at` (the first node it fits ends it).
pub fn usable(k: Kernel, layout: &Layout, u: &Use, at: u16) -> bool {
    reach(layout, u, at).into_iter().any(|n| layout.nodes[n].panel != NONE && fits(k, layout, n, u) != 0)
}

/// a5b400 / a5b490: marks (`mark`) every node the sphere fits, from node `at`.
pub fn mark_usable(k: Kernel, layout: &mut Layout, u: &Use, at: u16, mark: u8) {
    for n in reach(layout, u, at) {
        if layout.nodes[n].panel != NONE && fits(k, layout, n, u) != 0 {
            layout.nodes[n].marks |= mark;
        }
    }
}

/// a474d0: the moves to each node from `from` within `levels` sphere levels (a link the character travelled
/// costs 1, any other 4, a level 4); links next to a lock (a58df0(2)) are not taken. Nodes keep their cost (+0x24),
/// 0xffff out of reach.
pub fn moves(k: Kernel, layout: &mut Layout, from: u16, levels: u16, chr: u8) {
    for n in layout.nodes.iter_mut() {
        if n.panel != NONE {
            n.moves = NONE;
        }
    }
    for l in layout.links.iter_mut() {
        l.marks &= 0xf0;
    }
    // a58df0(2): the links of the locks.
    for i in 0..layout.nodes.len() {
        let p = layout.nodes[i].panel;
        if p == NONE || word(rec(k.panel, u32::from(p)), panel::RAISES) & panel::LOCK == 0 {
            continue;
        }
        for l in layout.links.iter_mut() {
            if usize::from(l.a) == i || usize::from(l.b) == i {
                l.marks |= 2;
            }
        }
    }
    let most = u32::from(levels) << 2;
    let mut step = 0;
    walk(layout, from, 0, &mut step, most, 1 << chr);
}

/// a47560: the walk on from node `n` at `cost` (plus the last link's, `step`).
fn walk(layout: &mut Layout, n: u16, cost: u32, step: &mut u32, most: u32, mask: u8) -> bool {
    let c = (cost + *step) & 0xffff;
    if c > most {
        return true;
    }
    let i = usize::from(n);
    // (Not nearer than before counts as out of reach.)
    if c as u16 >= layout.nodes[i].moves {
        return true;
    }
    layout.nodes[i].moves = c as u16;
    let links = layout.nodes[i].links.clone();
    for k in links {
        if layout.links[k].marks & 3 != 0 {
            continue;
        }
        *step = if layout.links[k].travelled & mask != 0 { 1 } else { 4 };
        layout.links[k].marks |= 5;
        let next = layout.links[k].other(n);
        if walk(layout, next, c, step, most, mask) {
            layout.links[k].marks &= 0xfb;
        }
        layout.links[k].marks &= 0xfe;
    }
    false
}
