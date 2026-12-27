//! Delta Attack, the Magus Sisters' together (0515 and its short form 0611; 0667 and 0668, which some bosses' scripts put in their
//! place): Cindy gathers the sky, the three rise circling
//! the targets into the clouds, weave through each other, Sandy flies ahead and calls down three falling lights; high above,
//! lightning joins the three into a triangle that closes to one point; its beam comes down on the targets again and again;
//! the sisters land and bow. The short form has only the beam and what follows it.
//!
//! Each file is one program of its own (10004ce0): a stage and a clock for each, the bodies moved by matrices of the
//! effect's, eighteen parts, a camera with a list of shots for every stage, and three pools it draws itself: sparks, the
//! images the falling lights leave behind, and bolts. The bosses' files are the same program without its special battlefields;
//! the targets become smaller in the ring. Decompiles: work/decomp/magic0515, magic0611, magic0667, magic0668.

use super::bit_parts::place_frame;
use super::camera_rig::{CameraRig, SHOT};
use super::driver::{Effect, Host};
use super::event_effects_bsil::place_block;
use super::own_commands::Ready;
use super::swallow::{turn_y, turn_z};
use super::{FieldSprite, ModelDraw, Part, RenderCall, ShapeFieldDraw, SpriteDraw, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, normalize};
use crate::et::ops::SplinePath;
use std::f32::consts::PI;

/// Where a file keeps what it reads, and what the short form does otherwise.
#[derive(Debug, PartialEq)]
pub(super) struct DeltaFile {
    /// The particle group.
    pub group: u32,
    /// The shapes of the sparks each sister leaves; of the bolts, the falling lights' images and the beam.
    sparks: [u32; 3],
    bolt: u32,
    light: u32,
    beam: u32,
    /// The images' colours, and what each one after another loses of it (a word for each sister).
    colours: u32,
    fades: u32,
    /// The part records of the sisters' own bursts.
    bursts: u32,
    /// The ways of the lights: down past Sandy, down onto the three, from the three outwards (three, five and three points
    /// each).
    ways: [u32; 3],
    /// The camera's shots for each stage; for the targets struck, by the battlefield.
    opening: u32,
    circling: u32,
    climbing: u32,
    weaving: u32,
    leading: u32,
    falling: u32,
    joining: u32,
    firing: u32,
    struck: [(u32, u32); 6],
    bowing: u32,
    /// Which sound the bows have.
    bow_sound: u32,
    short: bool,
    /// Against the bosses.
    boss: bool,
}

const WHOLE: DeltaFile = DeltaFile {
    group: 0x1027_8a80,
    sparks: [0x1027_7c60, 0x1000_c020, 0x1019_1cf0],
    bolt: 0x1034_2970,
    light: 0x1027_8a20,
    beam: 0x1027_86b0,
    colours: 0x1034_3b40,
    fades: 0x1034_2fec,
    bursts: 0x1034_3004,
    ways: [0x1034_29e0, 0x1034_3a38, 0x1034_2b78],
    opening: 0x1034_3918,
    circling: 0x1034_2d38,
    climbing: 0x1034_3c90,
    weaving: 0x1034_2f68,
    leading: 0x1034_2e98,
    falling: 0x1034_2c2c,
    joining: 0x1034_3dd8,
    firing: 0x1034_3d4c,
    struck: [
        (HUGE[0], 0x1034_3d74),
        (HUGE[1], 0x1034_2ca4),
        (WITH_OTHERS[0], 0x1034_39ec),
        (WITH_OTHERS[1], 0x1034_3c38),
        (STACKED, 0x1034_3f0c),
        (0, 0x1034_2934),
    ],
    bowing: 0x1034_3b58,
    bow_sound: 8,
    short: false,
    boss: false,
};
const SHORT: DeltaFile = DeltaFile {
    group: 0x1016_e020,
    sparks: [0x1016_d200, 0x1000_c020, 0x1008_7290],
    bolt: 0x1023_7f10,
    light: 0x1016_dfc0,
    beam: 0x1016_dc50,
    colours: 0x1023_90e0,
    fades: 0x1023_858c,
    bursts: 0x1023_85a4,
    ways: [0x1023_7f80, 0x1023_8fd8, 0x1023_8118],
    // (It never comes to the stages before the beam.)
    opening: 0,
    circling: 0x1023_82d8,
    climbing: 0x1023_9230,
    weaving: 0x1023_8508,
    leading: 0x1023_8438,
    falling: 0x1023_81cc,
    joining: 0x1023_9378,
    firing: 0x1023_92ec,
    struck: [
        (HUGE[0], 0x1023_9314),
        (HUGE[1], 0x1023_8244),
        (WITH_OTHERS[0], 0x1023_8f8c),
        (WITH_OTHERS[1], 0x1023_91d8),
        (STACKED, 0x1023_94ac),
        (0, 0x1023_7ed4),
    ],
    bowing: 0x1023_90f8,
    bow_sound: 10,
    short: true,
    boss: false,
};
/// (Its shots of the targets struck: one list, wherever it is.)
const BOSS_WHOLE: DeltaFile = DeltaFile {
    group: 0x1016_e020,
    sparks: [0x1016_d200, 0x1000_c020, 0x1008_7290],
    bolt: 0x1023_7f10,
    light: 0x1016_dfc0,
    beam: 0x1016_dc50,
    colours: 0x1023_8f48,
    fades: 0x1023_83a4,
    bursts: 0x1023_8440,
    ways: [0x1023_7f80, 0x1023_8e58, 0x1023_80c0],
    opening: 0x1023_8d60,
    circling: 0x1023_81c0,
    climbing: 0x1023_9070,
    weaving: 0x1023_83b0,
    leading: 0x1023_82e0,
    falling: 0x1023_8168,
    joining: 0x1023_9178,
    firing: 0x1023_9114,
    struck: [(0, 0x1023_7ed4); 6],
    bowing: 0x1023_8fa8,
    bow_sound: 8,
    short: false,
    boss: true,
};
const BOSS_SHORT: DeltaFile = DeltaFile { opening: 0, bow_sound: 10, short: true, ..BOSS_WHOLE };

/// The battlefields whose first target is so large that it keeps its size and has parts 4 to 7 hidden meanwhile (in the first
/// the ring is about Cindy); those whose other bodies are shown again with the targets; the one whose targets stand on each other.
const HUGE: [u32; 2] = [0x235_0000, 0x236_0000];
const WITH_OTHERS: [u32; 2] = [0x247_0000, 0x24a_0000];
const STACKED: u32 = 0x18b_0046;
const HUGE_PARTS: std::ops::Range<i32> = 4..8;
/// How large of its size in the ring a boss is once the ring is whole.
const THIRD: f32 = 1.0 / 3.0;

/// Which form a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeltaForm {
    Whole,
    Short,
    BossWhole,
    BossShort,
}

impl DeltaForm {
    pub(super) fn file(self) -> &'static DeltaFile {
        match self {
            DeltaForm::Whole => &WHOLE,
            DeltaForm::Short => &SHORT,
            DeltaForm::BossWhole => &BOSS_WHOLE,
            DeltaForm::BossShort => &BOSS_SHORT,
        }
    }
}

/// The parts, in the order they are drawn, by what they show; the sisters' own and the falling lights are three each.
const RISING: usize = 0;
const PORTAL: usize = 1;
const SKY: usize = 2;
const OWN: usize = 3;
const GATHERED: usize = 6;
const FLASH: usize = 7;
const AHEAD: usize = 8;
const ABOVE: usize = 9;
const BELOW: usize = 10;
const LIGHTS: usize = 11;
const POINT: usize = 14;
const LANDING: usize = 15;
const BOWING: usize = 16;
/// The one drawn after everything.
const BLAST: usize = 17;
const PARTS: usize = 18;

/// The image record of the ground under Cindy as she leaves. Nothing is seen of it; on the PS2 it hid what was under it, but
/// the remaster has no shader for what is asked (depth written with the extended alpha) and draws it with the plain one.
const GROUND_MODEL: u32 = 0x47;
const GROUND_ENTRY: u32 = 0x203;

/// The point high up where the lights come from, and the one her way there bends by; the point of Sandy that leads.
const SOURCE: f32 = f32::from_bits(0xc538_ab5a);
const BEND: f32 = f32::from_bits(0x44b8_ab5a);
const LEADS_BY: u32 = 0x7b;
/// The sky's turn (in the engine's angle) and size.
const SKY_TURN: i32 = 0x1555;
const SKY_SIZE: f32 = f32::from_bits(0x3d50_e560);
/// How large a body is in the ring, by its larger measure.
const SIZED: f32 = 0.025;
const SMALL: f32 = 25.0;
const RADIUS: f32 = f32::from_bits(0x42e0_a3d7);

/// The effect's pools: sparks, bolts (the first three are the triangle's sides) and images.
const SPARKS: usize = 0x100;
const BOLTS: usize = 0x200;
const SIDES: usize = 3;
const IMAGES: usize = 0x20;
/// The most of an image's copies drawn; how far apart they lie when it is told.
const COPIES: usize = 0x40;
const APART: f32 = f32::from_bits(0x3ba3_d70a);
/// Draw-parameter flags: drawn in the order they come, unsorted.
const UNSORTED: u16 = 4;
const SPARK_FLAGS: u32 = 0x0080_0000;

/// A sister's or a target's body.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Figure {
    slot: u8,
    body: u32,
    motion: u32,
    length: i32,
    /// The frames of its motion, and of its way up and down.
    frame: i32,
    way: u16,
    /// Its battle facing and the one it has now.
    faces: i16,
    turn: i16,
    width: f32,
    height: f32,
    /// Its size in the ring and the one it has now.
    ring_size: f32,
    size: f32,
    home: [f32; 4],
    place: [f32; 4],
    /// It stands by the effect's matrix.
    held: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct DeltaPart {
    part: Part,
    on: bool,
}

/// How a spark goes on: through its shape's frames where it is, or before the camera, growing and drifting.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SparkWay {
    Plays { angle: i32 },
    Drifts { grows: f32, slower: f32, velocity: [f32; 3], pull: [f32; 3] },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Spark {
    shape: u32,
    place: [f32; 4],
    size: f32,
    colour: [u8; 4],
    time: i16,
    frame: i16,
    way: SparkWay,
}

/// A line of copies running from one point to another over and over.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bolt {
    shape: u32,
    from: [f32; 4],
    to: [f32; 4],
    copies: i32,
    along: i32,
    frames: i32,
    colour: u32,
    size: f32,
    /// How often it has begun again (each copy is then another one's).
    again: u32,
}

/// Copies of a shape along a path, the first ahead, each after it smaller and fainter; over once none is drawn.
#[derive(Debug, Clone, PartialEq)]
struct Image {
    shape: u32,
    path: SplinePath,
    /// The copies of one size and colour, unless they lie at even distances.
    each: Option<u32>,
    along: i32,
    frames: i32,
    colour: u32,
    fades: u32,
    size: f32,
    shrinks: f32,
    slower: f32,
}

/// The stages the program goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Opening,
    Fades,
    Circles,
    Climbs,
    Weaves,
    Leads,
    Falls,
    Joins,
    Fires,
    Struck,
    Bows,
    Over,
}

/// The program's state.
#[derive(Debug, Clone, PartialEq)]
pub struct DeltaAttack {
    form: DeltaForm,
    id: u32,
    ready: Ready,
    /// The battlefield.
    battle: u32,
    sisters: [Figure; 3],
    targets: Vec<Figure>,
    summoner: Option<u8>,
    others: Vec<u8>,
    /// What everything goes about, and that as the effect began.
    centre: [f32; 3],
    began: [f32; 3],
    stage: Stage,
    /// The stage the last picture showed.
    shown: Stage,
    /// Whether the stage has been set up, and its clock.
    set_up: bool,
    clock: i32,
    /// The clock the stage before it ended at.
    ended_at: i32,
    camera: Option<CameraRig>,
    /// The shot the camera has, the frames since its list and since it began, and how many came before it.
    shot: u32,
    shots_clock: i32,
    shot_clock: i32,
    shots: i32,
    back_colour: [i32; 4],
    parts: Vec<DeltaPart>,
    sparks: Vec<Option<Spark>>,
    bolts: Vec<Option<Bolt>>,
    /// The first bolt that may be taken over, and the next one.
    bolts_from: usize,
    next_bolt: usize,
    images: Vec<Option<Image>>,
    /// The way ahead: how far along (none before she turns).
    ahead: Option<(SplinePath, i32)>,
    /// The way out from each of the three, and the frames of the sides between them.
    outward: [[f32; 4]; 3],
    sides: [Mat; 3],
    /// The hits still to land one by one, and the frames to the next.
    hits: i32,
    hit_wait: i32,
    /// The frames since Cindy landed.
    landed: i32,
    final_draw: bool,
    /// What the renderer lets go of before the next picture.
    releases: Vec<RenderCall>,
}

impl DeltaAttack {
    pub(super) fn new(form: DeltaForm) -> DeltaAttack {
        DeltaAttack {
            form,
            id: 0,
            ready: Ready::default(),
            battle: 0,
            sisters: [Figure::default(); 3],
            targets: Vec::new(),
            summoner: None,
            others: Vec::new(),
            centre: [0.0; 3],
            began: [0.0; 3],
            stage: Stage::Opening,
            shown: Stage::Opening,
            set_up: false,
            clock: 0,
            ended_at: 0,
            camera: None,
            shot: 0,
            shots_clock: 0,
            shot_clock: 0,
            shots: 0,
            back_colour: [0; 4],
            parts: vec![DeltaPart::default(); PARTS],
            sparks: vec![None; SPARKS],
            bolts: vec![None; BOLTS],
            bolts_from: 0,
            next_bolt: 0,
            images: vec![None; IMAGES],
            ahead: None,
            outward: [[0.0; 4]; 3],
            sides: [[0.0; 16]; 3],
            hits: 0,
            hit_wait: 0,
            landed: i32::from(i16::MAX),
            final_draw: false,
            releases: Vec::new(),
        }
    }

    fn huge(&self) -> bool {
        HUGE.contains(&self.battle)
    }

    fn go(&mut self, stage: Stage) {
        self.ended_at = self.clock;
        (self.stage, self.set_up, self.clock) = (stage, false, 0);
    }

    /// Whether the stage begins with this frame.
    fn begins(&mut self) -> bool {
        !std::mem::replace(&mut self.set_up, true)
    }

    /// 100026b0: a body's next motion.
    fn motion(f: &mut Figure, h: &mut Host, motion: u32) {
        (f.frame, f.motion) = (0, motion);
        f.length = h.api.as_deref_mut().map_or(0, |api| api.effect_motion(f.slot, motion));
    }

    fn motions(&mut self, h: &mut Host, motions: [u32; 3]) {
        for (f, m) in self.sisters.iter_mut().zip(motions) {
            DeltaAttack::motion(f, h, m);
        }
    }

    /// 100041d0: another list of shots.
    fn shots(&mut self, e: &Effect, list: u32) {
        (self.shot, self.shots_clock, self.shot_clock, self.shots) = (list, 0, 0, 0);
        self.take_shot(e);
    }

    fn take_shot(&mut self, e: &Effect) {
        if let Some(rig) = self.camera.as_mut() {
            e.rig_shot(rig, self.shot, self.shots_clock);
        }
    }

    /// 10003ef0: the camera's shots seen from the centre, turned.
    fn seen_from(&mut self, turn: i16) {
        let mut m = turn_y(-0x4000 - i32::from(turn));
        m[12..15].copy_from_slice(&self.centre);
        if let Some(rig) = self.camera.as_mut() {
            rig.set_local(m);
        }
    }

    fn shake(&mut self, reach: Option<f32>) {
        if let Some(rig) = self.camera.as_mut() {
            rig.shake(reach);
        }
    }

    fn show(slot: u8, h: &mut Host, on: bool) {
        if let Some(api) = h.api.as_deref_mut() {
            api.set_visible(slot, 2, u8::from(on));
        }
    }

    fn show_targets(&self, h: &mut Host, on: bool) {
        self.targets.iter().for_each(|t| DeltaAttack::show(t.slot, h, on));
    }

    fn show_others(&self, h: &mut Host, on: bool) {
        self.others.iter().for_each(|&slot| DeltaAttack::show(slot, h, on));
    }

    /// 10002560 / 100025d0.
    fn hits_of_all(&self, h: &mut Host, on: bool) {
        let Some(api) = h.api.as_deref_mut() else { return };
        for f in self.targets.iter().chain(&self.sisters) {
            api.body_hits(f.slot, if on { 0xff } else { 0 });
        }
    }

    /// 0x4d4 / 0x4d8 on the first target alone, once for each target.
    fn bound_effects(&self, h: &mut Host, on: bool) {
        if let (Some(t), Some(m)) = (self.targets.first(), h.et.as_deref_mut()) {
            m.status_mask(t.body, 4, 1, !on);
        }
    }

    /// 0x458: the first target's parts on the largest battlefields, and with `on` its body its own again.
    fn huge_parts(&self, h: &mut Host, hidden: bool) {
        let Some(t) = self.targets.first().filter(|_| self.huge()) else { return };
        let Some(api) = h.api.as_deref_mut() else { return };
        for part in HUGE_PARTS {
            api.set_part_hidden(t.body, part, i32::from(hidden));
        }
    }

    /// The scene off, its background black, the one it had kept.
    fn scene_off(&mut self, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        for bits in [1, 4, 0x10] {
            api.display_clear(bits);
        }
        self.back_colour = api.back_colour();
        api.set_back_colour([0; 4]);
    }

    fn scene_on(&self, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        for bits in [1, 4, 0x10] {
            api.display_set(bits);
        }
        api.set_back_colour(self.back_colour);
    }

    /// 10002c70: the targets in a ring about the centre, looking out; where they stand on each other, one over another.
    fn ring_targets(&mut self, radius: f32, angle: i32) {
        let centre = self.centre;
        if self.battle != STACKED {
            ring(&mut self.targets, centre, radius, angle, 0);
            return;
        }
        let Some(first) = self.targets.first().copied() else { return };
        let k = first.size / first.ring_size * 0.5;
        for (n, t) in self.targets.iter_mut().enumerate() {
            let at = |c: usize| if n == 0 { centre[c] } else { (t.home[c] - first.home[c]) * k + centre[c] };
            t.place = [at(0), at(1), at(2), 1.0];
            t.turn = 0;
        }
    }

    /// 10003a20's and 100034b0's, 100038e0's and 10003e90's pools emptied.
    fn no_sparks(&mut self) {
        for (n, s) in self.sparks.iter_mut().enumerate() {
            if let Some(s) = s.take() {
                self.releases.push(RenderCall::SpriteRelease { index: n as u32, shape: s.shape });
            }
        }
    }

    fn no_images(&mut self) {
        for n in 0..IMAGES {
            self.releases.push(RenderCall::Release { object: image_entry(n) });
            self.images[n] = None;
        }
    }

    fn no_bolts(&mut self) {
        self.bolts.fill(None);
        (self.bolts_from, self.next_bolt) = (0, 0);
    }

    /// The bolt after the last one, the oldest taken over.
    fn bolt(&mut self, bolt: Bolt) {
        self.bolts[self.next_bolt] = Some(bolt);
        self.next_bolt += 1;
        if BOLTS <= self.next_bolt {
            self.next_bolt = self.bolts_from;
        }
    }

    fn image(&mut self, n: usize, image: Image) {
        self.releases.push(RenderCall::Release { object: image_entry(n) });
        self.images[n] = Some(image);
    }

    /// The sister a side of the triangle goes to from another.
    fn next_sister(&self, n: usize) -> [f32; 4] {
        self.sisters[if n < 2 { n + 1 } else { 0 }].place
    }

    /// The part of each sister's own where she is.
    fn own_parts_there(&mut self) {
        for (n, f) in self.sisters.iter().enumerate() {
            self.parts[OWN + n].part.place[..4].copy_from_slice(&f.place);
        }
    }
}

impl Figure {
    /// 100029a0: a body as it stands, and how large it is to be in the ring.
    fn new(h: &Host, slot: u8, file: &DeltaFile, battle: u32) -> Figure {
        let Some(api) = h.api.as_deref() else { return Figure { slot, ..Figure::default() } };
        let body = api.chr_handle(slot);
        let home = api.home_place_now(slot);
        let faces = (api.battle_facing(slot) * 32768.0 / PI) as i32 as i16;
        let (width, height) = (api.reach(slot), api.chr_height(slot));
        let larger = if width <= height { height } else { width };
        let fits = if larger <= SMALL {
            0.001
        } else if file.boss || HUGE.contains(&battle) {
            SIZED / larger
        } else if battle == STACKED {
            0.0005
        } else {
            SIZED / larger * 0.66
        };
        let size = api.chr_scale(body, slot, true)[1] * api.data_scale(body) * fits;
        Figure {
            slot,
            body,
            faces,
            turn: faces,
            width,
            height,
            ring_size: size,
            size,
            home,
            place: home,
            ..Figure::default()
        }
    }

    /// 100026f0: its matrix by its place, turn and size.
    fn stand(&self) -> Mat {
        let mut m = turn_y(-0x4000 - i32::from(self.turn));
        m[..12].iter_mut().for_each(|v| *v *= self.size);
        m[12..16].copy_from_slice(&self.place);
        m
    }

    fn hold(&mut self, h: &mut Host) {
        self.held = true;
        if let Some(api) = h.api.as_deref_mut() {
            api.set_org(self.body, Some(self.stand()));
        }
    }

    fn let_go(&mut self, h: &mut Host) {
        self.held = false;
        if let Some(api) = h.api.as_deref_mut() {
            api.set_org(self.body, None);
        }
    }

    /// 100028f0: back at its battle place.
    fn back_home(&self, h: &mut Host) {
        if let Some(api) = h.api.as_deref_mut() {
            api.set_place(self.slot, self.home);
            api.face(self.slot, f32::from(self.faces) * PI * f32::from_bits(0x3800_0000));
        }
    }
}

/// 10002b70: bodies in a ring about a centre from an angle on, each turned out by as much again; one alone in its middle.
fn ring(figures: &mut [Figure], centre: [f32; 3], radius: f32, angle: i32, turn: i32) {
    let n = figures.len() as i32;
    if let [one] = figures {
        one.place = [centre[0], centre[1], centre[2], 1.0];
        one.turn = turn as i16;
        return;
    }
    for (k, f) in figures.iter_mut().enumerate() {
        let a = k as i32 * 0x10000 / n + angle;
        let at = a & 0xffff;
        f.place = [sine(at + 0x4000) * radius + centre[0], centre[1], sine(at) * radius + centre[2], 1.0];
        f.turn = (turn + a) as i16;
    }
}

/// The engine's sine of an angle in turns of 0x10000.
fn sine(angle: i32) -> f32 {
    crate::traced_tables::sine()[(angle >> 4 & 0xfff) as usize]
}

/// The renderer's name for an image.
fn image_entry(n: usize) -> u32 {
    0x5de1_7a00 + n as u32
}

/// The renderer's names for a bolt's copies (the sparks' come before them).
fn bolt_entry(n: usize) -> u32 {
    (SPARKS + n * 0x40) as u32
}

fn cross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0], 0.0]
}

fn plus(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| if k == 3 { 1.0 } else { a[k] + b[k] })
}

/// One draw of the master generator in [0, 1) (0x4cc, less 1).
fn unit(h: &mut Host) -> f32 {
    f32::from_bits((h.master_random() & 0x7f_ffff) + 0x3f80_0000) - 1.0
}

/// The same grey in all four bytes of a colour.
fn grey(v: i32) -> u32 {
    v as u32 * 0x0101_0101
}

impl Effect {
    /// 10004230: the start, with the effect's id.
    pub(super) fn delta_start(&mut self, d: &mut DeltaAttack, h: &mut Host, id: u32) {
        *d = DeltaAttack::new(d.form);
        d.id = id;
        let Some(api) = h.api.as_deref() else { return };
        let file = d.form.file();
        d.battle = if file.boss { 0 } else { api.battle_label() };
        let slot = id as u8;
        let monster = (0x14..0x1c).contains(&slot);
        let sisters =
            if monster { [slot, slot - 1, slot.wrapping_sub(2)] } else { [slot, slot + 1, slot + 2] };
        d.sisters = sisters.map(|s| Figure::new(h, s, file, d.battle));
        let (mut x, mut z) = (0.0f32, 0.0f32);
        for f in &d.sisters {
            z += f.home[2];
            x += f.home[0];
        }
        let ground = h.api.as_deref().map_or(0.0, |api| api.chr_ground(d.sisters[0].body));
        d.centre = [x / 3.0, ground, z / 3.0];
        if d.battle == HUGE[0] {
            (d.centre[0], d.centre[2]) = (d.sisters[0].place[0], d.sisters[0].place[2]);
        }
        d.began = d.centre;
        let Some(api) = h.api.as_deref_mut() else { return };
        let targets = api.target_list(slot);
        d.summoner = (!monster).then(|| api.summoner(slot));
        let listed = api.battle_list(0x10);
        d.targets = targets.iter().map(|&s| Figure::new(h, s, file, d.battle)).collect();
        d.others = listed
            .into_iter()
            .filter(|s| !sisters.contains(s) && !targets.contains(s) && d.summoner != Some(*s))
            .collect();
        d.hits = d.targets.len() as i32 * 5;
        if let Some(api) = h.api.as_deref_mut() {
            let mut rig = CameraRig::start_for(api, 8, false);
            rig.turn_on();
            d.camera = Some(rig);
        }
        d.final_draw = true;
    }

    /// 100049d0: the stop.
    pub(super) fn delta_stop(&mut self, d: &mut DeltaAttack) {
        d.no_images();
        d.no_bolts();
        d.no_sparks();
    }

    /// 10004ce0: a frame of the program.
    pub(super) fn delta_run(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        if !d.ready.step(h, d.id) {
            return;
        }
        match d.stage {
            Stage::Opening if d.form.file().short => self.delta_short_opening(d, h),
            Stage::Opening => self.delta_opening(d, h),
            Stage::Fades => {
                let p = &d.parts[PORTAL].part;
                if p.length as i32 - 0x2d000 <= p.time {
                    d.go(Stage::Circles);
                }
            }
            Stage::Circles => self.delta_circles(d, h),
            Stage::Climbs => self.delta_climbs(d, h),
            Stage::Weaves => self.delta_weaves(d, h),
            Stage::Leads => self.delta_leads(d, h),
            Stage::Falls => self.delta_falls(d, h),
            Stage::Joins => self.delta_joins(d, h),
            Stage::Fires => self.delta_fires(d, h),
            Stage::Struck => self.delta_struck(d, h),
            Stage::Bows => self.delta_bows(d, h),
            Stage::Over => self.delta_over(d, h),
        }
        d.images.iter_mut().flatten().for_each(|i| i.along += 1);
        for f in d.sisters.iter_mut().chain(&mut d.targets) {
            f.frame += 1;
        }
        let now = d.shots_clock;
        d.shots_clock += 1;
        if d.shot != 0 {
            d.shot_clock += 1;
            if now == self.space.u32(d.shot + 0x24) as i32 {
                d.shots += 1;
                d.shot += SHOT;
                d.shot_clock = 0;
                d.take_shot(self);
            }
        }
        if let Some(api) = h.api.as_deref_mut() {
            for f in d.sisters.iter().chain(&d.targets).filter(|f| f.held) {
                api.set_org(f.body, Some(f.stand()));
            }
        }
        if d.shot != 0
            && let Some(mut rig) = d.camera.take()
        {
            self.rig_step(&mut rig, h);
            d.camera = Some(rig);
        }
    }

    /// 100021b0: a part begun at a place, turned (in the engine's angle), so large.
    fn delta_part(
        &mut self,
        d: &mut DeltaAttack,
        h: &mut Host,
        n: usize,
        record: u32,
        at: [f32; 3],
        turn: i32,
        size: f32,
    ) {
        let mut part = self.event_part(h, record);
        part.place = place_block(at, [0, turn, 0], size);
        d.parts[n] = DeltaPart { part, on: true };
    }

    fn delta_free(&mut self, d: &mut DeltaAttack, h: &mut Host, parts: &[usize]) {
        for &n in parts {
            self.event_part_free(h, &mut d.parts[n].part);
            d.parts[n].on = false;
        }
    }

    fn delta_shaken(&mut self, h: &mut Host, n: u32) {
        let bosses = matches!(self.magic, 667 | 668);
        let table = relocate::oef2_get(&self.space, self.layout.oef2, 5, u32::from(bosses));
        let bytes = super::sdk::vibration_bytes(&self.space, table, n);
        if let Some(api) = h.api.as_deref_mut() {
            api.vibration(7, n, bytes);
        }
    }

    /// 0x378: the file's next textures loaded over the ones before them (`first` to `last`).
    fn delta_textures(&self, h: &mut Host, first: u16, last: i16) {
        if let Some(m) = h.et.as_deref_mut() {
            crate::et::ops::texture_variant(&mut m.texture_variant, self.magic, first, last);
        }
    }

    /// 10003d90: four sparks on elements of a sister's body.
    fn delta_sparks(&mut self, d: &mut DeltaAttack, h: &mut Host, n: usize) {
        let shape = d.form.file().sparks[n];
        let body = d.sisters[n].body;
        let elements = h.api.as_deref().map_or(0, |a| a.element_count(body)) as i32;
        for _ in 0..4 {
            let Some(slot) = d.sparks.iter().position(Option::is_none) else { return };
            let size = unit(h) * 0.06;
            let angle = i32::from(h.master_random() as u16 as i16);
            let element = (unit(h) * elements as f32) as i32 as u32;
            let at = h.api.as_deref().and_then(|a| a.element_place(body, element)).unwrap_or([0.0; 3]);
            d.sparks[slot] = Some(Spark {
                shape,
                place: [at[0], at[1], at[2], 1.0],
                size,
                colour: [0x80, 0x80, 0x80, 0x40],
                time: 0,
                frame: 0,
                way: SparkWay::Plays { angle },
            });
        }
    }

    /// The colour of a sister's falling light and what its images lose of it.
    fn delta_light(&self, d: &DeltaAttack, n: usize, points: &[[f32; 4]], frames: i32, each: u32) -> Image {
        let file = d.form.file();
        let word = |table: u32| self.space.u32(table + 4 * n as u32);
        Image {
            shape: file.light,
            path: SplinePath::new(points),
            each: Some(each),
            along: 0,
            frames,
            colour: word(file.colours),
            fades: word(file.fades),
            size: 2.0,
            shrinks: f32::from_bits(0xbe4c_cccd),
            slower: f32::from_bits(0x3d23_d70a),
        }
    }

    fn delta_point(&self, at: u32) -> [f32; 4] {
        std::array::from_fn(|k| self.space.f32(at + 4 * k as u32))
    }

    /// Stage 0: Cindy gathers the sky and sinks into the ground; the camera shakes with it.
    fn delta_opening(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        if d.begins() {
            d.huge_parts(h, true);
            self.delta_shaken(h, 0);
            d.show_targets(h, false);
            d.bound_effects(h, false);
            for f in &d.sisters[1..] {
                DeltaAttack::show(f.slot, h, false);
            }
            if let Some(slot) = d.summoner {
                DeltaAttack::show(slot, h, false);
            }
            d.show_others(h, false);
            d.sisters.iter_mut().for_each(|f| f.hold(h));
            d.targets.iter_mut().for_each(|f| f.hold(h));
            DeltaAttack::motion(&mut d.sisters[0], h, 0xc0);
            // (The clock runs down from the motion's length.)
            d.clock = d.sisters[0].length;
            d.sisters[0].place = [d.centre[0], d.centre[1], d.centre[2], 1.0];
            d.seen_from(d.sisters[0].turn);
            d.shots(self, d.form.file().opening);
        }
        if d.shots == 2 && d.shot_clock == 0 {
            d.hits_of_all(h, false);
        }
        let turn = i32::from(d.sisters[0].turn);
        if d.clock == 0x3e {
            self.own_sound(h, 0);
            self.delta_part(d, h, RISING, 0xa, d.centre, turn, 0.2);
        } else if d.clock == 0x19 {
            let cindy = d.sisters[0];
            if let Some(api) = h.api.as_deref_mut() {
                d.centre = api.element_place(cindy.body, 5).unwrap_or(d.centre);
                d.centre[1] = api.chr_ground(cindy.body) - 0.1;
                api.set_draw_situation(cindy.body, 1);
            }
            self.delta_part(d, h, PORTAL, 0xc, d.centre, turn, f32::from_bits(0x3db8_51ec));
        }
        d.shake((6..0x16).contains(&d.clock).then(|| (d.clock - 6) as f32 / 15.0));
        d.clock -= 1;
        if d.clock == 0 {
            DeltaAttack::motion(&mut d.sisters[0], h, 0xc1);
            d.go(Stage::Fades);
        }
    }

    /// Stage 0 of the short form: the picture goes dark, then the beam.
    fn delta_short_opening(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        if d.begins() {
            d.show_targets(h, false);
            self.delta_textures(h, 0, 0x1d);
            d.huge_parts(h, true);
        }
        d.clock += 1;
        if d.clock < 0x14 {
            return;
        }
        d.scene_off(h);
        d.bound_effects(h, false);
        if let Some(slot) = d.summoner {
            DeltaAttack::show(slot, h, false);
        }
        d.show_others(h, false);
        for f in &d.sisters {
            DeltaAttack::show(f.slot, h, false);
        }
        d.go(Stage::Fires);
    }

    /// Stage 3: the targets small in a ring in the sky, the sisters circling them, then away.
    fn delta_circles(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let file = d.form.file();
        if d.begins() {
            self.delta_free(d, h, &[PORTAL]);
            self.delta_textures(h, 0, 3);
            d.centre = [0.0; 3];
            d.seen_from(0);
            d.shots(self, file.circling);
            if let Some(api) = h.api.as_deref_mut() {
                api.set_draw_situation(d.sisters[0].body, 0);
            }
            d.scene_off(h);
            d.hits_of_all(h, false);
            for f in &d.sisters {
                DeltaAttack::show(f.slot, h, true);
            }
            d.show_targets(h, true);
            d.motions(h, [0xc2, 0xc0, 0xc0]);
            ring(&mut d.sisters, d.centre, 100.0, 0, 0x8000);
            d.ring_targets(25.0, 0);
            self.delta_sky(d, h);
        }
        let faded = d.clock - 0xcd;
        let left = if faded < 1 {
            1.0
        } else if faded < 0x3c {
            (0x3c - faded) as f32 / 60.0
        } else {
            0.0f32
        };
        if d.clock == 0 {
            self.own_sound(h, 1);
        }
        let left = left.sqrt();
        d.clock += 1;
        match d.clock {
            0x5a => {
                for n in 0..3 {
                    let f = d.sisters[n];
                    let out = apply4(&turn_y(-i32::from(f.turn)), [f.width * 2.0, 0.0, 0.0, 1.0]);
                    let at = [out[0] + f.place[0], f.place[1] - f.height * 0.25, f.place[2] + out[2]];
                    let record = self.space.u32(file.bursts + 4 * n as u32);
                    self.delta_part(d, h, OWN + n, record, at, -0x4000 - i32::from(f.turn), 0.5);
                }
            }
            0x6e => self.delta_part(d, h, GATHERED, 0x10, [0.0; 3], 0, 0.5),
            0xd7 => self.delta_part(d, h, FLASH, 2, [0.0; 3], -SKY_TURN, 0.5),
            0x116 => self.delta_free(d, h, &[GATHERED]),
            _ => {}
        }
        if d.clock == 0x104 {
            d.motions(h, [0xc3, 0xc1, 0xc1]);
        }
        if 0x104 <= d.clock {
            for n in 0..3 {
                // Each leaves from its frame of the first motion on, then goes on in the next.
                let (first, next, from, up) =
                    [(0xc3, 0xc4, 0x16, 1.5), (0xc1, 0xc2, 0x13, 5.0), (0xc1, 0xc2, 0x1b, 5.0)][n];
                let f = &mut d.sisters[n];
                let leaves = if f.motion == first {
                    if from < f.frame && f.frame == f.length {
                        DeltaAttack::motion(f, h, next);
                        true
                    } else {
                        from < f.frame
                    }
                } else {
                    f.motion == next
                };
                if leaves {
                    self.delta_sparks(d, h, n);
                    d.sisters[n].place[1] -= up;
                }
            }
        }
        if 0xcc < d.clock {
            d.parts[GATHERED].part.place[8..11].fill(left * 0.5);
        }
        let shrunk = left * 0.5 + 0.5;
        d.ring_targets(shrunk * 25.0, d.clock << 8);
        let size = if file.boss { shrunk / 3.0 + THIRD } else { shrunk };
        d.targets.iter_mut().for_each(|t| t.size = t.ring_size * size);
        if 0x13f < d.clock {
            d.go(Stage::Climbs);
        }
    }

    fn delta_sky(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let at = [d.centre[0], -410.0, d.centre[2]];
        self.delta_part(d, h, SKY, 0, at, SKY_TURN, SKY_SIZE);
    }

    /// Stage 6: up through the clouds, seen from below and then beside them.
    fn delta_climbs(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        if d.begins() {
            self.delta_textures(h, 5, 9);
            d.centre[1] = -400.0;
            d.seen_from(0);
            d.shots(self, d.form.file().climbing);
            d.no_sparks();
            d.show_targets(h, false);
            d.sisters[0].turn = 0x5400;
            d.sisters[1].turn = 0x6800;
            d.sisters[2].turn = -0x400;
            d.abreast();
        }
        if d.clock == 0 {
            self.own_sound(h, 2);
        }
        if d.clock == 0x2d {
            d.no_sparks();
            d.sisters[0].turn = 0x4000;
            d.abreast();
        }
        for (n, up) in [1.5, 5.0, 5.0].into_iter().enumerate() {
            self.delta_sparks(d, h, n);
            d.sisters[n].place[1] -= up;
        }
        d.clock += 1;
        if 0x68 < d.clock {
            d.go(Stage::Weaves);
        }
    }

    /// Stage 8: they weave up and down through each other; Mindy strikes, the three light up.
    fn delta_weaves(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        if d.begins() {
            d.shots(self, d.form.file().weaving);
            d.no_sparks();
            d.sisters.iter_mut().for_each(|f| f.way = 0);
            ring(&mut d.sisters, d.centre, 72.0, 1, 0x8000);
            d.sisters[0].place[1] = -275.0;
        }
        if d.clock == 0x55 {
            self.own_sound(h, 3);
        }
        for n in 0..3 {
            // Its motions from one to another, the frame of its way it turns at, the frames the turn and the way take.
            let (first, turns, turn_frames, frames) =
                if n == 0 { (0xc4, 0x32, 0x2c, 0x5e) } else { (0xc2, 0x14, 0x1e, 0x32) };
            let f = &mut d.sisters[n];
            let way = i32::from(f.way);
            let swings = if f.motion == first {
                if way == turns {
                    DeltaAttack::motion(f, h, first + 1);
                }
                Some(0)
            } else if f.motion == first + 1 {
                if f.frame < f.length {
                    Some((way - turns) * 0x8000 / turn_frames)
                } else {
                    DeltaAttack::motion(f, h, first + 2);
                    None
                }
            } else {
                if n == 2 && f.motion == 0xc5 && f.length <= f.frame {
                    DeltaAttack::motion(f, h, 0xc6);
                }
                None
            };
            if let Some(swing) = swings {
                self.delta_sparks(d, h, n);
                let up = (1.0 - sine(way * 0x4000 / frames)) * -275.0;
                d.sisters[n].place[1] = -550.0 - up - (sine(swing + 0x4000) + 1.0) * 20.0;
            }
            d.sisters[n].way = d.sisters[n].way.wrapping_add(1);
        }
        match d.clock {
            0x69 => {
                self.delta_shaken(h, 1);
                DeltaAttack::motion(&mut d.sisters[2], h, 0xc5);
            }
            0x7d => {
                let p = d.sisters[2].place;
                self.delta_part(d, h, AHEAD, 0xd, [p[0], p[1] + 8.0, p[2]], 0, 0.05);
            }
            0xa5 => {
                for n in 0..3 {
                    let p = d.sisters[n].place;
                    let size = f32::from_bits(0x3dac_0831);
                    self.delta_part(d, h, OWN + n, 0x12, [p[0], p[1], p[2]], 0, size);
                }
            }
            0xe1 => self.delta_textures(h, 10, 0xe),
            _ => {}
        }
        d.clock += 1;
        if 0x108 < d.clock {
            d.go(Stage::Leads);
        }
    }

    /// Stage 9: Sandy sends a light up to the source; three come down from there.
    fn delta_leads(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let file = d.form.file();
        if d.begins() {
            self.delta_free(d, h, &[FLASH]);
            d.shots(self, file.leading);
            self.delta_part(d, h, ABOVE, 5, [0.0, SOURCE, 0.0], 0, f32::from_bits(0x3e48_b3b3));
            DeltaAttack::motion(&mut d.sisters[1], h, 0xc5);
            d.ahead = None;
        }
        if d.clock == 0 {
            self.own_sound(h, 4);
        }
        let sandy = d.sisters[1];
        let leads = |h: &Host| {
            h.api.as_deref().and_then(|a| a.element_place(sandy.body, LEADS_BY)).unwrap_or([0.0; 3])
        };
        match sandy.motion {
            0xc5 if sandy.frame == sandy.length - 10 => self.delta_part(d, h, AHEAD, 7, [0.0; 3], 0, 0.05),
            0xc5 if sandy.length <= sandy.frame => DeltaAttack::motion(&mut d.sisters[1], h, 0xc6),
            0xc6 if 0x1b < sandy.frame => DeltaAttack::motion(&mut d.sisters[1], h, 0xc7),
            0xc7 if 0x16 < sandy.frame && d.ahead.is_none() => {
                let [x, y, z] = leads(h);
                let bend = [x * 0.7 + 0.0, y * 0.5 - BEND, z * 0.7 + 0.0, 1.0];
                let path = SplinePath::new(&[[x, y, z, 1.0], bend, [0.0, SOURCE, 0.0, 1.0]]);
                d.ahead = Some((path, 0));
            }
            _ => {}
        }
        if d.parts[AHEAD].on {
            let at = match &mut d.ahead {
                None => Some(leads(h)),
                Some((path, along)) if *along < 0x33 => {
                    *along += 1;
                    Some(path.at((*along - 1) as f32 / 50.0))
                }
                Some(_) => None,
            };
            match at {
                Some(at) => d.parts[AHEAD].part.place[..3].copy_from_slice(&at),
                None => self.delta_free(d, h, &[AHEAD]),
            }
            d.parts[AHEAD].part.place[3] = 1.0;
        }
        if d.clock == 0x83 {
            self.own_sound(h, 5);
            self.delta_part(d, h, BELOW, 4, [0.0, SOURCE, 0.0], 0, 1.1);
        } else if d.clock == 0x97 {
            for n in 0..3 {
                let at = file.ways[0] + 0x30 * n as u32;
                let points: [[f32; 4]; 3] = std::array::from_fn(|k| self.delta_point(at + 0x10 * k as u32));
                let [x, y, z, _] = points[0];
                self.delta_part(d, h, LIGHTS + n, 3, [x, y, z], 0, 1.2);
                let image = self.delta_light(d, n, &points, 0x4c, 4);
                d.image(n, image);
            }
        }
        d.clock += 1;
        if 0xbd < d.clock {
            d.go(Stage::Falls);
        }
    }

    /// Stage 0xd: the lights come down to the three.
    fn delta_falls(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let file = d.form.file();
        if d.begins() {
            d.centre[1] = -2400.0;
            d.seen_from(0);
            self.delta_textures(h, 0xf, 0xf);
            d.motions(h, [0xc6, 0xc4, 0xc4]);
            d.no_images();
            ring(&mut d.sisters, d.centre, 72.0, 0, 0x8000);
            self.delta_free(d, h, &[ABOVE]);
            d.shots(self, file.falling);
            d.own_parts_there();
            for n in 0..3 {
                let at = file.ways[1] + 0x50 * n as u32;
                let mut points: [[f32; 4]; 4] =
                    std::array::from_fn(|k| self.delta_point(at + 0x10 * k as u32));
                points[3] = d.sisters[n].place;
                let image = self.delta_light(d, n, &points, 0x40, 2);
                d.image(n, image);
            }
            self.delta_part(d, h, FLASH, 0x15, [0.0; 3], 0, 0.5);
        }
        d.clock += 1;
        if 0x3b < d.clock {
            d.go(Stage::Joins);
        }
    }

    /// Stage 0x10: lightning between the three, the sides of the triangle brighter and brighter; it closes to a point, and the
    /// beam leaves it downwards.
    fn delta_joins(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let file = d.form.file();
        if d.begins() {
            d.no_images();
            d.centre[1] = -1000.0;
            d.seen_from(0);
            ring(&mut d.sisters, d.centre, RADIUS, 0, 0x8000);
            self.delta_free(d, h, &[FLASH, ABOVE]);
            d.shots(self, file.joining);
            d.own_parts_there();
            for n in 0..3 {
                let p = d.sisters[n].place;
                let out = normalize([p[0], 0.0, p[2], 0.0]);
                d.outward[n] = out;
                let points = [
                    [p[0] * 8.0, p[1], p[2] * 8.0, 1.0],
                    [p[0] * 4.0, p[1], p[2] * 4.0, 1.0],
                    [out[0] * 10.0 + p[0], p[1], out[2] * 10.0 + p[2], 1.0],
                ];
                let image = self.delta_light(d, n, &points, 0x14, 8);
                d.image(n, image);
            }
            self.delta_free(d, h, &[LIGHTS, LIGHTS + 1, LIGHTS + 2]);
        }
        if d.clock == 0 {
            self.own_sound(h, 6);
        }
        if d.clock == 0x14 {
            self.delta_sides(d, h);
        }
        let joined = d.clock - 0x14;
        if 0 <= joined {
            if joined < 100 {
                self.delta_lightning(d, h, joined);
            }
            if d.clock < 0xb8 {
                d.bolts_on(joined);
            }
            if d.clock == 0x96 {
                self.delta_textures(h, 0x14, 0x18);
                for f in &d.sisters {
                    DeltaAttack::show(f.slot, h, false);
                }
            }
            d.closes(d.clock - 0x96);
            d.sides_fade(d.clock - 0xbe);
            match d.clock {
                0xb8 => self.delta_part(d, h, POINT, 0xf, [0.0, d.centre[1], 0.0], 0, 0.4),
                0xc2 => {
                    self.delta_free(d, h, &[OWN, OWN + 1, OWN + 2]);
                    d.no_images();
                }
                0x112 => {
                    let [x, y, z] = d.centre;
                    let points = [[x, y, z, 1.0], [x, y + 2000.0, z, 1.0]];
                    d.image(0, beam(file.beam, &points, 0x3c, 8, 0x1080_8ca0, 0, 4.0));
                    self.delta_part(d, h, BELOW, 0xe, [0.0, y + 100.0, 0.0], 0, 1.0);
                }
                _ => {}
            }
        }
        d.clock += 1;
        if 0x12f < d.clock {
            d.go(Stage::Fires);
        }
    }

    /// The bursts on the three, and the sides of the triangle: the frame of each, and the bolt that runs along it.
    fn delta_sides(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let shape = d.form.file().beam;
        for n in 0..3 {
            let (from, to, out) = (d.sisters[n].place, d.next_sister(n), d.outward[n]);
            let at = [out[0] * 10.0 + from[0], from[1], out[2] * 10.0 + from[2]];
            let angle = f64::from(out[0]).atan2(f64::from(out[2])) as f32;
            let turn = (angle * 32768.0 / PI) as i32 & 0xffff;
            self.delta_part(d, h, LIGHTS + n, 0x14, at, turn, 0.5);
            let along = normalize(std::array::from_fn(|k| to[k] - from[k]));
            let across = normalize([along[2], 0.0, -along[0], 0.0]);
            let up = normalize(cross(along, across));
            let m = &mut d.sides[n];
            *m = [0.0; 16];
            for (row, v) in [across, up, along].into_iter().enumerate() {
                m[row * 4..row * 4 + 3].copy_from_slice(&v[..3]);
            }
            m[15] = 1.0;
            d.bolt(Bolt { shape, from, to, copies: 1, along: 0, frames: 10, colour: 0, size: 5.0, again: 0 });
        }
        d.bolts_from = SIDES;
    }

    /// Bolts jumping from one of the three to the next, there and back; now and then a slow one far around.
    fn delta_lightning(&mut self, d: &mut DeltaAttack, h: &mut Host, joined: i32) {
        let shape = d.form.file().bolt;
        let times = if joined == 0 { 0x20 } else { (joined >> 3) + 2 };
        let sizes = (joined as f32 / 100.0 + 3.0) * 0.025;
        let lasts = (60.0 - (joined as f32 / 100.0) * 24.0) * 0.25;
        let slow_ones = (0..0x45).contains(&(joined - 1));
        let mut n = d.clock;
        for _ in 0..times {
            for side in 0..3 {
                let (from, to, m) = (d.sisters[side].place, d.next_sister(side), d.sides[side]);
                for back in [false, true] {
                    let x = (unit(h) - 0.5) * 2.0;
                    let y = (unit(h) - 0.5) * 2.0;
                    let z = unit(h) + 0.2;
                    let slow = slow_ones && n & 0x1f == 0;
                    let further = |v: f32| match slow {
                        true if v <= 0.0 => v - 1.0,
                        true => v + 1.0,
                        false => v,
                    };
                    let [x, y, z, _] = normalize([further(x), further(y), z, 0.0]).map(|v| v * 20.0);
                    let at = |v: [f32; 3]| apply4(&m, [v[0], v[1], v[2], 1.0]);
                    let start = plus(from, at([x, y, z]));
                    let end = plus(to, at([x, y, -z]));
                    let around = at([x * 2.0, y * 2.0, 0.0]);
                    let size = unit(h) * 3.0 * sizes;
                    let frames = (unit(h) * 3.0 * lasts) as i32;
                    if slow {
                        let middle = std::array::from_fn(|k| (from[k] + to[k]) * 0.5);
                        let mut points = [start, plus(middle, around), end];
                        if !back {
                            points.reverse();
                        }
                        if let Some(free) = (SIDES..IMAGES).find(|&k| d.images[k].is_none()) {
                            d.image(
                                free,
                                Image {
                                    shape,
                                    path: SplinePath::new(&points),
                                    each: None,
                                    along: 0,
                                    frames: (frames >> 2) + 5,
                                    colour: 0x8080_8ca0,
                                    fades: 0x0404_0404,
                                    size: f32::from_bits(0x3d4c_cccd),
                                    shrinks: f32::from_bits(0x3acc_cccd),
                                    slower: 0.0,
                                },
                            );
                        }
                    } else {
                        let (from, to) = if back { (end, start) } else { (start, end) };
                        let colour = 0x4080_8080;
                        d.bolt(Bolt { shape, from, to, copies: 1, along: 0, frames, colour, size, again: 0 });
                    }
                    n += 1;
                }
            }
        }
    }

    /// Stage 0x15: the beam comes down on the targets' ring, and hits them one by one.
    fn delta_fires(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let file = d.form.file();
        // (The short form begins half a second later, out of the dark.)
        let later = if file.short { 0x1e } else { 0 };
        if d.begins() {
            self.delta_textures(h, 0x1e, 0x20);
            d.no_images();
            d.centre = [0.0; 3];
            d.seen_from(0);
            if file.short {
                let size = if file.boss { THIRD } else { 0.5 };
                d.targets.iter_mut().for_each(|t| t.size = t.ring_size * size);
                d.sisters.iter_mut().for_each(|f| f.hold(h));
                d.targets.iter_mut().for_each(|f| f.hold(h));
                self.delta_sky(d, h);
            } else {
                self.delta_free(d, h, &[BELOW, POINT, ABOVE]);
            }
            d.shots(self, file.firing);
            self.delta_part(d, h, FLASH, 0x15, [0.0; 3], 0, 0.5);
            d.show_targets(h, true);
            d.ring_targets(10.0, 0);
        }
        if d.clock == 0 {
            if !file.short {
                self.own_sound(h, 7);
            }
            self.delta_shaken(h, 2);
        }
        if file.short && d.clock == 5 {
            self.own_sound(h, 9);
        }
        if d.clock == later {
            let points = [[0.0, -2000.0, 0.0, 1.0], [0.0, 0.0, 0.0, 1.0]];
            d.image(
                0,
                beam(file.beam, &points, 0xf, 4, 0x4080_8ca0, 0x0200_0000, f32::from_bits(0x40b3_3333)),
            );
        }
        let fired = d.clock - later;
        if (0xf..0x1e).contains(&fired) {
            d.shake(Some((1.0 - (fired - 0xf) as f32 / 15.0) * 5.0));
        } else if fired < 0x37 {
            d.shake(None);
        } else {
            d.shake(Some(1.0 - (d.clock / 0x96) as f32));
            self.delta_hits(d, h);
        }
        match fired {
            0xf => {
                self.delta_part(d, h, BLAST, 8, [0.0; 3], 0, 2.0);
                self.delta_part(d, h, BELOW, 0x17, [0.0; 3], 0, 2.0);
            }
            0x37 => self.delta_part(d, h, POINT, 1, [0.0; 3], 0, 2.0),
            0x3d => {
                self.delta_free(d, h, &[FLASH]);
                d.show_targets(h, false);
            }
            _ => {}
        }
        d.clock += 1;
        if 0xcc < d.clock - later {
            d.go(Stage::Struck);
        }
    }

    /// The hits landing one after another among the targets (not in the first of the engine's variants).
    fn delta_hits(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        if h.api.as_deref().is_none_or(|api| api.summon_variant() == 1) {
            return;
        }
        let n = d.targets.len() as i32;
        if d.hit_wait == 0 && 0 < d.hits && 0 < n {
            d.hit_wait = ((unit(h) * 10.0 + 20.0) / n as f32) as i32;
            let target = d.targets[(d.hits % n) as usize].slot;
            if let Some(api) = h.api.as_deref_mut() {
                api.set_damage_all(d.id as u8, i32::from(target), 0);
            }
            d.hits -= 1;
        }
        d.hit_wait -= 1;
    }

    /// Stage 0x17: the targets at their places again, embers before the camera, the last hits.
    fn delta_struck(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let file = d.form.file();
        if d.begins() {
            d.no_images();
            d.no_sparks();
            d.hits_of_all(h, true);
            self.delta_textures(h, 0x23, 0x24);
            self.delta_free(d, h, &[SKY, FLASH, BELOW, POINT]);
            d.scene_on(h);
            d.bound_effects(h, true);
            let (mut least, mut most) = ([1e17f32; 2], [-1e17f32; 2]);
            for t in &mut d.targets {
                for (k, v) in [t.home[0], t.home[2]].into_iter().enumerate() {
                    least[k] = least[k].min(v);
                    most[k] = most[k].max(v);
                }
                t.place = t.home;
                t.turn = t.faces;
                if let Some(api) = h.api.as_deref_mut() {
                    let scale = api.chr_scale(t.body, t.slot, true)[1];
                    t.size = api.data_scale(t.body) * scale * 0.001;
                }
                DeltaAttack::show(t.slot, h, true);
                t.let_go(h);
            }
            let first = d.targets.first().copied().unwrap_or_default();
            let ground = h.api.as_deref().map_or(0.0, |api| api.chr_ground(first.body));
            d.centre = [(most[0] + least[0]) * 0.5, ground, (most[1] + least[1]) * 0.5];
            d.seen_from(first.turn);
            d.huge_parts(h, false);
            if WITH_OTHERS.contains(&d.battle) {
                d.show_others(h, true);
            }
            let shots = file.struck.iter().find(|s| s.0 == d.battle || s.0 == 0).map_or(0, |s| s.1);
            d.shots(self, shots);
        }
        if d.clock < 0x3c {
            for _ in 0..0x10 {
                let Some(slot) = d.sparks.iter().position(Option::is_none) else { break };
                let place = [(unit(h) - 0.5) * 8.0, (unit(h) - 0.5) * 8.0, (unit(h) + 1.0) * 10.0, 1.0];
                let velocity = [(unit(h) - 0.5) * 0.1, (unit(h) - 0.3) * 0.02, (unit(h) - 0.5) * 0.1];
                let pull = [(unit(h) - 0.5) * 0.01, unit(h) * 0.002, (unit(h) - 0.5) * 0.01];
                d.sparks[slot] = Some(Spark {
                    shape: file.bolt,
                    place,
                    size: 0.005,
                    colour: [0x80, 0x80, 0x80, 0x20],
                    time: 0,
                    frame: 0,
                    way: SparkWay::Drifts { grows: 0.001, slower: -0.0002, velocity, pull },
                });
            }
        }
        if d.clock == 0x1e
            && let Some(api) = h.api.as_deref_mut()
        {
            api.clear_doubled_wait(d.id as u8);
            api.set_damage_all(d.id as u8, -5, 0);
        }
        d.clock += 1;
        if 0x59 < d.clock {
            d.go(Stage::Bows);
        }
    }

    /// Stage 0x18: Sandy, Cindy and Mindy land one after another and bow.
    fn delta_bows(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        let file = d.form.file();
        if d.begins() {
            d.show_targets(h, false);
            d.centre = d.began;
            let turn = d.sisters[0].turn;
            for f in &mut d.sisters {
                f.turn = turn;
                f.place = [d.centre[0], d.centre[1], d.centre[2], 1.0];
            }
            let aside = apply4(&turn_y(0x4000 - i32::from(turn)), [9.5, 0.0, 10.5, 1.0]);
            let sandy = &mut d.sisters[1];
            sandy.place[0] += aside[0];
            sandy.place[2] += aside[2];
            DeltaAttack::show(sandy.slot, h, true);
            DeltaAttack::motion(sandy, h, 0xc8);
            d.seen_from(turn);
            d.shots(self, file.bowing);
        }
        if d.clock == 0 {
            self.own_sound(h, file.bow_sound);
            self.delta_shaken(h, 3);
        }
        for n in 0..3 {
            if n != 1 && d.clock == 0x28 {
                DeltaAttack::show(d.sisters[n].slot, h, true);
                DeltaAttack::motion(&mut d.sisters[n], h, 0xc8);
            }
            let f = d.sisters[n];
            if f.motion != 0xc8 {
                continue;
            }
            if n == 0 && f.frame == 0x11 {
                let at = [f.place[0], f.place[1] - 0.1, f.place[2]];
                self.delta_part(d, h, LANDING, 0xb, at, 0, f32::from_bits(0x3e2e_147b));
                d.landed = 0;
            } else if n == 2 && f.frame == 0x54 {
                let at =
                    |e: u32| h.api.as_deref().and_then(|a| a.element_place(f.body, e)).unwrap_or([0.0; 3]);
                let (a, b) = (at(0x11), at(0x1c));
                let middle = std::array::from_fn(|k| (a[k] + b[k]) * 0.5);
                self.delta_part(d, h, BOWING, 0x13, middle, 0, 0.1);
            } else if f.frame == f.length {
                DeltaAttack::motion(&mut d.sisters[n], h, 0xc9);
            }
        }
        if d.landed < 0xf {
            d.shake(Some(1.0 - d.landed as f32 / 15.0));
            d.landed += 1;
        } else {
            d.shake(None);
        }
        d.clock += 1;
        if 0x9f < d.clock {
            d.go(Stage::Over);
        }
    }

    /// Stage 100: everyone at the battle places, the effect done.
    fn delta_over(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        d.final_draw = false;
        d.scene_on(h);
        for f in d.sisters.iter().chain(&d.targets) {
            f.back_home(h);
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        for f in d.sisters[..1].iter().chain(&d.targets) {
            api.set_draw_situation(f.body, 0);
        }
        api.effect_done(d.id);
    }

    /// 10008cb0: the draw entry: the parts, the flashes, the sparks; then the last draw's (100041f0).
    pub(super) fn delta_draw(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        if !d.ready.moving {
            return;
        }
        self.world = h.view;
        self.render.append(&mut d.releases);
        let portal = d.parts[PORTAL].on;
        if portal {
            if let Some(depth) = h.api.as_deref_mut().and_then(|api| api.depth_clear(0, true)) {
                self.render.push(RenderCall::DepthClear(depth));
            }
            self.delta_ground(d);
        }
        for n in 0..BLAST {
            self.delta_step(d, h, n);
        }
        if portal {
            self.draw_situation(h, 1);
        }
        d.flashes(h);
        self.delta_draw_sparks(d, h);
        if h.ticking {
            d.shown = d.stage;
        }
        if d.final_draw {
            self.delta_step(d, h, BLAST);
            self.delta_draw_images(d, h);
            self.delta_draw_bolts(d, h);
        }
    }

    /// 10002280: a part's step, until it is over.
    fn delta_step(&mut self, d: &mut DeltaAttack, h: &mut Host, n: usize) {
        let p = &mut d.parts[n];
        if p.on {
            let frame = place_frame(&p.part.place);
            p.on = !self.event_part_step(h, &mut p.part, frame);
        }
    }

    /// 10004a40: the ground under Cindy, clear all over.
    fn delta_ground(&mut self, d: &DeltaAttack) {
        let list = self.space.u32(self.group + 0x14);
        let model = self.space.u32(list + GROUND_MODEL * 0x20 + 0x1c);
        let mut m = IDENTITY;
        m[12..15].copy_from_slice(&[d.centre[0], d.centre[1] + 0.2, d.centre[2]]);
        let blend = self.space.u8(model + 0x16);
        self.render.push(RenderCall::Model(Box::new(ModelDraw {
            object: GROUND_ENTRY,
            ref_index: 0,
            record: 0,
            model,
            flags: 0xc,
            blend,
            texture_word: 0,
            offsets: (0, 0),
            colour: [0; 4],
            matrix: mul(&self.world, &m),
            work: 0,
            work_matrix: None,
            vertices: 0,
            second: 0,
            part_word: 0,
            create: super::programs::blend_state(blend) | 0x40,
            semi: true,
            finish: false,
            fade: None,
            lights: None,
        })));
    }

    /// The blend of the first piece of a shape's frame.
    fn delta_blend(&self, shape: u32, frame: u32) -> u32 {
        let pieces = shape.wrapping_add(self.space.u16(shape + 0x10 + frame * 8) as i16 as i32 as u32);
        super::programs::blend_state(self.space.u8(pieces.wrapping_add(self.space.u32(pieces + 4)) + 4))
    }

    /// 10003a20: the sparks, and each one's next frame (10003940, 10003980).
    fn delta_draw_sparks(&mut self, d: &mut DeltaAttack, h: &mut Host) {
        for n in 0..SPARKS {
            let Some(mut s) = d.sparks[n] else { continue };
            let matrix = match s.way {
                SparkWay::Plays { angle } => {
                    let mut m = turn_z(angle);
                    m[..12].iter_mut().for_each(|v| *v *= s.size);
                    m[12..16].copy_from_slice(&s.place);
                    mul(&self.world, &m)
                }
                SparkWay::Drifts { .. } => sized(s.size, s.place),
            };
            let create = self.delta_blend(s.shape, s.frame as u32) | 1;
            self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                index: n as u32,
                shape: s.shape,
                frame: s.frame as u16,
                param_flags: SPARK_FLAGS,
                colour: s.colour,
                matrix,
                work_matrix: Some(matrix),
                create,
            })));
            if !h.ticking {
                continue;
            }
            let stays = match &mut s.way {
                SparkWay::Plays { .. } => {
                    s.time += 0x200;
                    let lasts = self.space.u16(s.shape + 0x12 + s.frame as u32 * 8) as i16;
                    if lasts <= s.time {
                        s.frame += 1;
                        s.time -= lasts;
                    }
                    s.frame < self.space.u16(s.shape + 6) as i16
                }
                SparkWay::Drifts { grows, slower, velocity, pull } => {
                    s.size += *grows;
                    *grows += *slower;
                    for k in 0..3 {
                        s.place[k] += velocity[k];
                        velocity[k] += pull[k];
                    }
                    0.002 <= s.size
                }
            };
            d.sparks[n] = stays.then_some(s);
        }
    }

    /// 10002fa0: the copies along each image's path.
    fn delta_draw_images(&mut self, d: &mut DeltaAttack, h: &Host) {
        for n in 0..IMAGES {
            let Some(i) = &d.images[n] else { continue };
            let sprites = i.copies(&h.view);
            if sprites.is_empty() {
                d.images[n] = None;
                self.render.push(RenderCall::Release { object: image_entry(n) });
                continue;
            }
            self.render.push(RenderCall::ShapeField(Box::new(ShapeFieldDraw {
                object: image_entry(n),
                ref_index: 0,
                shape: i.shape,
                flags: UNSORTED,
                create: self.delta_blend(i.shape, 0),
                sprites,
            })));
        }
    }

    /// 10003520: the copies along each bolt.
    fn delta_draw_bolts(&mut self, d: &DeltaAttack, h: &mut Host) {
        let mut cleared = false;
        for (n, b) in d.bolts.iter().enumerate() {
            let Some(b) = b else { continue };
            if !std::mem::replace(&mut cleared, true)
                && let Some(depth) = h.api.as_deref_mut().and_then(|api| api.depth_clear(0, false))
            {
                self.render.push(RenderCall::DepthClear(depth));
            }
            let create = self.delta_blend(b.shape, 0);
            let mut along = b.along as f32 / b.frames as f32;
            let mut again = b.again;
            for copy in 0..b.copies {
                let at = std::array::from_fn(|k| {
                    if k == 3 { 1.0 } else { b.from[k] * along + b.to[k] * (1.0 - along) }
                });
                self.render.push(RenderCall::Sprite(Box::new(SpriteDraw {
                    index: bolt_entry(n) + (again & 1) * 0x20 + copy as u32,
                    shape: b.shape,
                    frame: 0,
                    param_flags: u32::from(UNSORTED) << 16,
                    colour: b.colour.to_le_bytes(),
                    matrix: sized(b.size, apply4(&h.view, at)),
                    work_matrix: None,
                    create,
                })));
                along += 1.0 / b.copies as f32;
                if 1.0 < along {
                    along -= 1.0;
                    again += 1;
                }
            }
        }
    }
}

/// A matrix facing the camera, so large, at a place before it.
fn sized(size: f32, at: [f32; 4]) -> Mat {
    let mut m = IDENTITY;
    (m[0], m[5], m[10]) = (size, size, size);
    m[12..16].copy_from_slice(&at);
    m
}

/// The beam up or down between two points.
fn beam(
    shape: u32,
    points: &[[f32; 4]],
    frames: i32,
    each: u32,
    colour: u32,
    fades: u32,
    size: f32,
) -> Image {
    Image {
        shape,
        path: SplinePath::new(points),
        each: Some(each),
        along: 0,
        frames,
        colour,
        fades,
        size,
        shrinks: f32::from_bits(0xbecc_cccd),
        slower: f32::from_bits(0x3da3_d70a),
    }
}

impl Image {
    /// The copies seen this frame: from its place on the path back, those past its end left out.
    fn copies(&self, view: &Mat) -> Vec<FieldSprite> {
        let mut out = Vec::new();
        let mut t = self.along as f32 / self.frames as f32;
        let (mut colour, mut size, mut shrinks) = (self.colour, self.size, self.shrinks);
        let step = self.each.map_or(APART, |each| 1.0 / (each as i32 * self.frames) as f32);
        let mut of_one = self.each.unwrap_or(1);
        for slot in 0.. {
            if t <= 1.0 && out.len() < COPIES {
                let p = self.path.at(t);
                out.push(FieldSprite {
                    frame: 0,
                    colour: colour.to_le_bytes(),
                    matrix: sized(size, apply4(view, [p[0], p[1], p[2], 1.0])),
                    work_matrix: None,
                    slot,
                    age: 0,
                });
            }
            t -= step;
            if t < 0.0 {
                break;
            }
            of_one -= 1;
            if of_one != 0 {
                continue;
            }
            of_one = self.each.unwrap_or(1);
            colour = colour.wrapping_sub(self.fades);
            if colour & 0xff00_0000 == 0 {
                break;
            }
            // (Evenly spaced copies go on growing; the others stop at nothing.)
            if self.each.is_none() || shrinks < 0.0 {
                size += shrinks;
                if self.each.is_some() && size <= 0.0 {
                    break;
                }
                shrinks += self.slower;
            }
        }
        out
    }
}

impl DeltaAttack {
    /// The three beside each other in the clouds.
    fn abreast(&mut self) {
        self.sisters[0].place = [0.0, -390.0, 0.0, 1.0];
        self.sisters[1].place = [15.0, -405.0, 0.0, 1.0];
        self.sisters[2].place = [-15.0, -400.0, 0.0, 1.0];
    }

    /// The bolts' frame; the triangle's sides quicker, denser and brighter as the lightning goes on.
    fn bolts_on(&mut self, joined: i32) {
        for b in &mut self.bolts[SIDES..] {
            if let Some(one) = b {
                one.along += 1;
                if one.frames <= one.along {
                    *b = None;
                }
            }
        }
        if joined < 0xf {
            return;
        }
        let k = joined - 0xf;
        let copies = (k >> 2).min(0x14);
        let frames = (0x1e - k * 0x1e / 0x55).max(4);
        let bright = (k * 0x60 / 0x55).min(0x60);
        for b in self.bolts[..SIDES].iter_mut().flatten() {
            b.along += 1;
            b.copies = copies;
            if frames <= b.along {
                b.along = 0;
                b.again += 1;
            }
            b.frames = frames;
            b.colour = grey(bright);
        }
    }

    /// From the 0x96th frame on the triangle closes over 70 frames; the three's own lights go in the first 30.
    fn closes(&mut self, since: i32) {
        if !(0..0x47).contains(&since) {
            return;
        }
        let angle = 0x4000 - (since as f32 / 70.0 * -16384.0) as i32;
        let radius = (f64::from(sine(angle)) * f64::from_bits(0x405c_147a_e147_ae14)) as f32;
        ring(&mut self.sisters, self.centre, radius, 0, 0x8000);
        for n in 0..SIDES {
            let (from, to) = (self.sisters[n].place, self.next_sister(n));
            if let Some(b) = &mut self.bolts[n] {
                (b.from, b.to) = (from, to);
            }
        }
        self.own_parts_there();
        if since < 0x1e {
            let faint = (4096.0 - (since * 0x1000) as f32 / 30.0) as i32 as u16;
            for p in &mut self.parts[OWN..OWN + 3] {
                p.part.colour = [faint; 4];
            }
        }
    }

    /// Its sides fade over the last 60 frames, then every bolt is gone.
    fn sides_fade(&mut self, since: i32) {
        if since == 0x3c {
            self.no_bolts();
        }
        if !(0..0x3c).contains(&since) {
            return;
        }
        let left = 0x3c - since;
        for b in self.bolts[..SIDES].iter_mut().flatten() {
            b.colour = grey(left * 0x60 / 0x3c);
            b.copies = left * 0x14 / 0x3c;
            b.size = left as f32 / 12.0;
        }
    }

    /// The flashes over the picture, by the stage it last showed (10002320: rising or falling evenly; 100023c0: up in five
    /// frames and down in fifteen).
    fn flashes(&self, h: &mut Host) {
        let Some(m) = h.et.as_deref_mut() else { return };
        let clock = if self.shown == self.stage { self.clock } else { self.ended_at };
        let mut even = |n: i32, frames: i32, c: u8| {
            let a = if n < frames { ((n << 7) / frames) & 0xff } else { 0x80 };
            let c = f32::from(c) * 0.007_812_5;
            m.screen_fade([c, c, c, a as f32 * 0.007_812_5], super::programs::blend_state(0x44));
        };
        let short = self.form.file().short;
        let fires = clock - if short { 0x1e } else { 0 };
        match self.shown {
            Stage::Opening if short && (1..=0x14).contains(&clock) => even(clock, 0x14, 0),
            Stage::Fades => {
                let p = &self.parts[PORTAL].part;
                let n = (p.time >> 12) - ((p.length as i32 >> 12) - 0x41);
                if 0 < n {
                    even(n, 0x14, 0);
                }
            }
            Stage::Circles if clock < 0x28 => even(0x28 - clock, 0x28, 0),
            Stage::Fires => {
                if short && clock < 0x28 {
                    even(0x28 - clock, 0x28, 0);
                }
                if (0x92..=0x91 + 0x3c).contains(&fires) {
                    even(fires - 0x91, 0x3c, 0xff);
                }
            }
            Stage::Struck if clock < 0x1e => even(0x1e - clock, 0x1e, 0xff),
            _ => {}
        }
        let mut quick = |n: i32, c: [u8; 3], blend: u8| {
            if !(1..0x13).contains(&n) {
                return;
            }
            let a = if n < 5 { (n * 0x80) >> 2 } else { (0x13 - n) * 0x80 / 0xf } & 0xff;
            let [r, g, b] = c.map(|v| f32::from(v) * 0.007_812_5);
            m.screen_fade([r, g, b, a as f32 * 0.007_812_5], super::programs::blend_state(blend));
        };
        match self.shown {
            Stage::Joins => {
                quick(clock - 0x14, [0x40; 3], 0x48);
                quick(clock - 0x112, [0x40; 3], 0x48);
            }
            Stage::Fires => quick(fires - 0x37, [0xff; 3], 0x44),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(magic: u32) -> Option<Effect> {
        let dir = std::env::var("AERUGO_GAME_DIR").ok()?;
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
        Some(Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap())
    }

    /// Both files' tables are where the port reads them: the parts' records, the shapes, and shots with sensible points.
    #[test]
    fn the_files_load() {
        for (magic, form) in [
            (515, DeltaForm::Whole),
            (611, DeltaForm::Short),
            (667, DeltaForm::BossWhole),
            (668, DeltaForm::BossShort),
        ] {
            let Some(e) = load(magic) else { return };
            let file = form.file();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let records = e.space.u32(e.group + 0x10);
            for n in 0..0x18 {
                assert_ne!(e.space.u32(records + n * 4), 0, "{magic}: record {n}");
            }
            for shape in file.sparks.into_iter().chain([file.bolt, file.light, file.beam]) {
                assert_eq!(e.space.u32(shape), 0x346, "{magic}: shape {shape:x}");
            }
            let lists = [
                file.circling,
                file.climbing,
                file.weaving,
                file.leading,
                file.falling,
                file.joining,
                file.firing,
            ];
            let struck = file.struck.map(|s| s.1);
            for list in lists.into_iter().chain(struck).chain([file.bowing]) {
                let [points, ways, ends] = [0, 4, 0x24].map(|o| e.space.u32(list + o));
                assert!((1..=8).contains(&ways), "{magic}: {list:x}");
                assert!((40..=1000).contains(&ends), "{magic}: {list:x} ends at {ends}");
                assert!(e.space.f32(points).abs() < 1000.0, "{magic}: {list:x}");
            }
        }
    }

    #[test]
    fn a_ring_looks_out() {
        let mut f = [Figure::default(); 3];
        ring(&mut f, [1.0, 2.0, 3.0], 10.0, 0, 0x8000);
        assert!((f[0].place[0] - 11.0).abs() < 1e-3 && (f[0].place[2] - 3.0).abs() < 0.02);
        assert_eq!([f[0].turn, f[1].turn], [i16::MIN, (0x8000 + 0x5555) as u16 as i16]);
        let mut one = [Figure::default()];
        ring(&mut one, [1.0, 2.0, 3.0], 10.0, 0x1000, 0);
        assert_eq!((one[0].place, one[0].turn), ([1.0, 2.0, 3.0, 1.0], 0));
    }

    /// An image runs off the end of its path copy by copy, then nothing is left of it.
    #[test]
    fn an_image_runs_out() {
        let mut i = beam(0, &[[0.0; 4], [0.0, 100.0, 0.0, 0.0]], 0xf, 4, 0x4080_8ca0, 0x0200_0000, 5.6);
        assert_eq!(i.copies(&IDENTITY).len(), 1);
        i.along = 5;
        let some = i.copies(&IDENTITY);
        assert!(some.len() > 8 && some.windows(2).all(|w| w[1].matrix[13] < w[0].matrix[13]));
        i.along = 0x200;
        assert!(i.copies(&IDENTITY).is_empty());
    }
}
