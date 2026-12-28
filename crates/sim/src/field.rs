//! A field event: the event's script running on the script machine, with the state its natives act on (actors,
//! message windows, camera, player control). The renderer only reads this state.

use std::sync::Arc;

use aerugo_formats::Game;
use aerugo_formats::script::Script;
use aerugo_formats::text::{self, Charset};
use aerugo_script::natives::{Native, World, wrap_angle};

use crate::control::PlayerControl;
use crate::rules::Rules;
use crate::trigger::{self, Talk};
use aerugo_script::vm::{NativeCall, Value, WAIT_DONE};
use aerugo_script::{Natives, Phase, RequestMode, Vm};
use aerugo_vfs::{Language, Vfs};

pub mod airship_sea;
pub mod albhed_read;
pub mod autosave;
pub mod battle_ahead;
pub mod battle_effects;
pub mod battle_tasks;
pub mod blitz_shot;
pub mod cam_natives;
pub mod chr_cache;
pub mod chr_light;
pub mod effects;
pub mod face;
pub mod field_engine;
pub mod film;
pub mod fog;
pub mod footsteps;
pub mod guide_map;
pub mod loading;
pub mod map_change;
pub mod map_fx;
pub mod map_objects;
pub mod motion_engine;
pub mod msg_to;
pub mod pad;
pub mod pause;
pub mod point_lights;
pub mod pos_sound;
pub mod pre_bg;
pub mod rng_streams;
pub mod screen_fx;
pub mod sea_waves;
pub mod second_view;
pub mod shapes;
pub mod ship_spray;
pub mod skip;
pub mod sound;
pub mod sound_sets;
pub mod sys_natives;
pub mod text_build;
pub mod text_space;
pub mod texture_animation;
pub mod texture_video;
pub mod title_water;
pub mod vibration;
pub mod voice;
pub mod walk_mesh;
pub mod water;
pub mod wave;
pub mod worker_bridge;
pub mod worker_natives;

/// A character's texture records as the PS2 engine keeps them (0x40 each at the character's +0x6ec): the image
/// base to load (+0x38) and the one loaded (+0x3a), −1 for none. The remaster draws its own textures; this is
/// the state scripts set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChrTextures {
    /// Image bases by record (set for all records: `None` as the key).
    pub bases: Vec<(Option<i32>, i32)>,
    /// The bases were loaded (5071) this many times.
    pub loads: u32,
    /// The texture animation's timer (per slot).
    pub anim_timer: Option<u8>,
    /// CLUT bases by record as an effect set them (0x590 Ch_TextureSetClutBase; `None` as the key: all records).
    pub clut_bases: Vec<(Option<i32>, i32)>,
    /// The body has its own copy of its CLUTs (Ch_ClutCreate, +0x704), enabled.
    pub clut_copy: bool,
}

/// A body's matrices as the character engine's batch left them: the world matrix (+0x1d0), the element matrices
/// (model space) and the option points (+0x524 + key · 0x10).
#[derive(Debug, Clone, PartialEq)]
pub struct ChrFrame {
    pub world: crate::chr::elements::Mat,
    pub elems: Vec<crate::chr::elements::Mat>,
    pub points: [[f32; 4]; 0x16],
    /// The element the neck turned this frame (its matrix is not its own values' alone).
    pub neck: Option<usize>,
    /// The elements an effect drove this frame (likewise).
    pub driven: Vec<usize>,
}

/// One body for the element batch: its model, character record (none: only the element values start), element
/// values (kept per body with the model they came from), motion player, draw offset and last frame.
pub(crate) struct BatchBody<'a> {
    pub model: u16,
    pub chr: Option<&'a mut crate::chr::Chr>,
    pub joints: &'a mut Option<(u16, Vec<crate::chr::elements::Joint>)>,
    pub player: Option<&'a motion_engine::Player>,
    pub draw_offset: [f32; 3],
    pub last: Option<ChrFrame>,
    /// The origin matrix an effect gives the body (Ch_SetOrgMatrix, chr +0x10c): its world matrix unless hung.
    pub org: Option<crate::chr::elements::Mat>,
    /// The elements an effect drives this frame with their matrices, let go once used.
    pub driven: Option<&'a mut Vec<(usize, crate::chr::elements::Mat)>>,
}

/// What the element batch reads of the world: the models' rigs, option points and motion scales, the camera's
/// focus (the neck's mode 1), the other bodies' last frames with their models (by character index: the neck's
/// mode 2 target and a hung body's parent) and whether a character index has a record.
pub(crate) struct BatchWorld<'a> {
    pub rigs: &'a std::collections::HashMap<u16, Option<std::sync::Arc<ChrRig>>>,
    pub optpos: &'a std::collections::HashMap<u16, Option<std::sync::Arc<OptPos>>>,
    pub scales: &'a std::collections::HashMap<u16, Option<f32>>,
    pub focus: Option<[f32; 3]>,
    /// The option point of a body another one looks at (its head, 9, but in one scene).
    pub looked_at_point: usize,
    pub ease: crate::chr::elements::EaseWorld,
    pub frame_of: &'a dyn Fn(usize) -> Option<(ChrFrame, Option<u16>)>,
    pub chr_at: &'a dyn Fn(usize) -> bool,
}

/// One body's part of the element batch (the character engine's, for the field's and the battle's bodies
/// alike): the motion's values into the elements, the blink, the neck and, with +0x194 & 0x3000000, the element
/// matrices, the tilt step, the world matrix, the option points and the shadow centre. Returns the blink's face
/// frame and the new frame (none: the last one stays).
pub(crate) fn batch_body(
    body: BatchBody<'_>,
    world: &BatchWorld<'_>,
    crt_rand: &mut face::CrtRand,
) -> (Option<i32>, Option<ChrFrame>) {
    use crate::chr::elements as el;
    let BatchBody { model, mut chr, joints: chr_joints, player, draw_offset, last, org, driven } = body;
    let rig = world.rigs.get(&model).cloned().flatten();
    let opt = world.optpos.get(&model).cloned().flatten();
    let (size, motion_unit) = opt.as_ref().map_or((1.0, 1.0), |o| (o.size, o.motion_unit));
    let mscale = world.scales.get(&model).copied().flatten().unwrap_or(0.001);
    // The element values: the model's own when the body (or its model) is new.
    let fresh = !matches!(&*chr_joints, Some((m, _)) if *m == model);
    if fresh {
        let joints = rig.as_ref().map_or_else(Vec::new, |r| {
            r.bones.iter().map(|b| el::Joint::at_rest(b.rotation, b.translation, b.scale)).collect()
        });
        // At allocation (the model at rest).
        let parents: Vec<Option<usize>> =
            rig.as_ref().map_or_else(Vec::new, |r| r.bones.iter().map(|b| b.parent).collect());
        let elem9 = opt.as_ref().and_then(|o| o.element(9)).map(|e| e.0).filter(|&e| e != 0);
        if let Some(ch) = chr.as_deref_mut() {
            let elem9 = elem9.and_then(|e| usize::try_from(e).ok()).filter(|&e| e < joints.len());
            el::neck_init(ch, &parents, &joints, elem9);
            if ch.is_second() && elem9.is_some() {
                crate::ffx2::body::neck_init(ch);
            }
        }
        *chr_joints = Some((model, joints));
    }
    // The blink (its rand calls whether or not the model has an eyelid element).
    let eye = opt.as_ref().and_then(|o| o.element(0xd)).map(|e| e.0).filter(|&e| e != 0);
    let eye_block = opt.as_ref().map_or((0, 2, 1, [0.0; 3]), |o| o.eye_block(model));
    let mut face_frame = None;
    if let Some(ch) = chr.as_deref_mut()
        && let Some((_, joints)) = chr_joints.as_mut()
    {
        // The element values for the channels the motion moved this frame (it runs before the batch).
        if let Some(p) = player.filter(|p| p.posed) {
            let ease = el::ease_of(ch, model, &world.ease);
            let but_legs = (ease == el::Ease::ButLegs).then(|| {
                let parents: Vec<Option<usize>> =
                    rig.as_ref().map_or_else(Vec::new, |r| r.bones.iter().map(|b| b.parent).collect());
                let foot =
                    |k| opt.as_ref().and_then(|o| o.element(k)).and_then(|e| usize::try_from(e.0).ok());
                el::eased_elements(&parents, foot(7).zip(foot(8)))
            });
            for (j, v) in p.pose_dirty().into_iter().enumerate() {
                if let (Some((v, d)), Some(joint)) = (v, joints.get_mut(j)) {
                    let eased = match &but_legs {
                        Some(e) => e.get(j).copied().unwrap_or(false),
                        None => ease == el::Ease::All,
                    };
                    el::apply_channels(joint, v, d, mscale, eased);
                }
            }
        }
        face_frame = el::blink(ch, crt_rand, joints, eye, eye_block);
    }
    // The neck, from the option points of the last batch.
    let elem9 = opt.as_ref().and_then(|o| o.element(9)).map(|e| e.0).filter(|&e| e != 0);
    let mut neck = None;
    if let Some(e9) = elem9.and_then(|e| usize::try_from(e).ok()) {
        let pts = last.as_ref().map_or([[0.0; 4]; 0x16], |f| f.points);
        let body = last.as_ref().map_or([0.0; 3], |f| [f.world[12], f.world[13], f.world[14]]);
        let p = |k: usize| (pts[k][3] != 0.0).then(|| el::point(&pts, k, body));
        let ch = chr.as_deref();
        let mode = ch.map_or(0, |c| c.i8(0x40d));
        let target = match mode {
            1 => world.focus.map(|f| [f[0], f[1], f[2], 1.0]),
            2 => ch.map(|c| c.u32(0x4c0)).filter(|&t| t != 0).and_then(|t| {
                let t = t as usize - 1;
                if !(world.chr_at)(t) {
                    return None;
                }
                let (f, _) = (world.frame_of)(t)?;
                Some(el::point(&f.points, world.looked_at_point, [f.world[12], f.world[13], f.world[14]]))
            }),
            3 => ch.map(|c| [c.f32(0x4c0), c.f32(0x4c4), c.f32(0x4c8), c.f32(0x4cc)]),
            _ => None,
        };
        let inp = el::NeckInput {
            turn_point_a: p(0x13),
            turn_point_b: p(0x14),
            head_point: el::point(&pts, 9, body),
            target,
            side: opt.as_ref().map_or(0, |o| o.eye_block(model).0),
        };
        if let Some(ch) = chr.as_deref_mut() {
            let step = if ch.is_second() { crate::ffx2::body::neck } else { el::neck };
            neck = step(ch, &inp).map(|(m, wt)| (e9, m, wt));
        }
    }
    let Some(ch) = chr else { return (face_frame, None) };
    if ch.u32(crate::chr::FLAGS) & 0x0300_0000 == 0 {
        return (face_frame, None);
    }
    let parents: Vec<Option<usize>> =
        rig.as_ref().map_or_else(Vec::new, |r| r.bones.iter().map(|b| b.parent).collect());
    let joints = chr_joints.as_ref().map_or(&[][..], |(_, j)| &j[..]);
    let neck_element = neck.map(|(e, ..)| e);
    let driven = driven.map(std::mem::take).unwrap_or_default();
    let elems = el::element_matrices_with(&parents, joints, neck, &driven);
    let driven = driven.into_iter().map(|(e, _)| e).collect();
    let (scale, facing) = ([ch.f32(0x5c), ch.f32(0x60), ch.f32(0x64)], ch.f32(crate::chr::FACING));
    let (hung, elem, off, hang_scale) = (
        ch.u32(crate::chr::PARENT),
        ch.i32(0x1a0),
        [ch.f32(0x1a4), ch.f32(0x1a8), ch.f32(0x1ac), ch.f32(0x1b0)],
        ch.f32(0x1b4),
    );
    let pos = ch.pos();
    let mut tilt = None;
    if ch.f32(0x160) != 0.0 {
        let t = tilt_step(ch.f32(0x15c), ch.f32(0x160), ch.f32(0x164));
        ch.set_f32(0x15c, t);
        tilt = Some(t);
    }
    let dr = draw_offset;
    let place = [dr[0] + pos[0], dr[1] + pos[1], dr[2] + pos[2]];
    let parent = (hung != 0).then(|| hung as usize - 1).and_then(|p| {
        let (f, pm) = (world.frame_of)(p)?;
        let pm = pm?;
        let parent_size = world.optpos.get(&pm).cloned().flatten().map_or(1.0, |o| o.size);
        let pe = usize::try_from(elem).ok().and_then(|e| f.elems.get(e)).copied().unwrap_or(el::IDENTITY);
        Some(el::hung_world(&f.world, &pe, parent_size, hang_scale, off))
    });
    // Ch_CalcElement: hung on a parent, else the origin matrix (+0x10c), else its own.
    let wm = parent.or(org).unwrap_or_else(|| el::body_world(size, motion_unit, scale, tilt, facing, place));
    let entries = opt.as_ref().map_or(&[][..], |o| &o.entries[..]);
    let points = el::option_points(&wm, &elems, entries, size, motion_unit);
    // The shadow centre (+0x694..+0x6a0, the old one kept at +0x684): between the feet (points 7 and 8: their
    // mean x and z, the higher y) and point 1, in x and z; the feet's height.
    let body = [wm[12], wm[13], wm[14]];
    let p1 = el::point(&points, 1, body);
    let p7 = el::point(&points, 7, body);
    let p8 = el::point(&points, 8, body);
    let feet = [(p7[0] + p8[0]) * 0.5, if p7[1] <= p8[1] { p8[1] } else { p7[1] }, (p7[2] + p8[2]) * 0.5];
    let centre = [(feet[0] + p1[0]) * 0.5, feet[1], (feet[2] + p1[2]) * 0.5, p7[3]];
    let p0 = el::point(&points, 0, body);
    for k in 0..4u32 {
        let old = ch.f32(0x694 + k * 4);
        ch.set_f32(0x684 + k * 4, old);
        ch.set_f32(0x694 + k * 4, centre[k as usize]);
    }
    // Point 0 (its height less +0x4f4) at +0x6b4; the centre at point 1's height at +0x6a4; the head-to-feet span
    // +0x510 and the body's height above the feet +0x514; the centre lowered by 0.8 of the span at +0x6c4.
    for (k, v) in [p0[0], p0[1] - ch.f32(0x4f4), p0[2], p0[3]].into_iter().enumerate() {
        ch.set_f32(0x6b4 + k as u32 * 4, v);
    }
    for (k, v) in [centre[0], p1[1], centre[2], p1[3]].into_iter().enumerate() {
        ch.set_f32(0x6a4 + k as u32 * 4, v);
    }
    let span = (ch.f32(0x6a8) - ch.f32(0x698)).abs();
    ch.set_f32(0x510, span);
    ch.set_f32(0x514, (ch.f32(0x10) - ch.f32(0x698)).abs());
    for (k, v) in [centre[0], feet[1] - span * 0.8, centre[2], p7[3]].into_iter().enumerate() {
        ch.set_f32(0x6c4 + k as u32 * 4, v);
    }
    (face_frame, Some(ChrFrame { world: wm, elems, points, neck: neck_element, driven }))
}

/// The body's X turn one step toward the target (by at most `speed`), wrapped.
fn tilt_step(a: f32, target: f32, speed: f32) -> f32 {
    let f = crate::chr::wrap(a - target);
    if f == 0.0 {
        return target;
    }
    let a = if f <= 0.0 {
        let s = if -speed < f { -f } else { speed };
        s + a
    } else if speed <= f {
        a - speed
    } else {
        a - f
    };
    crate::chr::wrap(a)
}

/// A worker's body in the world.
#[derive(Debug, Clone, PartialEq)]
pub struct Actor {
    /// Model id (`type << 12 | number`): 0 party, 1 monster, 2 npc, 3 summon, 4 weapon, 5 object.
    pub model: Option<u16>,
    /// Position in the map's space (Y points down) and the facing: a bound body's as its record had them after the last
    /// step (the record is what moves), else the worker's own.
    pub pos: [f32; 3],
    /// Added to the position where the model is drawn (native 5016; the character's +0x6c).
    pub draw_offset: [f32; 3],
    pub yaw: f32,
    /// Motion id requested by the script (played by the renderer when it has the motion).
    pub motion: Option<i32>,
    /// Four values scripts keep per worker.
    pub params: [i32; 4],
    /// The party character this worker plays (set by scripts), which party requests resolve to.
    pub character: Option<u8>,
    /// Signal bits scripts set and clear per worker: an engine signal of type n reaches the worker only while
    /// bit n is set.
    pub flags: u32,
    /// The origin matrix an effect gives the body (Ch_SetOrgMatrix, chr +0x10c): it is drawn by that matrix.
    pub org: Option<crate::chr::elements::Mat>,
    /// The map display object this worker is bound to (0197), which its 0198/0199 keyframe requests act for.
    pub display_object: Option<u16>,
    /// What the worker is bound to (the original's worker +0xaa and +0xa8): 0 nothing, 1 a character model
    /// (0001), 2 the camera (0002), 3 (0003), 4 (0004) and 5 (0197) display objects; and the bound number.
    pub bind_kind: u8,
    pub bind_id: u16,
    /// The character's motion player (made when a model is bound).
    pub player: Option<motion_engine::Player>,
    /// The character's texture records' image bases as scripts set them (505a / 5071) and its texture
    /// animation timer (508d).
    pub chr_textures: ChrTextures,
    /// Its render instance's meshes drawn with their HSVPass (op_chara_hsv_make, 640100), and the hsv_scale
    /// graphicSetHSVParam gave them (none: the materials' own).
    pub hsv_pass: bool,
    pub hsv_scale: Option<[f32; 4]>,
    /// Named mesh parameters an effect wrote (0xd64: bone name, x, y, z, scale).
    pub bone_params: Vec<(String, [f32; 4])>,
    /// The effect its materials are swapped for (0xd5c).
    pub surface: Option<crate::ppp::Surface>,
    /// This frame the scene does not draw it, only the effects' draws that name it (63c390 with 0).
    pub drawn_by_effects: bool,
    /// The body's parts hidden (Ch_ModelSetHide: at its making, by script 5054), by part number, and the alpha all its
    /// parts were given at its making.
    pub parts_hidden: Vec<bool>,
    pub parts_alpha: Option<f32>,
    /// The character's face animation player (for the model it was made for) and the remaster's face layer stack.
    pub face: Option<(u16, face::Face)>,
    pub face_layers: Vec<face::FaceLayer>,
    /// The script level whose move advances (the worker's running level).
    pub level: u8,
    /// Facing pitch.
    pub pitch: f32,
    /// How lit the character is (its material colour is × shade × 0.85 + 0.15): the walk mesh's shade where it
    /// stands, or what native 5088 set while that is off.
    pub shade: Eased,
}

/// The water level an event starts with.
const WATER_LEVEL_AT_START: f32 = 1_000_000.0;

/// A character's own motion lists from its `.chr` data (header entries 5, 6 and 7: on the ground, the second
/// list, in water), motion ids indexed by a slot value under 0x1000.
/// All nine of the motion table's lists (block +0x6c +0x10 + list · 8), by list.
pub fn chr_motion_lists_all(d: &[u8]) -> Option<Vec<Vec<u32>>> {
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    (0..9)
        .map(|k| {
            let (at, n) = (u32_at(0x10 + k * 8)? as usize, u32_at(0x14 + k * 8)? as usize);
            if at == 0 {
                return Some(Vec::new());
            }
            (0..n.min(0x400)).map(|i| u32_at(at + 4 * i)).collect()
        })
        .collect()
}

pub fn chr_motion_lists(d: &[u8]) -> Option<[Vec<u32>; 4]> {
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let list = |k: usize| -> Option<Vec<u32>> {
        let (at, n) = (u32_at(0x10 + k * 8)? as usize, u32_at(0x14 + k * 8)? as usize);
        if at == 0 {
            return Some(Vec::new());
        }
        (0..n.min(0x400)).map(|i| u32_at(at + 4 * i)).collect()
    };
    Some([list(5)?, list(6)?, list(7)?, list(8)?])
}

impl Default for Actor {
    fn default() -> Actor {
        Actor {
            model: None,
            pos: [0.0; 3],
            draw_offset: [0.0; 3],
            yaw: 0.0,
            motion: None,
            params: [0; 4],
            character: None,
            flags: 0,
            org: None,
            display_object: None,
            bind_kind: 0,
            bind_id: 0,
            chr_textures: ChrTextures::default(),
            hsv_pass: false,
            hsv_scale: None,
            bone_params: Vec::new(),
            surface: None,
            drawn_by_effects: false,
            player: None,
            parts_hidden: Vec::new(),
            parts_alpha: None,
            face: None,
            face_layers: Vec::new(),
            level: 0,
            pitch: 0.0,
            shade: Eased::new(1.0),
        }
    }
}

/// A camera part following a script path: the path, the place along it and the step a tick.
#[derive(Debug, Clone, PartialEq)]
struct PathMove {
    path: crate::follow_camera::Path,
    t: f32,
    step: f32,
}

/// TkCh_Allocate (872210): the parts a new body hides and the alpha its parts get, by its model: 3 (Auron) hides part 1
/// (his arm out of the sleeve) and shows part 2, 7 and 0x1153 show part 1, 0x10a0 and 0x1075 have every part's alpha 1.
pub(crate) fn made_parts(model: u16) -> (Vec<bool>, Option<f32>) {
    match model {
        3 => (vec![false, true, false], None),
        7 | 0x1153 => (vec![false, false], None),
        0x10a0 | 0x1075 => (Vec::new(), Some(1.0)),
        _ => (Vec::new(), None),
    }
}

/// 82b720: the body of worker `w` eased to `shade` over `frames` (interp_set), then the bodies hung on it.
fn set_shade(g: &mut FieldState, w: usize, shade: f32, frames: i32) {
    g.actor(w).shade.set(shade, frames);
    for i in hung_bodies(&g.chrs, w) {
        g.actor(i).shade.set(shade, frames);
    }
}

/// 82b7a0's walk: the bodies in use (+2) other than `w` whose +0x19c names the body of worker `w`, each with the bodies
/// hung on it in turn (82b720 calls 82b7a0 again), depth first.
fn hung_bodies(chrs: &[Option<crate::chr::Chr>], w: usize) -> Vec<usize> {
    let mut out = Vec::new();
    for i in 0..chrs.len() {
        let on =
            chrs[i].as_ref().is_some_and(|ch| ch.u8(2) != 0 && ch.u32(crate::chr::PARENT) == w as u32 + 1);
        if i != w && on {
            out.push(i);
            out.extend(hung_bodies(chrs, i).into_iter().filter(|&j| j != w));
        }
    }
    out
}

/// The frame time the character engine scales its steps by.
const FRAME_TIME: f32 = 1.0 / 30.0;

impl Actor {
    /// The model's archive path.
    pub fn model_path(&self, game: Game) -> Option<String> {
        model_path(game, self.model?)
    }
}

/// The archive path of a character model id.
pub fn model_path(game: Game, id: u16) -> Option<String> {
    let (dir, prefix) = match id >> 12 {
        0 => ("pc", 'c'),
        1 => ("mon", 'm'),
        2 => ("npc", 'n'),
        3 => ("sum", 's'),
        4 => ("wep", 'w'),
        5 => ("obj", 'f'),
        _ => return None,
    };
    let root = match game {
        Game::Ffx => "ffx_data",
        Game::Ffx2 => "ffx-2_data",
    };
    let n = id & 0xFFF;
    Some(format!("{root}/gamedata/ps3data/chr/{dir}/{prefix}{n:03}/mdl/d3d11/{prefix}{n:03}.dae.phyre"))
}

/// Engine globals that outlive an event (the host carries them to the next one).
#[derive(Debug, Clone, PartialEq)]
pub struct Globals {
    /// The remaster's scene context (one for the whole game): its fog and background, written by every map's
    /// set-up and by the fog natives.
    pub hd_scene: fog::HdScene,
    /// The remaster's character lighting (one object for the whole game), told of every colour the field
    /// sets and of every map's set-up and unload.
    pub chr_light: chr_light::CharacterLighting,
    /// The wide-turn limit in degrees (179 at start; 01f0).
    pub turn_limit_deg: f32,
    /// 1 from the game's start until 01c6 reads it (it returns it and clears it): only the first call after boot
    /// sees 1.
    pub fresh_boot: u8,
    /// A value a menu sets (−1 at start; 01fa reads it).
    pub menu_value_fa: i32,
    /// 01c5's first argument: the memory card port it hands TkMcSetExecPort (85b1a0; also the call's byte +10).
    /// The memory card calls that use the port are not ported.
    pub save_read_arg: i32,
    /// The scene's colour transform: multipliers and offsets. The multipliers are 1 from the boot on: the
    /// battle system's set-up runs a battle with no formation (MsBattleInit → MsBattleExe(−1, 0, 0, 1)), whose
    /// end states free the effect system in the first frames, before any event (op_ovl_effect_forced_free →
    /// opus_map_rgba_free); an event effect's end and a battle's start set them to 1 again. The map effects
    /// take their colour from the multipliers, and the fog and background colours use both while the display
    /// flags' bit 2 is set.
    pub colour_mul: [f32; 4],
    pub colour_add: [f32; 4],
    /// The save menu's counter (the save menu's set-up resets it to 0; each save adds one and writes it into the file's
    /// header, capped at 0x80000000).
    pub save_counter: u32,
    /// The text reveal speeds (0259; the message reveal reads entry 0): both 2.0 from the event system's start
    /// (86d6d0, from Sg_MainInit, once), kept across events.
    pub reveal_speed: [f32; 2],
    /// The four map effects 022e names (870280; DAT 1326cf0, −1 none): −1 from the event system's start 86d6d0,
    /// kept across events; AtelEventExecBGVolumeInWater 8682a0 shows them under water and hides them above it.
    pub underwater_effects: [i32; 4],
    /// The subtitles' speaker switch ([c59558]): set by msg_text from TOSetHideSubtitleFlag's table; none
    /// until then (TOInit's value: 0 for the master versions 0 and 3, else −1, which turns the table off).
    pub subtitle_names: Option<i8>,
    /// The autosave and the save file last built.
    pub autosave: autosave::AutoSave,
    /// The save screen's Al Bhed mode (01c5 on worker 0x5045) and its step word [ccb994].
    pub albhed_read: albhed_read::AlbhedRead,
    /// [1841c14] / [1841c20]: the menu's party list as the menu last built it (8a8f40 at each menu's start, its
    /// changes while the menu is up); the save files' headers list it.
    pub menu_party: Vec<u8>,
    /// [c322a8]: the texture video asked for (643aa0: its number, the next byte its loop flag; 0xffff none).
    pub texture_video: u16,
    /// The remaster's texture video (PhyreScene's, one for the whole game).
    pub texture_videos: texture_video::TextureVideo,
    /// The guide map's statics.
    pub guide_map: guide_map::GuideMapGlobals,
    /// Set by 8006 on map 0x159c at story 0x7e4 with page 2 ([193bf68], 91aff0; nothing clears it): the
    /// picture's bias (65d860) is then held at 0.035 on that map at that story.
    pub bg_alternate: bool,
    /// The sea's wave switch ([25d5eb8]: 805c sets 0 / 1, 806b 2; nothing clears it), which
    /// graphicWaveStrength (66e850) applies to the map's sea when either native runs.
    pub wave_switch: u32,
    /// The screen effect channels (fades, colour fade and filter, motion blur, accumulation), cleared only as the game
    /// starts (82cd50, from Sg_MainInit): a fade out before a map change covers the next event until it fades in.
    pub screen: screen_fx::ScreenFx,
    /// The remaster's film overlay on the flashback events.
    pub film: film::Film,
    /// The band of fire and water on the title.
    pub title_water: title_water::TitleWater,
    /// DAT 018ded30: the number of the last map package read (yiResetObj keeps yiReset's file index): the
    /// field's map (save +4, MAPREG's 908630) or a battle's own map (its number & 0x3ff, MsBattleExe's step 8).
    pub map_package_number: u32,
}

impl Default for Globals {
    fn default() -> Self {
        Globals {
            hd_scene: fog::HdScene::new(),
            map_package_number: 0,
            chr_light: chr_light::CharacterLighting::new(),
            turn_limit_deg: 179.0,
            fresh_boot: 1,
            menu_value_fa: -1,
            save_read_arg: 0,
            colour_mul: [1.0; 4],
            colour_add: [0.0; 4],
            reveal_speed: [2.0; 2],
            underwater_effects: [-1; 4],
            save_counter: 0,
            subtitle_names: None,
            autosave: autosave::AutoSave::default(),
            albhed_read: albhed_read::AlbhedRead::default(),
            menu_party: Vec::new(),
            texture_video: 0xffff,
            texture_videos: texture_video::TextureVideo::default(),
            guide_map: guide_map::GuideMapGlobals::default(),
            bg_alternate: false,
            wave_switch: 0,
            screen: screen_fx::ScreenFx::default(),
            film: film::Film::default(),
            title_water: Default::default(),
        }
    }
}

/// A body attached to a worker's body (a weapon): its model and its character record (the mount point is the
/// record's +0x1a0 and the worker's +0xafc + 4·slot).
#[derive(Debug, Clone, PartialEq)]
pub struct Attachment {
    pub model: u16,
    pub chr: crate::chr::Chr,
    /// Hidden (024b).
    pub hidden: bool,
    /// Parts hidden by number (Ch_ModelSetHide), and every part's alpha when one was set for all.
    pub parts_hidden: Vec<bool>,
    pub parts_alpha: Option<f32>,
    /// Its element values and last frame, and its cloth (the Brotherhood's tassels) with what the last frame gave the draw.
    pub joints: Option<(u16, Vec<crate::chr::elements::Joint>)>,
    pub frame: Option<ChrFrame>,
    pub cloth: Option<crate::chr::cloth::ClothState>,
    pub cloth_draw: Option<std::sync::Arc<crate::chr::cloth::ClothDraw>>,
}

/// One of the eight message windows: the event side's record (msg_window) and the message module's part.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Window {
    pub message: Option<usize>,
    /// Screen position in the original's 512 × 448 frame, and how the window sits on it (4: centred there, 2: its
    /// right edge there; otherwise its top left corner).
    pub x: i32,
    pub y: i32,
    pub align: i32,
    /// +0x14: 0 closed, 1 asked to open, 2 shown, 3 closing (the frame's state each frame after the workers).
    pub atel_state: i16,
    /// +0x1d: the open mode (bit 1 choices, bit 3 an explicit size, bit 4 a message wait, bit 5 a choice wait, bit
    /// 6 the number entry).
    pub mode: u8,
    /// +0x18: the text flags (009d; low nibble the text type, 0x400 pages go on by themselves, 0x2000/0x8000 the
    /// size type).
    pub flags: u32,
    /// The choice highlighted when the window opens, and the one cancel picks.
    pub first_choice: u8,
    pub cancel_choice: u8,
    /// The frame type a script set (0066).
    pub style: Option<u8>,
    /// The message module's frame, text and choice records.
    pub to: msg_to::To,
    /// The values the text's placeholders show (32 slots per window: 009e sets the staged type +0 and the
    /// value +4); a slot not listed is (0xff, −1), as the message module's reset leaves them.
    pub values: Vec<(u8, i32)>,
    /// The slots' active types (+1), copied from the staged ones when the window opens; the {12:3n}
    /// macros read these. A slot not listed is 0xff (none).
    pub value_types: Vec<u8>,
    /// FFX-2: the worker whose balloon the window is.
    pub speaker: i32,
    /// The window's colour word (00a2: four bytes) and the text flags added to its flags when it opens (0256 /
    /// 0257: 0x8000 or none).
    pub color: u32,
    pub extra_text_flags: u32,
    /// The message's entry counts (0141): digits of its number entry in the low nibble, choices in the high
    /// byte.
    pub entry_counts: u16,
    /// The number entry's digit cursor, the digit it goes back to, and the number it shows (010f).
    pub number_cursor: u8,
    pub number_start_cursor: u8,
    pub number_value: u32,
    /// The number entry a window opened with flag 0x40 takes (its input record).
    pub number: Option<NumberEntry>,
}

/// A number entry window's input: digits picked by a cursor, each stepped up or down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NumberEntry {
    /// +1: 2 once confirmed.
    pub state: u8,
    /// +2 the digit under the cursor (0: the leftmost), +3 the one it starts on, +4 / +5 the first and the
    /// count.
    pub cursor: i8,
    pub start_cursor: i8,
    pub first: i8,
    pub digits: i8,
    /// +0xc the number, +0x10 the one it starts with.
    pub value: i32,
    pub start: i32,
}

/// Powers of ten by digit place + 1 (its first entry is not one).
const DIGIT_PLACES: [i32; 10] =
    [0x003b_3b3b, 1, 10, 100, 1000, 10000, 100_000, 1_000_000, 10_000_000, 100_000_000];

impl NumberEntry {
    /// 8af730: the window opens on cursor `cursor` (and goes back to `start`) with `value`; the page's layout gives
    /// it its digits.
    pub fn new(cursor: i32, start: i32, value: i32) -> Self {
        let clamp = |v: i32| v.clamp(0, 7) as i8;
        NumberEntry {
            state: 0,
            cursor: clamp(cursor),
            start_cursor: clamp(start),
            first: 0,
            digits: 0,
            value,
            start: value,
        }
    }

    /// 8b8880: the page's layout has come to the number's `digits`: not yet running, the cursors within them.
    pub fn lay_out(&mut self, digits: i8) {
        let within = |v: i8| if digits - 1 < v { digits - 1 } else { v.max(0) };
        (self.state, self.first, self.digits) = (0, 0, digits);
        (self.cursor, self.start_cursor) = (within(self.cursor), within(self.start_cursor));
    }

    /// One frame of input: `repeat` the pressed-with-repeat word, `pressed` the pressed word.
    pub fn step(&mut self, repeat: u32, pressed: u32) {
        if repeat & 0x2000 != 0 {
            self.cursor = self.cursor.wrapping_add(1);
        }
        if repeat & 0x8000 != 0 {
            self.cursor = self.cursor.wrapping_sub(1);
        }
        let place = |e: &Self| {
            let k = (i32::from(e.digits) - i32::from(e.cursor)).clamp(0, 9) as usize;
            let p = DIGIT_PLACES[k];
            (p, if k == 0 { -1 } else { e.value / p % 10 })
        };
        if repeat & 0x1000 != 0 {
            let (p, d) = place(self);
            self.value = self.value.wrapping_add(if d == 9 { p.wrapping_mul(-9) } else { p });
        }
        if repeat & 0x4000 != 0 {
            let (p, d) = place(self);
            self.value = self.value.wrapping_add(if d == 0 { p.wrapping_mul(9) } else { -p });
        }
        let (n, c) = (self.digits, self.cursor);
        self.cursor = if n - 1 < c {
            self.first - n + c
        } else if c < self.first {
            c - self.first + n
        } else {
            c
        };
        if pressed & 0x40 != 0 {
            self.cursor = self.start_cursor;
            self.value = self.start;
        }
        if pressed & 0x20 != 0 {
            self.state = 2;
        }
    }
}

/// Character names in the save image: one 0x14-byte slot per character, NUL-terminated.
pub const NAMES: usize = 0x634C;
pub const NAME_SLOT: usize = 0x14;

/// One event message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    /// What the player reads: characters and line breaks (control codes left out).
    pub text: String,
    /// With control codes shown as `{xx}` / `{xx:yy}`.
    pub raw: String,
    /// How many of the last lines are choices.
    pub choices: u8,
    /// The text table's word for it (the window's +0x16: the choices in the high byte, a number entry's digits in
    /// the low nibble).
    pub word: u16,
    /// The message as stored (up to its NUL): what the 2D layer measures and draws. Empty for messages made at
    /// run time.
    pub bytes: Vec<u8>,
}

impl Message {
    pub fn len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// The camera the scripts set (map space).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CameraState {
    pub position: Option<[f32; 3]>,
    pub focus: Option<[f32; 3]>,
    pub roll: f32,
    /// Distance from the eye to the screen plane in the original's 512 × 448 frame (sets the field of view);
    /// zero until a script sets it.
    pub screen_distance: f32,
    /// The eye's and the focus's fixed places (6002 / 6020) while nothing else places them.
    eye_fixed: Option<[f32; 3]>,
    focus_fixed: Option<[f32; 3]>,
    /// Timed moves of the eye and the focus, the roll and the screen distance (whose targets follow).
    eye_move: crate::camera_move::PartMove,
    focus_move: crate::camera_move::PartMove,
    roll_move: crate::camera_move::ValueMove,
    distance_move: crate::camera_move::ValueMove,
    roll_target: f32,
    distance_target: f32,
    /// Ticks left of the move channels: 0–2 the eye's three values, 3 and 4 the roll and the screen distance, 5–7 the
    /// focus's three values. A move of n frames keeps its channels busy for n + 1 polls from the tick it is set.
    timers: [u32; 8],
    /// Eye channels (bits 0–4) the next eye move time applies to; all until a script picks, and only for one
    /// move.
    parts: Option<u8>,
    /// Script paths the focus and the eye follow (6047 / 6046).
    focus_path: Option<PathMove>,
    eye_path: Option<PathMove>,
    /// The field camera following the player (when a script turns it on).
    pub follow: crate::follow_camera::FollowCamera,
}

impl CameraState {
    /// The eye's channels or its path move (what a camera wait waits for) are under way.
    pub fn is_moving(&self) -> bool {
        self.timers[0..5].iter().any(|&t| t > 0) || self.eye_path.is_some()
    }

    /// The focus's channels or its path move are under way.
    pub fn focus_moving(&self) -> bool {
        self.timers[5..8].iter().any(|&t| t > 0) || self.focus_path.is_some()
    }

    /// Set the roll (radians); it takes effect at once unless its move runs.
    fn set_roll(&mut self, roll: f32) {
        self.roll_target = roll;
        self.roll_move.value = roll;
        if !self.roll_move.channel.active() {
            self.roll = roll;
        }
    }

    fn update(&mut self) {
        for t in &mut self.timers {
            *t = t.saturating_sub(1);
        }
    }

    /// One tick of the script camera after the follow camera's (`follow`: its focus and eye while it follows):
    /// paths step, then each part's timed moves take it from where they started towards its target (the eye
    /// around the focus's target), and the roll and the screen distance move.
    fn process(&mut self, follow: Option<([f32; 3], Option<[f32; 3]>)>) {
        let focus_t = match follow {
            Some((f, _)) => Some(f),
            None => self.path_tick(false).or(self.focus_fixed).or(self.focus),
        };
        let follow_eye = follow.and_then(|f| f.1);
        let mut polar = None;
        let eye_t = match self.path_tick(true) {
            Some(p) => Some(p),
            None => match (self.follow.polar, focus_t) {
                (Some(p), Some(f)) if self.eye_path.is_none() => {
                    polar = Some(p);
                    Some(crate::camera_move::polar_point(f, p))
                }
                _ => self.eye_fixed.or(self.position),
            },
        };
        match follow {
            Some((f, _)) => self.focus = Some(f),
            None => {
                if let Some(t) = focus_t {
                    self.focus = Some(self.focus_move.apply(t, eye_t.unwrap_or(t), None));
                }
            }
        }
        if let Some(e) = follow_eye {
            self.position = Some(e);
        } else if let Some(t) = eye_t {
            self.position = Some(self.eye_move.apply(t, focus_t.unwrap_or(t), polar));
        }
        self.roll = self.roll_move.apply(self.roll_target, true);
        self.screen_distance = self.distance_move.apply(self.distance_target, false);
    }

    /// One tick along a script path: the point at the place (clamped to 0..1), with its roll set; the place
    /// moves on by the step, and the path ends (the part fixed at its point) once the place was clamped or the
    /// step is zero.
    fn path_tick(&mut self, eye: bool) -> Option<[f32; 3]> {
        let slot = if eye { &mut self.eye_path } else { &mut self.focus_path };
        let m = slot.as_mut()?;
        let clamped = !(0.0..=1.0).contains(&m.t);
        m.t = m.t.clamp(0.0, 1.0);
        let at = m.path.eval(m.t);
        m.t += m.step;
        let end = clamped || m.step == 0.0;
        if end {
            *slot = None;
        }
        let [x, y, z, roll] = at?;
        self.set_roll(roll);
        if end {
            if eye {
                self.eye_fixed = Some([x, y, z]);
            } else {
                self.focus_fixed = Some([x, y, z]);
            }
        }
        Some([x, y, z])
    }
}

/// Player input for one tick.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    /// Left stick or d-pad, −1..1 (x right, y forward).
    pub stick: [f32; 2],
    /// Confirm pressed this tick (advances messages, talks).
    pub confirm: bool,
    pub cancel: bool,
    /// The second talk button pressed this tick (square on a PlayStation pad): talks with another signal type.
    pub alt: bool,
    /// The stick moved from rest this tick (for menus and choices).
    pub stick_pressed: bool,
    /// The pad word the scripts read (pressed this tick: 0x20 confirm, 0x40 cancel, 0x80 the second talk button,
    /// 0x1000 up, 0x4000 down, ...). Zero lets the fields above stand for it.
    pub pad: u32,
    /// The pad word of buttons held (the scripts' other word). Zero lets `pad` stand for it.
    pub held: u32,
    /// Cancel held: the player walks instead of running.
    pub walk: bool,
    /// The right stick, −1..1 (x right, y forward), and whether a pad with sticks is there (Lulu's Fury window
    /// reads it; without one it takes left / right presses).
    pub right_stick: [f32; 2],
    pub analog: bool,
    /// The clock's value the random streams are seeded from (1–256: 798950), as the host reads it; 0: none (runs
    /// meant to repeat).
    pub clock: u32,
}

/// What the engine keeps in globals from one event to the next, besides the save image and the motion files.
#[derive(Debug, Clone)]
pub struct HandOver {
    pub globals: Globals,
    pub sound: sound::SoundState,
    pub rng_streams: rng_streams::RngStreams,
    pub crt_rand: face::CrtRand,
    /// The player control's heading (Sg_EventjumpInit clears only its fixed one).
    pub heading: SgControl,
    pub pad_prev_held: u32,
    pub summon_variant: i8,
    pub walk_mesh_shade: bool,
    pub menu_exit_value: i32,
    /// The view and screen matrices last published: the camera's records start anew with an event, these stay until the
    /// first camera of the next one.
    pub view: (Option<[f32; 16]>, Option<[f32; 16]>),
}

/// A value moving linearly to a target over a number of ticks (the original's interpolated character values).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Eased {
    pub value: f32,
    target: f32,
    step: f32,
}

impl Eased {
    pub fn new(value: f32) -> Eased {
        Eased { value, target: value, step: 0.0 }
    }

    /// Move to `target` over `frames` ticks (at once when 0 or less).
    pub fn set(&mut self, target: f32, frames: i32) {
        self.target = target;
        if frames <= 0 {
            self.value = target;
            self.step = 0.0;
        } else {
            self.step = (target - self.value) / frames as f32;
        }
    }

    fn tick(&mut self) {
        if self.step != 0.0 {
            self.value += self.step;
            if (self.step > 0.0 && self.value >= self.target)
                || (self.step < 0.0 && self.value <= self.target)
            {
                self.value = self.target;
                self.step = 0.0;
            }
        }
    }
}

/// One light of the field light set as the character engine keeps it (Sg_LightGetColor / Sg_LightGetDir): a
/// colour (0–1, its fourth value kept as set) and the direction it shines in (the ambient, index 3, has none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldLight {
    pub color: [f32; 3],
    pub color_w: f32,
    pub dir: [f32; 4],
}

impl FieldLight {
    /// A light from the 0–255 colour and the angles (degrees) scripts pass (836520): the colour / 255, the
    /// direction (sin yaw · cos pitch, sin pitch, cos yaw · cos pitch) from the angles · 3.141592 / 180, each
    /// wrapped (Ch_SetRotX).
    pub fn from_script(r: i32, g: i32, b: i32, yaw: i32, pitch: i32) -> FieldLight {
        let radians = |deg: i32| crate::chr::wrap((f64::from(deg as f32) * 3.141_592 / 180.0) as f32);
        let (p, y) = (radians(pitch), radians(yaw));
        let (sp, cp) = (f64::from(p).sin() as f32, f64::from(p).cos() as f32);
        let (sy, cy) = (f64::from(y).sin() as f32, f64::from(y).cos() as f32);
        FieldLight {
            color: [r, g, b].map(|c| c as f32 / 255.0),
            color_w: 0.0,
            dir: [sy * cp, sp, cy * cp, 0.0],
        }
    }

    /// The direction the light shines in (game space).
    pub fn direction(&self) -> [f32; 3] {
        [self.dir[0], self.dir[1], self.dir[2]]
    }
}

/// Values natives set for parts of the engine: sound switches, the character ID effect
/// tables, the cloth wind, screen and shape switches.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EngineValues {
    /// Sound switches (0151 sets bit n).
    pub sound_switches: u32,
    /// Event bits (017a sets bit n; an event effect load clears them).
    pub event_bits: u32,
    /// Set by 017a(9) and cleared by 017a(10) on scene 0x5e, room 0x186: nothing reads it.
    pub unread_scene_switch: bool,
    /// The screen copy switch (4014).
    pub screen_copy: bool,
    /// Character ID effect variables (4017) and the current set's effect bytes (403b).
    pub id_vars: Vec<i32>,
    pub id_effects: [u8; 8],
    pub id_set: usize,
    /// The cloth wind (4036).
    pub cloth_wind: Option<[f32; 3]>,
}

impl EngineValues {
    /// 403b(i, v): an effect byte of the current set (four a set).
    fn set_id_effect(&mut self, i: i32, v: u8) {
        if let Some(b) =
            usize::try_from(self.id_set as i32 * 4 + i).ok().and_then(|k| self.id_effects.get_mut(k))
        {
            *b = v;
        }
    }
}

/// The field's three directional lights and its ambient (index 3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldLights(pub [FieldLight; 4]);

impl Default for FieldLights {
    /// What every event start sets before its scripts run.
    fn default() -> Self {
        FieldLights([
            FieldLight::from_script(0x53, 0x53, 0x53, 0x82, 0x4C),
            FieldLight::from_script(0x37, 0x37, 0x37, 0x136, 0xE),
            FieldLight::from_script(0x12, 0x12, 0xD, 0x82, 0x11C),
            FieldLight::from_script(0x50, 0x5A, 0x69, 0, 0),
        ])
    }
}

/// A model's face animation data (`.chr`) and its face sprites (the remaster's).
pub type ModelFace = (Option<std::sync::Arc<face::FaceData>>, Option<std::sync::Arc<face::CharFace>>);

pub use guide_map::GuideMap;

impl FieldState {
    /// A battle body's model data (read once): its block, joints, motion lists, relations, own effect data, parts
    /// and option points.
    pub(crate) fn battle_model_data(&mut self, model: u16) -> crate::battle::bodies::ModelData {
        self.model_data(model);
        crate::battle::bodies::ModelData {
            block: self.model_blocks.get(&model).copied().flatten().unwrap_or_default(),
            joints: self.model_joints.get(&model).copied().unwrap_or(0),
            lists: self.model_motion_lists_all.get(&model).cloned().flatten(),
            relations: self.model_relations.get(&model).cloned().unwrap_or_default(),
            effect: self.model_effects.get(&model).cloned().flatten(),
            parts: self.model_parts.get(&model).copied().unwrap_or(0),
            part_bones: self.model_part_bones.get(&model).cloned().unwrap_or_default(),
            optpos: self.model_optpos.get(&model).cloned().flatten(),
        }
    }
}

/// The magic effect file loaded (−1 none) and its state value (−1 none), which the effect natives keep; a count
/// one magic effect starts (−1 off) and the coin it sets for 6080.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicState {
    pub file: i32,
    pub slot: i32,
    pub stop_count: i32,
    pub coin: bool,
}

impl Default for MagicState {
    fn default() -> Self {
        MagicState { file: -1, slot: -1, stop_count: -1, coin: false }
    }
}

/// Everything natives act on.
#[derive(Debug, Clone, Default)]
pub struct FieldState {
    /// Values natives set for engine parts, kept as the original keeps them.
    pub engine: EngineValues,
    /// The engine's scene number (the event number) when known: FFX's only, whose scenes' own rules go by it.
    pub scene: Option<u16>,
    /// The event number of either game.
    pub event_number: Option<u16>,
    /// Map groups not drawn (bit per mesh instance `m_groupID`): group 3 from the map's load; native 8000 turns
    /// groups on and off.
    pub hidden_map_groups: u32,
    /// The groups the scene shows (its +0xfb14: bit per group): none when a map has just loaded
    /// (fieldMapShutdown clears it and fieldMapInitialize hides by it), then what the map's draw last applied
    /// (90bf10 → 66d610, each frame the map's draw switch is on).
    pub map_groups_shown: u32,
    /// The map at hand was found without display objects (reported once per map).
    pub map_without_objects: bool,
    pub actors: Vec<Actor>,
    pub windows: [Window; 8],
    /// FFX-2's message module.
    pub ffx2_windows: crate::ffx2::window::Windows,
    pub camera: CameraState,
    /// The event camera system's memory.
    pub cam: crate::event_camera::CamMem,
    /// The shown camera's view matrix as the original builds it (row-major, points as rows).
    /// The camera's screen matrix (screen slot 0), published with the view.
    pub cam_screen: Option<[f32; 16]>,
    /// The effect geometry of the frame's draw phase (the event effect's, then the map effects'), with the
    /// folder its textures are in.
    pub vfx: std::sync::Arc<Vec<crate::ppp::vfx::Mesh>>,
    /// The effect texture lists read so far, and the field map's model or 2D layers (its effect textures are beside them).
    pub texture_lists: crate::ppp::textures::TextureLists,
    /// The character models' own effect textures, as read.
    pub body_textures: std::collections::HashMap<u16, crate::ppp::textures::Pages>,
    pub map_model: Option<String>,
    /// The engine's frame-wide effect alpha scale (256 at the frame's start; each model update sets it, the
    /// shape fields drawn after read it).
    pub vfx_alpha_scale: f32,
    pub cam_view: Option<[f32; 16]>,
    /// The characters seen by another camera over the picture.
    pub second_view: second_view::SecondView,
    /// Each worker's camera handle (the original's worker +0x3c), 0 until a camera native first needs one.
    pub cam_slots: Vec<u32>,
    /// The worker the script header names (+0x18; its camera handles are of the event camera's kind).
    pub camera_worker: u16,
    /// The event's character worker count as the machine keeps it (header +0x36 less +0x1c, +0x16 and +0x14).
    pub chr_worker_count: i32,
    /// The game's random streams (the camera's shakes use stream 9).
    pub rng_streams: rng_streams::RngStreams,
    /// The magic effect state other natives look at.
    pub magic: MagicState,
    /// The character data cache's entries.
    pub chr_cache: chr_cache::ChrCache,
    /// Character reads (0203) running: the machine's 512-bit mask, OR'd (voice standbys wait for it).
    pub chr_read_mask: u32,
    /// The voice natives' and the sound driver's voice state.
    pub voice: voice::VoiceState,
    /// The event's 2D shapes.
    pub shapes: shapes::Shapes,
    /// The worker records the engine steps (the original's layout).
    pub workers: crate::workers::Workers,
    /// Each worker's character record (the original's layout), once it binds a body.
    pub chrs: Vec<Option<crate::chr::Chr>>,
    /// The event script header's area word (+0x1e) and, with its bit 15, its table (+0x28): the encounter area of the player's ground.
    pub area_table: Option<(u16, Vec<u16>)>,
    /// The event effect running in the sandbox (00db–00de).
    pub effects: effects::Effects,
    /// The engine's ET machine (opu): its globals (binds, bodies, status table) and instances.
    pub et: crate::et::Machine,
    /// The rcef framework's main context (DAT 25d5a20, a global the effect files share; empty: never used).
    pub rcef_main: Vec<u8>,
    /// Each body's matrices from the last batch.
    pub chr_frames: Vec<Option<ChrFrame>>,
    /// The models' cloth (none for a model without), each body's cloth state (with the model it is for) and
    /// what its last frame gave the draw.
    pub model_cloth: std::collections::HashMap<u16, Option<std::sync::Arc<crate::chr::cloth::ClothData>>>,
    /// The models' PS2 meshes (what an effect breaks into pieces).
    pub model_solids: std::collections::HashMap<u16, Option<std::sync::Arc<crate::chr::solid::SolidModel>>>,
    pub cloth: Vec<Option<(u16, crate::chr::cloth::ClothState)>>,
    pub cloth_draws: Vec<Option<std::sync::Arc<crate::chr::cloth::ClothDraw>>>,
    /// Ch_ClothReset asked for a body: its cloth starts over from the mesh before its next frame.
    pub cloth_reset: Vec<bool>,
    /// Each body's element values (+0xe4..) and the model they belong to.
    pub chr_joints: Vec<Option<(u16, Vec<crate::chr::elements::Joint>)>>,
    pub chr_globals: crate::chr::Globals,
    /// The positional sound slots.
    pub pos_sounds: pos_sound::PosSounds,
    /// The event's step sounds.
    pub footsteps: footsteps::Footsteps,
    /// The event's steps over a battle.
    pub footsteps_kept: Option<footsteps::Footsteps>,
    /// The engine globals that outlive the event.
    pub globals: Globals,
    /// The effects' point lights, and what each worker's body takes from them.
    pub point_lights: point_lights::PointLights,
    pub point_lit: Vec<point_lights::BodyLight>,
    /// Each worker's two attached bodies (0006): the model, its record, the mount point on the worker's body.
    pub attachments: Vec<[Option<Attachment>; 2]>,
    /// The music side of the sound driver and the commands for the remaster's sound layer.
    pub sound: sound::SoundState,
    /// The effect files' sounds cued outside a battle.
    pub effect_sounds: sound::EffectSounds,
    /// The guide map (the field's small map), when the field has one.
    pub guide_map: Option<GuideMap>,
    /// The markers the event's script file gives it.
    pub guide_markers: guide_map::markers::EventMarkers,
    /// The event machine's 32-entry table that native 1000 fills (8 bytes each: x / 8 with bit 7, y / 4, the
    /// worker, a value). Nothing in the remaster reads it.
    pub point_table: [[u8; 8]; 32],
    /// The event's messages, decoded.
    pub messages: Vec<Message>,
    /// Item, treasure and equipment tables (FFX).
    pub items: Option<Arc<crate::items::ItemTables>>,
    /// The party stat recompute's tables and what it keeps outside the save image.
    pub stat_tables: Option<Arc<crate::stats::StatTables>>,
    pub stats: crate::stats::StatsState,
    /// What a new game's save image is made from (023d).
    pub new_game_tables: Option<Arc<crate::new_game::NewGameTables>>,
    /// The Al Bhed primer word of the save as it was loaded (save +0x3d10 when the save was read), for
    /// the session to set; without it the save image's word now stands for it.
    pub primers_loaded: Option<i32>,
    /// A switch only the debug menu toggles (0265).
    pub debug_menu_switch: i32,
    pub input: Input,
    /// Worker the player controls.
    pub player: Option<usize>,
    /// The character engine's walk mesh (the map package's, page by page).
    pub walk_mesh: Option<walk_mesh::WalkMesh>,
    /// The walk-mesh shade switch (DAT_013034b8): set from each walk mesh loaded, kept when a map has none.
    pub walk_mesh_shade: bool,
    /// The background colour from before the effects set theirs.
    /// (Kept here, not with the ET machine: effects reach it while the host has the machine lent.)
    pub kept_background: Option<[i32; 4]>,
    /// The map's fog from its PS2 map package (the scripts may change it).
    pub map_fog: Option<MapFog>,
    /// The map's particle effects as natives switch them.
    pub map_effects: map_fx::MapEffects,
    /// The stadium's special shot object (map 0xad's background object 0x20008), made at the map's load.
    pub special_shot: Option<blitz_shot::SpecialShot>,
    /// The S.S. Liki's spray, its map's background object.
    pub ship_spray: ship_spray::ShipSpray,
    /// The same of the airship's battles over the sea, and the matrix its sea was last given (Yn_SeaSetMatrix 91ae60).
    pub airship_sea: airship_sea::AirshipSea,
    pub sea_matrix: crate::chr::elements::Mat,
    pub map_effects_on: map_fx::EffectsOn,
    /// The map effects' particle runtime (from the map package's table).
    pub map_runtime: Option<Box<map_fx::MapRuntime>>,
    /// The map has particle programs that do not run (FFX-2's).
    pub map_effects_waiting: bool,
    /// What graphicWaveStrength (66e850, from 805c / 806b) set in the loaded map's sea.
    pub sea_waves: sea_waves::SeaWaves,
    /// The particle runtime's pause (8066 sets it; an effect may too).
    pub particle_pause: i32,
    /// The PS2 map's pre-rendered background layers.
    pub pre_bg: pre_bg::PreBg,
    /// The remaster's map id (the hash of the map path) and language type (jp 0, us 1, fr 2, es 3, de 4, it 5,
    /// kr 9, ch 10) and its +0 (0 Japanese, 1 western, 3 Korean / Chinese).
    pub map_id: u32,
    pub language_type: Option<u32>,
    pub language_region: u32,
    /// The event's character set (for texts natives build at run time).
    pub charset: Option<std::sync::Arc<Charset>>,
    /// The texts natives hand out addresses of, and the last message asked for.
    pub texts: text_space::TextSpace,
    pub last_text: i32,
    /// The PS2 map package (for its walk mesh pages) and the page switch the event step applies next frame
    /// (kind: 1 with the guide map, 2 without; the two pages, −1 none).
    pub map_package: Option<std::sync::Arc<[u8]>>,
    pub page_switch: (u8, i8, i8),
    /// The map display switches (map load sets 0x11, 0x4000 with a background stream; 8001 bit 0x10).
    pub map_display: u32,
    /// 8001(0) unlinked the map's sky instances from their bounds (643df0 → 66e7b0: each m_DObjKind 1 instance's
    /// bounds +0x1c m_meshInstance = 0, so the world's draw skips it; 8001(on ≠ 0) links them again).
    pub sky_off: bool,
    /// The screen distortion (01e2–01e6).
    pub distortion: Distortion,
    /// The pad vibration channels.
    pub vibration: vibration::Vibration,
    /// The PS2 fog block, what the loaded map's GlobalCamera gives the remaster's scene context at the map's
    /// set-up (the 3D model's, else the layers'), and the background colour 8045 gives the remaster.
    pub ps_fog: fog::PsFog,
    pub map_scene: Option<fog::MapScene>,
    pub background: Option<[f32; 3]>,
    /// The map's colour scale (the effects').
    pub map_colour: Option<[f32; 3]>,
    /// The map's clut effect.
    pub map_yiq: MapYiq,
    /// Achievements the scripts unlocked (025b).
    pub achievements: Vec<i32>,
    /// The message module's menu pad (pressed and repeating buttons).
    pub menu_pad: msg_to::MenuPad,
    /// The player control's heading state.
    pub sg: SgControl,
    /// Remaster switches natives hand over: the shadow solution (025e → graphicSwitchShadowSolution) and the
    /// loading screen request (025f(a, b)).
    pub shadow_solution: Option<i32>,
    pub loading_screen: Option<(i32, i32)>,
    /// Debug-build memory blocks (c054 allocates; their addresses are 0x7000_0000 + index << 20).
    pub debug_heap: Vec<Vec<u8>>,
    /// The shared battle motions (loaded, and the flag 70a2's wait clears first).
    pub regmot_ready: bool,
    pub regmot_flag: bool,
    /// 70a2 read the file itself (holding its data).
    pub regmot_data: bool,
    /// The system block's eight variable slots (+0x1a4 + slot·8: the address, +4; 101c sets).
    pub sys_slots: [(i32, u32); 8],
    /// Pending key items (on, and the bits; 0234 grants them).
    pub key_pending: (u32, u32),
    /// The morph weight 01a4 gives each display object.
    pub mime_params: Vec<Option<f32>>,
    /// The pad's held word last frame and the buttons let go this frame (the pad history's +8, kept).
    pub pad_prev_held: u32,
    /// What the save and load screens (0) or the battle code leave when they close (01fb reads it).
    pub menu_exit_value: i32,
    pub pad_released: u32,
    /// The steps run, and the last one in which a script read the directions or the stick, and one in which it read the
    /// presses (Aerugo's own, for [`skip`]).
    pub ticks_run: u64,
    pub steering_read: std::cell::Cell<u64>,
    pub presses_read: std::cell::Cell<u64>,
    /// The last step in which a script waited for a press, and the buttons it takes.
    pub press_awaited: (u64, u32),
    /// The pad block's analog bytes and second word (0121 / 0122 / 0251).
    pub pad: pad::PadBlock,
    /// c007's map and entrance ([133085c], [1330860]; 0x17 and 0 from 88e8f3): where the event system's start
    /// (87bd90 → 88ea60) jumps when it runs again (the soft reset, not ported).
    pub debug_jump_target: [i32; 2],
    pub debug_flags: Vec<u8>,
    /// 4043(a, b) → 830120: [13008c4], [13008c8], the pair the type-3 character shadows hand 642fb0 (830240);
    /// 82e8ab, 82ec3a and 8302b0 read them too (not ported: nothing here reads this yet).
    pub shadow_pair: [i32; 2],
    pub chr_lights: Vec<[u8; 0x2c]>,
    /// The PS2 display's two-circuit blend switch (00b2 Sg_EnableTkAnti 83add0: [130181e], for its return). Its
    /// only reader 83b140 (GS PMODE / DISPLAY2 with 00b3 / 00b4's offsets) is referenced nowhere in the
    /// remaster: PS2-only, nothing drawn.
    pub display_blend_on: u8,
    /// The PS2 map's display objects and keyframe tracks, and the keyframe slots playing them.
    pub map_objects: Option<std::sync::Arc<map_objects::MapObjects>>,
    pub keyframes: map_objects::Keyframes,
    /// The map animations' clock (60 a second, from the event's start).
    pub map_clock: u32,
    /// The remaster's texture animations of the map (its materials' swap textures).
    pub texture_animations: Option<texture_animation::TextureAnimations>,
    /// The same of its 2D layers.
    pub layer_animations: Option<texture_animation::TextureAnimations>,
    /// The field light characters are lit by (reset at every event start, set by native 4013).
    pub lights: FieldLights,
    /// What the loaded map's GlobalCamera gives the character lighting (the 3D model's, else the layers'),
    /// whether the map has layers, whether the event's header names a map (it then unloads the last one) and
    /// whether that map's package read (its set-up then runs), and the story value as the step last read it
    /// (two maps' set-ups go by it).
    pub map_light: Option<chr_light::MapLight>,
    pub map_has_layers: bool,
    pub map_named: bool,
    pub map_set_up: bool,
    /// The map's set-up waits for the scene's next render.
    pub map_setup_pending: bool,
    /// The texture video this frame shows (its movie and clock), for the renderer.
    pub texture_video_shown: Option<texture_video::Shown>,
    pub story: u16,
    /// The loaded map is one of the six whose set-up turns the map-alpha switch off.
    pub map_alpha_off_at_setup: bool,
    /// The next scene a map change set up (map, entrance from the save image), for the session to load, and the
    /// map change under way.
    pub jump: Option<(i32, i32)>,
    pub map_change: Option<map_change::MapChange>,
    /// The remaster's loading screen comes up for the next scene.
    pub next_loading_screen: bool,
    /// The autosave written this frame (ffx_000's bytes) for the host to write; the chocobo comes up with it.
    pub autosave_file: Option<Vec<u8>>,
    /// A menu was up (its end, wherever it closed, is AtelRecoverFromMenuCallback's).
    pub menu_was_open: bool,
    /// A map change asked for the software reset (not ported: reported).
    pub soft_reset: bool,
    /// Character ids in the three party slots (from the save image, refreshed every tick).
    pub party: [u8; 3],
    /// Random values to hand out instead of the generator's (replaying a recording of the original).
    pub rng_replay: std::collections::VecDeque<u32>,
    /// Where the player stood when the scripts of the last tick were done (before its own walk), and the
    /// step from there to where it stands is what triggers test. A script placing it late in a tick (in a later
    /// pass) is then not seen as a step the tick after (bjyt0400 f1435), as in the original, which takes the
    /// step from the player's own update.
    pub player_prev: [f32; 3],
    player_start: Option<[f32; 3]>,
    /// The player has control (scripts turn it on and off); talking needs it.
    pub user_control: bool,
    /// The body the player's control moves (the control system's choice).
    pub controlled: Option<usize>,
    /// The workers whose bodies a push bumped this frame (the bump signal, type 2).
    pub bump_signals: Vec<usize>,
    /// Added to every talk radius (a script sets it; 0 by default).
    pub talk_reach: f32,
    /// The talk started this tick, while workers offer themselves.
    pub talk: Option<Talk>,
    pub control: PlayerControl,
    /// Frame counts of each model's motions by motion number, as the host loads them.
    /// The water level (4001; far below everything at an event's start): a swimming character deeper than one
    /// below it takes its diving slot.
    pub water_level: f32,
    /// Each model's face animation data (`.chr`) and the remaster's face sprites.
    pub model_faces: std::collections::HashMap<u16, ModelFace>,
    /// The C runtime's random numbers (the face animation's blink waits and holds).
    pub crt_rand: face::CrtRand,
    /// The game files, for what scripts load as they run (motion files).
    pub vfs: Option<Vfs>,
    /// The game and the event script's path.
    pub game: Option<Game>,
    pub event_path: String,
    /// The character engine's motion groups (carried from event to event by the host).
    pub motion_groups: motion_engine::Groups,
    /// Each model's PS2 joint count and joint relations to other characters' motions (`.chr` data).
    pub model_joints: std::collections::HashMap<u16, usize>,
    /// The models' own ET data (the character data's +0x60 section, version 0xb on; the block's +0x120 / +0x124).
    pub model_effects: std::collections::HashMap<u16, Option<std::sync::Arc<Vec<u8>>>>,
    pub model_relations: std::collections::HashMap<u16, Vec<std::sync::Arc<motion_engine::Relation>>>,
    /// The alternative motion clock (native 4022).
    pub alt_clock: bool,
    /// Each model's own motion lists (`.chr` data).
    pub model_motion_lists: std::collections::HashMap<u16, Option<[Vec<u32>; 4]>>,
    /// The same tables' nine lists (the battle's motion sets reach lists 2 and 0 too).
    pub model_motion_lists_all: std::collections::HashMap<u16, Option<Vec<Vec<u32>>>>,
    /// Each model's option positions.
    pub model_optpos: std::collections::HashMap<u16, Option<std::sync::Arc<OptPos>>>,
    /// Each model's motion translation scale (`.chr` data).
    pub model_motion_scales: std::collections::HashMap<u16, Option<f32>>,
    /// Models' PS2 bones and parts (from their `.chr` data).
    /// The models' part counts (header +6).
    pub model_parts: std::collections::HashMap<u16, usize>,
    /// Each model part's bone (its part record's first u16).
    pub model_part_bones: std::collections::HashMap<u16, Vec<u16>>,
    pub model_rigs: std::collections::HashMap<u16, Option<std::sync::Arc<ChrRig>>>,
    /// Collision radii of models by id (None: no character data).
    pub model_radii: std::collections::HashMap<u16, Option<f32>>,
    /// Each model's block values (height defaults, scale).
    pub model_blocks: std::collections::HashMap<u16, Option<crate::chr::Block>>,
    /// Movie files by number (the game's video lists).
    pub movies: MovieLists,
    /// The movie playing, if any.
    pub movie: Option<Movie>,
    /// The film camera's table (LoadCameraData 6f6dc0, by the map: video/<film>.dat, 0xa8 bytes a film frame) and
    /// whether the map's films carry their own camera ([scene +0x10d2e]: lchb12).
    pub movie_camera: Option<std::sync::Arc<Vec<u8>>>,
    pub movie_own_camera: bool,
    /// PhyreScene +0 (65cbf0): the map is Luca's stadium pool, whose guide map has a place and margins of its own.
    pub in_stadium_pool: bool,
    /// A menu the scripts asked for (save, shop, name entry, ... by mode) and whether it is open; scripts stop
    /// while it is open. The result scripts read afterwards.
    pub menu: Option<MenuRequest>,
    pub menu_result: i32,
    /// The main menu while it is up, and Triangle's request for it (821750(0): it opens the next frame if the
    /// menu's gate lets it).
    pub main_menu: Option<Box<crate::main_menu::MainMenu>>,
    pub main_menu_asked: bool,
    /// The help screens (menu kind 0x400000, module 0xb) while up: the sphere monitor, the pad as its menu reads
    /// it, and what its frame shows.
    pub help: Option<Box<crate::smonitor::SMonitor>>,
    pub help_pad: crate::battle::menu::MenuPad,
    pub help_shown: Vec<crate::smonitor::Shown>,
    /// A lesson (menu kind 0x800000: save_apply, module 0x16) while it runs.
    pub lesson: Option<Box<Lesson>>,
    /// The menu's dummy controller (01f5 / 01f6 / 0232).
    pub menu_dummy: MenuDummy,
    /// eiAbmIsRun as the lesson's script sees it: the Sphere Grid set up and calculating.
    pub grid_running: bool,
    /// 0233's fade step for the menu (8ab260), taken by the menu's frame.
    pub menu_fade_step: Option<i32>,
    /// The pause (Start) and what it tells its movie.
    pub pause: pause::Pause,
    /// While a save or load menu is up: each step's pad as the menus read it (the host's save screen takes them,
    /// a step each).
    pub menu_pads: Vec<(u16, [f32; 2])>,
    /// The soundtrack the Config screen chose, for the sound layer to take.
    pub music_original: Option<bool>,
    /// The screen copy entries (4015) and their switch bits.
    pub screen_copies: [i32; 4],
    pub screen_copy_bits: u32,
    /// Encounter areas (btl.bin), the walking counters, battle random streams, an area scripts set in place
    /// of the save image's, and encounters switched off by the host.
    pub encounters: Option<Arc<crate::encounter::EncounterTable>>,
    pub encounter_counters: crate::encounter::Counters,
    pub encounter_area: i32,
    pub encounters_off: bool,
    /// The remaster's special features as the host keeps them (copied in each frame: the original's globals).
    pub specials: crate::special_features::SpecialFeatures,
    /// The battle turned Auto Battle off (7871f0); the host takes it.
    pub auto_battle_refused: bool,
    /// A battle about to start or running (scripts hold while it runs), and whether it has started.
    pub battle: Option<(crate::encounter::Battle, bool)>,
    /// How the battle starts (7002's flag: −1 without a transition, 1–3 a boss's, else the common one), and the
    /// transitions so far.
    pub battle_flag: i8,
    pub transitions: u16,
    /// The transition started for the battle to come, and the frames its picture may still take.
    pub transition: Option<Transition>,
    pub transition_hold: u8,
    /// The battle to come with its records made, and system_01 (read step 7 to step 10).
    pub battle_read: Option<(Box<crate::battle::Battle>, crate::battle::ChunkFile)>,
    /// The running battle once the host has read its files ([`Event::set_up_battle`]).
    pub battle_state: Option<Box<crate::battle::Battle>>,
    /// The summons' effect variant (DAT 1330830: native c05d sets it; 79d2f0 reads it through 887d00).
    pub summon_variant: i8,
    /// A battle was lost where losing is not allowed: the game over (AtelJumpGameOver) is due.
    pub game_over: bool,
    /// The field's lights as a battle's start keeps them (op_ffxlight_to_omdlight), for its end to put back.
    pub lights_before_battle: Option<FieldLights>,
    /// The map's state a battle's end puts back.
    pub map_before_battle: Option<Box<MapBeforeBattle>>,
    /// The event's message windows and texts while a battle's are in their place (the message module's two areas).
    pub event_messages: Option<Box<([Window; 8], Vec<Message>)>>,
    /// The map the running battle is fought on when it is not the field's (its model and 2D layers), read at
    /// the battle's set-up (MsBattleExe's step 8: the battle map load).
    pub battle_map: Option<(String, Option<String>)>,
    /// The running battle's own map number (the encounter group's word), while it has one.
    pub battle_map_number: Option<u16>,
    /// What the field does around the battle: its read's wait, the bodies kept, the return.
    pub around_battle: battle_tasks::AroundBattle,
    /// The callback queue's group 0 (each task with its state word).
    pub callbacks: std::collections::VecDeque<(sound::Callback, u32)>,
    /// The battle's return mode as its end keeps it for the tasks and the results screen (DAT 1326b4c), whether
    /// the battle takes the music over (DAT 1326bdd: the mode's bit 10 clear), the event's sound sets let go
    /// (DAT 1325b7c).
    pub battle_mode_copy: u32,
    /// The last battle was one a script started (DAT 112a9d4).
    pub battle_scripted: bool,
    pub battle_takes_music: bool,
    pub battle_sound_sets: bool,
    /// The buttons held the frame before, as the menus read them.
    pub menu_held_before: u16,
    /// What the last battle left for its results screen (DAT 2310ea0: the treasures go through it too, and 0217
    /// clears it), and the screen while it is up.
    pub battle_earned: Option<crate::results::Earned>,
    pub results: Option<Box<crate::results::Results>>,
    /// The event script's battle-return table: what a battle's end asks of the workers.
    pub battle_returns: Vec<aerugo_formats::script::BattleReturn>,
    /// The kernel tables battles read.
    pub battle_tables: Option<Arc<crate::battle::BattleTables>>,
    /// The main menu's own tables (the status table, its texts, the menu script, the faces' sizes).
    pub menu_tables: Option<Arc<crate::main_menu::tables::MenuTables>>,
    /// The running battle's script machine.
    pub battle_scripts: Option<Box<crate::battle::scripts::BattleScripts>>,
    /// Values natives set for parts of the engine not ported yet, by (native, worker or actor).
    pub settings: std::collections::HashMap<(u16, usize), Vec<Value>>,
    /// The shop price rate in percent, when scripts changed it from 100.
    pub shop_rate: Option<i32>,
    /// Each worker's kind.
    pub kinds: Vec<u8>,
    /// The event's entrance records (the save image says which one the party arrived by).
    pub entrances: Vec<aerugo_formats::script::Entrance>,
}

impl FieldState {
    /// The next script random number (rng_next(2)): a replayed one, else stream 2's.
    pub fn random(&mut self) -> u32 {
        self.rng_replay.pop_front().unwrap_or_else(|| self.rng_streams.next(2))
    }
}

impl World for FieldState {
    fn worker_ran(&mut self, w: usize, level: u8) -> Vec<u8> {
        self.worker_engine_step(w, level)
    }

    fn worker_will_run(&mut self, w: usize, save: &mut [u8]) {
        self.worker_pre_run(w, save);
    }

    // A worker runs with +0x34 bit 2 or +0x36 bit 6 set, or while no battle is requested or running
    // (; the field frame does not run during Aerugo's battles, so the request);
    // never with the system's +3 & 3 == 1, and with 2 only with +0x36 bit 15. (+0x34 bit 1 is the VM's on bit.)
    fn may_run(&mut self, w: usize) -> bool {
        let Some(wk) = self.workers.list.get(w) else { return true };
        let (f, f2) = (wk.flags(), wk.flags2());
        let mode = self.workers.sys.holds & crate::workers::holds::BATTLE_END;
        (f & 4 != 0 || f2 & 0x40 != 0 || self.battle.is_none())
            && mode != 1
            && (mode != 2 || f2 & 0x8000 != 0)
    }

    fn set_up(&mut self, w: usize) {
        if let Some(wk) = self.workers.list.get_mut(w) {
            wk.set_u16(crate::workers::FLAGS, wk.flags() | crate::workers::SET_UP);
        }
    }

    fn level_started(&mut self, w: usize, level: u8) {
        if let Some(wk) = self.workers.list.get_mut(w) {
            wk.reset_level(i32::from(level));
        }
    }

    fn after_workers(&mut self) -> Vec<(usize, u8)> {
        // 867950 (867ac1): after each pass the system's placed bit is cleared.
        self.workers.sys.scene &= !crate::workers::scene::PLAYER_PLACED;
        let mut out = Vec::new();
        if let Some(t) = self.talk_end().filter(|_| self.user_control) {
            out.push(t);
        }
        self.talk = None;
        out.extend(std::mem::take(&mut self.bump_signals).into_iter().map(|w| (w, trigger::BUMP)));
        out
    }

    fn party_worker(&mut self, slot: i32) -> Option<usize> {
        // The party's three slots hold character ids (0xFF empty); the worker playing that character answers.
        let chr = *self.party.get(usize::try_from(slot).ok()?)?;
        if chr == 0xFF {
            return None;
        }
        self.actors.iter().position(|a| a.character == Some(chr))
    }
}

impl FieldState {
    /// A field native the battle's scripts called on the stage's map (800d, 8000, 0189).
    pub(crate) fn battle_field_call(&mut self, call: crate::battle::FieldCall) {
        use crate::battle::FieldCall;
        match call {
            FieldCall::MapEffectFlag(id, v) => map_fx::set_flag_10(self, id, v == 0),
            FieldCall::MapGroup(group, mut on) => {
                if self.scene == Some(0x188) && group == 14 {
                    on = 1;
                }
                let bit = 1u32 << (group as u32 & 31);
                if on == 0 {
                    self.hidden_map_groups |= bit;
                } else {
                    self.hidden_map_groups &= !bit;
                }
            }
            FieldCall::Sound(call) => sound::battle_sound(self, call),
            FieldCall::MapEffectGroup(group, v) => map_fx::set_group_flag_10(self, group, v == 0),
            FieldCall::MapEffectsOn(on) => self.map_effects_on = map_fx::EffectsOn(on),
            FieldCall::AccumulationCurrent => self.globals.screen.accumulation_set_current(),
            FieldCall::Accumulation(alpha, frames) => self.globals.screen.accumulation(alpha, frames),
            FieldCall::MotionBlur(v) => self.globals.screen.blur(v),
            FieldCall::MapAlpha(v) => self.chr_globals.map_alpha = v,
            FieldCall::FogNear(v) => fog::set_near(self, v),
            FieldCall::FogFar(v) => fog::set_far(self, v),
            FieldCall::FogLimit(v) => fog::set_limit(self, v),
            FieldCall::FogColour([r, g, b]) => fog::set_colour(self, [r, g, b, 0]),
            FieldCall::Fog(v) => fog::set_all(self, v),
            FieldCall::FogChannel(k, v) => fog::set_channel(self, k, v),
            FieldCall::FirstLayer => self.pre_bg.layer0(true),
            FieldCall::ShadowPair(pair) => self.shadow_pair = pair,
            FieldCall::MapObject { object, rotation, place } => {
                self.keyframes.place(self.map_objects.as_deref(), 5, object, rotation, place);
            }
            FieldCall::MapObjectStop(object) => self.keyframes.stop(object, None),
            FieldCall::RopeEnd(end, place) => map_fx::rope_end(self, end, place),
            FieldCall::SeaPlace(place) => map_fx::set_sea(self, map_fx::SEA_PLACE, &place),
            FieldCall::SeaTurn(turn) => map_fx::set_sea(self, map_fx::SEA_TURN, &turn),
            FieldCall::SeaFlow(flow) => map_fx::set_sea_flow(self, flow),
            FieldCall::SeaMatrix(matrix) => self.sea_matrix = matrix,
            FieldCall::PageSwitch(page) => {
                self.page_switch.0 = 2;
                self.page_switch.2 = page as i8;
            }
            FieldCall::RegMotionRead => {
                if !self.motion_groups.has((2, 0, 0)) {
                    self.read_motion_file((2, 0, 0));
                    self.regmot_data = true;
                }
                let groups = self.motion_groups.clone();
                if let Some(b) = self.battle_state.as_mut() {
                    b.bodies.groups = groups;
                    b.globals.reg_motion_in = true;
                }
            }
            FieldCall::EncounterReset(label) => {
                if let Some(t) = self.encounters.as_mut()
                    && let Some(b) = t.label(label)
                {
                    std::sync::Arc::make_mut(t).reset_weights(b.area);
                }
            }
            FieldCall::EncounterWeight(label, w) => {
                if let Some(t) = self.encounters.as_mut()
                    && let Some(b) = t.label(label)
                {
                    std::sync::Arc::make_mut(t).areas[b.area].groups[b.group].formations[b.formation].1 = w;
                }
            }
            FieldCall::RegMotionFree => {
                if self.regmot_data && self.motion_groups.has((2, 0, 0)) {
                    self.regmot_data = false;
                    self.motion_groups.remove((2, 0, 0));
                }
                let groups = self.motion_groups.clone();
                if let Some(b) = self.battle_state.as_mut() {
                    b.bodies.groups = groups;
                }
            }
            FieldCall::MusicFade(_) | FieldCall::MusicRead(_) | FieldCall::MusicStart(_) => {
                sound::battle_end_music(self, call);
            }
            FieldCall::Light { light, rgb: [r, g, b], yaw, pitch } => {
                if let Some(i) = usize::try_from(light).ok().filter(|&i| i < 4) {
                    self.lights.0[i] = FieldLight::from_script(r, g, b, yaw, pitch);
                    self.light_colour_set(i);
                }
            }
            FieldCall::IdEffect(i, v) => self.engine.set_id_effect(i, v as u8),
            FieldCall::FadeOut(frames) => self.globals.screen.fade(frames, false, false),
            // (The event's script has the sounds: the machine's side runs it.)
            FieldCall::BackgroundFade(_) => {}
        }
    }

    /// The world matrix of element `e` of worker `w`'s body (an element the motion relation lists, or any
    /// without one, takes its translation × 1000; past the last element the body's own). None without a body.
    pub(crate) fn body_element_matrix(&self, w: usize, e: i32) -> Option<crate::chr::elements::Mat> {
        if !self.actors.get(w).is_some_and(|a| a.model.is_some()) {
            return None;
        }
        let f = self.chr_frames.get(w)?.as_ref()?;
        let listed = self.element_listed(w, e);
        Some(
            crate::chr::elements::element_matrix(&f.world, &f.elems, e.max(0) as usize, listed)
                .unwrap_or(f.world),
        )
    }

    /// Whether worker `w`'s body lists element `e` (Ch_ElemGetMatrix 8342c0: in its motion's element map, or, with
    /// none, under the element count).
    pub(crate) fn element_listed(&self, w: usize, e: i32) -> bool {
        let Some(n) = self.chr_frames.get(w).and_then(Option::as_ref).map(|f| f.elems.len()) else {
            return false;
        };
        match self.actors.get(w).and_then(|a| a.player.as_ref()).and_then(|p| p.relation()) {
            Some(r) => r.map.iter().take(n).any(|&m| i32::from(m) == e),
            None => usize::try_from(e).is_ok_and(|e| e < n),
        }
    }

    /// Start a talk when a talk button is pressed while the player has control and no message window is open.
    fn begin_talk(&mut self) {
        let pressed = self.input.confirm || self.input.alt;
        // Windows flagged 0x2000 (labels left on screen) do not hold talking up.
        self.talk = (pressed && self.user_control && msg_to::waiting(self) == 0)
            .then(|| Talk::new(if self.input.confirm { trigger::TALK } else { trigger::TALK_ALT }));
    }

    fn actor(&mut self, w: usize) -> &mut Actor {
        if self.actors.len() <= w {
            self.actors.resize(w + 1, Actor::default());
        }
        &mut self.actors[w]
    }

    /// Advance movements and turns by one tick, then player control.
    fn update(&mut self) {
        // Ch_CalcMiddle_Batch's shade step, for the bodies in use, shown and not hung on another, with the
        // walk-mesh shade switch on and flag bit 0x40000: the shade from the body's own walk-mesh triangle, eased
        // over three frames (re-aimed every frame).
        let switch = self.walk_mesh_shade;
        let mut shaded: Vec<(usize, f32)> = Vec::new();
        for (w, a) in self.actors.iter_mut().enumerate() {
            a.shade.tick();
            if switch
                && let Some(ch) = self.chrs.get(w).and_then(Option::as_ref)
                && ch.u8(2) != 0
                && (ch.u8(0x180) == 0 || ch.u8(0x181) != 0)
                && ch.u32(crate::chr::PARENT) == 0
                && ch.u32(crate::chr::FLAGS) & 0x40000 != 0
            {
                let s = walk_mesh::id_shade(ch);
                a.shade = Eased::new(a.shade.value + (s - a.shade.value) / 3.0);
                shaded.push((w, s));
            }
        }
        // 82b720's hand-down (82b7a0): the bodies hung on a shaded one take the same shade the same way.
        for (w, s) in shaded {
            for i in hung_bodies(&self.chrs, w) {
                let a = self.actor(i);
                a.shade = Eased::new(a.shade.value + (s - a.shade.value) / 3.0);
            }
        }
        self.globals.screen.frame();
        self.voice.tick();
        if let Some(m) = self.movie.as_mut().filter(|m| m.playing) {
            m.elapsed += 1;
            if let Some(f) = m.frames.filter(|&f| m.elapsed > f) {
                m.elapsed = f;
                m.playing = m.holds_last;
            }
        }
        self.camera.update();
        self.cam_frame();
        let actors = &self.actors;
        let follow = self.camera.follow.update(|w| actors.get(w).map(|a| a.pos));
        self.camera.process(follow);
        self.cam_publish();
        // The map's frame push: group 3 is always off, scene 0x8a keeps group 8 on.
        if self.scene == Some(0x8A) {
            self.hidden_map_groups &= !0x100;
        }
        self.hidden_map_groups |= 1 << 3;
        // Ch_Anim (832e10): each body in use and shown picks its own motion, turns towards its heading and gets its
        // velocity along it from its speed.
        self.engine_motions();
        for i in 0..self.chrs.len() {
            let Some(ch) = self.chrs[i].as_mut().filter(|ch| crate::chr::steps(ch)) else { continue };
            crate::chr::start_step(ch, FRAME_TIME);
        }
        let event = self.scene.unwrap_or(0);
        let mut remap = [0u32; 64];
        for (k, v) in self.engine.id_vars.iter().take(64).enumerate() {
            remap[k] = *v as u32;
        }
        let players: Vec<bool> = (0..self.chrs.len()).map(|i| Some(i) == self.controlled).collect();
        // The body step and the collision push over the worker bodies.
        let walk_mesh = self.walk_mesh.take();
        self.bump_signals = body_pass(&mut self.chrs, walk_mesh.as_ref(), event, &players, &remap);
        self.walk_mesh = walk_mesh;
        // Ch_Anim's height step: the second water height raised to the water level first.
        let level = self.water_level;
        if self.chr_globals.second_water_height < level {
            self.chr_globals.second_water_height = level;
        }
        let top = self.chr_globals.second_water_height;
        for i in 0..self.actors.len() {
            let Some(ch) = self.chrs.get_mut(i).and_then(Option::as_mut) else { continue };
            if self.actors[i].model.is_none() {
                continue;
            }
            if crate::chr::steps(ch) {
                crate::chr::height_step(ch, level, top);
                // The moving draw values (transparency, shade, …), as for every body (833281).
                crate::battle::bodies::step_values(ch);
                // Ch_CalcMiddle_Batch (833530): flag 0x200 marks the body the player controls (Sg_GetPlayer); next
                // frame's collision pass bumps what it walks into.
                ch.set_flag(9, Some(i) == self.controlled);
            }
            (self.actors[i].pos, self.actors[i].yaw) = (ch.pos(), ch.f32(crate::chr::FACING));
        }
        // The motion players, then the face players, then the motions' events.
        self.play_motions();
        self.chr_elements();
        self.motion_events();
        // AERUGO_MOTION_TRACE: each character's motion player state, in the oracle's log form, every tick.
        if std::env::var_os("AERUGO_MOTION_TRACE").is_some() {
            let mut out = Vec::new();
            for (a, ch) in self.actors.iter().zip(&self.chrs) {
                if let (Some(m), Some(p), Some(ch)) = (a.model, &a.player, ch) {
                    out.push(format!("c{m:x} {}", p.trace(ch)));
                }
            }
            if !out.is_empty() {
                eprintln!("MT {}", out.join(" | "));
            }
        }
    }

    /// A frame of every body's motion. A hidden body's motion stands still (Ch_Anim 832e10): one it was given while
    /// hidden begins, with all its channels, when the body is shown.
    fn play_motions(&mut self) {
        let alt = self.alt_clock.then_some(0x100);
        for i in 0..self.actors.len() {
            let Some(p) = &mut self.actors[i].player else { continue };
            if let Some(ch) = self.chrs.get_mut(i).and_then(Option::as_mut).filter(|c| crate::chr::steps(c)) {
                p.frame(ch, alt);
            }
        }
    }

    /// A model's cloth from its files (the PS2 model's data, the `.cdf` beside the remaster's model, that
    /// model's cloth segments).
    fn read_cloth(&self, vfs: &Vfs, game: Game, m: u16, chr: &[u8]) -> Option<crate::chr::cloth::ClothData> {
        crate::chr::cloth::ClothModel::from_chr(chr)?;
        let path = model_path(game, m)?;
        // <dir>/mdl/d3d11/<name>.dae.phyre → <dir>/<name>.cdf
        let (dir, name) = path.rsplit_once("/mdl/d3d11/")?;
        let cdf = vfs.read(&format!("{dir}/{}.cdf", name.strip_suffix(".dae.phyre")?)).ok();
        let cluster = vfs.read(&path).ok().and_then(|d| aerugo_formats::phyre::Cluster::parse(d).ok());
        let rig = self.model_rigs.get(&m).cloned().flatten()?;
        let opt = self.model_optpos.get(&m).cloned().flatten();
        let size = opt.as_ref().map_or(1.0, |o| o.size);
        let joints: Vec<crate::chr::elements::Joint> = rig
            .bones
            .iter()
            .map(|b| crate::chr::elements::Joint::at_rest(b.rotation, b.translation, b.scale))
            .collect();
        let parents: Vec<Option<usize>> = rig.bones.iter().map(|b| b.parent).collect();
        let rest = crate::chr::elements::element_matrices(&parents, &joints);
        crate::chr::cloth::ClothData::load(m, chr, cdf.as_deref(), cluster.as_ref(), &rest, size)
    }

    /// What the bodies take from the effects' point lights (the draw's set-up).
    fn point_light_bodies(&mut self) {
        let lights = &self.point_lights;
        let middle = |c: &crate::chr::Chr| [c.f32(0x6c4), c.f32(0x6c8), c.f32(0x6cc)];
        self.point_lit = self
            .chrs
            .iter()
            .map(|c| c.as_ref().map_or_else(Default::default, |c| lights.on_body(middle(c))))
            .collect();
        for body in self.battle_state.iter_mut().flat_map(|b| b.bodies.slots.iter_mut().flatten()) {
            body.point_light = lights.on_body(middle(&body.chr));
        }
    }

    /// The map effects' lights of this frame and every body's light flags (pppFpPointLightProc).
    pub(crate) fn point_lights_end(&mut self) {
        let Some(slots) = self.point_lights.end() else { return };
        for c in self.chrs.iter_mut().flatten() {
            c.set_u8(0x188, slots);
        }
        for body in self.battle_state.iter_mut().flat_map(|b| b.bodies.slots.iter_mut().flatten()) {
            body.chr.set_u8(0x188, slots);
        }
    }

    /// Worker `w`'s body is another one, or none: the cloth it had went with the old body's packet (Ch_Dispose), and a
    /// new body starts its own (Ch_ModelCreatePacket), also when it is of the same model.
    pub(crate) fn cloth_gone(&mut self, w: usize) {
        if let Some(cloth) = self.cloth.get_mut(w) {
            *cloth = None;
        }
        if let Some(draw) = self.cloth_draws.get_mut(w) {
            *draw = None;
        }
    }

    /// The cloth of every body with a frame (after the batch: the draw's set-up and the cloth job).
    fn cloth_step(&mut self, save: &[u8]) {
        let n = self.actors.len();
        self.cloth.resize_with(n, || None);
        self.cloth_draws.resize(n, None);
        let env = crate::chr::cloth::Env {
            scene: u32::from(self.scene.unwrap_or(0)),
            story: save.get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
            battle: false,
            magic: -1,
            wind: self.engine.cloth_wind.unwrap_or([f32::from_bits(0x3c23_d70a), 0.0, 0.0]),
        };
        for w in 0..n {
            let data = self.actors[w].model.and_then(|m| self.model_cloth.get(&m).cloned().flatten());
            let (Some(data), Some(frame), Some(chr)) =
                (data, self.chr_frames[w].as_ref(), self.chrs.get_mut(w).and_then(Option::as_mut))
            else {
                self.cloth[w] = None;
                self.cloth_draws[w] = None;
                continue;
            };
            if self.cloth[w].as_ref().is_none_or(|(m, _)| *m != data.id) {
                let state = crate::chr::cloth::ClothState::new(chr, &data.model, Some(&data.triangles));
                self.cloth[w] = Some((data.id, state));
            }
            let Some((_, state)) = self.cloth[w].as_mut() else { continue };
            if self.cloth_reset.get_mut(w).is_some_and(std::mem::take) {
                state.reset(chr, &data.model);
            }
            let draw = data.frame(state, chr, &frame.world, &frame.elems, &env);
            self.cloth_draws[w] = Some(std::sync::Arc::new(draw));
        }
        // The held bodies' (weapons).
        for held in self.attachments.iter_mut().flatten().flatten().filter(|h| !h.hidden) {
            let data = self.model_cloth.get(&held.model).cloned().flatten();
            let (Some(data), Some(frame)) = (data, held.frame.as_ref()) else { continue };
            let chr = &mut held.chr;
            let state = held.cloth.get_or_insert_with(|| {
                crate::chr::cloth::ClothState::new(chr, &data.model, Some(&data.triangles))
            });
            let draw = data.frame(state, &mut held.chr, &frame.world, &frame.elems, &env);
            held.cloth_draw = Some(std::sync::Arc::new(draw));
        }
    }

    /// The batch's part of the bodies that others hold: bodies like all others, hung on their holder's element.
    fn held_batch(&mut self) {
        for w in 0..self.attachments.len() {
            for k in 0..2 {
                let Some(mut held) = self.attachments[w][k].take() else { continue };
                if held.hidden {
                    // (Shown again, its cloth falls anew: chr_set_hide_bits, 82ba30.)
                    held.chr.set_u32(0x820, held.chr.u32(0x820) | 4);
                    self.attachments[w][k] = Some(held);
                    continue;
                }
                let (frames, actors) = (&self.chr_frames, &self.actors);
                let world = BatchWorld {
                    rigs: &self.model_rigs,
                    optpos: &self.model_optpos,
                    scales: &self.model_motion_scales,
                    focus: self.camera.focus,
                    looked_at_point: crate::ffx2::body::HEAD_POINT,
                    ease: self.ease_world(),
                    frame_of: &|t: usize| {
                        let f = frames.get(t).cloned().flatten()?;
                        Some((f, actors.get(t).and_then(|a| a.model)))
                    },
                    chr_at: &|t: usize| self.chrs.get(t).is_some_and(Option::is_some),
                };
                let body = BatchBody {
                    model: held.model,
                    chr: Some(&mut held.chr),
                    joints: &mut held.joints,
                    player: None,
                    draw_offset: [0.0; 3],
                    last: held.frame.take(),
                    org: None,
                    driven: None,
                };
                held.frame = batch_body(body, &world, &mut self.crt_rand).1;
                self.attachments[w][k] = Some(held);
            }
        }
    }

    /// The batch step for every body: first the bodies standing on their own, then the hung ones (so these
    /// take this frame's matrices of what they hang on); a body held (+0x180 set and +0x181 clear) is skipped.
    /// Per body: the motion's values into the elements (only the channels it moved this frame; the element values
    /// persist), the blink, the neck, and with +0x194 & 0x3000000 the element matrices, the tilt step, the world
    /// matrix and the option points; then its face player. (Mode 1 of the neck looks at the camera's focus side,
    /// taken as the sim camera's focus.)
    fn chr_elements(&mut self) {
        let n = self.actors.len();
        self.chr_frames.resize(n, None);
        self.chr_joints.resize(n, None);
        for pass in 0..2 {
            for w in 0..n {
                let hung = self.chrs.get(w).and_then(Option::as_ref).map(|c| c.u32(crate::chr::PARENT) != 0);
                match hung {
                    Some(h) if h == (pass == 1) => {}
                    Some(_) => continue,
                    None => {
                        if pass == 0 {
                            self.chr_frames[w] = None;
                            self.chr_joints[w] = None;
                            self.face_tick(w);
                        }
                        continue;
                    }
                }
                let held = self.chrs[w].as_ref().is_some_and(|c| c.u8(0x180) != 0 && c.u8(0x181) == 0);
                if !held {
                    self.chr_batch(w);
                }
                self.face_tick(w);
            }
        }
        self.held_batch();
    }

    /// What the choice of eased elements reads: the shown camera record's eye side (its pitch where it moves by
    /// angles, else the start of its move).
    fn ease_world(&self) -> crate::chr::elements::EaseWorld {
        use crate::event_camera::{SIDE, SIDES};
        let side = self.cam.screen_record - crate::event_camera::RECORDS + SIDES + SIDE;
        let pitch = if self.cam.u8(side + 1) != 0 { 0x64 } else { 0x84 };
        crate::chr::elements::EaseWorld {
            event: self.scene.map_or(0, u32::from),
            story: self.story,
            battle: self.battle_state.is_some(),
            control: self.workers.sys.state & crate::workers::state::CONTROL_ON != 0,
            eye: std::array::from_fn(|k| self.cam.f32(side + 0x10 + 4 * k as u32)),
            pitch: self.cam.f32(side + pitch),
        }
    }

    /// One body's part of the batch (see chr_elements).
    fn chr_batch(&mut self, w: usize) {
        let Some(model) = self.actors[w].model else {
            self.chr_frames[w] = None;
            return;
        };
        let mut ch = self.chrs[w].take();
        let mut joints = self.chr_joints[w].take();
        let frames = &self.chr_frames;
        let actors = &self.actors;
        let world = BatchWorld {
            rigs: &self.model_rigs,
            optpos: &self.model_optpos,
            scales: &self.model_motion_scales,
            focus: self.camera.focus,
            looked_at_point: if self.rules().second_bodies
                && self.event_number == Some(0xa5)
                && model == 0x2020
            {
                0
            } else {
                crate::ffx2::body::HEAD_POINT
            },
            ease: self.ease_world(),
            frame_of: &|t: usize| {
                let f = frames.get(t).cloned().flatten()?;
                Some((f, actors.get(t).and_then(|a| a.model)))
            },
            chr_at: &|t: usize| if t == w { true } else { self.chrs.get(t).is_some_and(Option::is_some) },
        };
        let body = BatchBody {
            model,
            chr: ch.as_mut(),
            joints: &mut joints,
            player: self.actors[w].player.as_ref(),
            draw_offset: self.actors[w].draw_offset,
            last: self.chr_frames[w].clone(),
            org: self.actors[w].org,
            driven: None,
        };
        let (face_frame, frame) = batch_body(body, &world, &mut self.crt_rand);
        self.chrs[w] = ch;
        self.chr_joints[w] = joints;
        if let (Some(f), Some((_, face))) = (face_frame, self.actors[w].face.as_mut()) {
            face.blink_frame(f);
        }
        if let Some(f) = frame {
            self.chr_frames[w] = Some(f);
        }
    }

    /// The events the motions reached this frame: face patterns (kind 3: the id's high byte is the request kind,
    /// 4 sets the pattern to the low byte).
    fn motion_events(&mut self) {
        let mut events = Vec::new();
        for w in 0..self.actors.len() {
            events.clear();
            let Some(p) = &self.actors[w].player else { continue };
            let Some(ch) = self.chrs.get_mut(w).and_then(Option::as_mut).filter(|c| crate::chr::steps(c))
            else {
                continue;
            };
            p.events(ch, &mut events);
            for e in &events {
                if e.kind == 3 && e.id >> 8 == 4 {
                    self.set_face_pattern(w, i32::from(e.id & 0xFF));
                }
                if e.kind == 1
                    && let Some(chr) = self.chrs.get_mut(w).and_then(Option::as_mut)
                {
                    // (A record's own sound is a battle's.)
                    self.footsteps.motion_sound(&mut self.sound, chr, e.id);
                }
            }
        }
    }

    /// Set a character's face pattern (the value's low byte) and the pattern's flags (next byte).
    fn set_face_pattern(&mut self, w: usize, value: i32) {
        let sprites = self
            .actors
            .get(w)
            .and_then(|a| a.model)
            .and_then(|m| self.model_faces.get(&m))
            .and_then(|f| f.1.clone());
        let actor = self.actor(w);
        if let Some((_, f)) = &mut actor.face {
            let mut reports = Vec::new();
            f.set_pattern((value & 0xFF) as u8, ((value >> 8) & 0xFF) as u8, &mut reports);
            if let Some(s) = sprites {
                face::apply_reports(&mut actor.face_layers, &s, &reports);
            }
        }
    }

    /// A new body record for model `m` (Ch_Allocate's setter chain): its collision radius base (+0x4e4) is the
    /// model block's +0x1c, the character data's info block +4 (the collision radius set to its default).
    pub(crate) fn allocate_body(&mut self, m: u16) -> crate::chr::Chr {
        self.model_data(m);
        let block = self.model_blocks.get(&m).copied().flatten();
        if block.is_none() {
            log::error!("GAP: model {m:#x} has no character data block (its block values are unset)");
        }
        let mut ch = crate::chr::Chr::allocate(m, block.unwrap_or_default());
        match self.model_radii.get(&m).copied().flatten() {
            Some(r) => ch.set_f32(0x4e4, r),
            None => log::error!("GAP: model {m:#x} has no character data block (its radius base is unset)"),
        }
        if self.rules().second_bodies {
            ch.make_second();
        }
        ch
    }

    /// The world matrix of the body worker `w` has in its attachment slot `k` (a weapon): it hangs on the worker's
    /// body at its element.
    pub fn attachment_world(&self, w: usize, k: usize) -> Option<crate::chr::elements::Mat> {
        use crate::chr::elements as el;
        let a = self.attachments.get(w)?.get(k)?.as_ref()?;
        let frame = self.chr_frames.get(w)?.as_ref()?;
        let parent = self.actors.get(w)?.model?;
        let size = self.model_optpos.get(&parent).cloned().flatten().map_or(1.0, |o| o.size);
        let element = usize::try_from(a.chr.i32(0x1a0)).ok().and_then(|e| frame.elems.get(e)).copied();
        let offset = [a.chr.f32(0x1a4), a.chr.f32(0x1a8), a.chr.f32(0x1ac), a.chr.f32(0x1b0)];
        let element = element.unwrap_or(el::IDENTITY);
        Some(el::hung_world(&frame.world, &element, size, a.chr.f32(0x1b4), offset))
    }

    /// A model's character data (`.chr`), read once: collision radius, motion lists and translation scale, face
    /// data and sprites, PS2 joint count.
    fn model_data(&mut self, m: u16) {
        if self.model_radii.contains_key(&m) {
            return;
        }
        let (Some(vfs), Some(game)) = (self.vfs.clone(), self.game) else { return };
        let chr = chr_path(game, m).and_then(|p| vfs.read(&p).ok());
        self.model_radii.insert(m, chr.as_deref().and_then(chr_radius));
        self.model_blocks.insert(m, chr.as_deref().and_then(chr_block));
        self.model_motion_lists.insert(m, chr.as_deref().and_then(chr_motion_lists));
        self.model_motion_lists_all.insert(m, chr.as_deref().and_then(chr_motion_lists_all));
        self.model_optpos.insert(m, chr.as_deref().and_then(chr_optpos).map(std::sync::Arc::new));
        self.model_motion_scales.insert(m, chr.as_deref().and_then(chr_motion_scale));
        self.model_rigs.insert(m, chr.as_deref().and_then(chr_rig).map(std::sync::Arc::new));
        self.model_joints.insert(m, chr.as_deref().and_then(chr_joints).unwrap_or(0));
        self.model_parts.insert(m, chr.as_deref().and_then(chr_parts).unwrap_or(0));
        self.model_part_bones.insert(m, chr.as_deref().and_then(chr_part_bones).unwrap_or_default());
        self.model_effects.insert(m, chr.as_deref().and_then(chr_effect).map(std::sync::Arc::new));
        // A model's cloth is the same in every scene: read (and its remaster segments mapped) once a run.
        type ClothCache =
            std::collections::HashMap<(Game, u16), Option<std::sync::Arc<crate::chr::cloth::ClothData>>>;
        static CLOTH: std::sync::Mutex<Option<ClothCache>> = std::sync::Mutex::new(None);
        let cached = CLOTH
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_or_insert_with(Default::default)
            .get(&(game, m))
            .cloned();
        let cloth = cached.unwrap_or_else(|| {
            let cloth =
                chr.as_deref().and_then(|d| self.read_cloth(&vfs, game, m, d)).map(std::sync::Arc::new);
            CLOTH
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get_or_insert_with(Default::default)
                .insert((game, m), cloth.clone());
            cloth
        });
        self.model_cloth.insert(m, cloth);
        self.model_solids.insert(
            m,
            chr.as_deref().and_then(crate::chr::solid::SolidModel::from_chr).map(std::sync::Arc::new),
        );
        self.model_relations.insert(
            m,
            chr.as_deref()
                .map(motion_engine::chr_relations)
                .unwrap_or_default()
                .into_iter()
                .map(std::sync::Arc::new)
                .collect(),
        );
        let face = chr.as_deref().and_then(face::FaceData::from_chr).map(std::sync::Arc::new);
        let sprites =
            model_path(game, m).and_then(|p| face::CharFace::load(&vfs, &p)).map(std::sync::Arc::new);
        self.model_faces.insert(m, (face, sprites));
    }

    /// Read a motion file into the engine's groups (unless it is in): a character's resident file (kind 0), the
    /// event's (kind 1), the shared party file (kind 2). A file not read before waits for the read, and the shared
    /// party file read at a game's start lands during that wait — before a resident file, after an event's.
    pub fn read_motion_file(&mut self, key: motion_engine::FileKey) {
        if self.motion_groups.has(key) {
            return;
        }
        let (Some(vfs), Some(game)) = (self.vfs.clone(), self.game) else { return };
        let root = match game {
            Game::Ffx => "ffx_ps2/ffx/master/jppc",
            Game::Ffx2 => "ffx_ps2/ffx2/master/jppc",
        };
        let path = match key.0 {
            0 => ps2_chr_dir(game, key.2).map(|d| format!("{d}/mot/resident{}.mgrp", key.1)),
            1 => self.event_path.rsplit_once('/').map(|(dir, file)| {
                let name = file.trim_end_matches(".ebp");
                format!("{dir}/{name}{:02}.mgrp", key.1)
            }),
            _ => Some(format!("{root}/battle/mot/regmot.mgrp")),
        };
        // A resident file of a character the engine does not list, or an empty one, is not read at all.
        let data = path.and_then(|p| vfs.read(&p).ok());
        if key.0 == 0 && (!chr_listed(&vfs, game, key.2) || data.as_ref().is_none_or(|d| d.len() <= 16)) {
            return;
        }
        let groups =
            data.and_then(|d| aerugo_formats::motion::MotionGroup::parse_all(&d).ok()).unwrap_or_default();
        let waited = !self.motion_groups.cached(key);
        if waited && key.0 == 0 {
            self.party_motions_land();
        }
        self.motion_groups.add(key, groups);
        if waited && key.0 == 1 {
            self.party_motions_land();
        }
    }

    /// The shared party motion file, if a game start asked for it.
    fn party_motions_land(&mut self) {
        if std::mem::take(&mut self.motion_groups.party_pending) {
            self.motion_groups.party_pending = false;
            let key = (2, 0, 0);
            if !self.motion_groups.has(key) {
                self.read_motion_file(key);
            }
        }
    }

    /// Bind a model's motions to a worker: its character data, its resident motion file 0 and a new player.
    fn bind_motions(&mut self, w: usize, model: u16) {
        self.model_data(model);
        self.read_motion_file((0, 0, model));
        let joints = self.model_joints.get(&model).copied().unwrap_or(0);
        self.actor(w).player = Some(motion_engine::Player::new(joints));
    }

    /// Set a worker's motion (scripts and the character engine).
    /// The idle motion (chr, mode, key) for the models with the motion tables (block +0x6c; mode → list 5, 6, 7,
    /// 8): the list's motion for the key, else (mode ≠ 0) the ground list's first; set by chr_set_motion.
    pub(crate) fn mode_motion(&mut self, w: usize, mode: u8, key: usize) {
        let Some(model) = self.actors.get(w).and_then(|a| a.model) else { return };
        let lists = self.model_motion_lists.get(&model).and_then(|l| l.clone());
        let Some(lists) = lists else { return };
        let pick = |m: usize, k: usize| lists.get(m).and_then(|l| l.get(k)).copied().filter(|&id| id != 0);
        let id = pick(usize::from(mode).min(3), key).or_else(|| if mode != 0 { pick(0, 0) } else { None });
        if let Some(id) = id {
            self.set_motion(w, id as i32);
        }
    }

    pub(crate) fn set_motion(&mut self, w: usize, id: i32) -> Option<motion_engine::SetMotion> {
        let model = self.actors.get(w)?.model?;
        let groups = &self.motion_groups;
        let relations = self.model_relations.get(&model).map_or(&[][..], Vec::as_slice);
        let a = self.actors.get_mut(w)?;
        let ch = self.chrs.get_mut(w)?.as_mut()?;
        let r = a.player.as_mut()?.set_motion(ch, groups, model, relations, id);
        a.motion = Some(id);
        Some(r)
    }

    /// The face animation players (after the character engine's motions): a character gets one when its model has face
    /// data; each frame it plays and reports to the face layer stack.
    /// One body's face player (at the end of its batch step).
    fn face_tick(&mut self, w: usize) {
        let mut reports = Vec::new();
        let a = &mut self.actors[w];
        let Some(model) = a.model else { return };
        let Some((data, sprites)) = self.model_faces.get(&model) else { return };
        if a.face.as_ref().map(|f| f.0) != Some(model) {
            a.face = data.clone().map(|d| (model, face::Face::new(d)));
            a.face_layers.clear();
        }
        let Some((_, f)) = &mut a.face else { return };
        // Ch_TextureSetAnimTimer's byte (508d, effect API 0x92c) is the frames the holds drop a tick
        // (chr_texanim_draw_sub_new subtracts it). What it starts at is untraced: no slot set-up writes it and
        // only znkd0801's script sets it, so a body never set keeps the step of 1.
        if let Some(t) = a.chr_textures.anim_timer {
            f.step = i16::from(t as i8);
        }
        f.tick(&mut self.crt_rand, &mut reports);
        if let Some(s) = sprites {
            face::apply_reports(&mut a.face_layers, s, &reports);
        }
    }

    /// The character engine's own motions (chr_motion_update 835bb0 on the ground, Ch_CalcMain 835d30 in water; other
    /// modes have none) of the bodies in use, shown and not held (flag 0x40): each turns towards its heading, then,
    /// with no motion a script set, stands, walks or runs (swims, or dives below one under the water level) by its
    /// speed: the slot's motion, a value under 0x1000 from the model's own list. A motion the engine picked is not one
    /// a script waits for.
    fn engine_motions(&mut self) {
        use crate::chr::{FLAGS, MOTION_WAIT, MOVE_MODE, NEXT_PLAYS, POS, RUN_AT, SPEED};
        for w in 0..self.chrs.len() {
            let Some(ch) =
                self.chrs[w].as_mut().filter(|ch| crate::chr::steps(ch) && ch.u32(FLAGS) & 0x40 == 0)
            else {
                continue;
            };
            // FFX-2's bodies have no motions of their own in water, and jump instead (508f, the walk mesh: missing).
            let second = ch.is_second();
            let mode = if second { 0 } else { ch.u8(MOVE_MODE) };
            if mode != 0 && mode != 2 {
                continue;
            }
            if second {
                crate::ffx2::body::turn_to_heading(ch);
            } else {
                crate::chr::turn_to_heading(ch);
            }
            let speed = ch.f32(SPEED);
            let plays = ch.motion_plays();
            if mode == 0 {
                let moved = ch.u32(FLAGS) & 0x800_0000 != 0;
                ch.set_flag(27, !plays && speed != 0.0);
                if !plays && speed == 0.0 && moved {
                    // Ch_Sound(5): the foot put down as a walk ends.
                    self.footsteps.motion_sound(&mut self.sound, ch, 5);
                }
            }
            if plays {
                continue;
            }
            let (list, slot) = match mode {
                0 if speed == 0.0 => (0, 0),
                0 if speed <= ch.f32(RUN_AT) => (0, 1),
                0 => (0, 2),
                _ if speed == 0.0 => (2, 16),
                _ if self.water_level + 1.0 <= ch.f32(POS + 4) => (2, 19),
                _ => (2, 18),
            };
            let turns = if second && speed == 0.0 { crate::ffx2::body::turning_motion(ch) } else { None };
            let value = turns.map_or_else(|| ch.motion_slot(slot), |t| t.key as i32);
            if mode == 2 && speed != 0.0 && ch.f32(crate::chr::DIVE) < 1.0 {
                ch.set_f32(crate::chr::DIVE, ch.f32(crate::chr::DIVE) + 0.15);
            }
            if value & 0xFFFF < 0x1000 {
                self.mode_motion(w, list, (value & 0xFFFF) as usize);
            } else {
                self.set_motion(w, value);
            }
            if let Some(ch) = self.chrs[w].as_mut() {
                if turns.is_some_and(|t| t.far_about) {
                    ch.set_blend(2);
                    ch.set_next_blend(2);
                }
                ch.set_u8(MOTION_WAIT, 0);
                if mode == 0 {
                    ch.set_flag(26, speed == 0.0 || ch.u32(FLAGS) & 0x400_0000 != 0);
                    ch.set_i16(NEXT_PLAYS, 0);
                }
            }
        }
    }

    /// Sg_ControlPlayer (82d180), before the scripts: the pad's push sets the controlled body's speed and the heading
    /// it travels along, and lets it turn that way by itself. A swimming one sinks while the cancel button is held, if
    /// a script allows diving (4045).
    fn control_player(&mut self) {
        use crate::chr::{AUTO_FACE, DIVE, HEADING, MOVE_MODE, SPEED};
        let Some(w) = self.controlled else { return };
        let held = held_word(self);
        let Some(ch) = self.chrs.get_mut(w).and_then(Option::as_mut) else { return };
        ch.set_flag(AUTO_FACE, true);
        let walk = self.input.walk || held & 0x40 != 0;
        let swims = ch.u8(MOVE_MODE) == 2;
        // The d-pad's bits drive the walk; the stick only with none held.
        let stick = crate::control::walk_stick(held, self.input.stick);
        let push = self.control.tick(stick, walk, swims);
        if swims && walk && self.chr_globals.swim_dive != 0 && ch.f32(DIVE) < 2.0 {
            ch.set_f32(DIVE, 0.2 + ch.f32(DIVE));
        }
        let moving = self.control.vector != [0.0; 2];
        let heading =
            self.sg.frame(self.cam.heading(), true, self.control.pushing(), self.control.vector, self.map_id);
        ch.set_f32(SPEED, if moving { push.map_or(0.0, |p| p.speed) } else { 0.0 });
        if let Some(h) = heading {
            ch.set_f32(HEADING, h);
        }
    }
}

/// Offset of the entrance the party arrived by in the save image.
const ENTRANCE_INDEX: usize = 0xC;

/// A running field event.
pub struct Event {
    pub game: Game,
    pub name: String,
    pub path: String,
    pub vm: Vm,
    pub natives: Natives<FieldState>,
    pub state: FieldState,
    /// The map model of the event (an FFX event's header names its map number; FFX-2 still goes by the event's
    /// name), and its pre-rendered layers.
    pub map_model: Option<String>,
    pub map_layers: Option<String>,
    pub tick: u64,
    /// The event sets a battle up itself at the end of the step that starts it (a host that runs the steps
    /// on a thread of their own); otherwise the host calls [`Event::set_up_battle`] between steps.
    pub sets_up_battles: bool,
    /// Whether the event has taken its first step (its arriving).
    pub arrived: bool,
    /// Another event came before it (its sound driver went on: `follow`).
    follows: bool,
    /// The menu's script while a lesson's menu runs (atel control 6: menu/menumain.bin).
    pub menu_machine: Option<Box<MenuMachine>>,
}

/// Atel control 6 (AtelCommonSetUp(6, …), 8be3a0): the menu's script machine with its own workers and their
/// bodies' slots, which take the field's place while it runs.
pub struct MenuMachine {
    pub vm: Vm,
    workers: crate::workers::Workers,
    actors: Vec<Actor>,
}

impl std::fmt::Debug for MenuMachine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuMachine").field("workers", &self.workers.list.len()).finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Event").field("name", &self.name).field("tick", &self.tick).finish_non_exhaustive()
    }
}

/// The text file of an event in a language (`new_<xx>pc/event/obj_ps3/...`).
pub fn event_text_path(game: Game, ebp_path: &str, lang: Language) -> Option<String> {
    let (_, rest) = ebp_path.split_once("/event/obj/")?;
    let rest = rest.strip_suffix(".ebp")?;
    let root = match game {
        Game::Ffx => "ffx_ps2/ffx/master",
        Game::Ffx2 => "ffx_ps2/ffx2/master",
    };
    Some(format!("{root}/new_{}pc/event/obj_ps3/{rest}.bin", lang.master_code()))
}

/// Decode an event text table: 8-byte entries (u16 offset, u16 flags with the choice count in the high byte,
/// twice), strings after the table.
/// A message from its stored bytes (up to the NUL) and its choice count.
pub fn message_from_bytes(bytes: Vec<u8>, word: u16, charset: &Charset) -> Message {
    let tokens = text::decode(&bytes, charset);
    let text = tokens
        .iter()
        .filter_map(|t| match *t {
            text::Token::Char(c) => Some(c),
            text::Token::LineBreak => Some('\n'),
            _ => None,
        })
        .collect();
    Message { text, raw: text::to_display(&tokens), choices: (word >> 8) as u8, word, bytes }
}

/// An event's messages. FFX-2's table has two more bits of a text's place in the word after it (FFX's texts are short
/// enough without).
pub fn decode_event_text(data: &[u8], charset: &Charset, game: Game) -> Vec<Message> {
    let Some(first) = data.get(0..2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]]))) else {
        return Vec::new();
    };
    (0..first / 8)
        .map(|i| {
            let word = |k: usize| data.get(k..k + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            let far = if game == Game::Ffx2 { usize::from(word(i * 8 + 2) >> 4 & 3) << 16 } else { 0 };
            let off = usize::from(word(i * 8)) | far;
            let bytes = text::string_at(data, off).unwrap_or_default().to_vec();
            message_from_bytes(bytes, word(i * 8 + 2), charset)
        })
        .collect()
}

/// A character id's PS2 folder (`chr/<kind>/<letter><number>`): kinds 0 pc, 1 mon, 2 npc, 3 sum, 4 wep, 5 obj,
/// 6 skl (motion skeletons other characters' motions play through).
pub fn ps2_chr_dir(game: Game, id: u16) -> Option<String> {
    let (dir, prefix) = match id >> 12 {
        0 => ("pc", 'c'),
        1 => ("mon", 'm'),
        2 => ("npc", 'n'),
        3 => ("sum", 's'),
        4 => ("wep", 'w'),
        5 => ("obj", 'f'),
        6 => ("skl", 'k'),
        _ => return None,
    };
    let root = match game {
        Game::Ffx => "ffx_ps2/ffx/master/jppc",
        Game::Ffx2 => "ffx_ps2/ffx2/master/jppc",
    };
    Some(format!("{root}/chr/{dir}/{prefix}{:03}", id & 0xFFF))
}

/// The engine's numbered files (`proj/battle/jp/cddata`): `cdrom.fid` gives each set's first number (i16, −1
/// none), `cdrom.fnd` each number's name (u32 count, u32 offsets, `host0:/ffx/master/jppc/…` paths).
#[derive(Debug, Clone)]
pub struct FileTable {
    sets: Vec<i16>,
    names: Vec<u8>,
}

impl FileTable {
    /// FFX's file table.
    pub fn load(vfs: &Vfs) -> Option<FileTable> {
        FileTable::of(vfs, Game::Ffx)
    }

    /// A game's file table.
    pub fn of(vfs: &Vfs, game: Game) -> Option<FileTable> {
        let dir = Rules::of(game).file_numbers;
        let fid = vfs.read(&format!("{dir}/cdrom.fid")).ok()?;
        let names = vfs.read(&format!("{dir}/cdrom.fnd")).ok()?;
        let sets = fid.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        Some(FileTable { sets, names })
    }

    /// The archive path of file `index` of `set` (`host0:/ffx/…` → `ffx_ps2/ffx/…`).
    pub fn path(&self, set: usize, index: usize) -> Option<String> {
        let base = usize::try_from(*self.sets.get(set)?).ok()?;
        let n = base + index;
        let u32_at =
            |o: usize| self.names.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if n >= u32_at(0)? as usize {
            return None;
        }
        let (a, b) = (u32_at(4 + 4 * n)? as usize, u32_at(8 + 4 * n)? as usize);
        let name = self.names.get(a..b.max(a))?;
        let name = &name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())];
        let name = std::str::from_utf8(name).ok()?.strip_prefix("host0:/")?;
        (!name.is_empty()).then(|| format!("ffx_ps2/{}", name.to_ascii_lowercase()))
    }

    /// The script of event number `n` (what map changes and the save image name): set 0xC holds 18 files per
    /// event, the script first (both games).
    pub fn event_script(&self, n: usize) -> Option<String> {
        self.path(0xC, n * 18).filter(|p| p.ends_with(".ebp"))
    }

    /// The event number of a script (the engine's scene number), by its path.
    pub fn event_number(&self, script: &str) -> Option<u16> {
        (0..0x400usize)
            .find(|&n| self.event_script(n).is_some_and(|p| p.eq_ignore_ascii_case(script)))
            .map(|n| n as u16)
    }
}

/// Whether the engine can read a character's resident motion files: its number is in its type's list
/// (`chr/<kind>/<kind>.tbl`: i16 count, i16 numbers).
pub fn chr_listed(vfs: &Vfs, game: Game, chr: u16) -> bool {
    let Some(dir) = ps2_chr_dir(game, chr) else { return false };
    let Some((kind_dir, _)) = dir.rsplit_once('/') else { return false };
    let kind = kind_dir.rsplit('/').next().unwrap_or("");
    let Ok(d) = vfs.read(&format!("{kind_dir}/{kind}.tbl")) else { return false };
    let n = d.get(0..2).map_or(0, |b| i16::from_le_bytes([b[0], b[1]])).max(0) as usize;
    let number = (chr & 0xFFF) as i16;
    (0..n).any(|i| d.get(2 + 2 * i..4 + 2 * i).is_some_and(|b| i16::from_le_bytes([b[0], b[1]]) == number))
}

/// The PS2 character data of a model id (`.chr`: its header carries the collision radius among other sizes).
pub fn chr_path(game: Game, id: u16) -> Option<String> {
    let dir = ps2_chr_dir(game, id)?;
    let name = dir.rsplit('/').next()?.to_owned();
    Some(format!("{dir}/mdl/{name}.chr"))
}

/// The PS2 character data of an HD character model (`…/ps3data/chr/<kind>/<id>/mdl/d3d11/<id>.dae.phyre`).
pub fn chr_path_of_model(model_path: &str) -> Option<String> {
    let (_, rest) = model_path.split_once("/chr/")?;
    let (dir, _) = rest.split_once("/mdl/")?;
    let name = dir.rsplit('/').next()?;
    let root = if model_path.starts_with("ffx-2_data/") {
        "ffx_ps2/ffx2/master/jppc"
    } else {
        "ffx_ps2/ffx/master/jppc"
    };
    Some(format!("{root}/chr/{dir}/mdl/{name}.chr"))
}

/// A character's motion translation scale: its character record's size × 0.001, where the size is the `.chr` info
/// block's (offset at 0x58) float at +0x20 from data version 10 on, and 1 for older data.
/// A character's option positions (`.chr` list 2 at 0x20: 16-byte entries: u16 key (low 14 bits; bits 14–15 the
/// kind), i16 element, three floats) and the model block's +0x30 / +0x38 (info block +0xc / +0x20; 1.0 for data
/// before version 10).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OptPos {
    pub entries: Vec<(u16, i16, [f32; 3])>,
    /// The model's size and motion unit (block +0x30 / +0x38): a free body's world scale is size / motion unit
    /// / 100, motions move it in motion units of 0.001, and bodies hung on it divide by its size.
    pub size: f32,
    pub motion_unit: f32,
    /// The block's +0x40 (neck side), +0x42 (the eyelid's axis), +0x43 (its sign) and +0x44..+0x4c (its turn at
    /// rest), from the info block (+0x24, bytes +0x26 / +0x27, +0x28..+0x30); none before version 10.
    pub eye: Option<(u8, u8, u8, [f32; 3])>,
}

impl OptPos {
    /// The block's eye and neck values for model `id` (the block's defaults: side 0, axis 2, sign 1; model kind
    /// 0x2000: side 1, sign 0).
    pub fn eye_block(&self, id: u16) -> (u8, u8, u8, [f32; 3]) {
        self.eye.unwrap_or(if id & 0xf000 == 0x2000 { (1, 2, 0, [0.0; 3]) } else { (0, 2, 1, [0.0; 3]) })
    }
}

pub fn chr_optpos(d: &[u8]) -> Option<OptPos> {
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let f = |o: usize| u32_at(o).map(f32::from_bits);
    let (at, n) = (u32_at(0x20)? as usize, u32_at(0x24)? as usize);
    let entries = if at == 0 {
        Vec::new()
    } else {
        (0..n.min(0x400))
            .map_while(|i| {
                let e = at + i * 16;
                let key = d.get(e..e + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))?;
                let elem = d.get(e + 2..e + 4).map(|b| i16::from_le_bytes([b[0], b[1]]))?;
                Some((key, elem, [f(e + 4)?, f(e + 8)?, f(e + 12)?]))
            })
            .collect()
    };
    let (size, motion_unit, eye) = if u32_at(4)? < 10 {
        (1.0, 1.0, None)
    } else {
        let info = u32_at(0x58)? as usize;
        let b = |o: usize| d.get(info + o).copied();
        // Block +0x30 = info +0xc, +0x38 = info +0x20.
        let eye = (b(0x24)?, b(0x26)?, b(0x27)?, [f(info + 0x28)?, f(info + 0x2c)?, f(info + 0x30)?]);
        (f(info + 0xc)?, f(info + 0x20)?, Some(eye))
    };
    Some(OptPos { entries, size, motion_unit, eye })
}

impl OptPos {
    /// The element of the key and its offset (kind 0x4000: the floats × (10000 / size / size)
    /// · motion unit; kind 0: none), with the kind code it returns (0, 1, 2 for 0x8000, else 0).
    pub fn element(&self, key: u32) -> Option<(i32, [f32; 4], u8)> {
        let &(k, elem, v) =
            self.entries.iter().find(|e| u32::from(e.0 as i16 as i32 as u32 as u16 & 0x3fff) == key)?;
        let kind = k & 0xc000;
        let mut off = [0.0, 0.0, 0.0, 1.0];
        let code = match kind {
            0 => 0,
            0x4000 => {
                let s = ((10000.0f64 / f64::from(self.size) / f64::from(self.size))
                    * f64::from(self.motion_unit)) as f32;
                off = [
                    (f64::from(s) * f64::from(v[0])) as f32,
                    (f64::from(v[1]) * f64::from(s)) as f32,
                    (f64::from(s) * f64::from(v[2])) as f32,
                    1.0,
                ];
                1
            }
            0x8000 => 2,
            _ => 0,
        };
        Some((i32::from(elem), off, code))
    }
}

pub fn chr_motion_scale(d: &[u8]) -> Option<f32> {
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let block = if u32_at(4)? < 10 { 1.0 } else { f32::from_bits(u32_at(u32_at(0x58)? as usize + 0x20)?) };
    Some(block * 0.001)
}

/// A character's collision radius from its `.chr` data: header version (u32 at 4) 10 or later has an info block
/// (offset at 0x58) whose second float is the radius; older data takes 1.
/// A model's block values: with a version above 9 from the info block (file +0x58): +0x24 ← info +0x18,
/// +0x28 ← +0x14, +0x2c ← +8, the scale +0x34 ← +0x1c; else 1, 0, 8 and 1.
pub fn chr_block(d: &[u8]) -> Option<crate::chr::Block> {
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u32_at(4)? < 10 {
        return Some(crate::chr::Block::default());
    }
    let info = u32_at(0x58)? as usize;
    let f = |o: usize| u32_at(info + o).map(f32::from_bits);
    Some(crate::chr::Block {
        camera_width: f(0x18)?,
        height: f(0x14)?,
        camera_height: f(8)?,
        scale: f(0x1c)?,
        thickness: f(0x10)?,
    })
}

/// The character data's own ET section (825ee0: the header's +0x60 from version 0xb on; 825760 copies the rest
/// of the file from there as "[name]EffectData").
pub fn chr_effect(d: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u32_at(4)? < 0xb {
        return None;
    }
    let off = u32_at(0x60)? as usize;
    (off != 0).then(|| d.get(off..).map(<[u8]>::to_vec)).flatten()
}

pub fn chr_radius(d: &[u8]) -> Option<f32> {
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u32_at(4)? < 10 {
        return Some(1.0);
    }
    // 825ee0: the block's +0x1c is the info block's +4 as stored (0.0 for m114: its bodies collide with radius 0).
    let info = u32_at(0x58)? as usize;
    u32_at(info + 4).map(f32::from_bits)
}

/// One bone of a character's PS2 model: its parent (None: hangs on the model's root) and the rotation (radians),
/// translation and scale it has until a motion sets it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigBone {
    pub parent: Option<usize>,
    pub rotation: [f32; 3],
    pub translation: [f32; 3],
    pub scale: [f32; 3],
}

/// A character's PS2 model bones and parts, as the engine sets them up from the `.chr` model block (offset at
/// 0x10): the bone each part hangs on, and the parts drawn skinned (the others are rigid and move with their
/// bone).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChrRig {
    pub bones: Vec<RigBone>,
    pub part_bones: Vec<u16>,
    pub skinned: Vec<bool>,
}

/// The character engine's pi (3.141592, short of the nearest f32 to pi) and twice it, as its angle code uses them.
#[allow(clippy::approx_constant)]
const ENGINE_PI: f32 = 3.141592;
const ENGINE_TAU: f32 = 6.283184;
/// The same pi as a double, as the model loader's degree conversion uses it.
#[allow(clippy::approx_constant)]
const ENGINE_PI_F64: f64 = 3.141592;

/// An angle brought within half a turn with the engine's constants.
fn ps2_wrap_angle(mut a: f32) -> f32 {
    while a > ENGINE_PI {
        a -= ENGINE_TAU;
    }
    while a < -ENGINE_PI {
        a += ENGINE_TAU;
    }
    a
}

/// A character's bones and parts from its `.chr` data. The model block holds the part count (+6), skinned part
/// count (+8), bone count (+10), the part list (+0x10, 0x28-byte records, 0x18 for model ids 0x831..0x1313; the
/// part's bone is the first u16), the skinned part list (+0x14, 12-byte records, part number at +2) and the bone
/// table (+0x1c, 20 bytes: u16 parent (its own index: the root), i16 rotation X/Y/Z in hundredths of a degree,
/// i16 translation in thousandths, i16 scale in 1/4096 kept as whole numbers); offsets are from the block.
pub fn chr_rig(d: &[u8]) -> Option<ChrRig> {
    let u16_at = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let i16_at = |o: usize| u16_at(o).map(|v| v as i16);
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let model = u32_at(0x10)?;
    let ident = u16_at(model + 4)?;
    let (parts, skinned_count, bone_count) = (u16_at(model + 6)?, u16_at(model + 8)?, u16_at(model + 10)?);
    let stride = if ident > 0x830 && ident < 0x1314 { 0x18 } else { 0x28 };
    let list = model + u32_at(model + 0x10)?;
    let part_bones =
        (0..usize::from(parts)).map(|k| u16_at(list + k * stride)).collect::<Option<Vec<_>>>()?;
    let skin_list = model + u32_at(model + 0x14)?;
    let mut skinned = vec![false; usize::from(parts)];
    for k in 0..usize::from(skinned_count) {
        if let Some(flag) = skinned.get_mut(usize::from(u16_at(skin_list + k * 12 + 2)?)) {
            *flag = true;
        }
    }
    let table = model + u32_at(model + 0x1c)?;
    let bones = (0..usize::from(bone_count))
        .map(|i| {
            let at = table + i * 20;
            let parent = usize::from(u16_at(at)?);
            let v = |k: usize| i16_at(at + 2 + k * 2);
            let angle = |k: usize| {
                v(k).map(|x| ps2_wrap_angle((f64::from(x) / 100.0 * ENGINE_PI_F64 / 180.0) as f32))
            };
            let scale =
                |k: usize| v(k).map(|x| ((i32::from(x) + ((i32::from(x) >> 31) & 0xFFF)) >> 12) as f32);
            Some(RigBone {
                parent: (parent != i).then_some(parent),
                rotation: [angle(0)?, angle(1)?, angle(2)?],
                translation: [v(3)? as f32 / 1000.0, v(4)? as f32 / 1000.0, v(5)? as f32 / 1000.0],
                scale: [scale(6)?, scale(7)?, scale(8)?],
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ChrRig { bones, part_bones, skinned })
}

/// A character's PS2 model joint count from its `.chr` data (the model block at the offset at 0x10, count at +10).
/// The model's part count (its header +6).
pub fn chr_parts(d: &[u8]) -> Option<usize> {
    let model = d.get(0x10..0x14).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))? as usize;
    d.get(model + 6..model + 8).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
}

/// Each model part's bone: the first u16 of its 0x28-byte record (the model block's part list at +0x10).
pub fn chr_part_bones(d: &[u8]) -> Option<Vec<u16>> {
    let u32_at = |at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let u16_at = |at: usize| d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let model = u32_at(0x10)? as usize;
    let list = model + u32_at(model + 0x10)? as usize;
    (0..usize::from(u16_at(model + 6)?)).map(|k| u16_at(list + k * 0x28)).collect()
}

pub fn chr_joints(d: &[u8]) -> Option<usize> {
    let model = d.get(0x10..0x14).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))? as usize;
    d.get(model + 10..model + 12).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
}

/// A map's fog as its PS2 map package states it (the scene chunk of the map object data): colour, the limit
/// (0–255) and the near and far distances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapFog {
    pub color: [u8; 3],
    pub limit: f32,
    pub near: f32,
    pub far: f32,
}

impl MapFog {
    /// From a `mapout.vpa` package: the section the `MAP1` header names at +0x14 is the map object data (a
    /// 0x40-byte header, then chunks of a 0x40-byte header — type, size — and their data); chunk 4 holds the
    /// scene values, with the fog colour bytes at +0xC and the limit, near and far as floats from +0x10.
    pub fn from_map_package(vpa: &[u8]) -> Option<MapFog> {
        let u32_at = |at: usize| vpa.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let f32_at = |at: usize| u32_at(at).map(f32::from_bits);
        if !vpa.starts_with(b"MAP1") {
            return None;
        }
        let section = u32_at(0x14)? as usize;
        if u32_at(section)? != 0x0021_4365 {
            return None;
        }
        let mut at = section + 0x40;
        for _ in 0..4096 {
            let (kind, size) = (u32_at(at)?, u32_at(at + 4)? as usize);
            if kind == 4 {
                let d = at + 0x40;
                let c = vpa.get(d + 0xC..d + 0xF)?;
                return Some(MapFog {
                    color: [c[0], c[1], c[2]],
                    limit: f32_at(d + 0x10)?,
                    near: f32_at(d + 0x14)?,
                    far: f32_at(d + 0x18)?,
                });
            }
            if size == 0 {
                return None;
            }
            at += 0x40 + size;
        }
        None
    }
}

/// The PS2 map package holding the walk mesh for a drawn map (`…/map/<area>/<map>/…`, or `…/btlmap/…`).
pub fn walk_mesh_path(map_model: &str) -> Option<String> {
    let (folder, rest) =
        ["map", "btlmap"].iter().find_map(|f| Some((f, map_model.split_once(&format!("/{f}/"))?.1)))?;
    let mut parts = rest.split('/');
    let (area, map) = (parts.next()?, parts.next()?);
    let game = if map_model.starts_with(Rules::of(Game::Ffx2).remaster) { Game::Ffx2 } else { Game::Ffx };
    let master = Rules::of(game).master;
    Some(format!("{master}/jppc/{folder}/{area}/{map}/bin/mapout.vpa"))
}

/// The menu's dummy controller: on ([186a430]: the menu reads it in place of the pad), the buttons asked for
/// ([186a424]) and those latched for this frame ([186a420], 8ca490).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuDummy {
    pub on: bool,
    pub keys: u32,
    pub latched: u32,
}

/// eiAbmGetKeyWaitFrame (a54750): how many frames 0232 holds its button.
const KEY_WAIT_FRAMES: i32 = 2;

/// A lesson of the tutorial spheres (save_apply 8db4e0, module 0x16): its number (01fa), its state, the save
/// kept while the lesson's own is in, the lesson's file once read, and the field's windows and texts while the
/// menu's (menumain) are in their place.
#[derive(Debug, Clone, Default)]
pub struct Lesson {
    pub number: usize,
    pub state: u8,
    pub kept: Vec<u8>,
    pub file: Option<Vec<u8>>,
    pub field_messages: Option<Box<([Window; 8], Vec<Message>)>>,
}

/// The lessons (c5a868: the module each opens, the menu script's entry; their saves are file set 0x2a files
/// 4 + n).
const LESSONS: [(u8, u16); 7] = [(7, 5), (0x13, 2), (0x13, 3), (9, 4), (7, 5), (7, 6), (0x15, 7)];

/// A menu request: the mode (0x40200000 save, 0x40100000 load, 0x4002_00nn item shop nn, 0x4004_00nn
/// weapon shop nn, 0x4001_xxxx name entry, ...) and whether the host has opened it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuRequest {
    pub mode: u32,
    pub open: bool,
}

/// Triangle in the pad's word.
const TRIANGLE: u32 = 0x10;

pub mod menu_mode {
    /// The main menu (Triangle).
    pub const MAIN: u32 = 0;
    pub const SAVE: u32 = 0x4020_0000;
    pub const LOAD: u32 = 0x4010_0000;
    pub const ITEM_SHOP: u32 = 0x4002_0000;
    pub const WEAPON_SHOP: u32 = 0x4004_0000;
    /// The name entry of who `n` is (8aa780 kind 0x80000: module 0xe).
    pub const NAME_ENTRY: u32 = 0x4008_0000;
    /// The help screens (8aa780 kind 0x400000: module 0xb, 770430 with the low byte's kind (3 the sphere
    /// monitor) and bit 0x8000 (775ce0: back to the page kept)).
    pub const HELP: u32 = 0x4040_0000;
    /// A tutorial sphere's lesson n (8aa780 kind 0x800000: module 0x16, save_apply).
    pub const LESSON: u32 = 0x4080_0000;
    /// The battle's results screen (menu module 0x11), asked for at a battle's end.
    pub const RESULTS: u32 = 0x4001_0002;
    /// The kind of a mode (its high half).
    pub fn kind(mode: u32) -> u32 {
        mode & 0xFFFF_0000
    }
    /// A treasure's equipment does not fit the bag: the results module's window to make room, alone.
    pub const FULL_BAG: u32 = 0x0001_0001;
    /// The results module (0x11, 8aa780's kind 0x10000): the battle's own screen (…0002), the scripts' after a
    /// scripted battle (…0100, …0900, …1100, …1900) and the full bag's.
    pub fn is_results(mode: u32) -> bool {
        kind(mode) & 0x3fff_ffff == 0x0001_0000
    }
    /// The menus 8aa780 starts as one module alone: the shops and the name entry.
    pub fn is_module_alone(mode: u32) -> bool {
        matches!(kind(mode), ITEM_SHOP | WEAPON_SHOP | NAME_ENTRY)
    }
}

/// A movie the scripts opened: its number and file, whether it plays (and stays at its last picture, still playing,
/// until a script stops it), video frames shown so far (one per tick while playing), and its length in frames once the
/// host has read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movie {
    pub number: u32,
    /// The scene is drawn over it when the film path takes the scene ([c40e2c]: b000 / b00a set it, b00d clears it).
    pub scene_over: bool,
    pub path: Option<String>,
    pub playing: bool,
    pub holds_last: bool,
    pub elapsed: u32,
    pub frames: Option<u32>,
}

/// The films whose path takes the scene and the film camera (76efc0: [c40e28] 0x2e, 0x48, 0x20 or 0x46).
const SCENE_FILMS: [u32; 4] = [0x2e, 0x48, 0x20, 0x46];

/// LoadCameraData (6f6dc0, from the scene's load 65cbf0): the map decides the film camera's table — 0x1f20 film 0x2e,
/// 0x220 0x48, 0xc04 0x20, 0xa6c 0x46; another map lets it go (Sg_SetDispMode 6f6f80). The table is the file's whole
/// records of 0xa8 bytes, up to the buffer the original makes for that film. The map lchb12's films carry their own
/// camera (+0x10d2e).
fn movie_camera_load(g: &mut FieldState, vfs: &Vfs, map_path: &str) {
    let film = match g.map_id {
        0x1f20 => Some((0x2e, 0x38658)),
        0x220 => Some((0x48, 0xfff0)),
        0xc04 => Some((0x20, 0x3ba30)),
        0xa6c => Some((0x46, 0x29388)),
        _ => None,
    };
    g.movie_camera = film.map(|(film, size)| {
        let path = format!("ffx_data/gamedata/ps3data/video/{film}.dat");
        match vfs.read(&path) {
            Ok(d) => {
                let whole = d.len() / 0xa8 * 0xa8;
                let mut table = vec![0u8; size];
                let n = whole.min(size);
                table[..n].copy_from_slice(&d[..n]);
                std::sync::Arc::new(table)
            }
            Err(e) => {
                log::error!(
                    "GAP: the film camera's table {path} does not read ({e}); the original goes on without it"
                );
                std::sync::Arc::new(vec![0u8; size])
            }
        }
    });
    g.movie_own_camera = map_path.contains("lchb12");
    g.in_stadium_pool = map_path.contains("lchb08");
}

/// 76efc0: the film path takes the scene and the film camera (no camera of the film's own, one of the four films).
pub fn movie_takes_scene(g: &FieldState) -> bool {
    !g.movie_own_camera && g.movie.as_ref().is_some_and(|m| SCENE_FILMS.contains(&m.number))
}

/// 76edc0: while a film plays ([112a008]) through the scene path, the camera is the table's record of the film's
/// frame (film 0x2e skips record 0x47b's step and ends at 0x4d8; 0x46 holds at 0x3ca): its flag, view and screen
/// matrices, eye, focus and distance (7c06d0, with the screen distance 7c0e60). Past the table: nothing.
fn movie_camera_frame(g: &mut FieldState) {
    let Some(m) = g.movie.as_ref().filter(|m| m.playing) else { return };
    if !movie_takes_scene(g) {
        return;
    }
    let mut frame = m.elapsed as i32;
    match m.number {
        0x2e => {
            if frame != 0x47b {
                frame += 1;
            }
            frame = frame.min(0x4d8);
        }
        0x46 => frame = frame.min(0x3ca),
        _ => {}
    }
    let Some(table) = g.movie_camera.clone() else {
        // (No table: the flag is 0, the camera's own targets stay.)
        if frame >= 0 {
            g.cam.scene_view = None;
        }
        return;
    };
    let count = (table.len() / 0xa8) as i32;
    if frame < 0 || frame >= count {
        return;
    }
    let r = &table[frame as usize * 0xa8..][..0xa8];
    let f = |at: usize| f32::from_le_bytes([r[at], r[at + 1], r[at + 2], r[at + 3]]);
    let floats = |at: usize, n: usize| (0..n).map(|i| f(at + 4 * i)).collect::<Vec<f32>>();
    let distance = f(0xa4);
    g.cam.set_f32(crate::event_camera::SCREENS + 0x1c, distance);
    // (The flag is the record's first float, cut to an integer; its bit 0.)
    if (f(0) as i32) & 1 == 0 {
        g.cam.scene_view = None;
        return;
    }
    let (view, screen) = (floats(4, 16), floats(0x44, 16));
    let (eye, focus) = (floats(0x84, 4), floats(0x94, 4));
    g.cam.set_f32(crate::event_camera::SCENE_DISTANCE, distance);
    g.cam.scene_view = Some(crate::event_camera::SceneView {
        focus: [focus[0], focus[1], focus[2], focus[3]],
        eye: [eye[0], eye[1], eye[2], eye[3]],
        distance,
        view: view.try_into().expect("16 floats"),
        screen: screen.try_into().expect("16 floats"),
    });
    g.cam_view = g.cam.scene_view.map(|v| v.view);
    g.cam_screen = g.cam.scene_view.map(|v| v.screen);
}

/// The film camera's end (b001's end 76e9f0, b004's wait 76ea60): when the film took the scene, the scene view off
/// (7c06d0(0)), the display mode 0 (821a20, always 0 in the remaster) and the table let go (6f6f80).
fn movie_camera_off(g: &mut FieldState) {
    if movie_takes_scene(g) {
        g.cam.scene_view = None;
        g.movie_camera = None;
    }
}

/// Open a movie (pops flags, then the number): paused unless `playing`; flag 0x2000 keeps its last picture (6437f0).
fn open_movie(g: &mut FieldState, c: &mut NativeCall<'_>, playing: bool) {
    let flags = c.stack.pop_int();
    let number = c.stack.pop_int().max(0) as u32;
    start_movie(g, number, flags, playing);
}

/// A movie by number with its flags.
pub(crate) fn start_movie(g: &mut FieldState, number: u32, flags: i32, playing: bool) {
    let path = g.movies.path(number, g.voice.japanese, g.language_region).cloned();
    let holds_last = flags & 0x2000 != 0;
    // A movie missing from the list counts as already over.
    let frames = if path.is_none() { Some(0) } else { None };
    g.movie = Some(Movie {
        number,
        scene_over: true,
        path,
        playing,
        holds_last,
        elapsed: u32::from(playing),
        frames,
    });
}

/// The game's video lists (video/{us,jp,asia}/ffx_videolist.txt) as movie number → archive path. The us and jp
/// lists name the same movies with English (`_us`) or Japanese (`_jp`) audio; asia is jp's with its own credits
/// (94). Aerugo lets the audio be chosen apart from the text ([`MovieLists::path`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MovieLists {
    pub us: std::collections::HashMap<u32, String>,
    pub jp: std::collections::HashMap<u32, String>,
    pub asia: std::collections::HashMap<u32, String>,
}

impl MovieLists {
    /// Read the three lists.
    pub fn load(vfs: &Vfs) -> MovieLists {
        let list = |region: &str| {
            vfs.read(&format!("ffx_data/gamedata/ps3data/video/{region}/ffx_videolist.txt"))
                .map(|b| {
                    parse_video_list(&String::from_utf8_lossy(&b))
                        .into_iter()
                        .map(|(n, f)| (n, format!("ffx_data/gamedata/ps3data/video/{}", f.to_lowercase())))
                        .collect()
                })
                .unwrap_or_else(|_| {
                    log::error!("GAP: the {region} video list does not read");
                    Default::default()
                })
        };
        MovieLists { us: list("us"), jp: list("jp"), asia: list("asia") }
    }

    /// Movie `number`'s file: from the audio's list (jp for Japanese voices, else us), except a movie whose file
    /// changes with the text's region (the jp and asia lists differ on it: the credits), which comes from the
    /// text's list (jp for Japanese text, asia for Korean and Chinese, else us).
    pub fn path(&self, number: u32, japanese_audio: bool, text_region: u32) -> Option<&String> {
        let text_movie = self.jp.get(&number) != self.asia.get(&number);
        let list = if text_movie {
            match text_region {
                0 => &self.jp,
                3 | 4 => &self.asia,
                _ => &self.us,
            }
        } else if japanese_audio {
            &self.jp
        } else {
            &self.us
        };
        list.get(&number)
    }
}

/// The game's video list (`N:,file,file` lines) as movie number → file name.
pub fn parse_video_list(text: &str) -> std::collections::HashMap<u32, String> {
    text.lines()
        .filter_map(|l| {
            let (n, rest) = l.split_once(':')?;
            let file = rest.trim_start_matches(',').split(',').next()?.trim();
            Some((n.trim().parse().ok()?, file.to_owned()))
        })
        .collect()
}

/// The remaster's scenes a map loads (AtelMapLoad 9093b0): the 2D scene (the layers) only when the map package
/// has its file 0 (the pre-rendered stream, pppFpFree(package, 0)), the 3D scene (the model) only when it has
/// file 1 (the map object data). Some maps carry an empty 2D file the original never loads (znkd06, lchb08,
/// slik02, slik11 and others); a scene the package names but the archive lacks stays a loud gap.
pub fn map_scenes(
    package: &[u8],
    model: Option<String>,
    layers: Option<String>,
) -> (Option<String>, Option<String>) {
    let file = |k: usize| {
        package.starts_with(b"MAP1") && package.get(0x10 + 4 * k..0x14 + 4 * k).is_some_and(|b| b != [0; 4])
    };
    let (two_d, three_d) = (file(0), file(1));
    if three_d && model.is_none() || two_d && layers.is_none() {
        log::error!(
            "GAP: the map package names a scene the archive does not have (3D {three_d}: {model:?}, 2D {two_d}: \
             {layers:?})"
        );
    }
    (model.filter(|_| three_d), layers.filter(|_| two_d))
}

/// An event's map number: the script header's word at +4 is the offset (from the script base, header word +4
/// of the file) of a table whose first i16 is the map the event loads.
pub fn event_map_number(script: &[u8]) -> Option<u16> {
    let u32_at =
        |o: usize| script.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let base = u32_at(4)?;
    let table = u32_at(base + 4)?;
    let m = script.get(base + table..base + table + 2).map(|b| i16::from_le_bytes([b[0], b[1]]))?;
    u16::try_from(m).ok()
}

/// A battle transition under way: its effect, its sound and its bind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transition {
    pub effect: u32,
    pub id: u32,
}

/// The transition (et_ffx.bin's effect) and its sound of a battle's start flag (7829b0), by whether the place is
/// under water; none for −1.
fn transition_of(flag: i8, under_water: bool) -> Option<(u32, u32)> {
    match (flag, under_water) {
        (-1, _) => None,
        (1..=3, false) => Some((1, 0x65)),
        (1..=3, true) => Some((3, 0x3f)),
        (_, false) => Some((0, 0x31)),
        (_, true) => Some((2, 0x31)),
    }
}

/// The HD map of FFX map number `m`.
pub fn map_paths_by_number(vfs: &Vfs, table: &FileTable, m: u16) -> (Option<String>, Option<String>) {
    map_paths_of(vfs, Game::Ffx, table, m)
}

/// The HD map of a game's map number `m`: the engine reads files 2m (textures) and 2m + 1 (the map package) of set
/// 0x13 (in FFX a battle's own map, bit 10 of the number: of set 0x1a), whose folder (`map/<area>/<id>/`, or
/// `btlmap/…`) names the map.
pub fn map_paths_of(vfs: &Vfs, game: Game, table: &FileTable, m: u16) -> (Option<String>, Option<String>) {
    let battle = Rules::of(game).battle_map_bit;
    let (set, folder) = if m & battle != 0 { (0x1a, "btlmap") } else { (0x13, "map") };
    let Some(pkg) = table.path(set, usize::from(m & battle.wrapping_sub(1)) * 2 + 1) else {
        return (None, None);
    };
    let Some((_, rest)) = pkg.split_once(&format!("/{folder}/")) else { return (None, None) };
    let mut parts = rest.split('/');
    let (Some(area), Some(id)) = (parts.next(), parts.next()) else { return (None, None) };
    map_folder_paths(vfs, game, folder, area, id)
}

fn map_folder_paths(
    vfs: &Vfs,
    game: Game,
    folder: &str,
    area: &str,
    id: &str,
) -> (Option<String>, Option<String>) {
    let root = Rules::of(game).remaster;
    let model = format!("{root}/gamedata/ps3data/{folder}/{area}/{id}/mdl/d3d11/{id}.dae.phyre");
    let layers = format!("{root}/gamedata/ps3data/{folder}/{area}/{id}/2d/mdl/d3d11/{id}.dae.phyre");
    let exists = |p: String| vfs.size(&p).is_some().then_some(p);
    (exists(model), exists(layers))
}

/// FFX-2's maps by the event name (its file table is not read yet): area from the first four letters, map from
/// the first six (`bjyt0000` → `bjyt/bjyt00`).
pub fn map_paths(vfs: &Vfs, game: Game, event: &str) -> (Option<String>, Option<String>) {
    if event.len() < 6 || !event.is_ascii() {
        return (None, None);
    }
    map_folder_paths(vfs, game, "map", &event[..4], &event[..6])
}

/// The player control's heading state (the camera heading it goes by, an offset, the stick's angle
/// atan2(right − left, up − down), the angle the heading was last taken at, a fixed heading switch and value).
/// With the control mode at 3 (its value from the start): while the stick is
/// pushed the camera heading is taken again only when the stick turns more than 0.349066 (and always on maps 0x19c,
/// 0x220); let go, it is taken every frame. The body heads (fixed or camera) − (stick − offset).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SgControl {
    pub camera: f32,
    pub offset: f32,
    pub stick: f32,
    pub last: f32,
    pub fixed_on: bool,
    pub fixed: f32,
}

impl SgControl {
    /// The heading fix: into ±3.141592.
    pub fn dir_fix(a: f32) -> f32 {
        crate::chr::wrap(a)
    }

    /// One frame (the player control's heading part): the heading the body takes, if pushed.
    pub fn frame(
        &mut self,
        cam: f32,
        control: bool,
        pushing: bool,
        vector: [f32; 2],
        map_id: u32,
    ) -> Option<f32> {
        // Without control: the offset is cleared and nothing else changes.
        if !control {
            self.offset = 0.0;
            return None;
        }
        let moving = vector[0] != 0.0 || vector[1] != 0.0;
        if pushing {
            self.stick = (f64::from(vector[0])).atan2(f64::from(vector[1])) as f32;
        }
        if !moving {
            self.camera = cam;
            self.last = -1000.0;
            self.offset = 0.0;
            return None;
        }
        let turn = (f64::from((f64::from(self.stick) - f64::from(self.last)) as f32)).abs();
        if f64::from(SgControl::dir_fix(f32::from_bits(0x3eb2_b8c0))) < turn {
            self.camera = cam;
            self.last = self.stick;
            self.offset = 0.0;
        }
        if matches!(map_id, 0x19c | 0x220) {
            self.camera = cam;
        }
        let a = (f64::from(self.stick) - f64::from(self.offset)) as f32;
        let base = if self.fixed_on { self.fixed } else { self.camera };
        Some(-((f64::from(a) - f64::from(base)) as f32))
    }

    /// The camera heading now, the offset fix(degrees · π / 180) + the stick angle.
    pub fn turn_to(&mut self, cam: f32, degrees: f32) {
        self.camera = cam;
        let fix = SgControl::dir_fix(degree_rad(degrees));
        self.offset = (f64::from(fix) + f64::from(self.stick)) as f32;
    }
}

/// (degrees · 3.141592) / 180, as the engine computes it.
fn degree_rad(d: f32) -> f32 {
    ((f64::from(d) * f64::from(crate::chr::BODY_PI)) / 180.0) as f32
}

/// The screen wave (the map's distortion block, which the remaster's wave step reads, and its Distortion
/// switch: +0x7c on, +0x7e fresh, +0x78 its start value).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Distortion {
    /// Bit 0: the wave starts at the surface height's screen line; bit 1 (01e6 with its first argument).
    pub flags: u32,
    /// The height of the surface the wave hangs from (01e6).
    pub surface_height: f32,
    /// The wave's running phases (the step adds the phase speed × 1.5 and × 1; the reset clears them).
    pub phases: [u32; 4],
    /// The phase speed, the step along the screen (× 64) and the amplitude (01e4).
    pub wave: [f32; 3],
    /// 01e6's second value (64 by default): nothing reads it.
    pub unread_value: f32,
    /// The wave's strength (01e4; the remaster's distortion takes it / 128).
    pub strength: i32,
    /// The colour the wave tints towards.
    pub rgb: [u8; 3],
    /// Frames the wave has run (01e2 restarts the count).
    pub frames: u32,
    /// The value 01e2 clears, which the wave step is handed and ignores.
    pub unread_argument: u32,
    pub on: bool,
    pub fresh: bool,
    /// The Distortion's strength (+0x78: 0.25 when switched on, then the wave's strength / 128 each step).
    pub start: f32,
    /// +0x7d: the main loop asked the Distortion to leave the next frame alone (it then starts fresh).
    pub skip: bool,
    /// The Distortion's grid as the wave step last set it.
    pub grid: [wave::GridPoint; wave::SIDE * wave::SIDE],
    /// What the frame's render does with it (Distortion::renderDistortion 6c2dc0): nothing, or the grid over
    /// the scene after a copy of the scene into its own picture — plain when fresh, else blended over the
    /// last one at this weight.
    pub shown: Option<Option<f32>>,
}

impl Default for Distortion {
    fn default() -> Distortion {
        Distortion {
            flags: 0,
            surface_height: 0.0,
            phases: [0; 4],
            wave: [0.0; 3],
            unread_value: 0.0,
            strength: 0,
            rgb: [0; 3],
            frames: 0,
            unread_argument: 0,
            on: false,
            fresh: false,
            start: 0.0,
            skip: false,
            grid: wave::plain_grid(),
            shown: None,
        }
    }
}

impl Distortion {
    /// The frame's render (Distortion::renderDistortion 6c2dc0): while on, a frame the main loop asked to
    /// leave alone is left (and the next starts fresh); else the scene is copied into the Distortion's own
    /// picture — plainly when fresh, else blended over the last at the strength, 0.8 at most — and the grid
    /// drawn from it.
    pub fn render(&mut self) {
        self.shown = None;
        if !self.on {
            return;
        }
        if self.skip {
            self.skip = false;
            self.fresh = true;
            return;
        }
        self.shown =
            Some(if self.fresh { None } else { Some(if 0.8 <= self.start { 0.8 } else { self.start }) });
        self.fresh = false;
    }

    /// The parameters' defaults (the flags stay).
    pub fn reset(&mut self) {
        self.surface_height = 0.0;
        self.phases = [0; 4];
        self.wave = [f32::from_bits(0x3cf5_c28f), f32::from_bits(0x3ca3_d70a), f32::from_bits(0x3ba3_d70a)];
        self.unread_value = f32::from_bits(0x4280_0000);
        self.strength = 0x60;
        self.rgb = [0x80; 3];
    }
}

impl FieldState {
    /// What sets the game that runs apart from the other.
    pub fn rules(&self) -> &'static Rules {
        Rules::of(self.game.unwrap_or(Game::Ffx))
    }

    /// FFX's text tables: the macros, the special codes, the Al Bhed letters.
    fn read_text_tables(&mut self, vfs: &Vfs, lang: Language) {
        let state = self;
        state.texts.macrodic =
            vfs.read_localized("ffx_ps2/ffx/master/jppc/menu/macrodic.dcp", lang).ok().map(Into::into);
        // TOInit's special codes: TODVDFileRead(set, 6), set 0x12 (4 for language types 9 and 0x11), read by the
        // file table's own path — the English game reads jppc's (":" alone; a probe of the running original
        // confirmed it), not the uspc copy.
        let special_set = if matches!(language_type(lang), Some(9 | 0x11)) { 4 } else { 0x12 };
        state.texts.spcodedic = FileTable::load(vfs)
            .and_then(|t| t.path(special_set, 6))
            .and_then(|p| vfs.read(&p).ok())
            .map(Into::into);
        state.texts.albheddic = vfs
            .read(&format!("ffx_ps2/ffx/master/new_{}pc/menu/albheddic.bin", lang.master_code()))
            .ok()
            .map(Into::into);
        if state.texts.albheddic.is_none() {
            log::error!(
                "GAP: new_{}pc/menu/albheddic.bin (the Al Bhed letters) does not read",
                lang.master_code()
            );
        }
        if state.texts.spcodedic.is_none() {
            log::error!(
                "GAP: menu/spcodedic.bin (the {{12:50+}} macros, the subtitles' name separator) does not read"
            );
        }
    }

    /// What an FFX-2 event will be without, said once as it opens: its scene's own rules, and the parts of the engine
    /// that were not compared with FFX's yet.
    fn report_ffx2_gaps(&self, script: &Script) {
        let called = script.natives_called();
        for (id, what) in
            crate::ffx2::natives::scene_rules(self.event_number, self.map_id, |id| called.contains(&id))
        {
            log::error!("GAP: event {:?}, native {id:04x}: {what}", self.event_number);
        }
        log::error!(
            "GAP: the camera's channels, the push of bodies, the scene's set-up and lighting run as \
             FFX's (not compared with FFX-2's yet)"
        );
        if crate::ffx2::window::has_rules(self.event_number) {
            log::error!(
                "GAP: event {:?} has rules of its own for its message windows' places and sizes",
                self.event_number
            );
        }
        if self.map_effects_waiting {
            log::error!(
                "GAP: the map's particle programs (FFX-2's are not compared with FFX's yet) do not run"
            );
        }
    }

    /// The game's file table.
    pub fn file_table(vfs: &Vfs) -> Option<FileTable> {
        FileTable::load(vfs)
    }

    /// A worker's switch (flag 0x200 of +0x34); returns the new state.
    pub fn worker_switch(&mut self, w: usize, on: bool) -> bool {
        let Some(wk) = self.workers.list.get_mut(w) else { return false };
        let f = wk.u16(0x34);
        wk.set_u16(0x34, if on { f | 0x200 } else { f & !0x200 });
        on
    }

    /// Whether control is held off: a message with choices is up, a system window is open, or the battle music
    /// is being set up.
    fn control_blocked(&self) -> bool {
        use crate::workers::{holds, message};
        let s = &self.workers.sys;
        s.message & message::MESSAGE_UP != 0 || s.holds & (holds::SYSTEM_WINDOW | holds::BATTLE_MUSIC) != 0
    }

    /// Whether control was on or taken through the alternate switch (what a recheck turns control back on for).
    fn had_control(state: u8) -> bool {
        use crate::workers::state as bits;
        state & (bits::CONTROL_ON | bits::ALTERNATE_SWITCH) != 0
    }

    /// Control on: unless blocked, every kind-1 worker with a body, a party character and its switch on
    /// (flag 0x200 of +0x34, or with the alternate switch flag 8 of +0x36) is taken over (+0x34 |= 0x20), and
    /// the player's one becomes the controlled body; control is on.
    pub fn control_on(&mut self) {
        let mut controlled = None;
        if !self.control_blocked() {
            let alt = self.workers.sys.state & crate::workers::state::ALTERNATE_SWITCH != 0;
            let player = self.workers.sys.player;
            for w in 0..self.workers.list.len() {
                let wk = &mut self.workers.list[w];
                if wk.kind != 1 {
                    continue;
                }
                let switch = if alt { wk.u16(0x36) >> 3 & 1 } else { wk.u16(0x34) >> 9 & 1 };
                if wk.u8(crate::workers::BIND) == 1 && wk.i32(0x40) != -1 && switch != 0 {
                    wk.set_u16(0x34, wk.u16(0x34) | 0x20);
                    if wk.id() as i16 == player && self.chrs.get(w).is_some_and(Option::is_some) {
                        controlled = Some(w);
                    }
                }
            }
        }
        if let Some(w) = controlled
            && self.rules().control_rests_the_player
        {
            let facing = self.chrs[w].as_ref().map_or(0.0, |ch| ch.f32(crate::chr::FACING));
            self.rest_player(w, facing, true);
        }
        self.controlled = controlled;
        self.workers.sys.state |= crate::workers::state::CONTROL_ON;
        self.user_control = true;
    }

    /// FFX-2's control switches: the player's body stands at `facing`, and so do all seven levels of its worker, whose
    /// moves and turns end. Taking control also stops the motion a script set and the body's own turning.
    fn rest_player(&mut self, w: usize, facing: f32, taken: bool) {
        use crate::workers::{p, rt};
        let wk = &mut self.workers.list[w];
        let level = wk.u8(crate::workers::LEVEL);
        for l in 0..7u8 {
            wk.set_u8(crate::workers::LEVEL, l);
            wk.rot_reset(-1);
            wk.move_reset(-1);
            let r = crate::workers::ROTS + u32::from(l) * crate::workers::ROT;
            wk.set_turn_word(r, 0);
            for f in [rt::T, rt::TOTAL] {
                wk.set_f32(r + f, 0.0);
            }
            for f in [rt::TARGET, rt::TARGET + 4, rt::DELTA, rt::DELTA + 4] {
                wk.set_f32(r + f, facing);
            }
        }
        wk.set_u8(crate::workers::LEVEL, level);
        wk.set_pf(p::DIR_YAW, facing);
        wk.set_pf(if taken { p::PITCH } else { p::YAW }, facing);
        if let Some(ch) = self.chrs.get_mut(w).and_then(Option::as_mut) {
            if taken {
                ch.stop_motion();
                ch.set_u32(crate::chr::FLAGS, ch.u32(crate::chr::FLAGS) & !(1 << crate::chr::AUTO_FACE));
            }
            ch.set_facing(facing);
            ch.set_f32(crate::chr::HEADING, facing);
        }
    }

    /// Control off: every taken-over kind-1 worker with a body is let go (its record's +0x564 and its body's
    /// speed 0); no body controlled; control is off.
    pub fn control_off(&mut self) {
        for w in 0..self.workers.list.len() {
            let wk = &mut self.workers.list[w];
            if wk.kind == 1 && wk.u8(crate::workers::BIND) == 1 && wk.u16(0x34) & 0x20 != 0 {
                wk.set_u16(0x34, wk.u16(0x34) & !0x20);
                wk.set_u32(0x564, 0);
                let facing = wk.pf(crate::workers::p::DIR_YAW);
                if let Some(ch) = self.chrs.get_mut(w).and_then(Option::as_mut) {
                    ch.set_f32(crate::chr::SPEED, 0.0);
                    if self.rules().control_rests_the_player {
                        self.rest_player(w, facing, false);
                    }
                }
            }
        }
        self.controlled = None;
        self.workers.sys.state &= !crate::workers::state::CONTROL_ON;
        self.user_control = false;
    }

    /// Control off, then on again unless it is held off, when it was on (or taken through the alternate
    /// switch) before.
    /// the event's area for index `n` — the header's area word, or with its bit 15 the n-th of its table
    /// (past the table: the first); 0 without a script.
    pub fn area_word(&self, n: u32) -> u16 {
        match &self.area_table {
            None => 0,
            Some((w, _)) if w & 0x8000 == 0 => *w,
            Some((w, t)) => {
                let i = if (n as usize) < usize::from(w & 0x7fff) { n as usize } else { 0 };
                t.get(i).copied().unwrap_or(0)
            }
        }
    }

    pub fn control_refresh(&mut self) {
        let kept = self.workers.sys.state;
        self.control_off();
        if !self.control_blocked() && Self::had_control(kept) {
            self.control_on();
        }
    }

    /// Control checked again: off, then on when not held off and it was on (or taken) before; the control bit
    /// itself is put back as it was.
    pub fn control_recheck(&mut self) {
        use crate::workers::state;
        let kept = self.workers.sys.state;
        self.control_off();
        if !self.control_blocked() && Self::had_control(kept) {
            self.control_on();
        }
        let was_on = kept & state::CONTROL_ON != 0;
        crate::workers::set_flag(&mut self.workers.sys.state, state::CONTROL_ON, was_on);
        self.user_control = was_on;
    }

    /// A new walk mesh: every body in use looks its triangle up again (the battle's bodies too).
    fn forget_triangles(&mut self) {
        let battle = self
            .battle_state
            .iter_mut()
            .flat_map(|b| b.bodies.slots.iter_mut().flatten().map(|b| &mut b.chr));
        for c in self.chrs.iter_mut().flatten().chain(battle) {
            if c.u8(2) != 0 {
                c.set_u16(0x824, 0xffff);
            }
        }
    }

    /// AtelRecoverPreBgPage (873cc0): the pages last asked for, applied again.
    fn pages_again(&mut self) {
        for kind in [1, 2] {
            self.page_switch.0 = kind;
            self.apply_page_switch();
        }
    }

    /// The event step's page switch (872bd0): kind 1 loads the first page's walk mesh (90a6f0, which also sets the
    /// background's scene and the guide map's model), kind 2 the second page's (90a4a0); the kind is cleared, the
    /// pages stay.
    pub fn apply_page_switch(&mut self) {
        let (kind, a, b) = self.page_switch;
        let page = match kind {
            1 if a >= 0 => Some(a),
            2 if b >= 0 => Some(b),
            _ => None,
        };
        if let Some(p) = page {
            self.walk_mesh_page(p);
            if kind == 1 {
                guide_map::set_scene(self, p as usize);
            }
        }
        self.page_switch.0 = 0;
    }

    /// The walk mesh of page `page` of the loaded map package (90a4a0: its section page + 2, through 844bc0: the
    /// shade switch by its version, then Sg_IdSetPtr); a page the package lacks leaves the mesh as it is.
    fn walk_mesh_page(&mut self, page: i8) {
        let mesh = usize::try_from(page).ok().zip(self.map_package.as_deref());
        if let Some(m) = mesh.and_then(|(p, d)| walk_mesh::WalkMesh::from_map_package(d, p)) {
            self.walk_mesh_shade = m.shade;
            self.walk_mesh = Some(m);
            self.forget_triangles();
        }
    }
}

/// The element batch over the battle's bodies (handles are slot + 1: a neck's target and a hung body's parent are
/// other battle bodies), in slot order: first those standing on their own, then the hung ones; a held body
/// (+0x180 set, +0x181 clear) is skipped.
fn battle_bodies_batch(
    bodies: &mut crate::battle::bodies::Bodies,
    rigs: &std::collections::HashMap<u16, Option<std::sync::Arc<ChrRig>>>,
    optpos: &std::collections::HashMap<u16, Option<std::sync::Arc<OptPos>>>,
    scales: &std::collections::HashMap<u16, Option<f32>>,
    focus: Option<[f32; 3]>,
    crt: &mut face::CrtRand,
    faces: &std::collections::HashMap<u16, ModelFace>,
) {
    let n = bodies.slots.len();
    for pass in 0..2 {
        for s in 0..n {
            let Some(body) = bodies.slots[s].as_ref() else { continue };
            if (body.chr.u32(crate::chr::PARENT) != 0) != (pass == 1) {
                continue;
            }
            if body.chr.u8(0x180) != 0 && body.chr.u8(0x181) == 0 {
                if let Some(body) = bodies.slots[s].as_mut() {
                    battle_face_tick(body, faces, crt, None);
                }
                continue;
            }
            let frames: Vec<Option<(ChrFrame, Option<u16>)>> = bodies
                .slots
                .iter()
                .map(|b| b.as_ref().and_then(|b| b.frame.clone().map(|f| (f, Some(b.model)))))
                .collect();
            let present: Vec<bool> = bodies.slots.iter().map(Option::is_some).collect();
            let Some(body) = bodies.slots[s].as_mut() else { continue };
            let world = BatchWorld {
                rigs,
                optpos,
                scales,
                focus,
                looked_at_point: crate::ffx2::body::HEAD_POINT,
                ease: crate::chr::elements::EaseWorld { battle: true, ..Default::default() },
                frame_of: &|t: usize| frames.get(t).cloned().flatten(),
                chr_at: &|t: usize| present.get(t).copied().unwrap_or(false),
            };
            let last = body.frame.clone();
            let model = body.model;
            let b = BatchBody {
                model,
                chr: Some(&mut body.chr),
                joints: &mut body.joints,
                player: Some(&body.player),
                draw_offset: [0.0; 3],
                last,
                org: body.org,
                driven: Some(&mut body.driven),
            };
            let (face_frame, frame) = batch_body(b, &world, crt);
            if let Some(f) = frame {
                body.frame = Some(f);
            }
            battle_face_tick(body, faces, crt, face_frame);
        }
    }
}

/// A battle body's face player, as the field's actors' (face_tick): made from its model's face data, the
/// batch's blink frame given to it, a tick, its reports to the face layers.
fn battle_face_tick(
    body: &mut crate::battle::bodies::Body,
    faces: &std::collections::HashMap<u16, ModelFace>,
    crt: &mut face::CrtRand,
    blink: Option<i32>,
) {
    let Some((data, sprites)) = faces.get(&body.model) else { return };
    if body.face.as_ref().map(|f| f.data.clone()) != data.clone() {
        body.face = data.clone().map(face::Face::new);
        body.face_layers.clear();
    }
    body.face_sprites = sprites.clone();
    body.face_known = true;
    if body.texture_animation_off {
        return;
    }
    let Some(f) = body.face.as_mut() else { return };
    if let Some(t) = body.anim_timer {
        f.step = i16::from(t as i8);
    }
    if let Some(b) = blink {
        f.blink_frame(b);
    }
    let mut reports = Vec::new();
    f.tick(crt, &mut reports);
    if let Some(s) = sprites {
        face::apply_reports(&mut body.face_layers, s, &reports);
    }
}

/// Ch_Anim over the battle's bodies (the character engine runs every body; the field's own hold still while a
/// battle runs): none while an effect's pause holds it (8205e0). For each body in use and not held (+0x180 &= 0x13;
/// 0 or +0x181): the engine's motion pick (none for the battle's motion types 1 / 3), the running flag (+0x194 bit
/// 0x20000: run threshold +0x170 < speed +0x154), the velocity from the speed along the heading (+0x168, flag
/// 0x2000000), the previous place. Then the body pass (ground step, collision push); then the height modes: the
/// under-water flag (bit 0x20000000: water level < y − 8.5); mode 0 kept above its ground (+0x16c) unless off the
/// walk mesh (bit 0x80), mode 1 on it; +0x504 0.
fn battle_bodies_step(
    battle: &mut crate::battle::Battle,
    walk_mesh: Option<&walk_mesh::WalkMesh>,
    water_level: f32,
    water_top: f32,
    event: u16,
    remap: &[u32; 64],
) {
    use crate::chr::{FLAGS, SPEED};
    if battle.effect_pause {
        return;
    }
    crate::battle::bodies::effect_body_motions(battle);
    let mut chrs: Vec<Option<crate::chr::Chr>> =
        battle.bodies.slots.iter().map(|s| s.as_ref().map(|body| body.chr.clone())).collect();
    let eligible = |ch: &crate::chr::Chr| ch.u8(2) != 0 && (ch.u8(0x180) == 0 || ch.u8(0x181) != 0);
    for (slot, ch) in chrs.iter_mut().enumerate().filter_map(|(s, ch)| Some((s, ch.as_mut()?))) {
        if ch.u8(2) == 0 {
            continue;
        }
        let held = ch.u8(0x180) & 0x13;
        ch.set_u8(0x180, held);
        if !eligible(ch) {
            continue;
        }
        // The motion pick (+0x194 bit 0x40 clear: +0x186 0 chr_motion_update 835bb0, 2 the water one 835d30) never
        // runs for a record's body (an effect's own: bodies::effect_body_motions): 796f70 sets +0x186 from the record's +0x20 right after Ch_Allocate (in
        // MsBtlChrRegist), and MsSetRamChrData 79c110 (its one writer) makes that 1, or 3 for slots under 0x12 in
        // special battles; 82b3a0's other callers are native 5013 (no battle script calls it) and debug tools
        // (re/spec/battle-bodies.md).
        if slot < crate::battle::records::SLOTS && ch.u32(FLAGS) & 0x40 == 0 && matches!(ch.u8(0x186), 0 | 2)
        {
            log::error!(
                "battle: a body with engine motion type {} (only 1 or 3 are set: 79c110)",
                ch.u8(0x186)
            );
        }
        let speed = ch.f32(SPEED);
        let running = ch.f32(0x170) < speed;
        let f = ch.u32(FLAGS);
        ch.set_u32(FLAGS, if running { f | 0x2_0000 } else { f & !0x2_0000 });
        if speed == 0.0 {
            ch.set_f32(0x4c, 0.0);
            ch.set_f32(0x54, 0.0);
        } else {
            let v = (f64::from(speed) * 0.05 * 30.0 * f64::from(FRAME_TIME)) as f32;
            let h = f64::from(ch.f32(crate::chr::HEADING));
            ch.set_f32(0x4c, (h.cos() as f32) * v);
            ch.set_u32(FLAGS, ch.u32(FLAGS) | 0x200_0000);
            ch.set_f32(0x54, (h.sin() as f32) * v);
        }
        for k in 0..4u32 {
            let v = ch.u32(0xc + k * 4);
            ch.set_u32(0x1c + k * 4, v);
        }
    }
    let players = vec![false; chrs.len()];
    let bumped = body_pass(&mut chrs, walk_mesh, event, &players, remap);
    if !bumped.is_empty() {
        log::trace!("battle: the bodies {bumped:?} bumped (8764a0) have no field worker");
    }
    for ch in chrs.iter_mut().flatten().filter(|ch| eligible(ch)) {
        crate::chr::height_step(ch, water_level, water_top);
    }
    for (slot, ch) in battle.bodies.slots.iter_mut().zip(chrs) {
        if let (Some(body), Some(ch)) = (slot.as_mut(), ch) {
            body.chr = ch;
        }
    }
}

/// The remaster's map id: a hash of the map package path between `jppc` and `bin/` (`/map/bjyt/bjyt00/`).
/// The body step and the collision push over the bodies in use and shown: up to two passes, each
/// stepping every body (the ground step for bodies on the walk mesh, else the whole velocity; the velocity is then
/// cleared) and pushing overlapping pairs apart (their push goes into the velocity the next pass applies); then the
/// bodies a walker touched for the first time get the bump signal. Returns the bumped bodies' workers.
fn body_pass(
    chrs: &mut [Option<crate::chr::Chr>],
    walk_mesh: Option<&walk_mesh::WalkMesh>,
    event: u16,
    players: &[bool],
    remap: &[u32; 64],
) -> Vec<usize> {
    use crate::chr::FLAGS;
    let eligible = |ch: &crate::chr::Chr| ch.u8(2) != 0 && (ch.u8(0x180) == 0 || ch.u8(0x181) != 0);
    for ch in chrs.iter_mut().flatten().filter(|ch| eligible(ch)) {
        ch.set_u32(FLAGS, ch.u32(FLAGS) & !0x4000);
    }
    let mut pass = 0;
    loop {
        let mut list = Vec::new();
        for (i, slot) in chrs.iter_mut().enumerate() {
            let Some(ch) = slot.as_mut().filter(|ch| eligible(ch)) else { continue };
            if ch.u32(FLAGS) & 0x100 == 0 {
                list.push(i);
            }
            let id = ch.u16(0);
            if ch.u32(FLAGS) & 0x80 == 0 {
                // The engine's re-find flag is only set by its debug pad handling.
                let player = players.get(i).copied().unwrap_or(false);
                walk_mesh::ground_step(walk_mesh, ch, id, event, player, remap, false);
                ch.set_f32(0x10, ch.f32(0x50) + ch.f32(0x10));
            } else {
                for k in 0..3u32 {
                    ch.set_f32(0xc + k * 4, ch.f32(0x4c + k * 4) + ch.f32(0xc + k * 4));
                }
            }
            for k in 0..3u32 {
                ch.set_f32(0x4c + k * 4, 0.0);
            }
            ch.set_f32(0x4e8, (ch.f32(0x64) + ch.f32(0x5c)) * 0.5 * ch.f32(0x4e4));
            let bottom = if ch.f32(0x51c) == 0.0 { ch.f32(0x6a8) } else { ch.f32(0x10) - ch.f32(0x51c) };
            ch.set_f32(0x520, bottom);
        }
        // By depth (83eb30: selection, the last of equals goes first).
        for a in 0..list.len() {
            let mut m = a;
            for b in a..list.len() {
                let z = |k: usize| chrs[list[k]].as_ref().map_or(0.0, |c| c.f32(0x14));
                if z(b) <= z(m) {
                    m = b;
                }
            }
            list.swap(a, m);
        }
        let mut pushes = 0;
        for a in 0..list.len() {
            for b in a + 1..list.len() {
                let (ia, ib) = (list[a], list[b]);
                let (Some(ca), Some(cb)) = (chrs[ia].clone(), chrs[ib].clone()) else { continue };
                let (ra2, rb2) = (ca.f32(0x4e8) * 2.0, cb.f32(0x4e8) * 2.0);
                if ca.f32(0x14) + ra2 < cb.f32(0x14) - rb2 {
                    break;
                }
                let both_height = ca.u32(FLAGS) & 0x4000_0000 != 0 && cb.u32(FLAGS) & 0x4000_0000 != 0;
                if cb.f32(0xc) - rb2 > ca.f32(0xc) + ra2
                    || ca.f32(0xc) - ra2 > rb2 + cb.f32(0xc)
                    || (both_height && !(ca.f32(0x520) <= cb.f32(0x698) && cb.f32(0x520) <= ca.f32(0x698)))
                {
                    continue;
                }
                let r = ca.f32(0x4e8) + cb.f32(0x4e8);
                let d = xz_distance(ca.pos(), cb.pos());
                if r < d {
                    continue;
                }
                let (mut ca, mut cb) = (ca, cb);
                pushes += push_apart(&mut ca, &mut cb, r, d);
                if ca.u32(FLAGS) & 0x200 != 0 && ca.f32(crate::chr::SPEED) != 0.0 {
                    cb.set_u32(FLAGS, cb.u32(FLAGS) | 0x4000);
                }
                if cb.u32(FLAGS) & 0x200 != 0 && cb.f32(crate::chr::SPEED) != 0.0 {
                    ca.set_u32(FLAGS, ca.u32(FLAGS) | 0x4000);
                }
                chrs[ia] = Some(ca);
                chrs[ib] = Some(cb);
            }
        }
        pass += 1;
        if pushes == 0 || pass > 1 {
            let mut bumped = Vec::new();
            for (i, ch) in chrs.iter_mut().enumerate() {
                let Some(ch) = ch.as_mut().filter(|ch| eligible(ch)) else { continue };
                let f = ch.u32(FLAGS);
                if f & 0x4000 != 0 && f & 0x8000 == 0 {
                    bumped.push(i);
                }
                ch.set_u32(FLAGS, f & !0x8000 | (f & 0x4000) << 1);
            }
            return bumped;
        }
    }
}

/// The distance on the ground plane.
fn xz_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
    (f64::from(dx * dx + dz * dz)).sqrt() as f32
}

/// chr_push_apart: the overlap `r − d` shared out by the push weights (+0x500; both negative: by how far
/// each moved this frame) along the unit direction from b to a, into the velocities; a body given a push gets
/// flag 0x20. Returns whether there was a push.
fn push_apart(a: &mut crate::chr::Chr, b: &mut crate::chr::Chr, r: f32, d: f32) -> i32 {
    use crate::chr::{FLAGS, PUSH_WEIGHT};
    let (mut wa, mut wb) = (1.0f32, 1.0f32);
    let mut moved = false;
    if b.f32(PUSH_WEIGHT) >= 0.0 {
        if a.f32(PUSH_WEIGHT) >= 0.0 {
            wa = a.f32(PUSH_WEIGHT);
            wb = b.f32(PUSH_WEIGHT);
            if wa == 0.0 && wb == 0.0 {
                (wa, wb) = (1.0, 1.0);
            }
        } else {
            wb = 0.0;
        }
    } else {
        wa = 0.0;
        if a.f32(PUSH_WEIGHT) < 0.0 {
            moved = true;
            let prev = |c: &crate::chr::Chr| [c.f32(0x1c), c.f32(0x20), c.f32(0x24)];
            let ma = xz_distance(prev(a), a.pos());
            let mb = xz_distance(prev(b), b.pos());
            if mb == ma {
                return 0;
            }
            let m = if mb <= ma { ma } else { mb };
            wa = ma / m;
            wb = mb / m;
        }
    }
    let (dx, dz) = (a.f32(0xc) - b.f32(0xc), a.f32(0x14) - b.f32(0x14));
    let len = (f64::from(dx * dx + dz * dz)).sqrt() as f32;
    let (ux, uz) = if len != 0.0 { (dx / len, dz / len) } else { (dx, dz) };
    let fa = (wa * (r - d)) / (wa + wb);
    if fa < 0.0 {
        return 0;
    }
    let fb = (r - d) - fa;
    // The moving case gives a the share measured for b and b the one for a.
    let (sa, sb) = if moved { (fa, fb) } else { (fb, fa) };
    let give = |c: &mut crate::chr::Chr, k: f32| {
        let vx = c.f32(0x4c) + ux * k;
        let vz = c.f32(0x54) + uz * k;
        c.set_f32(0x4c, vx);
        c.set_f32(0x54, vz);
        if vx != 0.0 || vz != 0.0 {
            c.set_u32(FLAGS, c.u32(FLAGS) | 0x20);
        }
    };
    if sa != 0.0 {
        give(a, sa);
    }
    if sb != 0.0 {
        give(b, -sb);
    }
    1
}

/// The airship's map of Spira, whose layers hold the buttons and the places' names as pictures.
const AIRSHIP_MAP: &str = "hiku21";

/// graphicFieldMapLoad (640230): the airship's map in the language's own pictures; the others draw the Japanese.
fn airship_map(language_type: u32) -> Option<&'static str> {
    Some(match language_type {
        1 => "hiku22",
        2 => "hiku24",
        3 => "hiku26",
        4 => "hiku23",
        5 => "hiku25",
        9 => "hiku29",
        10 => "hiku28",
        11 => "hiku30",
        18 => "hiku27",
        _ => return None,
    })
}

pub fn map_id(path: &str) -> u32 {
    let (Some(i), Some(j)) = (path.find("jppc/"), path.find("bin/")) else { return 0 };
    let Some(part) = path.get(i + 4..j) else { return 0 };
    let (mut h, mut k) = (0i32, 0x7ab7i32);
    for c in part.bytes() {
        h = (i32::from(c as i8) + h * k) % 0x2717;
        k = k * 0x6af5 % 0x2716;
    }
    if h < 0 { (h + 0x2717) as u32 } else { h as u32 }
}

/// The remaster's language type (its current language's +4), from the configured language as the remaster sets it
/// (config index 1 us 1, 2 fr 2, 3 de 4, 4 it 5, 5 es 3, 6 kr 9, 7 ch 10; anything else, as simplified Chinese
/// would be, all zero like Japanese).
pub fn language_type(lang: Language) -> Option<u32> {
    Some(match lang {
        Language::Japanese | Language::ChineseSimplified => 0,
        Language::English => 1,
        Language::French => 2,
        Language::Spanish => 3,
        Language::German => 4,
        Language::Italian => 5,
        Language::Korean => 9,
        Language::ChineseTraditional => 10,
    })
}

/// The language type's +0: 0 Japanese (and the unlisted), 1 the western languages, 3 Korean and
/// Chinese.
pub fn language_region(lang: Language) -> u32 {
    match lang {
        Language::Japanese | Language::ChineseSimplified => 0,
        Language::Korean | Language::ChineseTraditional => 3,
        _ => 1,
    }
}

impl Event {
    /// Load an event script (`.ebp`), its text in `lang`, and set up the machine.
    pub fn load(vfs: &Vfs, game: Game, path: &str, lang: Language) -> Result<Event, String> {
        let data = vfs.read(path).map_err(|e| e.to_string())?;
        let script = Script::parse(&data).map_err(|e| e.to_string())?;
        let file_base = if data.starts_with(b"EV01") {
            data.get(4..8).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        } else {
            0
        };
        let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".ebp").to_owned();
        let actors = script
            .workers
            .iter()
            .map(|w| Actor { flags: trigger::default_signal_bits(w.kind), ..Actor::default() })
            .collect();
        let mut state = FieldState {
            water_level: WATER_LEVEL_AT_START,
            chr_globals: crate::chr::Globals {
                second_water_height: WATER_LEVEL_AT_START,
                // Sg_EventjumpInit 83b460: the map-alpha switch is on when an event starts (821b00(1)), and
                // so are the map's and the characters' draw switches.
                map_alpha: 1,
                draw_map: 1,
                draw_chr: 1,
                // Sg_PlayerEventjumpInit: diving is on until a script turns it off.
                swim_dive: 1,
                ..Default::default()
            },
            actors,
            entrances: script.entrances(),
            battle_returns: script.battle_returns(),
            guide_markers: guide_map::markers::EventMarkers::read(script.data()),
            kinds: script.workers.iter().map(|w| w.kind).collect(),
            cam_slots: vec![0; script.workers.len()],
            camera_worker: script.header_u16(0x18).unwrap_or(0xFFFF),
            area_table: {
                // The header's area word (+0x1e): with bit 15, a count of u16 areas at the u32 offset +0x28.
                let w = script.header_u16(0x1e).unwrap_or(0);
                let d = script.data();
                let off =
                    d.get(0x28..0x2c).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
                let table = if w & 0x8000 != 0 {
                    (0..usize::from(w & 0x7fff))
                        .map(|i| {
                            d.get(off + i * 2..off + i * 2 + 2)
                                .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                Some((w, table))
            },
            chr_worker_count: {
                let h = |at| i32::from(script.header_u16(at).unwrap_or(0));
                h(0x36) - h(0x1c) - h(0x16) - h(0x14)
            },
            vfs: Some(vfs.clone()),
            game: Some(game),
            event_path: path.to_owned(),
            rng_streams: rng_streams::RngStreams::seeded_for(game, 1),
            ..FieldState::default()
        };
        let kinds = state.kinds.clone();
        state.setup_workers(&kinds);
        if let Some(tp) = event_text_path(game, path, lang)
            && let Ok(bytes) = vfs.read(&tp)
            && let Ok(cs) = vfs.read(&text::charset_path(game, lang)).map(|b| Charset::parse(&b))
            && let Ok(cs) = cs
        {
            state.messages = decode_event_text(&bytes, &cs, game);
            state.charset = Some(std::sync::Arc::new(cs.clone()));
            state.texts.event = Some(bytes.clone().into());
        }
        match game {
            Game::Ffx => state.read_text_tables(vfs, lang),
            Game::Ffx2 => {
                state.ffx2_windows.tables =
                    crate::ffx2::window::Tables::read(vfs, lang).map(std::sync::Arc::new);
            }
        }
        // An event loads the map its header names.
        let table = FileTable::of(vfs, game);
        let by_number =
            table.as_ref().zip(event_map_number(&data)).map(|(table, m)| map_paths_of(vfs, game, table, m));
        let (mut map_model, mut map_layers) = by_number.unwrap_or_else(|| match game {
            Game::Ffx => map_paths(vfs, game, &name),
            Game::Ffx2 => (None, None),
        });
        // The remaster turns the map-alpha switch off at the set-up of one of six maps
        // (DepthBiasHooks::onSceneLoaded 6e4470, from fieldMapInitialize: the level name holds the map's name).
        state.map_alpha_off_at_setup = game == Game::Ffx;
        state.event_number = table.as_ref().and_then(|t| t.event_number(path));
        if game == Game::Ffx {
            state.scene = state.event_number;
            // The vibration data (set 0x18, file 8).
            state.vibration.data = FileTable::load(vfs)
                .and_then(|t| t.path(0x18, 8))
                .and_then(|p| vfs.read(&p).ok())
                .map(Into::into);
        }
        // The map's group mask at load: every group but 3 (all of them only under a debug option).
        state.hidden_map_groups = 1 << 3;
        if game == Game::Ffx {
            state.items = crate::items::ItemTables::load(vfs, lang);
            state.stat_tables = crate::stats::StatTables::load(vfs, lang);
            state.battle_tables = crate::battle::BattleTables::load(vfs, lang);
            state.menu_tables = crate::main_menu::tables::MenuTables::load(vfs, lang);
            state.new_game_tables = crate::new_game::NewGameTables::load(vfs, lang);
            state.texts.commands = state.items.as_ref().map(|t| t.commands.data().into());
            state.texts.items = state.items.as_ref().map(|t| t.items.data().into());
            state.texts.key_items = state.items.as_ref().map(|t| t.key_items.data().into());
            state.texts.equipment_names = state.items.as_ref().map(|t| t.equipment_names.data().into());
            state.encounters = vfs
                .read("ffx_ps2/ffx/master/jppc/battle/kernel/btl.bin")
                .ok()
                .and_then(|d| crate::encounter::EncounterTable::parse(&d))
                .map(Arc::new);
        }
        // The video lists (movie numbers to files; the audio's or the text's, per movie, at play).
        if game == Game::Ffx {
            state.movies = MovieLists::load(vfs);
        }
        // The walk mesh from the PS2 map package next to the drawn map.
        // (Maps drawn as pre-rendered backgrounds have no 3D model but still have a walk mesh.)
        state.shapes.file_base = file_base;
        // A map drawn only as pre-rendered layers names its package through its 2D model's folder.
        let vpa = map_model.as_deref().or(map_layers.as_deref()).and_then(walk_mesh_path).or_else(|| {
            (game == Game::Ffx && name.len() >= 6 && name.is_ascii())
                .then(|| format!("ffx_ps2/ffx/master/jppc/map/{}/{}/bin/mapout.vpa", &name[..4], &name[..6]))
        });
        state.language_type = language_type(lang);
        // (The drawn map alone goes by the language; the walk mesh and the map's number stay the first one's.)
        if game == Game::Ffx
            && let Some(own) = state.language_type.and_then(airship_map)
        {
            for path in [&mut map_model, &mut map_layers].into_iter().flatten() {
                *path = path.replace(AIRSHIP_MAP, own);
            }
        }
        state.language_region = language_region(lang);
        state.voice.master_version = state.language_region;
        state.voice.game = Some(game);
        state.page_switch = (0, -1, -1);
        state.distortion.reset();
        if file_base != 0
            && let at @ 1.. = data.get(0xc..0x10).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        {
            state.sound.pack = data.get(at as usize..).unwrap_or_default().into();
        }
        state.footsteps = footsteps::Footsteps::of(data.get(file_base as usize..).unwrap_or_default());
        let package = vpa.and_then(|p| Some((vfs.read(&p).ok()?, p)));
        if let Some((d, _)) = &package {
            state.pre_bg = pre_bg::PreBg::from_map_package(d, name.get(..6).unwrap_or(&name));
            (map_model, map_layers) = map_scenes(d, map_model, map_layers);
        }
        // AtelEventSetUp loads a map when the header's number is above 0 (86dca0).
        state.map_named = event_map_number(&data).is_some_and(|m| m > 0);
        state.load_map(vfs, map_model.as_deref(), map_layers.as_deref(), package);
        if let Some(m) = &mut state.guide_map {
            m.event_setup_pending = Some(state.map_named);
        }
        let mut natives = Natives::new(game);
        register(&mut natives);
        if game == Game::Ffx2 {
            crate::ffx2::natives::register(&mut natives);
            state.report_ffx2_gaps(&script);
        }
        Ok(Event {
            game,
            name,
            path: path.to_owned(),
            vm: Vm::new(Arc::new(script)),
            natives,
            state,
            map_model,
            map_layers,
            tick: 0,
            sets_up_battles: false,
            arrived: false,
            follows: false,
            menu_machine: None,
        })
    }

    /// One 30 Hz tick: scripts first, then movement and player control.
    /// The models the event's header lists (86ae20): Sg_EventjumpInit reads them all before the event runs.
    pub fn listed_models(&self) -> Vec<String> {
        let data = self.vm.script.data();
        let long = |at: usize| {
            data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        };
        let word = |at: usize| data.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        let (header, list) = match long(0x2c) {
            0 => return Vec::new(),
            h => (h, long(h + 0x28)),
        };
        if header == 0 || list == 0 {
            return Vec::new();
        }
        (1..=usize::from(word(list))).filter_map(|k| model_path(self.game, word(list + k * 2))).collect()
    }

    /// The event's sounds as it starts: what the one before it left playing goes on as it says.
    fn start_sounds(&mut self) {
        let first = !std::mem::take(&mut self.follows);
        let st = &mut self.state;
        (st.pos_sounds.level, st.pos_sounds.rate) = (0.0, f32::from_bits(0x3c88_8889));
        let save28 = self.vm.memory.global[0].get(0x28).copied().unwrap_or(0);
        st.sound.event_starts(&mut st.voice, &self.vm.memory.script, save28, first);
    }

    /// TK:Init Scene's end (88e070) for the event the save names: the way back, the music and the autosave's copy.
    fn scene_start(&mut self) {
        let st = &mut self.state;
        if self.game == Game::Ffx2 {
            log::error!("GAP: FFX-2's autosave and the words a scene's start keeps in the save");
            return;
        }
        let save = &mut self.vm.memory.global[0];
        let event = u16::from_le_bytes([save[0], save[1]]);
        let start = autosave::SceneStart {
            event,
            music: st.sound.music,
            music_volume: &st.sound.music_volume,
            texture_video: st.globals.texture_video,
            language_type: st.language_type.unwrap_or(0) as u8,
            party: &st.globals.menu_party,
        };
        log::debug!(
            "event {event} starts with music {:#x} at {} (kept {:#x}, waiting {:#x})",
            start.music,
            usize::try_from(start.music).map_or(0, |m| start.music_volume[m & 0xff]),
            st.sound.music_slot,
            st.sound.pending_music
        );
        let mut autosave = std::mem::take(&mut st.globals.autosave);
        autosave.scene_start(save, &start, &mut st.globals.save_counter);
        st.globals.autosave = autosave;
    }

    /// The player saves: the save's music word is the music playing now. (Aerugo's own: the original writes the word
    /// only as a scene starts, so a save made after the scene has faded its music brings that music back when it is
    /// loaded: Kilika's dock, after the landing, plays the ship's.)
    pub fn saves_music(&mut self) {
        let sound = &self.state.sound;
        let word = autosave::music_word(sound.music, &sound.music_volume);
        self.vm.memory.global[0][0xa8..0xaa].copy_from_slice(&word.to_le_bytes());
    }

    /// The boot's jump to its first event (820a91: 88ea60(0x17, 0) before the scene's start): the save names the event
    /// and the entrance. (Without it the title's start is not the system event's: the autosave is not held back, and the
    /// attract demo writes an empty one over the player's.)
    pub fn boot(&mut self) {
        let event = self.state.event_number.unwrap_or(0).to_le_bytes();
        let save = &mut self.vm.memory.global[0];
        save[..2].copy_from_slice(&event);
        save[ENTRANCE_INDEX] = 0;
    }

    /// A save file was loaded (648540(3)): its music is the one to start next, and the title's script starts it as it
    /// goes on (test20 at 0024e: 0188(60), the title's own fading out), before the map change to the save's place.
    pub fn loaded(&mut self, image: &[u8]) {
        if let Some((m, (video, flag))) = autosave::loaded(image, self.state.workers.sys.al_bhed_letters) {
            self.state.sound.pending_music = m;
            self.state.set_texture_video(video, flag);
        }
        sound::music_over(&mut self.state, 60);
    }

    /// The event ends: its sounds stop, and the sound driver is for the next one to take (`follow`).
    pub fn end_sounds(&mut self) -> sound::SoundState {
        self.state.sound.event_ends(&self.vm.memory.script);
        self.state.sound.clone()
    }

    /// The event takes the sound driver over from the one before it.
    pub fn follow(&mut self, driver: sound::SoundState) {
        let pack = self.state.sound.pack.clone();
        self.state.sound = driver;
        self.state.sound.pack = pack;
        self.follows = true;
    }

    /// The event ends: what the engine keeps for the next one ([`Event::take_over`]).
    pub fn hand_over(&mut self) -> HandOver {
        let sound = self.end_sounds();
        let st = &self.state;
        HandOver {
            globals: st.globals.clone(),
            sound,
            rng_streams: st.rng_streams.clone(),
            crt_rand: st.crt_rand,
            heading: SgControl { fixed_on: false, fixed: 0.0, ..st.sg },
            pad_prev_held: st.pad_prev_held,
            summon_variant: st.summon_variant,
            walk_mesh_shade: st.walk_mesh_shade,
            menu_exit_value: st.menu_exit_value,
            view: (st.cam_view, st.cam_screen),
        }
    }

    /// The event goes on with what the one before it left.
    pub fn take_over(&mut self, kept: HandOver) {
        let st = &mut self.state;
        st.globals = kept.globals;
        st.rng_streams = kept.rng_streams;
        st.crt_rand = kept.crt_rand;
        st.sg = kept.heading;
        st.pad_prev_held = kept.pad_prev_held;
        st.summon_variant = kept.summon_variant;
        st.menu_exit_value = kept.menu_exit_value;
        (st.cam_view, st.cam_screen) = kept.view;
        if st.walk_mesh.is_none() {
            st.walk_mesh_shade = kept.walk_mesh_shade;
        }
        self.follow(kept.sound);
    }

    pub fn step(&mut self, input: Input) {
        self.state.ticks_run += 1;
        // The random streams are seeded from the clock as the game starts (MsBattleInit), and by a new game (023d).
        self.state.input.clock = input.clock;
        if !self.arrived && !self.follows && input.clock != 0 {
            self.state.rng_streams = rng_streams::RngStreams::seeded_for(self.game, input.clock);
        }
        // Arriving: the entrance the save image names picks the entrance worker's entry (read on the first step,
        // once a loaded or restored image is in place; the tick count itself goes on across map changes).
        if !std::mem::replace(&mut self.arrived, true) {
            let entrance = self.vm.memory.global[0].get(ENTRANCE_INDEX).copied().unwrap_or(0);
            clear_event_words(&mut self.vm.memory.global[0]);
            // The map's set-up of the character lighting, now that the save image (its story value) is in.
            self.state.story =
                self.vm.memory.global[0].get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            // The event's start: Sg_EventjumpInit's four lights (0, 1, 2, then the ambient); then the map the
            // header names takes the last one's place: its unload now, and its set-up, when its package read,
            // at the scene's first render, which comes after the event's first step (the map's files load
            // beside the game: PhyreScene::render 668930 runs fieldMapInitialize once they are in).
            for i in 0..4 {
                self.state.light_colour_set(i);
            }
            self.state.globals.screen.mode_0x102 = self.state.scene == Some(0x102);
            if self.state.map_named {
                self.state.globals.chr_light.reset();
                self.state.map_setup_pending = self.state.map_set_up;
                // AtelMapLoad: the unload stops a texture video (643aa0(−1, 0)), then the map's load (640210)
                // starts the one asked for.
                if self.state.globals.texture_videos.map_unload() {
                    self.state.globals.texture_video = 0xffff;
                }
                self.state.texture_video_load();
            }
            // AtelEventSetUp (872ef0 → 86dca0 / AtelMapLoadNoCache): the header's map is the save's, its page 0.
            if let Some(map) = self.map_number() {
                map_change::set_map_and_page(&mut self.vm.memory.global[0], map as u16, 0);
            }
            // The map's read (MAPREG 908630 → yiReset) takes the save's map number.
            if self.state.map_named
                && let Some(b) = self.vm.memory.global[0].get(4..6)
            {
                self.state.globals.map_package_number = u32::from(u16::from_le_bytes([b[0], b[1]]));
            }
            self.vm.enter(usize::from(entrance));
            self.start_sounds();
            self.scene_start();
        }
        self.state.input = input;
        self.state.story =
            self.vm.memory.global[0].get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        // The radial blur asked for last frame was drawn: BlurEffectEx::render (6c4cf0) clears its on byte (+0x28)
        // after the draw, so a request made anywhere in a frame (an effect's run or its draw) is drawn that frame.
        self.state.et.radial_blur.on = false;
        // The characters' cluster is back in the scene's first world after each frame drawn
        // (PhyreScene::clearChrDrawSituationArrays 658f00, while no draw situation waits: 6564a0's are not ported).
        self.state.et.characters_apart = false;
        let image = &self.vm.memory.global[0];
        let slots = self.state.rules().party_slots;
        if let Some(p) = image.get(slots..slots + 3) {
            self.state.party = [p[0], p[1], p[2]];
        }
        if let Some(pos) = self.state.player.and_then(|p| self.state.actors.get(p)).map(|a| a.pos) {
            self.state.player_prev = self.state.player_start.unwrap_or(pos);
        }
        // A battle starts at the start of the next frame; the field goes on, its workers held, while the battle's
        // read waits for its task queue (battle_tasks.rs), and stands still while the battle runs.
        // A menu that closed (8a9ca0's end, AtelRecoverFromMenuCallback): the field state byte 6.
        if self.state.menu_was_open && self.state.menu.is_none() {
            self.state.menu_was_open = false;
            self.state.effects.request = 6;
            guide_map::set_display(&mut self.state, true);
        }
        // The pad's trigger word (888e80), one for everything that reads presses (the scripts, the windows' choices,
        // the menus): the buttons that went down since the last step. The directions, the shoulder buttons and
        // Select come from the host only as held.
        let menu_held = (held_word(&self.state) & 0xffff) as u16;
        let keys_down =
            u32::from(menu_held & !std::mem::replace(&mut self.state.menu_held_before, menu_held));
        let menu_pressed = menu_press(pad_word_of(&self.state.input), keys_down);
        self.state.input.held = held_word(&self.state);
        self.state.input.pad = pad_word_of(&self.state.input) | u32::from(menu_pressed);
        let window_pad = (self.state.input.pad, self.state.input);
        // While the pause holds the field (Sg_MainLoop with [1340828]) only the pause's own frame runs (8ab340,
        // from PhyreScene's update).
        if self.state.pause.pausing {
            // (The main loop returns before the film's frame under the pause: no overlay is drawn.)
            self.state.globals.film.quads.clear();
            self.state.globals.title_water.quad = None;
            pause::frame(&mut self.state, window_pad.0 & pause::START != 0);
            // (The scene's render goes on under the pause: UpdateTextureVideo sees the game's pause. The
            // effect list stays the last frame's.)
            self.state.texture_video_screens();
            // (The main loop's early path: the Distortion leaves the frame alone with the map switch or the
            // display word's distortion bit off; else it goes on with the grid it has.)
            if self.state.chr_globals.draw_map == 0 || self.state.map_display & 0x0100_0000 == 0 {
                self.state.distortion.skip = true;
            }
            self.state.distortion.render();
            return;
        }
        // The battle's step comes first in the frame (790c10), then the event's.
        if let Some((_, started)) = &mut self.state.battle {
            *started = true;
            if self.state.battle_state.is_none()
                && self.battle_read_step()
                && self.sets_up_battles
                && let Some(vfs) = self.state.vfs.clone()
                && let Err(e) = self.set_up_battle(&vfs)
            {
                log::error!("GAP: battle set-up failed: {e}");
            }
        }
        // (A battle that ends in its step leaves the rest of the frame to the field.)
        let mut battle_ended = false;
        if self.state.battle.is_some() && self.state.battle_state.is_some() {
            self.state.battle_texts_in();
            // The magic module stopped last frame was unloaded at that frame's end (9dac60).
            if let Some(battle) = self.state.battle_state.as_mut() {
                if battle.magic_kept {
                    crate::battle::effects::magic_unloaded(battle);
                }
                battle.magic_kept = false;
            }
            // The effect loader's tick: the effect files the battle asked for come in.
            self.battle_effect_loads();
            // The event step's page switch (872bd0 runs in a battle too, before the scripts); its vibration
            // channels' step (875b40) after it.
            self.state.apply_page_switch();
            self.state.vibration.frame();
            if let (Some(scripts), Some(battle)) =
                (self.state.battle_scripts.as_mut(), self.state.battle_state.as_mut())
            {
                std::mem::swap(&mut battle.random, &mut self.state.rng_streams);
                std::mem::swap(&mut battle.cam, &mut self.state.cam);
                crate::battle::camera::effect_switch_to_cameras(battle);
                // Read step 0x16, while the transition holds the start.
                if battle.globals.end_state == crate::battle::end_flow::phase::STARTING {
                    battle.globals.start_wait = battle.globals.start_wait.saturating_sub(1);
                    if battle.globals.start_wait == 0 {
                        battle.globals.end_state = crate::battle::end_flow::phase::RUNNING;
                        crate::battle::end_flow::started(scripts, battle, &mut self.vm.memory.global);
                    }
                }
                // How the message windows' texts stand, and confirm (TOMessync).
                for (state, w) in battle.message_states.iter_mut().zip(&self.state.windows) {
                    *state = if w.to.text.on { w.to.text.state } else { 0 };
                }
                battle.message_confirm = window_pad.0 & 0x20 != 0;
                // 790c10: the pad as the frame reads it (DAT c904).
                battle.globals.pad = window_pad.0 & 0xffff;
                // The sound layer's voice stream, as the battle's scripts ask of it (SndGetStreamState).
                battle.globals.voice_stream = self.state.voice.playing > 0;
                crate::battle::scripts::run_frame(scripts, battle, &mut self.vm.memory.global);
                // What the frame's hits brought (the counters, the falls, the turn's end).
                crate::battle::commands::run_reactions(scripts, battle, &mut self.vm.memory.global);
                // The battle events the frame's natives asked for (703c).
                crate::battle::commands::pending_events(scripts, battle);
                // The damage motions the frame's hits asked for (78ca20's 7ab360, run here as they come).
                crate::battle::moves::run_motion_requests(scripts, battle, &mut self.vm.memory.global);
                // 7972e0's end: the motion upkeep (7aa160).
                crate::battle::moves::motion_upkeep(scripts, battle, &mut self.vm.memory.global);
                // MsBattleSpecial.
                crate::battle::places::special_frame(battle);
                // 790c10: the frames since the last command's end (DAT c900), the turn order (790fb0), the command
                // choice (792a90), the command run (MsBtlReadManage).
                battle.globals.command_frames += 1;
                battle.globals.supercharge = self.state.specials.supercharge;
                battle.globals.auto_battle = self.state.specials.auto_battle;
                if std::mem::take(&mut battle.globals.auto_battle_refused) {
                    self.state.auto_battle_refused = true;
                }
                crate::battle::notices::first_strike(battle);
                crate::battle::notices::title_frame(battle);
                let globals = &mut self.vm.memory.global;
                crate::battle::turns::frame(battle, &mut globals[0]);
                // MsMagicEffectEnd, the falls (791760), the stone queue (7a2690), 7af2b0, the end's counters,
                // then MsVoiceStanby when the frame is free (791190) and the command choice while running.
                let mut random = std::mem::take(&mut battle.random);
                crate::battle::commands::effect_end_step(scripts, battle, globals, &mut random);
                battle.random = random;
                crate::battle::end_flow::deaths(battle);
                crate::battle::end_flow::stone_breaks(battle);
                battle.globals.regen_hold = crate::battle::end_flow::regen_hold(battle);
                battle.globals.end_frames = battle.globals.end_frames.saturating_sub(1);
                battle.globals.end_wait = battle.globals.end_wait.saturating_sub(1);
                if crate::battle::end_flow::frame_free(battle) {
                    crate::battle::end_flow::voice_stanby(scripts, battle, globals);
                    if battle.globals.end_state == crate::battle::end_flow::phase::RUNNING {
                        crate::battle::commands::choose(scripts, battle, globals);
                    }
                }
                let percents: Vec<[u8; 4]> = self.state.stats.bonus.to_vec();
                // The waiting character's menu opens; then the battle menu's frame, whose finished
                // command is queued.
                if let Some(slot) = battle.commands.awaiting_input {
                    crate::battle::menu::open(battle, &globals[0], slot);
                }
                let pressed = (window_pad.0 & 0xffff) as u16;
                // 89ae20: the scenes' frame first (8ae0f0), then the menu's.
                crate::battle::limit_windows::scenes_frame(battle);
                crate::battle::menu::frame(battle, &mut globals[0], menu_held, pressed, 1.0 / 30.0);
                if let Some((record, gil)) = crate::battle::menu::take_command(battle) {
                    crate::battle::commands::menu_command(battle, &mut globals[0], &record, gil);
                }
                for n in std::mem::take(&mut battle.menu.sounds) {
                    self.state.sound.play_simple_pub(n as i32, 0x3f, 0x7f);
                }
                battle.numbers.step();
                // It ticks an open overdrive window (the pad as the menu reads it:
                // the pressed word, the right stick in 0..255; the clock the ticks' seconds).
                if battle.commands.limit_window.is_some() {
                    let i = window_pad.1;
                    let byte = |v: f32| (128.0 + v.clamp(-1.0, 1.0) * 127.0) as u8;
                    let input = crate::battle::limit_windows::WindowInput {
                        pressed: window_pad.0,
                        stick: [byte(i.right_stick[0]), byte(-i.right_stick[1])],
                        analog: i.analog,
                        now: self.tick as f32 / 30.0,
                    };
                    let owner = battle.commands.overdrive_window.map(|(slot, _)| slot);
                    crate::battle::limit_windows::frame(battle, &input);
                    // 7b0470: the window's result goes to MsMenuLimitSet as it closes.
                    if battle.commands.overdrive_result.is_some()
                        && let Some(slot) = owner
                    {
                        let mut random = std::mem::take(&mut battle.random);
                        crate::battle::effects::set_result(battle, globals, &mut random, &percents, slot);
                        battle.random = random;
                    }
                }
                // 891ac0 for the reels: their timer; MsSetReelResult from the reel effect.
                battle.pad_pressed = window_pad.0;
                battle.loop_count = self.tick as u32;
                crate::battle::limit_windows::reel_frame(battle);
                if let Some((slot, symbols, left, total)) = battle.commands.reel_result.take() {
                    let mut random = std::mem::take(&mut battle.random);
                    crate::battle::effects::reel_result(
                        battle,
                        globals,
                        &mut random,
                        &percents,
                        slot,
                        symbols,
                        left,
                        total,
                    );
                    battle.random = random;
                }
                // MsSEP3Dprocess, with what the sound layer last said.
                battle.sounds.view = self.state.cam_view.unwrap_or(crate::chr::elements::IDENTITY);
                for s in &mut battle.sounds.list {
                    s.playing = self.state.sound.is_playing(s.id as i32);
                }
                crate::battle::sounds::frame(battle);
                let mut random = std::mem::take(&mut battle.random);
                crate::battle::commands::run(scripts, battle, globals, &mut random, &percents);
                battle.random = random;
                crate::battle::commands::run_reactions(scripts, battle, globals);
                // MsLimitTypeProcess.
                crate::battle::overdrive::learning(battle, &mut globals[0]);
                // The notices.
                crate::battle::notices::frame(battle, window_pad.0 & 0x20 != 0);
                // MsMoveChr, MsMotionPosCheckAll, MsEffectStart.
                crate::battle::moves::move_all(battle);
                crate::battle::moves::place_checks(battle);
                let mut random = std::mem::take(&mut battle.random);
                crate::battle::effects::step(scripts, battle, globals, &mut random, &percents);
                battle.random = random;
                crate::battle::commands::run_reactions(scripts, battle, globals);
                crate::battle::moves::run_motion_requests(scripts, battle, globals);
                if let Some(t) = self.state.stat_tables.clone() {
                    for chr in std::mem::take(&mut battle.save_param_requests) {
                        crate::stats::set_save_param(&t, &mut globals[0], &mut self.state.stats, chr);
                    }
                }
                // 790c10's end: phase 0x21 ends the battle.
                if let Some(e) = self.state.et.eternal.as_ref() {
                    battle.globals.et_hold = e.space.u8(crate::et::eternal::HEADER + 0x3a) != 0;
                }
                crate::battle::commands::end_over(battle, globals);
                if let Some(t) = self.state.stat_tables.clone() {
                    for chr in std::mem::take(&mut battle.save_param_requests) {
                        crate::stats::set_save_param(&t, &mut globals[0], &mut self.state.stats, chr);
                    }
                }
                // 790c10's end: the pad kept (c908), MsEventEffectProcess.
                battle.globals.pad_last = battle.globals.pad;
                crate::battle::effects::event_effect_process(battle);
                std::mem::swap(&mut battle.random, &mut self.state.rng_streams);
            }
            battle_ended = self.battle_finished().is_some();
            // The field natives the battle's scripts called on the stage's map.
            let calls = self
                .state
                .battle_state
                .as_mut()
                .map(|b| std::mem::take(&mut b.field_calls))
                .unwrap_or_default();
            for call in calls {
                if let crate::battle::FieldCall::BackgroundFade(frames) = call {
                    let save28 = self.vm.memory.global[0].get(0x28).copied().unwrap_or(0);
                    let script = &self.vm.memory.script;
                    sound::fade_background(&mut self.state.sound, script, save28, frames, 0, false);
                }
                self.state.battle_field_call(call);
            }
            if battle_ended {
                // (The camera is the field's again: its frame step comes with the field's part of the frame.)
                if let Some(battle) = self.state.battle_state.as_mut() {
                    std::mem::swap(&mut battle.cam, &mut self.state.cam);
                }
                self.finish_battle();
            }
        }
        if self.state.battle.is_some() && self.state.battle_state.is_some() {
            let story =
                self.vm.memory.global[0].get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            film::frame(&mut self.state, story);
            title_water::frame(&mut self.state);
            self.state.globals.screen.frame();
            // The message windows the scripts asked for; then the message module's frame.
            let calls = self
                .state
                .battle_state
                .as_mut()
                .map(|b| std::mem::take(&mut b.message_calls))
                .unwrap_or_default();
            for call in calls {
                self.state.battle_message(call, &self.vm.memory.global[0]);
            }
            msg_to::step(&mut self.state, u32::from(menu_held), &self.vm.memory.global[0]);
            msg_to::draw_pass(&mut self.state, &self.vm.memory.global[0]);
            // MsBtlReadCueManage: the read cue's entries, each read at once.
            self.battle_read_cue();
            // op_effect_run_after(0): the records' effect programs run; then the camera's frame step on the
            // battle (MsCameraProcess) and what the renderer draws from; then the programs' draw
            // (op_effect_run_after(1), the draw phase).
            self.battle_programs(battle_effects::Phase::Run);
            if let Some(battle) = self.state.battle_state.as_mut() {
                std::mem::swap(&mut battle.random, &mut self.state.rng_streams);
                crate::battle::camera::frame(battle);
                std::mem::swap(&mut battle.cam, &mut self.state.cam);
                std::mem::swap(&mut battle.random, &mut self.state.rng_streams);
                self.state.cam_publish();
            }
            self.state.second_view_frame();
            self.battle_characters_step();
            ship_spray::frame(&mut self.state, &self.vm.memory.global[0]);
            airship_sea::frame(&mut self.state, &self.vm.memory.global[0]);
            self.state.point_light_bodies();
            self.state.map_animations();
            self.state.distortion.render();
            self.draw_map_effects();
            if let Some(battle) = self.state.battle_state.as_mut() {
                battle.effect_ui.clear();
            }
            self.battle_programs(battle_effects::Phase::Draw);
            // 89b360 (the battle menu's draw): its scenes of layers 0 and 1 play their frame.
            if let Some(battle) = self.state.battle_state.as_mut() {
                crate::battle::limit_windows::scenes_draw(battle);
                crate::battle::menu::status::draw_step(battle);
                crate::battle::menu::sensor::draw_step(battle);
                crate::battle::menu::libra::draw_step(battle);
                // 8936d0 (with a menu open): the help's running text.
                if battle.menu.slot.is_some() {
                    let help_shown = crate::battle::menu::help_shown(&self.vm.memory.global[0]);
                    crate::battle::menu::info_line::help_draw_step(battle, help_shown);
                }
            }
            battle_effects::frame_draw(&mut self.state);
            // What the battle's scripts asked of the voice layer, and the voice's clock.
            let requests = self
                .state
                .battle_state
                .as_mut()
                .map(|b| std::mem::take(&mut b.globals.voice_requests))
                .unwrap_or_default();
            for q in requests {
                voice::battle_request(&mut self.state, q);
            }
            self.state.voice.tick();
            sound::callbacks_step(&mut self.state, &self.vm.memory.script, &self.vm.memory.global[0]);
            let lines = self.state.et.radial_lines.on;
            self.state.et.radial_blur.update(lines);
            self.tick += 1;
            return;
        }
        // Triangle's request from the frame before (820750 → TOMenuOpen(0)): the menu opens if its gate lets it.
        // (None of the main loop's menus in the frame a battle ends in: it comes after them.)
        if !battle_ended
            && std::mem::take(&mut self.state.main_menu_asked)
            && self.state.menu.is_none()
            && self.main_menu_may_open()
        {
            self.state.menu = Some(MenuRequest { mode: menu_mode::MAIN, open: false });
        }
        // 820c2d: the save screen's end hands the letters known to AtelRegistAlbhedDic; while [ccb994] ≠ 0 the main
        // loop holds the scripts (648100) and 81ff80 runs the screen (Al Bhed mode, 01c5 on worker 0x5045): the
        // host steps it a pad a step.
        if self.state.globals.albhed_read.take_found() {
            self.state.key_pending = (1, self.state.workers.sys.al_bhed_letters as u32);
        }
        if self.state.globals.albhed_read.holds() {
            if self.state.globals.albhed_read.screen_up() {
                let s = self.state.input.stick;
                if self.state.menu_pads.len() < 256 {
                    self.state.menu_pads.push((menu_held, [s[0], -s[1]]));
                }
            }
            self.state.globals.albhed_read.frame();
            return;
        }
        // A requested menu opens at the start of the next frame and holds the scripts until the host closes it.
        if let Some(m) = self.state.menu.as_mut().filter(|_| !battle_ended) {
            if !m.open {
                m.open = true;
                self.state.menu_result = 0;
                // TkMenuStart → 8a9ca0 → 8655e0: the field state byte 3 while the menu is up.
                self.state.effects.request = 3;
                // 8655e0: the guide map's display off (919d70(0)).
                if self.state.guide_map.is_some() {
                    self.state.globals.guide_map.set_display(false);
                }
                self.state.menu_was_open = true;
                // TkMenuStart: the menu's party list for the mode (8a8f40).
                self.state.globals.menu_party =
                    crate::main_menu::PartyList::read_for(&self.vm.memory.global[0], m.mode).list;
            }
            // The menu's loop steps the callback queue too; the results screen takes its frame.
            let results = menu_mode::is_results(m.mode);
            sound::callbacks_step(&mut self.state, &self.vm.memory.script, &self.vm.memory.global[0]);
            // (The main loop's film frame does not run under a menu: no overlay is drawn.)
            self.state.globals.film.quads.clear();
            self.state.globals.title_water.quad = None;
            self.state.globals.screen.frame();
            if results {
                self.results_step(menu_held, menu_pressed);
            } else if self.state.menu.is_some_and(|m| menu_mode::kind(m.mode) == menu_mode::LESSON) {
                self.lesson_step(menu_held, menu_pressed);
                self.sync_menu_party();
            } else if self.state.menu.is_some_and(|m| menu_mode::kind(m.mode) == menu_mode::HELP) {
                self.help_step(menu_held, menu_pressed);
            } else if self
                .state
                .menu
                .is_some_and(|m| m.mode == menu_mode::MAIN || menu_mode::is_module_alone(m.mode))
            {
                self.main_menu_step(menu_held, menu_pressed);
                self.sync_menu_party();
            } else if self
                .state
                .menu
                .is_some_and(|m| matches!(menu_mode::kind(m.mode), menu_mode::SAVE | menu_mode::LOAD))
            {
                let s = self.state.input.stick;
                if self.state.menu_pads.len() < 256 {
                    self.state.menu_pads.push((menu_held, [s[0], -s[1]]));
                }
            }
            return;
        }
        // 82d070 / 820750: Triangle (the pad's new presses) asks for the main menu.
        if window_pad.0 & TRIANGLE != 0 {
            self.state.main_menu_asked = true;
        }
        // The effect loader's tick comes early in the game's frame, before the event step.
        effects::frame_start(&mut self.state);
        // The event step's page switch, before the shapes and the scripts; the pad words: the
        // buttons let go since last frame.
        self.state.apply_page_switch();
        {
            let held = held_word(&self.state);
            self.state.pad_released = (self.state.pad_prev_held ^ held) & self.state.pad_prev_held;
            self.state.pad_prev_held = held;
            let stick = self.state.input.stick;
            self.state.pad.refresh(held, stick);
        }
        self.state.control_player();
        self.state.begin_talk();
        self.state.talk_begin();
        // The shapes step twice before the scripts run, then the vibration channels.
        for _ in 0..2 {
            self.state.shapes.step(&self.vm.memory);
        }
        self.state.vibration.frame();
        // AtelCtrl: Start asks for the pause when the field lets the player act.
        {
            let header = |at: usize| i32::from(self.vm.script.header_u16(at).unwrap_or(0));
            let gates = pause::Gates {
                pressed: pad_word_of(&self.state.input),
                held: held_word_of(&self.state.input),
                battle: self.state.battle.is_some(),
                effect_idle: self
                    .state
                    .battle_state
                    .as_ref()
                    .is_none_or(|b| b.globals.event_effect_state == 0),
                full_workers: header(0x36) - header(0x1c) - header(0x16) - header(0x14) != 0,
                not_loading: true,
            };
            pause::ctrl(&mut self.state, gates);
        }
        // The positional sounds: the listeners, the fade level, every slot.
        {
            let st = &mut self.state;
            let player = st.player.and_then(|p| st.workers.list.get(p)).map(crate::workers::Worker::position);
            st.pos_sounds.listen(st.cam_view, player);
            let scene = st.scene.unwrap_or(0);
            let image = &self.vm.memory.global[0];
            let story = image.get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            st.pos_sounds.frame(&self.vm.memory, &st.workers, scene, story, &mut st.sound);
        }
        // 8682f0: the event's positional sounds and the under-water switch.
        water::frame(&mut self.state, &mut self.vm.memory);
        let before = self.state.player.and_then(|p| self.state.actors.get(p)).map(|a| a.pos);
        // The block's press check before its workers (a press while a window waits sets the advance bit).
        let pressed = pad_word_of(&self.state.input);
        msg_to::press(&mut self.state, pressed);
        let initialising = self.vm.phase == aerugo_script::vm::Phase::Init;
        guide_map::before_frame(&mut self.state);
        self.vm.frame(&mut self.natives.host(&mut self.state));
        // The scene's render after the event's first step sets the map up.
        if std::mem::take(&mut self.state.map_setup_pending) {
            self.state.map_setup();
        }
        // 8677a0's end ("EVENT START"): every worker's setup has run — the state's bit 8 says so, and the play word
        // takes bit 0x10 (the pause and the main menu wait for both).
        if initialising && self.vm.phase == aerugo_script::vm::Phase::Running {
            self.state.workers.sys.state |= crate::workers::state::COUNT_FRAMES;
            self.state.workers.sys.play |= crate::workers::play::SAVE_CHECKED;
        }
        // After the workers the callback queue's head takes its step (867740).
        sound::callbacks_step(&mut self.state, &self.vm.memory.script, &self.vm.memory.global[0]);
        // After the block the windows' states follow their frames; then the message module's frame.
        msg_to::status(&mut self.state);
        let held = held_word(&self.state);
        msg_to::step(&mut self.state, held, &self.vm.memory.global[0]);
        // The event system counts the frames it runs once its setup is over.
        if self.vm.phase == aerugo_script::vm::Phase::Running {
            self.state.workers.sys.frames = self.state.workers.sys.frames.wrapping_add(1);
        }
        self.state.player_start = self.state.player.and_then(|p| self.state.actors.get(p)).map(|a| a.pos);
        // The running effect's update (op_effect_run_after(0)): after the scripts and the messages, before the camera
        // and the characters (the main loop 820ae0).
        effects::frame_after_scripts(&mut self.state);
        // The background layers step after the scripts, before the characters.
        {
            let st = &mut self.state;
            // The scene's camera, then its shakes and layers.
            let cam = &st.cam;
            let seen = st.pre_bg.engine_view(|o| cam.f32(crate::event_camera::SCREENS + o));
            if let Some((view, offset)) = seen {
                st.cam.scene_view = Some(view);
                st.cam.set_screen_offset(offset);
                st.cam_view = Some(view.view);
                st.cam_screen = Some(view.screen);
            }
            // The film camera (76edc0, the main loop's, before the camera's step).
            movie_camera_frame(st);
            st.pre_bg.frame(&mut st.crt_rand, crate::traced_tables::sine(), st.map_id, st.language_type);
            // The background's objects: the stadium's special shot.
            blitz_shot::frame(st);
            ship_spray::frame(st, &self.vm.memory.global[0]);
            airship_sea::frame(st, &self.vm.memory.global[0]);
            if let Some(t) = &mut st.layer_animations {
                let scene = st.pre_bg.current;
                for (i, l) in st.pre_bg.remaster.iter().enumerate() {
                    t.set_layer(scene, i, l.auto, l.frame);
                }
                t.update(1.0 / 30.0);
            }
        }
        // The film mode's frame (8223a0: after the scene's draw, before the screen channels' step).
        let story =
            self.vm.memory.global[0].get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        film::frame(&mut self.state, story);
        title_water::frame(&mut self.state);
        self.state.update();
        self.state.cloth_step(&self.vm.memory.global[0]);
        self.state.point_light_bodies();
        self.state.map_animations();
        // (The frame's render: what the Distortion does with it.)
        self.state.distortion.render();
        if self.tick.is_multiple_of(100) && self.state.distortion.on {
            let d = &self.state.distortion;
            log::debug!(
                "wave: shown {:?}, flags {}, strength {}, surface {}, wave {:?}, rgb {:?}, point 40 {:?}",
                d.shown,
                d.flags,
                d.start,
                d.surface_height,
                d.wave,
                d.rgb,
                d.grid[40]
            );
        }
        // The draw phase: the shapes' draw first works out the camera's water state (872c90); the map's effects,
        // then the running effect's draw and its frame callback.
        water::update_status(&mut self.state, &mut self.vm.memory.global[0]);
        self.draw_map_effects();
        effects::frame_draw(&mut self.state);
        // (The breaking screen of a battle's transition has its picture of the field.)
        let held = self.state.transition_hold.saturating_sub(1);
        self.state.transition_hold = if self.state.et.broken_screen.active { 0 } else { held };
        self.state.point_lights.flicker(1.0 / 30.0);
        let three_d = !pre_bg::cropped(self.state.rules(), self.state.map_id, self.map_model.is_some());
        guide_map::frame(&mut self.state, &mut self.vm.memory.global[0], three_d);
        // The message draw's effects on the reveal (late in the frame).
        msg_to::draw_pass(&mut self.state, &self.vm.memory.global[0]);
        self.walk_encounters(before);
        // BlurEffectEx's update (6c4e00), before the frame's draw.
        let lines = self.state.et.radial_lines.on;
        self.state.et.radial_blur.update(lines);
        self.tick += 1;
        // The next frame's map change check (it comes before that frame's scripts; nothing runs in between).
        if let Some(next) = map_change::frame(&mut self.state, &self.vm.memory.global[0]) {
            self.state.next_loading_screen = next.loading_screen;
            self.state.jump = Some((next.map, next.entrance));
        }
        // The main loop's menu request at its frame's end (820750), then PhyreScene's update runs the pause
        // (8ab340).
        let battle = self.state.battle.is_some();
        pause::take_request(&mut self.state, battle);
        if self.state.pause.asked {
            pause::frame(&mut self.state, window_pad.0 & pause::START != 0);
        }
    }

    /// The character engine's step in a battle (Ch_Anim 832e10): after the effects and the camera, as the main loop
    /// 820ae0 has it (so a motion's end is seen by the next frame's scripts and effects, not by this frame's effects).
    fn battle_characters_step(&mut self) {
        let Some(battle) = self.state.battle_state.as_mut() else { return };
        std::mem::swap(&mut battle.random, &mut self.state.rng_streams);
        // The character engine's step (Ch_Anim): the bodies' engine passes (velocity, ground, push,
        // height), then their motions play on and fire their events.
        let event = self.state.scene.unwrap_or(0);
        let mut remap = [0u32; 64];
        for (k, v) in self.state.engine.id_vars.iter().take(64).enumerate() {
            remap[k] = *v as u32;
        }
        let level = self.state.water_level;
        if self.state.chr_globals.second_water_height < level {
            self.state.chr_globals.second_water_height = level;
        }
        battle_bodies_step(
            battle,
            self.state.walk_mesh.as_ref(),
            level,
            self.state.chr_globals.second_water_height,
            event,
            &remap,
        );
        let mut random = std::mem::take(&mut battle.random);
        let (rigs, optpos, scales, crt, faces) = (
            &self.state.model_rigs,
            &self.state.model_optpos,
            &self.state.model_motion_scales,
            &mut self.state.crt_rand,
            &self.state.model_faces,
        );
        let focus = self.state.camera.focus;
        crate::battle::bodies::frame(battle, &mut random, &mut self.vm.memory.global[0], &mut |bodies| {
            battle_bodies_batch(bodies, rigs, optpos, scales, focus, crt, faces)
        });
        battle.random = random;
        for (slot, id) in std::mem::take(&mut battle.motion_sounds) {
            let Some(body) = battle.bodies.slots.get_mut(slot).and_then(Option::as_mut) else {
                continue;
            };
            let own = self.state.footsteps.motion_sound(&mut self.state.sound, &mut body.chr, id);
            // Ch_EffectOutWalk: the record's own sound, while it is shown.
            if let Some(n) = own {
                crate::battle::sounds::motion_play(battle, slot, n);
            }
        }
        // The bodies' cloth (the draw's set-up and the cloth job, after the batch).
        let env = crate::chr::cloth::Env {
            scene: u32::from(event),
            story: self.vm.memory.global[0].get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
            battle: true,
            magic: battle.magic_file.unwrap_or(-1),
            wind: self.state.engine.cloth_wind.unwrap_or([f32::from_bits(0x3c23_d70a), 0.0, 0.0]),
        };
        for body in battle.bodies.slots.iter_mut().flatten() {
            let data = self.state.model_cloth.get(&body.model).cloned().flatten();
            let (Some(data), Some(frame)) = (data, body.frame.as_ref()) else {
                body.cloth = None;
                body.cloth_draw = None;
                continue;
            };
            let chr = &mut body.chr;
            let state = body.cloth.get_or_insert_with(|| {
                crate::chr::cloth::ClothState::new(chr, &data.model, Some(&data.triangles))
            });
            if std::mem::take(&mut body.cloth_reset) {
                state.reset(&mut body.chr, &data.model);
            }
            let draw = data.frame(state, &mut body.chr, &frame.world, &frame.elems, &env);
            body.cloth_draw = Some(std::sync::Arc::new(draw));
        }
        std::mem::swap(&mut battle.random, &mut self.state.rng_streams);
    }

    /// Stop the playing movie (the player skipped it); scripts waiting for its end go on.
    /// Aerugo's own: the movie goes to its end at once, as if it had played through (scripts that count its frames
    /// with b003 see its last one; one that keeps its last picture goes on showing it).
    pub fn skip_movie(&mut self) {
        if let Some(m) = self.state.movie.as_mut().filter(|m| m.playing) {
            if let Some(f) = m.frames {
                m.elapsed = f;
            }
            m.playing = m.holds_last;
        }
    }

    /// Random encounters: the player's walk this tick, when the area allows them (save image byte 0x13 bits 1–2,
    /// the area id at 4 or the one scripts set, the group at 0x10) and the event counts the walk (AtelUpdateBattleStatus
    /// 871bc0: the play word's bit 0, which 00aa sets and every event starts with, and no main menu opened this
    /// frame).
    fn walk_encounters(&mut self, before: Option<[f32; 3]>) {
        use crate::workers::{holds, play};
        if self.vm.memory.global[0].len() < 0x14 {
            return;
        }
        let area_id = self.encounter_area_id();
        let s = &mut self.state;
        let image = &self.vm.memory.global[0];
        if s.battle.is_some()
            || s.encounters_off
            || s.workers.sys.play & play::COUNT_DISTANCE == 0
            || s.workers.sys.play & play::MENU_OPENED != 0
            || !s.user_control
            // (871bc0: none while a system window, a battle's set-up or its return holds the block.)
            || s.workers.sys.holds & (holds::BATTLE_END | holds::SYSTEM_WINDOW | holds::BATTLE_MUSIC) != 0
            || image[0x13] & 6 == 0
        {
            return;
        }
        let (Some(table), Some(before), Some(after)) =
            (s.encounters.clone(), before, s.player.and_then(|p| s.actors.get(p)).map(|a| a.pos))
        else {
            return;
        };
        let Some(area) = table.area(area_id) else { return };
        let distance = before.iter().zip(after).map(|(a, b)| (b - a) * (b - a)).sum::<f32>().sqrt();
        // The Encounter feature (MsBattleInitAtEvent 780d10): none, the normal rolls, ten times the distance.
        let distance = match s.specials.encounter {
            0 => return,
            2 => distance * 10.0,
            _ => distance,
        };
        let random = &mut s.rng_streams;
        if let Some(b) = s
            .encounter_counters
            .walk(&table, area, usize::from(image[0x10]), distance, |k| random.next(usize::from(k)))
        {
            s.battle_flag = 0;
            s.battle = Some((b, false));
        }
    }

    /// The battle the scripts are waiting on, once started.
    pub fn running_battle(&self) -> Option<crate::encounter::Battle> {
        self.state.battle.filter(|b| b.1).map(|b| b.0)
    }

    /// The name of a battle's scene ("area name" and formation, as the battle files are named).
    pub fn battle_name(&self, b: &crate::encounter::Battle) -> String {
        let area =
            self.state.encounters.as_ref().and_then(|t| t.areas.get(b.area)).map_or("?", |a| a.name.as_str());
        format!("{area}_{:02}", b.formation_id)
    }

    /// Set the running battle up (read step 10 on: its scripts, then its reads at once), with what of the steps
    /// before is still to do (a host's own set-up). Once per battle.
    pub fn set_up_battle(&mut self, vfs: &Vfs) -> Result<(), String> {
        if self.running_battle().is_none()
            || self.state.battle_state.is_some()
            || self.state.transition_hold > 0
        {
            return Ok(());
        }
        if self.state.battle_read.is_none() {
            self.battle_records(vfs)?;
            self.state.load_battle_map();
        }
        let Some((mut battle, system)) = self.state.battle_read.take() else { return Ok(()) };
        // The machine over system_01 and the battle's file; its set-up pass, then the entries the read steps ask
        // for (0x18 at step 10, 0x75 at 0xc, 0x76 at 0xf, 0x7c as the battle starts).
        let mut scripts = crate::battle::scripts::BattleScripts::new(system);
        scripts.machine = Some(crate::battle::scripts::machine(&scripts, &battle)?);
        battle.request_tables = Some(crate::battle::scripts::request_tables(&scripts));
        battle.summon_variant = self.state.summon_variant;
        battle.map_id = self.state.map_id;
        crate::battle::scripts::bind_slots(&scripts, &mut battle);
        battle.camera_worker = crate::battle::scripts::camera_worker(&scripts);
        std::mem::swap(&mut battle.cam, &mut self.state.cam);
        crate::battle::scripts::chr_init_cameras(&scripts, &mut battle);
        let globals = &mut self.vm.memory.global;
        crate::battle::scripts::run_frame(&mut scripts, &mut battle, globals);
        if self.state.battle_map.is_some() {
            self.state.battle_map_setup(&mut battle.field_calls);
        }
        // Its transition's bind; a boss's (above water) holds the battle's start for its 90 frames since it began.
        if let Some(t) = self.state.transition.take() {
            battle.globals.encounter_effect = t.id;
            if t.effect == 1 {
                let gone = self.state.around_battle.frames.saturating_sub(1).min(0x59) as u8;
                battle.globals.start_wait = 0x5a - gone;
            }
        }
        self.battle_read_steps(&mut scripts, &mut battle);
        std::mem::swap(&mut battle.cam, &mut self.state.cam);
        // op_ovl_effect_init (7fcdd0): every effect sequence cued so far stopped and forgotten.
        sound::effect_banks_free(&mut self.state, 0xffff);
        self.state.et.battle_effect_init();
        self.state.battle_state = Some(battle);
        self.state.battle_scripts = Some(Box::new(scripts));
        self.state.around_battle.read = battle_tasks::Read::None;
        Ok(())
    }

    /// Read step 7 (783e20) with the battle's files in: the battle's records, and the event let go for it.
    fn battle_records(&mut self, vfs: &Vfs) -> Result<(), String> {
        let b = self.running_battle().ok_or("no battle")?;
        let encounters = self.state.encounters.clone().ok_or("no encounter table")?;
        let tables = self.state.battle_tables.clone().ok_or("the battle kernel tables are not loaded")?;
        let files = FileTable::load(vfs).ok_or("no battle file table")?;
        let encounter =
            crate::battle::Encounter::new(&encounters, b).ok_or("the battle's area is not in the table")?;
        // Step 8: the battle's map (the encounter group's word) when it is not the field's.
        let battle_map = encounters
            .areas
            .get(b.area)
            .and_then(|a| a.groups.get(b.group))
            .map(|g| g.map)
            .filter(|&m| Some(m) != self.map_number().and_then(|n| u16::try_from(n).ok()));
        self.state.battle_map_number = battle_map;
        self.state.battle_map = battle_map.and_then(|m| match map_paths_by_number(vfs, &files, m) {
            (Some(model), layers) => Some((model, layers)),
            _ => {
                log::error!("GAP: the battle's map {m} has no HD map in the file table");
                None
            }
        });
        self.state.engine.id_set = 1;
        let inputs = crate::battle::setup::Inputs { vfs, files: &files, tables: &tables };
        let save = &mut self.vm.memory.global[0];
        let mut battle = crate::battle::setup::start(&inputs, encounter, save, &mut self.state.rng_streams)?;
        battle.tables = Some(tables.clone());
        battle.language_type = self.state.language_type;
        battle.event = self.state.scene;
        battle.globals.return_mode = self.state.workers.sys.battle_return_params[0] as u32;
        battle.encounters = self.state.encounters.clone();
        battle.item_tables = self.state.items.clone();
        (battle.magic_stop_count, battle.magic_coin) = (self.state.magic.stop_count, self.state.magic.coin);
        // system_01 (battle file 1).
        let path = files.path(crate::battle::BATTLE_SET, 1).ok_or("system_01 is not in the file table")?;
        let system = vfs.read(&path).map_err(|e| format!("{path}: {e}"))?;
        let system = crate::battle::ChunkFile::parse(system).ok_or("system_01 is not a chunk file")?;
        // The field's bodies the battle takes over, then the event let go (7824e0, 865dc0).
        {
            use crate::battle::records::{self as r, Fields};
            let slots: Vec<Option<u32>> = (0..r::FULL_SLOTS)
                .map(|s| battle.records.get(s))
                .map(|rec| (rec.u8_at(r::IN_BATTLE) != 0).then(|| rec.u32_at(r::MODEL)))
                .collect();
            self.state.bodies_to_battle(&slots);
        }
        self.state.event_removed_for_battle();
        self.state.battle_read = Some((Box::new(battle), system));
        Ok(())
    }

    /// MsBattleExe's transition (MsEtEffectEncount): its effect of et_ffx.bin under a bind of its own
    /// (MsSetWeaponEffectAttribute's kind 10). The battle's set-up waits until a breaking screen has its picture of
    /// the field.
    fn battle_transition(&mut self) {
        let under_water = self.vm.memory.global[0].get(0xd7).is_some_and(|&w| w != 0);
        let Some((effect, sound)) = transition_of(self.state.battle_flag, under_water) else { return };
        effects::et_boot(&mut self.state);
        let id = crate::et::status::effect_attribute(self.state.transitions, 10, 0);
        self.state.transitions = self.state.transitions.wrapping_add(1);
        let file = self.state.et.ffx;
        self.state.et.unit_from_file(file, 0, effect + 8, id, None);
        log::debug!("battle transition {effect} (flag {})", self.state.battle_flag);
        // (MsRegSEplay2(0xff, …): on no record, so in the middle at full volume.)
        if sound != 0 {
            let play = crate::battle::sounds::SoundCall::Play {
                sound: (sound | 0x8000_0000) as i32,
                pan: 0x3f,
                volume: 0x7f,
            };
            sound::battle_sound(&mut self.state, play);
        }
        self.state.transition = Some(Transition { effect, id });
        self.state.transition_hold = if matches!(effect, 0 | 2) { 8 } else { 0 };
    }

    /// MsBattleExe's read steps from 10 (783020) as the read cue (MsBtlReadCueManage) loads at once: step 10's
    /// event 0x18 and motion 0x3f of the party on the field; step 0xb the party's chr data and bodies (process 1,
    /// MsBtlChrRegist); step 0xc event 0x75; step 0xe the monsters' chr data and motion files (process 3,
    /// MsBtlReadMonsterProcess); step 0xf event 0x76; step 0x13 the party's motion files (process 2,
    /// MsBtlReadPlayerProcess); then event 0x7c. Step 0xb also reads and registers the party's weapons
    /// (MsBtlReadCueRegistWeapon).
    fn battle_read_steps(
        &mut self,
        scripts: &mut crate::battle::scripts::BattleScripts,
        battle: &mut crate::battle::Battle,
    ) {
        use crate::battle::records::{self as r, Fields};
        let event =
            |scripts: &mut crate::battle::scripts::BattleScripts, battle: &crate::battle::Battle, e| {
                if crate::battle::scripts::request(scripts, battle, 0, None, e).is_none() {
                    log::trace!("battle entry {e:#x}: no script has it");
                }
            };
        event(scripts, battle, 0x18);
        for slot in 0..r::PARTY_SLOTS {
            if battle.records.get(slot).u8_at(r::ACTIVE) != 0 {
                let globals = &mut self.vm.memory.global;
                crate::battle::bodies::request_motion(
                    scripts, battle, globals, slot as u8, 0x3f, false, 0, 1,
                );
            } else {
                // MsSetChrVisibleAppear.
                crate::battle::natives::set_visible(battle, slot, 1, 0);
            }
        }
        // Step 0xb.
        for slot in 0..r::PARTY_SLOTS {
            if battle.records.get(slot).u8_at(r::ACTIVE) != 0 {
                let model = battle.records.get(slot).u32_at(r::MODEL) as u16;
                let data = self.battle_model_data(model);
                crate::battle::bodies::register(battle, slot, model, data);
            }
        }
        for slot in 0..r::PARTY_SLOTS {
            if battle.records.get(slot).u8_at(r::ACTIVE) != 0 {
                crate::battle::bodies::cue_weapons(battle, &self.vm.memory.global[0], slot, 3);
            }
        }
        let entries = std::mem::take(&mut battle.read_cue);
        self.battle_read_entries(scripts, battle, entries);
        event(scripts, battle, 0x75);
        // Step 0x12: the weapons' data files of everyone on the field.
        for slot in 0..0x12 {
            if battle.records.get(slot).u8_at(r::PRESENT) != 0 {
                self.battle_weapon_data(battle, slot);
            }
        }
        // Step 0xe.
        battle.monster_numbers = [0; 3];
        for slot in r::FIRST_MONSTER..r::FIRST_MONSTER + r::MONSTERS {
            let rec = battle.records.get(slot);
            if rec.u16_at(r::CHARACTER) == 0xffff || rec.u8_at(r::PRESENT) == 0 {
                continue;
            }
            let (model, motions) = (rec.u32_at(r::MODEL) as u16, rec.u32_at(r::BATTLE_MODEL) as u16);
            let data = self.battle_model_data(model);
            self.battle_motion_file(battle, slot, motions);
            let globals = &mut self.vm.memory.global;
            crate::battle::bodies::read_monster(scripts, battle, globals, slot as u8, Some((model, data)));
        }
        event(scripts, battle, 0x76);
        // Step 0x13.
        for slot in 0..r::PARTY_SLOTS {
            if battle.records.get(slot).u8_at(r::ACTIVE) != 0 {
                let motions = battle.records.get(slot).u32_at(r::BATTLE_MODEL) as u16;
                self.battle_motion_file(battle, slot, motions);
                let globals = &mut self.vm.memory.global;
                crate::battle::bodies::read_player(scripts, battle, globals, slot as u8, 2, None);
            }
        }
        // Step 0x16: the battle runs once the transition lets it.
        if battle.globals.start_wait > 0 {
            battle.globals.end_state = crate::battle::end_flow::phase::STARTING;
        } else {
            crate::battle::end_flow::started(scripts, battle, &mut self.vm.memory.global);
        }
    }

    /// MsBtlReadCueManage (7ad190) with the reads at once: each entry's read (0 the chr data unless the slot has
    /// a body; 2 the motion file when the record reads its own; 3 the weapon's data file), then its
    /// process.
    fn battle_read_cue(&mut self) {
        let entries =
            self.state.battle_state.as_mut().map(|b| std::mem::take(&mut b.read_cue)).unwrap_or_default();
        if entries.is_empty() {
            return;
        }
        let (Some(mut scripts), Some(mut battle)) =
            (self.state.battle_scripts.take(), self.state.battle_state.take())
        else {
            return;
        };
        self.battle_read_entries(&mut scripts, &mut battle, entries);
        self.state.battle_scripts = Some(scripts);
        self.state.battle_state = Some(battle);
    }

    fn battle_read_entries(
        &mut self,
        scripts: &mut crate::battle::scripts::BattleScripts,
        battle: &mut crate::battle::Battle,
        entries: Vec<crate::battle::ReadCueEntry>,
    ) {
        use crate::battle::records::Fields;
        let mut entries = std::collections::VecDeque::from(entries);
        let mut loaded: Option<(u16, crate::battle::bodies::ModelData)> = None;
        while let Some(e) = entries.pop_front() {
            let slot = usize::from(e.slot);
            match e.kind {
                // (MsBtlReadCueRegistWeapon where the save was not at hand: its entries come next.)
                crate::battle::ReadCueEntry::WEAPONS => {
                    let save = &self.vm.memory.global[0];
                    crate::battle::bodies::cue_weapons(battle, save, slot, u32::from(e.other));
                    for w in std::mem::take(&mut battle.read_cue).into_iter().rev() {
                        entries.push_front(w);
                    }
                    continue;
                }
                0 if battle.bodies.get(slot).is_none() => {
                    loaded = Some((e.file, self.battle_model_data(e.file)))
                }
                2 => self.battle_motion_file(battle, slot, e.file),
                3 => self.battle_weapon_data(battle, slot),
                _ => {}
            }
            let globals = &mut self.vm.memory.global;
            match e.process {
                1 => {
                    let model = battle.records.get(slot).u32_at(crate::battle::records::MODEL) as u16;
                    let data = loaded.take().filter(|(m, _)| *m == model).map(|(_, d)| d);
                    if let Some(d) = data {
                        crate::battle::bodies::register(battle, slot, model, d);
                    }
                    crate::battle::display::status_display(battle, slot);
                }
                2 | 6 | 8 | 10 => {
                    let body = loaded.take();
                    crate::battle::bodies::read_player(scripts, battle, globals, e.slot, e.process, body);
                }
                3 | 7 => {
                    let body = loaded.take();
                    crate::battle::bodies::read_monster(scripts, battle, globals, e.slot, body);
                }
                4 | 5 => {
                    // MsBtlWeaponRegist(the owner, its +0xdfd, the piece), +0xdfd cleared.
                    let owner = usize::from(e.other);
                    let keep = battle.records.get(owner).u8_at(0xdfd) != 0;
                    crate::battle::bodies::register_weapon(
                        battle,
                        &globals[0],
                        owner,
                        keep,
                        usize::from(e.process - 4),
                        loaded.take(),
                    );
                    battle.records.get_mut(owner).set_u8(0xdfd, 0);
                }
                _ => {}
            }
        }
    }

    /// chr_data_read for the battle: the model's joints, motion lists and joint relations.
    /// The effect loader's tick for the battle: each effect file asked for is read and its program made (when
    /// its driver is ported).
    fn battle_effect_loads(&mut self) {
        let loads =
            self.state.battle_state.as_mut().map(|b| std::mem::take(&mut b.effect_loads)).unwrap_or_default();
        for (slot, magic) in loads {
            let program = battle_effects::load(&self.state, magic);
            if let Some(b) = self.state.battle_state.as_mut() {
                crate::battle::effects::file_loaded(b, slot, magic, program);
            }
        }
    }

    /// The draw phase's start, in the field and in battle: the frame's effect geometry begins with the map's
    /// effects (while they are on and the map is shown).
    fn draw_map_effects(&mut self) {
        // (A new list each step: a snapshot of the step before keeps the old one by its handle.)
        self.state.vfx = Default::default();
        self.state.vfx_alpha_scale = 256.0;
        // (UpdateTextureVideo comes early in the main loop: the screens are the sorted list's first entries.)
        let screens = self.state.texture_video_screens();
        std::sync::Arc::make_mut(&mut self.state.vfx).extend(screens);
        map_fx::frame_draw(&mut self.state);
    }

    /// The battle's program calls and op_effect_run_after(`phase`), with the engine around them.
    fn battle_programs(&mut self, phase: battle_effects::Phase) {
        if self.state.battle_state.is_none() || self.state.battle_scripts.is_none() {
            return;
        }
        let (Some(mut battle), Some(mut scripts)) =
            (self.state.battle_state.take(), self.state.battle_scripts.take())
        else {
            return;
        };
        {
            let mut e = battle_effects::BattleEngine {
                st: &mut self.state,
                b: &mut battle,
                scripts: &mut scripts,
                globals: &mut self.vm.memory.global,
                battle_holds_cam: phase == battle_effects::Phase::Run,
            };
            battle_effects::programs(&mut e, phase);
        }
        self.state.battle_state = Some(battle);
        self.state.battle_scripts = Some(scripts);
    }

    /// MsCDreadWeapon: a slot's weapon data file (the party's by the model of the weapon it holds, the others' their
    /// own): its sounds. its effect (the third part).
    fn battle_weapon_data(&mut self, battle: &mut crate::battle::Battle, slot: usize) {
        use crate::battle::records::Fields;
        if battle.records.get(slot).u8_at(crate::battle::records::OWN_FILE) == 0 {
            return;
        }
        let (set, index) = if slot < 7 {
            let id = battle.records.get(slot).u8_at(0x592);
            let Some(weapon) = crate::battle::setup::equipment(&self.vm.memory.global[0], id) else { return };
            let model = usize::from(weapon.u8_at(0xc));
            (0x28, (model - model / 10 * 2).checked_sub(1))
        } else {
            (0x2b, Some(slot - 7))
        };
        let Some(vfs) = self.state.vfs.clone() else { return };
        let data = FileTable::load(&vfs)
            .zip(index)
            .and_then(|(files, i)| files.path(set, i))
            .and_then(|p| vfs.read(&p).ok())
            .and_then(crate::battle::ChunkFile::parse);
        let Some(data) = data else {
            log::error!(
                "GAP: battle slot {slot:#x}'s weapon data file (set {set:#x}, {index:?}) is not there"
            );
            return;
        };
        if data.has_chunk(1) && battle.records.get(slot).u32_at(0x4c) == 0 {
            let effect = data.chunk(1).to_vec();
            let rec = battle.records.get_mut(slot);
            rec.set_u32(0x4c, 1);
            rec.set_u8(0x35, 1);
            battle.et_calls.push(crate::et::status::EtCall::WeaponInit {
                slot: slot as u8,
                data: std::sync::Arc::new(effect),
            });
        }
        crate::battle::sounds::register_data(battle, slot, data.chunk(0));
    }

    fn battle_model_data(&mut self, model: u16) -> crate::battle::bodies::ModelData {
        self.state.battle_model_data(model)
    }

    /// The read cue's motion file (kind 2): `resident<set>.mgrp` of the battle model, read when the record reads
    /// its own file (+0x11) and bound (836870); the battle's bodies play from the engine's groups.
    fn battle_motion_file(&mut self, battle: &mut crate::battle::Battle, slot: usize, model: u16) {
        use crate::battle::records::{self as r, Fields};
        let rec = battle.records.get(slot);
        if model != 0 && rec.u8_at(r::OWN_FILE) != 0 {
            let set = rec.u8_at(r::MOTION_SET) as i8;
            self.state.read_motion_file((0, u16::from(set as u8), model));
        }
        battle.bodies.groups = self.state.motion_groups.clone();
    }

    /// The running battle's records once set up.
    pub fn battle_state(&self) -> Option<&crate::battle::Battle> {
        self.state.battle_state.as_deref()
    }

    /// How the battle stands (7928d0): 0 it goes on, 1 the party is gone, 3 none of it on the field, 4 / 2
    /// the monsters are gone.
    pub fn battle_outcome(&self) -> u8 {
        self.state.battle_state.as_ref().map_or(0, |b| b.commands.outcome)
    }

    /// The battle is over and written back to the save (its outcome); the host ends it.
    pub fn battle_finished(&self) -> Option<u8> {
        self.state.battle_state.as_ref().and_then(|b| b.finished)
    }

    /// The character waiting for the player's command, if any.
    pub fn battle_awaits_command(&self) -> Option<u8> {
        self.state.battle_state.as_ref().and_then(|b| b.commands.awaiting_input)
    }

    /// An overdrive's input window open (the slot and the technique's input kind, kernel +0x58): the command
    /// waits for its result (the window itself runs in the battle's frame on the pad; see
    /// [`Event::battle_limit_window`]).
    pub fn battle_overdrive_window(&self) -> Option<(u8, u8)> {
        self.state.battle_state.as_ref().and_then(|b| b.commands.overdrive_window)
    }

    /// The open overdrive window's state (for drawing it).
    pub fn battle_limit_window(&self) -> Option<&crate::battle::limit_windows::Window> {
        self.state.battle_state.as_ref().and_then(|b| b.commands.limit_window.as_ref())
    }

    /// The overdrive window's result given directly, closing the window (7b0470): the count (0 failed; Fury's spells cast), and the timed bonus's
    /// gained and base values.
    pub fn battle_overdrive_result(&mut self, count: i32, gained: f32, base: f32) {
        if let Some(b) = self.state.battle_state.as_mut() {
            crate::battle::overdrive::window_result(b, count, gained, base);
        }
    }

    /// Whether a record's overdrive gauge is full.
    pub fn battle_overdrive_full(&self, slot: usize) -> bool {
        use crate::battle::records::{self as r, Fields};
        self.battle_state().is_some_and(|b| {
            let rec = b.records.get(slot);
            rec.u8_at(r::OVERDRIVE_MAX) != 0 && rec.u8_at(r::OVERDRIVE) >= rec.u8_at(r::OVERDRIVE_MAX)
        })
    }

    /// The player's command for the waiting character (what the battle menu returns).
    /// `command` is the menu entry and what its window chose (0xff for an entry with none).
    pub fn battle_command(&mut self, command: [u16; 2], targets: u32) {
        self.battle_command_with_gil(command, targets, 0);
    }

    /// The same with the gil the menu asked for (Bribe, Spare Change: 792d60's amount).
    pub fn battle_command_with_gil(&mut self, command: [u16; 2], targets: u32, gil: i32) {
        if let Some(b) = self.state.battle_state.as_mut() {
            crate::battle::commands::player_command(b, &mut self.vm.memory.global[0], command, targets, gil);
        }
    }

    /// The natives the battle's scripts called that are not ported yet (id, calls).
    /// The battle machine's faults (worker, pc, fault).
    pub fn battle_faults(&self) -> Vec<String> {
        let Some(s) = &self.state.battle_scripts else { return Vec::new() };
        s.machine.as_ref().map_or(Vec::new(), |vm| vm.faults.iter().map(|f| format!("{f:?}")).collect())
    }

    pub fn battle_missing_natives(&self) -> Vec<(u16, u32)> {
        let Some(s) = &self.state.battle_scripts else { return Vec::new() };
        let c = &s.natives.coverage;
        let mut v: Vec<(u16, u32)> =
            c.missing.iter().map(|&id| (id, c.calls.get(&id).copied().unwrap_or(0) as u32)).collect();
        v.sort();
        v
    }

    /// A combatant's battle menus (the command lists): the top menu, the overdrive menu and the side menu. An
    /// entry whose kind (kernel +0x16 bits 3 / 4: the submenu entries, Item, Switch, Weapon, Armor…) opens a
    /// window (+0x17) carries that window's list when it is ported (MsGetSaveWindow), items with how many are held.
    pub fn battle_menus(&self, slot: usize) -> Vec<(&'static str, Vec<crate::battle::MenuEntry>)> {
        use crate::battle::command_lists::{self as lists, List};
        use crate::battle::records::Fields;
        let (Some(b), Some(tables)) = (self.battle_state(), self.state.battle_tables.as_ref()) else {
            return Vec::new();
        };
        let save = &self.vm.memory.global[0];
        let charset = self.state.items.as_ref().map(|t| &t.charset);
        let variant = save.get(crate::items::offset::TEXT_VARIANT).is_some_and(|&v| v & 8 != 0);
        let text = |t: &aerugo_formats::KernelTable, id: u32| -> String {
            let (Some(rec), Some(c)) = (t.record(id), charset) else { return String::new() };
            t.text(&rec, 0).map(|raw| aerugo_formats::text::decode_display(raw, c)).unwrap_or_default()
        };
        let name = |id: u16| -> String {
            let n = u32::from(id & 0xfff);
            match id >> 12 {
                2 => text(&tables.items, n),
                3 => text(&tables.command, n),
                4 => text(&tables.monster_magic1, n),
                6 => text(&tables.monster_magic2, n),
                5 => {
                    let at = crate::items::offset::EQUIPMENT
                        + usize::from(id & 0xfff) * crate::items::EQUIPMENT_SIZE;
                    match (self.state.items.as_ref(), save.get(at..at + crate::items::EQUIPMENT_SIZE)) {
                        (Some(t), Some(e)) => t.equipment_name(e.u16_at(0), e[4], variant),
                        _ => String::new(),
                    }
                }
                _ => String::new(),
            }
        };
        let record_name = |slot: usize| -> String {
            use crate::battle::records as r;
            let rec = b.records.get(slot);
            let raw = &rec[r::NAME..r::NAME + 0x28];
            let raw = &raw[..raw.iter().position(|&c| c == 0).unwrap_or(raw.len())];
            charset.map_or_else(String::new, |c| aerugo_formats::text::decode_display(raw, c))
        };
        let entries = |list: List| -> Vec<crate::battle::MenuEntry> {
            b.command_lists
                .commands(slot, list)
                .into_iter()
                .map(|id| {
                    let k = (id >> 12 == 3)
                        .then(|| crate::battle::kernel_record(&tables.command, u32::from(id & 0xfff)))
                        .flatten();
                    let window =
                        k.and_then(|k| (k.bytes.u8_at(0x16) & 0x18 != 0).then(|| k.bytes.u8_at(0x17)));
                    // MsGetSaveWindow: 6 the Item list, 0x11 the Use list, others the slot's own lists.
                    let ids: Option<Vec<u16>> = match window {
                        Some(6) => Some(b.item_lists.item.clone()),
                        Some(0x11) => Some(b.item_lists.usable.clone()),
                        // MsGetBattleList(10): who can be switched in (by slot).
                        Some(10) => Some(lists::switch_list(b).into_iter().map(u16::from).collect()),
                        // MsGetSaveWindow 5: the aeons in the battle (slot numbers; the Magus Sisters one
                        // entry, 0x30ff, ending the list).
                        Some(5) => {
                            let mut v = Vec::new();
                            for s in 0..crate::battle::records::PARTY_SLOTS {
                                let rec = b.records.get(s);
                                if rec.u8_at(crate::battle::records::IN_BATTLE) == 0
                                    || rec.u8_at(crate::battle::records::ROM_FLAGS) >> 2 & 1 == 0
                                {
                                    continue;
                                }
                                if rec.u8_at(crate::battle::records::ROM_FLAGS) >> 3 & 1 != 0 {
                                    v.push(0x30ff);
                                    break;
                                }
                                v.push(s as u16);
                            }
                            Some(v)
                        }
                        w => w.and_then(lists::window_list).map(|l| b.command_lists.commands(slot, l)),
                    };
                    let listed = ids.is_some();
                    let list = ids
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|&e| e != lists::EMPTY)
                        .map(|e| match (window, e >> 12) {
                            (Some(10), _) | (Some(5), 0) => (e, record_name(usize::from(e))),
                            (_, 2) => (e, format!("{} ×{}", name(e), crate::items::item_count(save, e))),
                            _ => (e, name(e)),
                        })
                        .collect();
                    crate::battle::MenuEntry { id, name: name(id), window, listed, list }
                })
                .collect()
        };
        vec![
            ("Top", entries(lists::TOP)),
            ("Overdrive", entries(lists::OVERDRIVE_MENU)),
            ("Side", entries(lists::SIDE_MENU)),
        ]
    }

    /// Who fights in the set-up battle (the front line, then the formation's monsters).
    pub fn battle_roster(&self) -> Vec<crate::battle::Combatant> {
        use crate::battle::records::{self as r, Fields};
        let Some(b) = self.battle_state() else { return Vec::new() };
        let charset = self.state.items.as_ref().map(|t| &t.charset);
        let slots = b.front_line[..3].iter().filter(|&&s| s != 0xff).map(|&s| usize::from(s)).chain(
            (r::FIRST_MONSTER..r::FIRST_MONSTER + r::MONSTERS)
                .filter(|&s| b.records.get(s).u8_at(r::IN_BATTLE) != 0),
        );
        slots
            .map(|slot| {
                let rec = b.records.get(slot);
                let raw = &rec[r::NAME..r::NAME + 0x28];
                let raw = &raw[..raw.iter().position(|&c| c == 0).unwrap_or(raw.len())];
                crate::battle::Combatant {
                    slot,
                    name: charset.map_or_else(String::new, |c| aerugo_formats::text::decode_display(raw, c)),
                    hp: rec.i32_at(r::HP),
                    max_hp: rec.i32_at(r::MAX_HP),
                    mp: rec.i32_at(r::MP),
                    max_mp: rec.i32_at(r::MAX_MP),
                    wait: rec.u8_at(r::CTB),
                }
            })
            .collect()
    }

    /// End the running battle (won); scripts go on with the next tick.
    pub fn finish_battle(&mut self) {
        if self.state.battle.is_none() {
            return;
        }
        // (MsBtlBridgeBtl2Event, as the battle is let go.)
        self.state.bodies_from_battle();
        // A battle the host ends before its own end (the stand-in window's skip) returns as a won one (2), so
        // the field's side of the end still runs. One that never started has nothing to return from.
        let started = self.state.battle.is_some_and(|(_, started)| started);
        if let Some(result) = self.battle_finished().or(started.then_some(2)) {
            let label = self.state.battle.as_ref().and_then(|(b, _)| {
                let area = self.state.encounters.as_ref()?.areas.get(b.area)?;
                Some((u32::from(area.id) << 16 | u32::from(b.formation_id), b.scripted))
            });
            match label {
                Some((label, scripted)) => self.battle_end(scripted, label, result),
                None => {
                    log::error!("GAP: a battle ended whose area is not in the encounter table: no return")
                }
            }
        }
        self.state.battle_earned = self.state.battle_state.as_deref().map(crate::battle::end::earned);
        // (The field's scripts ask for it, 7035. A battle the host ends early has not come to a result of its own.)
        let own = self.state.battle_state.as_deref().map_or(0, |b| b.globals.end_result);
        self.state.workers.sys.battle_result = if own == 0 && started { 2 } else { own };
        if let Some(b) = self.state.battle_state.as_deref() {
            (self.state.magic.stop_count, self.state.magic.coin) = (b.magic_stop_count, b.magic_coin);
        }
        self.state.battle = None;
        self.state.battle_bodies_dispose();
        self.state.map_colour = None;
        self.state.battle_state = None;
        if let Some(event) = self.state.event_messages.take() {
            (self.state.windows, self.state.messages) = *event;
        }
        self.state.battle_scripts = None;
        self.state.battle_read = None;
        // (Its own map stays until the return reads the field's: MAPREG.)
        if !self.state.around_battle.map_again {
            self.state.battle_map = None;
        }
        self.state.around_battle.read = battle_tasks::Read::None;
        self.state.transition = None;
        self.state.engine.id_set = 0;
        self.state.encounter_counters = Default::default();
    }

    /// A battle's end on the field's side (see [`FieldState::battle_end`]); the workers its return table names
    /// are asked at once.
    pub fn battle_end(&mut self, scripted: bool, label: u32, result: u8) {
        let asks = self.state.battle_end(&mut self.vm.memory.global[0], scripted, label, result);
        for (worker, entry) in asks {
            self.vm.ask(worker, 8, entry);
        }
    }

    /// Whether a lost battle asked for the game over (taken once).
    pub fn take_game_over(&mut self) -> bool {
        std::mem::take(&mut self.state.game_over)
    }

    /// The menu the scripts are waiting on (its mode), once open.
    /// Where the party's leader stands (Sg_GetPlayerPos), none without one.
    pub fn player_position(&self) -> Option<[f32; 3]> {
        self.state.player.and_then(|p| self.state.actors.get(p)).map(|a| a.pos)
    }

    pub fn open_menu(&self) -> Option<u32> {
        self.state.menu.filter(|m| m.open).map(|m| m.mode)
    }

    /// The save or load screen has gone (8b3db0; 8b4ec0 with a file loaded): the scripts read whether one was
    /// (TOMenuHelpSetExtMode(0, [18663c4]): the title goes back to its choice when none was).
    pub fn leave_save_screen(&mut self, loaded: bool) {
        self.state.menu_exit_value = 0;
        self.state.globals.menu_value_fa = i32::from(loaded);
        self.close_menu();
    }

    /// Close the open menu; scripts go on with the next tick.
    /// (The results screen closes itself; a host that closes it has all it would have paid paid at once.)
    pub fn close_menu(&mut self) {
        if let Some(mut results) = self.state.results.take() {
            if let Some(tables) = self.state.battle_tables.clone() {
                results.pay_all(&tables, &mut self.vm.memory.global[0]);
            }
            sound::results_end(&mut self.state);
        }
        self.state.menu = None;
    }

    /// AtelGetHyoukaMenuEnable and TOMenuOpen's checks: the scripts' menu switch (00e9) on, the block running with
    /// control, no choice up, nothing of a battle's end, the battle music's set-up or the system window held, the
    /// scene's 0x20 clear, no battle, not one of the remaster's own events (393–399).
    fn main_menu_may_open(&self) -> bool {
        use crate::workers::{holds, message, state};
        let s = &self.state.workers.sys;
        let event =
            i32::from(self.vm.memory.global[0].get(0..2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])));
        // ([1326b80] 1: an event effect's load asked; FFX-2's menu is not ported.)
        self.game == Game::Ffx
            && self.state.effects.request != 1
            && s.message & message::SCRIPT_SWITCH != 0
            && s.state & (state::ON | state::CONTROL_ON) == state::ON | state::CONTROL_ON
            && s.message & message::MESSAGE_UP == 0
            && s.holds & (holds::BATTLE_END | holds::SYSTEM_WINDOW | holds::BATTLE_MUSIC) == 0
            && s.scene & 0x20 == 0
            && self.state.battle.is_none()
            && !(393..=399).contains(&event)
    }

    /// A frame of the main menu: it opens on its first (TkMenuStart(0)), and when it has ended the field takes the
    /// frames again (AtelRecoverFromMenuCallback: the save's kept place cleared).
    /// A frame of the help screens (module 0xb: 76f470's step and 76f850's draw). They open on the first
    /// (770430: the files of the kind); their exit leaves its mode and value for 01fb / 01fa
    /// (TOMenuHelpSetExtMode) and closes them (TOMenuTermHelp: sound 0x6c).
    fn help_step(&mut self, held: u16, pressed: u16) {
        let Some(mode) = self.state.menu.map(|m| m.mode) else { return };
        if self.state.help.is_none() {
            let language = self.state.language_type.unwrap_or_else(|| {
                log::error!("GAP: the language type is unknown; the help screens read US English's files");
                1
            });
            use crate::smonitor::{Project, SMonitor};
            let opened = match (mode & 0xff, self.state.vfs.as_ref()) {
                (2, Some(vfs)) => SMonitor::open(vfs, Project::Arena, language),
                (3, Some(vfs)) => SMonitor::open(vfs, Project::SphereMonitor, language),
                (2 | 3, None) => Err("no game files".to_owned()),
                (kind, _) => Err(format!("help kind {kind} (770430) is not ported")),
            };
            match opened {
                Ok(mut s) => {
                    if mode & 0x8000 != 0 {
                        s.resume();
                    }
                    self.state.help = Some(Box::new(s));
                    self.state.help_pad = Default::default();
                }
                Err(e) => {
                    log::error!("GAP: help menu {mode:#010x}: {e}; it closes");
                    self.state.menu = None;
                    self.state.menu_result = 0;
                    return;
                }
            }
        }
        self.state.help_pad.read(held, pressed, 1.0 / 30.0);
        let pad = &self.state.help_pad;
        let input = crate::smonitor::Input { held: pad.held, trigger: pad.pressed, repeat: pad.repeat };
        let tables = self.state.battle_tables.clone();
        let ctx = crate::smonitor::Context {
            save: &self.vm.memory.global[0],
            monsters: tables.as_deref().map_or(&[], |t| &t.monsters[..]),
        };
        let Some(help) = self.state.help.as_mut() else { return };
        help.step(input, &ctx, 1.0 / 30.0);
        self.state.help_shown = help.draw(&ctx);
        for ask in std::mem::take(&mut help.asks) {
            match ask {
                crate::smonitor::Ask::Sound(n) => self.state.sound.play_simple_pub(n | i32::MIN, 0x3f, 0x7f),
                // (7859a0 takes nothing when there is not enough.)
                crate::smonitor::Ask::Pay(n) => {
                    crate::items::add_gil(&mut self.vm.memory.global[0], -n);
                }
                crate::smonitor::Ask::Exit { mode, value } => {
                    self.state.menu_exit_value = mode;
                    self.state.globals.menu_value_fa = value;
                    self.state.sound.play_simple_pub(0x6c | i32::MIN, 0x3f, 0x7f);
                    self.state.help = None;
                    self.state.help_shown.clear();
                    self.state.menu = None;
                    self.state.menu_result = 0;
                    return;
                }
            }
        }
    }

    /// A frame of a lesson's menu in 8a9ca0's order: the pad read (with the dummy controller on, its buttons
    /// latched for the frame: 8ca490), control 6's frame (menumain) and the message windows', then the modules:
    /// the lesson's, then save_apply's.
    fn lesson_step(&mut self, held: u16, pressed: u16) {
        let Some(mode) = self.state.menu.map(|m| m.mode) else { return };
        if self.state.lesson.is_none() && !self.lesson_open(mode) {
            self.state.menu = None;
            self.state.menu_result = 0;
            return;
        }
        let dummy = &mut self.state.menu_dummy;
        if dummy.on {
            dummy.latched = std::mem::take(&mut dummy.keys);
        }
        if let Some(mm) = self.menu_machine.as_mut() {
            std::mem::swap(&mut self.state.workers, &mut mm.workers);
            std::mem::swap(&mut self.state.actors, &mut mm.actors);
            mm.vm.frame(&mut self.natives.host(&mut self.state));
            std::mem::swap(&mut self.state.workers, &mut mm.workers);
            std::mem::swap(&mut self.state.actors, &mut mm.actors);
        }
        msg_to::status(&mut self.state);
        msg_to::step(&mut self.state, u32::from(held), &self.vm.memory.global[0]);
        let dummy = self.state.menu_dummy;
        let fade = self.state.menu_fade_step.take();
        if let Some(m) = self.state.main_menu.as_mut() {
            m.dummy = dummy.on.then_some(dummy.latched as u16);
            if let Some(step) = fade {
                m.set_fade_step(step);
            }
        }
        self.main_menu_step(held, pressed);
        self.state.grid_running = self.state.main_menu.as_ref().is_some_and(|m| m.grid_running());
        self.save_apply_step();
    }

    /// The lesson's menu opens (TkMenuStart(0x4080_00nn)): the menu's script and texts read (8a8cfc: set 0x12
    /// file 0xc; TKMallocAndReadMenuMessage("menumain"): new_<lang>pc/menu/menumain.bin), control 6 set up,
    /// the menu's windows and texts in the field's place. False when it cannot.
    fn lesson_open(&mut self, mode: u32) -> bool {
        let number = (mode & 0xffff) as usize;
        if LESSONS.get(number).is_none() {
            log::error!("GAP: lesson {number} is not in save_apply's table (c5a868 has 7)");
            return false;
        }
        let Some(vfs) = self.state.vfs.clone() else { return false };
        let script = FieldState::file_table(&vfs)
            .and_then(|t| t.path(0x12, 0xc))
            .and_then(|p| vfs.read(&p).ok())
            .and_then(|d| aerugo_formats::script::Script::parse_raw(&d).ok());
        let Some(script) = script else {
            log::error!("GAP: the menu's script (file set 0x12 file 0xc, menumain.bin) does not read");
            return false;
        };
        let code = match self.state.language_type.unwrap_or(1) {
            0 => "jp",
            2 => "fr",
            3 => "sp",
            4 => "de",
            5 => "it",
            9 => "kr",
            10 => "ch",
            _ => "us",
        };
        let texts = vfs.read(&format!("ffx_ps2/ffx/master/new_{code}pc/menu/menumain.bin")).ok();
        let messages = match (texts, self.state.charset.as_deref()) {
            (Some(t), Some(cs)) => decode_event_text(&t, cs, self.state.game.unwrap_or(Game::Ffx)),
            _ => {
                log::error!("GAP: the menu's texts (new_{code}pc/menu/menumain.bin) do not read");
                Vec::new()
            }
        };
        let kinds: Vec<u8> = script.workers.iter().map(|w| w.kind).collect();
        let workers = crate::workers::Workers {
            list: kinds
                .iter()
                .enumerate()
                .map(|(i, &k)| crate::workers::Worker::setup(k, i as u16))
                .collect(),
            ..Default::default()
        };
        let actors = vec![Actor::default(); kinds.len()];
        self.menu_machine =
            Some(Box::new(MenuMachine { vm: Vm::new(std::sync::Arc::new(script)), workers, actors }));
        let windows = std::mem::take(&mut self.state.windows);
        let field_texts = std::mem::replace(&mut self.state.messages, messages);
        self.state.lesson = Some(Box::new(Lesson {
            number,
            field_messages: Some(Box::new((windows, field_texts))),
            ..Lesson::default()
        }));
        self.state.main_menu =
            Some(Box::new(crate::main_menu::MainMenu::open_lesson(&self.vm.memory.global[0])));
        true
    }

    /// save_apply (8db4e0), a state a frame: the dummy controller on; after the menu's first reads the save
    /// kept and the lesson's read (set 0x2a file 4 + n) and put in its place (from +0x40) with the player's
    /// names; the lesson's script entry asked for (TOMenuAtelReq(1, 0, entry): control 6's worker 0, level 1,
    /// not twice), the menu out of black, the lesson's module open; once it has ended the fade to black, the
    /// save back, the menu closed.
    fn save_apply_step(&mut self) {
        const SAVE: usize = 0x68c0;
        let Some(lesson) = self.state.lesson.as_mut() else { return };
        let Some(&(module, entry)) = LESSONS.get(lesson.number) else { return };
        let image = &mut self.vm.memory.global[0];
        let Some(menu) = self.state.main_menu.as_mut() else { return };
        match lesson.state {
            0 => {
                self.state.menu_dummy.on = true;
                lesson.state = 1;
            }
            1 => lesson.state = 2,
            2 => {
                if menu.reads_done() {
                    lesson.state = 3;
                }
            }
            3 => {
                lesson.kept = image.get(..SAVE).unwrap_or_default().to_vec();
                lesson.file = self.state.vfs.as_ref().and_then(|vfs| {
                    let path = FieldState::file_table(vfs)?.path(0x2a, 4 + lesson.number)?;
                    vfs.read(&path).ok()
                });
                lesson.state = 4;
            }
            4 => {
                // The PS2's lesson saves hold 0x64b8 bytes after their 0x40 header; the copy takes 0x68c0 from the
                // menu's shared buffer (1640870), whose bytes past the file are whatever an earlier use left
                // there. They lie past the names (to +0x6514), where nothing the game reads in a lesson is: the
                // image's own stay.
                let Some(data) = lesson.file.as_ref().and_then(|f| f.get(0x40..)).filter(|d| !d.is_empty())
                else {
                    log::error!("GAP: lesson {}'s save does not read; the lesson ends", lesson.number);
                    lesson.state = 9;
                    return;
                };
                if image.len() < SAVE || lesson.kept.len() < SAVE {
                    return;
                }
                let n = data.len().min(SAVE);
                image[..n].copy_from_slice(&data[..n]);
                // TOSwapInternationalEnvInit(MsGetSaveConfigEnglish() = 0): the settings' bit 16 off.
                let at = crate::items::offset::TEXT_VARIANT;
                let w = u32::from_le_bytes([image[at], image[at + 1], image[at + 2], image[at + 3]]);
                image[at..at + 4].copy_from_slice(&(w & !0x1_0000).to_le_bytes());
                // 8db7e0: the player's names (and +0xd1) in the lesson's save.
                for k in 0..0x12 {
                    let at = NAMES + k * NAME_SLOT;
                    let name = &lesson.kept[at..at + NAME_SLOT];
                    let n = name.iter().position(|&b| b == 0).map_or(NAME_SLOT, |p| p + 1);
                    image[at..at + n].copy_from_slice(&name[..n]);
                }
                image[0xd1] = lesson.kept[0xd1];
                menu.refresh_party(image);
                if let Some(t) = self.state.stat_tables.clone() {
                    crate::stats::recompute(&t, image, &mut self.state.stats);
                }
                lesson.state = 5;
            }
            5 => {
                if let Some(mm) = self.menu_machine.as_mut() {
                    mm.vm.request_with(
                        None,
                        0,
                        RequestMode::Plain,
                        1,
                        entry,
                        aerugo_script::vm::Refuse::SameEntry,
                    );
                }
                menu.set_fade_step(-16);
                let (battle, menu_tables) =
                    (self.state.battle_tables.clone(), self.state.menu_tables.clone());
                let tables = crate::main_menu::StepTables {
                    battle: battle.as_deref(),
                    menu: menu_tables.as_deref(),
                    ..Default::default()
                };
                menu.open_lesson_module(module, image, tables);
                lesson.state = 6;
            }
            6 | 7 => {
                if !menu.lesson_module_running() {
                    lesson.state = 8;
                }
            }
            8 => {
                // SndSepLock(0): the menu's sounds on again.
                self.state.sound.seq_off = false;
                menu.set_fade_step(0x10);
                lesson.state = 9;
            }
            _ => {
                self.state.menu_dummy.on = false;
                if lesson.kept.len() >= SAVE && image.len() >= SAVE {
                    image[..SAVE].copy_from_slice(&lesson.kept[..SAVE]);
                }
                if let Some(t) = self.state.stat_tables.clone() {
                    crate::stats::recompute(&t, image, &mut self.state.stats);
                }
                if let Some(back) = lesson.field_messages.take() {
                    (self.state.windows, self.state.messages) = *back;
                }
                self.state.lesson = None;
                self.menu_machine = None;
                self.state.main_menu = None;
                self.state.grid_running = false;
                self.state.menu = None;
                self.state.menu_result = 0;
            }
        }
    }

    /// The menu's party list as the menu has it now (its formation changes and refreshes write [1841c14]).
    fn sync_menu_party(&mut self) {
        if let Some(m) = &self.state.main_menu {
            self.state.globals.menu_party.clone_from(&m.party.list);
        }
    }

    fn main_menu_step(&mut self, held: u16, pressed: u16) {
        let commands_off = self.state.workers.sys.menu_commands_off;
        // The engine's state the grid's effects share (lent for the step, taken back after): the random
        // generators, the pause, the effect camera and textures (the grid's own lines on), the alpha scale.
        let mut textures = effects::texture_lookup(&mut self.state, None, false);
        textures.grid = true;
        let engine = crate::main_menu::sphere_grid::effects::Engine {
            vu: self.state.effects.vu,
            crt: self.state.crt_rand,
            paused: self.state.particle_pause != 0,
            scene: effects::vfx_scene(&self.state, u32::MAX, None),
            textures,
            alpha_scale: self.state.vfx_alpha_scale,
        };
        let image = &mut self.vm.memory.global[0];
        // The menu's mode: the main menu, or a shop (8aa780 starts the shop's module alone).
        let mode = self.state.menu.map_or(menu_mode::MAIN, |m| m.mode);
        let language = self.state.language_type.unwrap_or_else(|| {
            log::error!("GAP: the language type is unknown; the name entry reads US English's tables");
            1
        });
        // (The price rate [01326b6c] is 100 from the script callers' registration until 0225 sets it.)
        let rate = self.state.shop_rate.unwrap_or(100);
        let menu = self.state.main_menu.get_or_insert_with(|| {
            Box::new(match menu_mode::kind(mode) {
                menu_mode::ITEM_SHOP => {
                    crate::main_menu::MainMenu::open_item_shop(image, (mode & 0xffff) as u16, rate)
                }
                menu_mode::WEAPON_SHOP => {
                    crate::main_menu::MainMenu::open_weapon_shop(image, (mode & 0xffff) as u16, rate)
                }
                menu_mode::NAME_ENTRY => crate::main_menu::MainMenu::open_name_entry(
                    image,
                    i32::from((mode & 0xffff) as u16),
                    language,
                ),
                _ => crate::main_menu::MainMenu::open(image, commands_off),
            })
        });
        // The Sphere Grid reads the left stick as the pad has it (8be450: x, y; y down).
        let stick = self.state.input.stick;
        menu.stick = [pad::axis_byte(stick[0]), pad::axis_byte(-stick[1])];
        menu.engine = Some(Box::new(engine));
        (menu.language, menu.sister_names_left) = (language, self.state.workers.sys.sister_names_left);
        let (battle, items) = (self.state.battle_tables.clone(), self.state.items.clone());
        let menu_tables = self.state.menu_tables.clone();
        let tables = crate::main_menu::StepTables {
            items: battle.as_deref().map(|b| crate::main_menu::items::Tables {
                items: &b.items,
                key_items: items.as_deref().map(|i| &i.key_items),
                equipment_names: None,
                abilities: None,
                status_text: None,
            }),
            battle: battle.as_deref(),
            menu: menu_tables.as_deref(),
            shops: items.as_deref(),
        };
        let stat_tables = self.state.stat_tables.clone();
        let stats = &mut self.state.stats;
        // MsSetSaveParam of one character (the Equip screen weighs a piece by it).
        let mut recompute = |save: &mut [u8], chr: u8| {
            if let Some(t) = stat_tables.as_deref() {
                crate::stats::set_save_param(t, save, stats, usize::from(chr));
            }
        };
        let asks = menu.step(image, (held, pressed), 1.0 / 30.0, tables, &mut recompute);
        self.state.workers.sys.sister_names_left = menu.sister_names_left;
        if let Some(e) = menu.engine.take() {
            self.state.effects.vu = e.vu;
            self.state.crt_rand = e.crt;
            self.state.vfx_alpha_scale = e.alpha_scale;
        }
        for ask in asks {
            use crate::main_menu::Ask;
            match ask {
                Ask::Play(n) => self.state.sound.play_simple_pub(n as i32 | i32::MIN, 0x3f, 0x7f),
                Ask::Recompute => {
                    if let Some(t) = self.state.stat_tables.clone() {
                        crate::stats::recompute(&t, &mut self.vm.memory.global[0], &mut self.state.stats);
                    }
                }
                Ask::Music { original } => self.state.music_original = Some(original),
                Ask::Close => {
                    self.state.main_menu = None;
                    self.state.menu = None;
                    self.state.menu_result = 0;
                    if let Some(b) = self.vm.memory.global[0].get_mut(0xd6) {
                        *b = 0;
                    }
                }
            }
        }
    }

    /// A frame of the results screen.
    fn results_step(&mut self, held: u16, pressed: u16) {
        let Some(tables) = self.state.battle_tables.clone() else {
            log::error!("GAP: the results screen without the battle tables");
            self.state.menu = None;
            return;
        };
        if self.state.results.is_none() {
            use crate::results::Opening;
            // 8aaab0 → TkBtlEndInit → 8bdeb0 with the menu's mode less its top bits.
            let mode = self.state.menu.map_or(menu_mode::RESULTS, |m| m.mode) & 0x3fff_ffff;
            let opening = match mode & 0xff {
                1 => Opening::FullBag,
                2 => Opening::Battle,
                _ => {
                    self.state.battle_mode_copy = mode & !0xff;
                    Opening::Script { fanfare_on: self.state.sound.music_slot == sound::FANFARE }
                }
            };
            let earned = self.state.battle_earned.take().unwrap_or_default();
            let image = &mut self.vm.memory.global[0];
            let mut results =
                crate::results::Results::open(earned, opening, self.state.battle_mode_copy, image);
            results.returning = self.state.around_battle.returning;
            self.state.results = Some(Box::new(results));
        }
        let image = &mut self.vm.memory.global[0];
        let Some(results) = self.state.results.as_mut() else { return };
        results.returning = self.state.around_battle.returning;
        for ask in results.step(&tables, image, (held, pressed), 1.0 / 30.0) {
            use crate::results::Ask;
            match ask {
                Ask::Play(n) => self.state.sound.play_simple_pub(n as i32, 0x3f, 0x7f),
                Ask::Stop(n) => self.state.sound.stop_sequence(n as i32),
                Ask::FanfareRead => self.state.sound.read_music(&mut self.state.voice, sound::FANFARE),
                Ask::FanfareStart => {
                    self.state.sound.play_music(sound::FANFARE);
                }
                Ask::EventMusic => sound::results_end(&mut self.state),
                Ask::Close { fade_in } => {
                    if let Some(frames) = fade_in {
                        self.state.globals.screen.fade(frames, true, false);
                    }
                    self.state.results = None;
                    self.state.menu = None;
                    self.state.menu_result = 0;
                }
            }
        }
    }

    /// The file of a started movie whose length the host still has to give (with `set_movie_frames`).
    pub fn movie_needing_length(&self) -> Option<&str> {
        self.state.movie.as_ref().filter(|m| m.frames.is_none()).and_then(|m| m.path.as_deref())
    }

    pub fn set_movie_frames(&mut self, frames: u32) {
        if let Some(m) = &mut self.state.movie {
            m.frames = Some(frames);
        }
    }

    /// Read the character data of models that appeared since the last call (hosts call it before each tick).
    pub fn load_motion_frames(&mut self, vfs: &Vfs) {
        if self.state.vfs.is_none() {
            self.state.vfs = Some(vfs.clone());
        }
        let models: Vec<u16> = self.state.actors.iter().filter_map(|a| a.model).collect();
        for m in models {
            self.state.model_data(m);
        }
    }

    /// Capture a save: the save image (global block 0), this event and the player's position.
    pub fn save(&self) -> crate::save::SaveGame {
        let size = crate::save::FFX_IMAGE_SIZE.min(self.vm.memory.global[0].len());
        crate::save::SaveGame {
            game: self.game,
            event: Some(self.path.clone()),
            position: self.state.player.and_then(|p| self.state.actors.get(p)).map(|a| a.pos),
            ticks: self.tick,
            image: self.vm.memory.global[0][..size].to_vec(),
        }
    }

    /// Put a save's image in place (and the player where it stood) before the event runs.
    pub fn restore(&mut self, save: &crate::save::SaveGame) {
        let g = &mut self.vm.memory.global[0];
        let n = save.image.len().min(g.len());
        g[..n].copy_from_slice(&save.image[..n]);
        self.tick = save.ticks;
        if let (Some(p), Some(pos)) = (self.state.player, save.position)
            && p < self.state.actors.len()
        {
            self.state.place_body(p, pos);
        }
    }

    /// The map number in the script's header.
    /// The Esc menu's change parameter confirmed (6fc970): 0 every item (7849d0; TkMenuItemRefresh is the menus'
    /// own, MsDebugFullItem only acts in a battle), 1 achievements 0x19 and 0x18 and every command
    /// (MsDebugFullCommand; its battle refresh only in a battle), 2 the most gil (MsDebugFullGill).
    pub fn esc_change_parameter(&mut self, k: i32) {
        let save = &mut self.vm.memory.global[0];
        match k {
            0 => sys_natives::full_items_in(save, self.state.language_type),
            1 => {
                self.state.achievements.extend([0x19, 0x18]);
                sys_natives::full_commands_in(save, self.state.stat_tables.as_deref());
            }
            2 => {
                if let Some(b) = save.get_mut(crate::items::offset::GIL..crate::items::offset::GIL + 4) {
                    b.copy_from_slice(&(crate::items::MAX_GIL as u32).to_le_bytes());
                }
            }
            _ => {}
        }
    }

    pub fn map_number(&self) -> Option<i16> {
        self.vm.script.map_number()
    }

    pub fn initialized(&self) -> bool {
        self.vm.phase == Phase::Running
    }

    /// Ask a worker to run an entry (what talking to or touching an entity does).
    pub fn request(&mut self, worker: usize, level: u8, entry: u16) -> bool {
        self.vm.request(None, worker, RequestMode::Plain, level, entry)
    }
}

/// The save's words that hold for one event only, cleared as the events change (872d20): the battles' return mode bit
/// (01c3), every after-battle scene answering any battle (01c4) and the save menu's place name (01bc; 8638b0).
fn clear_event_words(save: &mut [u8]) {
    for at in [0xe4..0xe8, 0xe8..0xea, 0xd6..0xd7] {
        if let Some(b) = save.get_mut(at) {
            b.fill(0);
        }
    }
}

/// The map's state a battle's start keeps for its end.
#[derive(Debug, Clone, Default)]
pub struct MapBeforeBattle {
    hidden_groups: u32,
    effects: Vec<(bool, bool)>,
    display: u32,
    fog: fog::PsFog,
    colour_mul: [f32; 4],
    colour_add: [f32; 4],
    poses: Vec<map_objects::ObjectPose>,
    mime_params: Vec<Option<f32>>,
    /// The field's map while the battle is on its own.
    map: Option<Box<FieldMap>>,
}

/// A loaded map.
#[derive(Debug, Clone, Default)]
pub struct FieldMap {
    model: Option<String>,
    point_lights: point_lights::PointLights,
    scene: Option<fog::MapScene>,
    light: Option<chr_light::MapLight>,
    has_layers: bool,
    texture_animations: Option<texture_animation::TextureAnimations>,
    layer_animations: Option<texture_animation::TextureAnimations>,
    id: u32,
    fog: Option<MapFog>,
    ps_fog: fog::PsFog,
    effects: map_fx::MapEffects,
    runtime: Option<Box<map_fx::MapRuntime>>,
    display: u32,
    objects: Option<std::sync::Arc<map_objects::MapObjects>>,
    keyframes: map_objects::Keyframes,
    package: Option<std::sync::Arc<[u8]>>,
    background: Option<[f32; 3]>,
}

/// The map's clut effect: its colours in YIQ scaled and shifted by its own values and, while on, an effect's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapYiq {
    pub on: bool,
    pub own: ([f32; 3], [f32; 3]),
    pub effect: ([f32; 3], [f32; 3]),
}

impl Default for MapYiq {
    fn default() -> Self {
        let plain = ([1.0; 3], [0.0; 3]);
        MapYiq { on: false, own: plain, effect: plain }
    }
}

impl MapYiq {
    /// The scale and shift the map's materials take.
    pub fn value(&self) -> ([f32; 3], [f32; 3]) {
        if !self.on {
            return self.own;
        }
        let ((s, t), (u, v)) = (self.own, self.effect);
        (std::array::from_fn(|k| u[k] * s[k]), std::array::from_fn(|k| u[k] * t[k] + v[k]))
    }
}

impl FieldState {
    /// The battle's bodies let go: what the ET keeps of each goes too.
    pub(crate) fn battle_bodies_dispose(&mut self) {
        let Some(b) = self.battle_state.as_mut() else { return };
        self.et.battle_effect_free();
        crate::battle::sounds::effect_banks_free(b, 0xffff);
        for slot in 0..b.bodies.slots.len() {
            if b.bodies.slots[slot].is_some()
                && let Some(mask) = self.et.body_dispose(slot as u32 + 1)
            {
                crate::battle::sounds::effect_banks_free(b, mask);
            }
        }
    }

    /// The message module's battle area (TOInitBtlWindow at the battle's start): the battle's windows take the
    /// event's place.
    fn enter_battle_messages(&mut self) {
        if self.event_messages.is_some() {
            return;
        }
        let windows = std::mem::take(&mut self.windows);
        let messages = std::mem::take(&mut self.messages);
        self.event_messages = Some(Box::new((windows, messages)));
        self.around_battle.texts_due = true;
    }

    /// The battle's texts, once its files are in.
    fn battle_texts_in(&mut self) {
        self.enter_battle_messages();
        if std::mem::take(&mut self.around_battle.texts_due)
            && let (Some(t), Some(items)) =
                (self.battle_state.as_ref().and_then(|b| b.texts.clone()), self.items.as_ref())
        {
            self.messages = decode_event_text(&t, &items.charset, Game::Ffx);
        }
    }

    /// A battle script's message call on the battle's windows.
    fn battle_message(&mut self, call: crate::battle::MessageCall, image: &[u8]) {
        use crate::battle::MessageCall;
        let (window, text, align, at, style, flags) = match call {
            MessageCall::Message { window, text, align, x, y } => {
                // One line of one battle stands higher in four languages.
                let higher = self.scene == Some(389)
                    && (x, y) == (250, 150)
                    && self.language_type.is_some_and(|l| (2..6).contains(&l));
                (window, text, align, [x, if higher { 140 } else { y }], 0, 0)
            }
            MessageCall::Subtitle { window, text, al_bhed } => {
                (window, text, 4, [0x100, 0x1c0], 1, if al_bhed { 0x6002 } else { 0x2002 })
            }
            MessageCall::CloseAll => {
                for w in 0..self.windows.len() {
                    msg_to::close_frame_and_text(self, w);
                }
                return;
            }
            MessageCall::Close(w) => {
                if let Some(win) = self.windows.get_mut(w) {
                    win.atel_state = 2;
                    msg_to::close(self, w);
                }
                return;
            }
        };
        let Some(win) = self.windows.get_mut(window) else { return };
        *win = Window {
            message: Some(text),
            x: at[0],
            y: at[1],
            align,
            style: Some(style),
            flags,
            color: win.color,
            ..Window::default()
        };
        msg_to::open(self, window, image);
    }

    /// The map's part of a battle's start: its state kept for the end. Its lights, groups and effects are kept (again)
    /// as the event is let go.
    fn keep_map_for_battle(&mut self) {
        self.lights_before_battle = Some(self.lights);
        if let Some(kept) = &mut self.map_before_battle {
            kept.hidden_groups = self.hidden_map_groups;
            kept.effects = self.map_effects.save_stat();
            return;
        }
        self.map_before_battle = Some(Box::new(MapBeforeBattle {
            hidden_groups: self.hidden_map_groups,
            effects: self.map_effects.save_stat(),
            display: self.map_display,
            fog: self.ps_fog,
            colour_mul: self.globals.colour_mul,
            colour_add: self.globals.colour_add,
            poses: self.keyframes.poses.clone(),
            mime_params: self.mime_params.clone(),
            map: None,
        }));
    }

    /// The battle's own map, when it has one, in the place of the field's (MsBattleExe step 8: 908600 / 9083a0
    /// → yiReset, whose 909ea0 unloads the field's map: the character lighting's reset). Its set-up comes later
    /// ([`FieldState::battle_map_setup`]). Whether it was loaded.
    fn load_battle_map(&mut self) -> bool {
        if let Some((model, layers)) = self.battle_map.clone()
            && let Some(vfs) = self.vfs.clone()
        {
            // The battle's own map starts with every group but group 3 drawn, as a map's load sets it.
            let field = self.take_map();
            if let Some(kept) = &mut self.map_before_battle {
                kept.map = Some(Box::new(field));
            }
            self.hidden_map_groups = 1 << 3;
            self.map_groups_shown = 0;
            self.map_without_objects = false;
            self.mime_params.clear();
            let package = walk_mesh_path(&model).and_then(|p| Some((vfs.read(&p).ok()?, p)));
            if package.is_none() {
                log::error!("GAP: the battle's map {model} has no package");
            }
            let (model, layers) = match &package {
                Some((d, _)) => map_scenes(d, Some(model), layers),
                None => (Some(model), layers),
            };
            self.load_map(&vfs, model.as_deref(), layers.as_deref(), package);
            if let Some(m) = self.battle_map_number {
                self.globals.map_package_number = u32::from(m & 0x3ff);
            }
            // (The field's map unloaded.)
            self.globals.chr_light.reset();
            return true;
        }
        false
    }

    /// The battle's map's set-up (fieldMapInitialize at the scene's render once its files are in: the loader
    /// thread's doOnAllFieldMapAssetsLoaded 65a6c0 sets +0x1194 and FinishReadPhyreBattleMap's [112ca68] = 0
    /// together; MsBattleExe's step 0x22 sees the latter at the next tick and goes on to step 10, whose 798390
    /// runs every battle worker's init at once; the render after that tick sets the map up, 658ae0 at its
    /// start). So the light, fog and map-alpha sets of the battle scripts' set-up pass come before it (the set-up
    /// overrides what both write); the entries asked later (0x75, 0x76, 0x7c) come after.
    fn battle_map_setup(&mut self, calls: &mut Vec<crate::battle::FieldCall>) {
        use crate::battle::FieldCall as C;
        let (before, after): (Vec<_>, Vec<_>) = std::mem::take(calls).into_iter().partition(|c| {
            matches!(
                c,
                C::Light { .. }
                    | C::FogNear(_)
                    | C::FogFar(_)
                    | C::FogLimit(_)
                    | C::FogColour(_)
                    | C::MapAlpha(_)
            )
        });
        *calls = after;
        for call in before {
            self.battle_field_call(call);
        }
        self.map_setup();
    }

    /// A map's set-up (PhyreScene::fieldMapInitialize 65b8a0, at the first scene render once the map's files
    /// are in), as far as it writes what the game reads: the map-alpha switch off on six maps
    /// (DepthBiasHooks::onSceneLoaded), the scene context's glow, fog and background from the map's
    /// GlobalCamera (66f140, 66ee70), the map's colour effect back to none (the YIQ block and 671da0), and
    /// the character lighting (66eb20).
    fn map_setup(&mut self) {
        let name = self.map_model.clone().unwrap_or_default();
        if self.map_alpha_off_at_setup
            && ["djyt04", "djyt05", "lchb18", "lchb00", "mcfr12", "mcfr14"].iter().any(|n| name.contains(n))
        {
            self.chr_globals.map_alpha = 0;
        }
        self.globals.hd_scene.map_setup(self.map_scene.as_ref());
        self.map_yiq = MapYiq::default();
        self.globals.chr_light.map_setup(
            self.map_light.as_ref(),
            !self.map_has_layers,
            &name,
            self.map_id,
            self.story,
        );
        log::debug!(
            "map set-up {name:?}: fog {:?}; character light {:?}",
            self.globals.hd_scene.shown,
            self.globals.chr_light
        );
    }

    /// The texture video's frame (7185e0, UpdateTextureVideo 654960): what it shows (kept for the snapshot) and
    /// its screens as VFX entries of the sorted list (6458a0: their sort key never set, −1). The render data's
    /// matrix is a scale of 10 (in the remaster's space, as every VFX entry's world: the map's own scale).
    pub fn texture_video_screens(&mut self) -> Vec<crate::ppp::vfx::Mesh> {
        let game_paused = self.pause.pausing;
        self.texture_video_shown = self.globals.texture_videos.frame(game_paused);
        let (Some(_), Some(l)) = (&self.texture_video_shown, &self.globals.texture_videos.loaded) else {
            return Vec::new();
        };
        let properties = if l.video == texture_video::LOGO_VIDEO {
            aerugo_formats::vfx_shader::LOGO_TEXTURE_VIDEO
        } else {
            aerugo_formats::vfx_shader::TEXTURE_VIDEO
        };
        let mut world = [0.0f32; 16];
        (world[0], world[5], world[10], world[15]) = (10.0, 10.0, 10.0, 1.0);
        l.screens
            .iter()
            .enumerate()
            .map(|(k, seg)| crate::ppp::vfx::Mesh {
                ref_index: 0x78 + k as u32,
                object: 0x5bc,
                properties,
                world,
                z_matrix: None,
                depth: crate::ppp::vfx::Depth::At(-1.0),
                finals: false,
                flash: None,
                specular: None,
                body_copy: None,
                lights: None,
                ps2_light: None,
                situation: None,
                frame_event: None,
                segments: vec![seg.clone()],
                dim: false,
                z_correction: None,
                camera_fadeout: None,
                distortion: None,
                life: 0,
                motion: crate::ppp::vfx::Motion::Vertices,
            })
            .collect()
    }

    /// PhyreScene::textureVideoLoad at the map's load (graphicFieldMapLoad 640210, for a map with a scene).
    pub fn texture_video_load(&mut self) {
        let Some(map) = self.map_model.clone() else { return };
        let Some(vfs) = self.vfs.clone() else { return };
        let (japanese, region) = (self.voice.japanese, self.language_region);
        let movies = &self.movies;
        let path_of = |n: u32| movies.path(n, japanese, region).cloned();
        let (story, event) = (self.story, self.scene);
        self.globals.texture_videos.map_load(&vfs, &map, story, event, path_of);
    }

    /// 643aa0(video, flag): the scene's texture video request and [c322a8] (the flag byte above the video's).
    pub fn set_texture_video(&mut self, video: i32, flag: i32) {
        self.globals.texture_videos.set_info(video, flag);
        self.globals.texture_video = ((flag << 8) | video) as u16;
    }

    /// The field set light `i`'s colour (Sg_LightSetColor3 836310): the remaster's lighting is told (63cb00).
    pub fn light_colour_set(&mut self, i: usize) {
        if let Some(l) = self.lights.0.get(i) {
            self.globals.chr_light.set_colour(i, l.color);
            if i == 3 {
                log::debug!("character light: ambient set: {:?}", self.globals.chr_light);
            }
        }
    }

    /// AtelEventSetUpForBattle (866240), the field's side of a battle's start: the MUSIC task, the vibration
    /// channels 1–3 masked, the steps silent, the map's state kept (yiPushRenderState: the display word, the PS2 fog
    /// block, the colour transform, the display objects' places), every worker's engine flag bit 2 off with its
    /// body's state kept, and control held off (the system block's +3 bit 7) until the return is over.
    pub(crate) fn battle_start_field_side(&mut self, save: &[u8]) {
        self.vibration.mask &= !0xe;
        self.map_before_battle = None;
        self.keep_map_for_battle();
        self.bodies_kept_for_battle();
        self.workers.sys.holds |= crate::workers::holds::BATTLE_MUSIC;
        self.control_recheck();
        // 866240: the field state byte [1326b80] 0.
        self.effects.request = 0;
        // 866240: for a battle no script started, the mode's bit 16 is the save's word +0xe4 (01c3); whether
        // the battle takes the music over; the MUSIC task.
        if !self.battle_scripted {
            let kept = save.get(0xe4..0xe8).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let mode = &mut self.workers.sys.battle_return_params[0];
            *mode = *mode & !0x10000 | kept;
        }
        self.battle_takes_music = self.workers.sys.battle_return_params[0] & 0x400 == 0;
        self.callbacks.push_back((sound::Callback::BattleMusic, 0));
        sound::foot_status_kept(self);
    }

    /// AtelJumpGameOver (86da10): TOReset1 (8ade50: the message windows of both areas reset, 8ada30 / 8b81d0),
    /// the vibration stopped on every channel and every channel let through again (TkStopVibrateAll,
    /// TkSetVibrateMask(−1, 1)), the event's music fades out and the fanfare is let go, the movie state for the
    /// game over (AtelSetOnMemoryMovie(6): save +0xe0), the motion blur off (Sg_Blur(0)), the colour filter off
    /// (82cc70, as 400c), the screen distortion off (908450: as 01e3), both text
    /// reveal speeds 2.0, and the game goes to the system event 0x17 at entrance 0 (AtelSetEventJump2, the map
    /// change open for it). The rest has nothing here to reset: TOReset1's pad words, menu pause and menu tables and
    /// 798b60's battle item list (each made anew when a menu or a battle begins), SndClearWave (empty), the system
    /// block's +0 bit 7 and +0x210 bit 1 (the map change sets them), Sg_EnFocus(0) (the battle's own switch, gone
    /// with it), 86ece0's language swap (none unless it changed), 8adee0's text parameters.
    pub(crate) fn jump_game_over(&mut self, save: &mut [u8]) {
        log::info!("battle lost: the game over");
        self.game_over = true;
        self.windows = Default::default();
        if let Some(event) = self.event_messages.as_mut() {
            event.0 = Default::default();
        }
        for c in 0..8 {
            self.vibration.stop(c);
        }
        self.vibration.mask = 0xff;
        sound::game_over(self);
        // Sg_Blur(0) (82bee0) and 82cc70 (as 400c: the colour filter's count 0).
        self.globals.screen.blur(0);
        self.globals.screen.filter_off();
        if let Some(b) = save.get_mut(0xe0..0xe4) {
            b.copy_from_slice(&6u32.to_le_bytes());
        }
        self.map_display &= !0x0100_0000;
        self.distortion.unread_argument = 0;
        sys_natives::distortion_switch(&mut self.distortion, false);
        self.globals.reveal_speed = [2.0, 2.0];
        self.workers.sys.state |= crate::workers::state::MAP_CHANGE_OPEN;
        map_change::request_with(self, save, 0x17, 0, false);
    }

    /// The map's animations, once a frame after the scripts and characters: the keyframes on their clock of two
    /// ticks a frame, then the remaster's own by the frame time (a 30 Hz frame here).
    fn map_animations(&mut self) {
        // The map's frame side runs only while its draw switch is on (Sg_MainLoop 820ae0 with [12fbbb1],
        // Sg_EnableDrawMap; the engine's own second switch [12fbbb9] is set at start-up): the keyframes
        // (yiKeyFrame_main 908320) and the map's draw 90bf10. Off, the scene keeps showing what it was last
        // handed; the keyframes' clock runs on.
        if self.chr_globals.draw_map != 0 {
            if let Some(m) = self.map_objects.clone() {
                self.keyframes.update(&m, self.map_clock);
                // Texture slots whose keyframes picked a frame stop the remaster's animation of the frame's
                // name (90bf10's pushes of the changed slots).
                if let Some(t) = &mut self.texture_animations {
                    for (slot, set) in self.keyframes.texture_frames_set.iter().enumerate() {
                        if let (true, Some(frame)) = (*set, self.keyframes.texture_frames[slot])
                            && let Some(name) = m.texture_slots[slot].frames.get(frame as usize)
                        {
                            t.set_frame(name, frame);
                        }
                    }
                }
            }
            // 90bf10: the group word goes to the scene (66d610), then no group at all while the map has no
            // display object or its display word's bit 0 is off.
            let objects = self.map_objects.as_ref().map_or(0, |m| m.objects.len());
            self.map_groups_shown =
                if objects != 0 && self.map_display & 1 != 0 { !self.hidden_map_groups } else { 0 };
            // (A map of pre-rendered layers alone has no model the mask acts on.)
            if objects == 0
                && self.map_model.as_ref().is_some_and(|m| !m.contains("/2d/"))
                && !std::mem::replace(&mut self.map_without_objects, true)
            {
                log::error!(
                    "map: {:?} has no display objects: the map's draw shows none of its groups (90bf10)",
                    self.map_model
                );
            }
            // 908550: without the display word's distortion bit the Distortion leaves this frame alone; the
            // wave step runs either way (9131d0; the main loop is here only in display mode 0), and its frame
            // count goes back to 0.
            if self.map_display & 0x0100_0000 == 0 {
                self.distortion.skip = true;
            }
            let screen = self.cam.f32(self.cam.screen_record + 0xc9c);
            match self.cam_view {
                Some(camera) => self.distortion.wave_step(&camera, screen),
                None => {
                    if self.distortion.flags & 1 != 0 && self.distortion.on {
                        static NO_CAMERA: std::sync::Once = std::sync::Once::new();
                        NO_CAMERA.call_once(|| {
                            log::error!(
                                "GAP: the wave step with no camera matrix published: the water surface's screen \
                                 line is taken from an unturned camera at the origin"
                            )
                        });
                    }
                    let unturned = std::array::from_fn(|k| if k % 5 == 0 { 1.0 } else { 0.0 });
                    self.distortion.wave_step(&unturned, screen);
                }
            }
            self.distortion.frames = 0;
        } else {
            // (Sg_MainLoop: the map switch off → 642f80(1).)
            self.distortion.skip = true;
        }
        self.map_clock = self.map_clock.wrapping_add(2);
        if let Some(t) = &mut self.texture_animations {
            t.update(1.0 / 30.0);
        }
    }

    /// Load a map: the remaster's model of it (its scene settings and texture animations) and its PS2 package
    /// (walk mesh, fog, effects, display objects with their own tracks).
    fn load_map(
        &mut self,
        vfs: &Vfs,
        model: Option<&str>,
        layers: Option<&str>,
        package: Option<(Vec<u8>, String)>,
    ) {
        guide_map::map_set_up(self, package.as_ref().map(|(d, _)| d.as_slice()));
        self.point_lights = point_lights::PointLights::of_map(model);
        self.map_model = model.or(layers).map(str::to_owned);
        // The remaster's scene settings (the map cluster's GlobalCamera), which the fog getters read. The
        // character lighting takes the 3D model's camera, and the layers' when the model has none (6518c0, then
        // 6519f0 over it).
        let settings = |p: &str| {
            vfs.read(p)
                .ok()
                .and_then(|d| aerugo_formats::phyre::Cluster::parse(d).ok())
                .and_then(|c| aerugo_formats::mesh::scene_settings(&c))
        };
        let camera = model.and_then(settings).or_else(|| layers.and_then(settings));
        self.map_scene = camera.as_ref().map(fog::MapScene::from_settings);
        self.map_light = camera.as_ref().map(chr_light::MapLight::from_settings);
        // (The layers are there only when the package names its 2D scene: `map_scenes`.)
        self.map_has_layers = layers.is_some();
        self.map_set_up = package.is_some();
        self.texture_animations = model.and_then(|m| texture_animation::TextureAnimations::load(vfs, m));
        self.layer_animations = layers.and_then(|m| texture_animation::TextureAnimations::load(vfs, m));
        // 9093b0: the old map's walk mesh goes first (Sg_IdSetPtr(0)), the new one's first page comes once the
        // package is in (86dca0 always asks for page 0); a package without one leaves the bodies without a mesh.
        self.walk_mesh = None;
        self.forget_triangles();
        let Some((d, path)) = package else { return };
        self.map_id = map_id(&path);
        movie_camera_load(self, vfs, &path);
        self.map_fog = MapFog::from_map_package(&d);
        self.ps_fog = fog::PsFog::from_map_package(&d).unwrap_or_default();
        self.map_effects = map_fx::MapEffects::from_map_package(&d);
        self.special_shot = None;
        self.ship_spray = ship_spray::ShipSpray::New;
        self.airship_sea = airship_sea::AirshipSea::New;
        self.map_runtime = map_fx::MapRuntime::new(&d).map(Box::new);
        if self.game == Some(Game::Ffx2) {
            self.map_effects_waiting = self.map_runtime.take().is_some();
        }
        self.map_colour = None;
        self.map_display = 0x11 | if self.pre_bg.main { 0x4000 } else { 0 };
        // Map setup attaches the objects' and texture slots' own tracks.
        self.map_objects = map_objects::MapObjects::from_map_package(&d).map(std::sync::Arc::new);
        if let Some(m) = &self.map_objects {
            self.keyframes = map_objects::Keyframes::new(m);
            self.keyframes.setup(m, self.map_clock);
        }
        self.map_package = Some(d.into());
        self.walk_mesh_page(0);
    }

    /// The loaded map put aside while a battle is fought on its own.
    fn take_map(&mut self) -> FieldMap {
        FieldMap {
            model: self.map_model.take(),
            point_lights: std::mem::take(&mut self.point_lights),
            scene: self.map_scene.take(),
            light: self.map_light.take(),
            has_layers: self.map_has_layers,
            texture_animations: self.texture_animations.take(),
            layer_animations: self.layer_animations.take(),
            id: self.map_id,
            fog: self.map_fog.take(),
            ps_fog: self.ps_fog,
            effects: std::mem::take(&mut self.map_effects),
            runtime: self.map_runtime.take(),
            display: self.map_display,
            objects: self.map_objects.take(),
            keyframes: std::mem::take(&mut self.keyframes),
            package: self.map_package.take(),
            background: self.background.take(),
        }
    }

    fn put_map(&mut self, m: FieldMap) {
        self.map_model = m.model;
        self.point_lights = m.point_lights;
        self.map_scene = m.scene;
        self.map_light = m.light;
        self.map_has_layers = m.has_layers;
        self.texture_animations = m.texture_animations;
        self.layer_animations = m.layer_animations;
        self.map_id = m.id;
        // (Its walk mesh comes from the package again: map_after_battle.)
        self.walk_mesh = None;
        self.map_fog = m.fog;
        self.ps_fog = m.ps_fog;
        self.map_effects = m.effects;
        self.special_shot = None;
        self.ship_spray = ship_spray::ShipSpray::New;
        self.airship_sea = airship_sea::AirshipSea::New;
        self.map_runtime = m.runtime;
        self.map_display = m.display;
        self.map_objects = m.objects;
        self.keyframes = m.keyframes;
        self.map_package = m.package;
        self.background = m.background;
        self.forget_triangles();
    }

    /// AtelEventSetupGuideMap2 (8615b0) after a battle on the field's own map: yiPopRenderState, AtelSetMapIdPage
    /// (873e60: the walk mesh page of the map the save image names, TkGetNowEventJumpMapNo: its word +8, so a page
    /// the battle's scripts switched to — 0189: Luca's stadium floor, page 7 — gives way to the field's), the guide
    /// map's page, the effects' and the groups' state, all at once. After one on its own map the task MAPREG does it
    /// once the field's map is read again ([`FieldState::map_back_step`]).
    fn map_after_battle(&mut self, save: &[u8]) {
        let own = self.map_before_battle.as_ref().is_some_and(|kept| kept.map.is_some());
        self.around_battle.map_again = own;
        if let Some(&page) = save.get(8) {
            self.page_switch.0 = 2;
            self.page_switch.2 = page as i8;
        }
        if own {
            self.callbacks.push_back((sound::Callback::MapBack, 0));
            return;
        }
        self.map_state_back();
    }

    /// The render state, the guide map's page, the effects and the groups as the battle's start kept them.
    fn map_state_back(&mut self) {
        let Some(kept) = self.map_before_battle.take() else { return };
        guide_map::battle_map_back(self, kept.map.as_ref().map(|m| m.package.as_deref()));
        self.map_display = kept.display;
        let fog = &mut self.ps_fog;
        (fog.rgba, fog.limit, fog.near, fog.far) =
            (kept.fog.rgba, kept.fog.limit, kept.fog.near, kept.fog.far);
        self.globals.colour_mul = kept.colour_mul;
        self.globals.colour_add = kept.colour_add;
        self.keyframes.poses = kept.poses;
        self.mime_params = kept.mime_params;
        self.map_effects.load_stat(&kept.effects);
        self.hidden_map_groups = kept.hidden_groups;
        self.map_groups_shown = 0;
        self.map_without_objects = false;
    }

    /// AtelBattleEndCallback (861160)(scripted, label, guide map, result): the field's lights back; the result into
    /// save +0xd0; a lost battle (1) is the game over unless the return mode (014a) lets the party lose (bit 9); else
    /// the script's battle-return table (86e8d0: each line with the label, or every line while the save's word +0xe8
    /// is set, asks its worker for its entry at level 8, and the worker takes its best request: the (worker, entry)
    /// pairs returned, for the machine), every worker's engine flag bit 2 on (8630c0) with the block's holds keeping
    /// them still until the tasks asked for here are done (battle_tasks.rs), and after an unscripted battle or with
    /// no known mode the results screen's menu request (0x40010002); the mode back to 0x10001. Not ported, each
    /// reported: a movie after it (mode 2) and result 6.
    pub(crate) fn battle_end(
        &mut self,
        save: &mut [u8],
        scripted: bool,
        label: u32,
        result: u8,
    ) -> Vec<(usize, u16)> {
        let mut asks = Vec::new();
        self.party_after_battle(save);
        if let Some(lights) = self.lights_before_battle.take() {
            self.lights = lights;
            // (Each through the colour setter, the ambient last.)
            for i in 0..4 {
                self.light_colour_set(i);
            }
        }
        // (SndStopStream; TkSetVibrateMask(1..3, 1).)
        self.sound.cmd(0x0a, [0; 4]);
        self.vibration.mask |= 0xe;
        if let Some(v) = save.get_mut(0xd0) {
            *v = result;
        }
        if result == 6 {
            log::error!(
                "GAP: a battle's result 6 (the fade and the scene it leaves to, 641e20) is not ported"
            );
            return asks;
        }
        let mode = self.workers.sys.battle_return_params[0];
        self.battle_mode_copy = mode as u32;
        if result == 1 && mode & 0x200 == 0 {
            self.jump_game_over(save);
        } else {
            // 873e80: the return's tasks are not done.
            self.around_battle.returning = true;
            let every = save.get(0xe8..0xea).is_some_and(|b| b != [0, 0]);
            for line in &self.battle_returns {
                if (line.label == label || every) && line.worker != 0xffff {
                    asks.push((usize::from(line.worker), line.entry));
                }
            }
            for w in &mut self.workers.list {
                let flags = w.flags();
                w.set_u16(crate::workers::FLAGS, flags | 4);
            }
            sound::foot_status_back(self);
            let kind = mode & 0xff;
            // The system block's holds: the workers wait for DONE (1 a random battle, 2 a scripted one).
            {
                use crate::workers::holds::BATTLE_END;
                let holds = &mut self.workers.sys.holds;
                *holds = *holds & !BATTLE_END | if scripted { 2 } else { 1 };
            }
            let mut plain = !scripted;
            let mut after = None;
            if scripted {
                let [_, a, b] = self.workers.sys.battle_return_params;
                match kind {
                    2 => {
                        // A movie (873d00, the MOVIE task). No script of the game gives this mode (every 014a
                        // call scanned).
                        log::error!(
                            "GAP: the battle's return mode {mode:#x} (movie {a:#x} after it) is not ported"
                        );
                    }
                    3 | 4 => {
                        // An event effect (861550): its task (861f90); the event held unless it is 0x121.
                        if a != 0x121 {
                            self.effects.hold = 1;
                        }
                        after = Some(sound::Callback::EventEffect { id: a, worker: b as u8 });
                    }
                    1 => {}
                    _ => plain = true,
                }
            } else {
                self.battle_mode_copy = 0;
            }
            if !scripted || mode & 0x4000 == 0 {
                self.callbacks.push_back((sound::Callback::Camera, 0));
            }
            if let Some(task) = after {
                self.callbacks.push_back((task, 0));
            }
            self.callbacks.push_back((sound::Callback::MusicBack, 0));
            self.callbacks.push_back((sound::Callback::SoundSets, 0));
            self.map_after_battle(save);
            self.callbacks.push_back((sound::Callback::BodiesBack, 0));
            if scripted && kind == 3 {
                self.callbacks.push_back((sound::Callback::EffectGone, 0));
            }
            // DONE, and DONE2 when no results screen follows.
            self.callbacks.push_back((sound::Callback::Done, 0));
            if !plain {
                self.callbacks.push_back((sound::Callback::Done2, 0));
            }
            if plain {
                // The results screen (menu 0x4001_0002: module 0x11), the copy's low byte cleared.
                self.menu = Some(MenuRequest { mode: menu_mode::RESULTS, open: false });
                self.menu_result = -1;
                self.battle_mode_copy &= !0xff;
            }
        }
        self.workers.sys.battle_return_params[0] = 0x10001;
        asks
    }
}

/// The running battle's id (782970): 0 without one (phase [112a8e0] 0), else the area id << 16 + the formation's
/// id byte.
fn battle_id(g: &FieldState) -> u32 {
    let Some((b, true)) = &g.battle else { return 0 };
    let Some(area) = g.encounters.as_ref().and_then(|t| t.areas.get(b.area)) else { return 0 };
    ((i32::from(area.id as i16) << 16) as u32).wrapping_add(u32::from(b.formation_id))
}

fn pop3(c: &mut NativeCall<'_>) -> [f32; 3] {
    let z = c.stack.pop_float();
    let y = c.stack.pop_float();
    let x = c.stack.pop_float();
    [x, y, z]
}

/// A worker by index as atel_worker_by_index takes it: negative or past the last is worker 0.
fn target(g: &FieldState, c: &mut NativeCall<'_>) -> usize {
    let i = c.stack.pop_int();
    usize::try_from(i).ok().filter(|&i| i < g.workers.list.len()).unwrap_or(0)
}

fn window(c: &mut NativeCall<'_>) -> usize {
    c.stack.pop_int().clamp(0, 7) as usize
}

/// Natives that set a value for later (an actor's, a worker's or the field's) and give back what the original
/// returns; the values are kept by (native, worker) for the parts of the engine not ported yet.
fn register_settings(n: &mut Natives<FieldState>) {
    // The entrance and the area id in the save image.
    n.register(
        0x0010,
        Native::result(|_, c| Value::Int(i32::from(c.memory.global[0].get(0xC).copied().unwrap_or(0)))),
    );
    n.register(
        0x0086,
        Native::result(|_, c| {
            let b = c.memory.global[0].get(4..6).map_or([0, 0], |b| [b[0], b[1]]);
            Value::Int(i32::from(u16::from_le_bytes(b)))
        }),
    );
    // Two words into the save image at 0xb4 and 0xb6.
    n.register(
        0x016E,
        Native::result(|_, c| {
            let b = c.stack.pop_int() as u16;
            let a = c.stack.pop_int() as u16;
            if let Some(d) = c.memory.global[0].get_mut(0xB4..0xB8) {
                d[0..2].copy_from_slice(&a.to_le_bytes());
                d[2..4].copy_from_slice(&b.to_le_bytes());
            }
            Value::Int(1)
        }),
    );
    // 0114(force, underwater): the scene's under-water state forced (to `underwater`) or left to the camera
    // water check; returns force != 0.
    n.register(
        0x0114,
        Native::result(|g, c| {
            use crate::workers::{scene, set_flag};
            let underwater = c.stack.pop_int() != 0;
            let force = c.stack.pop_int() != 0;
            let s = &mut g.workers.sys;
            set_flag(&mut s.scene, scene::FORCE_UNDERWATER, force);
            set_flag(&mut s.scene, scene::FORCED_UNDERWATER_VALUE, underwater);
            Value::Int(i32::from(force))
        }),
    );
    // 0148(v, worker): the worker's +0xbc = v | 0x80000000 (0 stays 0) and +0xb4 = −10000.0.
    n.register(
        0x0148,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            let v = c.stack.pop_int() as u32;
            let w = usize::try_from(i).ok().filter(|&w| w < g.workers.list.len()).unwrap_or(0);
            let stored = if v != 0 { v | 0x8000_0000 } else { 0 };
            if let Some(wk) = g.workers.list.get_mut(w) {
                wk.set_u32(0xbc, stored);
                wk.set_f32(0xb4, -10000.0);
            }
            Value::Int(stored as i32)
        }),
    );
    // A window's style byte; returns the window.
    n.register(
        0x0066,
        Native::result(|g, c| {
            let style = c.stack.pop_int();
            let w = window(c);
            g.windows[w].style = Some(style as u8);
            Value::Int(w as i32)
        }),
    );
}

/// Natives that only hand values to parts of the engine Aerugo does not draw or simulate yet (actor drawing and
/// motion blending, screen effects, map layer animation): they take their arguments (by the native's arity),
/// keep them, and return what the original returns.
fn register_engine_settings(n: &mut Natives<FieldState>) {
    // Field light: index (0–2 directional, 3 ambient), colour 0–255, yaw and pitch in degrees.
    n.register(
        0x4013,
        Native::result(|g, c| {
            let pitch = c.stack.pop_int();
            let yaw = c.stack.pop_int();
            let b = c.stack.pop_int();
            let gr = c.stack.pop_int();
            let r = c.stack.pop_int();
            if let Some(i) = usize::try_from(c.stack.pop_int()).ok().filter(|&i| i < 4) {
                g.lights.0[i] = FieldLight::from_script(r, gr, b, yaw, pitch);
                g.light_colour_set(i);
            }
            Value::Int(0)
        }),
    );
    // 5088(shade, frames): 82b720 on the worker's body: its shade (+0x36c) eased to `shade` over `frames`
    // (interp_set 82b990), then the same for every body hung on it (82b7a0). The rest of 82b720 is the remaster's
    // lighting: the shade colour (63d050, the body's colour, which the draw takes from it) and Ch_SetShadeID
    // (63cdd0), whose CharacterShadeCoeff (setShadeCoeff 6aaef0) is the lighting's own +0x1a0 × 0.208125 whatever
    // the shade, and whose per-instance list (6aafc0) only the lighting tweak window shows (6a9f00, a debug screen).
    n.register(
        0x5088,
        Native::result(|g, c| {
            let frames = c.stack.pop_int();
            let shade = c.stack.pop_float();
            set_shade(g, c.worker, shade, frames);
            Value::Int(0)
        }),
    );
    // 500e(v): the body's +0x194 bit 0x80 = v & 1 (set: it leaves the walk mesh, its ground normal (0, −1, 0)), and
    // the walk-mesh shade bit 0x40000 the opposite. 5060(v): the shade bit = v & 1.
    n.register(
        0x500E,
        Native::result(|g, c| {
            let v = c.stack.pop_int() as u32 & 1;
            let w = c.worker;
            if let Some(ch) = g.chrs.get_mut(w).and_then(Option::as_mut) {
                let f = ch.u32(crate::chr::FLAGS) & !0x80 | v << 7;
                if v != 0 {
                    ch.set_f32(0x7c, 0.0);
                    ch.set_f32(0x80, -1.0);
                    ch.set_f32(0x84, 0.0);
                }
                ch.set_u32(crate::chr::FLAGS, f & !0x40000 | (v ^ 1) << 18);
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x5060,
        Native::result(|g, c| {
            let v = c.stack.pop_int() as u32 & 1;
            let w = c.worker;
            if let Some(ch) = g.chrs.get_mut(w).and_then(Option::as_mut) {
                ch.set_u32(crate::chr::FLAGS, ch.u32(crate::chr::FLAGS) & !0x40000 | v << 18);
            }
            Value::Int(0)
        }),
    );
    // A character's colour (r, g, b) and alpha, each eased over the given frames.
    n.register(
        0x5015,
        Native::result(|g, c| {
            let frames = c.stack.pop_int();
            let b = c.stack.pop_float();
            let gr = c.stack.pop_float();
            let r = c.stack.pop_float();
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                for (at, v) in crate::chr::SHADE_COLOUR.into_iter().zip([r, gr, b]) {
                    crate::battle::bodies::move_value(ch, at, v, frames);
                }
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x5033,
        Native::result(|g, c| {
            let frames = c.stack.pop_int();
            let alpha = c.stack.pop_float();
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                crate::battle::bodies::move_value(ch, crate::chr::TRANSPARENCY, alpha, frames);
            }
            Value::Int(0)
        }),
    );
    // Field light colour only (0–1 floats); no FFX event calls it.
    n.register(
        0x4012,
        Native::result(|g, c| {
            let b = c.stack.pop_float();
            let gr = c.stack.pop_float();
            let r = c.stack.pop_float();
            if let Some(i) = usize::try_from(c.stack.pop_int()).ok().filter(|&i| i < 4) {
                g.lights.0[i].color = [r, gr, b];
                g.light_colour_set(i);
            }
            Value::Int(0)
        }),
    );
    // 500f(v): body hit off (+0x194 bit 0x100 = v & 1, Ch_DisableBodyHit): it neither blocks nor bumps.
    n.register(
        0x500F,
        Native::result(|g, c| {
            let v = c.stack.pop_int() as u32 & 1;
            let w = c.worker;
            if let Some(ch) = g.chrs.get_mut(w).and_then(Option::as_mut) {
                ch.set_u32(crate::chr::FLAGS, ch.u32(crate::chr::FLAGS) & !0x100 | v << 8);
            }
            Value::Int(0)
        }),
    );
    // Map group on (non-zero) or off; returns the group. Scene 0x188 keeps group 14 on.
    n.register(
        0x8000,
        Native::result(|g, c| {
            let mut on = c.stack.pop_int();
            let group = c.stack.pop_int();
            if g.scene == Some(0x188) && group == 14 {
                on = 1;
            }
            let bit = 1u32 << (group as u32 & 31);
            if on == 0 {
                g.hidden_map_groups |= bit;
            } else {
                g.hidden_map_groups &= !bit;
            }
            Value::Int(group)
        }),
    );
}

/// Natives whose effects are on systems not ported yet (sound banks, effects, model parts, screen) and whose
/// results are fixed or follow from the arguments (third sweep).
fn register_fixed_results(n: &mut Natives<FieldState>) {
    fn take(g: &mut FieldState, c: &mut NativeCall<'_>, id: u16) -> Vec<Value> {
        let (ints, floats) = aerugo_formats::script::arity(Game::Ffx, id).map_or((0, 0), |a| (a.0, a.1));
        let mut v: Vec<Value> = (0..u32::from(ints) + u32::from(floats)).map(|_| c.stack.pop()).collect();
        v.reverse();
        g.settings.insert((id, c.worker), v.clone());
        v
    }
    fn int(v: &[Value], i: usize) -> i32 {
        match v.get(i) {
            Some(Value::Int(x)) => *x,
            Some(Value::Float(f)) => *f as i32,
            _ => 0,
        }
    }
    // Camera shakes, offsets and moves the follow camera does not take yet; map layer switches; 00a3 (effects).
    // Character data disposal, binding and motion switches whose results scripts do not branch on (the recordings
    // show these constants).
    // The model's drawing offset from its position (x, y, z), for a worker with a character.
    n.register(
        0x5016,
        Native::result(|g, c| {
            let z = c.stack.pop_float();
            let y = c.stack.pop_float();
            let x = c.stack.pop_float();
            if g.actors.get(c.worker).is_some_and(|a| a.model.is_some()) {
                g.actor(c.worker).draw_offset = [x, y, z];
            }
            Value::Int(0)
        }),
    );
    // Map display objects: 0197 binds the worker to one; 0198(object, track, once) and 0199(track, once; the bound
    // object) attach a keyframe track, for bound workers only (result 1, else 0).
    n.register(
        0x0197,
        Native::result(|g, c| {
            let id = c.stack.pop_int();
            let a = g.actor(c.worker);
            a.display_object = Some(id as u16);
            a.bind_kind = 5;
            a.bind_id = id as u16;
            g.sync_bind(c.worker);
            Value::Int(0)
        }),
    );
    // 01a5(slot, frame): a texture slot's frame; returns 1.
    n.register(
        0x01A5,
        Native::result(|g, c| {
            let frame = c.stack.pop_int() as u32;
            let slot = c.stack.pop_int() as u32;
            if let Some(m) = g.map_objects.clone() {
                g.keyframes.set_texture_frame(&m, slot, frame);
            }
            Value::Int(1)
        }),
    );
    // 01c9(target, kind): stop the keyframe slots on the target of that kind (any kind when negative);
    // returns 1.
    n.register(
        0x01C9,
        Native::result(|g, c| {
            let kind = c.stack.pop_int();
            let target = c.stack.pop_int();
            g.keyframes.stop(target as u16, u16::try_from(kind).ok().filter(|_| kind >= 0));
            Value::Int(1)
        }),
    );
    fn attach(g: &mut FieldState, c: &NativeCall<'_>, object: Option<i32>, track: i32, once: i32) -> Value {
        let Some(own) = g.actors.get(c.worker).filter(|a| a.bind_kind == 5).and_then(|a| a.display_object)
        else {
            return Value::Int(0);
        };
        if let Some(m) = g.map_objects.clone() {
            let object = object.unwrap_or(i32::from(own));
            g.keyframes.attach_object(&m, object as usize, track as usize, once as u16, g.map_clock);
        }
        Value::Int(1)
    }
    n.register(
        0x0198,
        Native::result(|g, c| {
            let once = c.stack.pop_int();
            let track = c.stack.pop_int();
            let object = c.stack.pop_int();
            attach(g, c, Some(object), track, once)
        }),
    );
    n.register(
        0x0199,
        Native::result(|g, c| {
            let once = c.stack.pop_int();
            let track = c.stack.pop_int();
            attach(g, c, None, track, once)
        }),
    );
    // The memory card check and the title (memochek, test20): save data present, the answers the recordings show
    // (01c6 1, 0243 3, 01c5 0, 0253 1), so a new game goes on to the title.
    // 01c5(a, mode): the Al Bhed dictionary read from the save: +0x210 bit 4 off,
    // = a; the read's state starts at 2, so the result is 0 with mode 1, else 2; bit 4 on again. On worker
    // 0x5045 (85b1a0 / 85b590 / 85d8f0) the remaster's save screen in its Al Bhed mode: opened at the init, waited
    // on while its result is −1 and [ccb994] ≠ 0, the result 6 when a file was read, else 2.
    n.register(
        0x01C5,
        Native {
            init: Some(|g, c| {
                let mode = c.stack.pop_int();
                let a = c.stack.pop_int();
                g.workers.sys.play &= !crate::workers::play::SAVE_CHECKED;
                g.globals.save_read_arg = a;
                c.scratch[1] = mode as i8 as i32;
                if g.workers.list.get(c.worker).is_some_and(|w| w.u16(crate::workers::BIND_ID) == 0x5045) {
                    g.key_pending = g.globals.albhed_read.open();
                }
            }),
            wait: Some(|g, c| {
                let read = &g.globals.albhed_read;
                let albhed =
                    g.workers.list.get(c.worker).is_some_and(|w| w.u16(crate::workers::BIND_ID) == 0x5045);
                if albhed && read.result == -1 && read.holds() { 0 } else { WAIT_DONE }
            }),
            result: Some(|g, c| {
                let mut r = if c.scratch[1] == 1 { 0 } else { 2 };
                if g.workers.list.get(c.worker).is_some_and(|w| w.u16(crate::workers::BIND_ID) == 0x5045) {
                    r = g.globals.albhed_read.result();
                } else {
                    // 648640(0): the mode off.
                    g.globals.albhed_read.mode = false;
                }
                g.workers.sys.play |= crate::workers::play::SAVE_CHECKED;
                Value::Int(r)
            }),
        },
    );
    // 00fb(window): the highlighted choice of a window whose text has choices and whose choice record runs
    //, else −1.
    n.register(
        0x00FB,
        Native::result(|g, c| {
            let w = window(c);
            // (One record in the original: a number's cursor is in it too.)
            let to = &g.windows[w].to;
            let (state, picked) = match g.windows[w].number {
                Some(e) => (e.state, e.cursor),
                None => (to.choice.state, to.choice.highlighted),
            };
            Value::Int(if to.text.choices && state > 0 { i32::from(picked) } else { -1 })
        }),
    );
    // 00a3(worker, x, y, z) (856e20 → AtelGetActorCenterPos 86a2f0): a worker's position into three float
    // variables: lines (kinds 2, 5) their two points' midpoint (pos +0 and +0x30). Kind 4 workers have no
    // position: the original reads address 0 there (an access violation); no script of the game calls it so
    // (re/tools/nativecases/n00a3_targets.py: every target is a kind-1 worker), so it is reported, not read.
    n.register(
        0x00A3,
        Native::result(|g, c| {
            let z = c.stack.pop_int();
            let y = c.stack.pop_int();
            let x = c.stack.pop_int();
            let w = target(g, c);
            let Some(wk) = g.workers.list.get(w) else { return Value::Int(0) };
            if wk.kind == 4 {
                log::error!("00a3 on kind-4 worker {w}: the original reads through a null pointer (86a2f0)");
                return Value::Int(0);
            }
            let p = if matches!(wk.kind, 2 | 5) {
                std::array::from_fn(|k| (wk.pf(0x30 + k as u32 * 4) + wk.pf(k as u32 * 4)) * 0.5)
            } else {
                [wk.pf(0), wk.pf(4), wk.pf(8)]
            };
            for (desc, v) in [(x, p[0]), (y, p[1]), (z, p[2])] {
                store_float_var(c, desc, v);
            }
            Value::Int(0)
        }),
    );
    // 5073(v): the body's collision height test (+0x194 bit 30 = v & 1); without a body the value stays
    // on the stack.
    n.register(
        0x5073,
        Native::result(|g, c| {
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                let v = c.stack.pop_int() as u32 & 1;
                ch.set_u32(crate::chr::FLAGS, ch.u32(crate::chr::FLAGS) & !0x4000_0000 | v << 30);
            }
            Value::Int(0)
        }),
    );
    // 5035: the frames the calling worker's motion sequence has left; 0 without a character.
    n.register(
        0x5035,
        Native::result(|g, c| {
            let Some(ch) = g.chrs.get(c.worker).and_then(Option::as_ref) else { return Value::Int(0) };
            let player = g.actors.get(c.worker).and_then(|a| a.player.as_ref());
            Value::Int(player.map_or(-1, |p| p.sequence_length(ch)))
        }),
    );
    // 505a(record, base): texture record `record` (−1: all of them) takes image base `base` (
    // its result, the base after the record, is discarded by every script).
    n.register(
        0x505A,
        Native::result(|g, c| {
            let base = c.stack.pop_int();
            let record = c.stack.pop_int();
            let a = g.actor(c.worker);
            if a.model.is_none() {
                return Value::Int(0);
            }
            let key = (record != -1).then_some(record);
            if key.is_none() {
                a.chr_textures.bases.clear();
            }
            a.chr_textures.bases.retain(|(k, _)| *k != key);
            a.chr_textures.bases.push((key, base));
            Value::Int(base)
        }),
    );
    // 5071(_): the texture records load their image bases; returns 0.
    n.register(
        0x5071,
        Native::result(|g, c| {
            c.stack.pop_int();
            let a = g.actor(c.worker);
            if a.model.is_some() {
                a.chr_textures.loads += 1;
            }
            Value::Int(0)
        }),
    );
    // 508d(t): the character's texture animation timer; returns 0.
    n.register(
        0x508D,
        Native::result(|g, c| {
            let t = c.stack.pop_int();
            let a = g.actor(c.worker);
            if a.model.is_some() {
                a.chr_textures.anim_timer = Some(t as u8);
            }
            Value::Int(0)
        }),
    );
    // 5036(worker, part, x, y, z) / 5037(worker, x, y, z): option point `part` (0) of the worker's body (
    // the point when set, else the first one, else the body's place) into three float variables; nothing for a
    // worker without one.
    fn body_point(g: &mut FieldState, c: &mut NativeCall<'_>, with_part: bool) {
        let z = c.stack.pop_int();
        let y = c.stack.pop_int();
        let x = c.stack.pop_int();
        let part = if with_part { c.stack.pop_int() } else { 0 };
        let w = c.stack.pop_int().max(0) as usize;
        if g.actors.get(w).is_some_and(|a| a.model.is_some())
            && let Some(f) = g.chr_frames.get(w).cloned().flatten()
        {
            let body = [f.world[12], f.world[13], f.world[14]];
            let p = crate::chr::elements::point(&f.points, part.max(0) as usize, body);
            for (desc, v) in [(x, p[0]), (y, p[1]), (z, p[2])] {
                store_float_var(c, desc, v);
            }
        }
    }
    n.register(
        0x5036,
        Native::result(|g, c| {
            body_point(g, c, true);
            Value::Int(0)
        }),
    );
    n.register(
        0x5037,
        Native::result(|g, c| {
            body_point(g, c, false);
            Value::Int(0)
        }),
    );
    // 5026(worker, element, x, y, z): the world position of an element of the worker's body (an element
    // the motion relation lists, or any without one, takes its translation × 1000).
    n.register(
        0x5026,
        Native::result(|g, c| {
            let z = c.stack.pop_int();
            let y = c.stack.pop_int();
            let x = c.stack.pop_int();
            let e = c.stack.pop_int();
            let w = c.stack.pop_int().max(0) as usize;
            if let Some(m) = g.body_element_matrix(w, e) {
                let p = [m[12], m[13], m[14]];
                for (desc, v) in [(x, p[0]), (y, p[1]), (z, p[2])] {
                    store_float_var(c, desc, v);
                }
            }
            Value::Int(0)
        }),
    );
    // Wait n ticks (the call ends the worker's turn).
    n.register(
        0x01D1,
        Native {
            init: Some(|g, c| {
                c.scratch[0] = int(&take(g, c, 0x01D1), 0);
            }),
            wait: Some(|_, c| {
                c.scratch[0] -= 1;
                if c.scratch[0] < 1 { WAIT_DONE } else { 0 }
            }),
            result: None,
        },
    );
}

/// Worker switches and the player.
fn register_worker_switches(n: &mut Natives<FieldState>) {
    // A worker switch (bit 0x200 of its flags): on/off by the argument (0031: on); returns the new state.
    n.register(
        0x0060,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            let state = g.worker_switch(c.worker, on);
            g.control_recheck();
            Value::Int(i32::from(state))
        }),
    );
    n.register(
        0x0031,
        Native::result(|g, c| {
            g.worker_switch(c.worker, true);
            g.control_recheck();
            Value::Int(1)
        }),
    );
    // The calling worker becomes the one the player controls; returns its number.
    // 0043: the system's player becomes the calling worker (its id, and its position as the player's current and
    // previous positions; none for kind 4); returns its id.
    n.register(
        0x0043,
        Native::result(|g, c| {
            g.player = Some(c.worker);
            let Some(wk) = g.workers.list.get(c.worker) else { return Value::Int(c.worker as i32) };
            let id = wk.id();
            g.workers.sys.player = id as i16;
            if wk.kind != 4 {
                let p = wk.position();
                let v = [p[0], p[1], p[2], 1.0];
                g.workers.sys.player_pos = v;
                g.workers.sys.player_prev = v;
            }
            Value::Int(i32::from(id))
        }),
    );
}

/// Store a float into the variable whose address a script gave, as the calling worker sees it.
fn store_float_var(c: &mut NativeCall<'_>, address: i32, v: f32) {
    let ty = aerugo_formats::script::VarType::from_nibble((address as u32 >> 28) as u8);
    let place = c.place(address);
    c.memory.store_float(place, ty, v, false);
}

/// A window's place as 0065 sets it: three windows move by event and language type.
fn window_place(g: &FieldState, x: i32, y: i32) -> (i32, i32) {
    let lang = g.language_type;
    match g.scene {
        Some(0x17) if (x, y) == (0x1e6, 0x104) => (0x1c7, 199),
        Some(0xab) if (x, y) == (0x100, 0x14f) && matches!(lang, Some(2 | 3)) => (x, 0x140),
        Some(0xd4) if (x, y) == (0x16, 0xdc) && lang == Some(4) => (x, 0x82),
        _ => (x, y),
    }
}

/// Native 006a's open on the window record: state 1; with mode bit 1 the choice counts of +0x16 clamp
/// the record's choice bytes (no digits → +0x22 = 0 and mode bit 6 off; no choices → mode bit 1 off and
/// +0x1e/+0x1f = 0); the mode is kept (+0x1d); the number entry (mode bit 6); the message module opens it.
pub(crate) fn msg_open(g: &mut FieldState, image: &[u8], w: usize, mode: u32) {
    let mut mode = mode;
    let win = &mut g.windows[w];
    win.atel_state = 1;
    if mode & 2 != 0 {
        let digits = (win.entry_counts & 0xf) as u8;
        let choices = (win.entry_counts >> 8) as u8;
        if digits == 0 {
            win.number_cursor = 0;
            mode &= !0x40;
        } else {
            if digits <= win.number_cursor {
                win.number_cursor = digits - 1;
            }
            if digits <= win.number_start_cursor {
                win.number_start_cursor = digits - 1;
            }
        }
        if choices == 0 {
            mode &= !2;
            win.first_choice = 0;
            win.cancel_choice = 0;
        } else {
            if i32::from(choices) <= i32::from(win.first_choice as i8) {
                win.first_choice = choices - 1;
            }
            if i32::from(choices) <= i32::from(win.cancel_choice as i8) {
                win.cancel_choice = choices - 1;
            }
        }
    }
    win.mode = mode as u8;
    if mode & 0x40 != 0 {
        open_number(g, w, mode as i32);
    } else {
        g.windows[w].number = None;
    }
    msg_to::open(g, w, image);
}

/// 0084's init: the window (0–7), the message wait's mode bit 4.
pub(crate) fn msg_wait_init(g: &mut FieldState, w: usize) {
    g.windows[w].mode |= 0x10;
}

/// 0084's wait: closed (or closed state) → done; shown with its text all shown and the advance bit →
/// close it (the bit goes off) and wait on.
pub(crate) fn msg_wait(g: &mut FieldState, w: usize) -> u32 {
    match g.windows[w].atel_state {
        0 | 4 => WAIT_DONE,
        2 if g.windows[w].text_state() == 3
            && g.workers.sys.state & crate::workers::state::ADVANCE_PRESSED != 0 =>
        {
            msg_to::close(g, w);
            g.workers.sys.state &= !crate::workers::state::ADVANCE_PRESSED;
            0
        }
        _ => 0,
    }
}

/// 007d's wait: once shown with its text all shown and its choice taken, the pick is kept and the window
/// closes; done when closed. Scratch 1: the pick (−1 none).
fn choice_wait(g: &mut FieldState, c: &mut NativeCall<'_>) -> u32 {
    let w = c.scratch[0] as usize;
    let pick = |win: &Window| -> i32 {
        if let Some(e) = win.number {
            return if e.state == 2 { 0 } else { -1 };
        }
        win.to.choice.picks.first().map_or(-1, |&p| i32::from(p))
    };
    match g.windows[w].atel_state {
        0 | 4 => {
            c.scratch[1] = pick(&g.windows[w]);
            WAIT_DONE
        }
        2 => {
            let win = &g.windows[w];
            let chosen = win.number.map_or(win.to.choice.state, |e| e.state) == 2;
            if win.text_state() == 3 && chosen {
                c.scratch[1] = pick(win);
                msg_to::close(g, w);
            }
            0
        }
        _ => 0,
    }
}

/// With mode flag 0x40 a window takes a number entry (8af730): the cursor from +0x22, where cancel puts it back
/// from +0x23, the number from +0x24.
fn open_number(g: &mut FieldState, w: usize, mode: i32) {
    let win = &mut g.windows[w];
    win.number = (mode & 0x40 != 0).then(|| {
        NumberEntry::new(
            i32::from(win.number_cursor),
            i32::from(win.number_start_cursor),
            win.number_value as i32,
        )
    });
}

/// What a treasure gave (the first of each in the buffer it went through).
struct Got {
    item: Option<(u16, u8)>,
    key_item: Option<u16>,
    equipment: Option<[u8; crate::items::EQUIPMENT_SIZE]>,
    gil: i32,
    /// The equipment did not fit: it stays in the buffer for the window to make room.
    full: bool,
}

/// MsFieldItemGet (798fd0) into the results' buffer, then what 015b and 01a7 put into the save from it: the
/// first item, the key item, the first piece of equipment, the gil. The buffer is cleared unless the piece did not
/// fit. (Spoils a battle left there uncollected are in it still: the original's treasures add to them.)
fn give_treasure(g: &mut FieldState, image: &mut [u8], index: i32) -> Got {
    use crate::items::{self, Treasure};
    let treasure = g.items.as_ref().map_or(Treasure::Gil(0), |t| t.treasure(index.max(0) as u16));
    let mut earned = g.battle_earned.take().unwrap_or_default();
    let mut key_item = None;
    let spoils = &mut earned.spoils;
    match treasure {
        Treasure::Item(id, n) => crate::battle::end::add_item(spoils, id, i32::from(n)),
        Treasure::KeyItem(id) => key_item = Some(id),
        Treasure::Equipment(e) => {
            if spoils.equipment.len() < 8 {
                spoils.equipment.push(e);
            }
        }
        Treasure::Gil(n) => spoils.gil += n,
    }
    let got = Got {
        item: spoils.items.first().copied(),
        key_item,
        equipment: spoils.equipment.first().copied(),
        gil: spoils.gil,
        full: spoils.equipment.first().is_some_and(|e| items::add_equipment(image, e).is_none()),
    };
    if let Some((id, n)) = got.item {
        items::add_item(image, id, i32::from(n));
    }
    if let Some(id) = key_item {
        items::add_key_item(image, id);
    }
    if got.gil != 0 {
        items::add_gil(image, got.gil);
    }
    if got.full {
        g.battle_earned = Some(earned);
    }
    got
}

/// Menus, the save sphere's record of where the player saved, screen fades, choice windows.
fn register_menus(n: &mut Natives<FieldState>) {
    // Ask for a menu by mode; the call returns two ticks later (after the menu, which holds the scripts) with
    // the menu's result.
    n.register(
        0x401D,
        Native {
            init: Some(|g, c| {
                let mode = c.stack.pop_int() as u32;
                c.scratch[0] = 1;
                // (a78210: the scene asks for each of the Magus Sisters, whom one name entry has named in turn.)
                let sisters = (menu_mode::NAME_ENTRY + 0xf)..=(menu_mode::NAME_ENTRY + 0x11);
                if sisters.contains(&mode) && g.workers.sys.sister_names_left == 0 {
                    return;
                }
                g.menu = Some(MenuRequest { mode, open: false });
                g.menu_result = -1;
            }),
            wait: Some(|_, c| {
                if c.scratch[0] == 0 {
                    return WAIT_DONE;
                }
                c.scratch[0] -= 1;
                0
            }),
            result: Some(|g, _| Value::Int(g.menu_result)),
        },
    );
    // Save sphere: note its number and the place (the first 14 bytes of the save image: map, entrance, ...)
    // that loading a save made here returns to.
    n.register(
        0x016F,
        Native::result(|_, c| {
            let number = c.stack.pop_int();
            let image = &mut c.memory.global[0];
            if image.len() >= 0xD0 {
                let room = [image[0], image[1]];
                image[0xB8..0xBA].copy_from_slice(&(number as u16).to_le_bytes());
                image[0xBA..0xBC].copy_from_slice(&room);
                let (words, b12, b13) = (image[0..12].to_vec(), image[12], image[13]);
                image[0xC0..0xCC].copy_from_slice(&words);
                image[0xCC..0xCE].copy_from_slice(&u16::from(b12).to_le_bytes());
                image[0xCE..0xD0].copy_from_slice(&u16::from(b13).to_le_bytes());
            }
            Value::Int(number)
        }),
    );
    // 0241(on): the main menu allowed; returns on != 0.
    n.register(
        0x0241,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            let s = &mut g.workers.sys;
            crate::workers::set_flag(&mut s.play, crate::workers::play::MENU_ALLOWED, on);
            Value::Int(i32::from(on))
        }),
    );
    // Screen fades over n frames: 4004 in from black, 4005 out to black, 4006 in from white, 4007 out to white.
    fn fade(g: &mut FieldState, c: &mut NativeCall<'_>, fade_in: bool, white: bool) -> Value {
        let frames = c.stack.pop_int() as i16;
        g.globals.screen.fade(frames, fade_in, white);
        Value::Int(0)
    }
    // 400d: wait until the black/white fade channel's frames run out.
    n.register(
        0x400D,
        Native {
            init: None,
            wait: Some(|g, _| u32::from(g.globals.screen.channels[4].count == 0)),
            result: None,
        },
    );
    n.register(0x4004, Native::result(|g, c| fade(g, c, true, false)));
    n.register(0x4005, Native::result(|g, c| fade(g, c, false, false)));
    n.register(0x4006, Native::result(|g, c| fade(g, c, true, true)));
    n.register(0x4007, Native::result(|g, c| fade(g, c, false, true)));
    // A colour fade (frames, r, g, b): from the colour to clear.
    n.register(
        0x4003,
        Native::result(|g, c| {
            let b = c.stack.pop_int() as u8;
            let gr = c.stack.pop_int() as u8;
            let r = c.stack.pop_int() as u8;
            let frames = c.stack.pop_int() as i16;
            g.globals.screen.colour_fade(frames, [r, gr, b]);
            Value::Int(0)
        }),
    );
    // A colour filter (r, g, b, strength; 0 off): 4008 normal, 4009 the other blend; 400c turns it off.
    fn filter(g: &mut FieldState, c: &mut NativeCall<'_>, mode: u8) -> Value {
        let v = c.stack.pop_int() as i16;
        let b = c.stack.pop_int() as u8;
        let gr = c.stack.pop_int() as u8;
        let r = c.stack.pop_int() as u8;
        g.globals.screen.filter([r, gr, b], v, mode);
        Value::Int(0)
    }
    n.register(0x4008, Native::result(|g, c| filter(g, c, 7)));
    n.register(0x4009, Native::result(|g, c| filter(g, c, 8)));
    n.register(
        0x400C,
        Native::result(|g, _| {
            g.globals.screen.filter_off();
            Value::Int(0)
        }),
    );
    // Motion blur at v / 128 (0 off).
    n.register(
        0x400A,
        Native::result(|g, c| {
            let v = c.stack.pop_int() as i16;
            g.globals.screen.blur(v);
            Value::Int(0)
        }),
    );
    // The accumulation trail: 4019 takes the current frame, 401a moves its alpha (alpha, frames), 401b/401c set
    // its two bytes.
    n.register(
        0x4019,
        Native::result(|g, c| {
            c.stack.pop_int();
            g.globals.screen.accumulation_set_current();
            Value::Int(0)
        }),
    );
    n.register(
        0x401A,
        Native::result(|g, c| {
            let frames = c.stack.pop_int() as i16;
            let alpha = c.stack.pop_int() as i16;
            g.globals.screen.accumulation(alpha, frames);
            Value::Int(0)
        }),
    );
    n.register(
        0x401B,
        // Sg_AccEnableBG 82bcb0 ([1300776]) and Sg_AccSetDrawMap 82be10 ([1300777]): their only readers 82bc50 /
        // 82be80 build PS2 GS packets (the frame buffer base 0xd0), which the remaster never sends (sceDmaSend
        // 62f710 and sceGsSyncPath 62f730 are empty): PS2-only, nothing drawn.
        Native::result(|_, c| {
            c.stack.pop_int();
            Value::Int(0)
        }),
    );
    n.register(
        0x401C,
        Native::result(|_, c| {
            c.stack.pop_int();
            Value::Int(0)
        }),
    );
    // A screen copy entry (index, value): 0 clears switch bit 0, else sets bit `value` and the screen copy
    // switch.
    n.register(
        0x4015,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let i = c.stack.pop_int();
            if let Some(e) = usize::try_from(i).ok().and_then(|i| g.screen_copies.get_mut(i)) {
                *e = v;
            }
            if v == 0 {
                g.screen_copy_bits &= !1;
            } else {
                g.screen_copy_bits |= 1 << (v as u32 & 31);
                g.engine.screen_copy = true;
            }
            Value::Int(0)
        }),
    );
    // 013b / 0267(window, message, first, cancel, x, y, alignment): a choice window in one call: 0065
    // placement, frame type 0 (0066), the message (0064), text flags 0 (009d), first and cancel (0069), opened
    // with mode 2 (006a), then the choice wait (007d).
    for id in [0x013B, 0x0267] {
        n.register(
            id,
            Native {
                init: Some(|g, c| {
                    let align = c.stack.pop_int();
                    let y = c.stack.pop_int();
                    let x = c.stack.pop_int();
                    let cancel = c.stack.pop_int();
                    let first = c.stack.pop_int();
                    let msg = c.stack.pop_int();
                    let w = window(c);
                    let (x, y) = window_place(g, x, y);
                    g.last_text = msg;
                    let word =
                        usize::try_from(msg).ok().and_then(|m| g.messages.get(m)).map_or(0, |m| m.word);
                    let win = &mut g.windows[w];
                    win.x = x;
                    win.y = y;
                    win.align = align;
                    win.style = Some(0);
                    win.message = usize::try_from(msg).ok();
                    win.entry_counts = word;
                    win.flags = 0;
                    win.first_choice = first as u8;
                    win.cancel_choice = cancel as u8;
                    msg_open(g, &c.memory.global[0], w, 2);
                    c.scratch[0] = w as i32;
                    c.scratch[1] = -1;
                    g.windows[w].mode |= 0x20;
                }),
                ..choice_native()
            },
        );
    }
    // 0139(window, message, number, cursor, cancel cursor, x, y, alignment): a number entry window placed (0065),
    // given the message and its counts (+0x16; +0x20 = 0, +0x18 flags = 0) and opened with mode 0x42, then the
    // choice wait (007d); the result is the number entered.
    n.register(
        0x0139,
        Native {
            init: Some(|g, c| {
                let align = c.stack.pop_int();
                let y = c.stack.pop_int();
                let x = c.stack.pop_int();
                let start = c.stack.pop_int();
                let cursor = c.stack.pop_int();
                let value = c.stack.pop_int();
                let msg = c.stack.pop_int();
                let w = window(c);
                g.last_text = msg;
                let word = usize::try_from(msg).ok().and_then(|m| g.messages.get(m)).map_or(0, |m| m.word);
                let win = &mut g.windows[w];
                win.x = x;
                win.y = y;
                win.align = align;
                win.style = Some(0);
                win.entry_counts = word;
                win.message = usize::try_from(msg).ok();
                win.flags = 0;
                win.number_cursor = cursor as u8;
                win.number_start_cursor = start as u8;
                win.number_value = value as u32;
                msg_open(g, &c.memory.global[0], w, 0x42);
                c.scratch[0] = w as i32;
                c.scratch[1] = -1;
                g.windows[w].mode |= 0x20;
            }),
            wait: Some(choice_wait),
            result: Some(|g, c| Value::Int(g.windows[c.scratch[0] as usize].number.map_or(0, |e| e.value))),
        },
    );
    // 0110(window): the number its entry holds.
    n.register(
        0x0110,
        Native::result(|g, c| {
            let w = window(c);
            Value::Int(g.windows[w].number.map_or(0, |e| e.value))
        }),
    );
    n.register(0x007D, choice_native());
    // Battles: a scripted battle by label (area id << 16 | formation), starting when the frame ends; the
    // encounter area scripts set in place of the save image's (the walking counters start over); whether the
    // save image allows encounters.
    // (The call ends the worker's turn.)
    n.register(
        0x7002,
        Native {
            init: Some(|g, c| {
                let flag = c.stack.pop_int();
                let label = c.stack.pop_int() as u32;
                g.battle_flag = flag as i8;
                if let Some(b) = g.encounters.as_ref().and_then(|t| t.label(label)) {
                    g.battle = Some((b, false));
                }
            }),
            wait: Some(|_, _| WAIT_DONE),
            result: None,
        },
    );
    n.register(
        0x020F,
        Native::result(|g, c| {
            g.encounter_area = c.stack.pop_int();
            g.encounter_counters = Default::default();
            let image = &c.memory.global[0];
            let saved = image.get(4..6).map_or(0, |b| i32::from(u16::from_le_bytes([b[0], b[1]])));
            Value::Int(if g.encounter_area > 0 { g.encounter_area } else { saved })
        }),
    );
    n.register(
        0x00E1,
        Native::result(|_, c| {
            Value::Int(i32::from(c.memory.global[0].get(0x13).copied().unwrap_or(0) >> 1 & 1))
        }),
    );
    // Gil: receive, pay (false when there is not enough), the shops' price rate.
    n.register(
        0x0136,
        Native::result(|_, c| {
            let n = c.stack.pop_int();
            Value::Int(i32::from(crate::items::add_gil(&mut c.memory.global[0], n)))
        }),
    );
    n.register(
        0x0137,
        Native::result(|_, c| {
            let n = c.stack.pop_int();
            Value::Int(i32::from(crate::items::add_gil(&mut c.memory.global[0], -n)))
        }),
    );
    n.register(
        0x0225,
        Native::result(|g, c| {
            let rate = c.stack.pop_int();
            g.shop_rate = Some(rate);
            Value::Int(rate)
        }),
    );
}

/// 501e / 5003: done when the worker has a body and its motion byte (+0x736) is 0. No body waits.
pub(crate) fn motion_wait_done(has_body: bool, marker: u8) -> bool {
    has_body && marker == 0
}

/// The pad word the scripts read this tick.
fn pad_word(g: &FieldState) -> u32 {
    g.presses_read.set(g.ticks_run);
    pad_word_of(&g.input)
}

/// The menu's pressed word. `trigger` is the pad's trigger (888e80). Edges of the held word count for the
/// low buttons (0x10f: shoulders, the face buttons, Select) and the directions (0xf000). Start, L3 and R3
/// are not menu presses.
pub(crate) fn menu_press(trigger: u32, held_edges: u32) -> u16 {
    ((trigger | held_edges & 0xf10f) & 0xffff) as u16
}

/// The pad word of one tick's input.
pub(crate) fn pad_word_of(i: &Input) -> u32 {
    if i.pad != 0 {
        return i.pad;
    }
    let mut w = 0;
    w |= if i.confirm { 0x20 } else { 0 };
    w |= if i.cancel { 0x40 } else { 0 };
    w |= if i.alt { 0x80 } else { 0 };
    if i.stick_pressed {
        w |= if i.stick[1] > 0.0 {
            0x1000
        } else if i.stick[1] < 0.0 {
            0x4000
        } else {
            0
        };
        w |= if i.stick[0] > 0.0 {
            0x2000
        } else if i.stick[0] < 0.0 {
            0x8000
        } else {
            0
        };
    }
    w
}

/// The held-buttons word the scripts read this tick.
fn held_word(g: &FieldState) -> u32 {
    held_word_of(&g.input)
}

/// A script reads a held direction (or the whole word, or the stick): it is a game of its own.
pub(crate) fn steering_read(g: &FieldState, bit: u32) {
    if bit >= 12 {
        g.steering_read.set(g.ticks_run);
    }
}

fn held_word_of(i: &Input) -> u32 {
    if i.held != 0 || i.pad != 0 { i.held } else { pad_word_of(i) }
}

/// Queries and settings about a worker's move, angles and the pad.
fn register_queries(n: &mut Natives<FieldState>) {
    // Close a window; with the flag, wait until it has closed. The result is 1.
    n.register(
        0x01E9,
        Native {
            init: Some(|g, c| {
                c.scratch[1] = c.stack.pop_int();
                let w = c.stack.pop_int().clamp(0, 7);
                c.scratch[0] = w;
                msg_to::close(g, w as usize);
            }),
            wait: Some(|g, c| {
                let w = &g.windows[c.scratch[0] as usize];
                if c.scratch[1] == 0 || w.atel_state == 0 { WAIT_DONE } else { 0 }
            }),
            result: Some(|_, _| Value::Int(1)),
        },
    );
    use aerugo_script::natives::heading;
    // The heading moves go along: set, read.
    n.register(
        0x0023,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            if let Some(wk) = g.workers.list.get_mut(c.worker) {
                wk.set_pf(crate::workers::p::DIR_YAW, v);
            }
            Value::Float(v)
        }),
    );
    // Facing test: whether (x1, z1) lies within `half` of `yaw` seen from (x0, z0).
    n.register(
        0x1015,
        Native::result(|_, c| {
            let z1 = c.stack.pop_float();
            let x1 = c.stack.pop_float();
            let z0 = c.stack.pop_float();
            let x0 = c.stack.pop_float();
            let half = c.stack.pop_float();
            let yaw = c.stack.pop_float();
            Value::Int(i32::from(wrap_angle(heading(x0, z0, x1, z1) - yaw).abs() < half))
        }),
    );
    // The pad: the word, one bit of it, and a wait until the given bits are let go.
    n.register(0x0046, Native::result(|g, _| Value::Int((pad_word(g) & 0xFFFF) as i32)));
    // 004d: event 0x31 reads 0 for worker 0xb while the save's byte at offset 0xc39 has bit 0x20.
    n.register(
        0x004D,
        Native::result(|g, c| {
            let bit = c.stack.pop_int() as u32 & 31;
            let id = g.workers.list.get(c.worker).map_or(0, crate::workers::Worker::id);
            let flag = c.memory.global[0].get(0xc39).copied().unwrap_or(0);
            if g.scene == Some(0x31) && flag & 0x20 != 0 && id == 0xb {
                return Value::Int(0);
            }
            Value::Int(i32::from(pad_word(g) & 0xFFFF & (1 << bit) != 0))
        }),
    );
    n.register(
        0x022D,
        Native {
            // 85f600: done (5) once the bound pad's pressed word has the bits, else on waiting (0).
            init: Some(|_, c| c.scratch[0] = c.stack.pop_int()),
            wait: Some(|g, c| {
                g.press_awaited = (g.ticks_run, c.scratch[0] as u32 & 0xFFFF);
                if pad_word_of(&g.input) & (c.scratch[0] as u32) & 0xFFFF != 0 {
                    WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE
                } else {
                    0
                }
            }),
            result: None,
        },
    );
    // The menu's lesson script (control 6, menu/menumain.bin) and its dummy controller.
    // 01f5(on): TkMenuSetDummyControlerFlag(on ≠ 0); the result is that.
    n.register(
        0x01F5,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            g.menu_dummy.on = on;
            Value::Int(i32::from(on))
        }),
    );
    // 01f6(bit): TkMenuSetDummyControler(1 << bit): the button the menu reads next frame.
    n.register(
        0x01F6,
        Native::result(|g, c| {
            let bit = c.stack.pop_int();
            g.menu_dummy.keys = 1 << (bit & 31);
            Value::Int(bit)
        }),
    );
    // 0232(bit): the button held for eiAbmGetKeyWaitFrame() (2) frames (85a4b0 / 85a5f0: each wait sets it; done
    // when the count runs out).
    n.register(
        0x0232,
        Native {
            init: Some(|_, c| {
                let bit = c.stack.pop_int();
                c.scratch[0] = 1 << (bit & 31);
                c.scratch[1] = KEY_WAIT_FRAMES;
            }),
            wait: Some(|g, c| {
                let done = c.scratch[1] - 1 < 1;
                c.scratch[1] -= 1;
                g.menu_dummy.keys = c.scratch[0] as u32;
                if done { WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE } else { 0 }
            }),
            result: None,
        },
    );
    // 023e(on): SndSepLock(on ≠ 0): the sounds SndSepPlaySimple plays (the menus' among them) held off.
    n.register(
        0x023E,
        Native::result(|g, c| {
            let on = c.stack.pop_int();
            g.sound.seq_off = on != 0;
            Value::Int(on)
        }),
    );
    // 0233(step): 8ab260: the menu's fade step.
    n.register(
        0x0233,
        Native::result(|g, c| {
            let step = c.stack.pop_int();
            g.menu_fade_step = Some(step);
            Value::Int(step)
        }),
    );
    // 022b: ten frames, then until the Sphere Grid runs (eiAbmIsRun, 85efb0).
    n.register(
        0x022B,
        Native {
            init: Some(|_, c| {
                c.scratch[0] = 0;
                c.scratch[1] = 10;
            }),
            wait: Some(|g, c| match c.scratch[0] {
                0 if c.scratch[1] != 0 => {
                    c.scratch[1] -= 1;
                    0
                }
                0 => {
                    c.scratch[0] = 1;
                    0
                }
                _ if g.grid_running => WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE,
                _ => 0,
            }),
            result: None,
        },
    );
    // Buttons held: the word and one bit of it; one bit of the pressed word as the pad gives it.
    n.register(
        0x0044,
        Native::result(|g, _| {
            steering_read(g, 12);
            Value::Int((held_word(g) & 0xFFFF) as i32)
        }),
    );
    n.register(
        0x004C,
        Native::result(|g, c| {
            let bit = c.stack.pop_int() as u32 & 31;
            steering_read(g, bit);
            Value::Int(i32::from(held_word(g) & 0xFFFF & (1 << bit) != 0))
        }),
    );
    // 0050(bit): a bit of the held word as the pad gives it (no key remap); 0047: the buttons let go this frame
    // (the remapped released word).
    n.register(
        0x0050,
        Native::result(|g, c| {
            let bit = c.stack.pop_int() as u32 & 31;
            steering_read(g, bit);
            Value::Int(i32::from(held_word(g) & 0xFFFF & (1 << bit) != 0))
        }),
    );
    n.register(0x0047, Native::result(|g, _| Value::Int((g.pad_released & 0xFFFF) as i32)));
    n.register(
        0x0051,
        Native::result(|g, c| {
            let bit = c.stack.pop_int() as u32 & 31;
            Value::Int(i32::from(pad_word(g) & 0xFFFF & (1 << bit) != 0))
        }),
    );
    // The stick's angle from its two bytes (centre 0x80), 0 inside the dead zone (and 1e-6 for an angle of 0).
    n.register(
        0x014E,
        Native::result(|_, c| {
            let y = c.stack.pop_int() - 0x80;
            let x = c.stack.pop_int() - 0x80;
            let dead = c.stack.pop_int();
            if x * x + y * y < dead * dead {
                return Value::Float(0.0);
            }
            let a = (y as f32).atan2(x as f32);
            Value::Float(if a == 0.0 { 1e-6 } else { a })
        }),
    );
    // 019f(strict): whether the player has control (or took it through the alternate switch); with `strict`, not
    // while control is held off.
    n.register(
        0x019F,
        Native::result(|g, c| {
            let strict = c.stack.pop_int() != 0;
            let on = FieldState::had_control(g.workers.sys.state) && !(strict && g.control_blocked());
            Value::Int(i32::from(on))
        }),
    );
    // 00df(sound): play a sequence sound, in the middle at full volume; 00e0(sound): stop it. The result is the
    // sound.
    n.register(
        0x00DF,
        Native::result(|g, c| {
            let sound = c.stack.pop_int();
            g.sound.play_simple_pub(sound, 0x3f, 0x7f);
            Value::Int(sound)
        }),
    );
    n.register(
        0x00E0,
        Native::result(|g, c| {
            let sound = c.stack.pop_int();
            g.sound.stop_sequence(sound);
            Value::Int(sound)
        }),
    );
    // 00e9(on): the scripts' own switch in the message byte (00ea reads it; nothing else does); 0177(on): the
    // caller's +0x36 bit 6, and bit 15 when on (a run gate of atel_run_worker). The result is on ≠ 0.
    n.register(
        0x00E9,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            let s = &mut g.workers.sys;
            crate::workers::set_flag(&mut s.message, crate::workers::message::SCRIPT_SWITCH, on);
            Value::Int(i32::from(on))
        }),
    );
    n.register(
        0x0177,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            if let Some(w) = g.workers.list.get_mut(c.worker) {
                let f2 = w.flags2() & !0x40 | u16::from(on) << 6 | if on { 0x8000 } else { 0 };
                w.set_u16(crate::workers::FLAGS2, f2);
            }
            Value::Int(i32::from(on))
        }),
    );
}

fn register_treasure(n: &mut Natives<FieldState>) {
    // 015b(window, treasure): the treasure given (MsFieldItemGet), then the system message window with
    // battle-end text 0x4016 equipment / 0x4017 key item / 0x4018 or 0x4019 one or more of an item / 0x401a gil
    // (else 0x401d); value slot 0 (type 0) the name, slot 1 (type 1) the count or the gil. Wait: the
    // message wait each frame; once it reports done, one frame (the menu 0x10001 asked for when the equipment did
    // not fit), then done. The end: the system's +3 bit 2 off, control checked again; 1.
    // Scratch: window, step, the equipment did not fit.
    n.register(
        0x015B,
        Native {
            init: Some(|g, c| {
                g.sound.play_simple_pub(0x8000_0026u32 as i32, 0x3f, 0x7f);
                g.workers.sys.holds |= crate::workers::holds::SYSTEM_WINDOW;
                let index = c.stack.pop_int();
                let w = window(c);
                let got = give_treasure(g, &mut c.memory.global[0], index);
                let image = &c.memory.global[0];
                let variant = crate::items::text_variant(image);
                // (Each found after another takes its place in the message.)
                let (mut text, mut name, mut number) = (0x401d, None, None);
                if let Some(t) = g.items.clone() {
                    if let Some((id, n)) = got.item {
                        text = if n == 1 { 0x4018 } else { 0x4019 };
                        name = Some(g.texts.item_name(&t.items, u32::from(id), variant));
                        number = Some(i32::from(n));
                    }
                    if let Some(id) = got.key_item {
                        text = 0x4017;
                        name = Some(g.texts.key_item_name(&t.key_items, u32::from(id), variant));
                    }
                    if let Some(e) = &got.equipment {
                        text = 0x4016;
                        let id = u32::from(u16::from_le_bytes([e[0], e[1]]));
                        name = Some(g.texts.equipment_name(&t.equipment_names, id, e[4], variant));
                    }
                }
                if got.gil != 0 {
                    (text, number) = (0x401a, Some(got.gil));
                }
                let win = &mut g.windows[w];
                if win.values.len() < 0x20 {
                    win.values.resize(0x20, (0xff, -1));
                }
                win.values[0].0 = 0;
                win.values[1].0 = 1;
                if let Some(v) = number {
                    win.values[1].1 = v;
                }
                if let Some(v) = name {
                    win.values[0].1 = v as i32;
                }
                system_message(g, image, w, text);
                c.scratch[0] = w as i32;
                c.scratch[1] = 0;
                c.scratch[2] = i32::from(got.full);
            }),
            wait: Some(|g, c| {
                let r = msg_wait(g, c.scratch[0] as usize);
                match c.scratch[1] {
                    0 => {
                        if r & WAIT_DONE != 0 {
                            c.scratch[1] = 1;
                        }
                        0
                    }
                    1 => {
                        if c.scratch[2] != 0 {
                            g.menu = Some(MenuRequest { mode: menu_mode::FULL_BAG, open: false });
                        }
                        c.scratch[1] = 2;
                        0
                    }
                    _ => WAIT_DONE,
                }
            }),
            result: Some(|g, _| {
                g.workers.sys.holds &= !crate::workers::holds::SYSTEM_WINDOW;
                g.control_refresh();
                Value::Int(1)
            }),
        },
    );
    // 01a7(treasure): the same without a message. Wait: done at once (and on this frame) when
    // everything fit; else the menu 0x10001 is asked for, then done the frame after. The result is 1.
    n.register(
        0x01A7,
        Native {
            init: Some(|g, c| {
                let index = c.stack.pop_int();
                let got = give_treasure(g, &mut c.memory.global[0], index);
                c.scratch[1] = 0;
                c.scratch[2] = i32::from(got.full);
            }),
            wait: Some(|g, c| {
                if c.scratch[2] == 0 {
                    return WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE;
                }
                if c.scratch[1] == 0 {
                    g.menu = Some(MenuRequest { mode: menu_mode::FULL_BAG, open: false });
                    c.scratch[1] = 1;
                    return 0;
                }
                WAIT_DONE
            }),
            result: Some(|g, c| {
                // 798b60: the buffer cleared when it was kept.
                if c.scratch[2] != 0 {
                    g.battle_earned = None;
                }
                Value::Int(1)
            }),
        },
    );
}

/// The system message window of 015b and 0216, after their value slots: battle-end text `text`
/// (TkBtlEndGetText: field variant · 4) placed by 0065 at (0x100, 0xd0) aligned 4, frame style 0 (+0x20), the
/// text with +0x16 = 0 and flags +0x18 = 0, opened (006a mode 0); control checked again and the message
/// wait's mode bit (+0x1d |= 0x10).
pub(crate) fn system_message(g: &mut FieldState, image: &[u8], w: usize, text: u32) {
    let variant = crate::items::text_variant(image);
    let bytes = g
        .items
        .clone()
        .and_then(|t| {
            crate::items::ItemTables::text_bytes(&t.messages, text as u16, if variant { 4 } else { 0 })
                .map(<[u8]>::to_vec)
        })
        .unwrap_or_default();
    if let Some(cs) = g.charset.clone() {
        g.messages.push(message_from_bytes(bytes, 0, &cs));
    }
    let m = g.messages.len().checked_sub(1);
    let (x, y) = window_place(g, 0x100, 0xd0);
    let win = &mut g.windows[w];
    win.x = x;
    win.y = y;
    win.align = 4;
    win.style = Some(0);
    win.message = m;
    win.entry_counts = 0;
    win.flags = 0;
    msg_open(g, image, w, 0);
    g.control_refresh();
    msg_wait_init(g, w);
}

/// The message wait (0084): the window and a value; done once the window has closed (msg_wait); the result
/// closes it (again) and is 0.
pub(crate) fn message_wait() -> Native<FieldState> {
    Native {
        init: Some(|g, c| {
            let _b = c.stack.pop_int();
            let w = window(c);
            c.scratch[0] = w as i32;
            msg_wait_init(g, w);
        }),
        wait: Some(|g, c| msg_wait(g, c.scratch[0] as usize)),
        result: Some(|g, c| {
            msg_to::close(g, c.scratch[0] as usize);
            Value::Int(0)
        }),
    }
}

/// The choice wait (007d): the window (mode bit 5); done once it has closed; the result closes it and is the pick
/// (−1 none).
fn choice_native() -> Native<FieldState> {
    Native {
        init: Some(|g, c| {
            let w = window(c);
            c.scratch[0] = w as i32;
            c.scratch[1] = -1;
            g.windows[w].mode |= 0x20;
        }),
        wait: Some(choice_wait),
        result: Some(|g, c| {
            msg_to::close(g, c.scratch[0] as usize);
            Value::Int(c.scratch[1] as i16 as i32)
        }),
    }
}

/// Workers turned off (they stop running, but keep their requests) and on again.
fn register_workers(n: &mut Natives<FieldState>) {
    // 00a7 / 00a8(w): worker by index (negative or past the last → 0), +0x34 bit 1 cleared / set.
    fn set(g: &FieldState, c: &mut NativeCall, on: bool) -> Value {
        let w = target(g, c);
        c.effects.push(aerugo_script::vm::Effect::Enable(w, on));
        Value::Int(0)
    }
    n.register(0x00A7, Native::result(|g, c| set(g, c, false)));
    n.register(0x00A8, Native::result(|g, c| set(g, c, true)));
}

/// Player control on and off, and the player's talk reach.
fn register_control(n: &mut Natives<FieldState>) {
    n.register(
        0x005D,
        Native::result(|g, _| {
            g.control_on();
            Value::Int(1)
        }),
    );
    n.register(
        0x005E,
        Native::result(|g, _| {
            g.control_off();
            Value::Int(0)
        }),
    );
    n.register(
        0x0192,
        Native::result(|g, c| {
            g.talk_reach = c.stack.pop_float();
            Value::Int(0)
        }),
    );
}

/// Natives that set values for engine parts: save bytes, event and sound switches, the character ID effect
/// tables, the cloth wind, character values and flag bits, the fog read-back.
fn register_engine_values(n: &mut Natives<FieldState>) {
    // Save image bytes 0x12 (00bb) and 0x11 (00bc); the value comes back.
    fn save_byte(c: &mut NativeCall, at: usize) -> Value {
        let v = c.stack.pop_int();
        if let Some(b) = c.memory.global[0].get_mut(at) {
            *b = v as u8;
        }
        Value::Int(v)
    }
    n.register(0x00BB, Native::result(|_, c| save_byte(c, 0x12)));
    n.register(0x00BC, Native::result(|_, c| save_byte(c, 0x11)));
    // 00f2(on) (857850 → AtelSetGuideMapDrawFlag 870190): the guide map's draw switch of the system's holds byte;
    // the switch before comes back.
    n.register(
        0x00F2,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            let holds = &mut g.workers.sys.holds;
            let old = *holds & crate::workers::holds::GUIDE_MAP_DRAW != 0;
            crate::workers::set_flag(holds, crate::workers::holds::GUIDE_MAP_DRAW, on);
            Value::Int(i32::from(old))
        }),
    );
    // Sound switch n on; returns 1.
    n.register(
        0x0151,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            g.engine.sound_switches |= 1 << (v as u32 & 31);
            Value::Int(1)
        }),
    );
    // Event bit n on; on scene 0x5e in room 0x186 (the save image's u16 at 0xbec), 9 also sets a switch and 10
    // clears it.
    n.register(
        0x017A,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let room = c.memory.global[0].get(0xBEC..0xBEE).map(|b| u16::from_le_bytes([b[0], b[1]]));
            if g.scene == Some(0x5E) && room == Some(0x186) {
                if v == 10 {
                    g.engine.unread_scene_switch = false;
                } else if v == 9 {
                    g.engine.unread_scene_switch = true;
                }
            }
            g.engine.event_bits |= 1 << (v as u32 & 31);
            Value::Int(v)
        }),
    );
    // The screen copy switch (bit 0); the old one comes back.
    n.register(
        0x4014,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let old = g.engine.screen_copy;
            g.engine.screen_copy = v & 1 != 0;
            Value::Int(i32::from(old))
        }),
    );
    // Character ID effect variable i = v (4017); the current set's effect byte i = v (403b).
    n.register(
        0x4017,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let i = c.stack.pop_int().max(0) as usize;
            if g.engine.id_vars.len() <= i {
                g.engine.id_vars.resize(i + 1, 0);
            }
            g.engine.id_vars[i] = v;
            Value::Int(0)
        }),
    );
    n.register(
        0x403B,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let i = c.stack.pop_int();
            g.engine.set_id_effect(i, v as u8);
            Value::Int(0)
        }),
    );
    // The cloth wind (x, y, z).
    n.register(
        0x4036,
        Native::result(|g, c| {
            let z = c.stack.pop_float();
            let y = c.stack.pop_float();
            let x = c.stack.pop_float();
            g.engine.cloth_wind = Some([x, y, z]);
            Value::Int(0)
        }),
    );
    // Character values on the worker's body record (none: nothing): 5017 +0x182 byte, 505f +0x726 short, 5085
    // +0x17c; 5029 swaps +0x183 (the old value back, as a signed byte), 502a / 5069 bits 11 / 20 of +0x194 (the old
    // bit back); 5057(worker, v) bit 0 of another worker's body (by index); 5087: every body with bit 0 clear gets
    // bit 3.
    fn body(g: &mut FieldState, w: usize) -> Option<&mut crate::chr::Chr> {
        g.chrs.get_mut(w).and_then(Option::as_mut)
    }
    n.register(
        0x5017,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            if let Some(ch) = body(g, c.worker) {
                ch.set_u8(crate::chr::HEIGHT_MODE, v as u8);
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x505F,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            if let Some(ch) = body(g, c.worker) {
                ch.set_u16(crate::chr::NEXT_PLAYS, v as u16);
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x5085,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            if let Some(ch) = body(g, c.worker) {
                ch.set_f32(0x17c, v);
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x5029,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let Some(ch) = body(g, c.worker) else { return Value::Int(0) };
            let old = ch.u8(0x183) as i8;
            ch.set_u8(0x183, v as u8);
            Value::Int(i32::from(old))
        }),
    );
    fn swap_bit(ch: &mut crate::chr::Chr, bit: u32, v: i32) -> Value {
        let f = ch.u32(crate::chr::FLAGS);
        ch.set_u32(crate::chr::FLAGS, f & !(1 << bit) | ((v as u32) & 1) << bit);
        Value::Int((f >> bit & 1) as i32)
    }
    n.register(
        0x502A,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            body(g, c.worker).map_or(Value::Int(0), |ch| swap_bit(ch, 11, v))
        }),
    );
    n.register(
        0x5069,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            body(g, c.worker).map_or(Value::Int(0), |ch| swap_bit(ch, 20, v))
        }),
    );
    n.register(
        0x5057,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let i = c.stack.pop_int();
            // The worker by index: negative or past the last is worker 0.
            let w = usize::try_from(i).ok().filter(|&w| w < g.workers.list.len()).unwrap_or(0);
            body(g, w).map_or(Value::Int(0), |ch| swap_bit(ch, 0, v))
        }),
    );
    n.register(
        0x5087,
        Native::result(|g, _| {
            let attached = g.attachments.iter_mut().flatten().flatten().map(|a| &mut a.chr);
            for ch in g.chrs.iter_mut().flatten().chain(attached).filter(|ch| ch.u8(2) != 0) {
                let f = ch.u32(crate::chr::FLAGS);
                if f & 1 == 0 {
                    ch.set_u32(crate::chr::FLAGS, f | 8);
                }
            }
            Value::Int(0)
        }),
    );
    // 0105: nothing, a wait that ends at once, 1 (atel_n0105_init / _wait / _call_i: 859d70 / 859df0 / 859ee0).
    n.register(
        0x0105,
        Native { init: Some(|_, _| {}), wait: Some(|_, _| 5), result: Some(|_, _| Value::Int(1)) },
    );
}

/// Natives of the field slice: actors, movement, turning, messages, camera, worker queries.
/// Register every field native Aerugo implements.
pub fn register(n: &mut Natives<FieldState>) {
    register_engine_values(n);
    register_treasure(n);
    register_queries(n);
    register_menus(n);
    register_settings(n);
    register_engine_settings(n);
    register_worker_switches(n);
    register_fixed_results(n);
    // 0033(index): a worker's id (+0x2e): the caller's for a negative index, else the worker's at the index
    // (atel_worker_by_index: past the last is worker 0).
    n.register(
        0x0033,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            let n = g.workers.list.len();
            let index = if i < 0 {
                c.worker
            } else if (i as usize) < n {
                i as usize
            } else {
                0
            };
            Value::Int(g.workers.list.get(index).map_or(0, |w| i32::from(w.id())))
        }),
    );
    // Actors: bind a character model (0134 is the same native).
    fn bind_model(g: &mut FieldState, c: &mut NativeCall) -> Value {
        let id = c.stack.pop_int();
        // (019d(0) first: the body the worker had goes, with all it held.)
        sys_natives::unbind(g, c.worker, false);
        // (The body is a new record: nothing the last one was given stays.)
        let (parts_hidden, parts_alpha) = made_parts(id as u16);
        let a = g.actor(c.worker);
        *a = Actor {
            model: Some(id as u16),
            bind_kind: 1,
            bind_id: id as u16,
            parts_hidden,
            parts_alpha,
            pos: a.pos,
            yaw: a.yaw,
            params: a.params,
            character: a.character,
            flags: a.flags,
            level: a.level,
            ..Actor::default()
        };
        g.bind_motions(c.worker, id as u16);
        // A new character record; the body faces the worker's heading of travel and stands where the worker is.
        if g.chrs.len() <= c.worker {
            g.chrs.resize(c.worker + 1, None);
        }
        g.cloth_gone(c.worker);
        let mut ch = g.allocate_body(id as u16);
        ch.set_i32(0x190, i32::from(g.workers.list.get(c.worker).map_or(0, crate::workers::Worker::id)));
        // The body takes the worker's slot (+0xaf), and a slot below 16 names the worker.
        if let Some(wk) = g.workers.list.get(c.worker) {
            let slot = wk.u8(0xaf);
            ch.set_u8(0x184, slot);
            if slot < 16 {
                g.workers.sys.body_slots[usize::from(slot)] = i32::from(wk.id());
            }
        }
        g.chrs[c.worker] = Some(ch);
        g.sync_bind(c.worker);
        if let Some(wk) = g.workers.list.get(c.worker) {
            let (pos, dir) = (wk.position(), wk.pf(crate::workers::p::DIR_YAW));
            if let Some(ch) = g.chrs[c.worker].as_mut() {
                ch.set_facing(dir);
                ch.set_f32(crate::chr::HEADING, dir);
            }
            worker_natives::place_worker(g, &mut c.memory.global[0], c.worker, pos, false);
        }
        Value::Int(0)
    }
    n.register(0x0001, Native::result(bind_model));
    n.register(0x0134, Native::result(bind_model));
    // 0203(model): the model's data read (resident motions, data; done at once here), then 0001 with it and the
    // worker's reading bit cleared; returns 0001's result.
    n.register(
        0x0203,
        Native {
            init: Some(|_, c| c.scratch[0] = c.stack.pop_int()),
            wait: Some(|_, _| 1),
            result: Some(|g, c| {
                c.stack.push(Value::Int(c.scratch[0]));
                bind_model(g, c)
            }),
        },
    );
    // Bind the worker to a thing of kind 3 (0003) or 4 (0004), by number.
    fn bind(g: &mut FieldState, c: &mut NativeCall, kind: u8) -> Value {
        let v = c.stack.pop_int();
        let a = g.actor(c.worker);
        a.bind_kind = kind;
        a.bind_id = v as u16;
        g.sync_bind(c.worker);
        Value::Int(0)
    }
    n.register(0x0003, Native::result(|g, c| bind(g, c, 3)));
    n.register(0x0004, Native::result(|g, c| bind(g, c, 4)));
    // The entrance the party arrived by (the save image's byte 0xC) or a given one (below 0: that one too):
    // position, height, depth, heading, entry.
    fn entrance(g: &FieldState, c: &NativeCall, index: Option<i32>) -> aerugo_formats::script::Entrance {
        let current = i32::from(c.memory.global[0].get(ENTRANCE_INDEX).copied().unwrap_or(0));
        let i = index.filter(|&i| i >= 0).unwrap_or(current);
        usize::try_from(i)
            .ok()
            .and_then(|i| g.entrances.get(i))
            .or(g.entrances.first())
            .copied()
            .unwrap_or_default()
    }
    n.register(0x0080, Native::result(|g, c| Value::Float(entrance(g, c, None).pos[0])));
    n.register(0x0081, Native::result(|g, c| Value::Float(entrance(g, c, None).pos[1])));
    n.register(0x0082, Native::result(|g, c| Value::Float(entrance(g, c, None).pos[2])));
    n.register(0x0083, Native::result(|g, c| Value::Float(entrance(g, c, None).yaw)));
    fn indexed(g: &mut FieldState, c: &mut NativeCall) -> aerugo_formats::script::Entrance {
        let i = c.stack.pop_int();
        entrance(g, c, Some(i))
    }
    n.register(0x00BF, Native::result(|g, c| Value::Float(indexed(g, c).pos[0])));
    n.register(0x00C0, Native::result(|g, c| Value::Float(indexed(g, c).pos[1])));
    n.register(0x00C1, Native::result(|g, c| Value::Float(indexed(g, c).pos[2])));
    n.register(0x00C2, Native::result(|g, c| Value::Float(indexed(g, c).yaw)));
    n.register(0x00C9, Native::result(|g, c| Value::Int(i32::from(indexed(g, c).entry as i16))));
    // Player speeds (1 walking, 2 running, 0x12 in water; others not used here).
    n.register(
        0x4016,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            match c.stack.pop_int() {
                1 => g.control.walk_speed = v,
                2 => g.control.run_speed = v,
                0x12 => g.control.swim_speed = v,
                _ => {}
            }
            Value::Int(0)
        }),
    );
    // 5039(v): the body's collision radius base +0x4e4 = v (0 or below: the model block's +0x1c); the old one
    // back; without a body 0.
    n.register(
        0x5039,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            let w = c.worker;
            let model = g.actors.get(w).and_then(|a| a.model);
            let base = model.and_then(|m| g.model_radii.get(&m).copied().flatten());
            let Some(ch) = g.chrs.get_mut(w).and_then(Option::as_mut) else { return Value::Float(0.0) };
            let old = ch.f32(0x4e4);
            let v = if v.is_nan() || v > 0.0 { v } else { base.unwrap_or(old) };
            ch.set_f32(0x4e4, v);
            Value::Float(old)
        }),
    );
    // 0126(x, y, z): the worker placed as 0013 does, with the set's flag 1; on event 0x9f a z between
    // −35.6 and −35.5 also raises the music flag.
    n.register(
        0x0126,
        Native::result(|g, c| {
            let [x, y, z] = pop3(c);
            if g.scene == Some(0x9f) && -35.6 < z && z < -35.5 {
                g.sound.music_0x25 = true;
            }
            worker_natives::place_worker(g, &mut c.memory.global[0], c.worker, [x, y, z], true);
            Value::Int(0)
        }),
    );
    // 5008 / 500d(v) (a78ac0 / a78df0 → 82b2c0 → chr_set_hide_bits 82ba30(chr, v, 1)): the body's hide bit
    // (+0x180 bit 0 = v; showing it marks +0x820 bit 2). In battle 0x02370000 (782970: a battle running, the
    // area id << 16 + the formation's id) on map 0x21e8 body 0x108a never hides.
    for id in [0x5008u16, 0x500D] {
        n.register(
            id,
            Native::result(|g, c| {
                let v = c.stack.pop_int();
                let w = c.worker;
                let kept_shown = battle_id(g) == 0x0237_0000 && g.map_id == 0x21e8;
                if let Some(ch) = g.chrs.get_mut(w).and_then(Option::as_mut) {
                    let v = if kept_shown && ch.u16(0) == 0x108a { 0 } else { v };
                    let b = ch.u8(0x180);
                    if v == 0 {
                        ch.set_u32(0x820, ch.u32(0x820) | 4);
                        ch.set_u8(0x180, b & !1);
                    } else {
                        ch.set_u8(0x180, b | 1);
                    }
                }
                Value::Int(0)
            }),
        );
    }
    // Movies. Open (number, flags): loaded paused, flag 0x2000 keeps the last picture up; open and play at once (b00a).
    n.register(
        0xB000,
        Native { init: Some(|g, c| open_movie(g, c, false)), ..Native::result(|_, _| Value::Int(0)) },
    );
    n.register(
        0xB00A,
        Native { init: Some(|g, c| open_movie(g, c, true)), ..Native::result(|_, _| Value::Int(0)) },
    );
    // Play the opened movie; its first frame shows this tick.
    n.register(
        0xB009,
        Native::result(|g, _| {
            if let Some(m) = &mut g.movie {
                m.playing = true;
                m.elapsed = 1;
            }
            Value::Int(0)
        }),
    );
    // Wait for the end, then close.
    n.register(
        0xB001,
        Native {
            init: None,
            wait: Some(|g, _| if g.movie.as_ref().is_some_and(|m| m.playing) { 0 } else { 5 }),
            result: Some(|g, _| {
                movie_camera_off(g);
                g.movie = None;
                Value::Int(0)
            }),
        },
    );
    // Stop (76ea50) and close: its wait (76ea60) ends the film camera (as b001's end does) and is done at once, ending
    // the worker's turn.
    n.register(
        0xB004,
        Native {
            // (6437f0(0): the last picture is not kept.)
            init: Some(|g, _| {
                if let Some(m) = &mut g.movie {
                    m.holds_last = false;
                }
            }),
            wait: Some(|g, _| {
                movie_camera_off(g);
                g.movie = None;
                aerugo_script::vm::WAIT_DONE
            }),
            result: Some(|_, _| Value::Int(0)),
        },
    );
    // b00b (76ec30 → 6da240): wait until the movie no longer plays or shows its last picture; only movie 0x34 is closed
    // here (76ec40), the others stay up for b004.
    n.register(
        0xB00B,
        Native {
            init: None,
            wait: Some(|g, _| {
                let on =
                    g.movie.as_ref().is_some_and(|m| m.playing && m.frames.is_none_or(|f| m.elapsed < f));
                if on { 0 } else { 5 }
            }),
            result: Some(|g, _| {
                if g.movie.as_ref().is_some_and(|m| m.number == 0x34) {
                    g.movie = None;
                }
                Value::Int(0)
            }),
        },
    );
    // Frames shown so far; the movie's length.
    n.register(0xB003, Native::result(|g, _| Value::Int(g.movie.as_ref().map_or(0, |m| m.elapsed as i32))));
    n.register(
        0xB00C,
        Native::result(|g, _| Value::Int(g.movie.as_ref().and_then(|m| m.frames).map_or(0, |f| f as i32))),
    );
    // Calls the original leaves empty (status, pause, channel, volume, debug start, overlay, palette) or that
    // only switch drawing off.
    // b00d (76ebd0): the scene is no longer drawn over the film ([c40e2c] = 0).
    n.register(
        0xB00D,
        Native::result(|g, _| {
            if let Some(m) = &mut g.movie {
                m.scene_over = false;
            }
            Value::Int(0)
        }),
    );
    for id in [0xB002, 0xB005, 0xB006, 0xB007, 0xB008, 0xB00E, 0xB00F] {
        n.register(id, Native::result(|_, _| Value::Int(0)));
    }
    // How many more times the motion plays (0: once; 0xFF: for ever): 5022(n) → 837570 (body +0x737 = n; without
    // a body nothing). Its speed (0x100 normal): 5021.
    n.register(
        0x5022,
        Native::result(|g, c| {
            let n = c.stack.pop_int();
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                ch.set_u8(crate::chr::PLAY_COUNT, n as u8);
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x5021,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                ch.set_i16(crate::chr::MOTION_SPEED, v as i16);
            }
            Value::Int(0)
        }),
    );
    // The waits for a motion (5003, 501e): while the body plays a motion a script set (+0x736),
    // then done on this frame (5); without a body they never end. (501e also counts frames in while
    // == 1, a counter nothing in the field reads.)
    for id in [0x5003u16, 0x501E] {
        n.register(
            id,
            Native {
                init: None,
                wait: Some(|g, c| {
                    let Some(ch) = g.chrs.get(c.worker).and_then(Option::as_ref) else { return 0 };
                    // The original ends when the body exists and +0x736 is 0. No body waits forever.
                    if motion_wait_done(true, ch.u8(0x736)) {
                        WAIT_DONE | aerugo_script::vm::WAIT_CONTINUE
                    } else {
                        0
                    }
                }),
                result: None,
            },
        );
    }
    n.register(
        0x5000,
        Native::result(|g, c| {
            let m = c.stack.pop_int();
            g.set_motion(c.worker, m);
            Value::Int(0)
        }),
    );
    // Motions: the motion a body plays (the renderer picks it from the body's motion groups).
    for id in [0x501Bu16, 0x5040] {
        n.register(
            id,
            Native::result(|g, c| {
                let m = c.stack.pop_int();
                g.set_motion(c.worker, m);
                Value::Int(0)
            }),
        );
    }
    n.register(
        0x5047,
        Native::result(|g, c| {
            let m = c.stack.pop_int();
            let w = target(g, c);
            g.set_motion(w, m);
            Value::Int(0)
        }),
    );
    // A character's motion slot (5025(slot, motion); −1: the slot's default).
    n.register(
        0x5025,
        Native::result(|g, c| {
            let motion = c.stack.pop_int();
            let slot = c.stack.pop_int();
            if let (Ok(slot), Some(ch)) =
                (usize::try_from(slot), g.chrs.get_mut(c.worker).and_then(Option::as_mut))
            {
                ch.set_motion_slot(slot, motion);
            }
            Value::Int(0)
        }),
    );
    // The speed above which a moving character runs (5028; 0 or less: 18); the result is the old one.
    n.register(
        0x5028,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            let ch = g.chrs.get_mut(c.worker).and_then(Option::as_mut);
            Value::Float(ch.map_or(0.0, |ch| ch.set_run_threshold(v)))
        }),
    );
    // A character's texture animation (5078(kind, value)): kind 4 sets the face pattern (value's low byte) and its
    // flags (next byte).
    n.register(
        0x5078,
        Native::result(|g, c| {
            let value = c.stack.pop_int();
            let kind = c.stack.pop_int();
            if kind == 4 {
                let a = g.actors.get(c.worker).and_then(|a| a.model);
                let sprites = a.and_then(|m| g.model_faces.get(&m)).and_then(|f| f.1.clone());
                let actor = g.actor(c.worker);
                if let Some((_, f)) = &mut actor.face {
                    let mut reports = Vec::new();
                    f.set_pattern((value & 0xFF) as u8, ((value >> 8) & 0xFF) as u8, &mut reports);
                    if let Some(s) = sprites {
                        face::apply_reports(&mut actor.face_layers, &s, &reports);
                    }
                }
            }
            Value::Int(0)
        }),
    );
    // The character engine's mode (5013(m): body +0x185 and +0x186 = m; 0 on the ground, 2 in
    // water; without a body nothing) and the water level (4001).
    n.register(
        0x5013,
        Native::result(|g, c| {
            let m = c.stack.pop_int();
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                ch.set_u8(crate::chr::MODE, m as u8);
                ch.set_u8(crate::chr::MOVE_MODE, m as u8);
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x4001,
        Native::result(|g, c| {
            // 836640: the water level and the second water height.
            g.water_level = c.stack.pop_float();
            g.chr_globals.second_water_height = g.water_level;
            Value::Int(0)
        }),
    );
    // Stopping the motion (5005 / 5020: chr_motion_stop body +0x730 = 1, +0x736 = 0, +0x728 = 0; without a
    // body nothing): the character engine picks its own again.
    for id in [0x5005u16, 0x5020] {
        n.register(
            id,
            Native::result(|g, c| {
                if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                    ch.stop_motion();
                }
                Value::Int(0)
            }),
        );
    }
    // Blending: the frames the next motion start blends over (5034; 0: none), and the length the next motion
    // set takes (505c; −1: the default 4, 0: none).
    n.register(
        0x5034,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                ch.set_blend(v);
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x505C,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                ch.set_next_blend(v);
            }
            Value::Int(0)
        }),
    );
    // Motion files: the event's (5001(n)), a character's resident file (5010(character, n)); dropping a resident
    // file of the worker's character (5011(n)) or of any (503b(character, n)), an event's (503c(n)).
    n.register(
        0x5001,
        Native::result(|g, c| {
            let n = c.stack.pop_int();
            g.read_motion_file((1, n as u16, 0));
            Value::Int(0)
        }),
    );
    n.register(
        0x5010,
        Native::result(|g, c| {
            let n = c.stack.pop_int();
            let chr = c.stack.pop_int();
            g.read_motion_file((0, n as u16, chr as u16));
            Value::Int(0)
        }),
    );
    n.register(
        0x5011,
        Native::result(|g, c| {
            let n = c.stack.pop_int();
            if let Some(m) = g.actors.get(c.worker).filter(|a| a.player.is_some()).and_then(|a| a.model) {
                g.motion_groups.remove((0, n as u16, m));
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x503B,
        Native::result(|g, c| {
            let n = c.stack.pop_int();
            let chr = c.stack.pop_int();
            if g.actors.get(c.worker).is_some_and(|a| a.player.is_some()) {
                g.motion_groups.remove((0, n as u16, chr as u16));
            }
            Value::Int(0)
        }),
    );
    n.register(
        0x503C,
        Native::result(|g, c| {
            let n = c.stack.pop_int();
            g.motion_groups.remove((1, n as u16, 0));
            Value::Int(0)
        }),
    );
    // The alternative motion clock.
    n.register(
        0x4022,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            g.alt_clock = v != 0;
            Value::Int(0)
        }),
    );
    // The party character a worker plays (actors only); character 0 is taken as the player until the
    // native that names the player is known.
    // 0042(n): the worker's party character (kind 1 workers: +0x40 = n and the body's battle character
    // number), its switch on when n is 0, control rechecked; the slot (n below 8, else 15) goes to the body and
    // the party slot table unless the script mode is set.
    n.register(
        0x0042,
        Native::result(|g, c| {
            let n = c.stack.pop_int();
            if c.kind == 1 {
                if let Some(wk) = g.workers.list.get_mut(c.worker) {
                    wk.set_i32(0x40, n);
                }
                g.actor(c.worker).character = u8::try_from(n).ok();
            }
            g.worker_switch(c.worker, n == 0);
            g.control_recheck();
            let slot = if (n as u32) < 8 { n as u8 } else { 0xf };
            if g.workers.sys.script_mode == 0 {
                if let Some(wk) = g.workers.list.get_mut(c.worker) {
                    wk.set_u8(0xaf, slot);
                }
                if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                    ch.set_u8(0x184, slot);
                }
                if slot < 16 {
                    let id = g.workers.list.get(c.worker).map_or(0, crate::workers::Worker::id);
                    g.workers.sys.body_slots[usize::from(slot)] = i32::from(id);
                }
            }
            Value::Int(n)
        }),
    );
    n.register(
        0x00C5,
        Native::result(|g, c| {
            let mut v = [0; 4];
            for k in (0..4).rev() {
                v[k] = c.stack.pop_int();
            }
            g.actor(c.worker).params = v;
            Value::Int(0)
        }),
    );
    n.register(
        0x00C7,
        Native::result(|g, c| {
            let i = c.stack.pop_int().clamp(0, 3) as usize;
            Value::Int(g.actor(c.worker).params[i])
        }),
    );
    // Random numbers from stream 2: 00a9 the low 16 bits, 00a6(n) (bits · max(n, 1), unsigned) >> 16.
    n.register(0x00A9, Native::result(|g, _| Value::Int((g.random() & 0xFFFF) as i32)));
    n.register(
        0x00A6,
        Native::result(|g, c| {
            let n = c.stack.pop_int().max(1);
            Value::Int(((g.random() & 0xFFFF).wrapping_mul(n as u32) >> 16) as i32)
        }),
    );
    // Map change: target and entrance; the session carries it out between ticks.
    // (00ab is the same native: (target, entrance, 1).)
    // 0011 / 00ab(target, entrance): a map change with the save's fade; 010b / 010c without (map_change.rs).
    for id in [0x0011u16, 0x00AB] {
        n.register(
            id,
            Native::result(|g, c| {
                let entrance = c.stack.pop_int() as i8;
                let target = c.stack.pop_int();
                map_change::request(g, c, target, entrance, true);
                Value::Int(0)
            }),
        );
    }
    for id in [0x010Bu16, 0x010C] {
        n.register(
            id,
            Native::result(|g, c| {
                let entrance = c.stack.pop_int() as i8;
                let target = c.stack.pop_int();
                map_change::request(g, c, target, entrance, false);
                Value::Int(0)
            }),
        );
    }
    // Messages: text, position, open, wait for the player, close.
    // 0064(window, message): the text (keeps the message), +0x16 its choice and digit word.
    n.register(
        0x0064,
        Native::result(|g, c| {
            let msg = c.stack.pop_int();
            let w = window(c);
            g.last_text = msg;
            let word = usize::try_from(msg).ok().and_then(|m| g.messages.get(m)).map_or(0, |m| m.word);
            g.windows[w].message = usize::try_from(msg).ok();
            g.windows[w].entry_counts = word;
            Value::Int(0)
        }),
    );
    n.register(
        0x0065,
        Native::result(|g, c| {
            let align = c.stack.pop_int();
            let y = c.stack.pop_int();
            let x = c.stack.pop_int();
            let (x, y) = window_place(g, x, y);
            let w = window(c);
            g.windows[w].x = x;
            g.windows[w].y = y;
            g.windows[w].align = align;
            Value::Int(0)
        }),
    );
    // A choice window's first highlighted choice and the choice cancel picks.
    n.register(
        0x0069,
        Native::result(|g, c| {
            let cancel = c.stack.pop_int();
            let first = c.stack.pop_int();
            let w = window(c);
            g.windows[w].first_choice = first as u8;
            g.windows[w].cancel_choice = cancel as u8;
            Value::Int(w as i32)
        }),
    );
    // 006a(window, mode): open (msg_open).
    n.register(
        0x006A,
        Native::result(|g, c| {
            let mode = c.stack.pop_int();
            let w = window(c);
            msg_open(g, &c.memory.global[0], w, mode as u32);
            Value::Int(w as i32)
        }),
    );
    n.register(0x0084, message_wait());
    // The other wait takes only the window.
    n.register(
        0x007C,
        Native {
            init: Some(|g, c| {
                let w = window(c);
                c.scratch[0] = w as i32;
                msg_wait_init(g, w);
            }),
            ..message_wait()
        },
    );
    // 008f(window): closed, or shown with its text all shown.
    n.register(
        0x008F,
        Native::result(|g, c| {
            let w = window(c);
            let win = &g.windows[w];
            Value::Int(i32::from(win.atel_state == 0 || (win.atel_state == 2 && win.text_state() == 3)))
        }),
    );
    // Window flags.
    n.register(
        0x009D,
        Native::result(|g, c| {
            let flags = c.stack.pop_int();
            let w = window(c);
            g.windows[w].flags = flags as u32;
            Value::Int(w as i32)
        }),
    );
    // 0097(window): the window's state (+0x14).
    n.register(0x0097, Native::result(|g, c| Value::Int(i32::from(g.windows[window(c)].atel_state))));
    // 006b(window): msg_close.
    n.register(
        0x006B,
        Native::result(|g, c| {
            let w = window(c);
            msg_to::close(g, w);
            Value::Int(w as i32)
        }),
    );
    register_control(n);
    register_workers(n);
    // Halt: the worker stops here for good (until a request takes it elsewhere).
    n.register(0x005F, Native { init: None, wait: Some(|_, _| 0), result: None });
    // Have a worker run again at the end of this frame (its new requests start then); returns the worker.
    n.register(
        0x0116,
        Native::result(|g, c| {
            let w = c.stack.pop_int();
            // The worker by index: negative or past the last is worker 0.
            let t = usize::try_from(w).ok().filter(|&i| i < g.workers.list.len()).unwrap_or(0);
            c.effects.push(aerugo_script::vm::Effect::PassAgain(t));
            Value::Int(w)
        }),
    );
    // 0117(w): a worker (by index: negative or past the last is worker 0) marked for an extra pass this frame
    // (+0x36 & ~0x400 | 0x1200); returns w as popped.
    n.register(
        0x0117,
        Native::result(|g, c| {
            let w = c.stack.pop_int();
            let t = usize::try_from(w).ok().filter(|&i| i < g.workers.list.len()).unwrap_or(0);
            c.effects.push(aerugo_script::vm::Effect::ExtraPass(t));
            Value::Int(w)
        }),
    );
    // The camera natives on the camera system (they replace the ones above).
    cam_natives::register(n);
    chr_cache::register(n);
    voice::register(n);
    sound::register(n);
    shapes::register(n);
    map_fx::register(n);
    pre_bg::register(n);
    vibration::register(n);
    pad::register(n);
    effects::register(n);
    fog::register(n);
    text_build::register(n);
    worker_natives::register(n);
    worker_natives::register_shapes(n);
    worker_natives::register_turn_status(n);
    sys_natives::register(n);
    sys_natives::register_chr(n);
    sys_natives::register_chr2(n);
    pos_sound::register(n);
    sys_natives::register_02(n);
    guide_map::register(n);
    // 1000(slot, x, y, value): a point table entry (x or y negative: the entry cleared); returns 1.
    n.register(
        0x1000,
        Native::result(|g, c| {
            let value = c.stack.pop_int();
            let y = c.stack.pop_int();
            let x = c.stack.pop_int();
            let slot = c.stack.pop_int().clamp(0, 31) as usize;
            let e = &mut g.point_table[slot];
            if x < 0 || y < 0 {
                e[0] = 0;
                e[1] = 0;
                return Value::Int(1);
            }
            e[0] = ((x / 8) as u8 & 0x3F) | 0x80;
            e[1] = (y / 4) as u8 & 0x7F;
            e[2..4].copy_from_slice(&(c.worker as u16).to_le_bytes());
            e[4..8].copy_from_slice(&value.to_le_bytes());
            Value::Int(1)
        }),
    );
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_motion_wait_ends_only_with_a_body_whose_marker_is_clear() {
        assert!(!motion_wait_done(false, 0));
        assert!(!motion_wait_done(true, 1));
        assert!(motion_wait_done(true, 0));
    }

    #[test]
    fn a_menus_press_includes_a_direction_edge() {
        assert_eq!(menu_press(0, 0x1000), 0x1000);
        assert_eq!(menu_press(0, 0x2000), 0x2000);
        assert_eq!(menu_press(0, 0x800), 0);
        assert_eq!(menu_press(0x20, 0), 0x20);
        assert_eq!(menu_press(0, 0x10f), 0x10f);
        assert_eq!(menu_press(0x1000, 0x1000), 0x1000);
    }

    /// znkd06's package has no file 0 though its 2D file is in the archive: only the model loads.
    #[test]
    fn a_map_loads_the_scenes_its_package_names() {
        let mut package = vec![0u8; 0x40];
        package[..4].copy_from_slice(b"MAP1");
        package[0x14..0x18].copy_from_slice(&0x40u32.to_le_bytes());
        let (model, layers) = (Some("m".to_owned()), Some("l".to_owned()));
        assert_eq!(map_scenes(&package, model.clone(), layers.clone()), (model.clone(), None));
        package[0x10..0x14].copy_from_slice(&0x80u32.to_le_bytes());
        assert_eq!(map_scenes(&package, model.clone(), layers.clone()), (model, layers));
    }

    use super::*;

    /// A state with a worker of kind 1 for each body, at (x, z).
    fn bodies(places: &[[f32; 2]]) -> FieldState {
        let mut g = FieldState::default();
        g.setup_workers(&vec![1; places.len()]);
        for (w, [x, z]) in places.iter().enumerate() {
            let mut ch = crate::chr::Chr::allocate(w as u16 + 1, crate::chr::Block::default());
            ch.set_f32(0x4e4, 4.0);
            ch.set_pos([*x, 0.0, *z]);
            g.chrs.push(Some(ch));
            let a = g.actor(w);
            a.model = Some(w as u16 + 1);
            a.pos = [*x, 0.0, *z];
        }
        g
    }

    /// The body the player walks is marked (833530), and what it walks into is bumped once, until they part; a
    /// body walking into the player bumps nothing (83d3b0).
    #[test]
    fn the_player_bumps_what_it_walks_into() {
        let mut g = bodies(&[[0.0, 0.0], [9.0, 0.0]]);
        let bumps = |g: &mut FieldState, walk: bool, other: f32| {
            let speeds = [if walk { 38.0 } else { 0.0 }, other];
            for (ch, speed) in g.chrs.iter_mut().flatten().zip(speeds) {
                ch.set_f32(crate::chr::SPEED, speed);
            }
            g.chrs[1].as_mut().unwrap().set_f32(crate::chr::HEADING, std::f32::consts::PI);
            g.update();
            std::mem::take(&mut g.bump_signals)
        };
        // Not controlled: the other walks into it, and no one is bumped.
        assert_eq!(bumps(&mut g, false, 38.0), [0usize; 0]);
        g.controlled = Some(0);
        // Controlled and standing still.
        assert_eq!(bumps(&mut g, false, 38.0), [0usize; 0]);
        assert_eq!(g.chrs[0].as_ref().unwrap().u32(crate::chr::FLAGS) & 0x200, 0x200);
        assert_eq!(bumps(&mut g, true, 0.0), [1]);
        assert_eq!(bumps(&mut g, true, 0.0), [0usize; 0], "still touching");
        let mut away = g.chrs[1].as_ref().unwrap().pos();
        away[0] += 50.0;
        g.place_body(1, away);
        assert_eq!(bumps(&mut g, true, 0.0), [0usize; 0]);
        away[0] = g.actor(0).pos[0] + 8.0;
        g.place_body(1, away);
        assert_eq!(bumps(&mut g, true, 0.0), [1], "parted and met again");
    }

    /// 0012 places a worker at height 0 and its body at the height it has; both placements ask for the triangle
    /// again.
    #[test]
    fn a_flat_placement_keeps_the_bodys_height() {
        use aerugo_script::asm::{Op, WorkerSrc, assemble};
        let w = WorkerSrc {
            kind: 1,
            entries: vec![vec![
                Op(0x2E, Some(30)),
                Op(0x2E, Some(40)),
                Op(0x58, Some(0x0012)),
                Op(0x3C, None),
            ]],
            ..Default::default()
        };
        let mut vm = Vm::new(Arc::new(Script::parse(&assemble(&[w])).unwrap()));
        let mut natives = Natives::new(Game::Ffx);
        register(&mut natives);
        let mut g = bodies(&[[0.0, 0.0]]);
        g.workers.list[0].set_u8(crate::workers::BIND, 1);
        g.workers.list[0].set_u32(crate::workers::CHR, 1);
        g.place_body(0, [1.0, -20.0, 2.0]);
        g.chrs[0].as_mut().unwrap().set_u16(0x824, 7);
        vm.frame(&mut natives.host(&mut g));
        let ch = g.chrs[0].as_ref().unwrap();
        assert_eq!((ch.pos(), ch.u16(0x824)), ([30.0, -20.0, 40.0], 0xffff));
        assert_eq!(g.actors[0].pos, [30.0, -20.0, 40.0]);
    }

    /// The films the scripts close themselves (0x2500, then b009, b00b, a fade, b004: Yuna at the cloister's door and 15
    /// more rooms): b00b holds the script until the last picture, which stays up until b004.
    #[test]
    fn a_movie_that_keeps_its_last_picture_is_waited_for() {
        use aerugo_script::asm::{Op, WorkerSrc, assemble};
        let w = WorkerSrc {
            kind: 1,
            entries: vec![vec![
                Op(0x2E, Some(4)),
                Op(0x2E, Some(0x2500)),
                Op(0x58, Some(0xB000)),
                Op(0x58, Some(0xB009)),
                Op(0x58, Some(0xB00B)),
                Op(0x2E, Some(1)),
                Op(0x58, Some(0x0000)),
                Op(0x58, Some(0xB004)),
                Op(0x3C, None),
            ]],
            ..Default::default()
        };
        let mut vm = Vm::new(Arc::new(Script::parse(&assemble(&[w])).unwrap()));
        let mut natives = Natives::new(Game::Ffx);
        register(&mut natives);
        let mut g = FieldState::default();
        g.movies.us.insert(4, "film".into());
        let mut seen = Vec::new();
        for _ in 0..12 {
            vm.frame(&mut natives.host(&mut g));
            if let Some(m) = g.movie.as_mut() {
                m.frames = Some(6);
            }
            g.update();
            seen.push(g.movie.as_ref().map(|m| (m.playing, m.elapsed)));
        }
        let shown = seen.iter().flatten().filter(|m| m.0).count();
        assert!(shown >= 6, "{seen:?}");
        assert!(seen.contains(&Some((true, 6))), "the last picture: {seen:?}");
        assert_eq!(seen.last(), Some(&None), "closed by b004: {seen:?}");
    }

    #[test]
    fn a_movie_plays_one_frame_a_tick_and_its_wait_ends_with_it() {
        use aerugo_script::asm::{Op, WorkerSrc, assemble};
        // open(84, 0x500); play; wait for the end; global[0] = 1
        let w = WorkerSrc {
            kind: 1,
            entries: vec![vec![
                Op(0x2E, Some(84)),
                Op(0x2E, Some(0x500)),
                Op(0x58, Some(0xB000)),
                Op(0x58, Some(0xB009)),
                Op(0x58, Some(0xB001)),
                Op(0x2E, Some(1)),
                Op(0x20, Some(0)),
                Op(0x3C, None),
            ]],
            vars: vec![(5 << 28, 1)],
            ..Default::default()
        };
        let mut vm = Vm::new(Arc::new(Script::parse(&assemble(&[w])).unwrap()));
        let mut natives = Natives::new(Game::Ffx);
        register(&mut natives);
        let mut state = FieldState {
            movies: MovieLists {
                us: [(84, "movie.webm".to_owned())].into_iter().collect(),
                ..Default::default()
            },
            ..FieldState::default()
        };
        let done = |vm: &Vm| vm.memory.global[0][aerugo_script::memory::AREA0_OFFSET] == 1;
        let mut ticks = 0;
        while !done(&vm) && ticks < 20 {
            vm.frame(&mut natives.host(&mut state));
            // The host reads the length once the movie is open.
            if let Some(m) = state.movie.as_mut().filter(|m| m.frames.is_none()) {
                assert_eq!(m.path.as_deref(), Some("movie.webm"));
                m.frames = Some(4);
            }
            state.update();
            ticks += 1;
        }
        assert!(done(&vm));
        assert!(state.movie.is_none());
        assert!((5..=8).contains(&ticks), "{ticks}");
    }

    /// 82b2c0: in battle 0x02370000 on map 0x21e8 body 0x108a never hides; elsewhere 5008 sets the bit.
    #[test]
    fn hide_keeps_body_0x108a_shown_in_battle_0x02370000_on_map_0x21e8() {
        use aerugo_script::asm::{Op, WorkerSrc, assemble};
        let hide = |model: u16, area_id: u16, map_id: u32| {
            let w = WorkerSrc {
                kind: 1,
                entries: vec![vec![Op(0x2E, Some(1)), Op(0x58, Some(0x5008)), Op(0x3C, None)]],
                ..Default::default()
            };
            let mut vm = Vm::new(Arc::new(Script::parse(&assemble(&[w])).unwrap()));
            let mut natives = Natives::new(Game::Ffx);
            register(&mut natives);
            let area =
                crate::encounter::Area { id: area_id, name: String::new(), first_file: 0, groups: vec![] };
            let battle =
                crate::encounter::Battle { area: 0, group: 0, formation: 0, formation_id: 0, scripted: true };
            let mut state = FieldState {
                map_id,
                encounters: Some(Arc::new(crate::encounter::EncounterTable { areas: vec![area] })),
                battle: Some((battle, true)),
                chrs: vec![Some(crate::chr::Chr::allocate(model, crate::chr::Block::default()))],
                ..FieldState::default()
            };
            vm.frame(&mut natives.host(&mut state));
            state.chrs[0].as_ref().unwrap().u8(0x180) & 1
        };
        assert_eq!(hide(0x108a, 0x237, 0x21e8), 0);
        assert_eq!(hide(0x1089, 0x237, 0x21e8), 1);
        assert_eq!(hide(0x108a, 0x236, 0x21e8), 1);
        assert_eq!(hide(0x108a, 0x237, 0x21e9), 1);
    }

    /// A motion given to a hidden body waits for it to be shown, and then hands over every channel: the fixed ones
    /// (most joints' turns) come only in its first frames, and a body without them is a ball.
    #[test]
    fn a_hidden_bodys_motion_waits() {
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = Vfs::new();
        vfs.mount_install(&install).unwrap();
        let file = vfs.read("ffx_ps2/ffx/master/jppc/chr/pc/c001/mot/resident0.mgrp").unwrap();
        let mut groups = motion_engine::Groups::default();
        groups.add((0, 0, 1), aerugo_formats::motion::MotionGroup::parse_all(&file).unwrap());
        let mut ch = crate::chr::Chr::allocate(1, crate::chr::Block::default());
        let mut player = motion_engine::Player::new(136);
        assert_eq!(player.set_motion(&mut ch, &groups, 1, &[], 0x11040), motion_engine::SetMotion::Set);
        ch.set_u8(0x180, 1);
        let mut state = FieldState {
            actors: vec![Actor { model: Some(1), player: Some(player), ..Actor::default() }],
            chrs: vec![Some(ch)],
            ..FieldState::default()
        };
        for _ in 0..20 {
            state.play_motions();
        }
        assert_eq!(state.chrs[0].as_ref().unwrap().i32(crate::chr::MOTION_CLOCK), 0);
        state.chrs[0].as_mut().unwrap().set_u8(0x180, 0);
        state.play_motions();
        assert!(state.actors[0].player.as_ref().unwrap().dirty.iter().all(|d| *d));
        // Hidden but kept moving (+0x181): it plays on.
        state.chrs[0].as_mut().unwrap().set_u8(0x180, 1);
        state.chrs[0].as_mut().unwrap().set_u8(0x181, 1);
        state.play_motions();
        assert!(state.chrs[0].as_ref().unwrap().i32(crate::chr::MOTION_CLOCK) > 0);
    }

    /// 015b / 01a7's give (MsFieldItemGet into the results' buffer): what fits goes into the save and clears the
    /// buffer, a piece without room stays in it, and spoils left there come first.
    #[test]
    fn treasures_go_through_the_results_buffer() {
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = Vfs::new();
        vfs.mount_install(&install).unwrap();
        let mut g = FieldState {
            items: crate::items::ItemTables::load(&vfs, aerugo_vfs::Language::English),
            ..Default::default()
        };
        let mut image = vec![0u8; 0x8000];
        let slot = |n: usize| crate::items::offset::EQUIPMENT + n * crate::items::EQUIPMENT_SIZE;
        // 480: a Dragoon Lance.
        let got = give_treasure(&mut g, &mut image, 480);
        assert!(!got.full && g.battle_earned.is_none() && image[slot(0) + 2] == 1);
        for n in 0..crate::items::EQUIPMENT_SLOTS {
            image[slot(n) + 2] = 1;
        }
        let got = give_treasure(&mut g, &mut image, 480);
        assert!(got.full);
        assert_eq!(g.battle_earned.as_ref().unwrap().spoils.equipment, [got.equipment.unwrap()]);
        // A battle's item left there is what the next treasure gives (and gives itself with it).
        let mut left = crate::results::Earned::default();
        left.spoils.items.push((0x2002, 3));
        g.battle_earned = Some(left);
        let treasure = (0..600).find(|&n| {
            matches!(g.items.as_ref().unwrap().treasure(n), crate::items::Treasure::Item(id, _) if id != 0x2002)
        });
        let got = give_treasure(&mut g, &mut image, i32::from(treasure.unwrap()));
        assert_eq!(got.item, Some((0x2002, 3)));
        assert!(g.battle_earned.is_none());
    }

    #[test]
    fn video_list_lines() {
        let list = parse_video_list("0:,OPN_us.webm,OPN_us.webm\r\n84:,opp_us.webm,opp_us.webm\r\n");
        assert_eq!(list.get(&84).map(String::as_str), Some("opp_us.webm"));
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn map_change_is_recorded() {
        use aerugo_script::asm::{Op, WorkerSrc, assemble};
        let w = WorkerSrc {
            kind: 1,
            entries: vec![vec![
                Op(0x2E, Some(165)),
                Op(0x2E, Some(2)),
                Op(0x58, Some(0x0011)),
                Op(0x3C, None),
            ]],
            ..Default::default()
        };
        let mut vm = Vm::new(Arc::new(Script::parse(&assemble(&[w])).unwrap()));
        let mut natives = Natives::new(Game::Ffx);
        register(&mut natives);
        let mut state = FieldState::default();
        // The system block's setup opens map changes (bit 7 of its byte 0).
        state.workers.sys.state |= crate::workers::state::MAP_CHANGE_OPEN;
        vm.frame(&mut natives.host(&mut state));
        assert!(state.map_change.is_some());
        // The change is due once the save's fade frames (+0x12) and the one more frame have passed.
        let mut next = None;
        for _ in 0..300 {
            next = map_change::frame(&mut state, &vm.memory.global[0]);
            if next.is_some() {
                break;
            }
        }
        let next = next.expect("the map change comes due");
        assert_eq!((next.map, next.entrance), (165, 2));
    }

    /// What a map change keeps: the random streams go on, the walking heading too but for its fixed one.
    #[test]
    fn a_hand_over_keeps_the_streams() {
        let mut from = FieldState::default();
        let first = from.rng_streams.next(0);
        let (mut a, mut b) = (from.rng_streams.clone(), rng_streams::RngStreams::default());
        assert_ne!(a.next(0), first);
        assert_eq!(b.next(0), first);
        assert_ne!(rng_streams::RngStreams::seeded(7, 0), rng_streams::RngStreams::seeded(8, 0));
    }

    #[test]
    fn model_paths() {
        assert_eq!(
            model_path(Game::Ffx, 0x2023).as_deref(),
            Some("ffx_data/gamedata/ps3data/chr/npc/n035/mdl/d3d11/n035.dae.phyre")
        );
        assert_eq!(model_path(Game::Ffx, 0x9000), None);
        assert_eq!(
            chr_path(Game::Ffx, 0x2051).as_deref(),
            Some("ffx_ps2/ffx/master/jppc/chr/npc/n081/mdl/n081.chr")
        );
    }

    #[test]
    fn chr_motion_scale_from_the_info_block() {
        let mut d = vec![0u8; 0x100];
        d[4] = 11;
        d[0x58] = 0x80;
        d[0xA0..0xA4].copy_from_slice(&10.0f32.to_le_bytes());
        // The original multiplies by 0.001f widened to a double, which rounds as an f32 product does.
        assert_eq!(chr_motion_scale(&d), Some(10.0f32 * 0.001));
        d[4] = 9;
        assert_eq!(chr_motion_scale(&d), Some(0.001));
    }

    #[test]
    fn chr_radius_from_the_info_block() {
        let mut d = vec![0u8; 0x100];
        d[4] = 11;
        d[0x58] = 0x80;
        d[0x84..0x88].copy_from_slice(&3.5f32.to_le_bytes());
        assert_eq!(chr_radius(&d), Some(3.5));
        d[0x84..0x88].copy_from_slice(&0.0f32.to_le_bytes());
        assert_eq!(chr_radius(&d), Some(0.0));
        d[4] = 9;
        assert_eq!(chr_radius(&d), Some(1.0));
    }

    /// The engine's file table names event scripts by number, and the character lists say whose resident motion
    /// files it reads.
    #[test]
    fn map_number_from_header() {
        // Script base 0x10; its +4 points 0x20 further on, where the map number sits.
        let mut d = vec![0u8; 0x40];
        d[4..8].copy_from_slice(&0x10u32.to_le_bytes());
        d[0x14..0x18].copy_from_slice(&0x20u32.to_le_bytes());
        d[0x30..0x32].copy_from_slice(&16i16.to_le_bytes());
        assert_eq!(event_map_number(&d), Some(16));
        assert_eq!(event_map_number(&d[..0x20]), None);
    }

    /// Events load the map their header names: the attract demo and the opening share znkd06.
    /// The attract scene's weapons: rigid parts on bones, the sword's blade bone turned a quarter turn about Z.
    #[test]
    fn weapon_rigs_from_their_chr_data() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = Vfs::new();
        if vfs.mount_install(&inst).is_err() {
            return;
        }
        let rig = |n: &str| {
            let d = vfs.read(&format!("ffx_ps2/ffx/master/jppc/chr/wep/{n}/mdl/{n}.chr")).unwrap();
            chr_rig(&d).expect("rig")
        };
        let w001 = rig("w001");
        assert_eq!(w001.part_bones, [4, 2, 3]);
        assert_eq!(w001.skinned, [false, false, false]);
        assert_eq!(w001.bones.len(), 5);
        assert_eq!(w001.bones[0].parent, None);
        assert_eq!(
            w001.bones.iter().map(|b| b.parent).collect::<Vec<_>>()[1..],
            [Some(0), Some(1), Some(2), Some(2)]
        );
        assert!((w001.bones[1].rotation[2] - 89.99f32.to_radians()).abs() < 1e-4);
        assert_eq!(w001.bones[1].scale, [1.0; 3]);
        assert_eq!(rig("w041").part_bones, [3]);
        let w011 = rig("w011");
        assert_eq!(
            (w011.part_bones.as_slice(), w011.skinned.as_slice()),
            ([3, 2, 1].as_slice(), [true; 3].as_slice())
        );
        assert!((w011.bones[6].translation[0] - 6.268).abs() < 1e-6);
    }

    #[test]
    fn events_find_their_maps() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = Vfs::new();
        if vfs.mount_install(&inst).is_err() {
            return;
        }
        let table = FileTable::load(&vfs).expect("file table");
        for (event, map) in [
            ("lo/loopdemo/loopdemo", "znkd06"),
            ("zn/znkd0600/znkd0600", "znkd06"),
            ("bj/bjyt0400/bjyt0400", "bjyt04"),
        ] {
            let data = vfs.read(&format!("ffx_ps2/ffx/master/jppc/event/obj/{event}.ebp")).unwrap();
            let m = event_map_number(&data).expect("map number");
            let (model, _) = map_paths_by_number(&vfs, &table, m);
            assert!(model.is_some_and(|p| p.ends_with(&format!("/{map}.dae.phyre"))), "{event}");
        }
    }

    /// Movies follow the audio (the `_us` or `_jp` file) and the credits the text (us, jp or asia), in any pairing.
    #[test]
    fn movies_follow_the_audio_and_the_credits_the_text() {
        let list = |opn: &str, end: &str| -> std::collections::HashMap<u32, String> {
            [(0, opn.to_owned()), (94, end.to_owned())].into_iter().collect()
        };
        let m = MovieLists {
            us: list("OPN_us", "END_us"),
            jp: list("OPN_jp", "END_jp"),
            asia: list("OPN_jp", "END_asia"),
        };
        let path = |n, japanese_audio, text_region| m.path(n, japanese_audio, text_region).unwrap().as_str();
        // English text (region 1) with Japanese audio, and the other way round.
        assert_eq!((path(0, true, 1), path(94, true, 1)), ("OPN_jp", "END_us"));
        assert_eq!((path(0, false, 0), path(94, false, 0)), ("OPN_us", "END_jp"));
        // Korean or Chinese text (region 3) with English audio.
        assert_eq!((path(0, false, 3), path(94, false, 3)), ("OPN_us", "END_asia"));
    }

    #[test]
    fn file_table_and_character_lists() {
        let Some(inst) = aerugo_vfs::install_from_env() else {
            eprintln!("skipped: set AERUGO_GAME_DIR");
            return;
        };
        let mut vfs = Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let t = FileTable::load(&vfs).unwrap();
        assert_eq!(
            t.event_script(50).as_deref(),
            Some("ffx_ps2/ffx/master/jppc/event/obj/bj/bjyt0300/bjyt0300.ebp")
        );
        assert_eq!(
            t.event_script(64).as_deref(),
            Some("ffx_ps2/ffx/master/jppc/event/obj/cd/cdsp0700/cdsp0700.ebp")
        );
        assert!(vfs.read(&t.event_script(371).unwrap()).is_ok());
        assert!(chr_listed(&vfs, Game::Ffx, 0x0001));
        assert!(chr_listed(&vfs, Game::Ffx, 0x6004));
    }

    /// The airship's map is drawn in the player's language, and every language's is there.
    #[test]
    fn the_airships_map_speaks_the_language() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let path = "ffx_ps2/ffx/master/jppc/event/obj/hi/hiku2100/hiku2100.ebp";
        for (lang, map) in [
            (Language::English, "hiku22"),
            (Language::German, "hiku23"),
            (Language::French, "hiku24"),
            (Language::Italian, "hiku25"),
            (Language::Spanish, "hiku26"),
            (Language::Japanese, "hiku21"),
        ] {
            let ev = Event::load(&vfs, Game::Ffx, path, lang).unwrap();
            for p in [ev.map_model.as_ref(), ev.map_layers.as_ref()].into_iter().flatten() {
                assert!(p.contains(&format!("/{map}/")) && p.ends_with(&format!("{map}.dae.phyre")), "{p}");
                assert!(vfs.size(p).is_some(), "{p}");
            }
            assert!(ev.state.walk_mesh.is_some() || lang != Language::English);
        }
    }
}
