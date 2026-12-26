//! The character records as the original's character engine keeps them: one 0x880-byte record per body, with the
//! original's layout, set up the way the engine's allocation does it.
//!
//! Record (offsets from its start):
//! - +2 in use, +0xc position (+0x1c the previous one), +0x4c/+0x50/+0x54 velocity this frame (+0x50 the rise),
//!   +0x5c/+0x60/+0x64 scale, +0xbc/+0xc0/+0xc4 colour, +0x110, +0x154 speed, +0x158 facing, +0x168 heading of
//!   travel, +0x16c ground height, +0x170 run threshold, +0x174 (×100), +0x17c, +0x182 height mode, +0x183, +0x185
//!   mode, +0x194 / +0x198 flags, +0x19c the body it is attached to, +0x1b4, +0x1b8 −1 or the parent's tag,
//!   +0x1c4 the model block, +0x4d4, +0x4d8, +0x4e4/+0x4ec/+0x4f0/+0x4f4 water and height values, +0x500 push
//!   weight, +0x72c the motion, +0x736/+0x737, +0x73c, +0x740, +0x750, +0x824, +0x828 ground flags.

/// A record's size.
pub const SIZE: u32 = 0x880;
pub const POS: u32 = 0xc;
pub const PREV: u32 = 0x1c;
pub const VEL: u32 = 0x4c;
pub const SCALE: u32 = 0x5c;
pub const SPEED: u32 = 0x154;
pub const FACING: u32 = 0x158;
pub const HEADING: u32 = 0x168;
pub const GROUND: u32 = 0x16c;
pub const RUN_AT: u32 = 0x170;
pub const HEIGHT_MODE: u32 = 0x182;
pub const MODE: u32 = 0x185;
pub const FLAGS: u32 = 0x194;
pub const FLAGS2: u32 = 0x198;
/// The shadow's type (0 none, 1 a character's, 3 a weapon's; 82b820 swaps it).
pub const SHADOW_TYPE: u32 = 0x183;
pub const PARENT: u32 = 0x19c;
pub const PUSH_WEIGHT: u32 = 0x500;
/// The mode the body moves in (5013 sets it with [`MODE`]; the engine's step reads this one): 0 on the ground, 2 in
/// water.
pub const MOVE_MODE: u32 = 0x186;
/// How far a swimming body is pushed under its water height (and what it falls by).
pub const DIVE: u32 = 0x504;
/// The motion state: the plays the next range takes (−1: the sequence's own), a range runs, the motion, stopped (the
/// same motion set again starts over), the sequence halted, a motion a script set plays (what the motion waits
/// watch), the play count the sequence waits for, the motion plays frames a script gave, the blend frames, those of
/// the next motion (0: 4), the clock and the clock the pose shows (1/256 frames), the speed (0x100 normal), the
/// blend frames left, the range's own speed and the step.
pub const NEXT_PLAYS: u32 = 0x726;
pub const RANGE_RUNS: u32 = 0x728;
pub const MOTION: u32 = 0x72c;
pub const MOTION_STOPPED: u32 = 0x730;
pub const SEQUENCE_HALTED: u32 = 0x734;
pub const MOTION_WAIT: u32 = 0x736;
/// The moving values (value, target, frames: 82b990) of the body's colour (5015) and transparency (5033).
pub const SHADE_COLOUR: [u32; 3] = [0x330, 0x33c, 0x348];
pub const TRANSPARENCY: u32 = 0x354;
pub const PLAY_COUNT: u32 = 0x737;
pub const PLAYS_FRAMES: u32 = 0x738;
pub const BLEND: u32 = 0x73a;
pub const NEXT_BLEND: u32 = 0x73c;
pub const MOTION_CLOCK: u32 = 0x740;
pub const MOTION_SHOWN: u32 = 0x744;
pub const MOTION_SPEED: u32 = 0x750;
pub const BLEND_LEFT: u32 = 0x752;
pub const RANGE_SPEED: u32 = 0x754;
pub const MOTION_STEP: u32 = 0x756;
/// The motion slots (5025), 4 bytes each: 0 standing, 1 walking, 2 running, 16–19 in water; a value under 0x1000
/// picks from the model's own list, others are motion ids.
pub const MOTION_SLOTS: u32 = 0x75c;
/// The last frame whose motion events fired.
pub const EVENTS_SHOWN: u32 = 0x7f2;
/// The flag bit (of +0x194) set once a motion's blend is over.
pub const BLENDED: u32 = 16;
/// The flag bit with which the body turns towards its heading of travel by itself.
pub const AUTO_FACE: u32 = 10;
/// The speed above which a moving body runs, when none is given.
pub const RUN_THRESHOLD: f32 = 18.0;
/// The value a motion slot set to −1 takes.
pub const MOTION_SLOT_DEFAULTS: [i32; 20] = [0, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3];

/// The model block values a new record takes defaults from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    /// The camera width, the body's height and the camera height (block +0x24 / +0x28 / +0x2c; the game's
    /// MsGetChrCamWidth, its height getter and MsGetChrCamHeight read them back, scaled in battle) that a new
    /// body takes, and the scale (+0x34).
    pub camera_width: f32,
    pub height: f32,
    pub camera_height: f32,
    pub scale: f32,
    /// The body's thickness (block +0x20: the info block's +0x10, 1 without one; 82ad90 reads it).
    pub thickness: f32,
}

/// The values a block has without an info block (the model block set-up's defaults).
impl Default for Block {
    fn default() -> Self {
        Block { camera_width: 1.0, height: 0.0, camera_height: 8.0, scale: 1.0, thickness: 1.0 }
    }
}

/// The character engine's switches the scripts set.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Globals {
    /// Sg_EnableDrawMap / Sg_EnableDrawChr (natives 400e / 400f; both 1 when an event starts): the main loop
    /// (820ae0) runs the map's frame side only with the first (its objects' keyframes 908320, its draw 90bf10
    /// with the group mask and the texture animations' pushes, 91a240, the shadows' walk 830180, the wave step
    /// 9131d0; without it the scene's Distortion skips the frame) and the characters' hand-off to the scene
    /// (82ed50) only with the second. The scene itself keeps drawing what it was last handed. (Of the map's
    /// side the wave step, the Distortion and the shadows' ground quads are not ported at all.)
    pub draw_map: u8,
    pub draw_chr: u8,
    /// The switch 4046 sets ([12fb8fd]): while it is set the main loop skips its effects block (8213f0: the
    /// effect machine's frame 7ff680 and what follows it up to the screen channels). No script of the route to
    /// the Mi'ihen Highroad sets it; not ported (reported when set).
    pub switch_4046: u8,
    /// Body 0x66 plays motion 0x21092: while it does, the remaster holds the HD model's joints 0x6b and 0x6c at
    /// their rest pose.
    pub hd_joints_at_rest: u8,
    /// The second water height (403c; the bodies' step takes the higher of it and the water level) and the map
    /// alpha switch (821b00: on when an event starts, off on six maps, set by 4034): with it the scene draws
    /// the map's see-through pass and the pre-rendered layers before the characters' see-through pass
    /// (Sg_SetMapAlphaFast, the scene's +0xd4).
    pub second_water_height: f32,
    pub map_alpha: u8,
    /// Diving (4045): a swimming player body sinks while the pad's 0x40 button is held (its water depth offset
    /// +0x504 grows by 0.2 a frame up to 2).
    pub swim_dive: u8,
}

/// Whether the body is drawn (82ed50): no hide bit, not wholly transparent.
pub fn drawn(ch: &Chr) -> bool {
    ch.u8(0x180) == 0 && ch.f32(TRANSPARENCY) != 0.0
}

/// Whether the engine steps the body: in use and shown (or kept moving while hidden).
pub fn steps(ch: &Chr) -> bool {
    ch.u8(2) != 0 && (ch.u8(0x180) == 0 || ch.u8(0x181) != 0)
}

/// The turn a body makes by itself (flag [`AUTO_FACE`]) towards its heading of travel: at most 18 degrees a frame
/// standing, 20 walking, 30 running.
pub fn turn_to_heading(ch: &mut Chr) {
    if ch.u32(FLAGS) & 1 << AUTO_FACE == 0 {
        return;
    }
    let speed = ch.f32(SPEED);
    let most = f32::from_bits(if speed > ch.f32(RUN_AT) {
        0x3f06_0a90
    } else if speed == 0.0 {
        0x3ea0_d97a
    } else {
        0x3eb2_b8c0
    });
    let facing = toward(wrap(ch.f32(FACING)), wrap(ch.f32(HEADING)), most);
    ch.set_f32(FACING, facing);
}

/// The angle `from` turned towards `to` the short way, by at most `most`.
pub fn toward(from: f32, to: f32, most: f32) -> f32 {
    let d = wrap((f64::from(from) - f64::from(to)) as f32);
    if d == 0.0 {
        to
    } else if d > 0.0 {
        wrap((f64::from(from) - f64::from(if most <= d { most } else { d })) as f32)
    } else {
        wrap((f64::from(if -most < d { -d } else { most }) + f64::from(from)) as f32)
    }
}

/// The start of a body's step: the running flag, the velocity this frame along the heading (speed · 0.05 · 30 · the
/// frame time; the rise stays as its worker's move set it) and the place it leaves.
pub fn start_step(ch: &mut Chr, frame_time: f32) {
    let speed = ch.f32(SPEED);
    ch.set_flag(17, ch.f32(RUN_AT) < speed);
    if speed == 0.0 {
        ch.set_f32(VEL, 0.0);
        ch.set_f32(VEL + 8, 0.0);
    } else {
        let v = (f64::from(speed) * 0.05 * 30.0 * f64::from(frame_time)) as f32;
        let h = f64::from(ch.f32(HEADING));
        ch.set_f32(VEL, (h.cos() as f32) * v);
        ch.set_flag(25, true);
        ch.set_f32(VEL + 8, (h.sin() as f32) * v);
    }
    for k in 0..4 {
        let at = ch.u32(POS + k * 4);
        ch.set_u32(PREV + k * 4, at);
    }
}

/// Ch_Anim's height step (832e10, after the body step) for one body in use: the under-water flag (+0x194 bit
/// 0x20000000: `level` < y − 8.5), then by the height mode (+0x182): 0 kept from going below its ground (+0x16c)
/// unless off the walk mesh (bit 0x80), 1 on its ground, 2 floating: a water depth offset (+0x504) that sinks
/// the body above the water (0.32688832 a frame) and lifts it back (0.16344416 a frame, at half weight; below
/// `top` it rises a tenth of the way to it), never more than twice its depth ratio, a depth (+0x4fc) easing
/// over 30 frames toward the larger of +0x4e4 and +0x514, the ground keeping it that far up. `top` is the larger
/// of the second water height and the water level ([13009dc], raised to [13009d8] first).
pub fn height_step(ch: &mut Chr, level: f32, top: f32) {
    let y = ch.f32(POS + 4);
    let below = y - 8.5;
    let f = ch.u32(FLAGS);
    ch.set_u32(FLAGS, if level < below { f | 0x2000_0000 } else { f & !0x2000_0000 });
    match ch.u8(HEIGHT_MODE) {
        0 => {
            ch.set_f32(0x504, 0.0);
            if ch.u32(FLAGS) & 0x80 == 0 && ch.f32(GROUND) < y {
                ch.set_f32(POS + 4, ch.f32(GROUND));
            }
        }
        1 => {
            ch.set_f32(POS + 4, ch.f32(GROUND));
            ch.set_f32(0x504, 0.0);
        }
        2 => {
            let mut y = y;
            let mut ratio = 0.0f32;
            let lifting = if below <= level {
                if level < y {
                    ratio = (y - level) / 8.5;
                }
                ratio != 0.0
            } else {
                ratio = 1.0;
                true
            };
            let weight = if lifting {
                let v = ch.f32(0x504) - 0.163_444_16;
                ch.set_f32(0x504, v);
                if y < top {
                    y = (top - y) / 10.0 + y;
                    if v < 0.0 {
                        ch.set_f32(0x504, 0.0);
                    }
                }
                0.5
            } else {
                ch.set_f32(0x504, ch.f32(0x504) + 0.326_888_32);
                1.0
            };
            if ch.f32(0x504) < ratio * -2.0 {
                ch.set_f32(0x504, ratio * -2.0);
            }
            let r = if ch.f32(0x4e4) <= ch.f32(0x514) { ch.f32(0x514) } else { ch.f32(0x4e4) };
            let depth = (r - ch.f32(0x4fc)) / 30.0 + ch.f32(0x4fc);
            ch.set_f32(0x4fc, depth);
            if ch.f32(GROUND) < ch.f32(0x504) + y + depth {
                y = ch.f32(GROUND) - depth;
                ch.set_f32(0x504, 0.0);
            }
            ch.set_f32(POS + 4, ch.f32(0x504) * weight + y);
        }
        _ => {}
    }
}

/// One character record.
#[derive(Clone, PartialEq)]
pub struct Chr {
    bytes: Vec<u8>,
    /// FFX-2's part of the record: a body with it turns, stands and looks by that game's rules.
    second: Option<crate::ffx2::body::Body>,
}

impl std::fmt::Debug for Chr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Chr").finish_non_exhaustive()
    }
}

macro_rules! access {
    ($get:ident, $set:ident, $t:ty, $n:expr) => {
        pub fn $get(&self, a: u32) -> $t {
            let o = a as usize;
            <$t>::from_le_bytes(self.bytes[o..o + $n].try_into().unwrap())
        }
        pub fn $set(&mut self, a: u32, v: $t) {
            let o = a as usize;
            self.bytes[o..o + $n].copy_from_slice(&v.to_le_bytes());
        }
    };
}

impl Chr {
    access!(u8, set_u8, u8, 1);
    access!(i8, set_i8, i8, 1);
    access!(u16, set_u16, u16, 2);
    access!(i16, set_i16, i16, 2);
    access!(u32, set_u32, u32, 4);
    access!(i32, set_i32, i32, 4);
    access!(f32, set_f32, f32, 4);

    /// A flag bit of the first flags word set to `on`.
    pub fn set_flag(&mut self, bit: u32, on: bool) {
        let f = self.u32(FLAGS);
        self.set_u32(FLAGS, f & !(1 << bit) | u32::from(on) << bit);
    }

    /// Place the body (its previous place too), as the engine's position set does.
    pub fn set_pos(&mut self, p: [f32; 3]) {
        for k in 0..3 {
            self.set_f32(POS + k * 4, p[k as usize]);
            self.set_f32(PREV + k * 4, p[k as usize]);
        }
        let w = self.u32(POS + 0xc);
        self.set_u32(PREV + 0xc, w);
        self.set_u32(FLAGS, self.u32(FLAGS) | 0x0200_0000);
        self.set_u16(0x824, 0xffff);
    }

    /// The facing (82b520): one that is not a number is refused and leaves 0.
    pub fn set_facing(&mut self, v: f32) {
        self.set_f32(FACING, if v.is_finite() { v } else { 0.0 });
    }

    /// The speed above which a moving body runs (0 or less: the default); the old one back.
    pub fn set_run_threshold(&mut self, v: f32) -> f32 {
        let old = self.f32(RUN_AT);
        self.set_f32(RUN_AT, if v <= 0.0 { RUN_THRESHOLD } else { v });
        old
    }

    /// A motion slot (−1: the slot's default).
    pub fn set_motion_slot(&mut self, slot: usize, motion: i32) {
        if let Some(&default) = MOTION_SLOT_DEFAULTS.get(slot) {
            self.set_i32(MOTION_SLOTS + slot as u32 * 4, if motion == -1 { default } else { motion });
        }
    }

    /// A motion slot's value.
    pub fn motion_slot(&self, slot: usize) -> i32 {
        self.i32(MOTION_SLOTS + slot as u32 * 4)
    }

    /// Ch_MotionSetHokan: the frames the motion blends over; 0 blends every channel again at once.
    pub fn set_blend(&mut self, frames: i32) {
        self.set_flag(BLENDED, false);
        self.set_i16(BLEND, frames as i16);
    }

    /// Ch_MotionSetNextHokan: the frames the next motion set blends over (−1: the default 4, 0: one).
    pub fn set_next_blend(&mut self, frames: i32) {
        self.set_i16(
            NEXT_BLEND,
            match frames {
                -1 => 0,
                0 => 1,
                v => v as i16,
            },
        );
    }

    /// chr_motion_stop: no script's motion plays, and the same one set again starts over.
    pub fn stop_motion(&mut self) {
        self.set_u32(MOTION_STOPPED, 1);
        self.set_u8(MOTION_WAIT, 0);
        self.set_u16(RANGE_RUNS, 0);
    }

    /// A motion a script set plays (what the motion waits watch).
    pub fn motion_plays(&self) -> bool {
        self.u8(MOTION_WAIT) != 0
    }

    /// Makes the body one of FFX-2's.
    pub fn make_second(&mut self) {
        self.second = Some(crate::ffx2::body::Body::default());
    }

    pub fn is_second(&self) -> bool {
        self.second.is_some()
    }

    pub(crate) fn second(&self) -> crate::ffx2::body::Body {
        self.second.unwrap_or_default()
    }

    pub(crate) fn second_mut(&mut self) -> &mut crate::ffx2::body::Body {
        self.second.get_or_insert_default()
    }

    /// The record's bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn pos(&self) -> [f32; 3] {
        [self.f32(POS), self.f32(POS + 4), self.f32(POS + 8)]
    }

    /// A new record for model `id` (the allocation's setter chain, as far as traced).
    pub fn allocate(id: u16, block: Block) -> Chr {
        let mut c = Chr { bytes: vec![0; SIZE as usize], second: None };
        c.set_u16(0, id);
        c.set_u8(2, 1);
        for a in [0x7e4, 0x7e6, 0x190, 0x192, 0x1b8, 0x1ba] {
            c.set_u16(a, 0xffff);
        }
        c.set_pos([0.0; 3]);
        c.set_u8(HEIGHT_MODE, 1);
        c.set_f32(0xbc, 1.0);
        c.set_f32(0xc0, 1.0);
        c.set_f32(0xc4, 1.0);
        // Ch_SetShade(1), Ch_SetShadeCol(1, 1, 1) (current and target), Ch_SetShadeColEffect(1, 1, 1), Ch_SetShadeID(1)
        // and Ch_SetTransparent(1), none moving (82b990: current, target, frames).
        for at in [0x360, 0x330, 0x33c, 0x348, 0x36c, 0x354] {
            c.set_f32(at, 1.0);
            c.set_f32(at + 4, 1.0);
        }
        c.set_u16(0x750, 0x100);
        c.set_f32(0x174, (50.0f64 * 100.0) as f32);
        c.set_f32(PUSH_WEIGHT, 1.0);
        for k in 0..3 {
            c.set_f32(SCALE + k * 4, block.scale);
        }
        c.set_f32(0x4f4, block.camera_height);
        c.set_f32(0x4f0, block.height);
        c.set_f32(0x4e4, -1.0);
        c.set_f32(0x4ec, block.camera_width);
        c.set_f32(0x17c, f32::from_bits(0x3e4c_cccd));
        c.set_flag(20, true);
        for (slot, motion) in [(0, 0), (1, 1), (2, 2), (16, -1), (17, -1), (18, -1), (19, -1)] {
            c.set_motion_slot(slot, motion);
        }
        c.set_i16(NEXT_BLEND, 1);
        c.set_flag(11, true);
        c.set_run_threshold(-1.0);
        c.set_flag(10, true);
        c.set_flag(18, true);
        c.set_u32(0x828, 0xfffe_0000);
        c.set_flag(19, true);
        c.set_f32(0x1b4, 1.0);
        c.set_flag(30, true);
        c.set_flag(22, true);
        // 835020(chr, 0): the neck's ease divisor (+0x420) is 6 for 0.
        c.set_f32(0x420, 6.0);
        let f2 = c.u32(FLAGS2);
        c.set_u32(FLAGS2, f2 | 0x100);
        c.set_f32(0x110, 1.0);
        c.set_u32(0x408, 1);
        // Its elements ease towards their motion while it stands (elements::ease_of).
        c.set_u16(0x870, 1);
        c.set_u8(
            0x183,
            match id >> 12 {
                0..=3 => 1,
                0xf => 3,
                _ => 0,
            },
        );
        if id >> 12 == 0xf {
            c.set_u32(FLAGS, c.u32(FLAGS) | 0x40);
        }
        c.set_f32(0x4d8, f32::from_bits(0x449a_4000));
        cloth::allocate(&mut c);
        c
    }
}

pub mod cloth;
pub mod drawn_bounds;
pub mod elements;
pub mod solid;

/// The character engine's π (3.141592 as a float).
pub const BODY_PI: f32 = f32::from_bits(0x4049_0fd8);

/// The character engine's own angle wrap (into ±3.141592 by steps of 6.283184, each step stored as a float).
pub fn wrap(mut x: f32) -> f32 {
    let (pi, tau) = (f64::from(BODY_PI), f64::from(f32::from_bits(0x40c9_0fd8)));
    while pi < f64::from(x) {
        x = (f64::from(x) - tau) as f32;
    }
    while f64::from(x) < -pi {
        x = (f64::from(x) + tau) as f32;
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(mode: u8, y: f32, ground: f32) -> Chr {
        let mut c = Chr::allocate(1, Block::default());
        c.set_u8(HEIGHT_MODE, mode);
        c.set_pos([0.0, y, 0.0]);
        c.set_f32(GROUND, ground);
        c
    }

    #[test]
    fn a_body_on_its_ground_follows_it_down_and_up() {
        // Y points down: −10 is above −5.
        let mut c = body(1, -10.0, -5.0);
        height_step(&mut c, 1.0e6, 1.0e6);
        assert_eq!(c.pos()[1], -5.0);
        let mut c = body(1, -5.0, -10.0);
        height_step(&mut c, 1.0e6, 1.0e6);
        assert_eq!(c.pos()[1], -10.0);
    }

    #[test]
    fn mode_0_only_keeps_a_body_from_sinking_below_its_ground() {
        let mut c = body(0, -10.0, -5.0);
        height_step(&mut c, 1.0e6, 1.0e6);
        assert_eq!(c.pos()[1], -10.0);
        let mut c = body(0, -5.0, -10.0);
        height_step(&mut c, 1.0e6, 1.0e6);
        assert_eq!(c.pos()[1], -10.0);
        // Off the walk mesh (flag 0x80) the ground does not hold it.
        let mut c = body(0, -5.0, -10.0);
        c.set_u32(FLAGS, c.u32(FLAGS) | 0x80);
        height_step(&mut c, 1.0e6, 1.0e6);
        assert_eq!(c.pos()[1], -5.0);
    }
}
