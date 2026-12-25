//! Blitz Ace (magic_0393): Tidus kicks the blitzball, with or without his partner (the party member with the most
//! affection, 7b7d00), through the reel window, into the target. The driver block's values (DAT 102ef000 +):
//! the actor's place (+0x1c10) and facing (+0x1ee0), the partner (+0x1ee8) and its model (+0x1eec, −1 none), the
//! ball's place (+0x1c00), the kick's start and end (+0x1c30, +0x1c40), the flight's pitch and yaw (+0x1c50 /
//! +0x1c54), the frames left of the flight (+0x1ef4) and of the sparks (+0x1ef8), the held body's matrix (+0x1bb0,
//! its turns +0x1bf0 / +0x1bf4 / +0x1bf8, its place +0x1be0) and the actor's (+0x1b50, +0x1b90 / +0x1b94 / +0x1b98),
//! the return's frames (+0x1efc), the parts' blocks (0x130 each). Trace: work/decomp/magic0393/port-notes.md.

use super::Part;
use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::OverdriveState;
use super::sdk::EffectApi;
use crate::chr::elements::{IDENTITY, Mat, apply4, rot_x, rot_y};

/// The ball's model (its body the effect's own).
pub const BALL_MODEL: u16 = 0x4029;
/// 10002180's eight parts' callback frames (1000a0bc, less 0xc3).
const BURST_FRAMES: [i32; 8] = [0xc4, 0xd2, 0xdd, 0xeb, 0xfa, 0x110, 0x126, 0x141];
/// The partner's OEF2 kind-6 entries (1000a364 + partner · 4) and the target kinds whose hit is part 3
/// (1000aac0, −1 ended).
const PARTNER_ENTRIES: u32 = 0x1000_a364;
const BIG_TARGETS: u32 = 0x1000_aac0;
/// The part-block count the file uses (blocks 0–22).
const BLOCKS: usize = 23;

/// Blitz Ace's driver values.
#[derive(Debug, Clone, PartialEq)]
pub struct Blitz {
    pub partner: i32,
    pub partner_model: i32,
    pub partner_entry: u32,
    /// The ball's body (its handle) and the partner model's body.
    pub ball: u32,
    pub partner_body: u32,
    pub ball_at: [f32; 4],
    pub kick_from: [f32; 4],
    pub kick_to: [f32; 4],
    pub flight_turn: [f32; 2],
    pub flight_left: i32,
    pub spark_left: i32,
    pub return_left: i32,
    /// The held bodies' matrices: the actor's (+0x1b50) and the target's (+0x1bb0), each its turns (x, y, z) and
    /// its place.
    pub actor_turn: [f32; 3],
    pub target_turn: [f32; 3],
    pub target_place: [f32; 4],
    /// +0x1ba0: the place the effect camera's zoom follows.
    pub focus: [f32; 4],
    /// The matrices holding the actor (+0x1b50) and the ball (+0x1bb0) while they do (0x34c points the body at
    /// them; the timeline task moves their place rows each frame).
    pub actor_held: Option<Mat>,
    pub ball_held: Option<Mat>,
    /// The frame's parts by their block (driver + block · 0x130).
    pub blocks: [Option<usize>; BLOCKS],
}

impl Default for Blitz {
    fn default() -> Self {
        Blitz {
            partner: -1,
            partner_model: -1,
            partner_entry: 0,
            ball: 0,
            partner_body: 0,
            ball_at: [0.0, 0.0, 0.0, 1.0],
            kick_from: [0.0, 0.0, 0.0, 1.0],
            kick_to: [0.0, 0.0, 0.0, 1.0],
            flight_turn: [0.0; 2],
            flight_left: 0,
            spark_left: 0,
            return_left: 0,
            actor_turn: [0.0; 3],
            target_turn: [0.0; 3],
            target_place: [0.0, 0.0, 0.0, 1.0],
            focus: [0.0, 0.0, 0.0, 1.0],
            actor_held: None,
            ball_held: None,
            blocks: [None; BLOCKS],
        }
    }
}

/// A turn wrapped into ±π.
fn wrap(v: f32) -> f32 {
    if v > std::f32::consts::PI {
        v - 6.283_185_5
    } else if v < -std::f32::consts::PI {
        v + 6.283_185_5
    } else {
        v
    }
}

/// `v` turned about Y by `yaw` (the files' unit, rot X 0, rot Y matrix).
fn turned(yaw: f32, v: [f32; 4]) -> [f32; 4] {
    apply4(&rot_y(&rot_x(&IDENTITY, 0.0), yaw), v)
}

fn add(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], 1.0]
}

fn lerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let u = 1.0 - t;
    [a[0] * t + b[0] * u, a[1] * t + b[1] * u, a[2] * t + b[2] * u, 1.0]
}

/// The file's own functions its timeline names (the shared ones, the after-image and the reel window, are the
/// toolkit's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlitzStep {
    Load,
    Raise,
    Aim,
    Burst,
    Glow,
    Take,
    Drop,
    Turn,
    Voice,
    Catch,
    Flare,
    Release,
    FreeCamera,
    Kick,
    Flight,
    Finish,
    Juggle,
    JuggleFrame,
    JuggleEnd,
    Miss,
    Return,
    /// The tests (opcode 49): no partner (100024b0), the input failed (10002f70).
    NoPartner,
    InputFailed,
    /// 0450's own: the tilt down (10006190), its frame (100063e0), upright again (10006490).
    Tilt,
    TiltFrame,
    Upright,
}

impl BlitzStep {
    pub fn of(addr: u32) -> Option<BlitzStep> {
        use BlitzStep::*;
        Some(match addr {
            0x1000_1990 => Load,
            0x1000_1b50 => Raise,
            0x1000_1e10 => Aim,
            0x1000_2180 => Burst,
            0x1000_23b0 => Glow,
            0x1000_19f0 => Take,
            0x1000_2460 => Drop,
            0x1000_2bf0 => Turn,
            0x1000_2c90 => Voice,
            0x1000_2e50 => Catch,
            0x1000_2fd0 => Flare,
            0x1000_3020 => Release,
            0x1000_3050 => FreeCamera,
            0x1000_30e0 => Kick,
            0x1000_39a0 => Flight,
            0x1000_3cd0 => Finish,
            0x1000_24d0 => Juggle,
            0x1000_2960 => JuggleFrame,
            0x1000_2b70 => JuggleEnd,
            0x1000_3d90 => Miss,
            0x1000_3e40 => Return,
            0x1000_24b0 => NoPartner,
            0x1000_2f70 => InputFailed,
            // 0450 (under water): 393's steps at its own addresses, and its own three.
            0x1000_59a0 => Load,
            0x1000_5b40 => Raise,
            0x1000_5e00 => Aim,
            0x1000_5fa0 => Burst,
            0x1000_5a00 => Take,
            0x1000_6ed0 => Catch,
            0x1000_6ff0 => Flare,
            0x1000_7040 => Release,
            0x1000_7070 => FreeCamera,
            0x1000_7100 => Kick,
            0x1000_7980 => Flight,
            0x1000_7c40 => Finish,
            0x1000_65e0 => Juggle,
            0x1000_6a70 => JuggleFrame,
            0x1000_6c80 => JuggleEnd,
            0x1000_7ca0 => Miss,
            0x1000_7d50 => Return,
            0x1000_6f90 => InputFailed,
            0x1000_6190 => Tilt,
            0x1000_63e0 => TiltFrame,
            0x1000_6490 => Upright,
            _ => return None,
        })
    }
}

/// The under-water return's curves (10003520 on 1000a174's eight keys, 10003620 on 1000ab88's twelve angles): a
/// key `x` along the table, each end of its span pulled toward the middle of its neighbours by its distance from
/// the span's middle (over 1.51), then the two ends mixed by the fraction; the angles offset by π and taken the
/// short way round, the result in a turn less π.
pub(super) fn table_curve(keys: &[f32], x: f32) -> f32 {
    let n = keys.len() as i32;
    let i = x as i32;
    let key = |k: i32| keys.get(k.clamp(0, n - 1) as usize).copied().unwrap_or(0.0);
    let mut a = key(i);
    let mut b = if i == n - 1 { a } else { key(i + 1) };
    let f = x - i as f32;
    if f < 0.5 {
        if i != 0 {
            a += ((key(i - 1) + b) * 0.5 - a) / (1.51 / (0.5 - f));
        }
    } else {
        let j = if i < n - 2 { i + 2 } else { n - 1 };
        b += ((key(j) + a) * 0.5 - b) / (1.51 / (f - 0.499_999));
    }
    if f == 0.0 { a } else { (b - a) / (1.0 / f) + a }
}

pub(super) fn table_angle(keys: &[f32], x: f32) -> f32 {
    use std::f32::consts::PI;
    const TAU: f32 = 6.283_185_5;
    let n = keys.len() as i32;
    let i = x as i32;
    let key = |k: i32| keys.get(k.clamp(0, n - 1) as usize).copied().unwrap_or(0.0) + PI;
    // `v` taken the short way from `from`.
    let near = |from: f32, v: f32| {
        if from > v {
            if from - v > PI { v + TAU } else { v }
        } else if v - from > PI {
            v - TAU
        } else {
            v
        }
    };
    let mut a = key(i);
    let mut b = if i == n - 1 { a } else { near(a, key(i + 1)) };
    let f = x - i as f32;
    if f < 0.5 {
        if i != 0 {
            let c = near(a, key(i - 1));
            a += ((c + b) * 0.5 - a) / (1.51 / (0.5 - f));
        }
    } else {
        let j = if i < n - 2 { i + 2 } else { n - 1 };
        let c = near(b, key(j));
        b += ((c + a) * 0.5 - b) / (1.51 / (f - 0.499_999));
    }
    let mut r = if f == 0.0 { a } else { (b - a) / (1.0 / f) + a };
    let turns = (r / TAU) as i32;
    if turns > 0 {
        r -= turns as f32 * TAU;
    }
    if r < 0.0 { r + PI } else { r - PI }
}

impl Effect {
    /// The file is Blitz Ace under water (0450).
    pub(super) fn blitz_water(&self) -> bool {
        self.magic == 450
    }

    fn blitz<'a>(&self, od: &'a mut OverdriveState) -> &'a mut Blitz {
        od.blitz.get_or_insert_with(Default::default)
    }

    /// The first target's slot (the command's byte 1) and its handle.
    fn blitz_target(t: &Toolkit, h: &Host) -> (u8, u32) {
        let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
        let handle = h.api.as_deref().map_or(0, |a| a.chr_handle(slot));
        (slot, handle)
    }

    /// 10006be0: part record `record` started in block `block` (its old part replaced), at `scale`, with its
    /// one-frame callback.
    #[allow(clippy::too_many_arguments)]
    fn blitz_part(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        block: usize,
        record: u32,
        scale: f32,
        callback_frame: i32,
        at_frame: Option<Callback>,
    ) -> usize {
        let p = self.start_sdk_part(h, record, scale, callback_frame, at_frame);
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        self.blitz(od).blocks[block] = Some(k);
        k
    }

    /// op_random(x): the VU random in [−x, x).
    fn blitz_random(&mut self, h: &mut Host, x: f32) -> f32 {
        let mut dummy = Part::default();
        self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(x) as f32)
    }

    /// A part block freed when it is in the part list (10006900 / 0xb24; its flags' live bit off).
    fn blitz_free(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, block: usize) {
        if let Some(k) = self.blitz(od).blocks[block] {
            self.free_sdk_part(&mut t.frame, h, k);
        }
    }

    /// A held body's matrix (10001b50 / 100030e0 / 100024d0): unit; scale by the model size · 0.001 times the
    /// body's own scale (+0x5c / +0x60 / +0x64); turned about Z, X then Y; at `place`.
    fn held_matrix(h: &Host, handle: u32, turn: [f32; 3], place: [f32; 4]) -> Mat {
        let Some(api) = h.api.as_deref() else { return IDENTITY };
        let mut m = super::overdrives::held_body_matrix(api, handle, turn);
        m[12..16].copy_from_slice(&place);
        m
    }

    /// 0x348 / 0x34c: the body held by the effect's matrix (opus_chara_root_m_get takes its root first: the body
    /// keeps where it is until the matrix changes); `m` none lets it go.
    fn hold_by(h: &mut Host, handle: u32, m: Option<Mat>) {
        let Some(api) = h.api.as_deref_mut() else { return };
        api.set_org(handle, m);
    }

    /// The actor (`ball` false) or the ball held by the driver's matrix `m` (none: let go).
    fn hold(&mut self, od: &mut OverdriveState, h: &mut Host, handle: u32, ball: bool, m: Option<Mat>) {
        let b = self.blitz(od);
        if ball {
            b.ball_held = m;
        } else {
            b.actor_held = m;
        }
        Self::hold_by(h, handle, m);
    }

    // ---- The handlers. ----

    /// 10001990: the ball's (and the partner model's) data read (0x10 chr_data_read, 0x6c the resident motions).
    pub(super) fn blitz_load(&mut self, od: &mut OverdriveState) {
        let b = self.blitz(od);
        log::trace!("Blitz Ace: model {BALL_MODEL:#x} and partner model {} read", b.partner_model);
    }

    /// 10001b50: part 10 at the actor's place less 0.5 up, turned by its facing; the actor held by its own
    /// matrix (turns 0, facing, 0 at its place); the zoom ramp (10005d80(0)).
    pub(super) fn blitz_raise(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (place, facing) = (od.place, od.facing);
        // (Under water, 10005b40: part 2.)
        let n = if self.blitz_water() { 2 } else { 10 };
        let k = self.blitz_part(t, od, h, n, n as u32, 0.015, 0, None);
        t.frame.parts[k].offset = [place[0], place[1] - 0.5, place[2], 1.0];
        t.frame.parts[k].turn[1] = facing;
        let b = self.blitz(od);
        b.actor_turn = [0.0, facing, 0.0];
        b.focus = place;
        let handle = t.frame.targets.attacker_handle;
        self.add_light(t, 1.0, 0.5, 0x1e, 0);
        let root = h.api.as_deref().and_then(|a| a.chr_root(handle));
        let m = root.unwrap_or_else(|| Self::held_matrix(h, handle, [0.0, facing, 0.0], place));
        self.hold(od, h, handle, false, Some(m));
    }

    /// 10001e10: the target's height (an enemy's reach, else its model block's +0x20 times its z scale) + 35
    /// along the facing from the target's place at the actor's height: three part 9 starts there (frames 0, 5,
    /// 8; (op_random(0.2) + 1) · 0.0125) in blocks 12–14 with origins (0, 0, −5), (5, 0, −13), (−3, 0, −17).
    pub(super) fn blitz_aim(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (slot, handle) = Self::blitz_target(t, h);
        let Some(api) = h.api.as_deref() else { return };
        let height = if slot < 0x20 {
            api.reach(slot)
        } else {
            log::error!(
                "GAP: Blitz Ace: a target past the records (its model block's +0x20 height) is not read"
            );
            0.0
        } + 35.0;
        let p = api.chr_position(handle);
        if self.blitz_water() {
            // 10005e00: at the target's own height; no parts.
            let at = add([p[0], p[1], p[2], 1.0], turned(od.facing, [0.0, 0.0, height, 0.0]));
            self.blitz(od).focus = at;
            return;
        }
        let at = add([p[0], od.place[1], p[2], 1.0], turned(od.facing, [0.0, 0.0, height, 0.0]));
        self.blitz(od).focus = at;
        let facing = od.facing;
        for (block, frame, origin) in
            [(12, 0, [0.0, 0.0, -5.0]), (13, 5, [5.0, 0.0, -13.0]), (14, 8, [-3.0, 0.0, -17.0])]
        {
            let scale = (self.blitz_random(h, 0.2) + 1.0) * 0.0125;
            let k = self.blitz_part(t, od, h, block, 9, scale, frame, None);
            let p = &mut t.frame.parts[k];
            p.offset = at;
            p.turn[1] = facing;
            p.origin = [origin[0], origin[1], origin[2], 1.0];
        }
    }

    /// 10002180: eight part 6 starts (blocks 15–22; their callback frames 1000a0bc less 0xc3, all hits landing;
    /// (op_random(0.2) + 1) · 0.02) at the target's element 0x10 moved ±2 at random, turned at random (±π).
    pub(super) fn blitz_burst(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (_, handle) = Self::blitz_target(t, h);
        let Some(at) = h.api.as_deref().and_then(|a| a.element_place(handle, 0x10)) else {
            log::error!("GAP: Blitz Ace: the target's element 0x10 is not placed yet");
            return;
        };
        for (n, frame) in BURST_FRAMES.iter().enumerate() {
            let scale = (self.blitz_random(h, 0.2) + 1.0) * 0.02;
            let k = self.blitz_part(t, od, h, 15 + n, 6, scale, frame - 0xc3, Some(Callback::AllHits));
            let turn = [
                self.blitz_random(h, std::f32::consts::PI),
                self.blitz_random(h, std::f32::consts::PI),
                self.blitz_random(h, std::f32::consts::PI),
            ];
            let off = [self.blitz_random(h, 2.0), self.blitz_random(h, 2.0), self.blitz_random(h, 2.0)];
            let p = &mut t.frame.parts[k];
            p.turn = turn;
            p.offset = [at[0] + off[0], at[1] + off[1], at[2] + off[2], 1.0];
        }
    }

    /// 100023b0: part 9 (block 9, 0.01) at the target point with the facing, origin z −23; part 8 (block 8,
    /// record 8, its callback frame 0x22) turned by the facing, its every-frame callback once at the actor's
    /// element 8 (10002370).
    pub(super) fn blitz_glow(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let facing = od.facing;
        let at = self.blitz(od).focus;
        let k = self.blitz_part(t, od, h, 9, 9, 0.01, 0, None);
        let p = &mut t.frame.parts[k];
        p.offset = at;
        p.turn[1] = facing;
        p.origin[2] = -23.0;
        let k = self.blitz_part(t, od, h, 8, 8, 0.01, 0x22, None);
        let p = &mut t.frame.parts[k];
        p.turn[1] = facing;
        p.each_frame = Some(Callback::ElementPlace { handle: t.frame.targets.attacker_handle, element: 8 });
    }

    /// 100019f0: the partner model's body and the ball's made (0x0, 0x68, 0x28) and added to the effect's chr
    /// list (0x21, 0x20); the ball hung on the partner model's option point 4 (partner 6, whose model part 1 is then
    /// shown: 0x35c / 0x458) or 0xe.
    pub(super) fn blitz_take(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (partner, model) = {
            let b = self.blitz(od);
            (b.partner, b.partner_model)
        };
        let Some(api) = h.api.as_deref_mut() else { return };
        // The list's bytes 1 and 2 (102f7ff5 / 102f7ff6, after the one target), the count up by each.
        let partner_body = if model != -1 { api.effect_body(model as u16) } else { 0 };
        let ball = api.effect_body(BALL_MODEL);
        let targets = &mut t.frame.targets;
        targets.slots.truncate(1);
        targets.hits.truncate(1);
        targets.add_own(0x20, ball);
        if partner_body != 0 {
            targets.add_own(0x21, partner_body);
        }
        if partner_body != 0 {
            let key = if partner == 6 {
                let handle = api.chr_handle(6);
                api.set_part_hidden(handle, 1, 0);
                4
            } else {
                0xe
            };
            api.chr_attach(ball, partner_body, key);
        }
        let b = self.blitz(od);
        b.ball = ball;
        b.partner_body = partner_body;
    }

    /// 10002460: the zoom's place 40 under the actor's; 0x9e4 ([11a006e] bit 0: the ET machine's flag).
    pub(super) fn blitz_drop(&mut self, od: &mut OverdriveState) {
        let place = od.place;
        self.blitz(od).focus = [place[0], place[1] - 40.0, place[2], 1.0];
        log::trace!("Blitz Ace: 0x9e4 sets the ET machine's flag [11a006e] bit 0 (nothing ported reads it)");
    }

    /// 10002bf0: the partner model turned to face the kick (3π/2 less the facing plus 3π/4, wrapped).
    pub(super) fn blitz_turn(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let body = self.blitz(od).partner_body;
        let f = wrap(4.712_389 - wrap(od.facing + 2.356_194_5));
        log::trace!("Blitz Ace: 100043b0 before the turn (its own frame work) is not read");
        if let Some(api) = h.api.as_deref_mut() {
            api.set_chr_facing(body, f);
        }
    }

    /// 10002c90: the partner's voice (its OEF2 kind-6 entry) unless 0xeac answers 1 or 2.
    pub(super) fn blitz_voice(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let entry = self.blitz(od).partner_entry;
        let record = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, entry);
        let sound = super::sdk::EffectSound::of(&self.space, record);
        log::trace!("Blitz Ace: 0xeac (641100) is taken as neither 1 nor 2");
        if let Some(api) = h.api.as_deref_mut() {
            api.sound_on(sound, 0x40, 0x100);
        }
    }

    /// 10002e50: the zoom 40 under the actor; the ball hung on the actor's option point 0x12 (let go of the
    /// partner first); part 7 (block 7, 0.001) before the camera (10002d00: mode 2, value 6); the target's effects
    /// the actor's weapon hidden (0x36c MsGetWeaponHandle / 0x404); partner 6's model part 1 hidden.
    pub(super) fn blitz_catch(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let place = od.place;
        let water = self.blitz_water();
        let (ball, partner_body, partner) = {
            let b = self.blitz(od);
            // (Under water, 10006ed0: at the actor's own height.)
            b.focus = [place[0], place[1] - if water { 0.0 } else { 40.0 }, place[2], 1.0];
            (b.ball, b.partner_body, b.partner)
        };
        let attacker = t.frame.targets.attacker_handle;
        if let Some(api) = h.api.as_deref_mut() {
            if partner_body != 0 {
                api.chr_attach(ball, 0, 0);
            }
            api.chr_attach(ball, attacker, 0x12);
        }
        let k = self.blitz_part(t, od, h, 7, 7, 0.001, 0, None);
        let p = &mut t.frame.parts[k];
        p.each_frame = Some(if water { Callback::CameraFrontFadeOut } else { Callback::CameraFrontFade });
        p.mode = 2;
        p.value = 6;
        if water {
            // (No weapon hidden, no partner.)
            return;
        }
        let attacker_slot = t.frame.targets.attacker;
        if let Some(api) = h.api.as_deref_mut() {
            let weapon = api.weapon_handle(attacker_slot, 0);
            api.hide_effect(weapon, true);
            if partner == 6 {
                let handle = api.chr_handle(6);
                api.set_part_hidden(handle, 1, 1);
            }
        }
    }

    /// 10002fd0: part 5 (block 5, its callback frame 0xd, 0.007) turned π/4 about X and by the facing, once at the
    /// ball's element 6 (10002f80).
    pub(super) fn blitz_flare(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let facing = od.facing;
        let ball = self.blitz(od).ball;
        let frame = if self.blitz_water() { 0xc } else { 0xd };
        let k = self.blitz_part(t, od, h, 5, 5, 0.007, frame, None);
        let p = &mut t.frame.parts[k];
        p.turn[0] = std::f32::consts::FRAC_PI_4;
        p.turn[1] = facing;
        p.each_frame = Some(Callback::ElementPlace { handle: ball, element: 6 });
    }

    /// 10003020: the ball let go (0x9e0 with no parent).
    pub(super) fn blitz_release(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let ball = self.blitz(od).ball;
        if let Some(api) = h.api.as_deref_mut() {
            api.chr_attach(ball, 0, 0);
        }
    }

    /// 10003050: block 7's part freed.
    pub(super) fn blitz_free7(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        self.blitz_free(t, od, h, 7);
    }

    /// 100030e0: block 5 freed; the kick's end the target's element 0x10 (a small target: its ground less 0.5
    /// high), its start that point at the zoom's height moved (0, −25, 80) along the facing; the ball held there
    /// (its matrix: the facing); part 1 (0.04) pitched and turned toward the end; 12 flight frames, the first
    /// spark at once.
    pub(super) fn blitz_kick(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        self.blitz_free(t, od, h, 5);
        let (slot, target) = Self::blitz_target(t, h);
        let Some(api) = h.api.as_deref() else { return };
        let Some(e) = api.element_place(target, 0x10) else {
            log::error!("GAP: Blitz Ace: the target's element 0x10 is not placed yet");
            return;
        };
        // (Under water, 10007100: always the element's own height.)
        let big = self.blitz_water() || self.blitz_big_target(h, slot);
        let api = h.api.as_deref().expect("api");
        let to_y = if big { e[1] } else { api.chr_ground(target) - 0.5 };
        let to = [e[0], to_y, e[2], 1.0];
        let facing = od.facing;
        let focus_y = self.blitz(od).focus[1];
        let from = add([e[0], focus_y, e[2], 1.0], turned(facing, [0.0, -25.0, 80.0, 0.0]));
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let pitch = (f64::from(dy)).atan2(f64::from(dz * dz + dx * dx).sqrt()) as f32;
        let yaw = wrap(4.712_389 - (f64::from(dz).atan2(f64::from(dx)) as f32));
        let ball = self.blitz(od).ball;
        let m = Self::held_matrix(h, ball, [0.0, facing, 0.0], from);
        let root = h.api.as_deref().and_then(|a| a.chr_root(ball));
        self.hold(od, h, ball, true, Some(root.unwrap_or(m)));
        let b = self.blitz(od);
        b.kick_from = from;
        b.kick_to = to;
        b.ball_at = from;
        b.target_turn = [0.0, facing, 0.0];
        b.target_place = from;
        b.flight_turn = [pitch, yaw];
        b.flight_left = 12;
        b.spark_left = 1;
        let k = self.blitz_part(t, od, h, 1, 1, 0.04, 0, None);
        let p = &mut t.frame.parts[k];
        p.turn[0] = pitch;
        p.turn[1] = yaw;
        p.offset = from;
    }

    /// 10004460: the target's kind (0x618) in 1000aac0's list, else 0x858 (its height mode).
    fn blitz_big_target(&self, h: &Host, slot: u8) -> bool {
        let Some(api) = h.api.as_deref() else { return false };
        let id = api.chr_id(slot) as i32;
        let mut at = BIG_TARGETS;
        loop {
            let v = self.space.u32(at) as i32;
            if v == -1 {
                break;
            }
            if v == id {
                return true;
            }
            at += 4;
        }
        api.height_mode(slot) != 0
    }

    /// 100039a0 (the flight, each frame): sparks (10003690); the ball from the start to the end over 12 frames
    /// (part 1 follows it: 100030a0); at the end part 1 freed, the hit part (3 on a big target, else 4; 0.02,
    /// all hits landing) at the end, the screen flash, the ball's effects hidden.
    pub(super) fn blitz_flight(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let left = self.blitz(od).flight_left;
        let k = if left < 1 {
            1.0
        } else {
            self.blitz_sparks(t, od, h);
            let b = self.blitz(od);
            b.flight_left -= 1;
            b.flight_left as f32 / 12.0
        };
        let b = self.blitz(od);
        b.ball_at = lerp(b.kick_from, b.kick_to, k);
        let at = b.ball_at;
        if let Some(p) = b.blocks[1] {
            t.frame.parts[p].offset = at;
        }
        if self.blitz(od).flight_left != 0 {
            return;
        }
        self.blitz_free(t, od, h, 1);
        let (slot, _) = Self::blitz_target(t, h);
        // (Under water, 10007980: always part 3.)
        let block = if self.blitz_water() || self.blitz_big_target(h, slot) { 3 } else { 4 };
        let (to, facing) = (self.blitz(od).kick_to, od.facing);
        let k = self.blitz_part(t, od, h, block, block as u32, 0.02, 0, Some(Callback::AllHits));
        t.frame.parts[k].offset = to;
        t.frame.parts[k].turn[1] = facing;
        // The flash (10005c00 on the block at +0x1c60, a kind-0 task): white at half alpha to none over 0x14
        // frames, blend 0x48.
        od.fades.push(super::overdrives::Fade {
            from: [0xff, 0xff, 0xff, 0x80],
            to: [0xff, 0xff, 0xff, 0],
            delay: 0,
            left: 0x14,
            frames: 0x14,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        let ball = self.blitz(od).ball;
        if let Some(api) = h.api.as_deref_mut() {
            api.hide_effect(ball, true);
        }
        self.blitz(od).flight_left -= 1;
    }

    /// 10003690: every third frame a part 11 (0.02 · (1 + op_random(0.2))) at the ball, pitched and turned as the
    /// flight, rolled at random; then three sparks of the sprite pool (the shape at the group's second list
    /// +0x1c) at the ball (±4), drifting (op_random(0.3) each way, slowed by (0.02 + op_random(0.01)) of it a
    /// frame), turned at random, (1 + op_random(0.2)) · 0.05 large, for 31 frames. A full pool ends them.
    fn blitz_sparks(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let b = self.blitz(od);
        b.spark_left -= 1;
        let at = b.ball_at;
        if b.spark_left == 0 {
            let turn = b.flight_turn;
            b.spark_left = 3;
            let scale = (self.blitz_random(h, 0.2) + 1.0) * 0.02;
            let p = self.start_sdk_part(h, 0xb, scale, 0, None::<Callback>);
            t.frame.parts.push(p);
            let k = t.frame.parts.len() - 1;
            t.frame.list_part(k);
            let roll = self.blitz_random(h, std::f32::consts::PI);
            let p = &mut t.frame.parts[k];
            p.offset = at;
            p.turn = [turn[0], turn[1], roll];
        }
        let shape = self.space.u32(self.env.lists[1] + 0x1c);
        let Some(mut pool) = od.sprites.take() else { return };
        for _ in 0..3 {
            let Some(i) = pool.take() else { break };
            let mut r = [0.0f32; 11];
            for (n, x) in
                [4.0, 4.0, 4.0, 0.3, 0.3, 0.3, std::f32::consts::PI, 0.01, 0.01, 0.01, 0.2].iter().enumerate()
            {
                r[n] = self.blitz_random(h, *x);
            }
            let s = &mut pool.sprites[i];
            s.frame = -1;
            s.shape = shape;
            s.animating = true;
            s.frame_time = 0x200;
            s.position = [at[0] + r[0], at[1] + r[1], at[2] + r[2], at[3]];
            s.velocity = [r[3], r[4], r[5]];
            s.angle = r[6];
            s.acceleration = [-((r[7] + 0.02) * r[3]), -((r[8] + 0.02) * r[4]), -((r[9] + 0.02) * r[5])];
            s.damping = 1.0;
            s.life = 0x1f;
            s.delay = 0;
            s.scale = (r[10] + 1.0) * 0.05;
        }
        od.sprites = Some(pool);
    }

    /// 100024d0 (no partner): the kick from (0, −17, 100) along a turn of the facing + 3π/4 to the actor's place
    /// moved (0, −40, −10) that way, over 45 frames; the ball held by a matrix turned that way at the actor's
    /// place.
    pub(super) fn blitz_juggle(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let place = od.place;
        let turn = wrap(od.facing + 2.356_194_5);
        // (Under water, 100065e0: from 20 up, to 20 down.)
        let (up, down) = if self.blitz_water() { (20.0, -20.0) } else { (-17.0, -40.0) };
        let from = add(place, turned(turn, [0.0, up, 100.0, 0.0]));
        let to = add(place, turned(turn, [0.0, down, -10.0, 0.0]));
        let ball = self.blitz(od).ball;
        let m = Self::held_matrix(h, ball, [0.0, turn, 0.0], place);
        let root = h.api.as_deref().and_then(|a| a.chr_root(ball));
        self.hold(od, h, ball, true, Some(root.unwrap_or(m)));
        let b = self.blitz(od);
        b.kick_from = from;
        b.kick_to = to;
        b.flight_left = 45;
        b.target_turn = [0.0, turn, 0.0];
        b.target_place = place;
        b.ball_at = place;
    }

    /// 10002960 (each frame): the ball's place along the juggle, the held matrix rebuilt from the unit (its
    /// place row the zero point) and spun 0.9424779 a frame about X.
    pub(super) fn blitz_juggle_frame(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let b = self.blitz(od);
        let k = if b.flight_left < 1 {
            1.0
        } else {
            b.flight_left -= 1;
            b.flight_left as f32 / 45.0
        };
        b.ball_at = lerp(b.kick_from, b.kick_to, k);
        b.target_turn[0] = wrap(b.target_turn[0] + 0.942_477_9);
        let (ball, turn) = (b.ball, b.target_turn);
        // 0x3ac (pppFpSetStickPos: the unit matrix) clears the place row, and nothing puts it back: the held
        // matrix turns at the zero point.
        let m = Self::held_matrix(h, ball, turn, [0.0, 0.0, 0.0, 1.0]);
        self.hold(od, h, ball, true, Some(m));
    }

    /// 10002b70: the ball let go of the effect's matrix.
    pub(super) fn blitz_juggle_end(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let ball = self.blitz(od).ball;
        self.hold(od, h, ball, true, None);
    }

    /// 10003d90 (the input failed): the return starts where the held actor is, its height the actor's place less
    /// [1000939c] (100); the actor's pitch turned by [1000937c] (π); 20 frames.
    pub(super) fn blitz_miss(&mut self, od: &mut OverdriveState) {
        // (Under water, 10007ca0: [1000939c] is 80, the turn [10009378], 60 frames.)
        let water = self.blitz_water();
        let lower = self.space.f32(0x1000_939c);
        let step = self.space.f32(if water { 0x1000_9378 } else { 0x1000_937c });
        let y = od.place[1];
        let b = self.blitz(od);
        b.kick_from = b.focus;
        b.kick_from[1] = y - lower;
        b.actor_turn[0] = wrap(b.actor_turn[0] + step);
        b.return_left = if water { 60 } else { 20 };
    }

    /// 10003e40 (each frame): 20 frames the actor back from there to its place, spinning π/10 a frame about Y,
    /// held by its matrix; at the end let go, part 0 at its place (0.02) and the zoom back.
    pub(super) fn blitz_return(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if self.blitz_water() {
            self.blitz_return_water(t, od, h);
            return;
        }
        let place = od.place;
        let facing = od.facing;
        let attacker = t.frame.targets.attacker_handle;
        let b = self.blitz(od);
        if b.return_left > 0 {
            b.return_left -= 1;
            let k = b.return_left as f32 / 20.0;
            b.focus = lerp(b.kick_from, place, k);
            b.actor_turn[1] = wrap(b.actor_turn[1] + 0.314_159_27);
            let (turn, at) = (b.actor_turn, b.focus);
            let m = Self::held_matrix(h, attacker, turn, at);
            self.hold(od, h, attacker, false, Some(m));
            if self.blitz(od).return_left != 0 {
                return;
            }
            self.blitz_let_go(t, h);
            self.blitz(od).actor_held = None;
            // The landing's motion record (100faa70: the list 1000aab0 on the actor, the character engine's for an
            // event's body) and part 0 at its place less 0.5 up; the light back up.
            od.motions = super::overdrives::MotionSeq {
                list: 0x1000_aab0,
                target: -1,
                slot: t.frame.targets.attacker,
                handle: attacker,
                at: -1,
                done: false,
                wait: 1,
                count: 0,
                mode: u16::from(t.frame.targets.actor),
            };
            let k = self.blitz_part(t, od, h, 0, 0, 0.02, 0, None);
            let p = &mut t.frame.parts[k];
            p.offset = [place[0], place[1] - 0.5, place[2], 1.0];
            p.turn[1] = facing;
            self.add_light(t, 0.5, 1.0, 0x1e, 0);
        }
    }

    /// 10003cd0: part 9 (its callback frame 0x60) at the actor's place, turned by its facing; the zoom back over
    /// 60 frames.
    pub(super) fn blitz_finish(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (place, facing) = (od.place, od.facing);
        self.blitz(od).focus = place;
        if self.blitz_water() {
            // 10007c40: no part; the light back after 60 frames.
            self.add_light(t, 0.5, 1.0, 0x1e, 0x3c);
            return;
        }
        let k = self.blitz_part(t, od, h, 9, 9, 0.016, 0x60, None);
        let p = &mut t.frame.parts[k];
        p.offset = place;
        p.turn[1] = facing;
        self.add_light(t, 0.5, 1.0, 0x1e, 0x3c);
    }

    /// The actor's place given back to its record (a battle slot's: 0x364 / 0x3fc) and its body let go (0x34c 0).
    /// The parts task's end (393's 100016f0: the actor's weapon shown again (0x36c / 0x404) and 0x9dc, which clears
    /// the ET machine's flag [11a006e] bit 0, which nothing ported reads; 450's 100057a0: the actor's place back and
    /// let go), before the effect is reported done.
    pub(super) fn blitz_parts_end(&mut self, t: &Toolkit, h: &mut Host) {
        if self.blitz_water() {
            self.blitz_let_go(t, h);
            return;
        }
        let slot = t.frame.targets.attacker;
        if let Some(api) = h.api.as_deref_mut() {
            let weapon = api.weapon_handle(slot, 0);
            api.hide_effect(weapon, false);
        }
        log::trace!(
            "Blitz Ace: 0x9dc clears the ET machine's flag [11a006e] bit 0 (nothing ported reads it)"
        );
    }

    fn blitz_let_go(&mut self, t: &Toolkit, h: &mut Host) {
        let (slot, handle) = (t.frame.targets.attacker, t.frame.targets.attacker_handle);
        let Some(api) = h.api.as_deref_mut() else { return };
        if !t.frame.targets.actor && slot < 0x20 {
            let p = api.chr_position(handle);
            api.set_place(slot, [p[0], p[1], p[2], 1.0]);
        }
        api.set_org(handle, None);
    }

    /// The set-up (10001770, in 100041c0; 100010a0's at the load): the actor's place and facing, the partner
    /// (0x9cc; its model 0x618, its voice's OEF2 kind-6 entry 1000a364 + partner · 4 streamed: 0x89c), the
    /// partner stored for the battle (0x82c(0, partner)), the fog limit kept (0xc58), the light 1, the tasks.
    /// The actor's held matrix rebuilt from its turns (10006190 / 10006490 / 10007d50: the unit, sized, turned;
    /// its place row the zero point until the timeline task writes the zoom's place).
    fn blitz_actor_matrix(&mut self, t: &Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let attacker = t.frame.targets.attacker_handle;
        let turn = self.blitz(od).actor_turn;
        let m = Self::held_matrix(h, attacker, turn, [0.0, 0.0, 0.0, 1.0]);
        self.hold(od, h, attacker, false, Some(m));
    }

    /// 10006190 (under water): the kick's line from the zoom's place to 50 along the actor's new pitch
    /// (−1.4137167) and its heading; the actor's matrix rebuilt so; 30 frames.
    pub(super) fn blitz_tilt(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let b = self.blitz(od);
        b.kick_from = b.focus;
        b.actor_turn[0] = f32::from_bits(0xbfb4_f4ab);
        let m = rot_y(&rot_x(&IDENTITY, b.actor_turn[0]), b.actor_turn[1]);
        let d = apply4(&m, [0.0, -50.0, 0.0, 1.0]);
        b.kick_to = add(b.focus, d);
        self.blitz_actor_matrix(t, od, h);
        self.blitz(od).flight_left = 0x1e;
    }

    /// 100063e0 (each frame): the zoom's place from the line's start to its end over 30 frames.
    pub(super) fn blitz_tilt_frame(&mut self, od: &mut OverdriveState) {
        let b = self.blitz(od);
        let k = if b.flight_left < 1 {
            1.0
        } else {
            b.flight_left -= 1;
            b.flight_left as f32 / 30.0
        };
        b.focus = lerp(b.kick_from, b.kick_to, k);
    }

    /// 10006490: the actor upright again (pitch 0, its matrix rebuilt), the zoom back at its place.
    pub(super) fn blitz_upright(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        self.blitz(od).actor_turn[0] = 0.0;
        self.blitz_actor_matrix(t, od, h);
        let place = od.place;
        self.blitz(od).focus = place;
    }

    /// 10007d50 (under water, each frame): 60 frames the zoom back from the miss's place to the actor's along
    /// 1000a174's curve (eight keys over them), the actor's pitch along 1000ab88's (twelve), its matrix rebuilt; at
    /// the end the light back up.
    fn blitz_return_water(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if self.blitz(od).return_left <= 0 {
            return;
        }
        let keys8: Vec<f32> = (0..8).map(|k| self.space.f32(0x1000_a174 + 4 * k)).collect();
        let keys12: Vec<f32> = (0..12).map(|k| self.space.f32(0x1000_ab88 + 4 * k)).collect();
        let place = od.place;
        let b = self.blitz(od);
        b.return_left -= 1;
        let left = b.return_left as f32;
        let k = table_curve(&keys8, left / 60.0 * 8.0);
        let u = 1.0 - k;
        b.focus = [
            b.kick_from[0] * k + place[0] * u,
            b.kick_from[1] * k + place[1] * u,
            b.kick_from[2] * k + place[2] * u,
            1.0,
        ];
        b.actor_turn[0] = wrap(table_angle(&keys12, left / 60.0 * 12.0));
        let done = b.return_left == 0;
        self.blitz_actor_matrix(t, od, h);
        if done {
            self.add_light(t, 0.5, 1.0, 0x1e, 0);
        }
    }

    pub(super) fn blitz_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, api: &mut dyn EffectApi) {
        t.kept.fog_limit = api.fog_limit();
        // (Under water, 10005860: no partner.)
        let partner = if self.blitz_water() { -1 } else { api.blitz_partner() };
        let mut b = Blitz::default();
        if partner >= 0 {
            b.partner = partner;
            b.partner_model = api.chr_id(partner as u8) as i32;
            b.partner_entry = self.space.u32(PARTNER_ENTRIES + partner as u32 * 4);
            let record = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, b.partner_entry);
            api.sound_stream(super::sdk::EffectSound::of(&self.space, record), 0);
        }
        api.set_camera_buf(0, partner.max(-1));
        od.blitz = Some(Box::new(b));
        od.sprites = Some(super::timeline::SpritePool::with_size(0x100));
        t.frame.tasks.add(1, Job::Timeline);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::OverdriveParts);
    }

    /// The timeline task's tail (10001600) while the effect runs: the held matrices' place rows the zoom's place
    /// (the actor's) and the ball's.
    pub(super) fn blitz_frame(&mut self, od: &mut OverdriveState, h: &mut Host, attacker: u32) {
        let Some(b) = od.blitz.as_deref_mut() else { return };
        let (focus, at, ball) = (b.focus, b.ball_at, b.ball);
        if let Some(m) = b.actor_held.as_mut() {
            m[12..16].copy_from_slice(&focus);
        }
        if let Some(m) = b.ball_held.as_mut() {
            m[12..16].copy_from_slice(&at);
        }
        let (actor_m, ball_m) = (b.actor_held, b.ball_held);
        if let Some(m) = actor_m {
            Self::hold_by(h, attacker, Some(m));
        }
        if let Some(m) = ball_m {
            Self::hold_by(h, ball, Some(m));
        }
    }

    /// The end (100018b0): the pause off; the ball and the partner's model given back (0x600); the actor's place
    /// back and let go; the sprites given back (10006750).
    pub(super) fn blitz_end(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let (ball, partner_body) = od.blitz.as_deref().map_or((0, 0), |b| (b.ball, b.partner_body));
        if let Some(api) = h.api.as_deref_mut() {
            api.set_effect_pause(false);
            if ball != 0 {
                api.free_effect_body(ball);
            }
            if partner_body != 0 {
                api.free_effect_body(partner_body);
            }
        }
        // (Under water, 10005930: the parts task lets the actor go: blitz_parts_end.)
        if !self.blitz_water() {
            self.blitz_let_go(t, h);
        }
        if let Some(pool) = od.sprites.as_ref() {
            self.release_sprite_pool(pool);
        }
        od.blitz = None;
    }

    /// One of the file's functions by its step.
    pub(super) fn blitz_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        s: BlitzStep,
    ) {
        use BlitzStep::*;
        match s {
            Load => self.blitz_load(od),
            Tilt => self.blitz_tilt(t, od, h),
            TiltFrame => self.blitz_tilt_frame(od),
            Upright => self.blitz_upright(t, od, h),
            Raise => self.blitz_raise(t, od, h),
            Aim => self.blitz_aim(t, od, h),
            Burst => self.blitz_burst(t, od, h),
            Glow => self.blitz_glow(t, od, h),
            Take => self.blitz_take(t, od, h),
            Drop => self.blitz_drop(od),
            Turn => self.blitz_turn(od, h),
            Voice => self.blitz_voice(od, h),
            Catch => self.blitz_catch(t, od, h),
            Flare => self.blitz_flare(t, od, h),
            Release => self.blitz_release(od, h),
            FreeCamera => self.blitz_free7(t, od, h),
            Kick => self.blitz_kick(t, od, h),
            Flight => self.blitz_flight(t, od, h),
            Finish => self.blitz_finish(t, od, h),
            Juggle => self.blitz_juggle(od, h),
            JuggleFrame => self.blitz_juggle_frame(od, h),
            JuggleEnd => self.blitz_juggle_end(od, h),
            Miss => self.blitz_miss(od),
            Return => self.blitz_return(t, od, h),
            NoPartner | InputFailed => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::overdrives::{self, Overdrive};
    use super::*;

    /// Every function magic_0393's timeline names (its call, callback, per-frame and test opcodes, on both
    /// branches) has its handler, and the file loads with all its programs.
    #[test]
    fn blitz_ace_names_only_ported_functions() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let file = vfs.read("FFX/magic_0393.dll").unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(393, &dll).expect("effect 0393 loads");
        assert!(e.missing.is_empty(), "programs missing: {:?}", e.missing);
        let mut starts = vec![0x1000_a140u32];
        let mut seen = Vec::new();
        let mut named = Vec::new();
        while let Some(mut pc) = starts.pop() {
            if seen.contains(&pc) {
                continue;
            }
            seen.push(pc);
            loop {
                let op = e.space.u16(pc);
                let word = |k: u32| e.space.u32(pc + 4 * k);
                pc += match op {
                    0 | 11 => 4,
                    1 => {
                        starts.push(word(1));
                        break;
                    }
                    12 => break,
                    7..=9 => {
                        if word(1) != 0 {
                            named.push(word(1));
                        }
                        8
                    }
                    19 | 51 => 8,
                    13 | 14 | 35 | 50 => 0xc,
                    49 => {
                        named.push(word(1));
                        starts.push(word(2));
                        0xc
                    }
                    _ => panic!("opcode {op} at {pc:#x} has no size here"),
                };
            }
        }
        assert!(seen.len() >= 4, "both branches and the rejoin walked: {seen:x?}");
        for f in &named {
            assert!(Overdrive::BlitzAce.handler(*f).is_some(), "function {f:#x} has no handler");
        }
        assert_eq!(overdrives::layout(393).map(|l| l.0.kind), Some(Overdrive::BlitzAce));
    }

    /// 0450 (under water): every function its scripts name has its handler.
    #[test]
    fn blitz_ace_under_water_names_only_ported_functions() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let file = vfs.read("FFX/magic_0450.dll").unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(450, &dll).expect("effect 0450 loads");
        assert!(e.missing.is_empty(), "programs missing: {:?}", e.missing);
        // The main script and the juggle the table at 1000a174 names.
        let mut starts = vec![0x1000_a2a0u32, 0x1000_abe0];
        let mut seen = Vec::new();
        let mut named = Vec::new();
        while let Some(mut pc) = starts.pop() {
            if seen.contains(&pc) {
                continue;
            }
            seen.push(pc);
            loop {
                let op = e.space.u16(pc);
                let word = |k: u32| e.space.u32(pc + 4 * k);
                pc += match op {
                    0 | 11 => 4,
                    1 => {
                        starts.push(word(1));
                        break;
                    }
                    12 => break,
                    7..=9 => {
                        if word(1) != 0 {
                            named.push(word(1));
                        }
                        8
                    }
                    19 | 51 => 8,
                    13 | 14 | 35 | 50 => 0xc,
                    49 => {
                        named.push(word(1));
                        starts.push(word(2));
                        0xc
                    }
                    _ => panic!("opcode {op} at {pc:#x} has no size here"),
                };
            }
        }
        assert!(seen.len() >= 3, "the branches walked: {seen:x?}");
        for f in &named {
            assert!(Overdrive::BlitzAce.handler(*f).is_some(), "function {f:#x} has no handler");
        }
        assert_eq!(overdrives::layout(393).map(|l| l.0.kind), Some(Overdrive::BlitzAce));
    }

    #[test]
    fn the_return_curves_follow_the_files_formula() {
        let keys = [0.0, -0.05, -0.1, -0.2, -0.15, 0.0, 0.5, 1.0];
        // The first key is untouched; past it a span's start is pulled toward its neighbours' middle even on a
        // whole key: −0.2 + ((−0.1 − 0.15) / 2 + 0.2) / (1.51 / 0.5).
        assert_eq!(table_curve(&keys, 0.0), 0.0);
        assert!((table_curve(&keys, 3.0) - (-0.2 + 0.075 / 3.02)).abs() < 1e-6);
        // Half-way past the middle the end is pulled instead, then mixed by the fraction.
        let b = -0.15 + ((0.0 + -0.2) * 0.5 - -0.15) / (1.51 / (0.75 - 0.499_999));
        assert!((table_curve(&keys, 3.75) - ((b - -0.2) / (1.0 / 0.75) + -0.2)).abs() < 1e-6);
        // The angles: the first key comes back as itself.
        let angles = [0.0, 0.0, -0.314_159_27, -0.942_477_8];
        assert!(table_angle(&angles, 0.0).abs() < 1e-6);
    }

    #[test]
    fn the_kick_turn_wraps_into_half_turns() {
        assert!((wrap(4.0) - (4.0 - 6.283_185_5)).abs() < 1e-6);
        assert!((wrap(-4.0) - (-4.0 + 6.283_185_5)).abs() < 1e-6);
        assert_eq!(wrap(1.0), 1.0);
        let m = lerp([0.0, 0.0, 0.0, 1.0], [10.0, 20.0, 30.0, 1.0], 0.25);
        assert_eq!(m, [7.5, 15.0, 22.5, 1.0]);
    }
}
