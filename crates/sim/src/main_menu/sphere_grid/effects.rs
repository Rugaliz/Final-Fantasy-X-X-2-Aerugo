//! The grid's particle effects: menu's dna.pdt (eiichi_abmap_data/par), bound to the grid's own program table
//! (c86080, `GRID_PROGRAMS`) when the grid's items are set up (RefreshAbmapItem a54760), one part at a time at
//! [1a86060] with the environment at [1a86034].
//!
//! - The start (a5bad0, kind = the part's index in the group's +0x10 list): pppInitEnv over the work buffer
//!   (016c1870, 0x7d000; whatever ran there is gone), pppStartPart, running (+0x1e = 1), the place: the node
//!   (x, y, 0, 1), no turn (+0x50 three 0s, +0x5c the integer 1), the scale 0.5 on three rows (+0x60, w 1).
//! - The step (pppPartLoop a45930, from the overlays a51700 / a4c430 in the draw): the engine's screen is the
//!   grid's (+0x113a0) moved 29184 deeper (+0x38), its world the grid's (+0x11420); pppSetMatrix (717410) the
//!   place's frame; the camera the world times the frame, the view the camera; the part stepped (0x30), and a
//!   finished part freed (711f20) and stopped.
//!
//! What its programs ask of the renderer goes through the remaster's effect entries as the field's do
//! ([`crate::field::effects::ShapeEntries`]), its textures through the remaster's lookup with the grid up. The
//! remaster draws them into the grid's picture through its scene's main camera (PhyreScene's view projection,
//! UpdatePhyreViewProjectionMatrix over the engine's own view): the field's camera, which the grid leaves as it
//! was (the grid's camera is its manager's own, 66ca60). Capture fx1's effect draws agree: one view projection,
//! a field camera's, under all of them.

use crate::chr::elements::{IDENTITY, Mat, apply4, mul};
use crate::field::effects::ShapeEntries;
use crate::ppp::vfx::Mesh;
use crate::ppp::{Env, Part, Program, Region, RenderCall, Run, SCRATCH_VECTOR, Scene, Space, VuRand, relocate};

/// Where dna.pdt lies in the effect's space (Aerugo's place for the grid's file buffer).
const DNA: u32 = 0x6400_0000;
/// The grid's program table (c86080: 32 entries of 0x28 bytes) as the bound references name it.
const TABLE: u32 = 0x00c8_6080;
/// The work buffer pppInitEnv takes (016c1870, 0x7d000).
const WORK: u32 = 0x016c_1870;
const WORK_SIZE: u32 = 0x7_d000;
/// What pppPartLoop adds to the screen matrix's +0x38 (its third row's z).
const SCREEN_DEEPER: f32 = 29184.0;

/// The engine's state the grid's effects share with the rest of the game (the field lends it to the menu for a
/// step and takes it back).
#[derive(Debug, Clone, PartialEq)]
pub struct Engine {
    pub vu: VuRand,
    pub crt: crate::field::face::CrtRand,
    /// The engine's pause switch (the particles' own).
    pub paused: bool,
    /// The field's effect scene (its camera; the screen the grid's step sets is put in).
    pub scene: crate::ppp::vfx::Scene,
    /// The remaster's effect textures as the field left them loaded (the grid's own lines on).
    pub textures: crate::ppp::textures::Lookup,
    /// The engine's alpha scale the model draws set (shared by every effect).
    pub alpha_scale: f32,
}

/// The grid's effect slot and the bound dna.pdt.
#[derive(Debug, Clone)]
pub struct GridEffects {
    space: Space,
    env: Env,
    table: Vec<Program>,
    part: Part,
    /// [1a8607e]: a part runs.
    pub running: bool,
    entries: ShapeEntries,
    /// This frame's effect meshes (in the grid's picture, after its 3D objects).
    pub meshes: Vec<Mesh>,
    /// The engine's screen matrix of this frame's step, and how the renderer orders the meshes (the magic
    /// running: none; the map).
    pub screen: Mat,
    pub sort: crate::ppp::vfx::SortMode,
}

impl PartialEq for GridEffects {
    fn eq(&self, o: &GridEffects) -> bool {
        self.space == o.space
            && self.env == o.env
            && self.part == o.part
            && self.running == o.running
            && self.entries == o.entries
            && self.meshes == o.meshes
    }
}

impl GridEffects {
    /// dna.pdt bound to the grid's table (none without the file).
    pub fn new(dna: &[u8]) -> Option<GridEffects> {
        if dna.len() < 0x20 {
            return None;
        }
        let mut space = Space::default();
        space.regions.push(Region { base: DNA, bytes: dna.to_vec() });
        space.regions.push(Region { base: SCRATCH_VECTOR, bytes: vec![0; 16] });
        space.regions.push(Region { base: WORK, bytes: vec![0; WORK_SIZE as usize] });
        relocate::bind(&mut space, DNA, TABLE);
        let mut missing = Vec::new();
        let table = crate::traced_tables::GRID_PROGRAMS
            .iter()
            .map(|&n| {
                crate::ppp::programs::by_name(n).unwrap_or_else(|| {
                    missing.push(n);
                    Program { name: n, ..Program::default() }
                })
            })
            .collect();
        if !missing.is_empty() {
            log::error!("GAP: the sphere grid's particle programs not ported: {missing:?}");
        }
        Some(GridEffects {
            space,
            env: Env::default(),
            table,
            part: Part::default(),
            running: false,
            entries: ShapeEntries::default(),
            meshes: Vec::new(),
            screen: IDENTITY,
            sort: Default::default(),
        })
    }

    /// a5bad0: part `kind` started at grid point (x, y).
    pub fn start(&mut self, kind: u8, x: f32, y: f32) {
        // pppInitEnv: the pool over the work buffer again, the group's lists.
        let lists = [self.space.u32(DNA + 0x14), self.space.u32(DNA + 0x18), self.space.u32(DNA + 0x1c)];
        self.env = Env::new(&mut self.space, DNA, lists, WORK, WORK_SIZE);
        let record = self.space.u32(self.space.u32(DNA + 0x10).wrapping_add(u32::from(kind) * 4));
        let mut vu = VuRand::default();
        let mut crt = crate::field::face::CrtRand::default();
        let mut part = Part::default();
        // (The part start draws no random numbers and reads no matrix.)
        self.with_run(&mut vu, &mut crt, false, 0, (IDENTITY, IDENTITY, IDENTITY, IDENTITY), |r| {
            part = Part::start(r, 0x1000, record);
        });
        part.place = [
            x,
            y,
            0.0,
            1.0,
            0.0,
            0.0,
            0.0,
            f32::from_bits(1),
            0.5,
            0.5,
            0.5,
            1.0,
        ];
        self.part = part;
        self.running = true;
    }

    /// pppPartLoop: one step of the running part with the grid's matrices (`world` +0x11420, `screen` +0x113a0),
    /// its render requests made into meshes.
    pub fn step(&mut self, world: &Mat, screen: &Mat, e: &mut Engine) {
        self.meshes.clear();
        if !self.running {
            return;
        }
        let mut screen = *screen;
        screen[14] += SCREEN_DEEPER;
        self.screen = screen;
        // pppSetMatrix (717410): the turn (order XYZ), its rows scaled, at the place.
        let p = self.part.place;
        let mut frame = crate::ppp::programs::set_matrix(0, [p[4].to_bits(), p[5].to_bits(), p[6].to_bits()]);
        for row in 0..3 {
            for c in 0..3 {
                frame[row * 4 + c] *= p[8 + row];
            }
        }
        frame[12] = p[0];
        frame[13] = p[1];
        frame[14] = p[2];
        let camera = mul(world, &frame);
        let mut part = self.part;
        let mats = (camera, frame, *world, screen);
        let render = self.with_run(&mut e.vu, &mut e.crt, e.paused, e.scene.map_id, mats, |r| {
            let done = part.update(r, 0x30);
            if done {
                part.free(r);
            }
            done
        });
        self.part = part;
        if render.0 {
            self.running = false;
        }
        let scene = crate::ppp::vfx::Scene { screen, magic: u32::MAX, map_part: None, ..e.scene };
        self.sort = crate::ppp::vfx::sort_mode(None, e.scene.map_id);
        let mut meshes = Vec::new();
        self.entries.draws(&mut meshes, &self.space, &render.1, &scene, &e.textures, &mut e.alpha_scale);
        self.meshes = meshes;
    }

    /// Run `f` with the engine around the slot: the view and camera (both the camera here), the frame, the
    /// world, the screen; what it asked of the renderer with its result.
    fn with_run<T>(
        &mut self,
        vu: &mut VuRand,
        crt: &mut crate::field::face::CrtRand,
        paused: bool,
        map_id: u32,
        (camera, frame, world, screen): (Mat, Mat, Mat, Mat),
        f: impl FnOnce(&mut Run) -> T,
    ) -> (T, Vec<RenderCall>) {
        let mut r = Run {
            m: &mut self.space,
            env: &mut self.env,
            table_va: TABLE,
            table: &self.table,
            paused,
            vu,
            crt,
            objects: 0,
            slots: 0,
            part_scale: [1.0; 4],
            part_colour: [0x1000; 4],
            part_word: 0,
            view: camera,
            camera,
            frame,
            world,
            screen,
            camera_pos: [0.0; 4],
            ref_index: 0,
            part_draining: false,
            map_id,
            vertex_ap_slow: false,
            vertex_lc_extend: false,
            magic: u32::MAX,
            scene: Scene::default(),
            render: Vec::new(),
        };
        let out = f(&mut r);
        let render = std::mem::take(&mut r.render);
        (out, render)
    }
}

/// The grid's world matrix (+0x11420, eiAbmCalc's end): the turn about x (pppGetRotMatrixXYZ of (turn, 0, 0)),
/// its rows scaled by the zoom, at the camera's place through it, negated, z from 512.
pub fn world_matrix(turn: i32, zoom: f32, camera: [f32; 4]) -> Mat {
    let mut m = crate::ppp::programs::set_matrix(0, [turn as u32, 0, 0]);
    for row in 0..3 {
        for c in 0..3 {
            m[row * 4 + c] *= zoom;
        }
    }
    let t = apply4(&m, [camera[0], camera[1], camera[2], 1.0]);
    m[12] = -t[0];
    m[13] = -t[1];
    m[14] = 512.0 - t[2];
    m[15] = t[3];
    m
}

/// The grid's screen matrix (+0x113a0, set up at the grid's start: 93d960 with distance 512, scale 1 × 1.0833334,
/// middle 2048, the depth range 1 – 16777215 over 1 – 65536).
pub fn screen_matrix() -> Mat {
    crate::event_camera::view::projection(
        512.0,
        [1.0, f32::from_bits(0x3f8a_aaab)],
        [2048.0, 2048.0],
        [1.0, 16_777_215.0],
        [1.0, 65_536.0],
    )
}
