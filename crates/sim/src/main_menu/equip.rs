//! The Equip screen (menu module 4, c5a744: update 8cf020, draw 8cf670, open 8cf830, sleep 8cf910).
//!
//! The Status window's top (face, weapon and armour, overdrive, the character's plate) coming in from the right;
//! up and down choose weapon or armour, L1 / R1 the character. Confirm opens the list of the character's pieces of
//! that kind (armour with an empty row to wear none, 8cfc90: five rows) with the abilities of the one under the
//! cursor. Choosing one wears it; when that would leave HP or MP lower than they were (186a694 / 186a6b4) the
//! screen takes it off again and asks first (arms_txt 0xe–0x10, the yes/no window 8e33a0). The scenes it starts
//! (scene0, scene11, scene20) are boxes of layer 0, drawn under the screen's own ground: nothing of them shows.

use super::status::{EquipmentView, Face, StatusView, ViewTables};
use super::widgets::{FileList, WindowAsk};
use super::{FULL, PartyList, pad, record_at, sound, u8_at, u32_at};
use crate::battle::menu::MenuPad;

/// A piece's slots and the abilities in them (icon, name).
pub type Slots = (u8, [Option<(u8, Vec<u8>)>; 4]);

/// The equip sound.
const EQUIPPED: u32 = 0x38;

/// arms_txt: the warnings (HP, MP, both lower) and yes / no.
mod text {
    pub const HP_LOWER: u32 = 0xe;
    pub const MP_LOWER: u32 = 0xf;
    pub const BOTH_LOWER: u32 = 0x10;
    pub const YES: u32 = 0x11;
    pub const NO: u32 = 0x12;
}

/// The character records' weapon and armour.
const WORN: [usize; 2] = [0x2d, 0x2e];

/// What the screen asks of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum EquipAsk {
    Play(u32),
    /// The top menu command's help (mmain_txt 2, Equip's).
    CommandHelp,
    End,
}

/// The yes / no window (8e33d0: update 8e2e20, draw TOMenuDrawYesNoWindow).
#[derive(Debug, Clone, PartialEq)]
pub struct YesNo {
    pub state: u8,
    pub result: i8,
    /// 0 yes, 1 no.
    pub cursor: i16,
    pub chosen: i16,
    pub text: u32,
    /// +0x37: a confirm sounds.
    pub sounds: bool,
    /// +0x60: how far below the middle it stands (the menu's units).
    pub lower: i32,
}

impl YesNo {
    pub(super) fn new(text: u32) -> YesNo {
        YesNo { state: 0, result: 0, cursor: 1, chosen: 0, text, sounds: true, lower: 0 }
    }

    /// 8e2e20.
    pub(super) fn update(&mut self, input: &MenuPad, out: &mut Vec<WindowAsk>) {
        loop {
            match self.state {
                0 => {
                    self.result = 0;
                    self.cursor = 1;
                    self.state = 1;
                    return;
                }
                1 => {
                    if input.pressed & pad::CONFIRM != 0 {
                        if self.sounds {
                            out.push(WindowAsk::Play(sound::MOVE));
                        }
                        self.state = 4;
                    } else if input.pressed & pad::CANCEL != 0 {
                        out.push(WindowAsk::Play(sound::BACK));
                        self.state = 6;
                    } else {
                        if input.repeat & (pad::UP | pad::DOWN) != 0 {
                            out.push(WindowAsk::Play(sound::MOVE));
                            self.cursor = i16::from(self.cursor == 0);
                        }
                        return;
                    }
                }
                4 => {
                    self.result = 1;
                    self.chosen = self.cursor;
                    self.state = 5;
                }
                6 => {
                    self.result = -1;
                    self.chosen = 1;
                    self.state = 7;
                }
                _ => return,
            }
        }
    }
}

/// The Equip module.
#[derive(Debug, Clone, PartialEq)]
pub struct Equip {
    state: u8,
    pub face: Face,
    /// 186a614 / 186a618: the window's way in.
    pub way: i32,
    way_step: i32,
    /// 186a624: 0 weapon, 1 armour; 186a628 what was worn; 186a630 the piece shown (0xff none); 186a62c the
    /// hand on the kind still.
    pub kind: u8,
    worn_before: u8,
    pub shown: u16,
    pub kind_still: bool,
    /// The HP and MP each character had when last seen (186a694 / 186a6b4).
    kept: [(i32, i32); 7],
    pub list: Option<FileList>,
    /// The list's pieces (id, 0 for none).
    pub pieces: Vec<u16>,
    pub yes_no: Option<YesNo>,
}

fn hp_mp(save: &[u8], chr: u8) -> (i32, i32) {
    let rec = record_at(chr);
    (u32_at(save, rec + super::record::HP) as i32, u32_at(save, rec + super::record::MP) as i32)
}

/// 8c3070's end: HP and MP within the new most.
fn clamp(save: &mut [u8], chr: u8) {
    let rec = record_at(chr);
    for (cur, most) in
        [(super::record::HP, super::record::MAX_HP), (super::record::MP, super::record::MAX_MP)]
    {
        let m = u32_at(save, rec + most) as i32;
        if (u32_at(save, rec + cur) as i32) > m
            && let Some(b) = save.get_mut(rec + cur..rec + cur + 4)
        {
            b.copy_from_slice(&(m as u32).to_le_bytes());
        }
    }
}

fn set_hp_mp(save: &mut [u8], chr: u8, (hp, mp): (i32, i32)) {
    let rec = record_at(chr);
    for (at, v) in [(rec + super::record::HP, hp), (rec + super::record::MP, mp)] {
        if let Some(b) = save.get_mut(at..at + 4) {
            b.copy_from_slice(&(v as u32).to_le_bytes());
        }
    }
    // 8aae90: alive again with HP.
    if hp != 0
        && let Some(b) = save.get_mut(rec + 0x3d)
    {
        *b = 0;
    }
}

impl Equip {
    /// 8cf830.
    pub fn open(save: &[u8], party: &PartyList) -> Equip {
        let c = party.current;
        let mut kept = [(0, 0); 7];
        for (chr, k) in kept.iter_mut().enumerate() {
            *k = hp_mp(save, chr as u8);
        }
        Equip {
            state: 0,
            face: Face { shift: 0, under: c, coming: c, last: c },
            way: 0,
            way_step: 0x155,
            kind: 0,
            worn_before: 0xff,
            shown: 0xff,
            kind_still: false,
            kept,
            list: None,
            pieces: Vec::new(),
            yes_no: None,
        }
    }

    fn worn(save: &[u8], chr: u8, kind: u8) -> u8 {
        u8_at(save, record_at(chr) + WORN[usize::from(kind & 1)])
    }

    /// 8cfd20 → 8c2390(0x14): the character's pieces of the kind; armour ends with a row for none.
    fn pieces(&mut self, save: &[u8], chr: u8) {
        self.pieces = crate::stats::equipment_list(save, i32::from(chr), i32::from(self.kind), false)
            .into_iter()
            .filter(|&id| {
                let at = crate::stats::equipment_at(u32::from(id)).unwrap_or(0);
                u8_at(save, at + 2) != 0
            })
            .collect();
        if self.kind == 1 {
            self.pieces.push(0);
        }
    }

    /// The windows after the modules: the yes / no window (group 1), then the list (group 2).
    pub fn windows_after(&mut self, input: &MenuPad, out: &mut Vec<EquipAsk>) {
        let mut asks = Vec::new();
        if let Some(w) = self.yes_no.as_mut() {
            w.update(input, &mut asks);
        }
        if let Some(w) = self.list.as_mut() {
            w.update(input, &mut asks);
        }
        for a in asks {
            if let WindowAsk::Play(n) = a {
                out.push(EquipAsk::Play(n));
            }
        }
    }

    /// A frame of the update (8cf020).
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        save: &mut [u8],
        party: &mut PartyList,
        choosable: usize,
        input: &MenuPad,
        turn: &mut i8,
        recompute: &mut dyn FnMut(&mut [u8], u8),
        out: &mut Vec<EquipAsk>,
    ) {
        let (held, rep, trg) = (input.held, input.repeat, input.pressed);
        self.face.step(party.current, *turn);
        self.way = (self.way + self.way_step).clamp(0, FULL);
        loop {
            let c = party.at(party.current as i32);
            match self.state {
                0 => {
                    self.shown = u16::from(Self::worn(save, c, self.kind));
                    self.state = 1;
                }
                1 => {
                    if self.way < FULL {
                        return;
                    }
                    self.state = 2;
                    return;
                }
                2 => {
                    // (875000(0): a model still loading holds it.)
                    self.state = 3;
                }
                3 | 4 => {
                    self.state = 5;
                    return;
                }
                5 => {
                    self.state = 6;
                    return;
                }
                6 => {
                    self.state = 8;
                    return;
                }
                7 => {
                    out.push(EquipAsk::CommandHelp);
                    self.state = 8;
                    return;
                }
                8 => {
                    self.state = 9;
                    return;
                }
                9 => {
                    self.state = 10;
                    return;
                }
                10 => {
                    self.shown = u16::from(Self::worn(save, c, self.kind));
                    if trg & pad::CANCEL != 0 {
                        out.push(EquipAsk::Play(sound::BACK));
                        self.state = 0xd;
                        return;
                    }
                    if trg & pad::CONFIRM != 0 {
                        out.push(EquipAsk::Play(sound::MOVE));
                        self.state = 0xb;
                        return;
                    }
                    if rep & (pad::UP | pad::DOWN) != 0 {
                        out.push(EquipAsk::Play(sound::MOVE));
                        self.kind = u8::from(self.kind == 0);
                        return;
                    }
                    if choosable < 2 {
                        return;
                    }
                    if rep & pad::L1 != 0 && held == pad::L1 {
                        out.push(EquipAsk::Play(sound::BACK));
                        party.current = if party.current == 0 { choosable - 1 } else { party.current - 1 };
                        *turn = -1;
                    } else if rep & pad::R1 != 0 && held == pad::R1 {
                        out.push(EquipAsk::Play(sound::BACK));
                        party.current = if party.current + 1 >= choosable { 0 } else { party.current + 1 };
                        *turn = 1;
                    }
                    return;
                }
                0xb | 0xc => {
                    self.state = 0xf;
                    return;
                }
                0xd => {
                    self.state = 0xe;
                    return;
                }
                0xe => {
                    self.state = 0x1c;
                    return;
                }
                0xf => {
                    // 8cfc90.
                    self.pieces(save, c);
                    let mut w = FileList::new(self.pieces.len() as u16, 5, 1);
                    w.always_sound = false;
                    self.list = Some(w);
                    self.kind_still = true;
                    self.state = 0x11;
                    return;
                }
                0x10 => {
                    if let Some(w) = self.list.as_mut() {
                        w.result = 0;
                        w.state = 0;
                    }
                    self.state = 0x11;
                    return;
                }
                0x11 => {
                    self.state = 0x12;
                    return;
                }
                0x12 => {
                    self.state = 0x13;
                    return;
                }
                0x13 => {
                    let Some(w) = &self.list else { return };
                    let id = self.pieces.get(w.cursor.max(0) as usize).copied().unwrap_or(0);
                    self.shown = if id == 0 { 0xff } else { id };
                    if w.result > 0 {
                        self.state = 0x14;
                        return;
                    }
                    if w.result < 0 {
                        self.state = 0x1a;
                    }
                    return;
                }
                0x14 => {
                    self.worn_before = Self::worn(save, c, self.kind);
                    let id = self.chosen();
                    crate::stats::equip(save, c, i32::from(self.kind), id);
                    recompute(save, c);
                    clamp(save, c);
                    let (hp, mp) = hp_mp(save, c);
                    let kept = self.kept.get(usize::from(c)).copied().unwrap_or((hp, mp));
                    let lower = u8::from(hp < kept.0) | u8::from(mp < kept.1) << 1;
                    let warning = match lower {
                        1 => text::HP_LOWER,
                        2 => text::MP_LOWER,
                        3 => text::BOTH_LOWER,
                        _ => {
                            self.state = 0x17;
                            continue;
                        }
                    };
                    // Back as it was until the player says yes.
                    crate::stats::equip(save, c, i32::from(self.kind), u32::from(self.worn_before));
                    recompute(save, c);
                    clamp(save, c);
                    set_hp_mp(save, c, kept);
                    self.yes_no = Some(YesNo::new(warning));
                    self.state = 0x16;
                }
                0x15 | 0x16 => {
                    self.state = 0x16;
                    let Some(w) = &self.yes_no else { return };
                    if w.result < 0 {
                        self.yes_no = None;
                        self.state = 0x10;
                    } else if w.result == 0 {
                        return;
                    } else {
                        let yes = w.chosen == 0;
                        self.yes_no = None;
                        self.state = if yes { 0x17 } else { 0x10 };
                    }
                }
                0x17 => {
                    let id = self.chosen();
                    crate::stats::equip(save, c, i32::from(self.kind), id);
                    recompute(save, c);
                    clamp(save, c);
                    if let Some(k) = self.kept.get_mut(usize::from(c)) {
                        *k = hp_mp(save, c);
                    }
                    self.state = 0x18;
                }
                0x18 => {
                    out.push(EquipAsk::Play(EQUIPPED));
                    self.list = None;
                    self.state = 0x19;
                    return;
                }
                0x19 | 0x1b => {
                    self.state = 7;
                    self.kind_still = false;
                    return;
                }
                0x1a => {
                    self.list = None;
                    self.state = 0x1b;
                    return;
                }
                0x1c => {
                    self.state = 0x1d;
                    return;
                }
                0x1d => {
                    self.state = 0x1e;
                    return;
                }
                0x1e => {
                    // 786900, AtelRegistCallbackQue2(TkMn2ArmsRefreshArms), the module removed, the top menu woken.
                    self.state = 0x1f;
                    out.push(EquipAsk::End);
                    return;
                }
                _ => return,
            }
        }
    }

    /// The piece chosen in the list (0xff for none).
    fn chosen(&self) -> u32 {
        let Some(w) = &self.list else { return 0xff };
        match self.pieces.get(w.picked[0].max(0) as usize).copied().unwrap_or(0) {
            0 => 0xff,
            id => u32::from(id),
        }
    }

    pub fn view(
        &self,
        t: &ViewTables,
        arms_text: Option<&aerugo_formats::KernelTable>,
        save: &[u8],
        party: &PartyList,
        choosable: usize,
    ) -> EquipView {
        let top = super::status::view((self.face, 0), None, &[], party, choosable, true, t, save);
        let second = super::second_text(save);
        let piece = |id: u16| super::status::equipment_view(t, save, (id & 0xff) as u8, second);
        EquipView {
            top,
            way: self.way,
            kind: self.kind,
            kind_still: self.kind_still,
            shown: (self.shown != 0xff).then(|| self.slots(t, save, self.shown)).flatten(),
            list: self.list.as_ref().map(|w| EquipListView {
                rows: self.pieces.iter().map(|&id| if id == 0 { None } else { piece(id) }).collect(),
                top: w.top,
                next_top: w.next_top,
                scroll: w.scroll,
                cursor: w.cursor,
                result: w.result,
            }),
            yes_no: self.yes_no.as_ref().map(|w| YesNoView {
                text: super::table_text(arms_text, w.text, false, second),
                yes: super::table_text(arms_text, text::YES, false, second),
                no: super::table_text(arms_text, text::NO, false, second),
                cursor: w.cursor,
                choices: true,
                lower: w.lower as f32,
            }),
        }
    }

    /// 8d02e0: the shown piece's slots and abilities.
    fn slots(&self, t: &ViewTables, save: &[u8], id: u16) -> Option<Slots> {
        let at = crate::stats::equipment_at(u32::from(id))?;
        let r = save.get(at..at + crate::items::EQUIPMENT_SIZE)?;
        let abilities: [Option<(u8, Vec<u8>)>; 4] = std::array::from_fn(|k| {
            let a = u16::from_le_bytes([r[0xe + k * 2], r[0xf + k * 2]]);
            if a == 0 || a == 0xff {
                return None;
            }
            let rec = crate::battle::kernel_record(&t.battle.abilities, u32::from(a) & 0xfff)?;
            Some((
                rec.bytes.get(0x68).copied().unwrap_or(0),
                t.battle.abilities.text(&rec, 0).unwrap_or_default().to_vec(),
            ))
        });
        let held = abilities.iter().filter(|a| a.is_some()).count() as u8;
        Some((r[0xb].max(held), abilities))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EquipListView {
    pub rows: Vec<Option<EquipmentView>>,
    pub top: i16,
    pub next_top: i16,
    pub scroll: i32,
    pub cursor: i16,
    pub result: i8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct YesNoView {
    pub text: Vec<u8>,
    pub yes: Vec<u8>,
    pub no: Vec<u8>,
    pub cursor: i16,
    /// +0x58 set: yes and no under the message (none: the message alone, 8e33a0's).
    pub choices: bool,
    /// +0x60: how far below the middle.
    pub lower: f32,
}

/// What the Equip screen shows.
#[derive(Debug, Clone, PartialEq)]
pub struct EquipView {
    pub top: StatusView,
    pub way: i32,
    pub kind: u8,
    pub kind_still: bool,
    pub shown: Option<Slots>,
    pub list: Option<EquipListView>,
    pub yes_no: Option<YesNoView>,
}

mod paint {
    use super::super::draw::{Draw, ratio_back};
    use super::{EquipListView, EquipView, YesNoView};
    use crate::menu_text::colour;
    use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};

    const PLAIN: u32 = 0x8080_8080;

    impl Draw<'_, '_> {
        /// 8cf670 (module draw), then the list (group 1) and the yes / no window (group 2).
        pub(in super::super) fn equip(&mut self, v: &EquipView) {
            self.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
            self.rules(4);
            self.c.finish();
            let dx = ((ratio_back(v.way) * 0x155) >> 12) as f32;
            self.window_top(&v.top, dx);
            for (x, title_x, title) in [(210.0, 365.0, 6u8), (970.0, 1125.0, 7)] {
                self.plate(2, [hx(x), hy(520.0), hx(740.0), hy(60.0)]);
                self.strtex(title, [hx(title_x), hy(532.0), hx(430.0), hy(36.0)]);
            }
            self.c.finish();
            // 8cf990: the hand on the kind (still while the list is up).
            if v.way > 0xfff {
                let f = self.f;
                let wide = f.width(&v.top.weapon_label, 0.78).max(f.width(&v.top.armor_label, 0.78));
                let x = (hx(1020.0) - wide).trunc();
                let y = hy(f32::from(v.kind) * 70.0 + 362.0);
                self.cmd_hand(x, y, v.kind_still);
            }
            // 8d02e0: the piece shown, its slots.
            if let Some((slots, abilities)) = &v.shown {
                for i in 0..*slots {
                    self.plate(0xe, [hx(970.0), hy(599.0) + hy(79.0) * f32::from(i), hx(740.0), hy(60.0)]);
                }
                self.c.finish();
                for (k, a) in abilities.iter().enumerate() {
                    if let Some((icon, name)) = a {
                        let y = hy(599.0) + hy(79.0) * k as f32;
                        self.icon(*icon, [hx(970.0) + hx(170.0), y + hy(7.0), hx(38.0), hy(46.0)], PLAIN);
                        self.c.finish();
                        self.f.text_shadowed(
                            self.c,
                            name,
                            [hx(970.0) + hx(236.0), y + hy(10.0)],
                            colour::WHITE,
                            0.78,
                        );
                    }
                }
                self.c.finish();
            }
            if let Some(l) = &v.list {
                self.equip_list(l);
            }
            if let Some(y) = &v.yes_no {
                self.yes_no(y);
            }
        }

        /// TODrawMenuStrTex.
        fn strtex(&mut self, n: u8, at: [f32; 4]) {
            let n = usize::from(n);
            let (u, v) = ((n / 9 * 170) as f32, (n % 9 * 14) as f32);
            let uv = [u / 512.0, v / 128.0, (u + 170.0) / 512.0, (v + 14.0) / 128.0];
            self.c.image_box(crate::ui2d::Image::Titles, at[0], at[1], at[2], at[3], uv, PLAIN, PLAIN);
        }

        /// TkMn2DrawCrossCmdCursor: swaying, or still and hidden every other two frames.
        pub(in super::super) fn cmd_hand(&mut self, x: f32, y: f32, still: bool) {
            if still && self.v.frames & 2 != 0 {
                return;
            }
            let sway = if still { 0.0 } else { (f64::from(self.v.clock) * 8.0).cos() as f32 * 3.0 };
            self.shape(
                200,
                [x - hx(68.0) + sway, y, hx(68.0), hy(45.0)],
                [0.000_976_562_5, 0.760_742_2, 0.067_382_81, 0.804_687_5],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
        }

        /// 8cf9f0: five rows from y 599 (scrolling a row slides them; a page wipes), the hand, the scroll bar.
        fn equip_list(&mut self, l: &EquipListView) {
            let h = (hy(79.0) * 5.0 + hy(8.0)).trunc() as i32;
            let y = hy(595.0).trunc() as i32;
            let rows = |d: &mut Self, top: i16, offset: i32, slide: bool| {
                let mut y = hy(599.0) + offset as f32;
                for i in 0..5 {
                    let k = i32::from(top) + i;
                    let yy = if slide { y - hy(79.0) * l.scroll as f32 / 4096.0 } else { y };
                    if k >= 0 && (k as usize) < l.rows.len() {
                        d.plate(5, [hx(210.0), yy, hx(740.0), hy(60.0)]);
                        d.c.finish();
                        if let Some(Some(e)) = l.rows.get(k as usize) {
                            d.equipment_name(e, hx(210.0), yy);
                        }
                    }
                    y += hy(79.0);
                }
            };
            if l.top == l.next_top {
                self.c.finish();
                self.c.set_scissor(0.0, y as f32, 512.0, (h - 1) as f32);
                rows(self, l.top, 0, true);
            } else {
                self.list_clip(y, h, 1, l.scroll);
                rows(self, l.top, 0, false);
                self.list_clip(y, h, 2, l.scroll);
                let offset = (hy(79.0) * 5.0 * f32::from(l.scroll as i16) * (-1.0 / 4096.0)).trunc() as i32;
                rows(self, l.next_top, offset, false);
            }
            self.c.finish();
            self.c.set_window_scissor();
            let x = hx(390.0).trunc();
            let yy = (hy(79.0) * f32::from(l.cursor - l.top) + hy(605.0).trunc()).trunc();
            self.cmd_hand(x, yy, false);
            self.scroll_bar([hx(956.0), hy(599.0), hx(8.0), hy(395.0)], l.top, 5, l.rows.len() as u16);
        }

        /// TOMenuDrawYesNoWindow: the message, its sign, yes and no under it, in a window in the middle.
        pub(in super::super) fn yes_no(&mut self, w: &YesNoView) {
            let f = self.f;
            let lines: Vec<&[u8]> = w.text.split(|&b| b == 3).collect();
            let text_w = lines.iter().map(|l| f.width(l, 0.78)).fold(0.0, f32::max);
            let text_h = (16.0 * lines.len() as f32 + 2.0) * 0.78;
            let no_w = f.width(&w.no, 0.78);
            let mut h = if w.choices { hy(48.0) * 2.0 + text_h } else { text_h };
            let (mut px, mut py) = (hx(34.0), hy(15.0));
            let mut wide = text_w + px * 2.0;
            let pad_y = py * 2.0;
            h += py * 2.0;
            let icon_x = px;
            let mut icon_y = py;
            px += hx(80.0);
            wide += hx(80.0);
            if h < hy(60.0) + pad_y {
                h = hy(60.0) + pad_y;
                icon_y = py;
                py = (h - text_h) * 0.5;
            }
            let x0 = (512.0 - wide) * 0.5;
            let y0 = (416.0 - h) * 0.5 + w.lower;
            self.c.plate_10(x0, y0, wide, h, false);
            self.shape(
                0xf3,
                [x0 + icon_x, y0 + icon_y, hx(60.0), hy(60.0)],
                [0.926_757_8, 0.228_515_62, 0.999_023_44, 0.301_757_8],
                PLAIN,
                PLAIN,
            );
            self.c.finish();
            let (tx, ty) = (x0 + px, y0 + py);
            if !w.choices {
                f.text(self.c, &w.text, [tx, ty - hy(3.0)], colour::WHITE, 0.78);
                self.c.finish();
                return;
            }
            f.text(self.c, &w.text, [tx, ty], colour::WHITE, 0.78);
            let ox = (512.0 - no_w) * 0.5;
            let mut oy = ty + text_h + hy(9.0);
            f.text(self.c, &w.yes, [ox, oy], colour::WHITE, 0.78);
            if w.cursor == 0 {
                self.hand(ox - 5.0, oy + 1.0);
            }
            oy += hy(48.0);
            f.text(self.c, &w.no, [ox, oy], colour::WHITE, 0.78);
            if w.cursor != 0 {
                self.hand(ox - 5.0, oy + 1.0);
            }
            self.c.finish();
        }
    }
}
