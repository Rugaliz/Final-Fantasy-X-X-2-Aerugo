//! Event effects (00db / 00dc / 00de): the event system's side of the effect loader, as traced. The loader's
//! state goes 0 idle → 1 loading (00db) → 3 loaded (its tick, the frame after) → 4 running (00dc) → 5
//! signalled (by the effect program) → 6 freed → 0.
//!
//! The effect's driver runs as the original's: loaded when 00dc starts it (from the magic file's data), its run
//! after the scripts (the ready signal: state 4 → 5), its draw in the draw phase (its frame callback: the
//! particles and their render requests; the end it reports: state 6). An effect whose driver is not ported, or
//! whose file is missing, signals on its first run and never ends.

use crate::et::Final;
use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::Value;

use super::FieldState;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Effects {
    /// The loader's state (see the module notes) and the effect loaded.
    pub state: u8,
    pub id: i32,
    /// The last load failed: the game has no file for `id`.
    pub no_file: bool,
    /// The effect camera's handle (DAT 112c22c[0], the one ET opcode 39 opens; 0 none).
    pub camera: u32,
    /// The field's bodies (worker + 1) and their models that are in the ET machine's status table.
    pub et_bodies: Vec<(u32, u32)>,
    /// The event effects started so far (DAT 1133358: the start count in the effect's id).
    pub starts: u16,
    /// The event system's effect flags: `hold` (an effect holds the event), `request` ([1326b80]:
    /// 0 at the event's set-up and a battle's start, 1 an effect's load asked (TkMsEventEffectRead), 4 its end seen,
    /// 3 while a menu is up (8655e0), 6 after it (AtelRecoverFromMenuCallback); AtelCtrl refuses the pause at 1–3).
    pub hold: u32,
    pub request: u32,
    /// The running effect's driver and the engine's vector-unit random generator.
    pub effect: Option<Box<crate::ppp::driver::Effect>>,
    pub vu: crate::ppp::VuRand,
    /// The shape entries the effect's draws have made (kept until destroyed or the effect is freed).
    pub shape_entries: ShapeEntries,
    /// The map display a timeline effect keeps when it starts and puts back when it is freed: the fog block's
    /// colour, distances and background bytes, and the remaster's background colour.
    pub display_kept: Option<KeptDisplay>,
}

/// Which shape entry a draw updates: a program's (its object and reference index) or a driver's own sprite's
/// (its index in the pool and its shape); or which of an effect's copies of a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShapeKey {
    Program { object: u32, ref_index: u32 },
    Sprite { index: u32, shape: u32 },
    BodyCopy { body: usize, thing: u32 },
}

/// A model's render entry: the model and its packets' texture files as found when it was made.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelEntry {
    model: u32,
    files: Vec<Option<crate::ppp::vfx::PacketFile>>,
}

/// The remaster's render entries of the effects, made on a thing's first draw (with that draw's render state and
/// textures; not made, and the thing not drawn, while a texture is not loaded) and updated by every later one,
/// until destroyed: shapes, models and thread emitters (these two by object and reference).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShapeEntries {
    shapes: std::collections::BTreeMap<ShapeKey, crate::ppp::vfx::ShapeEntry>,
    models: std::collections::BTreeMap<(u32, u32), ModelEntry>,
    threads: std::collections::BTreeMap<(u32, u32), crate::ppp::vfx::ThreadsEntry>,
    /// The veils made (their objects).
    veils: std::collections::BTreeSet<u32>,
    /// The texture coordinates distortions keep.
    kept: crate::ppp::vfx::KeptCoordinates,
    /// The lives of the things drawn, numbered at their first draw.
    lives: std::collections::BTreeMap<ShapeKey, u64>,
}

/// The number of a new life: no other has it, of whatever effect.
fn new_life() -> u64 {
    static LIVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    LIVES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl ShapeEntries {
    /// The frame's draws of `calls`, in their order, into meshes for the renderer: models, and the shape, sprite
    /// and shape field entries (made on their first draw unless the draw makes none this frame, released when
    /// asked). `alpha_scale` is the engine's frame-wide alpha scale: each model update sets it and the shape
    /// fields after it read it.
    pub fn draws(
        &mut self,
        vfx: &mut Vec<crate::ppp::vfx::Mesh>,
        space: &crate::ppp::Space,
        calls: &[crate::ppp::RenderCall],
        scene: &crate::ppp::vfx::Scene,
        textures: &crate::ppp::textures::Lookup,
        alpha_scale: &mut f32,
    ) {
        use crate::ppp::RenderCall;
        let mut scene = *scene;
        for c in calls {
            let before = vfx.len();
            self.draw(vfx, space, c, &mut scene, textures, alpha_scale);
            let key = match c {
                RenderCall::Model(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::ShapeField(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::Distort(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::ShapeDistort(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::Threads(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::Trail(d) => ShapeKey::Program { object: d.object, ref_index: 0 },
                RenderCall::Specks(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::Veil(d) => ShapeKey::Program { object: d.object, ref_index: 0 },
                RenderCall::Sheen(d) => ShapeKey::Program { object: d.object, ref_index: 0 },
                RenderCall::Wave(d) => ShapeKey::Program { object: d.object, ref_index: 0x15 },
                RenderCall::Shape(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::Sprite(d) => ShapeKey::Sprite { index: d.index, shape: d.shape },
                RenderCall::Ripple(d) => ShapeKey::Program { object: d.object, ref_index: 0 },
                RenderCall::Strips(_) => ShapeKey::Program { object: 6, ref_index: 0 },
                RenderCall::Environment(d) => ShapeKey::Program { object: d.model, ref_index: 0 },
                RenderCall::ScrollModel(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::Rain(d) => ShapeKey::Program { object: d.object, ref_index: d.ref_index },
                RenderCall::BodyCopy(d) => ShapeKey::BodyCopy { body: d.body, thing: d.thing },
                RenderCall::Destroy { object, ref_index } => {
                    self.lives.remove(&ShapeKey::Program { object: *object, ref_index: *ref_index });
                    continue;
                }
                RenderCall::SpriteRelease { index, shape } => {
                    self.lives.remove(&ShapeKey::Sprite { index: *index, shape: *shape });
                    continue;
                }
                RenderCall::Restart { object } => {
                    self.lives
                        .retain(|k, _| !matches!(k, ShapeKey::Program { object: o, .. } if o == object));
                    continue;
                }
                RenderCall::Release { object } => {
                    self.lives.retain(|k, _| !matches!(k, ShapeKey::Sprite { index, .. } if index == object));
                    self.lives.remove(&ShapeKey::Program { object: *object, ref_index: 0 });
                    continue;
                }
                _ => continue,
            };
            if vfx.len() > before {
                let life = *self.lives.entry(key).or_insert_with(new_life);
                vfx[before..].iter_mut().for_each(|m| m.life = life);
            }
        }
    }

    /// One call's meshes.
    fn draw(
        &mut self,
        vfx: &mut Vec<crate::ppp::vfx::Mesh>,
        space: &crate::ppp::Space,
        c: &crate::ppp::RenderCall,
        scene: &mut crate::ppp::vfx::Scene,
        textures: &crate::ppp::textures::Lookup,
        alpha_scale: &mut f32,
    ) {
        use crate::ppp::RenderCall;
        use crate::ppp::vfx::{
            ShapeInput, model, model_alpha_scale, model_distortion, model_files, shape, shape_distortion,
            shape_entry, shape_field, shape_field_entry, threads, threads_entry,
        };
        use std::collections::btree_map::Entry;
        let (key, input) = match c {
            RenderCall::DepthClear(depth) => {
                vfx.push(crate::ppp::vfx::depth_clear(*depth));
                return;
            }
            RenderCall::Situation(n) => {
                vfx.push(crate::ppp::vfx::situation(*n));
                return;
            }
            RenderCall::Specular(d) => {
                // The texture 645450 asks the lookup for (isVFXTextureLoaded; none: the effect sets no slot);
                // the slot's event among the unsorted effects (6c56f0 → 656940).
                if let Some(file) = textures.file_of(d.texture, None) {
                    // (Modes 0 to 2: a body that has a slot already keeps it, mode and event, and only takes the
                    // parameters: 6c5e30, 6c7090.)
                    let own =
                        vfx.iter_mut().filter_map(|m| m.specular.as_deref_mut()).find(|s| s.body == d.body);
                    if let Some(slot) = own.filter(|_| d.mode < 3) {
                        slot.file = file;
                        let kept = slot.parameters.vector1;
                        slot.parameters = d.parameters;
                        slot.parameters.vector1 = d.parameters.vector1.or(kept);
                        return;
                    }
                    let slot = crate::ppp::vfx::Specular {
                        body: d.body,
                        mode: d.mode,
                        file,
                        parameters: d.parameters,
                    };
                    vfx.push(slot.mesh(d.last));
                }
                return;
            }
            RenderCall::Ps2Light(d) => {
                vfx.push(crate::ppp::vfx::ps2_light((**d).clone()));
                return;
            }
            RenderCall::Flash(flash) => {
                vfx.push(flash.mesh(false));
                return;
            }
            RenderCall::Sync => {
                vfx.push(crate::ppp::vfx::frame_event(crate::ppp::vfx::FrameEvent::Sync));
                return;
            }
            RenderCall::CopyFrame => {
                vfx.push(crate::ppp::vfx::frame_event(crate::ppp::vfx::FrameEvent::Copy));
                return;
            }
            RenderCall::KeepFrame => {
                vfx.push(crate::ppp::vfx::frame_event(crate::ppp::vfx::FrameEvent::Keep));
                return;
            }
            RenderCall::ShowKeptFrame => {
                vfx.push(crate::ppp::vfx::frame_event(crate::ppp::vfx::FrameEvent::ShowKept));
                return;
            }
            RenderCall::Ripple(d) => {
                vfx.push(crate::ppp::vfx::ripple(d));
                return;
            }
            RenderCall::Strips(d) => {
                vfx.push(crate::ppp::vfx::strips(d));
                return;
            }
            RenderCall::Environment(d) => {
                vfx.extend(crate::ppp::vfx::environment(space, d, scene, textures));
                return;
            }
            RenderCall::Rain(d) => {
                vfx.push(d.mesh());
                return;
            }
            RenderCall::ScrollModel(d) => {
                vfx.extend(crate::ppp::vfx::scroll_model(space, d, scene, textures));
                return;
            }
            RenderCall::BodyCopy(d) => {
                let copy = crate::ppp::vfx::BodyCopy {
                    body: d.body,
                    alpha: d.alpha,
                    depth_only: d.depth_only,
                    parts: d.parts,
                    cut: d.cut,
                };
                vfx.push(copy.mesh(d.thing, d.matrix));
                return;
            }
            RenderCall::MapEffect(i) => {
                scene.map_part = Some(*i);
                return;
            }
            RenderCall::Model(d) => {
                let key = (d.object, d.ref_index);
                if self.models.get(&key).is_none_or(|e| e.model != d.model) {
                    let Some(files) = model_files(space, d, scene, textures) else { return };
                    self.models.insert(key, ModelEntry { model: d.model, files });
                }
                *alpha_scale = model_alpha_scale(space, d, scene);
                let files = &self.models[&key].files;
                for mut mesh in model(space, d, scene) {
                    for (seg, file) in mesh.segments.iter_mut().zip(files) {
                        seg.file = file.as_ref().map(|f| f.file.clone());
                        seg.wraps |= file.as_ref().is_some_and(|f| f.given);
                    }
                    vfx.push(mesh);
                }
                return;
            }
            RenderCall::Texture { object, ref_index, name } => {
                // 645aa0: the textured segments' names in the entry made.
                if let Some(e) = self.models.get_mut(&(*object, *ref_index))
                    && let Some(file) = textures.map_file(name)
                {
                    e.files.iter_mut().flatten().for_each(|f| f.file = file.clone());
                }
                return;
            }
            RenderCall::ShapeField(d) => {
                let key = ShapeKey::Program { object: d.object, ref_index: d.ref_index };
                let entry = match self.shapes.entry(key) {
                    Entry::Occupied(e) => e.into_mut(),
                    Entry::Vacant(v) => {
                        let Some(e) = shape_field_entry(space, d.shape, d.create, scene, textures) else {
                            return;
                        };
                        v.insert(e)
                    }
                };
                vfx.extend(shape_field(space, d, entry, scene, *alpha_scale));
                return;
            }
            RenderCall::Distort(d) => {
                vfx.extend(model_distortion(space, d, scene, &mut self.kept));
                return;
            }
            RenderCall::ShapeDistort(d) => {
                vfx.push(shape_distortion(d, scene));
                return;
            }
            RenderCall::Trail(d) => {
                vfx.push(crate::et::trail::mesh(d));
                return;
            }
            RenderCall::Sheen(d) => {
                vfx.extend(crate::ppp::vfx::sheen(d, textures));
                return;
            }
            RenderCall::Specks(d) => {
                vfx.push(crate::ppp::vfx::specks(d, scene, textures));
                return;
            }
            RenderCall::Veil(d) => {
                // (Its first draw only makes its entry, once its texture is there.)
                let file = textures.file_of(crate::ppp::vfx::veil_texture(d), None);
                if let Some(file) = file
                    && !self.veils.insert(d.object)
                {
                    vfx.push(crate::ppp::vfx::veil(d, file, scene));
                }
                return;
            }
            RenderCall::Wave(d) => {
                *alpha_scale = 256.0;
                vfx.push(crate::et::wave::mesh(d, scene));
                return;
            }
            // An emitter's first draw only makes its entry.
            RenderCall::Pieces(d) => {
                vfx.push(crate::ppp::vfx::pieces(d));
                return;
            }
            RenderCall::Triangles(d) => {
                vfx.extend(crate::ppp::vfx::triangles(d, scene, textures));
                return;
            }
            RenderCall::Threads(d) => {
                if let Some(entry) = self.threads.get(&(d.object, d.ref_index)) {
                    vfx.extend(threads(d, entry, scene));
                } else {
                    self.threads.insert((d.object, d.ref_index), threads_entry(d));
                }
                return;
            }
            // Both shape programs' draws (pppDrawShape's own set-up included) end in the same entry
            // update.
            RenderCall::Shape(d) => {
                let key = ShapeKey::Program { object: d.object, ref_index: d.ref_index };
                let input = ShapeInput {
                    key: (d.object, d.ref_index),
                    shape: d.shape,
                    frame: d.frame,
                    flags: d.flags,
                    colour: d.colour,
                    matrix: d.matrix,
                    work_matrix: d.work_matrix,
                    create: d.create.unwrap_or(0),
                    age: d.age,
                };
                if d.create.is_none() && !self.shapes.contains_key(&key) {
                    return;
                }
                (key, input)
            }
            RenderCall::Sprite(d) => (
                ShapeKey::Sprite { index: d.index, shape: d.shape },
                ShapeInput {
                    key: (d.shape, d.index),
                    shape: d.shape,
                    frame: u32::from(d.frame),
                    flags: (d.param_flags >> 16) as u16,
                    colour: d.colour,
                    matrix: d.matrix,
                    work_matrix: d.work_matrix,
                    create: d.create,
                    age: 0,
                },
            ),
            RenderCall::Destroy { object, ref_index } => {
                self.shapes.remove(&ShapeKey::Program { object: *object, ref_index: *ref_index });
                self.models.remove(&(*object, *ref_index));
                self.threads.remove(&(*object, *ref_index));
                return;
            }
            RenderCall::SpriteRelease { index, shape } => {
                self.shapes.remove(&ShapeKey::Sprite { index: *index, shape: *shape });
                return;
            }
            RenderCall::Release { object } => {
                self.shapes.retain(|k, _| !matches!(k, ShapeKey::Sprite { index, .. } if index == object));
                self.shapes.remove(&ShapeKey::Program { object: *object, ref_index: 0 });
                self.models.remove(&(*object, 0));
                self.threads.remove(&(*object, 0));
                self.veils.remove(object);
                return;
            }
            _ => return,
        };
        let entry = match self.shapes.entry(key) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(v) => {
                let Some(e) = shape_entry(space, input.shape, input.create, scene, textures) else {
                    return;
                };
                v.insert(e)
            }
        };
        vfx.extend(shape(space, &input, entry, scene));
    }
}

/// The display state a timeline effect's set-up keeps and its free entry restores.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeptDisplay {
    pub fog_rgba: [u8; 4],
    pub fog_limit: f32,
    pub fog_near: f32,
    pub fog_far: f32,
    pub back: [u8; 4],
    pub background: Option<[f32; 3]>,
}

impl KeptDisplay {
    fn keep(g: &FieldState) -> KeptDisplay {
        let f = &g.ps_fog;
        KeptDisplay {
            fog_rgba: f.rgba,
            fog_limit: f.limit,
            fog_near: f.near,
            fog_far: f.far,
            back: f.back,
            background: g.background,
        }
    }

    /// The timeline driver's free entry: the kept fog and background back, the motion blur off.
    fn restore(&self, g: &mut FieldState) {
        let f = &mut g.ps_fog;
        f.rgba = self.fog_rgba;
        f.limit = self.fog_limit;
        f.near = self.fog_near;
        f.far = self.fog_far;
        f.back = self.back;
        g.background = self.background;
        g.globals.screen.blur(0);
    }
}

/// The effect `id` from the magic files, when its driver is ported.
fn load_effect(g: &FieldState, id: i32) -> Option<Box<crate::ppp::driver::Effect>> {
    let magic = u32::try_from(id).ok()?;
    crate::ppp::driver::driver(magic)?;
    let file = g.vfs.as_ref()?.read(&format!("FFX/magic_{magic:04}.dll")).ok()?;
    let dll = aerugo_formats::magic::DllData::read(&file)?;
    crate::ppp::driver::Effect::load(magic, &dll).map(Box::new)
}

/// Run `f` on the running effect's driver with the engine around it. The effect toolkit's, the Ego library's and
/// the ET overlays' files make their engine calls through the field's engine ([`super::field_engine`]).
fn with_driver<T>(
    g: &mut FieldState,
    f: impl FnOnce(&mut crate::ppp::driver::Effect, &mut crate::ppp::driver::Host) -> T,
) -> Option<T> {
    let mut e = g.effects.effect.take()?;
    let mut paused = g.particle_pause != 0;
    let mut vu = g.effects.vu;
    let mut crt = g.crt_rand;
    let mut et = crate::et::lend(&mut g.et);
    let (event_bits, view, screen, event, map_id) = (
        g.engine.event_bits,
        g.cam_view.unwrap_or(crate::chr::elements::IDENTITY),
        g.cam_screen.unwrap_or(crate::chr::elements::IDENTITY),
        u32::from(g.scene.unwrap_or(0)),
        g.map_id,
    );
    let out = if e.calls_engine() {
        let mut engine = super::field_engine::FieldEngine { st: g, rcef: Vec::new() };
        let mut h = crate::ppp::driver::Host {
            ticking: true,
            busy: false,
            event_bits,
            view,
            screen,
            paused: &mut paused,
            vu: &mut vu,
            crt: &mut crt,
            event,
            map_id,
            bodies: &crate::ppp::driver::NoBodies,
            api: Some(&mut engine),
            et: Some(&mut et),
            streams: None,
        };
        f(&mut e, &mut h)
    } else {
        let mut streams = g.rng_streams.clone();
        let out = {
            let field: &FieldState = g;
            let mut h = crate::ppp::driver::Host {
                ticking: true,
                busy: false,
                event_bits,
                view,
                screen,
                paused: &mut paused,
                vu: &mut vu,
                crt: &mut crt,
                event,
                map_id,
                bodies: field,
                api: None,
                et: Some(&mut et),
                streams: Some(&mut streams),
            };
            f(&mut e, &mut h)
        };
        g.rng_streams = streams;
        out
    };
    crate::et::give_back(&mut g.et, et, "field effect host");
    g.crt_rand = crt;
    if paused != (g.particle_pause != 0) {
        g.particle_pause = i32::from(paused);
    }
    g.effects.vu = vu;
    g.effects.effect = Some(e);
    Some(out)
}

/// The characters' bodies as the effect drivers see them: the worker playing an actor (the first whose +0x40
/// is it) when it is bound to a body, and its bodies' element matrices.
impl crate::ppp::driver::Bodies for FieldState {
    fn actor_body(&self, actor: i32) -> Option<usize> {
        let w = self.workers.list.iter().position(|wk| wk.i32(0x40) == actor)?;
        has_body(self, w).then_some(w)
    }

    fn body_element_matrix(&self, worker: usize, element: i32) -> Option<crate::chr::elements::Mat> {
        FieldState::body_element_matrix(self, worker, element)
    }

    fn body_position(&self, worker: usize) -> Option<[f32; 3]> {
        self.chrs.get(worker)?.as_ref().map(crate::chr::Chr::pos)
    }

    fn body_root_matrix(&self, worker: usize) -> Option<crate::chr::elements::Mat> {
        if !self.actors.get(worker).is_some_and(|a| a.model.is_some()) {
            return None;
        }
        self.chr_frames.get(worker)?.as_ref().map(|f| f.world)
    }

    fn body_option_point(&self, worker: usize, key: usize) -> Option<[f32; 4]> {
        has_body(self, worker).then(|| super::blitz_shot::option_point(self, worker, key))
    }
}

/// Whether the calling worker is bound to a body (+0xaa 1, +0x9c set).
fn has_body(g: &FieldState, w: usize) -> bool {
    g.actors.get(w).is_some_and(|a| a.bind_kind == 1) && g.chrs.get(w).is_some_and(Option::is_some)
}

fn place_flags(g: &mut FieldState, w: usize, set: u16, clear: u16) -> u16 {
    let Some(wk) = g.workers.list.get_mut(w) else { return 0 };
    let v = wk.u16(crate::workers::PLACE) & !clear | set;
    wk.set_u16(crate::workers::PLACE, v);
    v
}

/// A part effect of the body on (0 → 0x20, 1 → 0x40, 2 → 0x80 in +0x38).
fn part_on(g: &mut FieldState, w: usize, k: usize) {
    if has_body(g, w) {
        place_flags(g, w, 0x20 << k, 0);
    }
}

/// A part effect off (with none of the three left, the body's effects come off the effect table).
fn part_off(g: &mut FieldState, w: usize, k: usize) {
    if has_body(g, w) {
        place_flags(g, w, 0, 0x20 << k);
    }
}

fn part(g: &mut FieldState, w: usize, k: usize, on: bool) -> Value {
    if on {
        part_on(g, w, k)
    } else {
        part_off(g, w, k)
    }
    Value::Int(1)
}

/// Before the scripts: the loader's tick (an effect loading becomes loaded the frame after).
pub fn frame_start(g: &mut FieldState) {
    if g.effects.state == 1 {
        g.effects.state = 3;
    }
}

/// After the scripts: the running effect's run (its ready signal: state 4 → 5; without a driver, on the first
/// run), then the loader's process (a freed effect goes).
/// op_init_ffx's files (once the game's files are mounted): instance 0 of the ET machine made over et_ffx.bin.
pub fn et_boot(g: &mut FieldState) {
    if g.et.eternal.is_some() {
        return;
    }
    let Some(vfs) = g.vfs.as_ref() else { return };
    let ffx = vfs.read("ffx_ps2/ffx/yonishi_data/dat_et/et_ffx.bin");
    let tex = vfs.read("ffx_ps2/ffx/yonishi_data/dat_et/bat_eff/et_tex.bin");
    match (ffx, tex) {
        (Ok(ffx), Ok(tex)) => g.et.eternal_boot(&ffx, &tex),
        _ => {
            log::error!("ET: et_ffx.bin / et_tex.bin are not in the game's files (op_init_ffx)");
            return;
        }
    }
    let battle = crate::field::FieldState::file_table(vfs)
        .and_then(|t| t.path(0xd, 7))
        .and_then(|p| vfs.read(&p).ok());
    match battle {
        Some(data) => g.et.eternal_battle_file(&data),
        None => log::error!(
            "ET: the battle's ET file (CD set 0xd, file 7) is not in the game's files (MsEtEffectRead)"
        ),
    }
}

/// op_effect_run_after's first step (the ET base table's run 800610 / draw 800670): instance 0's frame.
pub fn et_frame(
    g: &mut FieldState,
    draw: bool,
    view: crate::chr::elements::Mat,
    screen: crate::chr::elements::Mat,
) {
    let mut et = crate::et::lend(&mut g.et);
    et.battle_ready = false;
    let mut paused = g.particle_pause != 0;
    let mut vu = g.effects.vu;
    let mut crt = g.crt_rand;
    {
        let mut host = crate::et::eternal::EternalHost {
            paused: &mut paused,
            vu: &mut vu,
            crt: &mut crt,
            view,
            screen,
            map_id: g.map_id,
            event: u32::from(g.scene.unwrap_or(0)),
        };
        let mut engine = super::field_engine::FieldEngine { st: g, rcef: Vec::new() };
        et.eternal_frame(draw, &mut host, Some(&mut engine));
    }
    g.effects.vu = vu;
    g.crt_rand = crt;
    if paused {
        g.particle_pause = 1;
    }
    crate::et::give_back(&mut g.et, et, "field ET frame");
}

/// What instance 0 drew this frame, and the screen effects it asked for.
pub fn et_draw(g: &mut FieldState) {
    let flashes = std::mem::take(&mut g.et.flashes);
    if !flashes.is_empty() {
        let vfx = std::sync::Arc::make_mut(&mut g.vfx);
        vfx.extend(flashes.iter().map(|&(f, finals)| f.mesh(finals)));
    }
    if let Some(v) = g.et.motion_blur.take() {
        g.globals.screen.blur(v);
    }
    g.et.radial_lines.step();
    if g.et.broken_screen.active {
        g.et.broken_screen.light_corners();
    }
    let Some(mut e) = g.et.eternal.take() else { return };
    let calls = std::mem::take(&mut e.render);
    let finals = std::mem::take(&mut e.render_finals);
    if !calls.is_empty() || !finals.is_empty() {
        let scene = vfx_scene(g, u32::MAX, None);
        let mut textures = texture_lookup(g, None, false);
        textures.bodies = body_textures(g);
        let mut alpha_scale = g.vfx_alpha_scale;
        let vfx = std::sync::Arc::make_mut(&mut g.vfx);
        e.shape_entries.draws(vfx, &e.space, &calls, &scene, &textures, &mut alpha_scale);
        let first = vfx.len();
        e.shape_entries.draws(vfx, &e.space, &finals, &scene, &textures, &mut alpha_scale);
        vfx[first..].iter_mut().for_each(|m| m.finals = true);
        g.vfx_alpha_scale = alpha_scale;
        ask_point_lights(&mut g.point_lights, &calls);
    }
    g.et.eternal = Some(e);
}

pub fn frame_after_scripts(g: &mut FieldState) {
    et_boot(g);
    let (view, screen) = (
        g.cam_view.unwrap_or(crate::chr::elements::IDENTITY),
        g.cam_screen.unwrap_or(crate::chr::elements::IDENTITY),
    );
    et_bodies(g);
    et_frame(g, false, view, screen);
    if matches!(g.effects.state, 4 | 5) {
        let result = with_driver(g, |e, h| e.run(h));
        apply_field_asks(g);
        let (ready, done) = match result {
            Some(s) => (s.ready, s.done),
            None => (true, false),
        };
        if let Some(shake) = g.effects.effect.as_ref().and_then(|e| e.screen_shake) {
            g.cam.set_screen_shake(shake);
        }
        if ready && g.effects.state == 4 {
            g.effects.state = 5;
        }
        if done {
            g.effects.state = 6;
        }
    }
    if g.effects.state == 6 {
        event_effect_over(g);
    }
}

/// MsEventEffectProcess (788c00) at state 6: the overlay's second entry, then the free.
fn event_effect_over(g: &mut FieldState) {
    with_driver(g, |e, h| e.stop(h));
    camera_end(g);
    if g.effects.effect.is_some() {
        effect_free(g);
    }
    if let Some(kept) = g.effects.display_kept.take() {
        kept.restore(g);
    }
    g.effects.shape_entries = ShapeEntries::default();
    g.effects.state = 0;
    g.effects.effect = None;
}

/// MsEventEffectFree (788b90) at a battle's start: an event effect loaded or running is let go.
pub(super) fn freed_for_battle(g: &mut FieldState) {
    if g.effects.state != 0 {
        g.effects.state = 6;
        event_effect_over(g);
    }
}

/// The field's bodies in the ET machine: Ch_Allocate puts every body into the status table and starts its model's own
/// ET data (op_et_monster_init 7fc780), Ch_Dispose takes it out with its effects (7fc450). Bodies made or let go since
/// the last frame, in their workers' order. (A battle's bodies have the table while it runs: `et_bodies_out`.)
fn et_bodies(g: &mut FieldState) {
    let bound: Vec<(u32, u32)> = (0..g.actors.len())
        .filter(|&w| g.battle_state.is_none() && g.chrs.get(w).is_some_and(Option::is_some))
        .filter_map(|w| Some((w as u32 + 1, u32::from(g.actors[w].model?))))
        .collect();
    if bound == g.effects.et_bodies {
        return;
    }
    let old = std::mem::take(&mut g.effects.et_bodies);
    // (The first ones after a battle: whatever it left of its own is gone with it.)
    let gone: Vec<u32> = match old.is_empty() {
        true => g.et.status_bodies(),
        false => old.iter().filter(|b| !bound.contains(b)).map(|b| b.0).collect(),
    };
    et_dispose(g, &gone);
    for &(chr, model) in bound.iter().filter(|b| !old.contains(b)) {
        let data = g.model_effects.get(&(model as u16)).cloned().flatten();
        let file = data.map_or(0, |d| g.et.chr_file(model as u16, &d));
        if g.et.monster_init(chr, model, file)
            && let Some(ch) = g.chrs[chr as usize - 1].as_mut()
        {
            ch.set_u32(0x408, 1);
        }
    }
    g.effects.et_bodies = bound;
}

/// The event's bodies let go for a battle (AtelEventRemoveForBattle): those it keeps are made again as its own.
pub(super) fn et_bodies_out(g: &mut FieldState) {
    let gone: Vec<u32> = std::mem::take(&mut g.effects.et_bodies).iter().map(|b| b.0).collect();
    et_dispose(g, &gone);
}

fn et_dispose(g: &mut FieldState, bodies: &[u32]) {
    use crate::ppp::sdk::EffectApi;
    for &chr in bodies {
        if let Some(mask) = g.et.body_dispose(chr) {
            super::field_engine::FieldEngine { st: g, rcef: Vec::new() }.sounds_free(mask);
        }
    }
}

/// MsEffectCameraEnd (787760) with no battle: the effect cameras freed.
pub(super) fn camera_end(g: &mut FieldState) {
    let camera = std::mem::take(&mut g.effects.camera);
    if camera != 0 {
        g.cam.free_handle(camera);
    }
}

/// The effect system's reset when an event effect is freed, as far as the field keeps its state: the scene's
/// colour transform goes off (display flags bit 2) with its multipliers back at 1. (The effect-script and
/// sound state it also clears is not kept here.)
fn effect_free(g: &mut FieldState) {
    g.map_display &= !4;
    g.globals.colour_mul = [1.0; 4];
}

/// The engine calls the running effect made on the field's state (point lights, bodies' flags, the colour
/// filter), as the original's calls do them (Sg_PLight*, Ch_PLightSetEnable, Ch_SetCalcNorm, Sg_FilterAdd).
fn apply_field_asks(g: &mut FieldState) {
    use crate::ppp::driver::FieldAsk;
    let Some(asks) = g.effects.effect.as_mut().map(|e| std::mem::take(&mut e.field_asks)) else { return };
    for a in asks {
        match a {
            FieldAsk::LightAllocate(n) => {
                let mut rec = [0u8; 0x2c];
                rec[0xc..0x10].copy_from_slice(&1.0f32.to_le_bytes());
                rec[0x1c..0x20].copy_from_slice(&1.0f32.to_le_bytes());
                g.chr_lights = vec![rec; usize::try_from(n).unwrap_or(0)];
            }
            FieldAsk::LightDefine { index, place, radius, rgb, light } => {
                if index <= g.chr_lights.len() as i32
                    && let Some(rec) = usize::try_from(index).ok().and_then(|i| g.chr_lights.get_mut(i))
                {
                    let put = |rec: &mut [u8; 0x2c], at: usize, v: f32| {
                        rec[at..at + 4].copy_from_slice(&v.to_le_bytes())
                    };
                    for (k, v) in place.into_iter().enumerate() {
                        put(rec, k * 4, v);
                    }
                    for (k, c) in rgb.into_iter().enumerate() {
                        put(rec, 0x10 + k * 4, (f64::from(c as f32) / 255.0) as f32);
                    }
                    put(rec, 0x20, radius);
                    rec[0x29] = light;
                    put(rec, 0x24, 2.0);
                    rec[0x28] = 1;
                }
            }
            FieldAsk::LightDispose => g.chr_lights.clear(),
            FieldAsk::BodyLights { worker, slots } => {
                if let Some(ch) = g.chrs.get_mut(worker).and_then(Option::as_mut) {
                    ch.set_u8(0x188, slots);
                }
            }
            FieldAsk::CalcNorm { worker, on } => {
                if let Some(ch) = g.chrs.get_mut(worker).and_then(Option::as_mut) {
                    let f = ch.u32(crate::chr::FLAGS);
                    ch.set_u32(crate::chr::FLAGS, f & !1 | u32::from(on));
                }
            }
            FieldAsk::Transparency { worker, to, frames } => {
                if let Some(ch) = g.chrs.get_mut(worker).and_then(Option::as_mut) {
                    crate::battle::bodies::move_value(ch, crate::chr::TRANSPARENCY, to, frames);
                }
            }
            FieldAsk::DisplayFlags { on: true, flags } => g.map_display |= flags,
            FieldAsk::DisplayFlags { on: false, flags } => g.map_display &= !flags,
            FieldAsk::Flash { rgb, frames } => g.globals.screen.colour_fade(frames, rgb),
            FieldAsk::DrawSituation { worker, situation } => {
                if let Some(ch) = g.chrs.get_mut(worker).and_then(Option::as_mut) {
                    ch.set_u8(0x187, situation);
                }
            }
            FieldAsk::DrawnByEffects { worker } => {
                if let Some(ch) = g.chrs.get_mut(worker).and_then(Option::as_mut)
                    && ch.u8(0x180) == 1
                {
                    ch.set_u8(0x180, 0);
                }
                if let Some(a) = g.actors.get_mut(worker) {
                    a.drawn_by_effects = true;
                }
            }
            FieldAsk::FilterAdd { rgb, value } => g.globals.screen.filter(rgb, value, 7),
        }
    }
}

/// The draw phase: the running effect's draw (its frame callback runs the particles; the end it reports frees
/// the effect: state 6).
pub fn frame_draw(g: &mut FieldState) {
    g.actors.iter_mut().for_each(|a| a.drawn_by_effects = false);
    let (view, screen) = (
        g.cam_view.unwrap_or(crate::chr::elements::IDENTITY),
        g.cam_screen.unwrap_or(crate::chr::elements::IDENTITY),
    );
    et_frame(g, true, view, screen);
    let running = matches!(g.effects.state, 4 | 5);
    if running {
        // A timeline effect sends its ready call from its draw entry.
        let signals = with_driver(g, |e, h| e.draw(h));
        apply_field_asks(g);
        if signals.is_some_and(|s| s.ready) && g.effects.state == 4 {
            g.effects.state = 5;
        }
        if signals.is_some_and(|s| s.done) {
            g.effects.state = 6;
        }
    }
    // 7ec470 after op_effect_run_after(1): the ET's frame finals.
    for call in g.et.take_finals() {
        match call {
            Final::Instance(0) => {
                log::trace!("ET: instance 0's frame final in the field runs with no battle");
                let mut et = crate::et::lend(&mut g.et);
                let mut paused = g.particle_pause != 0;
                let mut vu = g.effects.vu;
                let mut crt = g.crt_rand;
                {
                    let mut host = crate::et::eternal::EternalHost {
                        paused: &mut paused,
                        vu: &mut vu,
                        crt: &mut crt,
                        view,
                        screen,
                        map_id: g.map_id,
                        event: u32::from(g.scene.unwrap_or(0)),
                    };
                    et.eternal_final(&mut host, None);
                }
                g.effects.vu = vu;
                g.crt_rand = crt;
                crate::et::give_back(&mut g.et, et, "field ET final");
            }
            Final::Instance(_) => {
                with_driver(g, |e, h| e.et_final(h));
            }
            Final::BrokenScreen { work, pc, face } => g.et.eternal_broken_screen(work, pc, face),
            Final::Wave { work } => g.et.eternal_wave(work),
            Final::Flash { eternal: true, obj, pc } => g.et.eternal_flash(obj, pc),
            Final::Flash { eternal: false, obj, pc } => {
                if let Some(e) = &g.effects.effect {
                    let flash = crate::et::ops::final_flash(&e.space, obj, pc, Some(e.magic));
                    g.et.flashes.push((flash, true));
                }
            }
        }
    }
    et_draw(g);
    if !running {
        return;
    }
    let magic = g.effects.effect.as_ref().map(|e| e.magic);
    let textures = texture_lookup(g, magic, true);
    if let Some(e) = &g.effects.effect {
        let scene = vfx_scene(g, e.magic, None);
        let mut alpha_scale = g.vfx_alpha_scale;
        let vfx = std::sync::Arc::make_mut(&mut g.vfx);
        let first = vfx.len();
        let (entry, finals) =
            e.render.split_at(e.finals_from().unwrap_or(e.render.len()).min(e.render.len()));
        g.effects.shape_entries.draws(vfx, &e.space, entry, &scene, &textures, &mut alpha_scale);
        if !finals.is_empty() {
            let first = vfx.len();
            g.effects.shape_entries.draws(vfx, &e.space, finals, &scene, &textures, &mut alpha_scale);
            vfx[first..].iter_mut().for_each(|m| m.finals = true);
        }
        if e.draws_in_finals() {
            vfx[first..].iter_mut().for_each(|m| m.finals = true);
        }
        g.vfx_alpha_scale = alpha_scale;
        ask_point_lights(&mut g.point_lights, &e.render);
    }
}

/// The point lights of a frame's requests.
pub(crate) fn ask_point_lights(
    lights: &mut super::point_lights::PointLights,
    calls: &[crate::ppp::RenderCall],
) {
    for c in calls {
        if let crate::ppp::RenderCall::PointLight(r) = c {
            lights.ask(r);
        }
    }
}

/// What the effects' texture lookup reads for the draws of `magic` (its own, or the map effects').
pub fn texture_lookup(g: &mut FieldState, magic: Option<u32>, own: bool) -> crate::ppp::textures::Lookup {
    use crate::ppp::textures as tex;
    let vfs = g.vfs.clone();
    let lists = &mut g.texture_lists;
    let [a, b] = tex::boot_folders().map(|f| lists.get(vfs.as_ref(), &f));
    let model = g.battle_map.as_ref().map(|(m, _)| m.as_str()).or(g.map_model.as_deref());
    let map = model.and_then(tex::map_folder).map(|f| lists.get(vfs.as_ref(), &f));
    let language = g.language_type;
    let magic_list = magic.map(|m| lists.get(vfs.as_ref(), &tex::magic_folder(m, language)));
    tex::Lookup {
        boot: a.iter().chain(b.iter()).cloned().collect(),
        map: map.unwrap_or_default(),
        magic_list: magic_list.unwrap_or_default(),
        map_id: g.map_id,
        magic,
        own,
        variant: g.et.texture_variant,
        boot_hidden: !g.et.shadow_switch,
        japanese: g.language_region == 0,
        bodies: Vec::new(),
        grid: false,
        world: None,
    }
}

/// The textures of the bodies' own ET data.
fn body_textures(g: &mut FieldState) -> Vec<(std::ops::Range<u32>, crate::ppp::textures::Pages)> {
    let Some(vfs) = g.vfs.clone() else { return Vec::new() };
    let files = g.et.chr_files.clone();
    files
        .into_iter()
        .map(|(model, at)| {
            let pages = g.body_textures.entry(model).or_insert_with(|| {
                super::model_path(aerugo_formats::Game::Ffx, model)
                    .map(|p| crate::ppp::textures::body_textures(&vfs, &p).into())
                    .unwrap_or_default()
            });
            (at..at + 0x10_0000, pages.clone())
        })
        .collect()
}

/// The scene the effect geometry is built in (the camera's screen matrix and inverse view, the ids).
pub fn vfx_scene(g: &FieldState, magic: u32, map_part: Option<u32>) -> crate::ppp::vfx::Scene {
    let view = g.cam_view.unwrap_or(crate::chr::elements::IDENTITY);
    crate::ppp::vfx::Scene {
        screen: g.cam_screen.unwrap_or(crate::chr::elements::IDENTITY),
        view,
        inverse_view: crate::ppp::driver::rigid_inverse(&view),
        magic,
        map_id: g.map_id,
        event: u32::from(g.scene.unwrap_or(0)),
        map_part,
        texture_variant: g.et.texture_variant,
        shake: g.cam.screen_shake_offset(),
        screen_offset: g.cam.screen_offset(),
    }
}

/// 788c60: the event effect `id` asked for (the loader's request 1); a load starts when none is (state 0 → 1).
///
/// MagicFile_Load fails for a file that is not there and the state stays 0: 00db then waits for ever (swin0200's
/// worker 23 entry 87, a test nothing requests, loads effect 0, of which the game has no file).
pub(super) fn load(g: &mut FieldState, id: i32) {
    g.effects.request = 1;
    if g.effects.state == 0 {
        if g.effects.id == id && g.effects.no_file {
            return;
        }
        g.effects.id = id;
        g.effects.no_file =
            g.vfs.as_ref().is_some_and(|v| !v.exists(&format!("FFX/magic_{:04}.dll", id as u32)));
        if g.effects.no_file {
            log::error!("event effect {id}: the game has no magic file for it: the load fails");
            return;
        }
        g.effects.state = 1;
    }
}

impl FieldState {
    /// Whether a message window's place is not held between the screen's sides (8af850): in events 0x5e and 0x12e
    /// while magic 0x281 is loaded.
    pub fn windows_past_sides(&self) -> bool {
        matches!(self.scene, Some(0x5e | 0x12e)) && self.effects.state != 0 && self.effects.id == 0x281
    }
}

/// 8633e0 (00dc's wait): a loaded effect started (state 3 → 4; 0); once it signals (state 5) the event's hold
/// let go and 5; else 0.
pub(super) fn start_wait(g: &mut FieldState, worker: u8) -> u32 {
    match g.effects.state {
        3 => {
            g.effects.effect = load_effect(g, g.effects.id);
            // AtelCheckEventEffectStart (788d60): the overlay's first entry with MsSetWeaponEffectAttribute(count,
            // 0x80, worker), the count up.
            let id = (u32::from(g.effects.starts) << 16 | 0x8000 | u32::from(worker)) & 0x0fff_ffff;
            g.effects.starts = g.effects.starts.wrapping_add(1);
            let timeline = g.effects.effect.as_ref().is_some_and(|e| e.timeline.is_some());
            g.effects.display_kept = timeline.then(|| KeptDisplay::keep(g));
            if g.effects.effect.is_none() {
                log::error!(
                    "GAP: event effect {} has no ported driver (or no file): it signals at once and never ends",
                    g.effects.id
                );
            }
            g.effects.state = 4;
            with_driver(g, |e, h| e.start(h, id));
            0
        }
        5 => {
            g.effects.hold = 0;
            5
        }
        _ => 0,
    }
}

/// 863350 (00de's wait): 5 once the effect is gone (state 0 or 6; the loader's request 4), else 0.
pub(super) fn gone_wait(g: &mut FieldState) -> u32 {
    match g.effects.state {
        0 | 6 => {
            g.effects.request = 4;
            5
        }
        _ => 0,
    }
}

pub fn register(n: &mut Natives<FieldState>) {
    // 00db(id): load event effect `id`; the wait is done once it is loaded (state 3; 1 on scene 0x10e).
    n.register(
        0x00DB,
        Native {
            init: Some(|g, c| {
                c.scratch[0] = c.stack.pop_int();
                // AtelAllClearEffectFlag 860fd0: every event bit ([1326b70]) cleared; AtelSetEffectStartWait(1).
                g.engine.event_bits = 0;
                g.effects.hold = 1;
            }),
            wait: Some(|g, c| {
                load(g, c.scratch[0]);
                match g.effects.state {
                    1 if g.scene == Some(0x10e) => 5,
                    3 => 5,
                    _ => 0,
                }
            }),
            result: None,
        },
    );
    // 00dc: start the loaded effect (state 3 → 4) and wait until it signals (state 5).
    n.register(
        0x00DC,
        Native {
            init: None,
            wait: Some(|g, c| {
                let worker = g.workers.list.get(c.worker).map_or(0, |w| w.u16(crate::workers::ID) as u8);
                start_wait(g, worker)
            }),
            result: None,
        },
    );
    // 00de: wait until the effect is gone (state 0 or 6).
    n.register(0x00DE, Native { init: None, wait: Some(|g, _| gone_wait(g)), result: None });
    // 01ce / 01cf: the body's effects shown (+0x38 |= 0x10) / hidden (&= ~0x10); return 1. 0205 / 0207 /
    // 0209 and 0206 / 020a: part effects on / off.
    n.register(
        0x01CE,
        Native::result(|g, c| {
            let w = c.worker;
            if has_body(g, w) {
                place_flags(g, w, 0x10, 0);
            }
            Value::Int(1)
        }),
    );
    n.register(
        0x01CF,
        Native::result(|g, c| {
            let w = c.worker;
            if has_body(g, w) {
                place_flags(g, w, 0, 0x10);
            }
            Value::Int(1)
        }),
    );
    n.register(0x0205, Native::result(|g, c| part(g, c.worker, 0, true)));
    n.register(0x0207, Native::result(|g, c| part(g, c.worker, 1, true)));
    n.register(0x0209, Native::result(|g, c| part(g, c.worker, 2, true)));
    n.register(0x0206, Native::result(|g, c| part(g, c.worker, 0, false)));
    n.register(0x020A, Native::result(|g, c| part(g, c.worker, 2, false)));
    // 0244 (8574b0 → 7fb690): the ET machine's overlay flag 0x800 (DAT 11a0080) off and every status entry's body's
    // field mode (Ch_GetFieldMode: the body's +0x185) into the entry (+0x16); 0245 (7fb680): the flag on again.
    // Both return 1.
    n.register(
        0x0244,
        Native::result(|g, _| {
            let chrs = &g.chrs;
            g.et.status_field_modes(|h| {
                (h as usize)
                    .checked_sub(1)
                    .and_then(|w| chrs.get(w))
                    .and_then(Option::as_ref)
                    .map_or(0, |c| c.u8(0x185))
            });
            Value::Int(1)
        }),
    );
    n.register(
        0x0245,
        Native::result(|g, _| {
            g.et.overlay_mode |= 0x800;
            Value::Int(1)
        }),
    );
    // 8067(shooter, target, kind, _): the stadium's special shot starts (919a80); 8068: it is marked ended
    // (919ab0). Both return 1.
    n.register(
        0x8067,
        Native::result(|g, c| {
            let _ = c.stack.pop_int();
            let kind = c.stack.pop_int();
            let target = c.stack.pop_int();
            let shooter = c.stack.pop_int();
            super::blitz_shot::start(g, &c.memory.global[0], shooter, target, kind);
            Value::Int(1)
        }),
    );
    n.register(
        0x8068,
        Native::result(|g, c| {
            super::blitz_shot::end(g, &c.memory.global[0]);
            Value::Int(1)
        }),
    );
}
