//! Choosing the targets of a command: who can be chosen, in which groups, and the cursor over them.

use super::{Battle, Combined, Fields, WindowStep, back, command_bytes, pad, r, set_command, sound};
use crate::battle::places;

/// How a command's targets are grouped (its record's two bits): one at a time, by groups, a whole side, itself.
pub mod mode {
    pub const SINGLE: i16 = 0;
    pub const GROUP: i16 = 1;
    pub const SIDE: i16 = 2;
    pub const USER: i16 = 3;
}

/// What can be chosen for a command and what is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Targets {
    pub user: u8,
    pub command: u16,
    pub mode: i16,
    /// The party's and the enemies' choices, each a slot mask.
    pub party: Vec<u32>,
    pub enemies: Vec<u32>,
    /// The side in front (1 the enemies), the choice on it, and whether the other side may be chosen.
    pub side: i16,
    pub index: i16,
    other_side: bool,
    /// The choice in front before the sides changed.
    index_before: i16,
    /// The slots chosen, and the one alone in front (none for a group).
    pub chosen: u32,
    pub front: Option<u8>,
    /// Those who may be chosen although they have fallen.
    fallen_too: bool,
}

impl Targets {
    fn side_list(&self) -> &[u32] {
        if self.side == 0 { &self.party } else { &self.enemies }
    }

    fn find_front(&mut self) {
        self.front = if matches!(self.mode, mode::SINGLE | mode::USER) {
            (0..0x1c).rfind(|&s| self.chosen >> s & 1 != 0)
        } else {
            None
        };
    }
}

/// The targets window opens for a command.
pub(super) fn open(b: &mut Battle, index: usize, slot: u8, id: u16) {
    let t = made(b, slot, id);
    let m = &mut b.menu;
    m.targets = t;
    let (chosen, side, mode, cursor) = (m.targets.chosen, m.targets.side, m.targets.mode, m.targets.index);
    let w = &mut m.windows[index];
    w.targets = Some(chosen);
    w.target_sets.1 += 1;
    w.target_side = side;
    w.target_mode = mode;
    w.cursor = cursor;
}

fn made(b: &Battle, slot: u8, id: u16) -> Targets {
    let cmd = b.tables.as_ref().map(|t| command_bytes(t, id)).unwrap_or_default();
    let flags = cmd.u16_at(0x1a);
    let mut t = Targets { user: slot, command: id, mode: (flags >> 2 & 3) as i16, ..Targets::default() };
    let mask = |list: &[u8]| list.iter().fold(0u32, |m, &s| m | 1 << (s & 31));
    let (party, enemies) = (mask(&b.menu.party), mask(&b.menu.enemies));
    let everyone = party | enemies;
    // Who may be a target, whom the command's own rule takes, who has not fallen.
    let (mut targetable, mut ruled, mut free, mut standing) = (0u32, 0u32, 0u32, 0u32);
    for s in (0..0x1cusize).filter(|s| everyone >> s & 1 != 0) {
        let rec = b.records.get(s);
        let bit = 1 << s;
        if rec.u8_at(r::TARGETABLE) == 1 {
            targetable |= bit;
        }
        match target_rule(rec, id) {
            0 => free |= bit,
            1 => ruled |= bit,
            _ => {}
        }
        if rec.u8_at(r::DEATH_STATE) == 0 {
            standing |= bit;
        }
    }
    t.fallen_too = flags & 0x40 != 0;
    if t.fallen_too {
        standing = u32::MAX;
    }
    let mut ruling = 0;
    if flags & 0x800 != 0 {
        ruling |= ruled;
    }
    if flags & 0x400 != 0 {
        ruling |= free;
    }
    let allowed = standing & ruling & targetable;
    match t.mode {
        mode::SINGLE => {
            let one = |s: &u8| Some(1u32 << (s & 31)).filter(|m| m & allowed != 0);
            t.party = b.menu.party.iter().filter_map(one).collect();
            t.enemies = b.menu.enemies.iter().filter_map(one).collect();
        }
        mode::GROUP => {
            let groups = |list: &[u8]| -> Vec<u32> {
                (0..8)
                    .map(|g| {
                        let of =
                            list.iter().filter(|&&s| super::super::party::chr_group(b, usize::from(s)) == g);
                        of.fold(0u32, |m, &s| m | 1 << (s & 31)) & allowed
                    })
                    .filter(|&m| m != 0)
                    .collect()
            };
            t.party = groups(&b.menu.party);
            t.enemies = groups(&b.menu.enemies);
        }
        mode::SIDE => {
            t.party = Some(party & allowed).filter(|&m| m != 0).into_iter().collect();
            t.enemies = Some(enemies & allowed).filter(|&m| m != 0).into_iter().collect();
        }
        _ => {
            if slot < 0x14 {
                t.party = vec![1 << slot];
            } else if slot < 0x1c {
                t.enemies = vec![1 << slot];
            }
        }
    }
    t.other_side = flags & 0x20 != 0;
    if flags & 2 == 0 {
        t.side = 0;
        if t.mode == mode::SINGLE
            && let Some(own) = t.party.iter().position(|&m| m == 1 << (slot & 31))
        {
            t.index = own as i16;
        }
    } else {
        t.side = 1;
    }
    t.chosen = t.side_list().get(t.index as usize).copied().unwrap_or(0);
    t.find_front();
    if b.menu.combined == Combined::Mix {
        // Two mixed items go on all the party there is.
        t.party = vec![free & targetable & everyone];
        t.enemies.clear();
        t.mode = mode::SIDE;
        t.side = 0;
        t.index = 0;
        t.other_side = false;
        t.chosen = t.party[0];
        t.front = None;
    }
    t
}

/// Whether a record's own rule takes a command's targeting: 0 it has none, 1 it has and takes it, 2 it has one
/// for another command.
fn target_rule(rec: &[u8], id: u16) -> u8 {
    let v = rec.u8_at(0xddd);
    let of = rec.u16_at(0xdde);
    if v != 0 && of != 0xff && of != id { 2 } else { v }
}

/// A command that may be used on the fallen starts on one of them.
pub(super) fn prefer_fallen(b: &mut Battle, index: usize) {
    let is_targets = b.menu.windows.get(index).is_some_and(|w| w.targets.is_some());
    if !is_targets || !b.menu.targets.fallen_too || b.menu.targets.mode != mode::SINGLE {
        return;
    }
    let fallen = b.menu.party.iter().position(|&s| b.records.get(usize::from(s)).u8_at(r::DEATH_STATE) != 0);
    if let Some(i) = fallen {
        let front = b.menu.party[i];
        let t = &mut b.menu.targets;
        t.side = 0;
        t.index = i as i16;
        t.chosen = t.party.get(i).copied().unwrap_or(0);
        t.front = Some(front);
    }
}

/// The choice on the other side nearest the line between the sides, seen from the one in front.
fn across(b: &Battle) -> i16 {
    let t = &b.menu.targets;
    let place = |s: u32| places::battle_place(b, s as usize);
    let centre = |slots: &[u32], n: usize| -> [f32; 3] {
        let mut sum = [0.0f32; 3];
        for &s in slots {
            let p = place(s);
            sum[0] += p[0];
            sum[2] += p[2];
        }
        sum.map(|v| v / n as f32)
    };
    let slots = |list: &[u32]| -> Vec<u32> {
        list.iter().flat_map(|&m| (0..0x1c).filter(move |&s| m >> s & 1 != 0)).collect()
    };
    let party = centre(&slots(&t.party), t.party.len());
    let whole: Vec<u32> =
        slots(&t.enemies).into_iter().filter(|&s| b.records.get(s as usize).u8_at(0x4ff) == 0).collect();
    let enemies = if whole.is_empty() {
        centre(&slots(&t.enemies), t.enemies.len())
    } else {
        centre(&whole, whole.len())
    };
    let from_party = t.front.is_some_and(|f| f < 0x14);
    let (list, dir) = if from_party {
        (&t.enemies, [0, 1, 2].map(|k| enemies[k] - party[k]))
    } else {
        (&t.party, [0, 1, 2].map(|k| party[k] - enemies[k]))
    };
    let here = place(u32::from(t.front.unwrap_or(0xff)));
    let way = |s: u32| -> [f32; 3] {
        let p = place(s);
        [0, 1, 2].map(|k| p[k] - here[k])
    };
    let length = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let nearest = slots(list).into_iter().map(|s| length(way(s))).fold(f32::INFINITY, f32::min).max(1.0);
    let mut best = (0i16, f32::INFINITY);
    for (i, &m) in list.iter().enumerate() {
        for s in (0..0x1cu32).filter(|&s| m >> s & 1 != 0) {
            let v = way(s);
            let (a, l) = (length(dir), length(v));
            let dot = v[0] * dir[0] + v[1] * dir[1] + v[2] * dir[2];
            let cos = if a == 0.0 || l == 0.0 || dot == 0.0 { 1.0 } else { dot / (a * l) };
            let score =
                (f64::from(cos).acos() * 180.0 / f64::from(std::f32::consts::PI)) as f32 * (l / nearest);
            if i == 0 {
                best = (0, score);
            } else if score < best.1 {
                best = (i as i16, score);
            }
        }
    }
    best.0
}

/// The buttons that go back, go on, and take the other side, by the battle's targeting mode.
const KEYS: [[u16; 4]; 4] = [
    [pad::UP, pad::DOWN, pad::LEFT, pad::RIGHT],
    [pad::DOWN, pad::UP, pad::LEFT, pad::RIGHT],
    [pad::RIGHT, pad::LEFT, pad::UP, pad::DOWN],
    [pad::LEFT, pad::RIGHT, pad::UP, pad::DOWN],
];

/// The targets window's frame.
pub(super) fn control(b: &mut Battle, save: &mut [u8], index: usize) {
    // Auto Battle confirms the targets as they stand (89d390).
    if b.globals.auto_battle {
        b.menu.pad.pressed = pad::CONFIRM;
    }
    let keys = KEYS[usize::from(b.globals.menu_target_mode & 3)];
    let (pressed, repeat) = (b.menu.pad.pressed, b.menu.pad.repeat);
    let t = &mut b.menu.targets;
    let before = (t.index, t.side);
    if repeat & keys[0] != 0 {
        t.index -= 1;
    }
    if repeat & keys[1] != 0 {
        t.index += 1;
    }
    let n = t.side_list().len() as i16;
    if t.index < 0 {
        t.index = n - 1;
    }
    if t.index >= n {
        t.index = 0;
    }
    if pressed & (keys[2] | keys[3]) != 0 && t.other_side {
        let other = if t.side == 0 { t.enemies.len() } else { t.party.len() };
        if other > 0 {
            let kept = t.index;
            let at = across(b);
            let t = &mut b.menu.targets;
            t.index = at;
            t.side = 1 - t.side;
            t.index_before = kept;
        }
    }
    if (b.menu.targets.index, b.menu.targets.side) != before {
        b.menu.click(sound::MOVE);
    }
    let t = &mut b.menu.targets;
    t.chosen = t.side_list().get(t.index.max(0) as usize).copied().unwrap_or(0);
    t.find_front();
    let (user, chosen, side, cursor) = (t.user, t.chosen, t.side, t.index);
    let w = &mut b.menu.windows[index];
    w.cursor = cursor;
    w.targets = Some(chosen);
    w.target_side = side;
    tell(b, user, chosen);
    let slot = b.menu.windows[index].slot;
    if pressed & pad::CANCEL != 0 {
        untell(b, slot);
        back(b);
        b.menu.windows[index].step = WindowStep::Closing;
        b.menu.click(sound::BACK);
        return;
    }
    if pressed & pad::CONFIRM != 0 {
        let taken = set_command(b, save, slot, super::command::NEXT_SPELL);
        b.menu.click(if taken { sound::MOVE } else { sound::REFUSED });
    }
}

/// The battle shows the targets in front: the facings and heads turn and its event runs, when they change (and
/// no command waits to run).
fn tell(b: &mut Battle, user: u8, chosen: u32) {
    if b.menu.told_targets == Some(chosen) || !(b.commands.cue.is_empty() || b.globals.target_display) {
        return;
    }
    places::face_command(b, usize::from(user), chosen);
    places::head_target(b, usize::from(user), chosen);
    b.pending_events.push((0, 0x19, false));
    b.menu.told_targets = Some(chosen);
}

/// The targets are let go again.
fn untell(b: &mut Battle, user: u8) {
    if b.commands.cue.is_empty() {
        places::head_target(b, usize::from(user), 0);
        b.pending_events.push((0, 0x84, false));
    }
    b.menu.told_targets = None;
}
