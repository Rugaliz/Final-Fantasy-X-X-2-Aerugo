//! Effects a battle's return starts (native 014a, kind 3 / 4) and two battle effects on the same
//! toolkit frame: 0267, 0249, 0303, 0245, 0266.
//!
//! The overlay's start, stop, run and draw are the toolkit's. What each file adds is its set-up and
//! the task that says it is done.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{MotionSeq, Overdrive, OverdriveState, turned};
use super::sdk::{Task, TaskEnd};
use super::timeline::Script;

/// The shrink step 0267 writes (0xbc360b61).
const SINK_STEP: f32 = f32::from_bits(0xbc36_0b61);

const SHELLS: &str = "the shell scales on the actor's bones are not drawn";
const MOTES: &str = "the motes at element 0x45 are not drawn";

/// 100044e0 clears this many sprite records (stride 0x50) before 100045c0 steps them.
pub const LIFT_SPRITES: usize = 0x200;

/// 0266 writes this pointer at the walker object +0x24 (0x100761fc). The words there are kind 2, then kind 5.
pub const WALKER_LIST: u32 = 0x1000_7088;
/// The scale 10003a20 copies onto the spin part (0x10006264).
const SPIN_SCALE: f32 = f32::from_bits(0x3e4c_cccd);
/// The spin part waits this many frames before 10003b10 draws it (+0x114).
const SPIN_DELAY: i32 = 0x76;
/// 10004020 runs when the drawn frames reach this (+0x11c).
const SPIN_HIT: i32 = 0x25;

/// State beside the toolkit's for these five files.
#[derive(Debug, Clone, PartialEq)]
pub struct AfterBattle {
    /// 0267: frames before the body shrinks (0x70), then the scale and its step, the turn and the place.
    pub delay: i32,
    pub scale: f32,
    pub scale_step: f32,
    pub turn: [f32; 3],
    pub place: [f32; 4],
    pub released: bool,
    /// 0303's second timeline (1000877c). The first is the overdrive script.
    pub script_b: Option<Script>,
    /// 0245: a target's slot and the frames until its hits.
    pub hits: Vec<(u8, i32)>,
    /// 0266: the first countdown (0x9b), then the second (0x46). Phase 2 is open.
    pub spin_a: i32,
    pub spin_b: i32,
    pub spin_phase: u8,
    pub ended: bool,
    /// 0267's bubble (10002ce0): frames up to 0x80, and the two turns, while the body's scale is above 0.
    pub bubble_n: i32,
    pub bubble_a: f32,
    pub bubble_b: f32,
    /// 0249: frames until part 2's callback (delay 0xd0) turns the shells on, then frames until the growth
    /// flag (0x50). Empty shells mean this effect has none.
    pub shell_wait: i32,
    pub shell_grow: i32,
    pub shells: Vec<Shell>,
    /// 0303: the sprite pool's count (100044e0 clears 0x200 records of 0x50). 0 if this effect has none.
    pub sprite_pool: i32,
    /// 100045c0's records. A flag of 0 is not drawn.
    pub sprites: Vec<LiftSprite>,
    /// 0266's walker (the object at 0x100761d8). Its command list is [`WALKER_LIST`].
    pub walker: Walker,
}

impl AfterBattle {
    fn sink(turn_y: f32, place: [f32; 4]) -> Self {
        Self {
            delay: 0x70,
            scale: 1.0,
            scale_step: SINK_STEP,
            turn: [0.0, turn_y, 0.0],
            place,
            released: false,
            script_b: None,
            hits: Vec::new(),
            spin_a: 0,
            spin_b: 0,
            spin_phase: 0,
            ended: false,
            bubble_n: 0,
            bubble_a: 0.0,
            bubble_b: 0.0,
            shell_wait: 0,
            shell_grow: 0,
            shells: Vec::new(),
            sprite_pool: 0,
            sprites: Vec::new(),
            walker: Walker { delay: 0, index: 0, live: 0, flags: 0 },
        }
    }

    /// 10002ce0 while the scale is above 0: the frame count stops at 0x80, and the two turns step and wrap.
    fn step_bubble(&mut self) {
        if self.scale <= 0.0 {
            return;
        }
        self.bubble_n = (self.bubble_n + 1).min(0x80);
        self.bubble_a = wrap_pi(self.bubble_a + BUBBLE_TURN_A);
        self.bubble_b = wrap_pi(self.bubble_b + BUBBLE_TURN_B);
    }
}

/// 10002ce0's turn wrap (±π, then ±2π).
fn wrap_pi(a: f32) -> f32 {
    if a > 3.141_592_7 {
        a - 6.283_185_5
    } else if a < -3.141_592_7 {
        a + 6.283_185_5
    } else {
        a
    }
}

/// 100015b0's screen remap of a perspective-divided point: `(x − 1792) · 1/512`, `(y − 1840) · 1/512`.
pub fn bubble_screen(x: f32, y: f32) -> [f32; 2] {
    [(x - 1792.0) * 0.001953125, (y - 1840.0) * 0.001953125]
}

/// One axis of a bubble vertex's weight (100015b0): `(1−t)²·½ + (1−t)·t·2 + t²`.
pub fn bubble_weight(t: f32) -> f32 {
    let u = 1.0 - t;
    u * u * 0.5 + u * t * 2.0 + t * t
}

/// A vertex 100015b0 writes into model 0x10b.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BubbleVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub colour: [f32; 4],
}

/// 100015b0's piece fill. `divided` is the transform after the perspective divide (w stored as 1/w). `second`
/// is that transform undivided. `normals` are the shape normals through the turn, x and y absolute. A triangle
/// is three position indices then three normal indices. The alpha is `count · 1/128`.
pub fn bubble_vertices(
    divided: &[[f32; 4]],
    second: &[[f32; 4]],
    normals: &[[f32; 4]],
    tris: &[[u16; 6]],
    count: i32,
) -> Vec<BubbleVertex> {
    let mut min_s = [100_000.0f32, 100_000.0];
    let mut max_s = [-100_000.0f32, -100_000.0];
    for p in second {
        min_s[0] = min_s[0].min(p[0]);
        max_s[0] = max_s[0].max(p[0]);
        min_s[1] = min_s[1].min(p[1]);
        max_s[1] = max_s[1].max(p[1]);
    }
    let span = [max_s[0] - min_s[0], max_s[1] - min_s[1]];
    let mut min_u = [1.0f32, 1.0];
    let mut max_u = [-1.0f32, -1.0];
    for p in divided {
        let s = bubble_screen(p[0], p[1]);
        min_u[0] = min_u[0].min(s[0]);
        max_u[0] = max_u[0].max(s[0]);
        min_u[1] = min_u[1].min(s[1]);
        max_u[1] = max_u[1].max(s[1]);
    }
    let alpha = count as f32 * 0.0078125;
    let mut out = Vec::new();
    for tri in tris {
        for k in 0..3 {
            let pos = divided.get(tri[k] as usize).copied().unwrap_or([0.0; 4]);
            let sec = second.get(tri[k] as usize).copied().unwrap_or([0.0; 4]);
            let n = normals.get(tri[3 + k] as usize).copied().unwrap_or([0.0; 4]);
            let wx = (bubble_weight(n[0]) * sec[0] - min_s[0]) / span[0];
            let wy = (bubble_weight(n[1]) * sec[1] - min_s[1]) / span[1];
            out.push(BubbleVertex {
                position: [pos[0] * 16.0, pos[1] * 16.0, pos[2]],
                uv: [
                    ((1.0 - wx) * min_u[0] + wx * max_u[0]) * pos[3],
                    ((1.0 - wy) * min_u[1] + wy * max_u[1]) * pos[3],
                ],
                colour: [1.0, 1.0, 1.0, alpha],
            });
        }
    }
    out
}

/// 10003b10: the point through the unscaled matrix, the three rows scaled, the translation the extra plus
/// that point.
pub fn spin_scaled(m: [f32; 16], scale: [f32; 3], point: [f32; 4], extra: [f32; 3]) -> [f32; 16] {
    use crate::chr::elements::apply4;
    let p = apply4(&m, point);
    let mut o = m;
    for (row, s) in [(0usize, scale[0]), (4, scale[1]), (8, scale[2])] {
        for c in 0..3 {
            o[row + c] *= s;
        }
    }
    o[12] = extra[0] + p[0];
    o[13] = extra[1] + p[1];
    o[14] = extra[2] + p[2];
    o
}

/// 0x518 (62fd70): `out = c · (1 − t) + b · t`, and w copied from `b`.
pub fn inter_xyz(b: [f32; 4], c: [f32; 4], t: f32) -> [f32; 4] {
    let u = 1.0 - t;
    [c[0] * u + b[0] * t, c[1] * u + b[1] * t, c[2] * u + b[2] * t, b[3]]
}
const BUBBLE_TURN_A: f32 = 0.062_831_86;
const BUBBLE_TURN_B: f32 = 0.078_539_82;

/// One of 0249's six shell bones (10001ee0 / 10001f30). `left` starts at 1, `mode` at 0, `scale` at 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shell {
    pub scale: f32,
    pub amp: f32,
    pub left: i32,
    pub span: i32,
    pub mode: u8,
}

impl Shell {
    fn new() -> Self {
        Self { scale: 0.0, amp: 0.0, left: 1, span: 0, mode: 0 }
    }

    /// One frame of the countdown. Growth adds 0.75 up to 100. A countdown that reaches 0 returns true
    /// before the random reset (0x650 of 20, plus 20, and `rand` % 0x15 + 0x14).
    fn step(&mut self) -> bool {
        if self.mode == 0 {
            if self.left > 0 {
                self.left -= 1;
            }
            if self.left == 0 {
                return true;
            }
            if self.span != 0 {
                self.scale = shell_pulse(self.left, self.span, self.amp);
            }
            return false;
        }
        self.scale = (self.scale + 0.75).min(100.0);
        false
    }

    /// The reset 10001f30 does on the frame the countdown hits 0, then the pulse (0 at both ends).
    fn arm(&mut self, amp: f32, span: i32, growth: bool) {
        self.amp = amp;
        self.span = span;
        self.left = span;
        if growth {
            self.mode = 1;
        }
        self.scale = shell_pulse(self.left, self.span, self.amp);
    }
}

/// One shell bone's scale while its countdown runs (10001f30): (1 − t) · t · 2 · amplitude, t = left / span.
/// The bone setter it is written with is not in the effect calls, so the value is not drawn.
pub fn shell_pulse(left: i32, span: i32, amplitude: f32) -> f32 {
    if span == 0 {
        return 0.0;
    }
    let t = left as f32 / span as f32;
    (1.0 - t) * t * 2.0 * amplitude
}

/// 0266's sequence walker (10002ea0). A command is three words at the list stored at the object +0x24.
/// Kind 3 sets the delay and returns. Kind 5 sets bit 0x8000 and stays. Bit 0x4000 is set when 0x8000 is
/// set and nothing is live. The function's return is the 0x8000 bit (1 once kind 5 has run). Kind 0 plays
/// the sound (0x370); kind 2 queues a live node and plays it (0x624).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Walker {
    pub delay: i32,
    pub index: usize,
    pub live: i32,
    pub flags: u16,
}

impl Walker {
    pub fn step(&mut self, cmds: &[[u32; 3]]) -> bool {
        if self.delay > 0 {
            self.delay -= 1;
        }
        let mut shape = false;
        if self.delay == 0 {
            while self.index < cmds.len() {
                let c = cmds[self.index];
                match c[0] {
                    3 => {
                        self.index += 1;
                        self.delay = c[1] as i32;
                        break;
                    }
                    5 => {
                        self.flags |= 0x8000;
                        break;
                    }
                    2 => {
                        self.index += 1;
                        self.live += 1;
                    }
                    _ => {
                        self.index += 1;
                        shape = true;
                    }
                }
            }
        }
        if self.flags & 0x8000 != 0 && self.live == 0 {
            self.flags |= 0x4000;
        }
        shape
    }

    pub fn done(&self) -> bool {
        self.flags & 0x4000 != 0
    }
}

/// One sprite record of 0303 (0x50 bytes). `live` is the flag at +0x48. 100044e0 clears it. 100045c0 draws
/// the record only while the flag is set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiftSprite {
    pub live: u32,
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub angle: f32,
    pub scale: f32,
    /// Added to the work matrix's Y when `work` is set (+0x1c, bit 0 of +0x38).
    pub extra: f32,
    pub shape: u32,
    pub frame: i16,
    pub timer: i16,
    /// Nonzero: the frame timer runs (+0x4, the word 100045c0 tests before stepping the frame).
    pub anim: u32,
    pub life: i32,
    pub blend_len: i32,
    pub blend_at: i32,
    pub colour0: [u8; 4],
    pub colour1: [u8; 4],
    pub work: bool,
}

impl Default for LiftSprite {
    fn default() -> Self {
        Self {
            live: 0,
            pos: [0.0; 3],
            vel: [0.0; 3],
            angle: 0.0,
            scale: 1.0,
            extra: 0.0,
            shape: 0,
            frame: 0,
            timer: 0,
            anim: 0,
            life: 0,
            blend_len: 0,
            blend_at: 0,
            colour0: [0x80; 4],
            colour1: [0x80; 4],
            work: false,
        }
    }
}

/// 100045c0 for one record. A clear flag draws nothing. A set flag moves by its velocity, blends its colour,
/// and draws (10001ab0), except a negative life whose animation flag is not 1: that frame only sets the life
/// to 1. A positive life then counts down and clears the flag at 0.
pub fn step_lift_sprite(s: &mut LiftSprite, screen: &[f32; 16]) -> Option<crate::ppp::SpriteDraw> {
    if s.live == 0 {
        return None;
    }
    for i in 0..3 {
        s.pos[i] += s.vel[i];
    }
    let colour = if s.blend_len <= 0 {
        s.colour1
    } else {
        let t = s.blend_at.abs();
        let len = s.blend_len;
        let mix = |a: u8, b: u8| ((i32::from(a) * (len - t) + i32::from(b) * t) / len) as u8;
        let c = [
            mix(s.colour0[0], s.colour1[0]),
            mix(s.colour0[1], s.colour1[1]),
            mix(s.colour0[2], s.colour1[2]),
            mix(s.colour0[3], s.colour1[3]),
        ];
        s.blend_at += 1;
        if s.blend_at > s.blend_len {
            s.blend_len = 0;
        }
        c
    };
    if s.anim != 0 {
        s.timer = s.timer.wrapping_add(-0x200);
        if s.timer <= 0 {
            s.frame = s.frame.saturating_add(1);
            s.anim = 0;
        }
    }
    let draw = if s.life < 0 && s.anim != 1 {
        s.life = 1;
        false
    } else {
        true
    };
    let out = draw.then(|| lift_sprite_draw(s, screen, colour));
    if s.life > 0 {
        s.life -= 1;
        if s.life == 0 {
            s.live = 0;
        }
    }
    out
}

fn lift_sprite_draw(s: &LiftSprite, screen: &[f32; 16], colour: [u8; 4]) -> crate::ppp::SpriteDraw {
    use crate::chr::elements::{IDENTITY, apply4, rot_z};
    let mut matrix = IDENTITY;
    matrix[0] = s.scale;
    matrix[5] = s.scale;
    matrix[10] = s.scale;
    matrix = rot_z(&matrix, s.angle);
    let p = apply4(screen, [s.pos[0], s.pos[1], s.pos[2], 1.0]);
    matrix[12] = p[0];
    matrix[13] = p[1];
    matrix[14] = p[2];
    let work_matrix = s.work.then(|| {
        let mut w = matrix;
        w[13] += s.extra;
        w
    });
    crate::ppp::SpriteDraw {
        index: 0,
        shape: s.shape,
        frame: s.frame.max(0) as u16,
        param_flags: 0,
        colour,
        matrix,
        work_matrix,
        create: 1,
    }
}

/// Frames until a target's hits (0245's 10001340): 0x22 − (int)(distance on x, z · −0.2).
pub fn hit_delay(dx: f32, dz: f32) -> i32 {
    let d = (dx * dx + dz * dz).sqrt();
    0x22 - (d * -0.2) as i32
}

fn region_has(space: &super::Space, at: u32, n: u32) -> bool {
    space
        .regions
        .iter()
        .any(|r| at.checked_sub(r.base).is_some_and(|o| o as usize + n as usize <= r.bytes.len()))
}

/// The commands at [`WALKER_LIST`], or the two words the DLL stores there when that address is not mapped.
fn walker_commands(space: &super::Space) -> Vec<[u32; 3]> {
    if !region_has(space, WALKER_LIST, 12) {
        return vec![[2, 0, 0x0100_0000], [5, 0, 0]];
    }
    let mut out = Vec::new();
    for i in 0..64 {
        let at = WALKER_LIST + i * 12;
        if !region_has(space, at, 12) {
            break;
        }
        let c = [space.u32(at), space.u32(at + 4), space.u32(at + 8)];
        let kind = c[0];
        out.push(c);
        if kind == 5 || kind > 5 {
            break;
        }
    }
    if out.is_empty() { vec![[2, 0, 0x0100_0000], [5, 0, 0]] } else { out }
}

impl Effect {
    /// Kind 2 of 10002ea0: OEF2 kind 6, then 0x624 (the sound at the walker's place, volume the high short).
    fn walker_sound(&mut self, h: &mut Host, handle: u32) {
        const DIR: u32 = 0x1000_8170;
        if !region_has(&self.space, DIR, 0x1c) {
            return;
        }
        let rec = crate::ppp::relocate::oef2_get(&self.space, DIR, 6, 0);
        if rec == 0 {
            return;
        }
        let sound = super::sdk::EffectSound::of(&self.space, rec);
        let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
        if let Some(api) = h.api.as_deref_mut() {
            api.sound_play(sound, [at[0], at[1], at[2], 1.0], 0x100);
        }
    }

    /// 10002ce0 → 100015b0, twice (the frame count, then half). Model 0x10b, a copy of the frame.
    fn write_bubble(&mut self, h: &Host, scale: f32, place: [f32; 4], turn_a: f32, turn_b: f32, count: i32) {
        use crate::chr::elements::{IDENTITY, apply4, mul, rot_x, rot_y};
        const DIR: u32 = 0x1000_7ea0;
        if !region_has(&self.space, DIR, 0x14) {
            gap(self.magic, "model 0x10b's shape (OEF2 kind 4 at 10007ea0) is not in the effect image");
            return;
        }
        let shape = crate::ppp::relocate::oef2_get(&self.space, DIR, 4, 0);
        if shape == 0 || !region_has(&self.space, shape, 0x16) {
            gap(self.magic, "model 0x10b's shape (OEF2 kind 4 at 10007ea0) is not in the effect image");
            return;
        }
        let m = &self.space;
        let nvert = m.u16(shape + 0x12) as i16;
        let nnorm = m.u16(shape + 0x14) as i16;
        let voff = m.u32(shape + 8);
        let noff = m.u32(shape + 0xc);
        let mut scale_m = IDENTITY;
        scale_m[0] = scale;
        scale_m[5] = scale;
        scale_m[10] = scale;
        scale_m[12] = place[0];
        scale_m[13] = place[1] + scale * 470.58823;
        scale_m[14] = place[2];
        // 0x39c(local_60, screen, scale) then copied to the transform (0x398 is a copy).
        let placed = mul(&h.screen, &scale_m);
        // param_3: the screen turned by the two bubble angles (0x520, then 0x524). The stick (0x3ac) is the
        // screen's camera when the host has no separate stick matrix.
        let turn = rot_y(&rot_x(&h.screen, turn_a), turn_b);
        let mut divided = Vec::new();
        let mut second = Vec::new();
        for i in 0..nvert.max(0) {
            let p = shape.wrapping_add(voff).wrapping_add(i as u32 * 6);
            let v = [m.u16(p) as i16 as f32, m.u16(p + 2) as i16 as f32, m.u16(p + 4) as i16 as f32, 1.0];
            let raw = apply4(&placed, v);
            let inv = if raw[3] == 0.0 { 0.0 } else { 1.0 / raw[3] };
            divided.push([raw[0] * inv, raw[1] * inv, raw[2] * inv, inv]);
            second.push(raw);
        }
        let mut normals = Vec::new();
        for i in 0..nnorm.max(0) {
            let p = shape.wrapping_add(noff).wrapping_add(i as u32 * 6);
            let v = [
                m.u16(p) as i16 as f32 * 0.00024414062,
                m.u16(p + 2) as i16 as f32 * 0.00024414062,
                m.u16(p + 4) as i16 as f32 * 0.00024414062,
                1.0,
            ];
            let n = apply4(&turn, v);
            normals.push([n[0].abs(), n[1].abs(), n[2], n[3]]);
        }
        let mut tris = Vec::new();
        let mut left = m.u16(shape + 0x10) as i16;
        let mut piece = shape.wrapping_add(m.u32(shape + 4));
        while left > 0 && region_has(m, piece, 0x10) {
            let kind = m.u8(piece + 1);
            let n = m.u16(piece + 2) as i16;
            let mut tri = piece.wrapping_add(0x10);
            if kind == 1 {
                for _ in 0..n.max(0) {
                    if !region_has(m, tri, 0x1c) {
                        break;
                    }
                    let u = |o: u32| m.u16(tri + o);
                    tris.push([u(0xc), u(0xe), u(0x10), u(0x14), u(0x16), u(0x18)]);
                    tri = tri.wrapping_add(0x1c);
                }
            }
            left -= n;
            piece = tri;
        }
        for alpha_count in [count, count / 2] {
            let verts = bubble_vertices(&divided, &second, &normals, &tris, alpha_count);
            if verts.is_empty() {
                continue;
            }
            let mut indices = Vec::with_capacity(verts.len());
            for i in 0..verts.len() as u16 {
                indices.push(i);
            }
            self.render.push(crate::ppp::RenderCall::Written(Box::new(crate::ppp::WrittenDraw {
                object: 0x10b,
                positions: verts.iter().map(|v| v.position).collect(),
                uvs: verts.iter().map(|v| v.uv).collect(),
                colours: verts.iter().map(|v| v.colour).collect(),
                indices,
                frame: true,
            })));
        }
    }
}

fn gap(magic: u32, msg: &'static str) {
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<(u32, &'static str)>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if seen.contains(&(magic, msg)) {
        return;
    }
    seen.push((magic, msg));
    log::error!("GAP: effect {magic}: {msg}");
}

fn gap_addr(magic: u32, addr: u32) {
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if seen.contains(&(magic, addr)) {
        return;
    }
    seen.push((magic, addr));
    log::error!("GAP: effect {magic}: driver function {addr:#x} is not ported");
}

fn motion(t: &Toolkit, list: u32, mode: u16) -> MotionSeq {
    MotionSeq {
        list,
        target: -1,
        slot: t.frame.targets.attacker,
        handle: t.frame.targets.attacker_handle,
        at: -1,
        done: false,
        wait: 1,
        count: 0,
        mode,
        ..MotionSeq::default()
    }
}

impl Effect {
    pub(super) fn after_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let handle = t.frame.targets.attacker_handle;
        let at = h.api.as_deref().map_or([0.0; 3], |a| a.chr_position(handle));
        let facing = h.api.as_deref().map_or(0.0, |a| a.chr_facing(handle));
        let turn_y = turned(facing);
        match od.layout.kind {
            Overdrive::LikiSink => self.liki_set_up(t, od, h, handle, at, turn_y),
            Overdrive::KilikaAfter => self.kilika_set_up(t, od, h, at, turn_y),
            Overdrive::SalvageLift => self.lift_set_up(t, od, h, handle, at),
            Overdrive::DistanceHits => self.hits_set_up(t, od, h, at, turn_y),
            Overdrive::SpinGate => self.spin_set_up(t, od, h),
            _ => {}
        }
    }

    /// 0267's set-up (10002500): part record 0 (scale 10006378) and record 1 (1000637c, after 0xf0 frames)
    /// at the actor, 35 higher, turned to its facing; the body held; the motion list 10007024; the body
    /// task (kind 1) and the end task (kind 2).
    fn liki_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        handle: u32,
        at: [f32; 3],
        turn_y: f32,
    ) {
        let place = [at[0], at[1] + 35.0, at[2], 1.0];
        self.part_at(t, h, 0, self.file_f32(0x1000_6378), 0, place, turn_y);
        self.part_at(t, h, 1, self.file_f32(0x1000_637c), 0xf0, place, turn_y);
        od.motions = motion(t, 0x1000_7024, 1);
        if let Some(api) = h.api.as_deref_mut() {
            match api.chr_root(handle) {
                Some(m) => api.set_org(handle, Some(m)),
                None => gap(self.magic, "the body is held before it has a root matrix"),
            }
        }
        od.after = Some(Box::new(AfterBattle::sink(turn_y, [at[0], at[1], at[2], 1.0])));
        t.frame.tasks.add(1, Job::AfterStep);
        t.frame.tasks.add(2, Job::MotionEnd);
    }

    /// 0249's set-up (100013e0): six parts at the actor, turned to its facing, and the motion list 10007088.
    fn kilika_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        at: [f32; 3],
        turn_y: f32,
    ) {
        let place = |dy: f32| [at[0], at[1] + dy, at[2], 1.0];
        // xmm3 was not reloaded before the fourth part, so it keeps the third's scale.
        let parts = [
            (3u32, 0x1000_6300, 10, -30.0),
            (3, 0x1000_6300, 0x23, -30.0),
            (1, 0x1000_6310, 0x62, -30.0),
            (4, 0x1000_6310, 0x76, -10.0),
            (5, 0x1000_630c, 0xa8, -20.0),
            (2, 0x1000_6304, 0xd0, -12.0),
        ];
        for (record, scale, delay, dy) in parts {
            self.part_at(t, h, record, self.file_f32(scale), delay, place(dy), turn_y);
        }
        od.motions = motion(t, 0x1000_7088, 1);
        // 10001f30 walks the actor's shell bones and sets each scale (0xd64). The pulse is 0 at both
        // ends of a countdown. 10001b20 spawns motes on element 0x45. Neither draw is in the effect
        // calls. They are not the end's gate.
        debug_assert_eq!(shell_pulse(0, 4, 1.0), 0.0);
        let mut after = AfterBattle::sink(turn_y, [at[0], at[1], at[2], 1.0]);
        // Part record 2's callback (delay 0xd0) turns the shells on; 0x50 frames later the growth flag.
        after.shell_wait = 0xd0;
        after.shell_grow = 0x50;
        after.shells = vec![Shell::new(); 6];
        od.after = Some(Box::new(after));
        gap(self.magic, SHELLS);
        gap(self.magic, MOTES);
        gap(
            self.magic,
            "part blocks adjusted after the start (+500, −20, −5, −7) keep the place and the turn only. APPROXIMATE",
        );
        t.frame.tasks.add(1, Job::AfterStep);
        t.frame.tasks.add(2, Job::MotionEnd);
    }

    /// 0303's set-up (100017a0): part record 0 (scale 1000730c) at the actor's x, z and option point 6's y;
    /// the motion list 100080c0; timelines 10008730 and 1000877c. The end task is kind 2.
    fn lift_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        handle: u32,
        at: [f32; 3],
    ) {
        let point = h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, 6));
        let place = [at[0], point[1], at[2], 1.0];
        self.part_at(t, h, 0, self.file_f32(0x1000_730c), 0, place, 0.0);
        od.motions = motion(t, 0x1000_80c0, 1);
        od.script = Script { pc: 0x1000_8730, ..Script::default() };
        let mut after = AfterBattle::sink(0.0, place);
        after.script_b = Some(Script { pc: 0x1000_877c, ..Script::default() });
        // 100044e0: 0x200 records, each flag cleared. 100045c0 draws one once that flag is set.
        after.sprite_pool = LIFT_SPRITES as i32;
        after.sprites = vec![LiftSprite::default(); LIFT_SPRITES];
        od.after = Some(Box::new(after));
        // 10001c00: effect camera 0 for owner 0 kind 7, both sides stopped, then the special camera paused.
        if let Some(api) = h.api.as_deref_mut() {
            let cam = api.camera_get(0, 0, 7);
            api.camera_move_stop(cam, 0);
            api.camera_move_stop(cam, 1);
            api.special_camera_pause(1);
        }
        t.frame.tasks.add(2, Job::AfterStep);
    }

    /// 0245's set-up (10001340): part record 0 (scale 10004230, its y scale then 0.8) at the attacker, 0.2
    /// down; the motion list 10005024; each target's hit delay.
    fn hits_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        at: [f32; 3],
        turn_y: f32,
    ) {
        let place = [at[0], at[1] - 0.2, at[2], 1.0];
        let scale = self.file_f32(0x1000_4230);
        let mut p = self.start_sdk_part(h, 0, scale, 0, None::<Callback>);
        p.offset = place;
        p.turn[1] = turn_y;
        // +0x64, written after the four scales (10001340).
        p.part.place[9] = 0.8;
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        od.motions = motion(t, 0x1000_5024, 0);
        let mut hits = Vec::new();
        if let Some(api) = h.api.as_deref() {
            for i in 0..t.frame.targets.slots.len() {
                let slot = t.frame.targets.slots[i];
                let p = api.chr_position(t.frame.targets.handle(i as i32));
                hits.push((slot, hit_delay(p[0] - at[0], p[2] - at[2])));
            }
        }
        let mut after = AfterBattle::sink(turn_y, place);
        after.hits = hits;
        od.after = Some(Box::new(after));
        t.frame.tasks.add(0, Job::AfterStep);
    }

    /// 0266's set-up: the motion list 10007024, the walker list at +0x24, one spin part (scale 0.2, delay
    /// 0x76, the hit at frame 0x25), then the gate (0x9b frames, then 0x46).
    fn spin_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.motions = motion(t, 0x1000_7024, 0);
        let mut after = AfterBattle::sink(0.0, [0.0, 0.0, 0.0, 1.0]);
        after.spin_a = 0x9b;
        after.spin_b = 0x46;
        od.after = Some(Box::new(after));
        // 100014fe / 10003a20: one part, rows scaled by 0x10006264. 10003b10 draws it (0xb20) once the delay
        // at +0x114 has run out. The part runner scales the rows and adds the transformed point the same way.
        let list_at = self.group.wrapping_add(0x10);
        if region_has(&self.space, list_at, 4) {
            let list = self.space.u32(list_at);
            if region_has(&self.space, list, 4) {
                let mut p = self.start_sdk_part(h, 0, SPIN_SCALE, SPIN_HIT, Some(Callback::AllHits));
                p.delay = SPIN_DELAY;
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
            }
        }
        t.frame.tasks.add(2, Job::AfterStep);
    }

    fn part_at(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        record: u32,
        scale: f32,
        delay: i32,
        at: [f32; 4],
        turn_y: f32,
    ) {
        let mut p = self.start_sdk_part(h, record, scale, 0, None::<Callback>);
        p.delay = delay;
        p.offset = at;
        p.turn[1] = turn_y;
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
    }

    /// 10001f30 after part 2's callback. The countdown resets from 0x650 and `rand`. 0xd64 (the bone
    /// write of that scale) is not in the effect calls, and neither are the motes on element 0x45.
    fn shells_frame(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(after) = t.overdrive.as_mut().and_then(|od| od.after.as_mut()) else { return };
        if after.shells.is_empty() {
            return;
        }
        if after.shell_wait > 0 {
            after.shell_wait -= 1;
            return;
        }
        if after.shell_grow > 0 {
            after.shell_grow -= 1;
        }
        let growth = after.shell_grow == 0;
        for s in &mut after.shells {
            if s.step() {
                let amp = h.vu.unit(20.0) + 20.0;
                let span = h.crt.rand() % 0x15 + 0x14;
                s.arm(amp, span, growth);
            }
        }
        let scales: Vec<f32> = after.shells.iter().map(|s| s.scale).collect();
        // 0xd64(actor, "sphereN", x, y, z, scale/2.5). The record's place words stay 0 (the init
        // copy does not fill them).
        let handle = t.frame.targets.attacker_handle;
        if let Some(api) = h.api.as_deref_mut() {
            for (i, scale) in scales.iter().enumerate() {
                let name = format!("sphere{i}");
                api.set_bone_param(handle, &name, [0.0, 0.0, 0.0, scale / 2.5]);
            }
        }
        self.motes_frame(t, h);
    }

    /// 10001b20: one mote at element 0x45 plus (1200, 0, 0), then three more with y and z from 0x4e8(500).
    /// The shape is OEF2 kind 9 entry 0 (0xb3c).
    fn motes_frame(&mut self, t: &mut Toolkit, h: &mut Host) {
        let shape = crate::ppp::relocate::oef2_get(&self.space, 0x1000_7e40, 9, 0);
        if shape == 0 {
            gap(self.magic, MOTES);
            return;
        }
        let handle = t.frame.targets.attacker_handle;
        let Some(place) = h.api.as_deref().and_then(|api| api.element_place(handle, 0x45)) else {
            gap(self.magic, MOTES);
            return;
        };
        let mut offsets = vec![[1200.0, 0.0, 0.0]];
        for _ in 0..3 {
            offsets.push([1200.0, h.vu.sym(500.0), h.vu.sym(500.0)]);
        }
        for (i, off) in offsets.into_iter().enumerate() {
            let at = [place[0] + off[0], place[1] + off[1], place[2] + off[2]];
            let mut matrix = crate::chr::elements::IDENTITY;
            matrix[12] = at[0];
            matrix[13] = at[1];
            matrix[14] = at[2];
            self.render.push(crate::ppp::RenderCall::Sprite(Box::new(crate::ppp::SpriteDraw {
                index: i as u32,
                shape,
                frame: 0,
                param_flags: 0,
                colour: [0x80, 0x80, 0x80, 0x80],
                matrix,
                work_matrix: Some(matrix),
                create: 1,
            })));
        }
    }

    pub(super) fn after_step(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) -> TaskEnd {
        let kind = t.overdrive.as_ref().map(|od| od.layout.kind);
        match kind {
            Some(Overdrive::LikiSink) => self.liki_body(t, h),
            Some(Overdrive::KilikaAfter) => self.shells_frame(t, h),
            Some(Overdrive::SalvageLift) => self.lift_gate(t, h, task),
            Some(Overdrive::DistanceHits) => self.hit_gate(t, h, task),
            Some(Overdrive::SpinGate) => self.spin_gate(t, h),
            _ => {}
        }
        TaskEnd::Keep
    }

    /// 0267's body task (100029c0, kind 1). The turn speed is 0, so the facing stays. After 0x70 frames
    /// the bind is reset; then the scale steps down and the place rises 0.4 a frame. At scale 0 the body
    /// is let go and hidden.
    fn liki_body(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(after) = t.overdrive.as_mut().and_then(|od| od.after.as_mut()) else { return };
        // The bubble task runs while the scale is above 0, including the wait before the shrink.
        after.step_bubble();
        if after.scale > 0.0 {
            let (scale, place, a, b, n) =
                (after.scale, after.place, after.bubble_a, after.bubble_b, after.bubble_n);
            self.write_bubble(h, scale, place, a, b, n);
        }
        if after.delay > 0 {
            after.delay -= 1;
            if after.delay == 0 {
                let handle = t.frame.targets.attacker_handle;
                if let Some(et) = h.et.as_deref_mut() {
                    et.reset_bind_effect(handle);
                }
            }
            return;
        }
        if after.scale == 0.0 || after.released {
            return;
        }
        after.scale += after.scale_step;
        if after.scale < 0.0 {
            after.scale = 0.0;
            after.scale_step = 0.0;
        }
        let done = after.scale == 0.0;
        after.place[1] += 0.4;
        let turn = after.turn;
        let place = after.place;
        let scale = after.scale;
        if done {
            after.released = true;
        }
        let handle = t.frame.targets.attacker_handle;
        if let Some(api) = h.api.as_deref_mut() {
            if done {
                api.set_org(handle, None);
                api.hide_effect(handle, true);
            } else {
                let mut m = super::overdrives::sized_body_matrix(api, handle, turn, scale);
                m[12..16].copy_from_slice(&place);
                api.set_org(handle, Some(m));
            }
        }
    }

    /// 100045c0: each live sprite moves and is drawn (10001ab0).
    fn step_sprites(&mut self, t: &mut Toolkit, h: &mut Host) {
        let screen = h.screen;
        let draws = {
            let Some(after) = t.overdrive.as_mut().and_then(|od| od.after.as_mut()) else { return };
            let mut draws = Vec::new();
            for (i, s) in after.sprites.iter_mut().enumerate() {
                if let Some(mut d) = step_lift_sprite(s, &screen) {
                    d.index = i as u32;
                    draws.push(d);
                }
            }
            draws
        };
        for d in draws {
            self.render.push(crate::ppp::RenderCall::Sprite(Box::new(d)));
        }
    }

    /// 0303's end task (10001370): the motion, both timelines, the parts. Then the actor hidden and three
    /// frames (10001310).
    fn lift_gate(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        self.step_sprites(t, h);
        let Some(mut od) = t.overdrive.take() else { return };
        let script_a = self.step_overdrive_script(t, &mut od, h);
        let script_b = self.step_script_b(t, &mut od, h);
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        let none = self.parts_idle(t, h);
        if script_a && script_b && moved && none {
            let handle = t.frame.targets.attacker_handle;
            if let Some(api) = h.api.as_deref_mut() {
                api.hide_effect(handle, true);
            }
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    fn step_script_b(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> bool {
        let Some(mut script) = od.after.as_mut().and_then(|a| a.script_b.take()) else { return true };
        std::mem::swap(&mut od.script, &mut script);
        let done = self.step_overdrive_script(t, od, h);
        std::mem::swap(&mut od.script, &mut script);
        if let Some(after) = od.after.as_mut() {
            after.script_b = Some(script);
        }
        done
    }

    /// 0245's task (100016e0): each target's hits when its delay reaches 0 (0x3bc); the motion and the parts
    /// done, then three frames.
    fn hit_gate(&mut self, t: &mut Toolkit, h: &mut Host, task: &mut Task<Job>) {
        let attacker = t.frame.targets.attacker;
        if let Some(after) = t.overdrive.as_mut().and_then(|od| od.after.as_mut()) {
            for (slot, left) in &mut after.hits {
                if *left > 0 {
                    *left -= 1;
                    if *left == 0 {
                        let slot = *slot;
                        if let Some(api) = h.api.as_deref_mut() {
                            api.set_damage_all(attacker, i32::from(slot), 0);
                        }
                    }
                }
            }
        }
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        t.overdrive = Some(od);
        // (Both every frame: the parts play while the attacker moves.)
        let none = self.parts_idle(t, h);
        if moved && none {
            task.count = 3;
            task.job = Job::Ending;
        }
    }

    /// 0266's end task (10001e00): the frame gate (10001f10), the motion and the parts. Done at once
    /// (0x358), and the attacker's calc-norm off (0x63c).
    fn spin_gate(&mut self, t: &mut Toolkit, h: &mut Host) {
        let handle = t.frame.targets.attacker_handle;
        let cmds = walker_commands(&self.space);
        let mut play_sound = false;
        let walker_done = t.overdrive.as_mut().and_then(|od| od.after.as_mut()).is_some_and(|a| {
            let before = a.walker.live;
            // The list the init stores at the walker object +0x24.
            a.walker.step(&cmds);
            play_sound = a.walker.live > before;
            a.walker.flags & 0x8000 != 0
        });
        if play_sound {
            self.walker_sound(h, handle);
        }
        let open = t.overdrive.as_mut().and_then(|od| od.after.as_mut()).is_some_and(|a| {
            // 10001f10: 0x9b frames of the first count (returning 0), then the second; 1 on the frame it hits 0.
            match a.spin_phase {
                0 if a.spin_a > 0 => {
                    a.spin_a -= 1;
                    false
                }
                0 => {
                    a.spin_phase = 1;
                    a.spin_b -= 1;
                    a.spin_b == 0
                }
                1 if a.spin_b > 0 => {
                    a.spin_b -= 1;
                    a.spin_b == 0
                }
                _ => true,
            }
        });
        let Some(mut od) = t.overdrive.take() else { return };
        let moved = self.step_motions(t, &mut od, h);
        let already = od.after.as_ref().is_some_and(|a| a.ended);
        t.overdrive = Some(od);
        let none = self.parts_idle(t, h);
        if open && moved && none && walker_done {
            let handle = t.frame.targets.attacker_handle;
            if let Some(api) = h.api.as_deref_mut() {
                if !already {
                    api.set_calc_norm(handle, false);
                }
                api.effect_done(t.id);
            }
            if let Some(after) = t.overdrive.as_mut().and_then(|od| od.after.as_mut()) {
                after.ended = true;
                after.spin_phase = 2;
            }
        }
    }

    fn parts_idle(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let aim = t.overdrive.as_ref().map(|od| od.aim).unwrap_or(0.0);
        let mut frame = std::mem::take(&mut t.frame);
        let none =
            self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.overdrive_callback(f, h, i, c, aim));
        t.frame = frame;
        none
    }

    /// 0303's timeline calls. 100014b0 is the blur (0x87c with 0x28). The rest are logged once.
    pub(super) fn noted_call(&mut self, h: &mut Host, addr: u32) {
        if addr == 0x1000_14b0 {
            if let Some(api) = h.api.as_deref_mut() {
                api.blur(0x28);
            }
            return;
        }
        gap_addr(self.magic, addr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_pulse_peaks_halfway_and_the_open_draws_stay_named() {
        assert!((shell_pulse(1, 2, 10.0) - 5.0).abs() < 1e-5);
        assert_eq!(shell_pulse(0, 4, 8.0), 0.0);
        assert_eq!(shell_pulse(4, 4, 8.0), 0.0);
        assert_eq!(shell_pulse(1, 0, 1.0), 0.0);
        let open = [SHELLS, MOTES];
        assert!(open.iter().all(|s| !s.is_empty()));
        assert!(MOTES.contains("0x45"));
        let mut quiet = LiftSprite::default();
        assert!(step_lift_sprite(&mut quiet, &crate::chr::elements::IDENTITY).is_none());
        let mut live = LiftSprite {
            live: 1,
            pos: [1.0, 2.0, 3.0],
            vel: [0.5, 0.0, 0.0],
            life: 1,
            shape: 9,
            ..LiftSprite::default()
        };
        let drawn = step_lift_sprite(&mut live, &crate::chr::elements::IDENTITY).expect("a set flag draws");
        assert_eq!(drawn.shape, 9);
        assert!((live.pos[0] - 1.5).abs() < 1e-5);
        assert_eq!(live.live, 0);
        let mut armed = LiftSprite { live: 1, life: -1, ..LiftSprite::default() };
        assert!(step_lift_sprite(&mut armed, &crate::chr::elements::IDENTITY).is_none());
        assert_eq!(armed.life, 0);
        assert_eq!(armed.live, 0);
        let screen = bubble_screen(1792.0 + 512.0, 1840.0);
        assert!((screen[0] - 1.0).abs() < 1e-6);
        assert_eq!(screen[1], 0.0);
        let w = bubble_weight(0.5);
        assert!((w - 0.875).abs() < 1e-5);
        let divided = [[1792.0, 1840.0, 2.0, 0.5], [2304.0, 1840.0, 2.0, 0.5]];
        let second = [[1.0, 2.0, 0.0, 1.0], [3.0, 6.0, 0.0, 1.0]];
        let normals = [[0.5, 0.25, 0.0, 1.0]; 2];
        let verts = bubble_vertices(&divided, &second, &normals, &[[0, 0, 1, 0, 1, 1]], 1);
        assert_eq!(verts.len(), 3);
        assert!((verts[0].position[0] - 1792.0 * 16.0).abs() < 1e-2);
        assert!((verts[0].position[2] - 2.0).abs() < 1e-5);
        assert!((verts[0].colour[3] - 0.0078125).abs() < 1e-6);
        let spun = spin_scaled(
            crate::chr::elements::IDENTITY,
            [super::SPIN_SCALE; 3],
            [0.0, 0.0, 0.0, 1.0],
            [0.0; 3],
        );
        assert!((spun[0] - super::SPIN_SCALE).abs() < 1e-6);
        assert_eq!(spun[12], 0.0);
        let mut walker = Walker { delay: 0, index: 0, live: 0, flags: 0 };
        walker.step(&super::walker_commands(&crate::ppp::Space::default()));
        assert_eq!(walker.live, 1);
        assert!(walker.flags & 0x8000 != 0);
        assert!(!walker.done());
        let mut w = Walker { delay: 0, index: 0, live: 0, flags: 0 };
        assert!(w.step(&[[0, 1, 0]]));
        assert!(!w.done());
        let cmds = [[3, 1, 0], [5, 0, 0]];
        let mut w = Walker { delay: 0, index: 0, live: 0, flags: 0 };
        w.step(&cmds);
        assert_eq!(w.delay, 1);
        w.step(&cmds);
        assert!(w.done());
        let mut lift = AfterBattle::sink(0.0, [0.0; 4]);
        lift.sprite_pool = 0x200;
        assert_eq!(lift.sprite_pool, 0x200);
        let mut s = AfterBattle::sink(0.0, [0.0, 1.0, 0.0, 1.0]);
        s.step_bubble();
        assert_eq!(s.bubble_n, 1);
        assert!((s.bubble_a - BUBBLE_TURN_A).abs() < 1e-6);
        s.bubble_a = 3.141_592_7;
        s.step_bubble();
        assert!(s.bubble_a < 0.0);
        s.scale = 0.0;
        let n = s.bubble_n;
        s.step_bubble();
        assert_eq!(s.bubble_n, n);
        let mut shell = Shell::new();
        assert!(shell.step());
        assert_eq!(shell.left, 0);
        shell.arm(20.0, 0x14, false);
        assert_eq!(shell.left, 0x14);
        assert_eq!(shell.scale, 0.0);
        assert_eq!(shell.mode, 0);
        shell.arm(20.0, 0x14, true);
        assert_eq!(shell.mode, 1);
        shell.scale = 99.5;
        shell.step();
        assert_eq!(shell.scale, 100.0);
        let mid = inter_xyz([2.0, 0.0, 0.0, 1.0], [0.0, 4.0, 0.0, 9.0], 0.25);
        assert!((mid[0] - 0.5).abs() < 1e-5);
        assert!((mid[1] - 3.0).abs() < 1e-5);
        assert_eq!(mid[3], 1.0);
    }

    #[test]
    fn the_five_files_have_drivers() {
        for magic in [245, 249, 266, 267, 303] {
            assert!(super::super::driver::driver(magic).is_some(), "{magic}");
        }
    }

    #[test]
    fn a_target_further_away_is_hit_later() {
        assert_eq!(hit_delay(0.0, 0.0), 0x22);
        assert!(hit_delay(10.0, 0.0) > hit_delay(0.0, 0.0));
        // 0x22 − (int)(5 · −0.2) = 34 − (int)(−1.0) = 35.
        assert_eq!(hit_delay(3.0, 4.0), 35);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for magic in [245, 249, 266, 267, 303] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = super::super::driver::Effect::load(magic, &dll).unwrap();
            let extra: Vec<_> =
                e.missing.iter().filter(|n| n.as_str() != "pppDrawMdlSemi").cloned().collect();
            assert!(extra.is_empty(), "{magic}: {extra:?}");
            // MagicFile_Load (9da430) and, after a battle, 014a kind 3/4 (861550 → 861f90) read this
            // file. 267 is slik1100, 303 is cdsp0700, both on the way to Mi'ihen. 266 is a battle command.
            if magic == 267 {
                let shape = crate::ppp::relocate::oef2_get(&e.space, e.layout.oef2, 4, 0);
                assert_ne!(shape, 0, "OEF2 kind 4 at {:#x}", e.layout.oef2);
                assert!(e.space.u16(shape + 0x12) > 0, "model 0x10b has vertices");
            }
            if magic == 266 {
                assert_ne!(e.group, 0, "particle group");
                assert_ne!(e.space.u32(e.group + 0x10), 0, "particle-group list");
                let sound = crate::ppp::relocate::oef2_get(&e.space, e.layout.oef2, 6, 0);
                assert_eq!(e.space.u8(sound), 1, "OEF2 kind 6 sound");
            }
        }
    }

    #[test]
    fn the_sink_shrinks_only_after_its_delay() {
        let mut s = AfterBattle::sink(0.0, [0.0, 1.0, 0.0, 1.0]);
        let step = s.scale_step;
        assert!(step < 0.0);
        for _ in 0..0x70 {
            assert_eq!(s.scale, 1.0);
            s.delay -= 1;
        }
        s.scale += s.scale_step;
        assert!(s.scale < 1.0);
        assert!(s.scale > 0.0);
    }
}
