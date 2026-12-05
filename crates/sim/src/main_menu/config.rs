//! The Config screen (menu module 10, c5a5e4: update 8cb0e0, draw 8cb320, its options 8cb350, open 8cb3c0).
//!
//! Eight options of two choices each (8cb350 picks one of four lists; all four hold the same eight): the
//! remaster's Music (save +0x5ec bit 0, its words from the LocKit), then Subtitles, Names, Cursor, Help, Aeons,
//! Map and Vibration (bits of the settings word, save +0x3d0c). Up and down go through those that may be set,
//! left and right change one at once (its apply), cancel leaves. Subtitles and Names may be set only while the
//! settings word's bit 8 is.

use super::{pad, sound, u8_at, u32_at};
use crate::battle::menu::MenuPad;

/// The save's settings word and the remaster's own byte.
const SETTINGS: usize = 0x3d0c;
const REMASTER: usize = 0x5ec;

/// An option's place: the remaster's byte, or a bit of the settings word that is set for its first choice
/// (`set_for_first`) or for its second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Store {
    Music,
    Bit { mask: u32, set_for_first: bool },
}

/// One option (c5a39c and on: +4 choices, +8 the choice, +0xc may be set, +0x10 init, +0x14 apply, +0x18 its
/// word, +0x1c its choices' words in config_txt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Option_ {
    label: u16,
    choices: [u16; 2],
    store: Store,
    /// May be set only while the settings word has bit 8.
    needs_subtitles: bool,
}

/// The eight options in their order (the lists 8cb350 chooses from: c5a528, c5a39c, c5a3c8, c5a3f4, c5a420,
/// c5a44c, c5a478, c5a4d0).
const OPTIONS: [Option_; 8] = [
    Option_ { label: 0, choices: [0, 0], store: Store::Music, needs_subtitles: false },
    Option_ {
        label: 0xa,
        choices: [0xb, 0xc],
        store: Store::Bit { mask: 0x200, set_for_first: true },
        needs_subtitles: true,
    },
    Option_ {
        label: 0xd,
        choices: [0xe, 0xf],
        store: Store::Bit { mask: 0x20, set_for_first: true },
        needs_subtitles: true,
    },
    Option_ {
        label: 4,
        choices: [6, 5],
        store: Store::Bit { mask: 2, set_for_first: false },
        needs_subtitles: false,
    },
    Option_ {
        label: 0x10,
        choices: [0x11, 0x12],
        store: Store::Bit { mask: 0x400, set_for_first: true },
        needs_subtitles: false,
    },
    Option_ {
        label: 0x16,
        choices: [0x17, 0x18],
        store: Store::Bit { mask: 0x800, set_for_first: true },
        needs_subtitles: false,
    },
    Option_ {
        label: 0x13,
        choices: [0x14, 0x15],
        store: Store::Bit { mask: 0x40, set_for_first: true },
        needs_subtitles: false,
    },
    Option_ {
        label: 0x19,
        choices: [0x1a, 0x1b],
        store: Store::Bit { mask: 0x10, set_for_first: true },
        needs_subtitles: false,
    },
];

/// The LocKit lines of the Music option: its word, then each choice's word and help (Arranged, Original).
mod lockit {
    pub const MUSIC: usize = 0x1cd;
    pub const CHOICES: [(usize, usize); 2] = [(0x1d0, 0x1d1), (0x1ce, 0x1cf)];
}

/// What the screen asks of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum ConfigAsk {
    Play(u32),
    Help(Option<super::HelpRef>),
    /// The Music option was set (the soundtrack changes: 8cc170 → 679fe0).
    Music {
        original: bool,
    },
    End,
}

/// The Config module.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    state: u8,
    /// 186a444: the option the hand is on.
    pub cursor: usize,
    /// Each option's choice and whether it may be set.
    pub choices: [usize; 8],
    pub enabled: [bool; 8],
}

fn settings(save: &[u8]) -> u32 {
    u32_at(save, SETTINGS)
}

impl Config {
    /// 8cb3c0: every option's init.
    pub fn open(save: &[u8]) -> Config {
        let mut c = Config { state: 0, cursor: 0, choices: [0; 8], enabled: [true; 8] };
        let w = settings(save);
        for (i, o) in OPTIONS.iter().enumerate() {
            c.choices[i] = match o.store {
                Store::Music => usize::from(u8_at(save, REMASTER) & 1),
                Store::Bit { mask, set_for_first } => usize::from((w & mask != 0) != set_for_first),
            };
            if o.needs_subtitles {
                c.enabled[i] = w & 0x100 != 0;
            }
        }
        c
    }

    /// An option's apply.
    fn apply(&mut self, save: &mut [u8], i: usize, out: &mut Vec<ConfigAsk>) {
        let o = OPTIONS[i];
        let first = self.choices[i] == 0;
        match o.store {
            Store::Music => {
                if let Some(b) = save.get_mut(REMASTER) {
                    *b = (*b & !1) | u8::from(!first);
                }
                out.push(ConfigAsk::Music { original: !first });
            }
            Store::Bit { mask, set_for_first } => {
                let mut w = settings(save);
                if first == set_for_first {
                    w |= mask;
                } else {
                    w &= !mask;
                }
                if let Some(b) = save.get_mut(SETTINGS..SETTINGS + 4) {
                    b.copy_from_slice(&w.to_le_bytes());
                }
                if o.needs_subtitles {
                    self.enabled[i] = w & 0x100 != 0;
                }
            }
        }
    }

    /// The help of the option the hand is on, its choice (the draw sets it each frame, 8cbae0).
    fn help(&self) -> Option<super::HelpRef> {
        let i = self.cursor;
        Some(match OPTIONS[i].store {
            Store::Music => super::HelpRef::LocKit(lockit::CHOICES[self.choices[i]].1),
            Store::Bit { .. } => super::HelpRef::ConfigHelp(OPTIONS[i].choices[self.choices[i]]),
        })
    }

    /// A frame of the update (8cb0e0).
    pub fn update(&mut self, save: &mut [u8], input: &MenuPad, out: &mut Vec<ConfigAsk>) {
        let (rep, trg) = (input.repeat, input.pressed);
        match self.state {
            0..=2 => self.state += 1,
            3 => {
                if rep & pad::UP != 0 {
                    out.push(ConfigAsk::Play(sound::MOVE));
                    loop {
                        self.cursor = if self.cursor == 0 { OPTIONS.len() - 1 } else { self.cursor - 1 };
                        if self.enabled[self.cursor] {
                            break;
                        }
                    }
                } else if rep & pad::DOWN != 0 {
                    out.push(ConfigAsk::Play(sound::MOVE));
                    loop {
                        self.cursor = (self.cursor + 1) % OPTIONS.len();
                        if self.enabled[self.cursor] {
                            break;
                        }
                    }
                } else {
                    let i = self.cursor;
                    if trg & pad::LEFT != 0 {
                        out.push(ConfigAsk::Play(sound::MOVE));
                        self.choices[i] = if self.choices[i] == 0 { 1 } else { self.choices[i] - 1 };
                        self.apply(save, i, out);
                    }
                    if trg & pad::RIGHT != 0 {
                        out.push(ConfigAsk::Play(sound::MOVE));
                        self.choices[i] = (self.choices[i] + 1) % 2;
                        self.apply(save, i, out);
                    }
                    if trg & pad::CANCEL != 0 {
                        self.state = 4;
                    }
                }
            }
            4 => {
                // (The language the options were opened in never changes here: no reload.)
                out.push(ConfigAsk::Play(sound::BACK));
                self.state = 5;
            }
            5 => self.state = 0xb,
            0xb => {
                self.state = 0xc;
                out.push(ConfigAsk::End);
                return;
            }
            _ => return,
        }
        out.push(ConfigAsk::Help(self.help()));
    }

    pub fn view(
        &self,
        config_text: Option<&aerugo_formats::KernelTable>,
        lockit: &dyn Fn(usize) -> Vec<u8>,
        save: &[u8],
    ) -> ConfigView {
        let second = super::second_text(save);
        let text = |id: u16| super::table_text(config_text, u32::from(id), false, second);
        ConfigView {
            rows: OPTIONS
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let (label, choices) = match o.store {
                        Store::Music => (
                            lockit(lockit::MUSIC),
                            [lockit(lockit::CHOICES[0].0), lockit(lockit::CHOICES[1].0)],
                        ),
                        Store::Bit { .. } => (text(o.label), [text(o.choices[0]), text(o.choices[1])]),
                    };
                    ConfigRow { label, choices, chosen: self.choices[i], enabled: self.enabled[i] }
                })
                .collect(),
            cursor: self.cursor,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigRow {
    pub label: Vec<u8>,
    pub choices: [Vec<u8>; 2],
    pub chosen: usize,
    pub enabled: bool,
}

/// What the Config screen shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigView {
    pub rows: Vec<ConfigRow>,
    pub cursor: usize,
}

impl super::draw::Draw<'_, '_> {
    /// 8cbab0: the ground, then each option on its row.
    pub(super) fn config(&mut self, v: &ConfigView) {
        use crate::menu_text::colour;
        use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};
        const PLAIN: u32 = 0x8080_8080;
        self.shape(-2, [0.0, 0.0, 512.0, 416.0], [0.0, 0.0, 1920.0, 1024.0], PLAIN, PLAIN);
        self.c.finish();
        let step = 740.0 / v.rows.len() as f32;
        for (i, r) in v.rows.iter().enumerate() {
            let top = i as f32 * step;
            self.config_plate(hx(210.0), hy(top + 220.0));
            self.c.finish();
            let f = self.f;
            f.text_shadowed(self.c, &r.label, [hx(470.0), hy(top + 228.0)], colour::WHITE, 0.78);
            self.shape(
                -1,
                [hx(654.0), hy(top + 223.0), hx(554.0), hy(54.0)],
                [1515.0, 170.0, 1959.0, 228.0],
                0x4080_8080,
                0x4080_8080,
            );
            self.c.finish();
            if i == v.cursor {
                self.hand(hx(440.0), hy(top + 232.0));
            }
            let col = if r.enabled { colour::WHITE } else { colour::GREY };
            for (k, t) in r.choices.iter().enumerate() {
                let at = hx(750.0) + hx(420.0) * k as f32;
                let w = f.width(t, 0.78);
                f.text_shadowed(self.c, t, [hx(210.0) + at - w * 0.5, hy(top + 228.0)], col, 0.78);
                if k == r.chosen && r.enabled {
                    // 8bf830: the line under the choice.
                    let x = (hx(60.0) + at).trunc();
                    let y = (hy(38.0) + hy(top + 228.0)).trunc();
                    self.shape(
                        200,
                        [x, y, hx(298.0), hy(8.0)],
                        [0.0, 0.422_851_56, 0.291_015_62, 0.430_664_06],
                        PLAIN,
                        PLAIN,
                    );
                }
            }
            self.c.finish();
        }
    }

    /// 8cb530: an option's row (1500 × 60, its ends 300 wide).
    fn config_plate(&mut self, x: f32, y: f32) {
        use crate::ui2d::{hd_to_ps2_x as hx, hd_to_ps2_y as hy};
        let (w, h) = (hx(1500.0), hy(60.0));
        let e = hx(300.0);
        let faded = |d: &mut Self, at: [f32; 4], inner: u32, outer: u32| {
            let [x, y, w, h] = at;
            d.shaded_box([x, y, e, h], outer, inner);
            d.shaded_box([x + e, y, w - e * 2.0, h], inner, inner);
            d.shaded_box([x + w - e, y, e, h], inner, outer);
        };
        faded(self, [x, y + h, w, hy(6.0)], 0x2600_0000, 0);
        self.shaded_box([x, y, e, h], 0x0070_212a, 0x4070_212a);
        self.shaded_box([x + e, y, hx(450.0), h], 0x4070_212a, 0x4070_212a);
        self.shaded_box([x + hx(750.0), y, hx(450.0), h], 0x4070_212a, 0x4003_0303);
        self.shaded_box([x + hx(1200.0), y, e, h], 0x4003_0303, 0x0003_0303);
        faded(self, [x, y + hy(1.0), w, hy(2.0)], 0x5aff_ffff, 0x00ff_ffff);
        faded(self, [x, y + h - hy(3.0), w, hy(3.0)], 0x8000_0000, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_read_and_write_the_settings_word() {
        let mut save = vec![0u8; 0x4000];
        save[SETTINGS..SETTINGS + 4].copy_from_slice(&(0x100u32 | 0x200 | 2).to_le_bytes());
        let mut c = Config::open(&save);
        // Subtitles on (first), Cursor on Memory (second), Help off (second: its bit clear).
        assert_eq!((c.choices[1], c.choices[3], c.choices[4]), (0, 1, 1));
        let mut out = Vec::new();
        c.choices[4] = 0;
        c.apply(&mut save, 4, &mut out);
        assert_eq!(u32_at(&save, SETTINGS) & 0x400, 0x400);
    }
}
