//! A foe inside Sin (sins05_05) swallows a target and spits it out again: magic_0183 (Swallow: the target drawn spinning
//! into the mouth, then hidden) and magic_0184 (Regurgitate: it comes out of the mouth, lands ahead of its place with
//! the hits and slides back, dust at its feet). Each file has its own driver: a run step that moves the target by an
//! own matrix (Ch_SetOrgMatrix), a draw step with the particle parts. Decompiles: work/decomp/magic0183, magic0184.

use super::driver::{Effect, Host};
use super::sdk::EffectSound;
use super::{Part, RenderCall, SpriteDraw};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, normalize};

/// Which of the two a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SwallowKind {
    #[default]
    Swallow,
    Regurgitate,
}

impl SwallowKind {
    /// The file's particle group (0xb1c's first argument): its own, not the sounds' file's.
    pub(super) fn group(self) -> u32 {
        match self {
            SwallowKind::Swallow => 0x1000_5020,
            SwallowKind::Regurgitate => 0x1000_5620,
        }
    }
}

/// The frame count both start at.
const FIRST: i32 = 0x47;
/// The attacker's elements: its lips (two pairs; the second gives the mouth's middle) and the mouth itself.
const UPPER: [u32; 2] = [0x65, 0x135];
const LIPS: [u32; 2] = [0xa8, 0xeb];
const MOUTH: u32 = 0x2d;
/// How far before the mouth Swallow's second part lies.
const BEFORE: f32 = 5.0;
/// Regurgitate's dust: its shape (every frame of it shown once), the most there can be, their colour and flags.
const DUST: u32 = 0x1000_5020;
const DUST_MOST: usize = 0x40;
const DUST_COLOUR: [u8; 4] = [0x80, 0x80, 0x80, 0x70];
const DUST_FLAGS: u32 = 0x0080_0000;

/// One of the file's parts: until it is over it plays from its frame on.
#[derive(Debug, Clone, PartialEq, Default)]
struct FilePart {
    part: Part,
    on: bool,
}

/// A puff of dust: its place, size and how far its shape's frame has played.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Dust {
    place: [f32; 4],
    size: f32,
    time: i16,
    frame: u16,
}

/// The driver's state (the files' globals).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Swallow {
    kind: SwallowKind,
    id: u32,
    attacker: u8,
    target: u8,
    attacker_body: u32,
    target_body: u32,
    not_busy: bool,
    ready_sent: bool,
    moving: bool,
    frame: i32,
    /// Half the target's height (Regurgitate: three tenths), its place, its turn as it stood (no place).
    lift: f32,
    place: [f32; 4],
    stand: Mat,
    /// The target's turn about itself and how that grows.
    angle: i32,
    spin: i32,
    /// Swallow: the mouth, its way out (as crossed, and of length 1), how far the target was from it.
    mouth: [f32; 4],
    normal: [f32; 4],
    out: [f32; 4],
    distance: f32,
    shadow_off: bool,
    /// Regurgitate: the middle of the lips, where it came out, where it lands, what the dust lies ahead by.
    middle: [f32; 4],
    from: [f32; 4],
    landing: [f32; 4],
    ahead: [f32; 4],
    /// The target's own matrix, and the parts' matrices (the attacker's mouth two ways, the target, the ground).
    own: Mat,
    mouth_down: Mat,
    mouth_side: Mat,
    on_target: Mat,
    on_ground: Mat,
    parts: Vec<FilePart>,
    dust: Vec<Option<Dust>>,
}

impl Swallow {
    pub fn new(kind: SwallowKind) -> Swallow {
        Swallow { kind, ..Swallow::default() }
    }
}

/// The engine's turns about X (0x3cc) and Z (0x3d0) by a sixteen-bit angle, from its sine table.
fn cos_sin(angle: i32) -> (f32, f32) {
    let t = crate::traced_tables::sine();
    (t[(angle.wrapping_add(0x4000) >> 4 & 0xfff) as usize], t[(angle >> 4 & 0xfff) as usize])
}

fn turn_x(angle: i32) -> Mat {
    let (c, s) = cos_sin(angle);
    let mut m = IDENTITY;
    (m[5], m[6], m[9], m[10]) = (c, s, -s, c);
    m
}

pub(super) fn turn_y(angle: i32) -> Mat {
    let (c, s) = cos_sin(angle);
    let mut m = IDENTITY;
    (m[0], m[2], m[8], m[10]) = (c, -s, s, c);
    m
}

impl Dust {
    pub(super) fn new(place: [f32; 4], size: f32) -> Dust {
        Dust { place, size, time: 0, frame: 0 }
    }
}

pub(super) fn turn_z(angle: i32) -> Mat {
    let (c, s) = cos_sin(angle);
    let mut m = IDENTITY;
    (m[0], m[1], m[4], m[5]) = (c, s, -s, c);
    m
}

/// The matrix's three axes times `k`.
fn scaled(m: &Mat, k: f32) -> Mat {
    let mut out = *m;
    for v in &mut out[..12] {
        *v *= k;
    }
    out
}

fn placed(m: &Mat, p: [f32; 4]) -> Mat {
    let mut out = *m;
    out[12..16].copy_from_slice(&p);
    out
}

fn sub(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| a[k] - b[k])
}

fn cross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[1] * b[2] - b[1] * a[2], b[0] * a[2] - b[2] * a[0], b[1] * a[0] - a[1] * b[0], 0.0]
}

fn middle(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5, 1.0]
}

fn mix(a: [f32; 4], b: [f32; 4], k: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] * (1.0 - k) + b[i] * k)
}

/// An element's place (0x3b4); the origin before the body's first batch.
fn element(h: &Host, body: u32, n: u32) -> [f32; 4] {
    let p = h.api.as_deref().and_then(|a| a.element_place(body, n)).unwrap_or([0.0; 3]);
    [p[0], p[1], p[2], 1.0]
}

impl Effect {
    /// 10001090 / 10001460 (the start, with the effect's id).
    pub(super) fn swallow_start(&mut self, s: &mut Swallow, h: &mut Host, id: u32) {
        let kind = s.kind;
        let Some(api) = h.api.as_deref_mut() else {
            log::error!("GAP: effect {}: a battle effect's driver runs without the battle", self.magic);
            return;
        };
        log::trace!("effect {}: its textures (7e4830) come from its HD texture folder", self.magic);
        api.sounds_cue(&EffectSound::sequences(&self.space, self.layout.oef2, 0, 1000), 0x100);
        let attacker = id as u8;
        let target = api.target_list(attacker).first().copied().unwrap_or(0);
        let (attacker_body, target_body) = (api.chr_handle(attacker), api.chr_handle(target));
        let mut stand = api.chr_root(target_body).unwrap_or(IDENTITY);
        stand[12..16].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
        let height = api.chr_height(target);
        *s = Swallow {
            kind,
            id,
            attacker,
            target,
            attacker_body,
            target_body,
            frame: FIRST,
            lift: match kind {
                SwallowKind::Swallow => height * 0.5,
                SwallowKind::Regurgitate => (f64::from(height) * 0.3) as f32,
            },
            place: api.home_place_now(target),
            stand,
            dust: vec![None; DUST_MOST],
            ..Swallow::default()
        };
        if kind == SwallowKind::Regurgitate {
            s.middle = middle(element(h, attacker_body, LIPS[0]), element(h, attacker_body, LIPS[1]));
            s.on_target = placed(&IDENTITY, s.middle);
            s.swallow_own(h, 0, s.lift);
        }
        let count = match kind {
            SwallowKind::Swallow => 2,
            SwallowKind::Regurgitate => 4,
        };
        let group = self.group;
        s.parts = (0..count)
            .map(|n| {
                let mut part = Part::default();
                self.run_part(h, true, &mut part, |r, p| {
                    let record = r.m.u32(r.m.u32(group + 0x10) + n * 4);
                    *p = Part::start(r, 0x1000, record);
                });
                FilePart { part, on: true }
            })
            .collect();
    }

    /// Entry 3 (10001350 / 10001990, ticking frames): the ready sequence, then the bodies' motions and the target's way.
    pub(super) fn swallow_run(&mut self, s: &mut Swallow, h: &mut Host) {
        if !h.ticking {
            return;
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        if !s.not_busy {
            if api.busy() {
                return;
            }
            s.not_busy = true;
        }
        if !s.ready_sent {
            s.ready_sent = true;
            api.effect_ready(s.id, 0);
        }
        if !s.moving {
            if api.motion_level(s.id) < 1 {
                return;
            }
            s.moving = true;
        }
        match s.kind {
            SwallowKind::Swallow => s.drawn_in(h),
            SwallowKind::Regurgitate => {
                s.spat_out(h);
                s.angle = i32::from((s.angle - 0x1000) as i16);
            }
        }
    }

    /// Entry 4 (10001800 / 10002300): the parts and the dust, the sounds, the end.
    pub(super) fn swallow_draw(&mut self, s: &mut Swallow, h: &mut Host) {
        self.world = h.view;
        match s.kind {
            SwallowKind::Swallow => self.swallow_draw_in(s, h),
            // (Not before the effect is ready.)
            SwallowKind::Regurgitate if s.moving => self.swallow_draw_out(s, h),
            SwallowKind::Regurgitate => return,
        }
        if h.ticking {
            s.frame += 1;
        }
    }

    /// Entry 2 (Regurgitate's 10001900): the parts freed.
    pub(super) fn swallow_stop(&mut self, s: &mut Swallow, h: &mut Host) {
        if s.kind == SwallowKind::Regurgitate {
            for p in &mut s.parts {
                self.run_part(h, false, &mut p.part, |r, p| p.free(r));
            }
        }
    }

    fn swallow_sound(&self, s: &Swallow, h: &mut Host, at: i32, sounds: [u32; 2]) {
        if s.frame == at
            && h.ticking
            && let Some(api) = h.api.as_deref_mut()
        {
            for n in sounds {
                let sound = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, n);
                api.sound_on(EffectSound::of(&self.space, sound), 0x40, 0x100);
            }
        }
    }

    /// One of the parts at `m` with all its scales `k`, until it is over.
    fn swallow_part(&mut self, s: &mut Swallow, h: &mut Host, n: usize, m: &Mat, k: f32) {
        let Some(p) = s.parts.get_mut(n).filter(|p| p.on) else { return };
        p.part.place[8..12].fill(k);
        self.frame = scaled(m, k);
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        if self.run_part(h, true, &mut p.part, |r, p| p.update(r, 0x30)) {
            p.on = false;
        }
    }

    fn swallow_draw_in(&mut self, s: &mut Swallow, h: &mut Host) {
        self.swallow_sound(s, h, 0xa1, [0, 1]);
        if s.frame >= 0xa1 {
            let at = |n: u32| element(h, s.attacker_body, n);
            let (upper, lips) = (UPPER.map(at), LIPS.map(at));
            s.mouth = at(MOUTH);
            let mid = middle(lips[0], lips[1]);
            s.mouth[1] = mid[1];
            if s.frame == 0xbf {
                let (x, z) = (s.mouth[0] - s.place[0], s.mouth[2] - s.place[2]);
                s.distance = f64::from(z * z + x * x).sqrt() as f32;
            }
            if s.frame < 0xbf + 0x5a {
                s.normal = cross(sub(upper[0], upper[1]), sub(lips[0], lips[1]));
                s.out = normalize(s.normal);
            }
            // The mouth's own axes: out of it, level across it, and up; the parts lie a quarter turn down.
            let out = normalize(s.normal);
            let across = normalize([out[2], 0.0, -out[0], 0.0]);
            let up = normalize(cross(out, across));
            let mut m = IDENTITY;
            m[..3].copy_from_slice(&across[..3]);
            m[4..7].copy_from_slice(&up[..3]);
            m[8..11].copy_from_slice(&out[..3]);
            let m = placed(&mul(&m, &turn_x(-0x4000)), mid);
            if s.frame >= 0xbf {
                let ahead =
                    [mid[0] + s.out[0] * BEFORE, mid[1] + s.out[1] * BEFORE, mid[2] + s.out[2] * BEFORE, 1.0];
                self.swallow_part(s, h, 0, &placed(&m, ahead), 0.4);
            }
            self.swallow_part(s, h, 1, &m, 0.4);
        }
        if s.frame == 0x183
            && h.ticking
            && let Some(api) = h.api.as_deref_mut()
        {
            api.set_org(s.attacker_body, None);
            api.end_motion(s.attacker, 0);
            api.effect_done(s.id);
        }
    }

    fn swallow_draw_out(&mut self, s: &mut Swallow, h: &mut Host) {
        self.swallow_sound(s, h, 0x83, [0, 1]);
        self.swallow_sound(s, h, 0xd3, [2, 3]);
        if s.frame >= 0x83 {
            let m = s.mouth_down;
            self.swallow_part(s, h, 3, &m, 0.8);
        }
        if s.frame > 0xdd - 6 {
            let m = s.mouth_side;
            self.swallow_part(s, h, 0, &m, 1.0);
        }
        if s.frame >= 0xdd {
            let m = s.on_target;
            self.swallow_part(s, h, 2, &m, 1.0);
        }
        if s.frame >= 0xf1 {
            let m = s.on_ground;
            self.swallow_part(s, h, 1, &m, 1.0);
            self.dust_draw(&mut s.dust, DUST_COLOUR, h);
        }
        if s.frame > 0x11d
            && let Some(api) = h.api.as_deref_mut()
            && api.motion_check(s.target) != 0
        {
            api.end_motion(s.attacker, 0);
            api.end_motion(s.target, 4);
            api.effect_done(s.id);
        }
    }

    /// 10001030: the dust facing the camera, each puff's shape played through once (0x200 a frame).
    pub(super) fn dust_draw(&mut self, dust: &mut [Option<Dust>], colour: [u8; 4], h: &mut Host) {
        let frames = self.space.u16(DUST + 6);
        for (i, slot) in dust.iter_mut().enumerate() {
            let Some(d) = slot else { continue };
            let mut matrix = IDENTITY;
            (matrix[0], matrix[5], matrix[10]) = (d.size, d.size, d.size);
            let matrix = placed(&matrix, apply4(&h.view, d.place));
            let record = DUST + 0x10 + u32::from(d.frame) * 8;
            let pieces = DUST.wrapping_add(self.space.u16(record) as i16 as i32 as u32);
            let blend = self.space.u8(pieces.wrapping_add(self.space.u32(pieces + 4)) + 4);
            self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: i as u32,
                shape: DUST,
                frame: d.frame,
                param_flags: DUST_FLAGS,
                colour,
                matrix,
                work_matrix: Some(matrix),
                create: super::programs::blend_state(blend) | 1,
            })));
            if !h.ticking {
                continue;
            }
            d.time += 0x200;
            let length = self.space.u16(record + 2) as i16;
            if length <= d.time {
                d.frame += 1;
                d.time -= length;
                if frames <= d.frame {
                    *slot = None;
                }
            }
        }
    }
}

impl Swallow {
    /// The target's own matrix: as it stood, turned about X by `angle` round its lift, at the part's place on it and
    /// `raised` more.
    fn swallow_own(&mut self, h: &mut Host, angle: i32, raised: f32) {
        let m = mul(&self.stand, &turn_x(angle));
        let p = apply4(&m, [0.0, self.lift * 100.0, 0.0, 1.0]);
        let at = &self.on_target[12..15];
        self.own = placed(&m, [at[0] + p[0], raised + (at[1] + (p[1] - self.lift)), at[2] + p[2], 1.0]);
        if let Some(api) = h.api.as_deref_mut() {
            api.set_org(self.target_body, Some(self.own));
        }
    }

    /// Swallow's run (10001350): the attacker's motions; from frame 0xbf the target, shrinking and spinning ever faster,
    /// goes before the mouth in 30 frames, stays for 20 and is drawn in over 20, then hidden.
    fn drawn_in(&mut self, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        match self.frame {
            0x47 => _ = api.effect_motion(self.attacker, 0xb0),
            0x60 => _ = api.effect_motion(self.attacker, 0xb1),
            0x83 => _ = api.effect_motion(self.attacker, 0xb2),
            _ => {}
        }
        let t = self.frame - 0xbf;
        if !(0..=0x46).contains(&t) {
            return;
        }
        match t {
            0 => _ = api.effect_motion(self.target, 0x80),
            0x1e => _ = api.effect_motion(self.target, 0x81),
            _ => {}
        }
        if t == 0x46 {
            api.set_visible(self.target, 2, 0);
            return;
        }
        let m = mul(&self.stand, &turn_z(self.angle));
        // (It turns about its middle.)
        let mut p = apply4(&m, [0.0, self.lift, 0.0, 1.0]);
        p[1] -= self.lift;
        // 100012e0: before the mouth, as far off as it was.
        let mut before: [f32; 4] = std::array::from_fn(|k| self.out[k] * self.distance);
        before[0] += self.mouth[0];
        before[1] += self.mouth[1] + self.lift;
        before[2] += self.mouth[2];
        let mut at = match t {
            0..0x1e => mix(self.place, before, t as f32 / 30.0),
            0x1e..0x32 => before,
            _ => {
                let k = (t - 0x32) as f32 / 20.0;
                mix(before, self.mouth, k * k)
            }
        };
        // (Up is minus Y: not under the ground, and with no shadow once off it.)
        if at[1] <= self.place[1] {
            if !self.shadow_off {
                self.shadow_off = true;
                api.set_shadow_type(self.target_body, 0);
            }
        } else {
            at[1] = self.place[1];
        }
        self.own = placed(&scaled(&m, 0.8), [at[0] + p[0], at[1] + p[1], at[2] + p[2], 1.0]);
        api.set_org(self.target_body, Some(self.own));
        self.spin += 0x80;
        self.angle = self.angle.wrapping_add(self.spin);
    }

    /// Regurgitate's run (10001990): from frame 0xdd the target comes tumbling out of the mouth to seven tenths of its
    /// way home in 20 frames, then hops back to its place over 20 more, raising dust; its hits land at the tenth.
    fn spat_out(&mut self, h: &mut Host) {
        if let Some(api) = h.api.as_deref_mut() {
            match self.frame {
                0x47 => _ = api.effect_motion(self.attacker, 0xb8),
                0x10e => api.end_motion(self.attacker, 0),
                _ => {}
            }
        }
        if self.frame < 0x83 {
            return;
        }
        let body = self.attacker_body;
        self.middle = middle(element(h, body, LIPS[0]), element(h, body, LIPS[1]));
        // 0x3b0: the mouth's matrix, its axes a hundredfold.
        let mouth =
            h.api.as_deref().and_then(|a| Some(mul(&a.chr_root(body)?, &a.element_base(body, MOUTH)?)));
        let mouth = scaled(&mouth.unwrap_or(IDENTITY), 100.0);
        let side = mul(&mouth, &turn_z(0x4000));
        self.mouth_down = placed(&mul(&mul(&side, &turn_x(-0x4000)), &turn_z(0x8000)), self.middle);
        self.mouth_side = placed(&side, self.middle);

        let out = self.frame - 0xdd;
        if out == 0 {
            self.from = self.middle;
            self.landing = std::array::from_fn(|k| self.place[k] * 0.7 + self.middle[k] * 0.3);
            self.landing[1] = self.place[1];
            let mut way = sub(self.place, self.from);
            way[1] = 0.0;
            self.ahead = normalize(way).map(|v| v * 20.0);
            self.on_ground =
                placed(&IDENTITY, [self.landing[0], self.landing[1] - 0.1, self.landing[2], 1.0]);
            if let Some(api) = h.api.as_deref_mut() {
                api.set_visible(self.target, 1, 1);
                api.effect_motion(self.target, 0x22);
            }
        }
        if (0..0x14).contains(&out) {
            let k = out as f32 / 20.0 + 0.1;
            let level = mix(self.from, self.landing, k);
            let y = (self.landing[1] - self.from[1]) * (k * k) + self.from[1];
            self.on_target = placed(&IDENTITY, [level[0], y, level[2], 1.0]);
            if out == 0x13
                && let Some(api) = h.api.as_deref_mut()
            {
                api.effect_motion(self.target, 0x49);
            }
            self.swallow_own(h, self.angle, (1.0 - k * k) * self.lift);
        }
        let back = self.frame - 0xf1;
        if (0..0x14).contains(&back) {
            let k = back as f32 / 20.0;
            let (_, hop) = cos_sin((k * k * 98304.0) as i32);
            let left = 1.0 - k;
            let near = left * left;
            let mut at: [f32; 4] =
                std::array::from_fn(|i| self.place[i] * (1.0 - near) + self.landing[i] * near);
            let feet = [self.ahead[0] + at[0], at[1], self.ahead[2] + at[2]];
            self.raise_dust(h, feet, 15.0, ((f64::from(left) + 0.1) * 0.2) as f32);
            at[1] -= near * hop.abs() * 10.0;
            self.own = placed(&self.stand, at);
            if let Some(api) = h.api.as_deref_mut() {
                api.set_org(self.target_body, Some(self.own));
                if back == 10 {
                    api.set_damage_all(self.id as u8, -5, 6);
                }
            }
        } else if back == 0x14
            && let Some(api) = h.api.as_deref_mut()
        {
            api.set_org(self.target_body, None);
            api.effect_motion(self.target, 0x4a);
        }
    }

    /// 10001280: two puffs within `spread` of a point, none under it.
    fn raise_dust(&mut self, h: &mut Host, at: [f32; 3], spread: f32, size: f32) {
        for _ in 0..2 {
            let Some(slot) = self.dust.iter_mut().find(|d| d.is_none()) else { return };
            let x = (h.draw() - 0.5) * spread + at[0];
            let y = at[1] - h.draw() * spread;
            let z = (h.draw() - 0.5) * spread + at[2];
            let size = ((f64::from(h.draw()) + 1.0) * f64::from(size)) as f32;
            *slot = Some(Dust { place: [x, y, z, 1.0], size, time: 0, frame: 0 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        for (magic, parts) in [(183, 2), (184, 4)] {
            let file = vfs.read(&format!("FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..parts {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0);
            }
        }
    }

    #[test]
    fn a_quarter_turn_goes_from_one_axis_to_the_next() {
        let p = apply4(&turn_x(0x4000), [0.0, 1.0, 0.0, 1.0]);
        assert!((p[2] - 1.0).abs() < 1e-4 && p[1].abs() < 1e-3, "{p:?}");
        assert_eq!(cross([1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]), [0.0, 0.0, 1.0, 0.0]);
    }
}
