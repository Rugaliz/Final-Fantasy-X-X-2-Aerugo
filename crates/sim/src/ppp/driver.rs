//! The effects' drivers: each effect file's own program around the particle runtime (its set-up, the run the
//! engine calls after the scripts, the draw it calls in the draw phase, and the frame callback the draw
//! registers). Each driver is ported once per shape; the effect files that share a shape differ only in where
//! their data lies, which [`Layout`] holds.
//!
//! The looping part (effects 662 and 711): one part placed facing the camera, restarted whenever it ends, run
//! from a frame callback that the event's bit 0 starts and bit 1 ends (the end frees the part and tells the
//! event system the effect is done). After 800 frames of its timeline it sets the particle runtime's pause, so
//! the effect holds its last frame.

use super::relocate;

/// The effect runs so far (every effect's; a trace's clock: the battle trace's hits are stamped with it).
pub static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
use super::{Env, Part, Program, RenderCall, Run, SCRATCH_VECTOR, Scene, Space, VuRand};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul};
use aerugo_formats::magic::DllData;

/// Where an effect file's driver keeps its data: the OEF2 file, the program table, the work buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub oef2: u32,
    pub table: u32,
    pub work: u32,
    pub work_size: u32,
}

/// Engine calls a field effect makes on the field's own state (lights, a body's flags, the screen's colour
/// filter), applied by the field after the effect's entry returns.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldAsk {
    /// Sg_PLightAllocate(n) (0x640): the point light table made anew with n lights.
    LightAllocate(i32),
    /// Sg_PLightDefine (0x644): light `index` at `place`, its radius, colour, light number, on.
    LightDefine { index: i32, place: [f32; 3], radius: f32, rgb: [i32; 3], light: u8 },
    /// Sg_PLightDispose (0x648).
    LightDispose,
    /// chr_set_shade_a (0x98): a body's transparency to `to` over `frames`.
    Transparency { worker: usize, to: f32, frames: i32 },
    /// Ch_PLightSetEnable (0x638): a body's light slots (+0x188).
    BodyLights { worker: usize, slots: u8 },
    /// Ch_SetCalcNorm (0x63c): a body's flag bit 0 (+0x194).
    CalcNorm { worker: usize, on: bool },
    /// Sg_FilterAdd (0x61c): the screen's colour filter (mode 7) at `value`.
    FilterAdd { rgb: [u8; 3], value: i16 },
    /// yiRenderEnable (0x43c) / graphicSkyBoxSetVisibility (0x42c): display flags put up or taken down.
    DisplayFlags { on: bool, flags: u32 },
    /// 82cca0 (0x690): a flash of this colour fading over `frames`.
    Flash { rgb: [u8; 3], frames: i16 },
    /// Ch_SetDrawSituation (0x450): a body's draw situation (+0x187).
    DrawSituation { worker: usize, situation: u8 },
    /// A body shown (+0x180 1 to 0) whose render instance the scene does not draw this frame (0xe68 with 0): only the
    /// effects' draws that name it do.
    DrawnByEffects { worker: usize },
}

/// The driver shapes ported.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    LoopingPart,
    /// A timeline script that starts parts (see [`super::timeline`]).
    Timeline(super::timeline::TimelineLayout),
    /// A battle effect built on the effect toolkit (see [`super::battle_magic`]).
    Toolkit(super::battle_magic::ToolkitLayout),
    /// A battle effect that is an ET script (driver group c13c7631cb): the overlay table the instance takes.
    EtOverlay {
        overlay: u32,
        /// The overlay's end turns the effect's actor back to its battle facing (group ffa3321225's 10001820).
        faces_back: bool,
    },
    /// A battle effect on the rcef framework (driver group 00983bd694, see [`super::rcef`]).
    Rcef(super::rcef::RcefLayout),
    /// A battle effect on the Ego toolkit (Fire's family, see [`super::ego`]).
    Ego(super::ego::EgoLayout),
    /// Particle parts on schedules switched by the event bits (effects 505, 490, 375, 561, 488, 372, 487 and 496, see [`super::bit_parts`];
    /// 370, 371 and 376, see [`super::event_effects_bjyt`]).
    BitParts,
    /// Particle parts on actors' bodies (effects 483 and 499, see [`super::actor_parts`]).
    ActorParts(super::actor_parts::ActorKind),
    /// Tidus coming to in the sea off Besaid and Sin beside the salvage ship (effects 477 and 481, see
    /// [`super::event_effects_bsil`]).
    EventEffect(super::event_effects_bsil::EventKind),
    /// Scan's own driver (magic_0020, see [`super::scan`]).
    Scan,
    /// The scripts' Death (magic_0429, see [`super::one_part`]).
    OnePart,
    /// Swallow and Regurgitate (magic_0183 and magic_0184, see [`super::swallow`]).
    Swallow(super::swallow::SwallowKind),
    /// More foes' commands with a driver of their own (see [`super::own_commands`]).
    OwnCommand(super::own_commands::OwnKind),
    /// The route's event effects with a program of their own (489, 641 and 244, see
    /// [`super::event_effects_route`]).
    RouteEvent(super::event_effects_route::RouteEvent),
}

/// Effect 505's work buffer (0xc8c(0x1000000, 0x10)): the particle instance's first half megabyte, the second
/// pool after it.
pub const BIT_PARTS_WORK: u32 = 0x7c00_0000;

/// The ET overlay's work buffer in the effect's address space (0xc8c(0xfa000, 0x10)).
pub const ET_WORK: u32 = 0x7e00_0000;
const ET_WORK_SIZE: u32 = 0xf_a000;
/// The overlay's 0x40 particle part records (DLL 100b6f50.., 0x80 bytes each; +0x1e the index): the ET's
/// objects keep one's address (+0xbc) and write its placement (+0x40 .. +0x78).
pub const ET_PARTS: u32 = 0x7d00_0000;
const ET_PART_COUNT: u32 = 0x40;

/// The driver and data layout of magic file `magic`, when its shape is ported.
pub fn driver(magic: u32) -> Option<(Shape, Layout)> {
    use super::own_commands::OwnKind;
    let work_size = 0x8_0000;
    let own = |kind, oef2, table, work_size| {
        (Shape::OwnCommand(kind), Layout { oef2, table, work: BIT_PARTS_WORK, work_size })
    };
    Some(match magic {
        483 => (
            Shape::ActorParts(super::actor_parts::ActorKind::SalvageShip),
            Layout { oef2: 0x1000_9f10, table: 0x1003_5da0, work: BIT_PARTS_WORK, work_size },
        ),
        484 => (
            Shape::ActorParts(super::actor_parts::ActorKind::SalvageLight),
            Layout { oef2: 0x1000_4020, table: 0x1001_4218, work: BIT_PARTS_WORK, work_size },
        ),
        499 => (
            Shape::ActorParts(super::actor_parts::ActorKind::LucaDocks),
            Layout { oef2: 0x1000_6880, table: 0x1000_6498, work: BIT_PARTS_WORK, work_size },
        ),
        477 => (
            Shape::EventEffect(super::event_effects_bsil::EventKind::SeaWaking),
            Layout { oef2: 0x1000_6020, table: 0x1004_9618, work: BIT_PARTS_WORK, work_size },
        ),
        341 => (
            Shape::EventEffect(super::event_effects_bsil::EventKind::Flux),
            Layout { oef2: 0x1001_c320, table: 0x1007_ce70, work: BIT_PARTS_WORK, work_size },
        ),
        519 => (
            Shape::EventEffect(super::event_effects_bsil::EventKind::FinalAeon),
            Layout { oef2: 0x1006_2380, table: 0x1020_6718, work: BIT_PARTS_WORK, work_size },
        ),
        481 => (
            Shape::EventEffect(super::event_effects_bsil::EventKind::ShipWaters),
            Layout { oef2: 0x1006_3db0, table: 0x100c_f0f0, work: BIT_PARTS_WORK, work_size },
        ),
        20 => {
            (Shape::Scan, Layout { oef2: 0x1000_5020, table: 0x1006_8d78, work: BIT_PARTS_WORK, work_size })
        }
        183 => (
            Shape::Swallow(super::swallow::SwallowKind::Swallow),
            Layout { oef2: 0x1001_8ff0, table: 0x1009_7c68, work: BIT_PARTS_WORK, work_size: 0x10_0000 },
        ),
        184 => (
            Shape::Swallow(super::swallow::SwallowKind::Regurgitate),
            Layout { oef2: 0x1000_f380, table: 0x100a_d8c0, work: BIT_PARTS_WORK, work_size: 0x10_0000 },
        ),
        705 => (
            Shape::OwnCommand(super::own_commands::OwnKind::Obliteration),
            Layout { oef2: 0x1001_5900, table: 0x1008_9ee0, work: BIT_PARTS_WORK, work_size: 0x10_0000 },
        ),
        185 => (
            Shape::OwnCommand(super::own_commands::OwnKind::Earthquake),
            Layout { oef2: 0x1001_08a0, table: 0x1009_1898, work: BIT_PARTS_WORK, work_size: 0x10_0000 },
        ),
        98 => (
            Shape::OwnCommand(super::own_commands::OwnKind::Reaper(super::reaper::Reaps::Death)),
            Layout { oef2: 0x1000_68a0, table: 0x1000_60f8, work: BIT_PARTS_WORK, work_size: 0x10_0000 },
        ),
        188 | 690 => (
            Shape::OwnCommand(super::own_commands::OwnKind::Reaper(super::reaper::Reaps::Doom)),
            Layout { oef2: 0x1000_7540, table: 0x100c_a948, work: BIT_PARTS_WORK, work_size: 0x10_0000 },
        ),
        515 => (
            Shape::OwnCommand(super::own_commands::OwnKind::Delta(super::delta_attack::DeltaForm::Whole)),
            Layout { oef2: 0x1025_9c30, table: 0x1034_3028, work: BIT_PARTS_WORK, work_size: 0x13_b800 },
        ),
        611 => (
            Shape::OwnCommand(super::own_commands::OwnKind::Delta(super::delta_attack::DeltaForm::Short)),
            Layout { oef2: 0x1014_f1d0, table: 0x1023_85c8, work: BIT_PARTS_WORK, work_size: 0x13_b800 },
        ),
        667 => (
            Shape::OwnCommand(super::own_commands::OwnKind::Delta(super::delta_attack::DeltaForm::BossWhole)),
            Layout { oef2: 0x1014_f1d0, table: 0x1023_8458, work: BIT_PARTS_WORK, work_size: 0x13_b800 },
        ),
        668 => (
            Shape::OwnCommand(super::own_commands::OwnKind::Delta(super::delta_attack::DeltaForm::BossShort)),
            Layout { oef2: 0x1014_f1d0, table: 0x1023_8458, work: BIT_PARTS_WORK, work_size: 0x13_b800 },
        ),
        708 => own(OwnKind::RolledUp, 0x1001_6420, 0x100a_2ab0, 0x20_0000),
        351 => own(OwnKind::MegaDeath, 0x1000_6020, 0x100c_a840, 0x8_0000),
        443 => own(OwnKind::Fury(super::death_fury::Furies::DeathFury), 0x1000_6f70, 0x1009_84e8, 0x8_0000),
        686 => own(OwnKind::Fury(super::death_fury::Furies::Foes), 0x1000_6f70, 0x1009_84e8, 0x8_0000),
        531 => own(OwnKind::Blaster(super::foe_commands::Blasts::Death), 0x1000_5020, 0x1009_4fc0, work_size),
        530 => own(OwnKind::Blaster(super::foe_commands::Blasts::Stone), 0x1000_59d0, 0x1008_cd90, work_size),
        707 => own(OwnKind::Separation, 0x1001_5420, 0x1008_7a50, 0x10_0000),
        704 => own(OwnKind::Immolation, 0x1001_94b0, 0x1008_2338, 0x10_0000),
        198 => own(OwnKind::SelfDestruct, 0x1000_bc30, 0x1007_4f10, 0x10_0000),
        700..=703 => {
            use super::extract::Extracts::{Ability, Mana, Power, Speed};
            let (kind, table) =
                [(Power, 0x1009_0ec8), (Mana, 0x1009_1ad8), (Speed, 0x1009_1ab8), (Ability, 0x1007_c708)]
                    [magic as usize - 700];
            let layout = Layout { oef2: 0x1002_1ad0, table, work: BIT_PARTS_WORK, work_size: 0x10_0000 };
            (Shape::OwnCommand(super::own_commands::OwnKind::Extract(kind)), layout)
        }
        429 => (
            Shape::OnePart,
            Layout { oef2: 0x1000_4020, table: 0x1007_06c0, work: BIT_PARTS_WORK, work_size },
        ),
        375 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_6020, table: 0x1006_1898, work: BIT_PARTS_WORK, work_size },
        ),
        505 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_5020, table: 0x1004_65e8, work: BIT_PARTS_WORK, work_size },
        ),
        292 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1002_6278, work: BIT_PARTS_WORK, work_size },
        ),
        293 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1003_d428, work: BIT_PARTS_WORK, work_size },
        ),
        490 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1003_8bc8, work: BIT_PARTS_WORK, work_size },
        ),
        561 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1001_11d8, work: BIT_PARTS_WORK, work_size },
        ),
        255 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1005f870, work: BIT_PARTS_WORK, work_size },
        ),
        527 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1003f380, work: BIT_PARTS_WORK, work_size: 0x10_0000 },
        ),
        536 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x10031610, work: BIT_PARTS_WORK, work_size: 0x10_0000 },
        ),
        537 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x10030420, work: BIT_PARTS_WORK, work_size },
        ),
        616 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x10080200, work: BIT_PARTS_WORK, work_size },
        ),
        658 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1003b368, work: BIT_PARTS_WORK, work_size },
        ),
        523 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1002_64b0, work: BIT_PARTS_WORK, work_size },
        ),
        368 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1002e238, work: BIT_PARTS_WORK, work_size },
        ),
        497 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x10016ff0, work: BIT_PARTS_WORK, work_size },
        ),
        498 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x10031480, work: BIT_PARTS_WORK, work_size },
        ),
        617 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x100339c8, work: BIT_PARTS_WORK, work_size },
        ),
        488 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_5020, table: 0x1001_ee18, work: BIT_PARTS_WORK, work_size },
        ),
        372 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1004_0210, work: BIT_PARTS_WORK, work_size },
        ),
        487 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1003_c968, work: BIT_PARTS_WORK, work_size },
        ),
        496 => (
            Shape::BitParts,
            Layout { oef2: 0x1000_4020, table: 0x1005_62a8, work: BIT_PARTS_WORK, work_size },
        ),
        370 | 371 | 376 => (Shape::BitParts, super::event_effects_bjyt::data(magic)?),
        45 | 206 | 486 | 539 | 540 | 661 | 664..=666 | 669 => {
            (Shape::BitParts, super::event_parts::data(magic)?)
        }
        662 => (
            Shape::LoopingPart,
            Layout { oef2: 0x1000_4020, table: 0x100c_0768, work: 0x100c_1340, work_size },
        ),
        711 => (
            Shape::LoopingPart,
            Layout { oef2: 0x1000_4020, table: 0x100b_c5c8, work: 0x100b_d140, work_size },
        ),
        638 => (
            Shape::Timeline(super::timeline::TimelineLayout {
                script: 0x1000_612c,
                part_records: 0x1000_663c,
                start_part_fn: 0x1000_3260,
                part_start: super::timeline::PartStart::BY_REGISTER,
                sprites: None,
            }),
            Layout { oef2: 0x1000_6d00, table: 0x1000_6148, work: 0x1007_d550, work_size: 0x4_0000 },
        ),
        688 => (
            Shape::Timeline(super::timeline::TimelineLayout {
                script: 0x1000_7620,
                part_records: 0x1000_7648,
                start_part_fn: 0x1000_3b50,
                part_start: super::timeline::PartStart::BY_REGISTER,
                sprites: Some(super::timeline::SpriteLayout {
                    spawn_fn: 0x1000_3b60,
                    actor: 0x14,
                    elements: 0x1000_7664,
                    shape_slot: 0,
                }),
            }),
            Layout { oef2: 0x1000_7d20, table: 0x1000_7130, work: 0x1008_0630, work_size: 0x4_0000 },
        ),
        689 => (
            Shape::Timeline(super::timeline::TimelineLayout {
                script: 0x1000_6788,
                part_records: 0x1000_6798,
                start_part_fn: 0x1000_3230,
                part_start: super::timeline::PartStart { fixed_part: Some(0), fade_out: Some(0xa4) },
                sprites: None,
            }),
            Layout { oef2: 0x1000_6ea0, table: 0x1000_6170, work: 0x100c_f750, work_size: 0x4_0000 },
        ),
        _ => {
            let row = super::et_layouts::ET_OVERLAYS
                .iter()
                .find(|e| e.0 == magic)
                .map(|&(_, oef2, overlay, table)| (oef2, overlay, table, false))
                .or_else(|| {
                    super::et_layouts::ET_OVERLAYS_WITH_END
                        .iter()
                        .find(|e| e.0 == magic)
                        .map(|&(_, oef2, overlay, table, faces_back)| (oef2, overlay, table, faces_back))
                });
            if let Some((oef2, overlay, table, faces_back)) = row {
                // The ET machine is not complete (its gaps are loud, its draw is not ported), but an effect with
                // no program never ends when it is an event effect (the game over's, 670): the overlays run
                // unless turned off (AERUGO_NO_ET: the effect then plays without its program).
                if std::env::var_os("AERUGO_NO_ET").is_some() {
                    return None;
                }
                let large = super::et_layouts::ET_LARGE_WORK.contains(&magic);
                let work_size = if large { 2 * ET_WORK_SIZE } else { ET_WORK_SIZE };
                return Some((
                    Shape::EtOverlay { overlay, faces_back },
                    Layout { oef2, table, work: ET_WORK, work_size },
                ));
            }
            if let Some((r, l)) = super::rcef::layout(magic) {
                return Some((Shape::Rcef(r), l));
            }
            if let Some((e, l)) = super::ego::layout(magic) {
                return Some((Shape::Ego(e), l));
            }
            if let Some((r, l)) = super::event_effects_route::layout(magic) {
                return Some((Shape::RouteEvent(r), l));
            }
            let (t, l) = super::battle_magic::layout(magic)?;
            (Shape::Toolkit(t), l)
        }
    })
}

/// What a driver reads from (and changes in) the engine.
#[derive(Debug)]
pub struct Host<'a> {
    /// The frame's tick count is not zero.
    pub ticking: bool,
    /// The effect system is busy (battle effect commands hold it; never in the field).
    pub busy: bool,
    /// The event bits the scripts set.
    pub event_bits: u32,
    /// The camera's view and screen matrices.
    pub view: Mat,
    pub screen: Mat,
    /// The particle runtime's pause.
    pub paused: &'a mut bool,
    pub vu: &'a mut VuRand,
    pub crt: &'a mut crate::field::face::CrtRand,
    /// The current event and the remaster's map id (for the draw adjustments).
    pub event: u32,
    pub map_id: u32,
    /// The characters' bodies (what drivers that place things on a character read).
    pub bodies: &'a dyn Bodies,
    /// The engine calls the effect toolkit's drivers make (the battle's; none in the field yet).
    pub api: Option<&'a mut dyn super::sdk::EffectApi>,
    /// The engine's ET machine (its globals and instance table), lent for the frame.
    pub et: Option<&'a mut crate::et::Machine>,
    /// The random streams (their master generator) where no engine calls answer for them (the field).
    pub streams: Option<&'a mut crate::field::rng_streams::RngStreams>,
}

impl Host<'_> {
    /// One vector-unit draw in [0, 1) (0x3c4).
    pub fn draw(&mut self) -> f32 {
        self.vu.draw(self.crt)
    }

    /// 0x510 (7989a0): the random streams' master generator.
    pub fn master_random(&mut self) -> u32 {
        if let Some(api) = self.api.as_deref_mut() {
            return api.effect_random();
        }
        match self.streams.as_deref_mut() {
            Some(s) => s.next_master(),
            None => {
                log::error!("GAP: an effect draws from the master generator with no random streams lent");
                0
            }
        }
    }
}

/// What a driver reads of the characters' bodies.
pub trait Bodies: std::fmt::Debug {
    /// The worker whose character is `actor` (its +0x40), when it is bound to a body.
    fn actor_body(&self, actor: i32) -> Option<usize>;
    /// The world matrix of element `element` of worker `worker`'s body.
    fn body_element_matrix(&self, worker: usize, element: i32) -> Option<Mat>;
    /// The place of worker `worker`'s body (Sg_GetPlayerPos, 0x418).
    fn body_position(&self, worker: usize) -> Option<[f32; 3]>;
    /// The world matrix of worker `worker`'s body (opus_chara_root_m_get 833f80, 0x348: chr +0x1d0).
    fn body_root_matrix(&self, worker: usize) -> Option<Mat>;
    /// Option point `key` of worker `worker`'s body (Ch_OptposGet 8354f0, through 0x668 for point 0).
    fn body_option_point(&self, worker: usize, key: usize) -> Option<[f32; 4]>;
}

/// No bodies (a driver run outside the field).
#[derive(Debug)]
pub struct NoBodies;

impl Bodies for NoBodies {
    fn actor_body(&self, _: i32) -> Option<usize> {
        None
    }
    fn body_element_matrix(&self, _: usize, _: i32) -> Option<Mat> {
        None
    }
    fn body_position(&self, _: usize) -> Option<[f32; 3]> {
        None
    }
    fn body_root_matrix(&self, _: usize) -> Option<Mat> {
        None
    }
    fn body_option_point(&self, _: usize, _: usize) -> Option<[f32; 4]> {
        None
    }
}

/// What a driver call asks of the event system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Signals {
    /// The effect is ready (the loader's running state becomes signalled).
    pub ready: bool,
    /// The effect is done (the loader frees it).
    pub done: bool,
}

/// A loaded effect and its driver's state.
#[derive(Debug, Clone)]
pub struct Effect {
    pub magic: u32,
    /// The magic file's header (GetEffectOverlayTable(0); 0 none): +0x1c its own script.
    pub header: u32,
    pub shape: Shape,
    pub layout: Layout,
    pub space: Space,
    pub env: Env,
    pub table: Vec<Program>,
    /// The program names the runtime does not have yet.
    pub missing: Vec<String>,
    /// The engine calls on the field's state this entry made ([`FieldAsk`]), for the field to apply.
    pub field_asks: Vec<FieldAsk>,
    pub group: u32,
    /// The file's other particle groups, each with its own pool and programs ([`Effect::with_group`]).
    pub more_groups: Vec<ParticleGroup>,
    pub part: Part,
    /// The run's three steps done: the busy check, the ready call, the ready answer.
    pub checked: bool,
    pub ready_sent: bool,
    pub ready: bool,
    /// The frame callback registered (once; `callback_on` while it runs).
    pub callback_set: bool,
    pub callback_on: bool,
    /// The timeline: its entry running, its frame count; the callback's frame count; the draw's idle count.
    pub timeline_on: bool,
    pub frames: u32,
    pub callback_frames: u32,
    pub idle: u32,
    /// The engine matrices the driver keeps for the programs: the world (the camera's view), the frame (the
    /// part's placement), the camera (world · frame) and the view (the same).
    pub world: Mat,
    pub frame: Mat,
    pub camera: Mat,
    pub view: Mat,
    /// The render requests of the last callback.
    pub render: Vec<RenderCall>,
    /// The file's own draw its last such part brought ([`super::DrawHook`]).
    pub draw_hook: Option<super::DrawHook>,
    /// The render entries its draws made (a battle program's; the field's effect has the field's).
    pub shape_entries: crate::field::effects::ShapeEntries,
    /// A timeline effect's driver state, and the screen shake offsets its last run set.
    pub timeline: Option<Box<super::timeline::Timeline>>,
    pub screen_shake: Option<[u32; 2]>,
    /// A toolkit driver's state.
    pub toolkit: Option<Box<super::battle_magic::Toolkit>>,
    /// An ET overlay's machine and instance.
    pub et: Option<Box<EtOverlay>>,
    /// An rcef file's framework state.
    pub rcef: Option<Box<super::rcef::Rcef>>,
    /// An Ego-toolkit file's state.
    pub ego: Option<Box<super::ego::Ego>>,
    /// Effect 505's state.
    pub bit_parts: Option<Box<super::bit_parts::BitParts>>,
    pub actor_parts: Option<Box<super::actor_parts::ActorParts>>,
    pub event_effect: Option<super::event_effects_bsil::EventEffect>,
    pub scan: Option<Box<super::scan::Scan>>,
    pub one_part: Option<Box<super::one_part::OnePart>>,
    pub swallow: Option<Box<super::swallow::Swallow>>,
    pub own_command: Option<super::own_commands::OwnCommand>,
    pub route: Option<Box<super::event_effects_route::RouteEffect>>,
}

/// An ET overlay's state: the instance's header (0 before the start; the machine is the engine's), and the overlay's
/// particle parts: their keys (DAT 100b9280: file << 16 | the object's +0x1a; 0 free), the groups bound by
/// OEF2 index (DAT 100b9040) and the copy hook +0x4c keeps (DAT 100b9180).
#[derive(Debug, Clone, PartialEq)]
pub struct EtOverlay {
    pub instance: u32,
    pub parts: Vec<Part>,
    pub keys: [u32; 0x40],
    pub groups: [u32; 0x40],
    pub saved: [u32; 0x40],
}

impl Default for EtOverlay {
    fn default() -> Self {
        EtOverlay {
            instance: 0,
            parts: vec![Part::default(); ET_PART_COUNT as usize],
            keys: [0; 0x40],
            groups: [0; 0x40],
            saved: [0; 0x40],
        }
    }
}

/// The overlay's hooks over an effect (its space lent to the machine) and the frame's host.
struct EtHooks<'e, 'h, 'a> {
    effect: &'e mut Effect,
    host: &'h mut Host<'a>,
    parts: &'e mut Vec<Part>,
    keys: &'e mut [u32; 0x40],
    groups: &'e mut [u32; 0x40],
}

impl EtHooks<'_, '_, '_> {
    /// The environment's lists from the object's group (+0xd0's +0x14 / +0x18 / +0x1c, DAT 100b9160..).
    fn lists(&mut self, m: &Space, obj: u32) {
        let group = m.u32(obj + 0xd0);
        self.effect.env.lists = [m.u32(group + 0x14), m.u32(group + 0x18), m.u32(group + 0x1c)];
    }

    /// Run `f` on part `i` in the particle runtime over `m` (the overlay's own flag up), under `mats` when given.
    fn with_part<T>(
        &mut self,
        m: &mut Space,
        i: usize,
        mats: Option<&crate::et::PartMatrices>,
        f: impl FnOnce(&mut Run, &mut Part) -> T,
    ) -> T {
        let mut part = std::mem::take(&mut self.parts[i]);
        let e = &mut *self.effect;
        if let Some(x) = mats {
            (e.world, e.frame, e.camera, e.view) = (x.world, x.frame, x.camera, x.view);
        }
        let screen = mats.map_or(self.host.screen, |x| x.screen);
        let out = e.run_part_on(m, self.host, true, screen, &mut part, f);
        self.parts[i] = part;
        out
    }
}

impl crate::et::Hooks for EtHooks<'_, '_, '_> {
    fn release_render(&mut self, call: super::RenderCall) {
        self.effect.render.push(call);
    }
    fn bind_group(&mut self, m: &mut Space, obj: u32) {
        self.lists(m, obj);
        let group = m.u32(obj + 0xd0);
        let file = self.effect.layout.oef2;
        let count = u32::from(m.u16(file + 0x50));
        let Some(i) = (0..count).find(|&i| relocate::oef2_particle(m, file, i) == group) else { return };
        if self.groups[i as usize] == 0 {
            self.groups[i as usize] = group;
            // 0xb1c (_pppInitData) with the own flag up: the group bound to its program table.
            let magic = self.effect.magic;
            let own = super::et_layouts::ET_GROUP_TABLES.iter().find(|e| e.0 == magic);
            let table = own.and_then(|e| e.1.get(i as usize)).copied().unwrap_or(self.effect.layout.table);
            relocate::bind(m, group, table);
        }
    }

    fn start_part(&mut self, m: &mut Space, obj: u32) {
        self.lists(m, obj);
        let key = u32::from(m.u8(obj + crate::et::object::FILE)) << 16 | u32::from(m.u16(obj + 0x1a));
        let i = match self.keys.iter().position(|&k| k == key) {
            Some(i) => {
                self.with_part(m, i, None, |r, p| p.free(r));
                i
            }
            None => match self.keys.iter().position(|&k| k == 0) {
                Some(i) => i,
                None => {
                    log::error!(
                        "ET: every overlay part is in use: the original frees and overwrites past the 0x40"
                    );
                    return;
                }
            },
        };
        self.keys[i] = key;
        let rec = ET_PARTS + i as u32 * 0x80;
        m.set_u32(obj + 0xbc, rec);
        let group = m.u32(obj + 0xd0);
        let record = m.u32(m.u32(group + 0x10) + u32::from(m.u8(obj + 0xd4)) * 4);
        // 100023f0: _pppStartPart(record, 0x1000, the group's part, 1) with the own flag up.
        let part = self.with_part(m, i, None, |r, _| Part::start(r, 0x1000, record));
        self.parts[i] = part;
        m.set_u32(rec + 0x70, 0x1000_1000);
        m.set_u32(rec + 0x74, 0x1000_1000);
        m.set_u32(rec + 0x78, 0);
    }

    fn run_part(&mut self, m: &mut Space, obj: u32, mats: &crate::et::PartMatrices) -> bool {
        let rec = m.u32(obj + 0xbc);
        self.lists(m, obj);
        let i = usize::from(m.u16(rec + 0x1e));
        {
            let p = &mut self.parts[i];
            for k in 0..12 {
                p.place[k] = m.f32(rec + 0x40 + k as u32 * 4);
            }
            for k in 0..4 {
                p.colour[k] = m.u16(rec + 0x70 + k as u32 * 2);
            }
            p.word = m.u32(rec + 0x78);
        }
        // 0xb20 (712250) with the own flag up; a finished part's key freed and the part with it (0xb24).
        let done = self.with_part(m, i, Some(mats), |r, p| p.update(r, 0x30));
        if done {
            self.keys[i] = 0;
            self.with_part(m, i, None, |r, p| p.free(r));
        }
        done
    }

    fn kill_part(&mut self, m: &mut Space, obj: u32) {
        let rec = m.u32(obj + 0xbc);
        if m.u8(obj + 0xbb) != 3 || rec == 0 {
            return;
        }
        let i = usize::from(m.u16(rec + 0x1e));
        self.with_part(m, i, None, |r, p| p.free(r));
        self.keys[i] = 0;
        m.set_u8(obj + 0xbb, 0);
        m.set_u32(obj + 0xbc, 0);
    }

    fn vu(&mut self) -> &mut VuRand {
        self.host.vu
    }

    fn init_env(&mut self, m: &mut Space, header: u32) {
        if self.effect.env.lists[0] != 0 {
            return;
        }
        // 0xb18 (7169d0 → pppInitEnv): the pool over the instance's particle memory.
        let (base, size) = (m.u32(header + 0xa0), m.u32(header + 0xa4));
        self.effect.env.pool = super::Pool::init(m, base, size);
        log::trace!("ET: the environment's +0x14 cleared; the debug switch's 0xb48 is off");
    }
}

/// A program name with the static lifetime programs carry (each distinct name kept once).
fn intern(name: &str) -> &'static str {
    static NAMES: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(n) = names.iter().find(|n| **n == name) {
        return n;
    }
    let n: &'static str = Box::leak(name.to_owned().into_boxed_str());
    names.push(n);
    n
}

/// The programs the table at `table` of an effect file names, and the names the runtime does not have yet.
pub(super) fn program_table(dll: &DllData, table: u32) -> (Vec<Program>, Vec<String>) {
    let mut missing = Vec::new();
    let programs = dll
        .program_names(table)
        .iter()
        .map(|n| {
            let name = intern(n);
            super::programs::by_name(name).unwrap_or_else(|| {
                missing.push(n.clone());
                Program { name, ..Program::default() }
            })
        })
        .collect();
    (programs, missing)
}

impl PartialEq for Effect {
    fn eq(&self, o: &Effect) -> bool {
        let names = |e: &Effect| e.table.iter().map(|p| p.name).collect::<Vec<_>>();
        self.magic == o.magic
            && self.space == o.space
            && self.env == o.env
            && self.more_groups.len() == o.more_groups.len()
            && self
                .more_groups
                .iter()
                .zip(&o.more_groups)
                .all(|(a, b)| (a.group, &a.env) == (b.group, &b.env))
            && names(self) == names(o)
            && self.part == o.part
            && (
                self.checked,
                self.ready_sent,
                self.ready,
                self.callback_set,
                self.callback_on,
                self.timeline_on,
            ) == (o.checked, o.ready_sent, o.ready, o.callback_set, o.callback_on, o.timeline_on)
            && (self.frames, self.callback_frames, self.idle) == (o.frames, o.callback_frames, o.idle)
            && (self.world, self.frame, self.camera, self.view) == (o.world, o.frame, o.camera, o.view)
            && self.render == o.render
            && self.shape_entries == o.shape_entries
            && self.timeline == o.timeline
            && self.screen_shake == o.screen_shake
            && self.toolkit == o.toolkit
            && self.rcef == o.rcef
            && self.scan == o.scan
            && self.one_part == o.one_part
            && self.swallow == o.swallow
            && self.own_command == o.own_command
    }
}

/// One of a file's particle groups past its first: its pool over its own work memory, its program table and programs.
#[derive(Debug, Clone)]
pub struct ParticleGroup {
    pub group: u32,
    pub env: Env,
    pub table: u32,
    pub programs: Vec<Program>,
}

/// Where such a group lies: its OEF2 file and its entry there, its program table, its work memory.
#[derive(Debug, Clone, Copy)]
pub struct GroupLayout {
    pub oef2: u32,
    pub entry: u32,
    pub table: u32,
    pub work: u32,
    pub work_size: u32,
}

/// The rigid inverse of a matrix: its turn transposed and the translation turned back (w row 0, 0, 0, 1).
pub(crate) fn rigid_inverse(p: &Mat) -> Mat {
    let d = f64::from;
    let mut o = [0.0; 16];
    for i in 0..3 {
        for j in 0..3 {
            o[i * 4 + j] = p[j * 4 + i];
        }
        let s = (d(p[4 * i]) * d(p[12]) + d(p[4 * i + 1]) * d(p[13])) + d(p[4 * i + 2]) * d(p[14]);
        o[12 + i] = (-s) as f32;
    }
    o[15] = 1.0;
    o
}

impl Effect {
    /// The set-up (the overlay's first entry): the OEF2 file's tables, its particle group 0 bound to the
    /// program table, the instance over the work buffer, the timeline (one entry from frame 0, until ended).
    pub fn load(magic: u32, dll: &DllData) -> Option<Effect> {
        let (shape, layout) = driver(magic)?;
        let mut space = Space::default();
        space.regions.push(super::Region { base: dll.va, bytes: dll.bytes.clone() });
        if !dll.rdata.is_empty() {
            space.regions.push(super::Region { base: dll.rdata_va, bytes: dll.rdata.clone() });
        }
        // (A thread emitter whose key names no target reads a whole one there: the words after the vector, d523a8 on,
        // which nothing writes.)
        space.regions.push(super::Region { base: SCRATCH_VECTOR, bytes: vec![0; 32] });
        if matches!(shape, Shape::EtOverlay { .. }) {
            space.regions.push(super::Region { base: ET_WORK, bytes: vec![0; layout.work_size as usize] });
            space
                .regions
                .push(super::Region { base: ET_PARTS, bytes: vec![0; (ET_PART_COUNT * 0x80) as usize] });
            for i in 0..ET_PART_COUNT {
                space.set_u16(ET_PARTS + i * 0x80 + 0x1e, i as u16);
            }
        }
        if matches!(shape, Shape::Rcef(_)) {
            Effect::rcef_regions(&mut space);
        }
        if let Some((base, size)) = super::diamond_dust::diamond_file(magic).and_then(|f| f.points) {
            space.regions.push(super::Region { base, bytes: vec![0; size as usize] });
        }
        if matches!(shape, Shape::Ego(_)) {
            // The engine's target lists, which an Ego file's EgoTgts keeps the address of.
            space.regions.push(super::Region { base: super::ego::TARGET_LISTS, bytes: vec![0; 0x20 * 0x20] });
            let end = match magic {
                570 | 597 => super::ixion_summon::MEMORY_END,
                601 => super::anima_summon::MEMORY_END,
                _ => 0,
            };
            if end != 0 {
                let base = dll.va + dll.bytes.len() as u32;
                let more = end - base;
                space.regions.push(super::Region { base, bytes: vec![0; more as usize] });
            }
        }
        use super::event_effects_route::RouteEvent;
        let simple_route = matches!(shape, Shape::RouteEvent(RouteEvent::LikiWaters | RouteEvent::JechtShot));
        if matches!(
            shape,
            Shape::BitParts
                | Shape::Scan
                | Shape::OnePart
                | Shape::Swallow(_)
                | Shape::OwnCommand(_)
                | Shape::EventEffect(_)
        ) || simple_route
        {
            space
                .regions
                .push(super::Region { base: layout.work, bytes: vec![0; layout.work_size as usize] });
        }
        if let Shape::ActorParts(_) = shape {
            space.regions.push(super::Region {
                base: layout.work,
                bytes: vec![0; super::actor_parts::WORK_SIZE as usize],
            });
        }
        let (table, mut missing) = program_table(dll, layout.table);
        if !missing.is_empty() {
            log::error!("GAP: effect {magic}: particle programs not ported: {missing:?}");
        }
        relocate::oef2_set(&mut space, layout.oef2);
        if let Some(&(_, second)) = super::et_layouts::ET_SECOND_HEADERS.iter().find(|s| s.0 == magic) {
            relocate::oef2_set_from(&mut space, layout.oef2, second);
        }
        // An ET overlay's groups are bound by its script (0xb1c), an rcef file's at its start (rcefMainInit),
        // not at the load.
        let et_shape = matches!(shape, Shape::EtOverlay { .. } | Shape::Rcef(_) | Shape::Ego(_));
        // (An actor-parts file and 0481 bind their own group, not the OEF2's.)
        let group = match shape {
            _ if et_shape => 0,
            // A toolkit file with no programs has no group either.
            Shape::Toolkit(_) if layout.table == 0 => 0,
            Shape::ActorParts(k) => {
                k.group().unwrap_or_else(|| relocate::oef2_entry(&space, layout.oef2, 8, 0))
            }
            Shape::Swallow(k) => k.group(),
            Shape::OwnCommand(k) => {
                k.group().unwrap_or_else(|| relocate::oef2_particle(&mut space, layout.oef2, 0))
            }
            Shape::EventEffect(k) => {
                k.group().unwrap_or_else(|| relocate::oef2_particle(&mut space, layout.oef2, 0))
            }
            _ => relocate::oef2_particle(&mut space, layout.oef2, 0),
        };
        let no_group = et_shape || group == 0;
        if !no_group {
            relocate::bind(&mut space, group, layout.table);
        }
        let lists = if no_group {
            [0; 3]
        } else {
            [space.u32(group + 0x14), space.u32(group + 0x18), space.u32(group + 0x1c)]
        };
        let mut env = Env::new(&mut space, group, lists, layout.work, layout.work_size);
        // Effect 505: the second pool after the first (its size the group's byte +1 · 0x2000, as the map
        // effects' runtime reads it).
        let second = if no_group { 0 } else { u32::from(space.u8(group + 1)) << 13 };
        if (matches!(shape, Shape::BitParts | Shape::EventEffect(_)) || simple_route) && second != 0 {
            let at = layout.work
                + match shape {
                    Shape::EventEffect(k) => k.second_pool(),
                    _ => layout.work_size,
                };
            space.regions.push(super::Region { base: at, bytes: vec![0; second as usize] });
            env.overflow_pool = Some(super::Pool::init(&mut space, at, second));
        }
        // An actor-parts file's second pool at work + 0x80400 (0484: + 0x80000; inside its buffer).
        if let Shape::ActorParts(k) = shape
            && second != 0
        {
            let at = layout.work + k.second_pool();
            env.overflow_pool = Some(super::Pool::init(&mut space, at, second));
        }
        let more_groups = super::overdrives::more_groups(magic)
            .iter()
            .map(|g| {
                if g.oef2 != layout.oef2 {
                    relocate::oef2_set(&mut space, g.oef2);
                }
                let group = relocate::oef2_particle(&mut space, g.oef2, g.entry);
                let (programs, unknown) = program_table(dll, g.table);
                if !unknown.is_empty() {
                    log::error!("GAP: effect {magic}: particle programs not ported: {unknown:?}");
                    missing.extend(unknown);
                }
                relocate::bind(&mut space, group, g.table);
                // (A bit-parts file's: its work memory is no part of the file.)
                let second = u32::from(space.u8(group + 1)) << 13;
                let apart = shape == Shape::BitParts;
                if apart {
                    let bytes = vec![0; (g.work_size + second) as usize];
                    space.regions.push(super::Region { base: g.work, bytes });
                }
                let lists = [0x14, 0x18, 0x1c].map(|o| space.u32(group + o));
                let mut env = Env::new(&mut space, group, lists, g.work, g.work_size);
                if apart && second != 0 {
                    env.overflow_pool = Some(super::Pool::init(&mut space, g.work + g.work_size, second));
                }
                ParticleGroup { group, env, table: g.table, programs }
            })
            .collect();
        // (The reels' own, 10001000: its textures and sounds.)
        if let Some(file) = super::reels::reel_file(magic) {
            relocate::oef2_set(&mut space, file.reel_oef2);
        }
        // (0304's, 0568's, 0307's and 0605's starts set their second file, its sounds and later textures, as well.)
        match super::ifrit_summon::summon_file(magic) {
            Some(file) => relocate::oef2_set(&mut space, file.sounds),
            None if let Some(file) = super::shiva_summon::shiva_file(magic) => {
                relocate::oef2_set(&mut space, file.sounds);
            }
            None if let Some(file) = super::diamond_dust::diamond_file(magic) => {
                relocate::oef2_set(&mut space, file.sounds);
            }
            None if let Some(file) = super::magus_summon::magus_file(magic) => {
                relocate::oef2_set(&mut space, file.sounds);
            }
            None if let Some(file) = super::yojimbo_summon::yojimbo_file(magic) => {
                relocate::oef2_set(&mut space, file.sounds);
            }
            None if let Some(file) = super::bahamut_summon::bahamut_file(magic) => {
                relocate::oef2_set(&mut space, file.sounds);
            }
            None => {
                if let Some(file) = super::hellfire::sounds(magic) {
                    relocate::oef2_set(&mut space, file);
                }
            }
        }
        let actor_parts = match shape {
            Shape::ActorParts(k) => Some(Box::new(super::actor_parts::ActorParts::new(k))),
            _ => None,
        };
        let bit_parts = super::bit_parts::layout(magic)
            .filter(|_| shape == Shape::BitParts)
            .map(|l| Box::new(super::bit_parts::BitParts::new(l, &space)));
        let event_effect = match shape {
            Shape::EventEffect(k) => Some(super::event_effects_bsil::EventEffect::new(k, &space)),
            _ => None,
        };
        let route = match shape {
            Shape::RouteEvent(r) => {
                Some(Box::new(super::event_effects_route::RouteEffect::new(r, &mut space, dll, &mut missing)))
            }
            _ => None,
        };
        Some(Effect {
            magic,
            header: dll.overlay_table.unwrap_or(0),
            shape,
            layout,
            space,
            env,
            table,
            missing,
            field_asks: Vec::new(),
            group,
            more_groups,
            part: Part::default(),
            checked: false,
            ready_sent: false,
            ready: false,
            callback_set: false,
            callback_on: false,
            timeline_on: true,
            frames: 0,
            callback_frames: 0,
            idle: 0,
            world: IDENTITY,
            frame: IDENTITY,
            camera: IDENTITY,
            view: IDENTITY,
            render: Vec::new(),
            draw_hook: None,
            shape_entries: Default::default(),
            timeline: match shape {
                Shape::Timeline(t) => Some(Box::new(super::timeline::Timeline::new(t))),
                Shape::LoopingPart
                | Shape::BitParts
                | Shape::ActorParts(_)
                | Shape::EventEffect(_)
                | Shape::Toolkit(_)
                | Shape::EtOverlay { .. }
                | Shape::Rcef(_)
                | Shape::Ego(_)
                | Shape::RouteEvent(_)
                | Shape::OnePart
                | Shape::Swallow(_)
                | Shape::OwnCommand(_)
                | Shape::Scan => None,
            },
            screen_shake: None,
            toolkit: match shape {
                Shape::Toolkit(t) => {
                    let mut k = super::battle_magic::Toolkit::new(t);
                    k.overdrive = super::overdrives::layout(magic)
                        .map(|(o, _, _)| Box::new(super::overdrives::OverdriveState::new(o)));
                    Some(Box::new(k))
                }
                _ => None,
            },
            et: matches!(shape, Shape::EtOverlay { .. }).then(|| Box::new(EtOverlay::default())),
            rcef: match shape {
                Shape::Rcef(r) => Some(Box::new(super::rcef::Rcef::new(r))),
                _ => None,
            },
            ego: match shape {
                Shape::Ego(l) => Some(Box::new(super::ego::Ego::new(l))),
                _ => None,
            },
            bit_parts,
            actor_parts,
            event_effect,
            scan: (shape == Shape::Scan).then(|| Box::new(super::scan::Scan::new())),
            one_part: (shape == Shape::OnePart).then(Box::default),
            own_command: match shape {
                Shape::OwnCommand(k) => Some(k.state()),
                _ => None,
            },
            swallow: match shape {
                Shape::Swallow(k) => Some(Box::new(super::swallow::Swallow::new(k))),
                _ => None,
            },
            route,
        })
    }

    /// `f` with the file's particle group `n` in place of its first (0: the first itself).
    pub(super) fn with_group<T>(&mut self, n: usize, f: impl FnOnce(&mut Effect) -> T) -> T {
        self.take_group(n);
        let out = f(self);
        self.take_group(n);
        out
    }

    fn take_group(&mut self, n: usize) {
        let Some(g) = n.checked_sub(1).and_then(|k| self.more_groups.get_mut(k)) else { return };
        std::mem::swap(&mut self.group, &mut g.group);
        std::mem::swap(&mut self.env, &mut g.env);
        std::mem::swap(&mut self.layout.table, &mut g.table);
        std::mem::swap(&mut self.table, &mut g.programs);
    }

    fn run_with<T>(&mut self, h: &mut Host, own: bool, f: impl FnOnce(&mut Run, &mut Part) -> T) -> T {
        let mut part = std::mem::take(&mut self.part);
        let out = self.run_part(h, own, &mut part, f);
        self.part = part;
        out
    }

    /// Run `f` on `part` in the particle runtime with this effect's space and matrices (`own`: the effect's
    /// own flag up, as the driver sets it around a part's step).
    pub(super) fn run_part<T>(
        &mut self,
        h: &mut Host,
        own: bool,
        part: &mut Part,
        f: impl FnOnce(&mut Run, &mut Part) -> T,
    ) -> T {
        let mut space = std::mem::take(&mut self.space);
        let screen = h.screen;
        let out = self.run_part_on(&mut space, h, own, screen, part, f);
        self.space = space;
        out
    }

    /// [`Effect::run_part`] over a space lent out of the effect (the ET machine's), with `screen`.
    pub(super) fn run_part_on<T>(
        &mut self,
        m: &mut Space,
        h: &mut Host,
        own: bool,
        screen: Mat,
        part: &mut Part,
        f: impl FnOnce(&mut Run, &mut Part) -> T,
    ) -> T {
        let mut r = Run {
            m,
            env: &mut self.env,
            table_va: self.layout.table,
            table: &self.table,
            paused: *h.paused,
            vu: h.vu,
            crt: h.crt,
            objects: 0,
            slots: 0,
            part_scale: [1.0; 4],
            part_colour: [0x1000; 4],
            part_word: 0,
            view: self.view,
            camera: self.camera,
            frame: self.frame,
            world: self.world,
            screen,
            camera_pos: [0.0; 4],
            ref_index: 0,
            part_draining: false,
            map_id: h.map_id,
            vertex_ap_slow: false,
            vertex_lc_extend: false,
            transfers: &[],
            draw_hook: self.draw_hook,
            magic: self.magic,
            scene: Scene { event: h.event, own_magic: own, map_part: None, map_part_id: 0 },
            render: std::mem::take(&mut self.render),
        };
        let out = f(&mut r, part);
        self.render = std::mem::take(&mut r.render);
        out
    }

    /// The part start with the driver's placement: (−16, −13, 259) facing the camera, scale 0.0916.
    fn start_part(&mut self, h: &mut Host) {
        let group = self.group;
        self.run_with(h, false, |r, part| {
            let record = r.m.u32(r.m.u32(group + 0x10));
            *part = Part::start(r, 0x1000, record);
            let s = f32::from_bits(0x3dbb_b0e6);
            part.place = [-16.0, -13.0, 259.0, 1.0, 0.0, 0.0, 0.0, f32::from_bits(1), s, s, s, 1.0];
        });
    }

    /// The timeline entry's update: the matrices (the frame: the camera's turn undone, at the part's position
    /// through it, scaled by the part's scale; the camera and the view: world · frame), the pause after 800
    /// frames, the part's step with the magic's own flag set (a finished part is freed and started again).
    fn update(&mut self, h: &mut Host) {
        let inv = rigid_inverse(&h.view);
        let mut m = inv;
        let pos = [self.part.place[0], self.part.place[1], self.part.place[2], self.part.place[3]];
        m[12..16].copy_from_slice(&apply4(&inv, pos));
        let mut scale = IDENTITY;
        let s = self.part.place[8];
        scale[0] = s;
        scale[5] = s;
        scale[10] = s;
        self.frame = mul(&m, &scale);
        self.camera = mul(&self.world, &self.frame);
        self.view = self.camera;
        if self.frames > 800 {
            *h.paused = true;
        }
        let done = self.run_with(h, true, |r, part| part.update(r, 0x30));
        if done {
            self.run_with(h, false, |r, part| part.free(r));
            self.start_part(h);
        }
    }

    /// The run (after the scripts, while the loader runs the effect): on a ticking frame, once the effect
    /// system is free, the ready call; ready once it is answered.
    pub fn run(&mut self, h: &mut Host) -> Signals {
        RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Some(mut et) = self.et.take() {
            // 10001110: the instance's run list (opu_main_host(1, 0)); its packet pointers (+0x54 / +0x58) are the
            // renderer's.
            if et.instance != 0 {
                self.et_host(&mut et, h, 0);
            }
            self.et = Some(et);
            return Signals::default();
        }
        if let Some(mut t) = self.toolkit.take() {
            self.toolkit_run(&mut t, h);
            self.toolkit = Some(t);
            return Signals::default();
        }
        if self.rcef.is_some() {
            // Entries 2 and 3 only set the particle runtime's pool (the effect's own here).
            return Signals::default();
        }
        if let Some(mut sc) = self.scan.take() {
            // Entry 3 (10001e00).
            self.scan_run(&mut sc, h);
            self.scan = Some(sc);
            return Signals::default();
        }
        if let Some(mut o) = self.one_part.take() {
            self.one_part_run(&mut o, h);
            self.one_part = Some(o);
            return Signals::default();
        }
        if let Some(mut o) = self.own_command.take() {
            self.own_run(&mut o, h);
            self.own_command = Some(o);
            return Signals::default();
        }
        if let Some(mut s) = self.swallow.take() {
            self.swallow_run(&mut s, h);
            self.swallow = Some(s);
            return Signals::default();
        }
        if let Some(mut eg) = self.ego.take() {
            // Entry 3: the ready sequence.
            self.ego_run(&mut eg, h);
            self.ego = Some(eg);
            return Signals::default();
        }
        if let Some(mut r) = self.route.take() {
            let s = self.route_run(&mut r, h);
            self.route = Some(r);
            return s;
        }
        if matches!(self.shape, Shape::Timeline(_)) {
            let (s, out) = self.timeline_run(h);
            self.screen_shake = out.shake;
            return s;
        }
        if let Some(mut b) = self.bit_parts.take() {
            self.bit_parts_set_up(&mut b, h);
            self.bit_parts = Some(b);
        }
        let mut s = Signals::default();
        // (505's run waits for a ticking frame; 0490's, the actor-parts files' and the event effects' do not.)
        let gate = self.actor_parts.is_none()
            && self.event_effect.is_none()
            && self.bit_parts.as_ref().is_none_or(|b| b.layout.run_ticking_gate);
        if gate && !h.ticking {
            return s;
        }
        if !self.checked {
            if h.busy {
                return s;
            }
            self.checked = true;
        }
        if !self.ready_sent {
            self.ready_sent = true;
            s.ready = true;
        }
        self.ready = true;
        if let Some(mut a) = self.actor_parts.take() {
            let more = self.actor_parts_run(&mut a, h);
            self.actor_parts = Some(a);
            s.done |= more.done;
        }
        if let Some(mut e) = self.event_effect.take() {
            if let super::event_effects_bsil::EventEffect::FinalAeon(o) = &mut e {
                s.done |= self.aeon_run(o, h).done;
            }
            self.event_effect = Some(e);
        }
        s
    }

    /// The draw (the draw phase, while the loader runs the effect) and then the frame callback when it is on:
    /// event bit 0 turns the callback on (once); bit 1 turns it off, ends the timeline and reports the effect
    /// done.
    pub fn draw(&mut self, h: &mut Host) -> Signals {
        if let Some(mut et) = self.et.take() {
            // 10001190: the view matrices (7c0070 / 7bba50 on DAT 113fcd0 / 113fd10), the draw list
            // (opu_main_host(1, 1)), the draw (opp_main(1)). (The run's releases of ended objects' render data
            // stay for this frame's draws.)
            self.render.retain(|c| {
                matches!(c, super::RenderCall::Release { .. } | super::RenderCall::Destroy { .. })
            });
            if et.instance != 0 {
                // The texture cue's uploads and the view / screen matrices are instance 0's draw step's (800670,
                // before the effects' draws).
                self.et_host(&mut et, h, 1);
            }
            self.et = Some(et);
            return Signals::default();
        }
        if let Some(mut t) = self.toolkit.take() {
            self.render.clear();
            self.toolkit_draw(&mut t, h);
            self.toolkit = Some(t);
            return Signals::default();
        }
        if let Some(mut rc) = self.rcef.take() {
            // Entry 4: rcefMainProcRunAfter.
            self.rcef_draw(&mut rc, h);
            self.rcef = Some(rc);
            return Signals::default();
        }
        if let Some(mut sc) = self.scan.take() {
            // Entry 4 (10002120) and the frame-final callback (100012e0).
            self.render.clear();
            self.scan_draw(&mut sc, h);
            self.scan = Some(sc);
            return Signals::default();
        }
        if let Some(mut o) = self.one_part.take() {
            self.render.clear();
            self.one_part_draw(&mut o, h);
            self.one_part = Some(o);
            return Signals::default();
        }
        if let Some(mut o) = self.own_command.take() {
            self.render.clear();
            self.own_draw(&mut o, h);
            self.own_command = Some(o);
            return Signals::default();
        }
        if let Some(mut s) = self.swallow.take() {
            self.render.clear();
            self.swallow_draw(&mut s, h);
            self.swallow = Some(s);
            return Signals::default();
        }
        if let Some(mut eg) = self.ego.take() {
            // Entry 4: the toolkit's frame.
            self.ego_draw(&mut eg, h);
            self.ego = Some(eg);
            return Signals::default();
        }
        if let Some(mut r) = self.route.take() {
            let s = self.route_draw(&mut r, h);
            self.route = Some(r);
            return s;
        }
        if matches!(self.shape, Shape::Timeline(_)) {
            self.render.clear();
            return self.timeline_draw(h);
        }
        if let Some(mut b) = self.bit_parts.take() {
            let s = self.bit_parts_draw(&mut b, h);
            self.bit_parts = Some(b);
            return s;
        }
        if let Some(mut e) = self.event_effect.take() {
            let s = self.event_effect_draw(&mut e, h);
            self.event_effect = Some(e);
            return s;
        }
        if let Some(mut a) = self.actor_parts.take() {
            let s = self.actor_parts_draw(&mut a, h);
            self.actor_parts = Some(a);
            return s;
        }
        let mut s = Signals::default();
        if !self.ready {
            return s;
        }
        self.world = h.view;
        if h.event_bits & 1 != 0 && !self.callback_set {
            self.callback_frames = 0;
            self.callback_on = true;
            self.callback_set = true;
        }
        if h.event_bits & 2 != 0 {
            self.callback_on = false;
            self.end_timeline(h);
            s.done = true;
        } else {
            self.idle = self.idle.wrapping_add(1);
        }
        if self.callback_on {
            self.callback(h);
        }
        s
    }

    /// Whether its parts are drawn by a callback of the frame's end (the looping part's), not in the draw entry.
    pub fn draws_in_finals(&self) -> bool {
        // (Scan's parts step in its final callback, list 0x40 too.)
        matches!(self.shape, Shape::LoopingPart | Shape::Scan)
    }

    /// Where the render calls of its callback of the frame's end start, when only some of its calls are that
    /// callback's.
    pub fn finals_from(&self) -> Option<usize> {
        let ego = || self.ego.as_ref().and_then(|e| e.finals_from);
        self.route.as_ref().and_then(|r| r.finals_from()).or_else(ego)
    }

    /// Whether its engine calls need the engine itself (the effect API), not only the bodies.
    pub fn calls_engine(&self) -> bool {
        use super::event_effects_route::RouteEvent;
        self.toolkit.is_some()
            || self.ego.is_some()
            || self.et.is_some()
            || self.shape == Shape::RouteEvent(RouteEvent::KilikaTemple)
            || matches!(self.event_effect, Some(super::event_effects_bsil::EventEffect::FinalAeon(_)))
    }

    /// The overlay's frame final (hook +0x74, 10001220): its instance's third list (opu_main_host(1, 2)).
    pub fn et_final(&mut self, h: &mut Host) {
        if let Some(mut et) = self.et.take() {
            if et.instance != 0 {
                self.et_host(&mut et, h, 2);
            }
            self.et = Some(et);
        }
    }

    /// The file's own end asked for (op_ovl_effect_forced_free for magic 0x29f: its table's +0x20).
    pub fn ask_own_end(&mut self) {
        match self.toolkit.as_mut().and_then(|t| t.overdrive.as_mut()) {
            Some(od) => od.end_asked = true,
            None => log::error!("effect {}: its own end is asked for, and it has none", self.magic),
        }
    }

    /// Its instance's lists ended, with its first bound object's effect done.
    pub fn et_end_lists(&mut self, h: &mut Host) {
        if let Some(machine) = h.et.as_deref_mut() {
            machine.end_lists(&mut self.space, -1, &mut h.api);
        }
    }

    /// Whether this effect runs an ET instance.
    pub fn et_running(&self) -> bool {
        self.et.as_ref().is_some_and(|e| e.instance != 0)
    }

    /// opu_main_host(1, phase) over the overlay's instance, its hooks on this effect.
    fn et_host(&mut self, et: &mut EtOverlay, h: &mut Host, phase: u8) {
        let Some(machine) = h.et.take() else {
            log::error!("effect {}: an ET overlay runs without the engine's ET machine", self.magic);
            return;
        };
        let mut space = std::mem::take(&mut self.space);
        let mut api = h.api.take();
        let EtOverlay { parts, keys, groups, .. } = et;
        let mut hooks = EtHooks { effect: self, host: h, parts, keys, groups };
        machine.host(&mut space, 1, phase, api.as_deref_mut(), &mut hooks);
        if phase == 1 {
            // opp_main(1).
            machine.draw_main(&mut space, 1, api.as_deref_mut(), h.vu, &mut self.render);
        }
        h.api = api;
        h.et = Some(machine);
        self.space = space;
    }

    /// A battle effect's start (the overlay's first entry, with the effect's id): the toolkit drivers' start.
    pub fn start(&mut self, h: &mut Host, id: u32) {
        if let Some(mut et) = self.et.take() {
            // 10001690: the work buffer, the file's OEF2 (the ET debug switch's other file is never taken), its
            // textures (0xb38), the instance from its kind-1 entry; 10001000: 0xb40(0x3400, 0x800), the overlay
            // table to the instance (+0x50), the file's own tables cleared, +0xc = work + 0x21200.
            log::trace!("effect {}: its textures (7e4830) come from its HD texture folder", self.magic);
            let data = relocate::oef2_entry(&self.space, self.layout.oef2, 1, 0);
            let Shape::EtOverlay { overlay, .. } = self.shape else { return };
            let Some(machine) = h.et.as_deref_mut() else {
                log::error!("effect {}: an ET overlay starts without the engine's ET machine", self.magic);
                self.et = Some(et);
                return;
            };
            let inst = machine.create(
                &mut self.space,
                1,
                data,
                self.layout.oef2,
                ET_WORK,
                0x200,
                id,
                h.api.as_deref_mut(),
            );
            self.space.set_u32(inst + crate::et::header::TABLE, overlay);
            self.space.set_u32(inst + 0xc, inst + 0x2_1200);
            log::trace!("effect {}: 0xb40(0x3400, 0x800) and the file's own tables' clearing", self.magic);
            machine.magic = self.magic;
            et.instance = inst;
            self.et = Some(et);
            return;
        }
        if let Some(mut t) = self.toolkit.take() {
            self.toolkit_start(&mut t, h, id);
            self.toolkit = Some(t);
        }
        if let Some(mut rc) = self.rcef.take() {
            self.rcef_start(&mut rc, h, id);
            self.rcef = Some(rc);
        }
        if let Some(mut eg) = self.ego.take() {
            self.ego_start(&mut eg, h, id);
            self.ego = Some(eg);
        }
        if let Some(mut r) = self.route.take() {
            self.route_start(&mut r, h, id);
            self.route = Some(r);
        }
        if let Some(mut sc) = self.scan.take() {
            self.scan_start(&mut sc, h, id);
            self.scan = Some(sc);
        }
        if let Some(mut o) = self.one_part.take() {
            self.one_part_start(&mut o, h, id);
            self.one_part = Some(o);
        }
        if let Some(mut o) = self.own_command.take() {
            self.own_start(&mut o, h, id);
            self.own_command = Some(o);
        }
        if let Some(mut s) = self.swallow.take() {
            self.swallow_start(&mut s, h, id);
            self.swallow = Some(s);
        }
    }

    /// A battle effect's stop (the overlay's second entry, MsEffectFree).
    pub fn stop(&mut self, h: &mut Host) {
        // MagicFile_Stop right after it: the texture variant is the first again.
        if let Some(machine) = h.et.as_deref_mut() {
            machine.texture_variant = 0;
        }
        if let Some(et) = self.et.as_mut() {
            // 10001820 (group ffa3321225): the actor of the last kind-1 instance made (DAT 11a0084's effect, its
            // low byte by 0x2a0) faces its battle facing again (0x2a4 7948a0, 0x2a8 MsSetBtlPosReset).
            if let Shape::EtOverlay { faces_back: true, .. } = self.shape {
                let id = h.et.as_deref().map_or(0, |m| m.instance_one_effect);
                if let Some(api) = h.api.as_deref_mut() {
                    let slot = id as u8;
                    let f = api.battle_facing(slot);
                    api.face(slot, f);
                }
            }
            // 100010d0: the work freed (0xc90); 0xcc4 (80a460) does nothing.
            et.instance = 0;
            if let Some(machine) = h.et.as_deref_mut() {
                machine.instances[1] = 0;
            }
            return;
        }
        if let Some(mut o) = self.own_command.take() {
            self.own_stop(&mut o, h);
            self.own_command = Some(o);
        }
        if let Some(mut s) = self.swallow.take() {
            self.swallow_stop(&mut s, h);
            self.swallow = Some(s);
        }
        if let Some(mut t) = self.toolkit.take() {
            self.toolkit_stop(&mut t, h);
            self.toolkit = Some(t);
        }
        if let Some(mut rc) = self.rcef.take() {
            self.rcef_stop(&mut rc, h);
            self.rcef = Some(rc);
        }
        if let Some(mut eg) = self.ego.take() {
            self.ego_stop(&mut eg, h);
            self.ego = Some(eg);
        }
        if let Some(mut r) = self.route.take() {
            self.route_stop(&mut r, h);
            self.route = Some(r);
        }
        if let Some(mut sc) = self.scan.take() {
            self.scan_stop(&mut sc, h);
            self.scan = Some(sc);
        }
    }

    fn end_timeline(&mut self, h: &mut Host) {
        if self.timeline_on {
            self.timeline_on = false;
            self.run_with(h, false, |r, part| part.free(r));
        }
    }

    /// The frame callback: the timeline's step (its entry started on frame 0, updated every frame; the frame
    /// count moves on ticking frames), then the callback's own count.
    fn callback(&mut self, h: &mut Host) {
        self.render.clear();
        if self.timeline_on {
            if self.frames == 0 {
                self.start_part(h);
            }
            self.update(h);
            if h.ticking {
                self.frames = self.frames.wrapping_add(1);
            }
        }
        self.callback_frames = self.callback_frames.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The event effects a play from New Game to the Mi'ihen Highroad starts. Each has a driver. What is
    /// still missing is inside that driver (a mesh, a pool, a bone write), not the "no driver" path.
    /// 0640's two groups' program tables lie one after the other, and every program of both is ported.
    #[test]
    fn effect_640_has_both_its_groups_programs() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let dll = DllData::read(&vfs.read("FFX/magic_0640.dll").unwrap()).unwrap();
        let e = Effect::load(640, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let tables = crate::ppp::et_layouts::ET_GROUP_TABLES[0].1;
        let first = ((tables[0] - tables[1]) / 0x28) as usize;
        assert_eq!((tables[0] - tables[1]) % 0x28, 0);
        assert_eq!(e.table.len(), first + dll.program_names(tables[0]).len());
        assert_eq!(e.table[first].name, dll.program_names(tables[0])[0]);
    }

    #[test]
    fn the_route_event_effects_have_a_driver() {
        const ROUTE: &[u32] = &[
            20, 208, 244, 249, 252, 260, 267, 303, 318, 367, 370, 371, 372, 374, 375, 376, 477, 479, 480,
            481, 483, 484, 487, 488, 489, 490, 496, 499, 505, 561, 638, 641, 662, 672, 673, 688, 689, 711,
        ];
        let missing: Vec<u32> = ROUTE.iter().copied().filter(|&id| driver(id).is_none()).collect();
        assert!(missing.is_empty(), "no driver: {missing:?}");
    }

    /// An engine that only listens: the sequences cued.
    #[derive(Debug, Default)]
    struct Listens {
        cued: Vec<i32>,
        main: Vec<u8>,
    }

    impl super::super::sdk::EffectApi for Listens {
        fn rcef_main(&mut self) -> &mut Vec<u8> {
            &mut self.main
        }
        fn map_package_number(&self) -> u32 {
            0
        }
        fn facing(&self, _: u8) -> Option<f32> {
            Some(0.0)
        }
        fn sounds_cue(&mut self, sounds: &[super::super::sdk::EffectSound], _: u32) {
            self.cued.extend(sounds.iter().map(|s| s.sequence));
        }
    }

    /// Every ported battle effect has the sounds of its file read as it starts: one that does not is silent.
    #[test]
    fn every_effect_cues_its_sounds() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let (mut silent, mut heard) = (Vec::new(), 0);
        for magic in 1..750u32 {
            let Ok(file) = vfs.read(&format!("FFX/magic_{magic:04}.dll")) else { continue };
            let dll = DllData::read(&file).unwrap();
            let Some(mut e) = Effect::load(magic, &dll) else { continue };
            let mut api = Listens::default();
            let own = super::super::sdk::EffectSound::sequences(&e.space, e.layout.oef2, 0, 1000);
            let (mut paused, mut vu, mut crt) = (false, VuRand::default(), Default::default());
            let mut machine = crate::et::Machine::default();
            let mut h = Host {
                ticking: true,
                busy: false,
                event_bits: 0,
                view: IDENTITY,
                screen: IDENTITY,
                paused: &mut paused,
                vu: &mut vu,
                crt: &mut crt,
                event: 0,
                map_id: 0,
                bodies: &NoBodies,
                api: Some(&mut api),
                et: Some(&mut machine),
                streams: None,
            };
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                e.start(&mut h, 0);
                for _ in 0..4 {
                    e.run(&mut h);
                }
            }));
            let left: Vec<i32> =
                own.iter().map(|s| s.sequence).filter(|q| *q > 0 && !api.cued.contains(q)).collect();
            heard += usize::from(!own.is_empty() && left.is_empty());
            if !left.is_empty() {
                silent.push((magic, ran.is_err(), left));
            }
        }
        eprintln!("{heard} effects cue their sounds");
        assert!(silent.is_empty(), "{} effects do not cue their sounds: {silent:?}", silent.len());
    }

    #[test]
    fn rigid_inverse_undoes_a_turn_and_move() {
        let m = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 6.0, 7.0, 1.0];
        let back = mul(&rigid_inverse(&m), &m);
        for (i, v) in back.iter().enumerate() {
            assert!((v - IDENTITY[i]).abs() < 1e-6, "{i}: {v}");
        }
    }
}
