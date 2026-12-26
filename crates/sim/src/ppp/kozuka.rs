//! Yojimbo's Kozuka (0431): he draws his knives, a sheen turns over what he holds, and three knives strike the target
//! where its skin faces him: a burst at each place, that goes with the body from then on. Decompile:
//! work/decomp/magic0431.
//!
//! The file also draws the three knives stuck in the skin, from the PS2 copy of their model (100035a0, 0x8dc). The
//! remaster's function for a copy without the flag 0x40 (op_md_chara_path3 a6cf10) works out its lights and draws
//! nothing, so no knife is seen in the target; only where they stick matters, for the bursts.

use super::battle_magic::{Callback, Job, Toolkit, element_point};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{MotionSeq, OverdriveState, turned};
use super::relocate;
use super::sdk::{EffectApi, TaskEnd, vibration_bytes};
use super::timeline::Script;
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x, rot_y};
use crate::chr::solid::Standing;

/// Its tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KozukaJob {
    /// 10001690 (kind 1): the timeline, both motions; at the end its bodies let go.
    Timeline,
    /// 10003030 (kind 0): the sheen over what he holds.
    Sheen,
    /// 10001720 (kind 2): the parts, the end.
    Parts,
}

/// Its timeline's functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KozukaStep {
    /// 100031b0.
    Draws,
    /// 10004220.
    Throws,
    /// 10003ef0.
    Strikes,
    /// 10004360: the stuck knives no more drawn.
    Gone,
}

impl KozukaStep {
    pub fn of(function: u32) -> Option<KozukaStep> {
        Some(match function {
            0x1000_31b0 => KozukaStep::Draws,
            0x1000_4220 => KozukaStep::Throws,
            0x1000_3ef0 => KozukaStep::Strikes,
            0x1000_4360 => KozukaStep::Gone,
            _ => return None,
        })
    }
}

/// Where a knife sticks: in a triangle of the body's skin, under the bone of its part.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    /// None: the corners are in the body's own space already.
    bone: Option<u16>,
    corners: [[f32; 4]; 3],
}

/// What it keeps: where he stands and how he is turned; what he holds, with its motions and how far its sheen is turned;
/// where the knives strike; whether the sheen is on; whether the timeline is over.
#[derive(Debug, Clone, PartialEq)]
pub struct Kozuka {
    ground: [f32; 4],
    facing: f32,
    held: MotionSeq,
    turned: f32,
    places: Vec<Place>,
    sheen: bool,
    ended: bool,
}

const SCRIPT: u32 = 0x1000_a080;
/// The motions' lists; the name the timeline has for those of what he holds; the bursts' sounds.
const HELD_MOTIONS: u32 = 0x1008_ca10;
const SOUNDS: u32 = 0x1000_a028;
/// The models of what he holds and of a thrown knife, the slots its bodies take.
const HELD: u16 = 0x3019;
const KNIFE: u16 = 0x301f;
const SLOTS: [(u8, u16); 4] = [(0x20, HELD), (0x21, KNIFE), (0x22, KNIFE), (0x23, KNIFE)];
/// The sheen's texture (kind 2), the page it is looked up on, how far it turns a frame.
const SHEEN_TEXTURE: u32 = 5;
const SHEEN_PAGE: u32 = 0x3521;
const SHEEN_TURNS: f32 = f32::from_bits(0x3d80_adfd);
/// The element his throw comes from, and where of it.
const HAND: u32 = 0x73;
const FROM_HAND: [f32; 4] = [-30.0, 0.0, 0.0, 1.0];
/// The option points: his hand's and the target's middle, the target's when its skin has no place for them.
const HIS_POINT: u32 = 6;
const TARGETS_POINT: u32 = 0x10;
const TARGETS_OTHER_POINT: u32 = 0x11;
/// How far aside a knife comes to stand by chance, and how far about its own length.
const ASIDE: f32 = f32::from_bits(0x3dc1_04fb);
const PI: f32 = std::f32::consts::PI;

fn wrapped(v: f32) -> f32 {
    if v <= PI { if v < -PI { v + std::f32::consts::TAU } else { v } } else { v - std::f32::consts::TAU }
}

/// The angles of a way: its pitch and the facing's angle.
fn angles(v: [f32; 3]) -> [f32; 2] {
    let along = (f64::from(v[2] * v[2] + v[0] * v[0])).sqrt();
    let pitch = f64::from(v[1]).atan2(along) as f32;
    [pitch, turned(f64::from(v[2]).atan2(f64::from(v[0])) as f32)]
}

/// A part's bone's matrix with its place in the thousandths its vertices have.
fn in_thousandths(mut m: Mat) -> Mat {
    m[12..15].iter_mut().for_each(|v| *v *= 1000.0);
    m
}

/// What a triangle must be to be struck (10001ee0).
#[derive(Debug, Clone, Copy)]
struct Wanted {
    /// How near the point its middle is.
    near: f32,
    /// Not in the lowest tenth of the body.
    off_the_ground: bool,
    /// Turned to where he stands.
    facing: bool,
    /// Its front seen from there.
    front: bool,
}

/// One rule after another until a body has three triangles for it (100023a0).
const RULES: [Wanted; 5] = [
    Wanted { near: 10.0, off_the_ground: true, facing: true, front: true },
    Wanted { near: 10.0, off_the_ground: false, facing: true, front: true },
    Wanted { near: 10.0, off_the_ground: false, facing: false, front: true },
    Wanted { near: 1000.0, off_the_ground: false, facing: false, front: true },
    Wanted { near: 1000.0, off_the_ground: false, facing: false, front: false },
];

/// The triangles of the skin a knife may strike, seen from where he stands by `view`, near `point`. `bones` are the shown
/// parts'.
fn strikable(mesh: &Standing, bones: &[u16], view: &Mat, point: [f32; 3]) -> Vec<Place> {
    let mut seen: Vec<Vec<[f32; 3]>> = Vec::new();
    let (mut least, mut most) = ([20000.0f32; 3], [-20000.0f32; 3]);
    let mut all = 0;
    for part in &mesh.parts {
        let m = mul(view, &in_thousandths(part.bone));
        let places: Vec<[f32; 3]> = part
            .vertices
            .iter()
            .map(|v| {
                let p = apply4(&m, *v);
                let k = 1.0 / p[3];
                [p[0] * k, p[1] * k, p[2] * k]
            })
            .collect();
        for v in part.runs.iter().flatten().flat_map(|t| t.vertices) {
            let Some(p) = places.get(usize::from(v)) else { continue };
            for c in 0..3 {
                least[c] = least[c].min(p[c]);
                most[c] = most[c].max(p[c]);
            }
        }
        all += part.runs.iter().map(Vec::len).sum::<usize>();
        seen.push(places);
    }
    let mut found = Vec::new();
    if all < 3 {
        // (Too few to be asked about at all.)
        return found;
    }
    for rule in RULES {
        found.clear();
        let tall = (most[1] - least[1]) * if rule.off_the_ground { 0.9 } else { 1.0 };
        for ((part, places), &bone) in mesh.parts.iter().zip(&seen).zip(bones) {
            for t in part.runs.iter().flatten() {
                let corner = |k: usize| places.get(usize::from(t.vertices[k])).copied();
                let (Some(a), Some(b), Some(c)) = (corner(0), corner(1), corner(2)) else { continue };
                if struck(rule, [a, b, c], point, tall + least[1]) {
                    let corners = t
                        .vertices
                        .map(|v| part.vertices.get(usize::from(v)).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]));
                    found.push(Place { bone: Some(bone), corners });
                }
            }
        }
        if 2 < found.len() {
            break;
        }
    }
    found
}

fn struck(rule: Wanted, [a, b, c]: [[f32; 3]; 3], point: [f32; 3], lowest: f32) -> bool {
    if rule.front && 0.0 <= (c[1] - a[1]) * (b[0] - a[0]) - (c[0] - a[0]) * (b[1] - a[1]) {
        return false;
    }
    let middle = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0);
    let [x, y, z] = [0, 1, 2].map(|k| point[k] - middle[k]);
    if rule.near < f64::from(y * y + x * x + z * z).sqrt() as f32 {
        return false;
    }
    let out = [
        (c[2] - a[2]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[2] - a[2]),
        (c[0] - a[0]) * (b[2] - a[2]) - (c[2] - a[2]) * (b[0] - a[0]),
        (c[1] - a[1]) * (b[0] - a[0]) - (c[0] - a[0]) * (b[1] - a[1]),
    ];
    let n = super::rcef::vu0_normalize([out[0], out[1], out[2], 1.0]).map(|v| v * 1000.0);
    let [pitch, yaw] = angles([n[0], n[1], n[2]]);
    let (fifth, two_fifths) = (f32::from_bits(0x3f20_d97c), f32::from_bits(0x3fa0_d97c));
    let faces = yaw <= fifth && -two_fifths <= yaw && pitch <= two_fifths && -two_fifths <= pitch;
    (!rule.facing || faces) && middle[1] <= lowest
}

impl Kozuka {
    /// Where place `k` is now: the middle of its triangle as the body stands.
    fn place(&self, api: &dyn EffectApi, body: u32, k: usize) -> Option<[f32; 4]> {
        let p = self.places.get(k)?;
        let bone = match p.bone {
            Some(b) => in_thousandths(api.element_raw(body, u32::from(b))?),
            None => IDENTITY,
        };
        let m = mul(&api.chr_root(body)?, &bone);
        let [a, b, c] = p.corners;
        let middle = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0);
        let at = apply4(&m, [middle[0], middle[1], middle[2], a[3]]);
        Some([at[0], at[1], at[2], 1.0])
    }
}

impl Effect {
    /// 10004390 (the toolkit's start before it).
    pub(super) fn kozuka_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let mut held = motions(t, 0);
        held.done = true;
        let mut k = Kozuka {
            ground: [0.0, 0.0, 0.0, 1.0],
            facing: 0.0,
            held,
            turned: 0.0,
            places: Vec::new(),
            sheen: false,
            ended: false,
        };
        if let Some(api) = h.api.as_deref_mut() {
            let [x, y, z] = api.chr_position(handle);
            k.ground = [x, y, z, 1.0];
            k.facing = turned(api.chr_facing(handle));
            api.display_set(4);
        }
        od.kozuka = Some(Box::new(k));
        od.motions.done = true;
        od.script = Script { pc: SCRIPT, ..Script::default() };
        t.frame.tasks.add(1, Job::Kozuka(KozukaJob::Timeline));
        t.frame.tasks.add(2, Job::Kozuka(KozukaJob::Parts));
    }

    pub(super) fn kozuka_job(&mut self, t: &mut Toolkit, h: &mut Host, job: KozukaJob) -> TaskEnd {
        match job {
            KozukaJob::Timeline => self.kozuka_timeline(t, h),
            KozukaJob::Sheen => self.kozuka_sheen(t, h),
            KozukaJob::Parts => self.kozuka_parts(t, h),
        }
    }

    fn kozuka_timeline(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let ended = self.step_overdrive_script(t, &mut od, h);
        let moved = self.step_motions(t, &mut od, h);
        let mut over = false;
        if let Some(mut k) = od.kozuka.take() {
            // (The end does not ask after these.)
            self.step_motion_list(t, &mut k.held, h);
            over = ended && moved;
            if over {
                k.ended = true;
                if let Some(api) = h.api.as_deref_mut() {
                    for (_, handle) in std::mem::take(&mut t.frame.targets.own) {
                        api.free_effect_body(handle);
                    }
                }
            }
            od.kozuka = Some(k);
        }
        t.overdrive = Some(od);
        if over { TaskEnd::Free } else { TaskEnd::Keep }
    }

    fn kozuka_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(k) = od.kozuka.take() else { return TaskEnd::Free };
        let body = t.frame.targets.handle(0);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| {
            if c != Callback::KnifeStrikes {
                return e.toolkit_callback(f, h, i, c);
            }
            // 10003d30, once: the burst where the knife has struck, the pad's vibration.
            let part = &mut f.parts[i];
            part.each_frame = None;
            let table = relocate::oef2_get(&e.space, e.layout.oef2, 9, 0);
            let Some(api) = h.api.as_deref_mut() else { return };
            match k.place(api, body, part.value as usize) {
                Some(at) => part.offset = at,
                None => log::error!("GAP: effect 431: the body struck has no matrices yet"),
            }
            api.vibration(7, 1, vibration_bytes(&e.space, table, 1));
        });
        t.frame = frame;
        if none
            && k.ended
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        od.kozuka = Some(k);
        t.overdrive = Some(od);
        TaskEnd::Keep
    }

    /// 10003030: a specular slot over what he holds (100014d0), its matrix turning about with him.
    fn kozuka_sheen(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let (him, held) = (t.frame.targets.attacker_handle, t.frame.targets.handle(1));
        let Some(k) = t.overdrive.as_mut().and_then(|od| od.kozuka.as_mut()) else { return TaskEnd::Free };
        if !k.sheen {
            return TaskEnd::Free;
        }
        k.turned = wrapped(k.turned + SHEEN_TURNS);
        let Some(api) = h.api.as_deref() else { return TaskEnd::Keep };
        let angle = wrapped(turned(api.chr_facing(him)) + 4.712_389 + k.turned);
        let words = relocate::oef2_get(&self.space, self.layout.oef2, 2, SHEEN_TEXTURE);
        let first = self.space.u32(words) & 0xffff_f521 | SHEEN_PAGE;
        if let Some(body) = api.body_key(held) {
            self.render.push(super::RenderCall::Specular(Box::new(super::SpecularDraw {
                last: false,
                body,
                mode: 3,
                texture: super::vfx::Texture::from_words(first, self.space.u32(words + 4)),
                parameters: super::SpecularParameters::still(rot_y(&IDENTITY, angle), [1.0; 4], [0.0; 4]),
            })));
        }
        TaskEnd::Keep
    }

    pub(super) fn kozuka_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        (record, scale, delay): (u32, f32, i32),
    ) -> usize {
        let mut p = self.start_sdk_part(h, record, scale, 0, None);
        p.delay = delay;
        t.frame.parts.push(p);
        let i = t.frame.parts.len() - 1;
        t.frame.list_part(i);
        i
    }

    pub(super) fn kozuka_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: KozukaStep,
    ) {
        let Some(mut k) = od.kozuka.take() else { return };
        match step {
            KozukaStep::Draws => {
                let him = t.frame.targets.attacker_handle;
                let f = &mut t.frame.targets;
                f.slots.resize(1, 0xff);
                f.hits.resize(1, [0; 4]);
                if let Some(api) = h.api.as_deref_mut() {
                    for (slot, model) in SLOTS {
                        let handle = api.effect_body(model);
                        api.set_shadow_type(handle, 0);
                        f.add_own(slot, handle);
                    }
                    // What he holds stands where he does.
                    let held = f.handle(1);
                    api.set_org(held, api.chr_root(him));
                    for body in [f.handle(1), f.handle(2)] {
                        for base in [(0x3c00, 12000), (-1, -1)] {
                            api.set_texture_base(body, false, -1, base.0);
                            api.set_texture_base(body, true, -1, base.1);
                        }
                    }
                    api.set_calc_norm(held, true);
                }
                k.places = self.kozuka_places(t, h);
                if let Some(api) = h.api.as_deref_mut() {
                    for n in 1..=4 {
                        api.hide_effect(t.frame.targets.handle(n), true);
                    }
                }
                (k.turned, k.sheen) = (0.0, true);
                t.frame.tasks.add(0, Job::Kozuka(KozukaJob::Sheen));
            }
            KozukaStep::Throws => {
                let him = t.frame.targets.attacker_handle;
                let i = self.kozuka_part(t, h, (1, 0.01, 0));
                t.frame.parts[i].turn[1] = k.facing;
                match h.api.as_deref().and_then(|api| element_point(api, him, HAND, FROM_HAND)) {
                    Some(at) => t.frame.parts[i].offset = at,
                    None => log::error!("GAP: effect 431: his body has no matrices yet"),
                }
                let i = self.kozuka_part(t, h, (0, 0.05, 0));
                let part = &mut t.frame.parts[i];
                part.turn[1] = wrapped(k.facing - std::f32::consts::FRAC_PI_2);
                part.offset = [k.ground[0], k.ground[1] - 20.0, k.ground[2], k.ground[3]];
                part.origin[0] = -20.0;
            }
            KozukaStep::Strikes => {
                k.sheen = false;
                if let Some(api) = h.api.as_deref_mut() {
                    api.hide_effect(t.frame.targets.handle(1), true);
                }
                let mut delay = 0;
                for n in 0..3 {
                    let scale = (self.reel_unit(h, 0.5) + 0.8) * 0.01;
                    let i = self.kozuka_part(t, h, (2, scale, delay));
                    let sounds = (n == 0).then(|| self.file_sounds(&mut t.frame, SOUNDS));
                    let part = &mut t.frame.parts[i];
                    part.turn[1] = k.facing;
                    part.origin[2] = 5.0;
                    part.each_frame = Some(Callback::KnifeStrikes);
                    part.value = n;
                    part.sounds = sounds;
                    delay = h.crt.rand() % 5;
                }
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_damage_all(t.frame.targets.attacker, -5, 0);
                }
            }
            // (The knives in the skin, drawn from the hits on: nothing on the remaster.)
            KozukaStep::Gone => {}
        }
        od.kozuka = Some(k);
    }

    /// 100024c0: three triangles of the target's skin, one of each third of those that may be struck; with fewer than three
    /// its other option point, spread by chance.
    fn kozuka_places(&mut self, t: &Toolkit, h: &mut Host) -> Vec<Place> {
        let (him, body) = (t.frame.targets.attacker_handle, t.frame.targets.handle(0));
        let Some(api) = h.api.as_deref() else { return Vec::new() };
        let (his, stands) = (api.chr_position(him), api.chr_position(body));
        let from = [his[0], api.chr_point(him, HIS_POINT)[1], his[2]];
        let to = api.chr_point(body, TARGETS_POINT);
        let way = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
        let [pitch, yaw] = angles(way);
        let turn = rot_y(&IDENTITY, wrapped(PI - yaw));
        let mut found = Vec::new();
        let parts = api.model_parts(body);
        match (api.chr_root(body), api.standing_mesh(body), parts) {
            (Some(mut root), Some(mesh), Some(parts)) => {
                root[12..15].copy_from_slice(&[0.0; 3]);
                let near =
                    apply4(&turn, [to[0] - stands[0], to[1] - stands[1], to[2] - stands[2], to[3] - 1.0]);
                let bones: Vec<u16> =
                    parts.iter().filter(|(_, hidden)| !hidden).map(|&(bone, _)| bone).collect();
                found = strikable(&mesh, &bones, &mul(&turn, &root), [near[0], near[1], near[2]]);
            }
            _ => log::error!("GAP: effect 431: the body {body:#x} has no skin to strike"),
        }
        if found.len() < 3 {
            let to = api.chr_point(body, TARGETS_OTHER_POINT);
            let turn = rot_y(&rot_x(&IDENTITY, pitch), yaw);
            return (0..3)
                .map(|_| {
                    let (y, z) = (self.reel_random(h, 4000.0), self.reel_random(h, 4000.0));
                    let v = apply4(&turn, [5000.0, y, z, 1.0]);
                    let at = [to[0] + v[0], to[1] + v[1], to[2] + v[2], 1.0];
                    self.kozuka_stands(h);
                    Place { bone: None, corners: [at; 3] }
                })
                .collect();
        }
        let third = (found.len() / 3) as i32;
        (0..3)
            .map(|n| {
                // (Up to ten tries for one not taken; each knife has a third of its own, so the first will do.)
                let i = (h.crt.rand() % third + n * third) as usize;
                self.kozuka_stands(h);
                found[i]
            })
            .collect()
    }

    /// How a knife stands in the skin, by chance: a little aside both ways and turned about itself (nothing draws it, but
    /// the chances are taken).
    fn kozuka_stands(&mut self, h: &mut Host) {
        for by in [ASIDE, ASIDE, PI] {
            self.reel_random(h, by);
        }
    }
}

impl OverdriveState {
    /// The timeline's motion opcodes: his, or those of what he holds.
    pub(super) fn kozuka_motions(&mut self, sequence: u32, m: MotionSeq) {
        match self.kozuka.as_mut() {
            Some(k) if sequence == HELD_MOTIONS => k.held = m,
            _ => self.motions = m,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chr::solid::{StandingPart, Triangle};

    #[test]
    fn the_file_loads_and_its_timelines_functions_are_known() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0431.dll")).unwrap();
        let e = Effect::load(431, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for at in [0x1000_a0a0, 0x1000_a0d0, 0x1000_a0dc, 0x1000_a0e8] {
            assert!(KozukaStep::of(e.space.u32(at)).is_some(), "{at:#x}");
        }
    }

    /// A wall of one part before him: what faces him is struck, a body of too few triangles never.
    #[test]
    fn the_skin_that_faces_him_is_struck() {
        let mut vertices = Vec::new();
        let mut run = Vec::new();
        for k in 0..4u16 {
            let y = f32::from(k) * 1000.0 - 4000.0;
            vertices.extend([[-500.0, y, 0.0, 1.0], [500.0, y, 0.0, 1.0], [0.0, y + 900.0, 0.0, 1.0]]);
            run.push(Triangle {
                vertices: [3 * k, 3 * k + 2, 3 * k + 1],
                normals: [0; 3],
                uvs: [[0.0; 2]; 3],
            });
        }
        let part = StandingPart { bone: IDENTITY, vertices, normals: Vec::new(), runs: vec![run] };
        let mut mesh = Standing { texture: "".into(), parts: vec![part] };
        let mut small = IDENTITY;
        (small[0], small[5], small[10]) = (0.001, 0.001, 0.001);
        let front = strikable(&mesh, &[7], &small, [0.0, -2.0, 0.0]);
        let back = {
            mesh.parts[0].runs[0].iter_mut().for_each(|t| t.vertices.swap(1, 2));
            strikable(&mesh, &[7], &small, [0.0, -2.0, 0.0])
        };
        // (Turned away the last rule takes them all; to the front the lowest tenth stays out.)
        assert_eq!((front.len(), back.len()), (4, 4));
        assert!(front.iter().all(|p| p.bone == Some(7)));
        mesh.parts[0].runs[0].truncate(2);
        assert!(strikable(&mesh, &[7], &small, [0.0; 3]).is_empty());
    }
}
