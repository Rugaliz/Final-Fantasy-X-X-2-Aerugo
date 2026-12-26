//! Shiva's summoning (0162): ice closing over the summoner, Shiva coming down inside a body of ice, both under an icy sheen; the
//! ice bursting into fragments that show the frame's picture; a third body for the cloth she throws off, brought to
//! the summoner's shoulders. Two timelines run together as in Ifrit's ([`super::ifrit_summon`]). The attacker is the
//! aeon, the first target its summoner, the second and third the effect's own bodies. The entrance of Belgemine's
//! Shiva (0586) is the same from the ice on, without a summoner; the short summoning (0598) from the bursts on.
//! Decompiles: work/decomp/magic0162, magic0586 and magic0598.

use super::battle_magic::{Job, Toolkit};
use super::camera_rig::CameraRig;
use super::driver::{Effect, Host};
use super::hellfire::{add_blur, add_fade, fade};
use super::overdrives::{MotionSeq, OverdriveState, held_body_matrix, move_held, turned, turned_by, wrap};
use super::sdk::TaskEnd;
use super::sins_pull::{About, Zoom};
use super::timeline::{Script, SpritePool};
use super::{
    BodyCopyDraw, EnvironmentDraw, RenderCall, SpecularDraw, SpecularLit, SpecularParameters, relocate,
};
use crate::chr::elements::{IDENTITY, Mat, mul, rot_x, rot_y, rot_z};
use std::f32::consts::{FRAC_PI_4, PI};
use std::sync::Arc;

/// Where a file keeps what it reads.
#[derive(Debug, PartialEq)]
pub(super) struct ShivaFile {
    /// Its sounds and pad shakes, and the streams cued at its start.
    pub sounds: u32,
    pub streams: &'static [u32],
    particles: u32,
    scene: u32,
    camera: u32,
    /// The battles (labels, −1 their end) whose others opcode 52 leaves shown.
    pub crowds: u32,
    /// The motion sequences of the summoner, the aeon and the two bodies.
    sequences: [u32; 4],
    /// The bodies the effect brings: where it keeps each, its model.
    bodies: &'static [(usize, u16)],
    /// With a summoner, the first target; else the aeon comes alone.
    summoner: bool,
}

const SUMMONED: ShivaFile = ShivaFile {
    sounds: 0x1000_e2f0,
    streams: &[4, 5],
    particles: 0x1004_e330,
    scene: 0x1000_d1a0,
    camera: 0x1000_d3d0,
    crowds: 0x1000_dd70,
    sequences: [0x1010_a1fc, 0x1010_a1d8, 0x1010_a1b4, 0x1010_a194],
    bodies: &MODELS,
    summoner: true,
};
const FOE: ShivaFile = ShivaFile {
    sounds: 0x1000_d260,
    streams: &[3],
    particles: 0x1003_56c0,
    scene: 0x1000_c138,
    camera: 0x1000_c290,
    crowds: 0x1000_cb3c,
    sequences: [0, 0x100f_1558, 0x100f_1534, 0x100f_1514],
    bodies: &MODELS,
    summoner: false,
};
const SHORT: ShivaFile = ShivaFile {
    sounds: 0x1000_b0f0,
    streams: &[2, 3],
    particles: 0x1003_b940,
    scene: 0x1000_a230,
    camera: 0x1000_a308,
    crowds: 0,
    sequences: [0x100f_4070, 0x100f_404c, 0, 0x100f_402c],
    bodies: &[(CLOTH, 0x3013)],
    summoner: true,
};

pub(super) fn shiva_file(magic: u32) -> Option<&'static ShivaFile> {
    match magic {
        162 => Some(&SUMMONED),
        586 => Some(&FOE),
        598 => Some(&SHORT),
        _ => None,
    }
}

/// The two bodies the effect brings: the ice about Shiva, the cloth.
const MODELS: [(usize, u16); 2] = [(ICE, 0x3011), (CLOTH, 0x3013)];
/// The sheen's texture among the particles file's.
const SHEEN: u32 = 0xe;
/// The ice fragments: the particles file's first models.
const FRAGMENTS: u32 = 20;
/// How much of the frame's picture a fragment shows more than its own size.
const PICTURE_ROOM: f32 = 1.233_735;

/// The bodies, in the order of what the effect keeps of them.
const SUMMONER: usize = 0;
const AEON: usize = 1;
const ICE: usize = 2;
const CLOTH: usize = 3;

/// The parts the scene's functions come back to.
const RING: usize = 0;
const BURSTS: usize = 1;

/// The functions its timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShivaStep {
    /// The bodies' models read (10002d60), the bodies made (10002db0).
    Load,
    Bodies,
    /// The scene dimmed (10002e40; 0598's 100077f0 at once); the snow about the summoner (10002f10); the ring of ice before them (10002f90).
    Dim,
    DimAtOnce,
    Snow,
    Ring,
    /// Shiva above (100030d0), coming down (10003990, each frame), down (100039c0).
    Above,
    Down,
    Landed,
    /// The sheen on (10003820) and off (10003900).
    Sheen,
    SheenOff,
    /// The ice in fragments (10003b70), the fragments gone (10004120).
    Shatter,
    FragmentsOff,
    /// The three bursts and the cloth (10004150); the cloth over the scene (100047e0), drifting (100048a0, each frame).
    Bursts,
    ClothUp,
    ClothDrift,
    /// The cloth at the summoner's side (10004b60); the summoner's second weapon hidden (10004f30).
    ToSummoner,
    WeaponOff,
}

impl ShivaStep {
    /// 0162's.
    pub(super) fn of(addr: u32) -> Option<ShivaStep> {
        use ShivaStep::*;
        Some(match addr {
            0x1000_2d60 => Load,
            0x1000_2db0 => Bodies,
            0x1000_2e40 => Dim,
            0x1000_2f10 => Snow,
            0x1000_2f90 => Ring,
            0x1000_30d0 => Above,
            0x1000_3990 => Down,
            0x1000_39c0 => Landed,
            0x1000_3820 => Sheen,
            0x1000_3900 => SheenOff,
            0x1000_3b70 => Shatter,
            0x1000_4120 => FragmentsOff,
            0x1000_4150 => Bursts,
            0x1000_47e0 => ClothUp,
            0x1000_48a0 => ClothDrift,
            0x1000_4b60 => ToSummoner,
            0x1000_4f30 => WeaponOff,
            _ => return None,
        })
    }

    /// 0598's.
    pub(super) fn of_short(addr: u32) -> Option<ShivaStep> {
        use ShivaStep::*;
        Some(match addr {
            0x1000_77a0 => Bodies,
            0x1000_77f0 => DimAtOnce,
            0x1000_78c0 => Bursts,
            0x1000_7e30 => ClothUp,
            0x1000_7ef0 => ClothDrift,
            0x1000_81b0 => ToSummoner,
            0x1000_8580 => WeaponOff,
            _ => return None,
        })
    }

    /// 0586's.
    pub(super) fn of_foe(addr: u32) -> Option<ShivaStep> {
        use ShivaStep::*;
        Some(match addr {
            0x1000_29f0 => Load,
            0x1000_2a40 => Bodies,
            0x1000_2ad0 => Dim,
            0x1000_2ba0 => Ring,
            0x1000_2ce0 => Above,
            0x1000_35a0 => Down,
            0x1000_35d0 => Landed,
            0x1000_3430 => Sheen,
            0x1000_3510 => SheenOff,
            0x1000_3780 => Shatter,
            0x1000_3d30 => FragmentsOff,
            0x1000_3d60 => Bursts,
            _ => return None,
        })
    }
}

/// The sheen over the aeon and the ice about it (their body under it, the sheen: of 0x80): it comes up, stays, gives
/// way to the bodies.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sheen {
    stage: u8,
    left: i32,
    body: i32,
    sheen: i32,
}

impl Sheen {
    const COMES: i32 = 0xa0;
    const STAYS: i32 = 0x6e;
    const GOES: i32 = 0x20;

    fn step(&mut self) {
        if self.stage > 2 {
            return;
        }
        self.left -= 1;
        match self.stage {
            0 => {
                self.sheen = (Self::COMES - self.left) * 0x80 / Self::COMES;
                if self.left == 0 {
                    *self = Sheen { stage: 1, left: Self::STAYS, body: 0, sheen: 0x80 };
                }
            }
            1 => {
                if self.left == 0 {
                    self.left = Self::GOES;
                    self.stage = 2;
                }
            }
            _ => {
                self.body = (Self::GOES - self.left) * 0x80 / Self::GOES;
                self.sheen = self.left * 0x80 / Self::GOES;
                if self.left == 0 {
                    *self = Sheen { stage: 3, left: 0, body: 0x80, sheen: 0 };
                }
            }
        }
    }
}

/// A body the effect holds by a matrix of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Held {
    pub handle: u32,
    pub turn: [f32; 3],
    pub at: [f32; 4],
    pub matrix: Mat,
}

impl Held {
    pub(super) fn new(handle: u32) -> Held {
        Held { handle, turn: [0.0; 3], at: [0.0, 0.0, 0.0, 1.0], matrix: IDENTITY }
    }

    /// Its matrix made for this turn, at its place.
    pub(super) fn build(&mut self, api: &dyn super::sdk::EffectApi, turn: [f32; 3]) {
        self.matrix = held_body_matrix(api, self.handle, turn);
        self.matrix[12..16].copy_from_slice(&self.at);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShivaSummon {
    file: &'static ShivaFile,
    camera_script: Script,
    pub rig: CameraRig,
    motions: [MotionSeq; 4],
    held: [Held; 4],
    yaw: f32,
    /// The places 15 and 24 before the summoner.
    near: [f32; 4],
    far: [f32; 4],
    /// The ring's part, then the three bursts'.
    parts: [[usize; 3]; 2],
    sheen: Option<Sheen>,
    /// The turn of the light under the sheen; of the fragments' reflection.
    light_turn: [f32; 3],
    reflection_turn: [f32; 3],
    /// The fragments' place while they are there (a turn, a place), and where each one's corners lie in the picture.
    fragments: Option<([f32; 3], [f32; 4])>,
    pictures: Vec<Arc<[[f32; 2]]>>,
    /// The ice is broken: the bodies show under the sheen.
    broken: bool,
    /// The fragments left aside: Shiva stands turned to the side.
    aside: bool,
    /// The frames the cloth still sheds snow.
    snow: i32,
    ended: bool,
}

/// `at` moved by `v` turned by `yaw`.
pub(super) fn beside(at: [f32; 4], yaw: f32, v: [f32; 3]) -> [f32; 4] {
    let d = turned_by(yaw, [v[0], v[1], v[2], 1.0]);
    [at[0] + d[0], at[1] + d[1], at[2] + d[2], 1.0]
}

pub(super) fn lifted(at: [f32; 4], by: f32) -> [f32; 4] {
    [at[0], at[1] - by, at[2], at[3]]
}

/// FFXSamp0RotMatrix (0x8a8): `m` turned about Z, Y then X, about Z and X the other way than the engine's own turns.
fn samp0_turned(m: &Mat, a: [f32; 3]) -> Mat {
    rot_x(&rot_y(&rot_z(m, -a[2]), a[1]), -a[0])
}

impl Effect {
    /// 10004f70 with 100021d0 and 100029f0; 0586's 100043f0 with 10002170 and 10002750.
    pub(super) fn shiva_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(file) = shiva_file(self.magic) else { return };
        let fragments = if self.magic == 598 { 0 } else { FRAGMENTS };
        let pictures = (0..fragments).map(|n| self.fragment_picture(file, n)).collect();
        let f = t.frame.targets.clone();
        let aeon = f.attacker_handle;
        let first = if file.summoner { f.handle(0) } else { aeon };
        let Some(api) = h.api.as_deref_mut() else { return };
        let p = api.chr_position(first);
        let ground = [p[0], p[1], p[2], 1.0];
        let yaw = turned(api.chr_facing(first));
        let mut held = [first, aeon, 0, 0].map(Held::new);
        for body in &mut held[if file.summoner { SUMMONER } else { AEON }..=AEON] {
            body.at = ground;
            body.turn = [0.0, yaw, 0.0];
            body.build(api, body.turn);
            api.set_org(body.handle, Some(body.matrix));
        }
        api.set_visible(f.attacker, 1, 1);
        if !f.actor && f.attacker < 0x20 {
            api.set_visible(f.attacker, 2, 0);
        } else {
            api.hide_effect(aeon, true);
        }
        api.set_chr_effect_level(aeon, 0);
        let mut rig = CameraRig::start(api, f.actor);
        let mut seen = rot_y(&IDENTITY, yaw);
        seen[12..16].copy_from_slice(&ground);
        rig.set_local(seen);
        api.display_set(4);
        let still = MotionSeq { done: true, ..MotionSeq::default() };
        od.script = Script { pc: file.scene, ..Script::default() };
        od.sprites = Some(SpritePool::with_size(0x400));
        od.shiva = Some(Box::new(ShivaSummon {
            file,
            camera_script: Script { pc: file.camera, ..Script::default() },
            rig,
            motions: std::array::from_fn(|_| still.clone()),
            held,
            yaw,
            near: beside(ground, yaw, [0.0, 0.0, 15.0]),
            far: beside(ground, yaw, [0.0, 0.0, 24.0]),
            parts: [[usize::MAX; 3]; 2],
            sheen: None,
            light_turn: [0.0; 3],
            reflection_turn: [0.0; 3],
            fragments: None,
            pictures,
            broken: false,
            aside: false,
            snow: 0,
            ended: false,
        }));
        t.frame.tasks.add(1, Job::ShivaScene);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::ShivaParts);
    }

    /// 100014a0 with 100016a0: where the corners of fragment `n`'s triangles lie in the frame's picture: over the
    /// model's front, made square, with some room.
    fn fragment_picture(&self, file: &ShivaFile, n: u32) -> Arc<[[f32; 2]]> {
        let model = relocate::oef2_get(&self.space, file.particles, 4, n);
        let vertices = model.wrapping_add(self.space.u32(model + 8));
        let mut corners: Vec<[f32; 2]> = Vec::new();
        let mut left = i32::from(self.space.u16(model + 0x10) as i16);
        let mut packet = model.wrapping_add(self.space.u32(model + 4));
        while left > 0 {
            let count = self.space.u16(packet + 2) as i16;
            if self.space.u8(packet + 1) != 3 || count <= 0 {
                log::error!("GAP: effect {}: fragment {n} has a packet that is no lit triangles", self.magic);
                break;
            }
            for k in 0..count as u32 * 3 {
                let record = packet + 0x10 + k / 3 * 0x28;
                let v = vertices + 6 * u32::from(self.space.u16(record + 0xc + 2 * (k % 3)));
                corners.push([0, 2].map(|o| f32::from(self.space.u16(v + o) as i16)));
            }
            left -= i32::from(count);
            packet += 0x10 + count as u32 * 0x28;
        }
        let [mut low, mut high] = [[20000.0f32; 2], [-20000.0f32; 2]];
        for c in &corners {
            for k in 0..2 {
                low[k] = low[k].min(c[k]);
                high[k] = high[k].max(c[k]);
            }
        }
        let (w, ht) = (high[0] - low[0], high[1] - low[1]);
        let mut size = ht;
        if w <= ht {
            low[0] -= (ht - w) * 0.5;
        } else {
            low[1] -= (w - ht) * 0.5;
            size = w;
        }
        let size = size * PICTURE_ROOM;
        corners.iter().map(|c| [(c[0] - low[0]) / size, (c[1] - low[1]) / size]).collect()
    }

    /// 10002030, 0586's 10001fe0 (kind 1): both timelines; while the scene's goes on the bodies at their held places,
    /// the motions and the camera. 0586's end brings the light back at once and lets everything go.
    pub(super) fn shiva_scene(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        if let Some(pool) = od.sprites.as_mut() {
            pool.param_flags = 0x0080_0000;
        }
        let ended = self.step_overdrive_script(t, &mut od, h);
        let swap = |od: &mut OverdriveState| {
            if let Some(s) = od.shiva.as_mut() {
                std::mem::swap(&mut od.script, &mut s.camera_script);
            }
        };
        swap(&mut od);
        self.step_overdrive_script(t, &mut od, h);
        swap(&mut od);
        let mut end = TaskEnd::Keep;
        if let Some(mut s) = od.shiva.take() {
            if ended {
                s.ended = true;
                end = TaskEnd::Free;
                if !s.file.summoner {
                    self.add_light(t, 0.5, 1.0, 1, 0);
                    self.shiva_let_go(&mut s, t, &mut od, h);
                }
            } else {
                for body in &mut s.held {
                    body.matrix[12..16].copy_from_slice(&body.at);
                }
                for m in &mut s.motions {
                    self.step_motion_list(t, m, h);
                }
                self.rig_step(&mut s.rig, h);
            }
            // (The engine reads the matrices where they are.)
            if let Some(api) = h.api.as_deref_mut() {
                for body in s.held.iter().filter(|b| b.handle != 0) {
                    move_held(api, body.handle, body.matrix);
                }
            }
            od.shiva = Some(s);
        }
        t.overdrive = Some(od);
        end
    }

    /// 10002190 (kind 2): the parts; with none left and the scene over, the effect is done.
    pub(super) fn shiva_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| e.toolkit_callback(f, h, i, c));
        t.frame = frame;
        let ended = t.overdrive.as_ref().and_then(|od| od.shiva.as_ref()).is_none_or(|s| s.ended);
        if none
            && ended
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        TaskEnd::Keep
    }

    /// 10001260's call of 10002a80 (0162's stop).
    pub(super) fn shiva_stop(&mut self, t: &mut Toolkit, h: &mut Host) {
        let Some(mut od) = t.overdrive.take() else { return };
        if let Some(mut s) = od.shiva.take() {
            if s.file.summoner {
                self.shiva_let_go(&mut s, t, &mut od, h);
            }
            od.shiva = Some(s);
        }
        t.overdrive = Some(od);
    }

    /// 10002a80 / 100027e0: the effect's bodies gone, the others where they stand on their own again, shown, their
    /// motions ended; the focus, the blur and the summoner's weapon as they were; the sprites and fragments gone.
    fn shiva_let_go(&mut self, s: &mut ShivaSummon, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let f = &t.frame.targets;
        let first = f.slots.first().copied().unwrap_or(0xff);
        let slots = [(SUMMONER, first), (AEON, f.attacker)];
        let slotted = |slot: u8| !f.actor && slot < 0x20;
        if let Some(api) = h.api.as_deref_mut() {
            for (n, &(k, _)) in s.file.bodies.iter().enumerate() {
                let body = &mut s.held[k];
                if std::mem::take(&mut body.handle) != 0 {
                    api.free_effect_body(f.handle(n as i32 + 1));
                }
            }
            for (k, slot) in slots.into_iter().skip(usize::from(!s.file.summoner)) {
                let handle = s.held[k].handle;
                if slotted(slot) {
                    let p = api.chr_position(handle);
                    api.set_place(slot, [p[0], p[1], p[2], 1.0]);
                }
                api.set_org(handle, None);
                if !s.motions[k].done {
                    api.end_motion(slot, 0);
                }
                s.motions[k].done = true;
                if slotted(slot) {
                    api.set_visible(slot, 2, 1);
                } else {
                    api.hide_effect(handle, false);
                }
            }
            let aeon = s.held[AEON].handle;
            api.set_calc_norm(aeon, false);
            api.set_chr_effect_level(aeon, 1);
            let monster = (0x14..0x1c).contains(&f.attacker);
            for other in api.battle_list(if monster { 9 } else { 0xb }) {
                api.set_visible(other, 2, 1);
            }
            api.set_focus(0, 0);
            api.set_focus(1, 0);
            api.blur(0);
            let weapon = api.weapon_handle(first, 1);
            if weapon != 0 {
                api.hide_effect(weapon, false);
            }
        }
        s.sheen = None;
        s.fragments = None;
        if let Some(pool) = od.sprites.take() {
            self.release_sprite_pool(&pool);
        }
        for n in 0..s.pictures.len() as u32 {
            let object = relocate::oef2_get(&self.space, s.file.particles, 4, n);
            for ref_index in 0..3 {
                self.render.push(RenderCall::Destroy { object, ref_index });
            }
        }
    }

    /// Part record `record` (100096a0), turned as the bodies are.
    fn shiva_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        record: u32,
        scale: f32,
        at: [f32; 4],
        yaw: f32,
    ) -> usize {
        let mut p = self.start_sdk_part(h, record, scale, 0, None);
        p.offset = at;
        p.turn[1] = yaw;
        t.frame.parts.push(p);
        let i = t.frame.parts.len() - 1;
        t.frame.list_part(i);
        i
    }

    /// One of the functions its timelines call.
    pub(super) fn shiva_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: ShivaStep,
    ) {
        let Some(mut s) = od.shiva.take() else { return };
        let yaw = s.yaw;
        match step {
            // (The bodies' models are read as they are made.)
            ShivaStep::Load => log::trace!("effect {}: models {:x?} asked for", self.magic, s.file.bodies),
            ShivaStep::Bodies => {
                let f = &mut t.frame.targets;
                f.slots.resize(1 + s.file.bodies.len(), 0xff);
                if let Some(api) = h.api.as_deref_mut() {
                    for (k, &(body, model)) in s.file.bodies.iter().enumerate() {
                        let handle = api.effect_body(model);
                        let own = 0x20 + k as u8;
                        f.slots[k + 1] = own;
                        f.own.push((own, handle));
                        s.held[body].handle = handle;
                    }
                }
            }
            ShivaStep::Dim | ShivaStep::DimAtOnce => {
                self.add_light(t, 1.0, 0.5, if step == ShivaStep::Dim { 0x1e } else { 1 }, 0);
                add_blur(&mut t.frame, od, [0, 100, 0, 0x96]);
                Self::shiva_focus(h, [0x1_0000, 0x8000]);
            }
            ShivaStep::Snow => {
                self.shiva_part(t, h, 1, 0.15, lifted(s.held[SUMMONER].at, 0.5), yaw);
            }
            ShivaStep::Ring => {
                s.parts[RING][0] = self.shiva_part(t, h, 3, 0.12, lifted(s.near, 1.0), yaw);
                add_blur(&mut t.frame, od, [0, 0x50, 0x14, 0x3c]);
                od.shakes.push(super::overdrives::Shake {
                    x: [1.0, 1.0, 0.0],
                    y: [4.0, 4.0, 0.0],
                    t: 0.0,
                    step: 0.025,
                    delay: 0x14,
                    frames: 0x28,
                    flags: 3,
                });
                t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
            }
            ShivaStep::Above => {
                self.shiva_part(t, h, 2, 0.2, lifted(s.far, 120.0), yaw);
                s.held[AEON].at = lifted(s.far, 100.0);
                (s.held[ICE].turn, s.held[ICE].at) = (s.held[AEON].turn, s.held[AEON].at);
                if let Some(api) = h.api.as_deref_mut() {
                    let body = &mut s.held[ICE];
                    body.build(api, body.turn);
                    api.set_org(body.handle, Some(body.matrix));
                }
            }
            ShivaStep::Down => {
                s.held[AEON].at[1] += 0.5;
                s.held[ICE].at[1] = s.held[AEON].at[1];
            }
            ShivaStep::Landed => {
                s.held[AEON].at[1] = s.far[1];
                s.held[ICE].at[1] = s.far[1];
            }
            ShivaStep::Sheen => {
                s.sheen = Some(Sheen { stage: 0, left: Sheen::COMES, body: 0, sheen: 0 });
                s.light_turn = [f32::from_bits(0xbf71_463b), 0.0, f32::from_bits(0x3fc9_0fdb)];
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_calc_norm(s.held[AEON].handle, true);
                    api.set_calc_norm(s.held[ICE].handle, true);
                }
                t.frame.tasks.add(0, Job::ShivaSheen);
            }
            // (The bodies' PS2 texture places go back as well: nothing the remaster draws reads them.)
            ShivaStep::SheenOff => s.sheen = None,
            ShivaStep::Shatter => self.shiva_shatter(t, &mut s, h),
            ShivaStep::FragmentsOff => s.fragments = None,
            ShivaStep::Bursts => self.shiva_bursts(t, od, &mut s, h),
            ShivaStep::ClothUp => {
                s.held[CLOTH].at[1] -= 30.0;
                for i in s.parts[BURSTS] {
                    self.free_sdk_part(&mut t.frame, h, i);
                }
                s.snow = 0x14;
                Self::shiva_focus(h, [0x1_0000, 0x8000]);
            }
            ShivaStep::ClothDrift => self.shiva_cloth_drift(od, &mut s, h),
            ShivaStep::ToSummoner => {
                let turn = wrap(s.held[SUMMONER].turn[1] + FRAC_PI_4);
                s.held[SUMMONER].turn[1] = turn;
                s.held[SUMMONER].at = beside(s.held[SUMMONER].at, yaw, [25.0, 0.0, 15.0]);
                (s.held[CLOTH].turn, s.held[CLOTH].at) = (s.held[SUMMONER].turn, s.held[SUMMONER].at);
                if let Some(api) = h.api.as_deref() {
                    for k in [SUMMONER, CLOTH] {
                        let body = &mut s.held[k];
                        body.build(api, body.turn);
                    }
                }
                self.add_light(t, 0.5, 1.0, 0x1e, 0x55);
            }
            ShivaStep::WeaponOff => {
                let slot = t.frame.targets.slots.first().copied().unwrap_or(0xff);
                if let Some(api) = h.api.as_deref_mut() {
                    let weapon = api.weapon_handle(slot, 1);
                    if weapon != 0 {
                        api.hide_effect(weapon, true);
                    }
                }
            }
        }
        od.shiva = Some(s);
    }

    pub(super) fn shiva_focus(h: &mut Host, to: [i32; 2]) {
        if let Some(api) = h.api.as_deref_mut() {
            api.set_focus(0, to[0]);
            api.set_focus(1, to[1]);
        }
    }

    /// 10003b70: the ring gone, the fragments where Shiva stands; at random she and the ice are turned to the side.
    fn shiva_shatter(&mut self, t: &mut Toolkit, s: &mut ShivaSummon, h: &mut Host) {
        self.free_sdk_part(&mut t.frame, h, s.parts[RING][0]);
        let aeon = s.held[AEON];
        s.fragments = Some((aeon.turn, beside(aeon.at, aeon.turn[1], [0.0, -16.0, -2.0])));
        s.reflection_turn = [-0.75, 1.0, 0.0];
        s.light_turn = [0.0, f32::from_bits(0x3f20_d97c), 0.0];
        Self::shiva_focus(h, [0x5_0000, 0x5_0000]);
        let Some(api) = h.api.as_deref_mut() else { return };
        s.aside = api.effect_random() & 1 != 0;
        if s.aside {
            let turn = [aeon.turn[0], wrap(aeon.turn[1] - f32::from_bits(0x3f8c_be4c)), aeon.turn[2]];
            let at = beside(aeon.at, wrap(aeon.turn[1] - f32::from_bits(0x3fc9_0fdb)), [0.0, 0.6, 1.5]);
            for k in [AEON, ICE] {
                s.held[k].at = at;
                s.held[k].build(api, turn);
            }
        }
        t.frame.tasks.add(0, Job::ShivaFragments);
        s.broken = true;
    }

    /// 10004150: three bursts before the place, Shiva as she was, the cloth on her, a white flash and a zoom.
    fn shiva_bursts(&mut self, t: &mut Toolkit, od: &mut OverdriveState, s: &mut ShivaSummon, h: &mut Host) {
        let at = lifted(s.near, 15.0);
        for (k, (scale, turn, side)) in
            [(0.0007, 0.0, 0.0), (0.000_525, FRAC_PI_4, 15.0), (0.000_35, -FRAC_PI_4, -15.0)]
                .into_iter()
                .enumerate()
        {
            let i = self.shiva_part(t, h, 0, scale, at, if k == 0 { s.yaw } else { wrap(s.yaw + turn) });
            t.frame.parts[i].turn[2] = turn;
            t.frame.parts[i].origin[0] = side;
            s.parts[BURSTS][k] = i;
        }
        if let Some(api) = h.api.as_deref_mut() {
            let aeon = &mut s.held[AEON];
            if s.aside || self.magic == 598 {
                aeon.at = s.far;
                aeon.build(api, aeon.turn);
            }
            let (turn, at) = (aeon.turn, aeon.at);
            let cloth = &mut s.held[CLOTH];
            (cloth.turn, cloth.at) = (turn, at);
            cloth.build(api, turn);
            api.set_org(cloth.handle, Some(cloth.matrix));
            api.set_calc_norm(cloth.handle, true);
        }
        add_fade(t, od, fade([0x80; 4], [0x80, 0x80, 0x80, 0], 0, 0x18, 0));
        od.zoom = Some(Zoom {
            colour: [0x80, 0x80, 0x80, 0x30],
            curve: [0.0, 0.05, 0.0],
            frames: 0x32,
            left: 0x32,
            fades: 8,
            delay: 0,
            size: [0; 2],
            about: Some(About::Camera),
        });
        t.frame.tasks.add(0, Job::PullZoom);
        Self::shiva_focus(h, [0, 0]);
    }

    /// 100048a0: the cloth drifts to the side; for its first frames it sheds snow.
    fn shiva_cloth_drift(&mut self, od: &mut OverdriveState, s: &mut ShivaSummon, h: &mut Host) {
        s.held[CLOTH].at = beside(s.held[CLOTH].at, s.yaw, [1.0, 0.0, 0.0]);
        if s.snow <= 0 {
            return;
        }
        s.snow -= 1;
        let shape = self.space.u32(self.space.u32(self.group + 0x18) + 0xc);
        let Some(mut pool) = od.sprites.take() else { return };
        for _ in 0..2 {
            let Some(i) = pool.take() else { break };
            let mut p = pool.sprites[i];
            p.frame = -1;
            p.shape = shape;
            p.animating = true;
            p.frame_time = 0x200;
            let element = (h.crt.rand() % 0x65 + 3) as u32;
            let at = h.api.as_deref().and_then(|a| a.element_place(s.held[CLOTH].handle, element));
            let at = at.unwrap_or_else(|| {
                log::error!("GAP: effect {}: element {element} of the cloth is not placed yet", self.magic);
                [0.0; 3]
            });
            for c in 0..3 {
                p.position[c] = at[c] + self.reel_random(h, 5.0);
            }
            p.position[3] = 1.0;
            p.velocity = std::array::from_fn(|_| self.reel_random(h, 0.25));
            p.angle = self.reel_random(h, PI);
            p.acceleration = [0.0, 0.01, 0.0];
            p.damping = 1.0;
            p.scale = (self.reel_unit(h, 0.8) + 0.8) * 0.02;
            p.life = 0x20;
            p.fade_frames = 0x10;
            p.faded = -0x10;
            p.colour_to[3] = 0;
            p.delay = 0;
            pool.sprites[i] = p;
        }
        od.sprites = Some(pool);
    }

    /// 100033c0 (kind 0): the sheen over the aeon and the ice, both drawn by the effect alone; with the ice broken their own models
    /// under it, before that only the aeon's depth.
    pub(super) fn shiva_sheen(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(s) = t.overdrive.as_mut().and_then(|od| od.shiva.as_mut()) else { return TaskEnd::Free };
        let Some(sheen) = s.sheen.as_mut() else { return TaskEnd::Free };
        s.light_turn[1] = wrap(s.light_turn[1] + f32::from_bits(0x3d80_adfd));
        let turn = |m: &Mat, a: [f32; 3]| rot_y(&rot_x(&rot_z(m, a[2]), a[0]), a[1]);
        let texture_turn = turn(&IDENTITY, s.light_turn);
        sheen.step();
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        let mut colours = [0.0; 16];
        let mut directions = [0.0; 16];
        for i in 0..4 {
            let c = api.light_colour(i as i32);
            colours[i * 4..i * 4 + 4].copy_from_slice(&[c[0] * 2.0, c[1] * 2.0, c[2] * 2.0, c[3]]);
            // (The last row is the third light's again.)
            let d = api.light_dir(i.min(2) as i32);
            directions[i * 4..i * 4 + 4].copy_from_slice(&[d[0], -d[1], d[2], d[3]]);
        }
        let words = relocate::oef2_get(&self.space, s.file.particles, 2, SHEEN);
        let texture = super::vfx::Texture::from_words(self.space.u32(words), self.space.u32(words + 4));
        let alpha = (sheen.body as f32 * 0.007_812_5).clamp(1e-5, 1.0);
        for body in [&s.held[AEON], &s.held[ICE]] {
            let Some(key) = api.body_key(body.handle) else { continue };
            let mut lights = mul(&directions, &turn(&IDENTITY, body.turn));
            lights[12..16].fill(0.0);
            api.drawn_by_effects(body.handle);
            // 0xd08 (63b9e0): its materials cut nothing out by their alpha from here on.
            api.set_bone_param(body.handle, "AlphaThreshold", [0.0; 4]);
            if s.broken {
                self.render.extend(own_draw(api, body.handle, key, alpha, false));
            }
            self.render.push(RenderCall::Specular(Box::new(SpecularDraw {
                last: false,
                body: key,
                mode: 5,
                texture,
                parameters: SpecularParameters {
                    lit: Some(SpecularLit { directions: lights, colours, alpha }),
                    ..SpecularParameters::still(
                        texture_turn,
                        [1.0, 1.0, 1.0, sheen.sheen as f32 * 0.007_812_5],
                        [0.0; 4],
                    )
                },
            })));
        }
        if !s.broken
            && let Some(key) = api.body_key(s.held[AEON].handle)
        {
            self.render.extend(own_draw(api, s.held[AEON].handle, key, alpha, true));
        }
        TaskEnd::Keep
    }

    /// 100039e0 (kind 0) with 10001a80: the fragments over a copy of the frame, their reflection turning.
    pub(super) fn shiva_fragments(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(s) = t.overdrive.as_mut().and_then(|od| od.shiva.as_mut()) else { return TaskEnd::Free };
        let Some((turn, at)) = s.fragments else { return TaskEnd::Free };
        s.reflection_turn[1] = wrap(s.reflection_turn[1] + f32::from_bits(0x3c80_adfd));
        let mut size = IDENTITY;
        (size[0], size[5], size[10]) = (0.002, 0.002, 0.002);
        let mut world = samp0_turned(&size, turn);
        world[12..16].copy_from_slice(&at);
        let matrix = mul(&h.view, &world);
        self.render.push(RenderCall::Sync);
        self.render.push(RenderCall::CopyFrame);
        let reflection = mul(&samp0_turned(&IDENTITY, s.reflection_turn), &rot_y(&IDENTITY, s.yaw));
        for (n, picture) in s.pictures.iter().enumerate() {
            self.render.push(RenderCall::Environment(Box::new(EnvironmentDraw {
                model: relocate::oef2_get(&self.space, s.file.particles, 4, n as u32),
                matrix,
                picture: picture.clone(),
                own: 80.0,
                reflection: 32.0,
                turn: reflection,
            })));
        }
        TaskEnd::Keep
    }
}

/// The body's own model where it stands, drawn by the effect.
fn own_draw(
    api: &dyn super::sdk::EffectApi,
    handle: u32,
    body: usize,
    alpha: f32,
    depth_only: bool,
) -> Option<RenderCall> {
    let mut matrix = api.chr_root(handle)?;
    for v in matrix.iter_mut().enumerate().filter(|(i, _)| i % 4 != 3 && *i < 12).map(|(_, v)| v) {
        *v *= 1000.0;
    }
    Some(RenderCall::BodyCopy(Box::new(BodyCopyDraw {
        body,
        thing: 0,
        matrix,
        alpha,
        depth_only,
        parts: false,
        cut: None,
    })))
}

impl OverdriveState {
    /// Shiva's timelines' motion opcodes: one of the four sequences.
    pub(super) fn shiva_motions(&mut self, sequence: u32, m: MotionSeq) {
        let Some(s) = self.shiva.as_mut() else { return };
        match s.file.sequences.iter().position(|&a| a == sequence) {
            Some(k) => s.motions[k] = m,
            None => log::error!("GAP: no body has the motion sequence {sequence:#x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheen_comes_and_goes() {
        let mut s = Sheen { stage: 0, left: Sheen::COMES, body: 0, sheen: 0 };
        let mut at = |frames: i32| {
            (0..frames).for_each(|_| s.step());
            (s.stage, s.body, s.sheen)
        };
        assert_eq!(at(80), (0, 0, 0x40));
        assert_eq!(at(80), (1, 0, 0x80));
        assert_eq!(at(0x6e), (2, 0, 0x80));
        assert_eq!(at(0x10), (2, 0x40, 0x40));
        assert_eq!(at(0x20), (3, 0x80, 0));
    }

    #[test]
    fn the_short_file_loads() {
        super::super::overdrives::short_file_loads(598, SHORT.scene, SHORT.camera, &[0], |f| {
            ShivaStep::of_short(f).is_some()
        });
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, of) in [(162, ShivaStep::of as fn(u32) -> _), (586, ShivaStep::of_foe)] {
            let file = shiva_file(magic).unwrap();
            let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = e.space.u32(e.group + 0x10);
            assert!((0..4).all(|k| e.space.u32(list + 4 * k) != 0), "{magic}");
            // Every fragment's corners lie in the picture.
            for n in 0..FRAGMENTS {
                let p = e.fragment_picture(file, n);
                assert!(!p.is_empty() && p.len() <= 0x600 / 0x10, "{magic}: fragment {n}: {}", p.len());
                assert!(p.iter().flatten().all(|v| (0.0..=1.0).contains(v)), "{magic}: fragment {n}");
            }
            // Every function of both timelines is known.
            for (script, words) in [(file.scene, 0x1e0), (file.camera, 0x230)] {
                for at in (script..script + words).step_by(4) {
                    let f = e.space.u32(at + 4);
                    if matches!(e.space.u32(at), 7 | 9) && (0x1000_1001..0x1000_a000).contains(&f) {
                        assert!(of(f).is_some(), "{magic}: {f:#x}");
                    }
                }
            }
        }
    }
}
