//! Yojimbo's Zanmato (0434), and its short form when his arrival has been seen (0610): petals about him as he kneels, the
//! blade slid out of its sheath with a sheen over it, his run past them all, and every target cut in two. The halves are
//! the body's own model drawn twice on either side of a plane; a target that cannot be cut keeps all of them whole.
//! Two timelines run together as in his arrival ([`super::yojimbo_summon`]). The first target is the sword, a body of the
//! effect's; the real ones come after it. Decompiles: work/decomp/magic0434 and magic0610.

use super::battle_magic::{Callback, Job, Toolkit};
use super::camera_rig::CameraRig;
use super::driver::{Effect, Host, rigid_inverse};
use super::hellfire::{add_fade, fade, show_summoner};
use super::overdrives::{MotionSeq, OverdriveState, move_held, turned};
use super::rcef::vu0_normalize;
use super::sdk::{EffectApi, TaskEnd};
use super::shiva_summon::{Held, beside, lifted};
use super::sins_pull::{About, Zoom};
use super::timeline::{Script, SpritePool};
use super::wakizashi::CutTrail;
use super::{BodyCopyDraw, RenderCall, SheenDraw, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x, rot_y, rot_z};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Where a file keeps what it reads.
#[derive(Debug, PartialEq)]
pub(super) struct ZanmatoFile {
    scene: u32,
    camera: u32,
    /// The names the timelines have for his motions and for the sword's.
    sequences: [u32; 2],
    /// The height of one of the camera's eyes, lower in one battle.
    eye_height: u32,
    /// The camera's points once he has run past.
    past_points: u32,
    /// How long the blade's trail stays whole.
    trail: i32,
    /// With his kneeling and the sword drawn.
    whole: bool,
}

const WHOLE: ZanmatoFile = ZanmatoFile {
    scene: 0x1001_28f8,
    camera: 0x1001_2ae0,
    sequences: [0x100d_e660, 0x100d_e638],
    eye_height: 0x1001_2de8,
    past_points: 0x100d_e680,
    trail: 0x96,
    whole: true,
};
const SHORT: ZanmatoFile = ZanmatoFile {
    scene: 0x1001_0978,
    camera: 0x1001_0a88,
    sequences: [0x100d_b050, 0x100d_b02c],
    eye_height: 0x1001_0bc8,
    past_points: 0x100d_b070,
    trail: 0x1e,
    whole: false,
};

fn zanmato_file(magic: u32) -> Option<&'static ZanmatoFile> {
    match magic {
        434 => Some(&WHOLE),
        610 => Some(&SHORT),
        _ => None,
    }
}

/// His own sword's model and Dark Yojimbo's, by who strikes; the slot its body takes.
const SWORD_MODEL: u16 = 0x3018;
const DARK_SWORD: u16 = 0x110d;
const YOJIMBO: u32 = 0x3008;
const SWORD_SLOT: u8 = 0x20;
/// Dark Yojimbo's model, and the battle whose sheen is his too.
const DARK_YOJIMBO: u32 = 0x1154;
const DARK_BATTLE: u32 = 0x24b_0006;
/// The battle the camera's eye is lower in, and by how much.
const LOW_BATTLE: u32 = 0x1ad_0001;
const LOWER: f32 = 6.0;

/// The monsters that are never cut (1001217c), and the record flag of those that cannot be (0x910).
const NEVER_CUT: [u32; 7] = [0x10c5, 0x10c6, 0x10c7, 0x10c8, 0x108d, 0x10d5, 0x10de];
const CANNOT_BE_CUT: u8 = 2;
/// The models whose middle is looked for among their joints alone.
const BY_JOINTS: [u32; 3] = [0x1054, 0x1026, 0x112b];

const HIM: usize = 0;
const SWORD: usize = 1;
/// The sword's two ends (option points of its body).
const HILT: u32 = 0xb;
const TIP: u32 = 0xc;
/// The part of the sword's model that is the blade; the textures of its sheen, his and Dark Yojimbo's.
const BLADE: usize = 2;
const SHEEN: u32 = 15280;
const DARK_SHEEN: u32 = 15281;
/// The render entries of the sheen and of the trail.
const SHEEN_ENTRY: u32 = 0x1031_3180;
const TRAIL_ENTRY: u32 = 0x1033_2960;
/// The trail's edges.
const TRAIL_EDGES: [[f32; 3]; 2] = [[128.0 / 255.0, 0.0, 0.0], [64.0 / 255.0, 0.0, 128.0 / 255.0]];
/// The elements his feet step from.
const FEET: [u32; 2] = [0x17, 0x10];
/// The frames from the cut to its hits; then the halves stay whole, then fade.
const HITS_AFTER: i32 = 0x37;
const WHOLE_FOR: i32 = 0x14;
const FADES_FOR: i32 = 0x1e;

/// Its tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZanmatoJob {
    /// 10005730 (kind 1): the timelines, the held bodies, the motions, the camera; at the end everything let go.
    Scene,
    /// 10006f60 (kind 0): the blade sliding out of its sheath.
    Unsheathes,
    /// 10007950 (kind 0): the blade's trail.
    Trail,
    /// 10008530 (kind 0): the targets, whole or in halves.
    Halves,
    /// 10005820 (kind 2): the parts, the end.
    Parts,
}

/// The functions its timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZanmatoStep {
    /// The sword's body made (10006610).
    Sword,
    /// The focus, the scene dimmed (10006890).
    Dims,
    /// What gathers about his hand, the picture drawn to the camera's point (100069a0).
    Gathers,
    /// The petals on the ground (10006b00), those falling from the sword (10006bd0).
    Petals,
    SwordPetals,
    /// The petals blown away, out of white (10006de0).
    Blooms,
    /// The sword held level, sliding out (10007580); in its place again (10007770).
    Unsheathes,
    Drawn,
    /// The blade's trail from here on (10007a50).
    Trail,
    /// The dust of his steps on (10007b90) and off (10007bb0); the sword's (10007bd0).
    Steps,
    NoSteps,
    SwordDust,
    /// The picture drawn to the camera's point as he runs (10007d80).
    Runs,
    /// Into white and out of it (10007fc0).
    White,
    /// He stands past them all (10008f30).
    Past,
    /// The cut (100088e0), its flash (10009330).
    Cuts,
    Flash,
    /// The scene bright again after the halves (10009390); after bodies left whole (10009450), he where he was (100095e0).
    Brightens,
    BrightensWhole,
    Returns,
    /// The test whether nothing is cut (100095c0).
    NothingCut,
    /// The camera behind him (10009730).
    CameraPast,
}

impl ZanmatoStep {
    /// 0434's.
    pub(super) fn of(function: u32) -> Option<ZanmatoStep> {
        use ZanmatoStep::*;
        Some(match function {
            0x1000_6610 => Sword,
            0x1000_6890 => Dims,
            0x1000_69a0 => Gathers,
            0x1000_6b00 => Petals,
            0x1000_6bd0 => SwordPetals,
            0x1000_6de0 => Blooms,
            0x1000_7580 => Unsheathes,
            0x1000_7770 => Drawn,
            0x1000_7a50 => Trail,
            0x1000_7b90 => Steps,
            0x1000_7bb0 => NoSteps,
            0x1000_7bd0 => SwordDust,
            0x1000_7d80 => Runs,
            0x1000_7fc0 => White,
            0x1000_8f30 => Past,
            0x1000_88e0 => Cuts,
            0x1000_9330 => Flash,
            0x1000_9390 => Brightens,
            0x1000_9450 => BrightensWhole,
            0x1000_95e0 => Returns,
            0x1000_95c0 => NothingCut,
            0x1000_9730 => CameraPast,
            _ => return None,
        })
    }

    /// 0610's.
    pub(super) fn of_short(function: u32) -> Option<ZanmatoStep> {
        use ZanmatoStep::*;
        Some(match function {
            0x1000_b500 => Sword,
            0x1000_b770 => Dims,
            0x1000_b980 => Trail,
            0x1000_bac0 => Steps,
            0x1000_bae0 => NoSteps,
            0x1000_bb00 => SwordDust,
            0x1000_bcb0 => Runs,
            0x1000_be90 => White,
            0x1000_ce00 => Past,
            0x1000_c7b0 => Cuts,
            0x1000_d200 => Flash,
            0x1000_d260 => Brightens,
            0x1000_d320 => BrightensWhole,
            0x1000_d4b0 => Returns,
            0x1000_d490 => NothingCut,
            0x1000_d600 => CameraPast,
            _ => return None,
        })
    }
}

/// How its parts before the camera are placed each frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeforeCamera {
    /// 100068f0: there, at the size they came with.
    There,
    /// 10007c90: at a size by the lens.
    Sized,
    /// 10007e90: and turned.
    Turned,
}

/// Every such part's size but the first's, by the lens.
const SIZE_BEFORE_CAMERA: f32 = f32::from_bits(0x3aeb_edfa);
const TURN_BEFORE_CAMERA: f32 = f32::from_bits(0x3f61_307a);

/// The turns the file gives its bodies: about Z, X, then Y.
fn turning([x, y, z]: [f32; 3]) -> Mat {
    rot_y(&rot_x(&rot_z(&IDENTITY, z), x), y)
}

fn wrapped(v: f32) -> f32 {
    if v <= PI { if v < -PI { v + TAU } else { v } } else { v - TAU }
}

/// `m` for places in thousandths.
fn of_thousandths(mut m: Mat) -> Mat {
    m[..12].iter_mut().for_each(|v| *v *= 1000.0);
    m
}

fn point([x, y, z]: [f32; 3]) -> [f32; 4] {
    [x, y, z, 1.0]
}

/// Where a body is cut (10001400): a point of the plane and its normal, in the body's own space.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plane {
    point: [f32; 4],
    normal: [f32; 4],
}

impl Plane {
    /// Through the middle of a body reaching from `low` to `high`, `slant` higher at one side than there and as much lower
    /// at the other.
    fn through([low, high]: [[f32; 3]; 2], slant: f32) -> Plane {
        let middle = low[1] + (high[1] - low[1]) * 0.5;
        let (up, down) = (middle - slant, middle + slant);
        Plane {
            point: point([0, 1, 2].map(|k| (high[k] + low[k]) * 0.5)),
            normal: [-(up - down), high[0] - low[0], 0.0, 0.0],
        }
    }

    /// The other side of it.
    fn turned_over(self) -> Plane {
        let [x, y, z, w] = self.normal;
        Plane { normal: [-x, -y, z, w], ..self }
    }

    /// As the shader takes it for a body at `m`: in the remaster's space, x and y the other way.
    fn placed(self, m: &Mat) -> [f32; 4] {
        let flipped = |v: [f32; 4]| [-v[0], -v[1], v[2], v[3]];
        let p = flipped(apply4(m, self.point));
        let n = vu0_normalize(flipped(apply4(m, self.normal)));
        [n[0], n[1], n[2], -(n[1] * p[1] + n[0] * p[0] + n[2] * p[2])]
    }
}

/// A target after the cut.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Target {
    slot: u8,
    handle: u32,
    /// The frames until the hits land.
    hits_in: i32,
    halves: Option<Halves>,
}

/// A target's two halves.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Halves {
    plane: Plane,
    /// Where the upper half goes from, and the other stays.
    moving: Mat,
    still: Mat,
    turn: [f32; 3],
    spin: [f32; 3],
    /// The upper half's middle, which it turns about (its height in the body, the other way).
    about: f32,
    /// How fast it rises, and what that loses each frame.
    rises: f32,
    falls: f32,
    /// How high in the world the body is cut.
    height: f32,
    alpha: i32,
    whole: i32,
    fades: i32,
}

impl Halves {
    /// The upper half's matrix (10003fc0): turned about its middle.
    fn upper(&self) -> Mat {
        let mut up = IDENTITY;
        up[13] = self.about;
        let mut m = mul(&up, &turning(self.turn));
        let middle = apply4(&m, [0.0, self.about, 0.0, 1.0]);
        m[12..16].copy_from_slice(&middle);
        let mut m = mul(&self.moving, &m);
        let mut turns = self.moving;
        turns[12..15].fill(0.0);
        let back = apply4(&turns, [0.0, self.about * -2.0, 0.0, 1.0]);
        for k in 0..3 {
            m[12 + k] += back[k];
        }
        m
    }

    /// A frame after the hits; true on the one it is gone.
    fn step(&mut self) -> bool {
        for (t, s) in self.turn.iter_mut().zip(self.spin) {
            *t = wrapped(s + *t);
        }
        let mut gone = false;
        if self.whole > 0 {
            self.whole -= 1;
        } else {
            if self.fades > 0 {
                self.fades -= 1;
                gone = self.fades == 0;
            }
            self.alpha = self.fades * 0x80 / FADES_FOR;
        }
        self.moving[13] -= self.rises;
        self.rises -= self.falls;
        gone
    }

    /// What is drawn of the body `body`, the `n`-th target: whole until the hits land, then in its halves.
    fn draws(&self, body: usize, n: usize, cut: bool) -> Vec<BodyCopyDraw> {
        let copy = |half: u32, m: Mat, plane: Option<Plane>| BodyCopyDraw {
            body,
            thing: n as u32 * 2 + half,
            matrix: of_thousandths(m),
            alpha: self.alpha as f32 * 0.007_812_5,
            depth_only: false,
            parts: true,
            cut: plane.map(|p| p.placed(&m)),
        };
        if !cut {
            return vec![copy(0, self.still, None)];
        }
        vec![copy(0, self.still, Some(self.plane)), copy(1, self.upper(), Some(self.plane.turned_over()))]
    }
}

/// How far the blade is out of its sheath, along it and aside.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Slide {
    along: f32,
    aside: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Zanmato {
    file: &'static ZanmatoFile,
    /// Its targets are cut (else none of them is).
    cuts: bool,
    camera_script: Script,
    pub rig: Option<CameraRig>,
    motions: [MotionSeq; 2],
    held: [Held; 2],
    ground: [f32; 4],
    yaw: f32,
    /// The camera's own space.
    seen: Mat,
    /// Where he comes to stand past them.
    past: [f32; 4],
    /// The part before the camera at the start.
    gathered: Option<usize>,
    slide: Option<Slide>,
    sheen: u32,
    trail: Option<(CutTrail, i32)>,
    /// His steps are listened to.
    steps: bool,
    targets: Vec<Target>,
    halves_on: bool,
    /// He has been let go before the end.
    returned: bool,
    ended: bool,
}

impl Effect {
    /// 100097f0 (at the start): whether they are cut, which the battle's cameras ask too.
    pub(super) fn zanmato_start(&mut self, t: &Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let Some(file) = zanmato_file(self.magic) else { return };
        let Some(api) = h.api.as_deref_mut() else { return };
        let f = &t.frame.targets;
        let whole = |(n, &slot): (usize, &u8)| {
            NEVER_CUT.contains(&api.chr_model(f.handle(n as i32)))
                || api.record_u8(slot, crate::battle::records::FLAGS + 1) & CANNOT_BE_CUT != 0
        };
        let cuts = !f.slots.iter().enumerate().any(whole);
        api.set_camera_buf(0, i32::from(!cuts));
        let still = MotionSeq { done: true, ..MotionSeq::default() };
        od.zanmato = Some(Box::new(Zanmato {
            file,
            cuts,
            camera_script: Script { pc: file.camera, ..Script::default() },
            rig: None,
            motions: [still; 2],
            held: [Held::new(f.attacker_handle), Held::new(0)],
            ground: [0.0, 0.0, 0.0, 1.0],
            yaw: 0.0,
            seen: IDENTITY,
            past: [0.0, 0.0, 0.0, 1.0],
            gathered: None,
            slide: None,
            sheen: SHEEN,
            trail: None,
            steps: false,
            targets: Vec::new(),
            halves_on: false,
            returned: false,
            ended: false,
        }));
    }

    /// 10009900 with 10005860.
    pub(super) fn zanmato_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let Some(s) = od.zanmato.as_mut() else { return };
        let Some(api) = h.api.as_deref_mut() else { return };
        let f = &mut t.frame.targets;
        f.slots.insert(0, SWORD_SLOT);
        f.hits.insert(0, [0; 4]);
        let him = f.attacker_handle;
        let label = api.battle_label();
        if s.file.whole && (api.chr_model(him) == DARK_YOJIMBO || label == DARK_BATTLE) {
            s.sheen = DARK_SHEEN;
        }
        s.ground = point(api.chr_position(him));
        s.yaw = turned(api.chr_facing(him));
        let held = &mut s.held[HIM];
        held.at = s.ground;
        held.turn = [0.0, s.yaw, 0.0];
        held.build(api, held.turn);
        api.set_org(him, Some(held.matrix));
        show_summoner(api, f.attacker, 0);
        let mut rig = CameraRig::start(api, f.actor);
        s.seen = rot_y(&IDENTITY, s.yaw);
        s.seen[12..16].copy_from_slice(&s.ground);
        rig.set_local(s.seen);
        s.rig = Some(rig);
        log::trace!("effect {}: from {:?} turned {}, cuts {}", self.magic, s.ground, s.yaw, s.cuts);
        api.display_set(4);
        if label == LOW_BATTLE {
            let height = self.space.f32(s.file.eye_height) + LOWER;
            self.space.set_f32(s.file.eye_height, height);
        }
        od.script = Script { pc: s.file.scene, ..Script::default() };
        od.sprites = Some(SpritePool::with_size(0x200));
        t.frame.tasks.add(1, Job::Zanmato(ZanmatoJob::Scene));
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::Zanmato(ZanmatoJob::Parts));
    }

    pub(super) fn zanmato_job(&mut self, t: &mut Toolkit, h: &mut Host, job: ZanmatoJob) -> TaskEnd {
        if job == ZanmatoJob::Scene {
            return self.zanmato_scene(t, h);
        }
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let Some(mut s) = od.zanmato.take() else { return TaskEnd::Free };
        let end = match job {
            ZanmatoJob::Unsheathes => self.zanmato_unsheathes(h, &mut s),
            ZanmatoJob::Trail => self.zanmato_trail(h, &mut s),
            ZanmatoJob::Halves => self.zanmato_halves(t, &mut od, h, &mut s),
            ZanmatoJob::Scene | ZanmatoJob::Parts => self.zanmato_parts(t, h, &mut s),
        };
        od.zanmato = Some(s);
        t.overdrive = Some(od);
        end
    }

    fn zanmato_scene(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        if let Some(pool) = od.sprites.as_mut() {
            pool.param_flags = 0x0080_0000;
        }
        let ended = self.step_overdrive_script(t, &mut od, h);
        let swap = |od: &mut OverdriveState| {
            if let Some(s) = od.zanmato.as_mut() {
                std::mem::swap(&mut od.script, &mut s.camera_script);
            }
        };
        swap(&mut od);
        self.step_overdrive_script(t, &mut od, h);
        swap(&mut od);
        let mut end = TaskEnd::Keep;
        if let Some(mut s) = od.zanmato.take() {
            if ended {
                s.ended = true;
                end = TaskEnd::Free;
                self.zanmato_let_go(t, h, &mut s);
            } else {
                for body in &mut s.held {
                    body.matrix[12..16].copy_from_slice(&body.at);
                }
                for m in &mut s.motions {
                    self.step_motion_list(t, m, h);
                }
                if let Some(rig) = s.rig.as_mut() {
                    self.rig_step(rig, h);
                }
            }
            // (The engine reads the matrices where they are.)
            if let Some(api) = h.api.as_deref_mut() {
                for body in s.held.iter().filter(|b| b.handle != 0) {
                    move_held(api, body.handle, body.matrix);
                }
            }
            od.zanmato = Some(s);
        }
        t.overdrive = Some(od);
        end
    }

    fn zanmato_parts(&mut self, t: &mut Toolkit, h: &mut Host, s: &mut Zanmato) -> TaskEnd {
        if s.steps {
            self.zanmato_steps(t, h, s);
        }
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| {
            let Callback::BeforeCamera(how) = c else { return e.toolkit_callback(f, h, i, c) };
            let size = f.parts[i].part.place;
            Effect::camera_front(f, h, i, SIZE_BEFORE_CAMERA);
            match how {
                BeforeCamera::There => f.parts[i].part.place = size,
                BeforeCamera::Sized => {}
                BeforeCamera::Turned => {
                    f.parts[i].matrix = mul(&f.parts[i].matrix, &rot_z(&IDENTITY, TURN_BEFORE_CAMERA));
                }
            }
        });
        t.frame = frame;
        if none
            && s.ended
            && let Some(api) = h.api.as_deref_mut()
        {
            api.effect_done(t.id);
        }
        TaskEnd::Keep
    }

    /// 10007ad0, called by his motions: the dust of a foot.
    fn zanmato_steps(&mut self, t: &mut Toolkit, h: &mut Host, s: &Zanmato) {
        let him = s.held[HIM].handle;
        let made = h.api.as_deref_mut().map(|api| api.steps_made(him)).unwrap_or_default();
        for foot in made.into_iter().filter_map(|n| FEET.get(usize::from(n))) {
            let scale = (self.reel_unit(h, 1.0) + 0.5) * 0.01;
            let at = h.api.as_deref().and_then(|api| api.element_place(him, *foot));
            self.zanmato_dust(t, h, s, (4, scale), at);
        }
    }

    /// Dust on the ground he stands on, below `at`.
    fn zanmato_dust(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        s: &Zanmato,
        (record, scale): (u32, f32),
        at: Option<[f32; 3]>,
    ) {
        let i = self.kozuka_part(t, h, (record, scale, 0));
        let ground = h.api.as_deref().map_or(0.0, |api| api.chr_ground(s.held[HIM].handle));
        let part = &mut t.frame.parts[i];
        part.turn[1] = s.yaw;
        match at {
            Some([x, _, z]) => part.offset = [x, ground, z, 1.0],
            None => log::error!("GAP: effect {}: dust under a body that has no place yet", self.magic),
        }
    }

    /// 10006f60: the sheath and the blade go apart; over the blade its surroundings shine. (The second texture's turn is
    /// not kept: [`super::vfx::sheen`].)
    fn zanmato_unsheathes(&mut self, h: &mut Host, s: &mut Zanmato) -> TaskEnd {
        let Some(slide) = s.slide.as_mut() else { return TaskEnd::Free };
        slide.along -= 0.08;
        slide.aside -= 0.004;
        let slide = *slide;
        let sword = &mut s.held[SWORD];
        let turn = turning(sword.turn);
        let back = apply4(&turn, [0.0, -slide.along, -slide.aside, 1.0]);
        let out = apply4(&turn, [0.0, slide.along, slide.aside, 1.0]);
        for (at, by) in sword.matrix[12..15].iter_mut().zip(back) {
            *at += by * 0.5;
        }
        let mut blade = sword.matrix;
        for k in 0..3 {
            blade[12 + k] += out[k];
        }
        let Some(api) = h.api.as_deref_mut() else { return TaskEnd::Keep };
        // 10005600: the sheath by the body's matrix, the hilt and the blade by the blade's.
        let bones = api.model_parts(sword.handle).unwrap_or_default();
        api.place_part(sword.handle, 0, of_thousandths(sword.matrix));
        for (k, &(bone, _)) in bones.iter().enumerate().take(BLADE + 1).skip(1) {
            if let Some(e) = api.element_raw(sword.handle, u32::from(bone)) {
                api.place_part(sword.handle, k, mul(&of_thousandths(blade), &e));
            }
        }
        let corners = api.standing_mesh(sword.handle).and_then(|mut mesh| {
            (mesh.parts.len() > BLADE).then(|| mesh.parts.swap_remove(BLADE)).map(|part| {
                let light = (0x44af_0000, -900.0 - slide.along * 80.0, 0xc3d2_0000);
                let light = [f32::from_bits(light.0), light.1, f32::from_bits(light.2), 1.0];
                sheen_corners(&part, &blade, &turn, &h.view, light)
            })
        });
        match corners {
            Some(corners) => self.render.push(RenderCall::Sheen(Box::new(SheenDraw {
                object: SHEEN_ENTRY,
                page: s.sheen,
                corners,
            }))),
            None => log::error!("GAP: effect {}: the sword has no blade", self.magic),
        }
        TaskEnd::Keep
    }

    fn zanmato_trail(&mut self, h: &Host, s: &mut Zanmato) -> TaskEnd {
        let Some(api) = h.api.as_deref() else { return TaskEnd::Keep };
        let ends = [HILT, TIP].map(|p| {
            let [x, y, z, _] = api.chr_point(s.held[SWORD].handle, p);
            [x, y, z]
        });
        let Some((trail, whole)) = s.trail.as_mut() else { return TaskEnd::Free };
        if *whole > 0 {
            *whole -= 1;
        } else if !trail.fade() {
            self.render.push(RenderCall::Release { object: TRAIL_ENTRY });
            s.trail = None;
            return TaskEnd::Free;
        }
        self.render.extend(trail.step(ends).map(|d| RenderCall::Trail(Box::new(d))));
        TaskEnd::Keep
    }

    /// 10008530: the hits land all at once; from then on the halves part.
    fn zanmato_halves(
        &mut self,
        t: &Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        s: &mut Zanmato,
    ) -> TaskEnd {
        if !s.halves_on {
            return TaskEnd::Free;
        }
        let attacker = t.frame.targets.attacker;
        for n in 0..s.targets.len() {
            let target = &mut s.targets[n];
            let (slot, handle) = (target.slot, target.handle);
            let after = target.hits_in < 1;
            if !after {
                target.hits_in -= 1;
                if target.hits_in == 0
                    && let Some(api) = h.api.as_deref_mut()
                {
                    if target.halves.is_none() {
                        api.effect_speed(slot, -1);
                    }
                    api.set_damage_all(attacker, i32::from(slot), 0);
                }
            }
            let cut = target.hits_in < 1;
            let Some(halves) = target.halves.as_mut() else { continue };
            if after {
                if halves.step() {
                    s.halves_on = false;
                }
                let halves = *halves;
                if let Some(pool) = od.sprites.as_mut() {
                    self.zanmato_shreds(pool, h, handle, &halves);
                }
            }
            let Some(halves) = s.targets[n].halves else { continue };
            let Some(api) = h.api.as_deref_mut() else { continue };
            api.drawn_by_effects(handle);
            if let Some(body) = api.body_key(handle) {
                let draws = halves.draws(body, n, cut);
                self.render.extend(draws.into_iter().map(|d| RenderCall::BodyCopy(Box::new(d))));
            }
            if halves.fades < 2 {
                api.set_hide_battle(handle, true);
                api.hide_as_scripts(handle, true);
            }
        }
        if s.halves_on { TaskEnd::Keep } else { TaskEnd::Free }
    }

    /// 10008160: two petals from where a body is cut, as strong as it still is.
    fn zanmato_shreds(&mut self, pool: &mut SpritePool, h: &mut Host, handle: u32, halves: &Halves) {
        let [x, _, z] = h.api.as_deref().map_or([0.0; 3], |api| api.chr_position(handle));
        for (shape, along, life) in [(1, 0.1, 0x20), (2, 0.5, 0x1b)] {
            let at = [x, halves.height, z];
            let speeds = [along, 0.1, along];
            let sprite =
                Petal { shape, at, spread: [2.0; 3], speeds, rises: 0.0, sinks: 0.01, size: 0.15, life };
            if !self.zanmato_petal(pool, h, sprite, halves.alpha as u8) {
                return;
            }
        }
    }

    /// One petal sprite; false with no room for it.
    fn zanmato_petal(&mut self, pool: &mut SpritePool, h: &mut Host, petal: Petal, alpha: u8) -> bool {
        let Some(i) = pool.take() else { return false };
        let mut p = pool.sprites[i];
        p.shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, petal.shape);
        p.frame = -1;
        p.animating = true;
        p.frame_time = 0x200;
        p.position = point(petal.at);
        for (v, spread) in p.position.iter_mut().zip(petal.spread) {
            if spread != 0.0 {
                *v += self.reel_random(h, spread);
            }
        }
        for (v, speed) in p.velocity.iter_mut().zip(petal.speeds) {
            *v = self.reel_random(h, speed);
        }
        p.velocity[1] += petal.rises;
        p.angle = self.reel_random(h, PI);
        p.acceleration = [p.velocity[0] * -0.01, petal.sinks, p.velocity[2] * -0.01];
        p.damping = 1.0;
        p.scale = self.reel_random(h, 0.025) + petal.size;
        p.life = petal.life;
        p.fade_frames = 0;
        p.colour_to[3] = alpha;
        pool.sprites[i] = p;
        true
    }

    /// 10005b90: the sword gone; what he did not let go of before.
    fn zanmato_let_go(&mut self, t: &mut Toolkit, h: &mut Host, s: &mut Zanmato) {
        if let Some(api) = h.api.as_deref_mut() {
            let sword = std::mem::take(&mut s.held[SWORD].handle);
            t.frame.targets.own.retain(|&(slot, _)| slot != SWORD_SLOT);
            if sword != 0 {
                api.free_effect_body(sword);
            }
            api.hold_cut(&[]);
        }
        if let Some(m) = h.et.as_deref_mut() {
            for n in 1..t.frame.targets.slots.len() {
                m.status_release(t.frame.targets.handle(n as i32));
            }
        }
        while let Some(&i) = t.frame.order.first() {
            self.free_sdk_part(&mut t.frame, h, i);
        }
        if !s.returned
            && let Some(api) = h.api.as_deref_mut()
        {
            stands_alone(t, api, s);
        }
    }

    /// One of the functions its timelines call.
    pub(super) fn zanmato_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: ZanmatoStep,
    ) {
        let Some(mut s) = od.zanmato.take() else { return };
        let (him, sword) = (s.held[HIM].handle, s.held[SWORD].handle);
        match step {
            ZanmatoStep::Sword => self.zanmato_sword(t, h, &mut s),
            ZanmatoStep::Dims => {
                Self::shiva_focus(h, [0x8000, 0x1_0000]);
                self.add_light(t, 1.0, 0.7, 0x1e, 0);
            }
            ZanmatoStep::Gathers => {
                let size = f32::from_bits(0x3b10_2de0);
                s.gathered = Some(self.zanmato_before_camera(t, h, 8, size, BeforeCamera::There));
                self.zanmato_at_element(t, h, &s, (1, 0.005), 0x73);
                self.zanmato_zoom(t, od, 0x50);
            }
            ZanmatoStep::Petals => {
                if let Some(i) = s.gathered.take() {
                    self.free_sdk_part(&mut t.frame, h, i);
                }
                let i = self.kozuka_part(t, h, (0, 0.009, 0));
                let part = &mut t.frame.parts[i];
                part.turn[1] = s.yaw;
                part.offset = lifted(s.ground, 0.5);
                (part.origin[0], part.origin[2]) = (2.0, -11.5);
            }
            ZanmatoStep::SwordPetals => {
                let [x, y, z, _] = h.api.as_deref().map_or([0.0; 4], |api| api.chr_point(sword, TIP));
                let left = &mut od.script.registers[0];
                if *left as i32 > 0 {
                    *left -= 1;
                }
                let alpha = ((*left as i32) << 7) / 0x50;
                if let Some(pool) = od.sprites.as_mut() {
                    let speeds = [
                        f32::from_bits(0x3cf5_c28f),
                        f32::from_bits(0x3d23_d70a),
                        f32::from_bits(0x3cf5_c28f),
                    ];
                    let petal = Petal {
                        shape: 0,
                        at: [x, y, z],
                        spread: [2.0, 0.0, 2.0],
                        speeds,
                        rises: 0.1,
                        sinks: 0.003,
                        size: 0.1,
                        life: 0x20,
                    };
                    let _ = (0..2).all(|_| self.zanmato_petal(pool, h, petal, alpha as u8));
                }
            }
            ZanmatoStep::Blooms => {
                while let Some(&i) = t.frame.order.first() {
                    self.free_sdk_part(&mut t.frame, h, i);
                }
                self.zanmato_at_element(t, h, &s, (5, 0.006), 0x4c);
                let i = self.kozuka_part(t, h, (9, 0.03, 0x3c));
                let part = &mut t.frame.parts[i];
                part.offset = lifted(s.ground, 0.5);
                part.turn[1] = s.yaw;
                add_fade(t, od, fade([0x80; 4], [0x80, 0x80, 0x80, 0], 0, 0x14, 0));
                self.add_light(t, 0.7, 0.5, 0x1e, 0);
            }
            ZanmatoStep::Unsheathes => {
                if let Some(api) = h.api.as_deref_mut() {
                    let turn = s.held[HIM].turn;
                    let sword = &mut s.held[SWORD];
                    sword.turn = [turn[0], turn[1], -FRAC_PI_2];
                    sword.at[1] -= 15.0;
                    sword.build(api, sword.turn);
                }
                s.slide = Some(Slide::default());
                t.frame.tasks.add(0, Job::Zanmato(ZanmatoJob::Unsheathes));
            }
            ZanmatoStep::Drawn => {
                if let Some(api) = h.api.as_deref_mut() {
                    let (turn, at) = (s.held[HIM].turn, s.held[HIM].at);
                    let sword = &mut s.held[SWORD];
                    (sword.turn, sword.at) = (turn, at);
                    sword.build(api, turn);
                }
                if s.slide.take().is_some() {
                    self.render.push(RenderCall::Release { object: SHEEN_ENTRY });
                }
            }
            ZanmatoStep::Trail => {
                s.trail = Some((CutTrail::new(TRAIL_ENTRY, TRAIL_EDGES), s.file.trail));
                t.frame.tasks.add(0, Job::Zanmato(ZanmatoJob::Trail));
            }
            ZanmatoStep::Steps | ZanmatoStep::NoSteps => {
                s.steps = step == ZanmatoStep::Steps;
                if let Some(api) = h.api.as_deref_mut() {
                    api.listen_to_steps(him, s.steps);
                }
            }
            ZanmatoStep::SwordDust => {
                let count = &mut od.script.registers[0];
                *count = count.wrapping_add(1);
                if *count & 1 == 0 {
                    let scale = (self.reel_unit(h, 1.0) + 0.5) * 0.015;
                    let at = h.api.as_deref().map(|api| api.chr_point(sword, TIP));
                    self.zanmato_dust(t, h, &s, (3, scale), at.map(|[x, y, z, _]| [x, y, z]));
                }
            }
            ZanmatoStep::Runs => {
                self.zanmato_before_camera(t, h, 7, SIZE_BEFORE_CAMERA, BeforeCamera::Sized);
                self.zanmato_zoom(t, od, 0x3c);
            }
            ZanmatoStep::White => {
                self.zanmato_before_camera(t, h, 6, SIZE_BEFORE_CAMERA, BeforeCamera::Turned);
                let white = [0xff, 0xff, 0xff, 0x80];
                add_fade(t, od, fade([0; 4], white, 4, 0x14, 1));
                add_fade(t, od, fade(white, [0; 4], 0x19, 0x14, 0));
            }
            ZanmatoStep::Past => self.zanmato_past(t, h, &mut s),
            ZanmatoStep::Cuts => self.zanmato_cuts(t, h, &mut s),
            ZanmatoStep::Flash => {
                self.zanmato_before_camera(t, h, 2, f32::from_bits(0x3a03_126f), BeforeCamera::There);
            }
            ZanmatoStep::Brightens => {
                add_fade(t, od, fade([0x80; 4], [0x80, 0x80, 0x80, 0], 0x28, 0x14, 0));
                self.add_light(t, 0.5, 1.0, 0x1e, 0x6e);
            }
            ZanmatoStep::BrightensWhole => {
                let white = [0xff, 0xff, 0xff, 0x80];
                add_fade(t, od, fade([0; 4], white, 0x14, 0x1e, 1));
                add_fade(t, od, fade(white, [0; 4], 0x33, 0x1e, 0));
                self.add_light(t, 0.5, 1.0, 0x1e, 0x28);
            }
            ZanmatoStep::Returns => {
                s.halves_on = false;
                if let Some(api) = h.api.as_deref_mut() {
                    stands_alone(t, api, &mut s);
                    let f = &t.frame.targets;
                    if !f.actor && f.attacker < 0x20 {
                        api.set_visible(f.attacker, 2, 1);
                    } else {
                        api.hide_effect(him, false);
                    }
                    api.effect_cameras_end();
                }
                s.returned = true;
            }
            // (A test, [`Zanmato::nothing_cut`].)
            ZanmatoStep::NothingCut => log::error!("GAP: effect {}: a test called as a step", self.magic),
            ZanmatoStep::CameraPast => {
                let [x, y, z, _] = apply4(&rigid_inverse(&s.seen), s.past);
                let (x, z) = (x + f32::from_bits(0x40bf_ff2e), z - f32::from_bits(0x40ce_9100));
                for (k, v) in [x, y - 15.0, z, x, y - 40.0, z].into_iter().enumerate() {
                    self.space.set_f32(s.file.past_points + 4 * k as u32, v);
                }
            }
        }
        od.zanmato = Some(s);
    }

    fn zanmato_sword(&mut self, t: &mut Toolkit, h: &mut Host, s: &mut Zanmato) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let f = &mut t.frame.targets;
        let his = !s.file.whole || api.chr_id(f.attacker) == YOJIMBO;
        let handle = api.effect_body(if his { SWORD_MODEL } else { DARK_SWORD });
        api.set_shadow_type(handle, 0);
        f.own.retain(|&(slot, _)| slot != SWORD_SLOT);
        f.own.push((SWORD_SLOT, handle));
        let (turn, at) = (s.held[HIM].turn, s.held[HIM].at);
        let sword = &mut s.held[SWORD];
        (sword.handle, sword.turn, sword.at) = (handle, turn, at);
        sword.build(api, turn);
        api.set_org(handle, Some(sword.matrix));
        if s.file.whole {
            for base in [(0x3c00, 12000), (-1, -1)] {
                api.set_texture_base(handle, false, -1, base.0);
                api.set_texture_base(handle, true, -1, base.1);
            }
            api.set_calc_norm(handle, true);
        }
        api.hide_effect(handle, true);
    }

    /// A part right before the camera, its size by the lens.
    fn zanmato_before_camera(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        record: u32,
        size: f32,
        how: BeforeCamera,
    ) -> usize {
        let lens = h.api.as_deref().map_or(0.0, |api| api.camera_distance());
        let i = self.kozuka_part(t, h, (record, 1024.0 / lens * size, 0));
        let part = &mut t.frame.parts[i];
        part.each_frame = Some(Callback::BeforeCamera(how));
        part.mode = 2;
        i
    }

    /// A part at an element of his, turned as he is.
    fn zanmato_at_element(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        s: &Zanmato,
        (record, scale): (u32, f32),
        element: u32,
    ) {
        let i = self.kozuka_part(t, h, (record, scale, 0));
        let part = &mut t.frame.parts[i];
        part.turn[1] = s.yaw;
        match h.api.as_deref().and_then(|api| api.element_place(s.held[HIM].handle, element)) {
            Some(at) => part.offset = point(at),
            None => log::error!("GAP: effect {}: his body has no matrices yet", self.magic),
        }
    }

    fn zanmato_zoom(&self, t: &mut Toolkit, od: &mut OverdriveState, frames: i32) {
        od.zooms.push(Zoom {
            colour: [0x80, 0x80, 0x80, 0x30],
            curve: [0.025; 3],
            frames,
            left: frames,
            fades: 8,
            delay: 0,
            size: [0; 2],
            about: Some(About::Camera),
        });
        t.frame.tasks.add(0, Job::NextZoom(od.zooms.len() - 1));
    }

    fn zanmato_past(&mut self, t: &Toolkit, h: &Host, s: &mut Zanmato) {
        let Some(api) = h.api.as_deref() else { return };
        let f = &t.frame.targets;
        let back = rot_y(&IDENTITY, -s.yaw);
        let mut far = -100_000.0f32;
        for n in 1..f.slots.len() {
            let at = api.chr_position(f.handle(n as i32));
            let way = apply4(&back, point([0, 1, 2].map(|k| at[k] - s.ground[k])));
            let reaches = way[2] + api.reach(f.slots[n]);
            if far < reaches {
                far = reaches;
            }
        }
        s.past = beside(s.ground, s.yaw, [0.0, 0.0, far + 20.0]);
        let at = beside(s.past, s.yaw, [0.0, 0.0, 100.0]);
        s.held.iter_mut().for_each(|body| body.at = at);
    }

    /// 100088e0: the targets stand still; what is cut is made ready for it.
    fn zanmato_cuts(&mut self, t: &mut Toolkit, h: &mut Host, s: &mut Zanmato) {
        let f = &t.frame.targets;
        let targets: Vec<(u8, u32)> = (1..f.slots.len()).map(|n| (f.slots[n], f.handle(n as i32))).collect();
        if s.cuts
            && let Some(api) = h.api.as_deref_mut()
        {
            let slots: Vec<u8> = targets.iter().map(|t| t.0).collect();
            api.hold_cut(&slots);
        }
        s.targets.clear();
        for (slot, handle) in targets {
            if let Some(api) = h.api.as_deref_mut() {
                api.effect_speed(slot, 0);
            }
            let halves = if s.cuts { self.zanmato_halved(h, handle) } else { None };
            if let Some(api) = h.api.as_deref_mut() {
                if halves.is_some() {
                    api.set_visible(slot, 1, 0);
                } else {
                    api.set_visible(slot, 2, 1);
                }
            }
            if halves.is_some()
                && let Some(m) = h.et.as_deref_mut()
            {
                m.status_hold(handle);
            }
            s.targets.push(Target { slot, handle, hits_in: HITS_AFTER, halves });
        }
        s.halves_on = true;
        t.frame.tasks.add(0, Job::Zanmato(ZanmatoJob::Halves));
    }

    /// A target's halves: the plane slanting by chance through the middle of its drawn model (10001400).
    fn zanmato_halved(&mut self, h: &mut Host, handle: u32) -> Option<Halves> {
        let api = h.api.as_deref()?;
        let model = api.chr_model(handle);
        if matches!(model, 0x10fb..=0x10fd | 0x1100) {
            log::error!("GAP: effect {}: model {model:#x} is cut by its PS2 mesh", self.magic);
        }
        let reach = api.drawn_reach(handle, BY_JOINTS.contains(&model));
        let (Some(reach), Some(matrix)) = (reach, api.chr_root(handle)) else {
            log::error!(
                "GAP: effect {}: a target of model {model:#x} is not drawn yet, it stays whole",
                self.magic
            );
            return None;
        };
        let half = (reach[1][1] - reach[0][1]) * 0.5;
        let slant = self.reel_unit(h, half * 0.3) + 10.0 + half * 0.05;
        let spin = [0.0, self.reel_random(h, f32::from_bits(0x3da3_d70a)), self.reel_random(h, 0.1)];
        let rises = self.reel_unit(h, 1.0) + 2.0;
        Some(Halves {
            plane: Plane::through(reach, slant),
            moving: matrix,
            still: matrix,
            turn: [0.0; 3],
            spin,
            about: -(half * 0.5 + reach[0][1]),
            rises,
            falls: rises * 0.02,
            height: apply4(&matrix, [0.0, reach[0][1] + half, 0.0, 1.0])[1],
            alpha: 0x80,
            whole: WHOLE_FOR,
            fades: FADES_FOR,
        })
    }
}

/// What a petal sprite starts with: its shape, about where, how fast, how it sinks.
#[derive(Debug, Clone, Copy)]
struct Petal {
    shape: u32,
    at: [f32; 3],
    spread: [f32; 3],
    speeds: [f32; 3],
    rises: f32,
    sinks: f32,
    size: f32,
    life: i32,
}

/// He stands where he is on his own again, his motion ended, his side and the others shown.
fn stands_alone(t: &Toolkit, api: &mut dyn EffectApi, s: &mut Zanmato) {
    let f = &t.frame.targets;
    let him = s.held[HIM].handle;
    if !f.actor && f.attacker < 0x20 {
        api.set_place(f.attacker, api.home_place_now(f.attacker));
    }
    api.set_org(him, None);
    if !s.motions[HIM].done {
        api.end_motion(f.attacker, 0);
    }
    s.motions[HIM].done = true;
    show_summoner(api, f.attacker, 1);
    let monster = (0x14..0x1c).contains(&f.attacker);
    for other in api.battle_list(if monster { 9 } else { 0xb }) {
        api.set_visible(other, 2, 1);
    }
}

/// 10004840: the blade's corners, each with the place of the texture that shines there (by where it lies about a point
/// before the blade, `light`) and how much (the more it faces aside).
fn sheen_corners(
    part: &crate::chr::solid::StandingPart,
    blade: &Mat,
    turn: &Mat,
    view: &Mat,
    light: [f32; 4],
) -> Vec<([f32; 3], [f32; 2], f32)> {
    let mut bone = part.bone;
    bone[12..15].iter_mut().for_each(|v| *v *= 1000.0);
    let about = rot_y(&rot_x(&IDENTITY, -FRAC_PI_2), FRAC_PI_2);
    let centre = apply4(&about, light);
    let (around, facing, at) = (mul(&about, &bone), mul(view, &mul(turn, &bone)), mul(blade, &bone));
    let mut corners = Vec::new();
    for triangle in part.runs.iter().flatten() {
        for k in 0..3 {
            let vertex = part.vertices.get(usize::from(triangle.vertices[k])).copied().unwrap_or_default();
            let n = part.normals.get(usize::from(triangle.normals[k])).copied().unwrap_or_default();
            // (The whole a little wider than the blade.)
            let vertex = [vertex[0] * 1.05, vertex[1], vertex[2], vertex[3]];
            let p = apply4(&around, vertex);
            let way = vu0_normalize([0, 1, 2, 3].map(|c| p[c] / p[3] - centre[c]));
            let uv = [(way[0] + 1.0) * 2.0, 1.0 - (way[1] + 1.0) * 2.0];
            let x = n[0] * facing[0] + n[1] * facing[4] + n[2] * facing[8];
            let y = n[1] * facing[5] + n[0] * facing[1] + n[2] * facing[9];
            let aside = f64::from(y * y + x * x).sqrt() as f32;
            let strength = ((1.0 - aside) * 80.0).clamp(0.0, 255.0) * 0.007_812_5;
            let w = apply4(&at, vertex);
            corners.push(([w[0], w[1], w[2]], uv, strength));
        }
    }
    corners
}

impl Zanmato {
    /// 100095c0.
    pub(super) fn nothing_cut(&self) -> bool {
        !self.cuts
    }
}

impl OverdriveState {
    /// Zanmato's timelines' motion opcodes: his sequence or the sword's.
    pub(super) fn zanmato_motions(&mut self, sequence: u32, m: MotionSeq) {
        let Some(s) = self.zanmato.as_mut() else { return };
        match s.file.sequences.iter().position(|&a| a == sequence) {
            Some(k) => s.motions[k] = m,
            None => log::error!("GAP: no body has the motion sequence {sequence:#x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every function both timelines of both files name is known, and their tables are where they are taken from.
    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, of, never, feet, long) in [
            (434, ZanmatoStep::of as fn(u32) -> _, 0x1001_217c, 0x1001_2f08, [0x188, 0x2d0]),
            (610, ZanmatoStep::of_short, 0x1001_022c, 0x1001_0c70, [0xc8, 0x104]),
        ] {
            let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&bytes).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            assert_eq!(NEVER_CUT, std::array::from_fn(|k| e.space.u32(never + 4 * k as u32)));
            assert_eq!(FEET, std::array::from_fn(|k| e.space.u32(feet + 4 * k as u32)));
            let file = zanmato_file(magic).unwrap();
            let mut called = 0;
            for (script, words) in [(file.scene, long[0]), (file.camera, long[1])] {
                for at in (script..script + words).step_by(4) {
                    let f = e.space.u32(at + 4);
                    if matches!(e.space.u32(at), 7..=9 | 49) && (0x1000_1001..0x1001_0000).contains(&f) {
                        assert!(of(f).is_some(), "{magic}: {f:#x}");
                        called += 1;
                    }
                }
            }
            assert!(called > 12, "{magic}: {called}");
        }
    }

    fn halves() -> Halves {
        let mut stands = IDENTITY;
        stands[12..15].copy_from_slice(&[100.0, -7.0, 50.0]);
        Halves {
            plane: Plane::through([[-10.0, -40.0, -5.0], [10.0, 0.0, 5.0]], 10.0),
            moving: stands,
            still: stands,
            turn: [0.0; 3],
            spin: [0.0, 0.01, -0.02],
            about: 30.0,
            rises: 2.5,
            falls: 0.05,
            height: -27.0,
            alpha: 0x80,
            whole: WHOLE_FOR,
            fades: FADES_FOR,
        }
    }

    /// The shader leaves out what lies on the negative side.
    fn kept(draw: &BodyCopyDraw, at: [f32; 3]) -> bool {
        let p = apply4(&draw.matrix, point(at.map(|v| v / 1000.0)));
        let c = draw.cut.unwrap();
        -p[0] * c[0] - p[1] * c[1] + p[2] * c[2] + c[3] >= 0.0
    }

    #[test]
    fn every_point_is_in_one_half() {
        let h = halves();
        assert_eq!(h.draws(1, 0, false).len(), 1);
        let [lower, upper] = <[_; 2]>::try_from(h.draws(1, 0, true)).unwrap();
        assert_ne!(lower.thing, upper.thing);
        for x in [-9.0, 0.0, 9.0] {
            // (Down is y's way: the head at -40.)
            assert!(kept(&upper, [x, -39.0, 0.0]) && !kept(&lower, [x, -39.0, 0.0]));
            assert!(kept(&lower, [x, -1.0, 0.0]) && !kept(&upper, [x, -1.0, 0.0]));
        }
        // It slants: one height is in the other half at the other side.
        assert_ne!(kept(&upper, [-9.0, -15.0, 0.0]), kept(&upper, [9.0, -15.0, 0.0]));
    }

    #[test]
    fn the_upper_half_turns_about_its_middle() {
        let mut h = halves();
        h.turn = [0.0, 0.4, 1.2];
        let m = h.upper();
        let (middle, before) =
            (apply4(&m, [0.0, -30.0, 0.0, 1.0]), apply4(&h.moving, [0.0, -30.0, 0.0, 1.0]));
        assert!((0..3).all(|k| (middle[k] - before[k]).abs() < 1e-4), "{middle:?} {before:?}");
        assert_ne!(apply4(&m, point([0.0; 3])), apply4(&h.moving, point([0.0; 3])));
    }

    #[test]
    fn the_halves_part_and_fade() {
        let mut h = halves();
        let mut frames = 1;
        while !h.step() {
            frames += 1;
            if frames == WHOLE_FOR {
                assert_eq!(h.alpha, 0x80);
                assert!(h.moving[13] < h.still[13]);
            }
        }
        assert_eq!((frames, h.alpha), (WHOLE_FOR + FADES_FOR, 0));
    }
}
