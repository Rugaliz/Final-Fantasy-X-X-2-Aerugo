//! The remaster's effect geometry: what its renderer builds from a model draw request. Each packet of the PS2
//! effect model becomes a segment of vertex streams (positions, normals, colours as four floats, texture
//! coordinates as two floats, 16-bit indices) with its texture (the PS2 texture page, format and size, by which
//! the remaster names its HD texture), and the entry takes the shader properties (blend, texture, depth
//! write, z matrix) the remaster picks its VFX effect by. The world matrix is the inverse view times the
//! object's draw matrix.
//!
//! Packet kinds (header 0x10 bytes: +1 kind, i16 +2 count, +8 the texture word): 0–3 triangles of 0x14,
//! 0x1c, 0x20, 0x28 bytes; 4–7 quads of 0x18, 0x20, 0x28, 0x30 bytes. Textured: 2, 3, 6, 7; lit (normal
//! indices): 1, 3, 5, 7, whose normals are (0, 0, 1) unless the draw is lit (flag 0x40: its normals and lighting
//! come with the draw request, not ported yet).

use super::{
    DistortDraw, ModelDraw, ShapeDistortDraw, ShapeFieldDraw, Space, ThreadList, ThreadPoint, ThreadsDraw,
};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, vu0_inverse};

/// A PS2 texture as the remaster names its HD replacement: `<page>_<format>_0_0_<width>_<height>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Texture {
    pub page: u32,
    pub format: u32,
    pub width: u32,
    pub height: u32,
}

impl Texture {
    /// The texture of a packet's texture words (`lo`, `hi`).
    pub fn from_words(lo: u32, hi: u32) -> Texture {
        let b = (lo >> 24) as u8;
        Texture {
            page: lo & 0x3fff,
            format: lo >> 20 & 0x3f,
            width: 1 << (b >> 2 & 0xf),
            height: 1 << ((b >> 6 | (hi << 2) as u8) & 0xf),
        }
    }

    /// The texture a shape's entry asks the remaster's lookup for (createVFXRenderDataBufferShp,
    /// updateVFXRenderDataShapeField): the word pair taken as the high word · 2³² plus the low word
    /// sign-extended, so a low word with its top bit set takes one from the high word before the height is read
    /// (a texture 64 tall asks as 4, one 128 tall as 8). The remaster's table has lines for those heights.
    pub fn shape_query(lo: u32, hi: u32) -> Texture {
        let mut t = Texture::from_words(lo, hi);
        let v = (u64::from(hi) << 32).wrapping_add(i64::from(lo as i32) as u64);
        t.height = 1 << ((v >> 30) & 0xf);
        t
    }

    /// Pages that name the frame buffer, not a texture.
    pub fn is_frame_buffer(&self) -> bool {
        self.page == 0x1a00 || self.page == 0xd00
    }
}

/// One packet's geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Segment {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colours: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u16>,
    pub texture: Option<Texture>,
    /// The remaster's file for it, as found when the entry was made.
    pub file: Option<std::sync::Arc<str>>,
    /// Its texture repeats past its edges (else it is held at them).
    pub wraps: bool,
    /// Two corners a line, not three a triangle.
    pub lines: bool,
    /// A corner a point.
    pub points: bool,
    /// Quads whose depth the renderer corrects (shape pieces drawn with a work matrix).
    pub z_quads: Vec<ZQuad>,
}

/// A quad that takes the remaster's depth correction (VertexGroupApplyZMatZClip): its four corners through
/// the draw matrix and through the work matrix (one corner a column each), and where its vertices start in the
/// segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZQuad {
    pub first: u16,
    pub drawn: Mat,
    pub work: Mat,
    /// With the depth fade (draw flag 0x400), the fade the original takes from the corrected first corner,
    /// which the renderer applies once it has corrected the quad.
    pub fade: Option<CorrectedFade>,
}

/// A depth fade taken after the depth correction (JobSchedule_pppPart_fillBuffer_drawShp, 727110: the fade
/// reads the first corner VertexGroupApplyZMatZClip wrote): the fade matrix (the screen matrix times the draw
/// matrix), the piece's colour bytes / 256 and the draw colour / 128; each vertex colour is the draw colour
/// times the piece colour times the fade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CorrectedFade {
    pub matrix: Mat,
    pub piece: [f32; 4],
    pub draw: [f32; 4],
}

impl CorrectedFade {
    /// The vertex colour of a quad whose corrected first corner is `corner`.
    pub fn colour(&self, corner: [f32; 3]) -> [f32; 4] {
        let fade = depth_fade(&self.matrix, corner[0], corner[1]);
        std::array::from_fn(|i| self.draw[i] * (self.piece[i] * fade))
    }
}

/// What the renderer needs to correct a mesh's quads: the engine's view space as the remaster's
/// projection takes it (the camera's view inverted with x and y negated), and whether a corrected depth is
/// held at w (not on maps 0x21e8 and 0x4a6, nor for magic 0x2b9).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZCorrection {
    pub view_space: Mat,
    pub hold_at_w: bool,
}

/// A part of a mesh that one matrix placed: where its vertices are, and through what they were (the engine's
/// camera space; the work matrix too, for the depth correction).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Which of the mesh's things it is, and how old (a younger one took its place).
    pub slot: u32,
    pub age: u32,
    pub first: u32,
    pub count: u32,
    pub drawn: Mat,
    pub work: Option<Mat>,
}

/// What moves a mesh from one step to the next (so that it can be drawn between two).
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Motion {
    /// Its world matrix.
    World,
    /// The matrices its parts' vertices (of its first segment) went through.
    Parts(Vec<Placed>),
    /// Its vertices.
    #[default]
    Vertices,
}

/// A body's model drawn once more among the unsorted effects, where the effect asked for it (0xe8c = 644ca0:
/// graphicVFXAddScreenFadeEvent 656940 kind 5; PhyreScene::processVFXDrawEvent_DrawChr 6673b0 with its flag 0),
/// with the world matrix and the material colour the instance's draw callback gives it for this draw. The body is
/// shown for it, as the scene was last handed it, when it is hidden (63c390 on and off again).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyCopy {
    /// The body's key among the frame's bodies.
    pub body: usize,
    /// The alpha of its MaterialColour (1, 1, 1, alpha: 63b810).
    pub alpha: f32,
    /// Only its depth (0xea8 = 644cf0: kind 6, its meshes in pass ZPrePass).
    pub depth_only: bool,
    /// See [`super::BodyCopyDraw`].
    pub parts: bool,
    pub cut: Option<[f32; 4]>,
}

impl BodyCopy {
    /// Its place among the frame's effects; `world` in the engine's space (66d810 negates its x and y).
    pub fn mesh(self, thing: u32, world: Mat) -> Mesh {
        Mesh {
            ref_index: thing,
            flash: None,
            body_copy: Some(self),
            situation: None,
            frame_event: None,
            world,
            motion: Motion::World,
            ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false)
        }
    }
}

/// A screen flash: its colour and its blend (the shader properties' blend bits).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flash {
    pub rgba: [f32; 4],
    pub blend: u32,
}

impl Flash {
    /// op_flash_path3's flash: `mode` names the blend; with its bit 5 the alpha is `arg`. Magic 0x182 scales the
    /// colour by the alpha.
    pub fn new(mut rgba: [u8; 4], mode: u8, arg: u8, magic: Option<u32>) -> Flash {
        if mode & 0x20 != 0 {
            rgba[3] = arg;
        }
        if magic == Some(0x182) {
            let k = f32::from(rgba[3]) * 0.007_812_5;
            for c in &mut rgba[..3] {
                *c = (k * f32::from(*c)).round_ties_even() as i32 as u8;
            }
        }
        Flash {
            rgba: rgba.map(|c| f32::from(c) * 0.007_812_5),
            blend: crate::ppp::programs::blend_state(mode & !0x20),
        }
    }

    /// Its place among the frame's effects: with the unsorted ones.
    pub fn mesh(self, finals: bool) -> Mesh {
        Mesh {
            ref_index: 0,
            object: 0,
            properties: 0,
            world: crate::chr::elements::IDENTITY,
            z_matrix: None,
            depth: Depth::Unsorted,
            finals,
            flash: Some(self),
            specular: None,
            body_copy: None,
            lights: None,
            ps2_light: None,
            situation: None,
            frame_event: None,
            segments: Vec::new(),
            dim: false,
            z_correction: None,
            camera_fadeout: None,
            distortion: None,
            life: 0,
            motion: Motion::Vertices,
        }
    }
}

/// A specular slot of the remaster's SpecularMapParamsManager (DAT cdec1c; one of four, set by an effect each
/// frame and freed at the frame's end, 6c5850): the body whose render instance it names, drawn in the slot's pass
/// with its texture and parameters by VFX draw event 4 (6c56f0 → processVFXDrawEvent 666e40 →
/// renderCorrespondSpecular 6c59c0) among the unsorted effects, where the effect set it.
#[derive(Debug, Clone, PartialEq)]
pub struct Specular {
    /// The body's key among the frame's bodies.
    pub body: usize,
    /// The slot's mode (+0x5a0): 0 SpecularPass_nolight, 1 SpecularPass, 2 SpecularPass_nolight_kohno1,
    /// 3 SpecularPass_nolight_akaza2, 4 SpecularPass_nolight_akaza1, 5 SpecularPass_akaza.
    pub mode: u8,
    /// The slot's texture as the effects' lookup found it (graphicVFXIsTextureWithBpLoaded).
    pub file: std::sync::Arc<str>,
    pub parameters: crate::ppp::SpecularParameters,
}

impl Specular {
    /// The pass a slot's mode picks (6c59c0's switch).
    pub fn pass(&self) -> &'static str {
        match self.mode {
            0 => "SpecularPass_nolight",
            1 => "SpecularPass",
            2 => "SpecularPass_nolight_kohno1",
            3 => "SpecularPass_nolight_akaza2",
            4 => "SpecularPass_nolight_akaza1",
            _ => "SpecularPass_akaza",
        }
    }

    /// Its place among the frame's effects: with the unsorted ones (graphicVFXAddScreenFadeEvent 656940 at the
    /// unsorted count).
    pub fn mesh(self, finals: bool) -> Mesh {
        Mesh {
            flash: None,
            specular: Some(Box::new(self)),
            ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(finals)
        }
    }
}

/// A body's PS2Lighting slot at this place among the frame's unsorted effects (6e5c90 → 656940 kind 3).
pub fn ps2_light(d: crate::ppp::Ps2LightDraw) -> Mesh {
    Mesh { ps2_light: Some(Box::new(d)), flash: None, ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false) }
}

/// What an effect has done to the frame at a place among the effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameEvent {
    /// Everything drawn so far, sorted or not, comes before everything after (graphicVFXSyncPath 654cc0).
    Sync,
    /// The frame as it stands is copied: the frame the effects' textures show from here on (VFX draw event 1, 6568a0).
    Copy,
    /// The frame as it stands is kept aside (its buffer 2); what is kept becomes the frame the textures show.
    Keep,
    ShowKept,
}

/// A frame event at this place among the frame's unsorted effects.
pub fn frame_event(event: FrameEvent) -> Mesh {
    Mesh { frame_event: Some(event), flash: None, ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false) }
}

/// The bodies of draw situation `n` at this place among the frame's unsorted effects (6564a0).
pub fn situation(n: u8) -> Mesh {
    Mesh { situation: Some(n), flash: None, ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false) }
}

/// The file the lookup names for the texture the map is drawn into.
pub const WORLD_TEXTURE: &str = "RWTT";

/// The map's world asked to be drawn into a texture from above (0xd68 = 642fe0 → graphicSetEnableRenderWorldToTexture
/// 66d000; PhyreScene::renderWorldToTexture 66b560 draws it once): the texture's page, the matrix the camera is made
/// from and the corners it sees between (each a tenth of the game's units), and which
/// of the battle's asks it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldToTexture {
    pub page: u32,
    pub matrix: Mat,
    pub from: [f32; 4],
    pub to: [f32; 4],
    pub asked: u32,
}

/// op_zbuf_clear's render data as updateVFXZBufClearRenderData (71e330) fills it: the screen's four corners at
/// the depth, two triangles, drawn by the shader of property Z_BUF_CLEAR (VfxZClearShader: depth always
/// written, no colour) among the unsorted effects (645600).
pub fn depth_clear(depth: f32) -> Mesh {
    let segment = Segment {
        positions: vec![[-1.0, -1.0, depth], [1.0, -1.0, depth], [-1.0, 1.0, depth], [1.0, 1.0, depth]],
        colours: vec![[0.0; 4]; 4],
        indices: vec![0, 1, 2, 1, 3, 2],
        ..Segment::default()
    };
    Mesh {
        ref_index: 0,
        object: 0,
        properties: aerugo_formats::vfx_shader::Z_BUF_CLEAR,
        world: crate::chr::elements::IDENTITY,
        z_matrix: None,
        depth: Depth::Unsorted,
        finals: false,
        flash: None,
        specular: None,
        body_copy: None,
        lights: None,
        ps2_light: None,
        situation: None,
        frame_event: None,
        segments: vec![segment],
        dim: false,
        z_correction: None,
        camera_fadeout: None,
        distortion: None,
        life: 0,
        motion: Motion::Vertices,
    }
}

/// One render entry's geometry for this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    /// The entry's key (the program reference index and the object).
    pub ref_index: u32,
    pub object: u32,
    /// The shader properties the effect is chosen by (`aerugo_formats::vfx_shader` bits).
    pub properties: u32,
    pub world: Mat,
    pub z_matrix: Option<Mat>,
    /// Where it comes among the frame's effects.
    pub depth: Depth,
    /// Drawn by a callback of the frame's end: after everything drawn before those.
    pub finals: bool,
    pub segments: Vec<Segment>,
    /// Every colour component at most 0.5 (with corrected fades, also of the colours the renderer works out:
    /// see [`correct_segment`]).
    pub dim: bool,
    /// Present when segments have quads to correct.
    pub z_correction: Option<ZCorrection>,
    /// The distance from the camera within which the mesh fades out.
    pub camera_fadeout: Option<f32>,
    /// Present when its texture is a copy of the frame.
    pub distortion: Option<Distortion>,
    /// Not a mesh: the whole frame as it stands here takes a colour.
    pub flash: Option<Flash>,
    /// Not a mesh: a body's specular slot drawn here (VFX draw event 4).
    pub specular: Option<Box<Specular>>,
    /// Not a mesh: a body's model drawn here at the mesh's world (VFX draw event 5).
    pub body_copy: Option<BodyCopy>,
    /// The lights its shader lights it by.
    pub lights: Option<Box<ShaderLights>>,
    /// Not a mesh: a body drawn here in the PS2Lighting pass (VFX draw event 3).
    pub ps2_light: Option<Box<crate::ppp::Ps2LightDraw>>,
    /// Not a mesh: the bodies of this draw situation drawn here (VFX draw event 0).
    pub situation: Option<u8>,
    /// Not a mesh: something done to the frame here.
    pub frame_event: Option<FrameEvent>,
    /// The life of the thing drawn (no two lives share a number; 0: not numbered yet).
    pub life: u64,
    pub motion: Motion,
}

/// What graphicVFXSetPointLightParameters (6a2fd0) hands a lit mesh's shader: the lights' places in the model's space
/// (w their strength), their colours, how much of them it takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShaderLights {
    pub places: [[f32; 4]; 4],
    pub colours: [[f32; 4]; 4],
    pub taken: f32,
}

/// Where a mesh comes among the effects of its part of the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Depth {
    /// In the order drawn, before every sorted one.
    Unsorted,
    /// Sorted by this depth (the engine's screen depth of a point of it: the nearer the greater).
    At(f32),
    /// Sorted by the mean depth of a quad's corners as the depth correction leaves them.
    OfQuad { quad: ZQuad, screen: Mat },
}

/// How the sorted effects of a frame are ordered (by the magic running and the map).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortMode {
    #[default]
    AsDrawn,
    /// By 4096 steps of depth, each in the order drawn.
    Steps,
    /// By the depth itself.
    Exact,
}

/// The magics whose effects are always sorted in steps.
const SORTED_IN_STEPS: [u32; 22] = [
    0x119, 0x133, 0x6a, 0x1ae, 0x25d, 0x46, 0x23a, 0x263, 0x1e7, 0x2a1, 0xbc, 0x150, 0x15f, 0x182, 0x233,
    0x264, 0x20a, 0x29c, 0x1bd, 0xe, 0x49, 0x9d,
];

/// The magics whose screen fades go into the scene itself, before the screen effects and the brightness (65f1f0).
#[must_use]
pub fn fades_in_scene(magic: Option<u32>) -> bool {
    matches!(magic, Some(0x6a | 0x10e | 0x119 | 0x1bd | 0x203 | 0x20a | 0x241 | 0x29b))
}

pub fn sort_mode(magic: Option<u32>, map_id: u32) -> SortMode {
    match magic {
        Some(m) if SORTED_IN_STEPS.contains(&m) => SortMode::Steps,
        Some(0x203 | 0x29b) => SortMode::Exact,
        _ if matches!(map_id, 0x1eb6 | 0x482 | 0x1165 | 0x1e48 | 0x20a6) => SortMode::AsDrawn,
        _ => SortMode::Steps,
    }
}

/// The part of the frame each effect belongs to: those of the frame's end after the others, both split where an effect
/// asked for it ([`FrameEvent::Sync`]).
pub fn frame_parts(meshes: &[Mesh]) -> Vec<FramePart> {
    let mut syncs = [0; 2];
    let part = |m: &Mesh| {
        let n = &mut syncs[usize::from(m.finals)];
        *n += u32::from(m.frame_event == Some(FrameEvent::Sync));
        (m.finals, *n)
    };
    meshes.iter().map(part).collect()
}

/// A part of the frame's effects, in the order they are drawn: whether by the frame's end callbacks, which of those.
pub type FramePart = (bool, u32);

/// The order a frame's effects are drawn in: each is (its part, its depth when sorted).
/// Every part of the frame shows its unsorted effects first, as drawn, then the sorted ones.
pub fn draw_order(effects: &[(FramePart, Option<f32>)], mode: SortMode) -> Vec<usize> {
    let mut order = Vec::with_capacity(effects.len());
    let parts: std::collections::BTreeSet<FramePart> = effects.iter().map(|e| e.0).collect();
    for this in parts {
        let part = || (0..effects.len()).filter(|&i| effects[i].0 == this);
        order.extend(part().filter(|&i| effects[i].1.is_none()));
        let mut sorted: Vec<usize> = part().filter(|&i| effects[i].1.is_some()).collect();
        let depth = |i: usize| effects[i].1.unwrap_or(-1.0);
        match mode {
            SortMode::AsDrawn => {}
            SortMode::Steps => {
                sorted.sort_by_key(|&i| {
                    let step = f64::from(depth(i)) * 0.001_302_083_372_138_440_6;
                    if step.is_nan() { 0 } else { (step as i64 as i32).clamp(0, 0xfff) }
                });
            }
            SortMode::Exact => c_qsort(&mut sorted, |&a, &b| if depth(a) < depth(b) { -1 } else { 1 }),
        }
        order.extend(sorted);
    }
    order
}

/// The C runtime's quicksort (the exact order counts: the effects' comparison never finds two equal).
fn c_qsort<T>(v: &mut [T], compare: impl Fn(&T, &T) -> i32) {
    if v.len() < 2 {
        return;
    }
    let mut stack = Vec::new();
    let (mut lo, mut hi) = (0, v.len() - 1);
    loop {
        let size = hi - lo + 1;
        if size <= 8 {
            let mut end = hi;
            while end > lo {
                let mut max = lo;
                for p in lo + 1..=end {
                    if compare(&v[p], &v[max]) > 0 {
                        max = p;
                    }
                }
                v.swap(max, end);
                end -= 1;
            }
        } else {
            let mut mid = lo + size / 2;
            for (a, b) in [(lo, mid), (lo, hi), (mid, hi)] {
                if compare(&v[a], &v[b]) > 0 {
                    v.swap(a, b);
                }
            }
            let (mut low, mut high) = (lo, hi);
            loop {
                if mid > low {
                    loop {
                        low += 1;
                        if low >= mid || compare(&v[low], &v[mid]) > 0 {
                            break;
                        }
                    }
                }
                if mid <= low {
                    loop {
                        low += 1;
                        if low > hi || compare(&v[low], &v[mid]) > 0 {
                            break;
                        }
                    }
                }
                loop {
                    high -= 1;
                    if high <= mid || compare(&v[high], &v[mid]) <= 0 {
                        break;
                    }
                }
                if high < low {
                    break;
                }
                v.swap(low, high);
                if mid == high {
                    mid = low;
                }
            }
            high += 1;
            if mid < high {
                loop {
                    high -= 1;
                    if high <= mid || compare(&v[high], &v[mid]) != 0 {
                        break;
                    }
                }
            }
            if mid >= high {
                loop {
                    high -= 1;
                    if high <= lo || compare(&v[high], &v[mid]) != 0 {
                        break;
                    }
                }
            }
            let (left, right) = ((lo, high), (low, hi));
            let (first, later) = if high as isize - lo as isize >= hi as isize - low as isize {
                (right, left)
            } else {
                (left, right)
            };
            if later.0 < later.1 {
                stack.push(later);
            }
            if first.0 < first.1 {
                (lo, hi) = first;
                continue;
            }
        }
        match stack.pop() {
            Some(range) => (lo, hi) = range,
            None => return,
        }
    }
}

/// The depth of a point already through the screen matrix (no depth when it has no w).
fn screen_depth(p: [f32; 4]) -> f32 {
    if f64::from(p[3].abs()) <= 1e-5 { -1.0 } else { (f64::from(p[2]) / f64::from(p[3])) as f32 }
}

/// The mean depth of a quad's corners (one a column).
pub fn quad_depth(screen: &Mat, quad: &Mat) -> f32 {
    let placed = mul(screen, quad);
    let z: [f32; 4] = std::array::from_fn(|c| {
        let (z, w) = (placed[c * 4 + 2], placed[c * 4 + 3]);
        if w == 0.0 { 0.0 } else { (f64::from(z) / f64::from(w)) as f32 }
    });
    ((f64::from(z[1]) + f64::from(z[0]) + f64::from(z[2]) + f64::from(z[3])) * 0.25) as f32
}

/// A draw whose last piece (a field's first) the depth correction drops. The original's filler
/// (JobSchedule_pppPart_fillBuffer_drawShp 727110) writes its sort point ([ebp−0x34..−0x28]) only from the last
/// piece kept, so it sorts by a stack vector it never wrote: what the job before it in the same worker's run left
/// there (the job lists 728660 are balanced by vertex count over six bins and run on the thread pool, 71ee36,
/// unless there are under 50 jobs and 500 vertices, 71ee67), through this draw's screen matrix; −1 when that w
/// is within 1e−5 of 0. Not reproducible: sorted as the farthest.
fn unknown_depth() -> f32 {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        log::error!(
            "GAP: a shape whose sorting piece is dropped: the original sorts it by a stack vector its filler never \
             wrote (left by the job before it on that thread); sorted as the farthest"
        );
    }
    -1.0
}

/// A distortion's place in the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Distortion {
    /// Which frame the copy is of, for this and every draw until another sets it: 0 this frame as it stands
    /// before the distortions, 1 the last one when it was done, 2 to 4 the one before the first distortion of a
    /// run of them, past 4 whatever the copy holds (none: as set
    /// before).
    pub mode: Option<u8>,
    /// Drawn with the frame's distortions, after every other effect (else among the others).
    pub last: bool,
}

/// What the builder reads from the engine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scene {
    /// The PS2 screen matrix, the camera's view and its inverse.
    pub screen: Mat,
    pub view: Mat,
    pub inverse_view: Mat,
    pub magic: u32,
    pub map_id: u32,
    pub event: u32,
    /// The map effect part being run (none for the others).
    pub map_part: Option<u32>,
    /// The texture variant the magic's script has reached ([ccb9d4]).
    pub texture_variant: u32,
    /// The screen's shake on the engine's screen, and the frame's shift by it on the remaster's.
    pub shake: [f32; 2],
    pub screen_offset: [f32; 2],
}

/// The shader properties of a textured piece by its blend (modulate, additive, the three subtracts, none).
pub fn blend_properties(blend: u8) -> u32 {
    8 | match blend {
        0x41 => 0x100,
        0x42 => 0x10,
        0x46 => 0x20,
        0x48 => 2,
        0x88 => 0x200,
        _ => 0,
    }
}

/// The packet record sizes by kind, and whether the kind is textured.
fn record(kind: u8) -> Option<(u32, bool)> {
    Some(match kind {
        0 => (0x14, false),
        1 => (0x1c, false),
        2 => (0x20, true),
        3 => (0x28, true),
        4 => (0x18, false),
        5 => (0x20, false),
        6 => (0x28, true),
        7 => (0x30, true),
        _ => return None,
    })
}

/// The scroll offset in texture units (the draw's 16.16 offset modulo the size, in sixteenths, over the size).
fn scroll(offset: u32, size: u32) -> f32 {
    (((offset % (size << 16)) >> 4) / size) as f32
}

/// The entry's shader properties from the draw's state, the packets' textures and the scene (as the
/// remaster's buffer creation adjusts them).
fn properties(d: &ModelDraw, textured: bool, extended: bool, first_page: u32, s: &Scene) -> u32 {
    let mut p = d.create;
    if extended {
        p |= 0x400;
    }
    if textured {
        p |= 8;
    }
    if s.map_part.is_some() && s.event == 0x188 {
        p |= 0x8_0000;
    } else if s.event == 0x46 && (first_page == 0x3800 || first_page == 0) {
        p &= !1;
    }
    if p & 0x1000_0000 != 0 {
        p = 0x1000_0000;
    }
    if (p as i32) < 0 {
        p = 0x8000_0000;
    }
    if d.flags & 0x40 != 0 && s.magic == LIT_BY_SHADER && p & 0x9000_0000 == 0 {
        p |= aerugo_formats::vfx_shader::POINTLIGHT;
    }
    if (s.magic == 0xbc || s.magic == 0x15f) && first_page.wrapping_sub(0x3ac0) < 0x81 {
        p |= 0x40;
    }
    p
}

/// The one magic whose lit models a shader lights (71e6f0); the others' vertices take their light as they are filled.
const LIT_BY_SHADER: u32 = 0x207;

/// 71e820: a lit draw's vertex colours by its lights: each light's strength · (its place − the vertex's) / the distance
/// squared, along the normal (turned by the object's rows made unit), none below 0, times its colour.
fn light_vertices(seg: &mut Segment, l: &super::ModelLights) {
    let rows: [[f32; 3]; 3] = std::array::from_fn(|r| {
        let row = [l.matrix[4 * r], l.matrix[4 * r + 1], l.matrix[4 * r + 2]];
        let k = 1.0 / (row[0] * row[0] + row[1] * row[1] + row[2] * row[2]).sqrt();
        row.map(|v| v * k)
    });
    let taken = f32::from(l.taken) * 0.007_812_5;
    for ((p, n), c) in seg.positions.iter().zip(&seg.normals).zip(&mut seg.colours) {
        let at = apply4(&l.matrix, [p[0], p[1], p[2], 1.0]);
        let normal: [f32; 3] = std::array::from_fn(|c| (0..3).map(|r| rows[r][c] * n[r]).sum());
        let mut lit = [0.0f32; 3];
        for (place, colour) in l.places.iter().zip(&l.colours) {
            let d: [f32; 3] = std::array::from_fn(|c| place[c] - at[c]);
            let far = d[2] * d[2] + d[1] * d[1] + d[0] * d[0];
            let along = (0..3).map(|c| place[3] * d[c] / far * normal[c]).sum::<f32>().max(0.0);
            for (sum, v) in lit.iter_mut().zip(colour) {
                *sum += v * along;
            }
        }
        for (v, light) in c.iter_mut().zip(lit) {
            *v *= light.max(0.0) * taken;
        }
    }
}

/// The alpha scale a model's update sets (updateVFXRenderData 718610; the engine keeps it for the frame's later shape
/// fields): 512 for magic 0x66 / 0x67 on page 0x3400, and for magic 0x203 / 0x29b's blend 0x48 on page 0 of
/// reference 0xb once its script has reached the fifth texture variant ([ccb9d4] = 0x1f); else 256.
pub fn model_alpha_scale(m: &Space, d: &ModelDraw, s: &Scene) -> f32 {
    let first = d.model.wrapping_add(m.u32(d.model + 4));
    let first_page = m.u32(first + 8) & 0x3fff;
    let doubled = match s.magic {
        0x66 | 0x67 => first_page == 0x3400,
        0x203 | 0x29b => {
            first_page == 0 && d.blend == 0x48 && d.ref_index == 0xb && s.texture_variant == 0x1f
        }
        _ => false,
    };
    if doubled { 512.0 } else { 256.0 }
}

/// The magics whose own sorted models are drawn in four bands of depth.
fn drawn_in_bands(magic: u32) -> bool {
    matches!(magic, 0x133 | 0x25d | 0x6a | 0x119 | 0x233 | 0x264 | 0x20a | 0x1bd | 0xa2 | 0x24a | 0xe)
}

/// The magics whose additive models are drawn as the farthest.
fn additive_farthest(magic: u32, blend: u8) -> bool {
    matches!(magic, 0x133 | 0x25d | 0x233 | 0x264) && blend == 0x44
}

/// The depth a model's entry is sorted by: its middle's, with the remaster's exceptions (`page` is its last
/// packet's texture page).
fn model_depth(d: &ModelDraw, projection: &Mat, page: u32, s: &Scene) -> f32 {
    let middle = [0.0, 0.0, projection[14], projection[15]];
    let mut depth = screen_depth(middle);
    if additive_farthest(s.magic, d.blend) {
        depth = -1.0;
    }
    if matches!(s.magic, 0xbc | 0x15f) && page == 0x3740 {
        depth = (f64::from(middle[2]) / f64::from(middle[3]) + 1000.0) as f32;
    }
    if s.map_id == 0x1f7 && (!(0x3581..=0x39ff).contains(&page) || matches!(page, 0x3780 | 0x3940 | 0x3980)) {
        depth = -1.0;
    }
    depth
}

/// Four equal bands between the nearest and the farthest depth.
fn depth_bands(near: f32, far: f32) -> [[f32; 2]; 4] {
    let step = ((f64::from(far) - f64::from(near)) * 0.25) as f32;
    let edge = |k: f64| (f64::from(step) * k + f64::from(near)) as f32;
    std::array::from_fn(|k| [edge(k as f64), edge(k as f64 + 1.0)])
}

fn band_of(bands: &[[f32; 2]; 4], z: f32) -> usize {
    bands.iter().position(|b| b[0] <= z && z <= b[1]).unwrap_or(0)
}

/// A segment's primitives whose band (one a primitive) is `band`.
fn band_segment(seg: &Segment, bands: &[usize], band: usize) -> Segment {
    let mut out =
        Segment { texture: seg.texture, file: seg.file.clone(), wraps: seg.wraps, ..Segment::default() };
    if bands.is_empty() {
        return out;
    }
    let (corners, indices) = (seg.positions.len() / bands.len(), seg.indices.len() / bands.len());
    for (i, _) in bands.iter().enumerate().filter(|(_, b)| **b == band) {
        let (first, base) = (i * corners, out.positions.len());
        let range = first..first + corners;
        out.positions.extend_from_slice(&seg.positions[range.clone()]);
        out.normals.extend_from_slice(&seg.normals[range.clone()]);
        out.colours.extend_from_slice(&seg.colours[range.clone()]);
        out.uvs.extend_from_slice(&seg.uvs[range]);
        let own = &seg.indices[i * indices..(i + 1) * indices];
        let culled = own.iter().all(|&x| x == 0);
        out.indices
            .extend(own.iter().map(|&x| if culled { 0 } else { (usize::from(x) - first + base) as u16 }));
    }
    out
}

/// A packet's texture file, and whether it was given to a packet without a texture (it repeats then).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PacketFile {
    pub file: std::sync::Arc<str>,
    pub given: bool,
}

/// The textures of a model's packets as its entry is made (createVFXRenderDataBuffer): each packet's file (none
/// for an untextured one and for the frame's); `None` when the entry is not made (a texture is not loaded, or the
/// remaster leaves the model out), so the model is not drawn.
pub fn model_files(
    m: &Space,
    d: &ModelDraw,
    s: &Scene,
    lookup: &super::textures::Lookup,
) -> Option<Vec<Option<PacketFile>>> {
    let model = d.model;
    let mut left = m.u16(model + 0x10) as i16 as i32;
    let mut packet = model.wrapping_add(m.u32(model + 4));
    let own_file = |file| PacketFile { file, given: false };
    let find = |t: Texture| lookup.file_of(t, s.map_part);
    let mut files = Vec::new();
    let mut untextured = Vec::new();
    while left > 0 {
        if files.len() == 0x1d {
            return None;
        }
        let kind = m.u8(packet + 1);
        let n = m.u16(packet + 2) as i16;
        let (size, textured) = record(kind)?;
        if matches!(kind, 0 | 4) && lookup.own && matches!(s.magic, 0x12a | 0x111 | 0xc9 | 0xcb) {
            return None;
        }
        files.push(if textured {
            let mut t = Texture::from_words(m.u32(packet + 8), m.u32(packet + 0xc));
            if matches!(kind, 2 | 6) && s.magic == 0x122 && matches!(t.page, 0x3680 | 0x3420) {
                t.page = 0x3a00;
            }
            let own = matches!(kind, 2 | 6) && s.magic != 0x122;
            let own = own.then(|| lookup.body_file(packet, t.page)).flatten();
            if own.is_some() {
                own.map(own_file)
            } else if t.is_frame_buffer() {
                None
            } else {
                Some(own_file(find(t)?))
            }
        } else if kind == 0 && s.map_id == 0x25b0 && m.u16(model + 0x10) == 0x96 {
            Some(own_file(find(Texture { page: 0x271a, format: 0x13, width: 0x80, height: 0x80 })?))
        } else {
            untextured.push(files.len());
            None
        });
        packet = packet.wrapping_add(0x10 + size * n.max(0) as u32);
        left -= i32::from(n);
    }
    // Two magics' own draws give their untextured packets a texture of the magic's: 0x18d the one named
    // 99999_19_0_0_128_128 when the entry has a texture at all (645400; not loaded: no entry), 0x207's lit
    // models page 30000's (645450; not loaded: they stay untextured).
    if lookup.own && !untextured.is_empty() {
        let named = |page: u32| find(Texture { page, format: 0x13, width: 0x80, height: 0x80 });
        let textured = untextured.len() < files.len() || d.create & 8 != 0;
        let given = match s.magic {
            0x18d if textured => Some(named(99_999)?),
            0x207 if d.flags & 0x40 != 0 => named(30_000),
            _ => None,
        };
        if let Some(file) = given {
            for i in untextured {
                files[i] = Some(PacketFile { file: file.clone(), given: true });
            }
        }
    }
    Some(files)
}

/// The geometry of a model draw: one mesh, or one for each band of depth.
pub fn model(m: &Space, d: &ModelDraw, s: &Scene) -> Vec<Mesh> {
    let model = d.model;
    let count = m.u16(model + 0x10) as i16 as i32;
    let verts = if d.vertices != 0 { d.vertices } else { model.wrapping_add(m.u32(model + 8)) };
    // The colour the vertex colours are multiplied by: the draw's bytes · 2⁻¹⁵ (alpha by 1/128/the alpha
    // scale: 256, or 512 for magic 0x66 / 0x67 on page 0x3400).
    let first = model.wrapping_add(m.u32(model + 4));
    let first_page = m.u32(first + 8) & 0x3fff;
    let mut c = d.colour;
    if s.magic == 0x176 && matches!(first_page, 0x3780 | 0x3800 | 0x3880) {
        c[0] = 0x30;
        c[1] = 0x30;
        c[2] = 0x30;
    }
    let alpha_scale = model_alpha_scale(m, d, s);
    let k = [
        f32::from(c[0]) * f32::from_bits(0x3800_0000),
        f32::from(c[1]) * f32::from_bits(0x3800_0000),
        f32::from(c[2]) * f32::from_bits(0x3800_0000),
        f32::from(c[3]) * (0.0078125 / alpha_scale),
    ];
    let cull = d.flags & 0x40 == 0 && d.flags & 0x10 != 0 && s.map_id != 0x52b;
    let projection = d.work_matrix.map_or_else(|| mul(&s.screen, &d.matrix), |w| mul(&s.screen, &w));
    let projected = |i: u32| -> [f32; 2] {
        let p = verts + 6 * i;
        let v =
            [f32::from(m.u16(p) as i16), f32::from(m.u16(p + 2) as i16), f32::from(m.u16(p + 4) as i16), 1.0];
        let q = apply4(&projection, v);
        let f = if q[3] == 0.0 { 0.0 } else { 1.0 / q[3] };
        [f * q[0], q[1] * f]
    };
    let position = |i: u32| -> [f32; 3] {
        let p = verts + 6 * i;
        [f32::from(m.u16(p) as i16), f32::from(m.u16(p + 2) as i16), f32::from(m.u16(p + 4) as i16)]
    };
    // A quad's vertices: floats of 16 bytes each with the flag.
    let quad_position = |i: u32| -> [f32; 3] {
        if d.flags & 0x400 == 0 {
            return position(i);
        }
        let p = verts + 0x10 * i;
        [m.f32(p), m.f32(p + 4), m.f32(p + 8)]
    };
    // A lit draw's normals (the draw's or the model's own list, three shorts each, 0x1000 = 1).
    let normals = if d.second != 0 { d.second } else { model.wrapping_add(m.u32(model + 0xc)) };
    let normal = |i: u16| -> [f32; 3] {
        let p = normals + 6 * u32::from(i);
        std::array::from_fn(|c| f32::from(m.u16(p + 2 * c as u32) as i16) * 0.000_244_140_62)
    };
    let back = |a: u32, b: u32, c2: u32| -> bool {
        let (pa, pb, pc) = (projected(a), projected(b), projected(c2));
        let (x1, y1) = (pa[0] - pb[0], pa[1] - pb[1]);
        let (x2, y2) = (pc[0] - pb[0], pc[1] - pb[1]);
        let f = y2 * x1 - x2 * y1;
        0.0 < f
    };
    let banded = !d.semi && d.flags & 0x80 != 0 && s.map_part.is_none() && drawn_in_bands(s.magic);
    if matches!(s.event, 0x183 | 0x184 | 0x186) && count > 0x833 && !banded {
        static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            log::error!(
                "GAP: a large effect model the remaster splits: its parts past the first sort by its middle"
            );
        }
    }
    let (mut depths, mut near, mut far) = (Vec::new(), 1e10f32, -1e10f32);
    if banded {
        for i in 0..(m.u16(model + 0x12) as i16).max(0) as u32 {
            let p = verts + 6 * i;
            let of = |at: u32| f32::from(m.u16(at) as i16);
            let q = apply4(&projection, [of(p), of(p + 2), of(p + 4), 1.0]);
            let z = (f64::from(q[2]) / f64::from(q[3])) as f32;
            far = if far < z { z } else { far };
            near = if z < near { z } else { near };
            depths.push(z);
        }
    }
    let bands = depth_bands(near, far);
    let mut packet_bands: Vec<Vec<usize>> = Vec::new();
    let mut page = 0;
    let mut segments = Vec::new();
    let (mut textured, mut extended) = (false, false);
    let mut dim = true;
    let mut left = count;
    let mut p = first;
    while left > 0 && segments.len() < 0x1d {
        let kind = m.u8(p + 1);
        let n = m.u16(p + 2) as i16;
        let Some((size, has_texture)) = record(kind) else { break };
        let tex = Texture::from_words(m.u32(p + 8), m.u32(p + 0xc));
        page = m.u32(p + 8) & 0x3fff;
        let mut prims = Vec::new();
        extended |= match kind {
            0 | 4 => matches!(s.magic, 0x203 | 0x150 | 0x29b) && d.blend == 0x44,
            6 => matches!(s.magic, 0x66 | 0x67 | 0x1ba) && page == 0x3400,
            _ => false,
        };
        let wraps = has_texture && m.u8(model) & 4 != 0;
        let mut seg = Segment { texture: has_texture.then_some(tex), wraps, ..Segment::default() };
        textured |= has_texture;
        let (uo, vo) = (scroll(d.offsets.0, tex.width), scroll(d.offsets.1, tex.height));
        let colour = |seg: &mut Segment, at: u32, dim: &mut bool| {
            let v = [m.u8(at), m.u8(at + 1), m.u8(at + 2), m.u8(at + 3)];
            let c: [f32; 4] = std::array::from_fn(|i| f32::from(v[i]) * k[i]);
            if c.iter().any(|&x| 0.5 < x) {
                *dim = false;
            }
            seg.colours.push(c);
        };
        let mut r = p + 0x10;
        for i in 0..n.max(0) as u32 {
            if banded {
                let z = |at: u32| f64::from(depths.get(usize::from(m.u16(r + at))).copied().unwrap_or(0.0));
                let mean = if kind < 4 {
                    ((z(0xe) + z(0xc) + z(0x10)) * 0.33333) as f32
                } else {
                    ((z(0x12) + z(0x10) + z(0x14) + z(0x16)) * 0.25) as f32
                };
                prims.push(band_of(&bands, mean));
            }
            match kind {
                2 => {
                    let idx = [m.u16(r + 0xc), m.u16(r + 0xe), m.u16(r + 0x10)];
                    let base = seg.positions.len() as u16;
                    let wide =
                        s.magic == 0x9a && matches!(tex.page, 0x37c0 | 0x3780 | 0x3800 | 0x3840 | 0x3880);
                    for &v in &idx {
                        let mut q = position(u32::from(v));
                        if wide {
                            q[0] *= 1.333_333_4;
                        }
                        seg.positions.push(q);
                        seg.normals.push([0.0; 3]);
                    }
                    for j in 0..3 {
                        colour(&mut seg, r + 4 * j, &mut dim);
                        let u = f32::from(m.u16(r + 0x14 + 4 * j));
                        let v = f32::from(m.u16(r + 0x16 + 4 * j));
                        seg.uvs.push([(u + uo) * 0.000_244_140_62, 1.0 - (v + vo) * 0.000_244_140_62]);
                    }
                    let culled = cull && back(u32::from(idx[0]), u32::from(idx[1]), u32::from(idx[2]));
                    seg.indices.extend(if culled { [0, 0, 0] } else { [base, base + 2, base + 1] });
                }
                6 => {
                    let idx = [m.u16(r + 0x10), m.u16(r + 0x12), m.u16(r + 0x14), m.u16(r + 0x16)];
                    let base = seg.positions.len() as u16;
                    let wide = s.magic == 0x241 && matches!(tex.page, 0x3900 | 0x39c0 | 0x3940 | 0x3980);
                    for &v in &idx {
                        let mut q = quad_position(u32::from(v));
                        if wide {
                            q[0] *= 1.333_333_4;
                        }
                        seg.positions.push(q);
                        seg.normals.push([0.0, 0.0, 1.0]);
                    }
                    let special = matches!(s.magic, 0x66 | 0x67 | 0x1ba) && tex.page == 0x3400;
                    let bias = if special { -0x1000 } else { 0 };
                    for j in 0..4 {
                        colour(&mut seg, r + 4 * j, &mut dim);
                        let u = (i32::from(m.u16(r + 0x18 + 4 * j) as i16) + bias) as f32;
                        let v = (i32::from(m.u16(r + 0x1a + 4 * j) as i16) + bias) as f32;
                        seg.uvs.push([(u + uo) * 0.000_244_140_62, 1.0 - (v + vo) * 0.000_244_140_62]);
                    }
                    let culled = cull && back(u32::from(idx[0]), u32::from(idx[1]), u32::from(idx[2]));
                    seg.indices.extend(if culled {
                        [0; 6]
                    } else {
                        [base, base + 2, base + 1, base + 2, base + 3, base + 1]
                    });
                }
                0 | 1 | 3 => {
                    // Triangles: untextured (0), lit untextured (1: normal indices at +0x14), lit textured (3: UVs
                    // at +0x14, normal indices at +0x20); colours +0/+4/+8, indices +0xc/+0xe/+0x10.
                    let idx = [m.u16(r + 0xc), m.u16(r + 0xe), m.u16(r + 0x10)];
                    let base = seg.positions.len() as u16;
                    for (&v, j) in idx.iter().zip(0..) {
                        seg.positions.push(position(u32::from(v)));
                        seg.normals.push(match kind {
                            0 => [0.0; 3],
                            _ if d.flags & 0x40 == 0 => [0.0, 0.0, 1.0],
                            1 => normal(m.u16(r + 0x14 + 2 * j)),
                            _ => normal(m.u16(r + 0x20 + 2 * j)),
                        });
                    }
                    for j in 0..3 {
                        colour(&mut seg, r + 4 * j, &mut dim);
                        if kind == 3 {
                            let u = f32::from(m.u16(r + 0x14 + 4 * j));
                            let v = f32::from(m.u16(r + 0x16 + 4 * j));
                            seg.uvs.push([(u + uo) * 0.000_244_140_62, 1.0 - (v + vo) * 0.000_244_140_62]);
                        } else {
                            seg.uvs.push([0.0, 0.0]);
                        }
                    }
                    let culled = cull && back(u32::from(idx[0]), u32::from(idx[1]), u32::from(idx[2]));
                    seg.indices.extend(if culled { [0, 0, 0] } else { [base, base + 2, base + 1] });
                }
                4 | 5 | 7 => {
                    // Quads: untextured (4), lit untextured (5: normal indices at +0x18), lit textured (7: UVs at
                    // +0x18, normal indices at +0x28); colours +0…+0xc, indices +0x10…+0x16.
                    let idx = [m.u16(r + 0x10), m.u16(r + 0x12), m.u16(r + 0x14), m.u16(r + 0x16)];
                    let base = seg.positions.len() as u16;
                    for (&v, j) in idx.iter().zip(0..) {
                        seg.positions.push(quad_position(u32::from(v)));
                        seg.normals.push(match kind {
                            4 => [0.0; 3],
                            _ if d.flags & 0x40 == 0 => [0.0, 0.0, 1.0],
                            5 => normal(m.u16(r + 0x18 + 2 * j)),
                            _ => normal(m.u16(r + 0x28 + 2 * j)),
                        });
                    }
                    for j in 0..4 {
                        colour(&mut seg, r + 4 * j, &mut dim);
                        if kind == 7 {
                            let u = f32::from(m.u16(r + 0x18 + 4 * j));
                            let v = f32::from(m.u16(r + 0x1a + 4 * j));
                            seg.uvs.push([(u + uo) * 0.000_244_140_62, 1.0 - (v + vo) * 0.000_244_140_62]);
                        } else {
                            seg.uvs.push([0.0, 0.0]);
                        }
                    }
                    let culled = cull && back(u32::from(idx[0]), u32::from(idx[1]), u32::from(idx[2]));
                    seg.indices.extend(if culled {
                        [0; 6]
                    } else {
                        [base, base + 2, base + 1, base + 2, base + 3, base + 1]
                    });
                }
                _ => {}
            }
            let _ = i;
            r += size;
        }
        if kind & 1 != 0
            && s.magic != LIT_BY_SHADER
            && let Some(l) = &d.lights
        {
            light_vertices(&mut seg, l);
        }
        segments.push(seg);
        packet_bands.push(prims);
        left -= i32::from(n);
        p = r;
    }
    let mut world = mul(&s.inverse_view, &d.matrix);
    world[3] = 0.0;
    world[7] = 0.0;
    world[11] = 0.0;
    world[15] = 1.0;
    let z_matrix = d.work_matrix.map(|w| mul(&s.inverse_view, &w));
    // 718610: the shader's lights, each place in the object's space.
    let lights = d.lights.as_ref().filter(|_| s.magic == LIT_BY_SHADER).map(|l| {
        let inverse = crate::chr::elements::vu0_inverse(&l.matrix);
        let place = |p: [f32; 4]| {
            let [x, y, z, _] = apply4(&inverse, [p[0], p[1], p[2], 1.0]);
            [x, y, z, p[3]]
        };
        Box::new(ShaderLights {
            places: l.places.map(place),
            colours: l.colours,
            taken: f32::from(l.taken) / 255.0,
        })
    });
    let depth = if d.semi { Depth::Unsorted } else { Depth::At(model_depth(d, &projection, page, s)) };
    let mesh = Mesh {
        ref_index: d.ref_index,
        object: d.object,
        properties: properties(d, textured, extended, first_page, s),
        world,
        z_matrix,
        depth,
        finals: false,
        flash: None,
        specular: None,
        body_copy: None,
        lights,
        ps2_light: None,
        situation: None,
        frame_event: None,
        segments: Vec::new(),
        dim,
        z_correction: None,
        // The map effects' models of one texture page on map 0x25ca fade out near the camera.
        camera_fadeout: (s.map_id == 0x25ca && s.map_part.is_some() && first_page == 0x3600).then_some(10.0),
        distortion: None,
        life: 0,
        motion: Motion::World,
    };
    if !banded {
        return vec![Mesh { segments, ..mesh }];
    }
    (0..4)
        .map(|k| {
            let middle = ((f64::from(bands[k][1]) + f64::from(bands[k][0])) * 0.5) as f32;
            let depth = if additive_farthest(s.magic, d.blend) { -1.0 } else { middle };
            let segments =
                segments.iter().zip(&packet_bands).map(|(seg, b)| band_segment(seg, b, k)).collect();
            Mesh { depth: Depth::At(depth), segments, ..mesh.clone() }
        })
        .collect()
}

/// A shape entry as the remaster makes it on a shape's first draw (createVFXRenderDataBufferShp): the shader
/// properties of each blend group it draws with, and its texture. An entry whose frames mix blends is split
/// into six groups (modulate, additive, subtract, the second and third subtracts, no blending), each piece
/// drawn in its blend's group; otherwise every piece goes to one.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeEntry {
    pub groups: Vec<u32>,
    pub texture: Option<Texture>,
    pub file: Option<std::sync::Arc<str>>,
}

/// What a shape draw hands the remaster's shape entry: its key, the shape and the frame drawn, the draw
/// parameters (their flags half-word, colour, draw and work matrices) and the render state a new entry is
/// made with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeInput {
    pub key: (u32, u32),
    pub shape: u32,
    pub frame: u32,
    pub flags: u16,
    pub colour: [u8; 4],
    pub matrix: Mat,
    pub work_matrix: Option<Mat>,
    pub create: u32,
    pub age: u32,
}

/// The draw-parameter flag that leaves a draw out of the sort.
const UNSORTED: u16 = 4;

/// The draw-parameter flag that fades a shape by its depth.
const SHAPE_DEPTH_FADE: u16 = 0x400;

/// A frame's piece record (the frame's sprites: +0 flags (bit 3: pieces by four corners), i16 +2 piece count,
/// +4 the offset of the 8-byte piece headers (colour bytes, blend at +4), +0x10 the texture words, pieces from
/// +0x20).
fn shape_frame_pieces(m: &Space, shape: u32, frame: u32) -> u32 {
    shape.wrapping_add(m.u16(shape + 0x10 + frame * 8) as i16 as i32 as u32)
}

/// A piece's blend group (0 modulate, 1 additive, 2 subtract, 3 the second subtract, 4 the third, 5 none).
fn blend_group(blend: u8) -> usize {
    match blend {
        0x48 => 1,
        0x42 => 2,
        0x46 => 3,
        0x41 => 4,
        0x88 => 5,
        _ => 0,
    }
}

/// The shader property bits of each blend group (textured).
const GROUP_PROPERTIES: [u32; 6] = [8, 10, 0x18, 0x28, 0x108, 0x208];

/// The entry the remaster makes for `shape` on its first draw with render state `create`: the texture is the
/// last one its frames change to (the remaster keeps a single texture per shape; magic 0x241's page 0x3cc0 is
/// read as page 0x34c0 format 0x13, map 0x1ed9's page 0x3720 as 0x3721); the groups split when any piece's
/// blend differs from the first frame's first piece (never for magic 7). Magic 0x1e3 in event 0x71 adds the
/// depth-test-off bit.
/// `None` when a texture of its frames is not loaded: the entry is not made.
pub fn shape_entry(
    m: &Space,
    shape: u32,
    mut create: u32,
    s: &Scene,
    lookup: &super::textures::Lookup,
) -> Option<ShapeEntry> {
    if s.magic == 0x1e3 && s.event == 0x71 {
        create |= 0x800;
    }
    let frames = (m.u16(shape + 6) as i16).max(0) as u32;
    let (mut texture, mut file) = (None, None);
    let mut last = (0, 0);
    for f in 0..frames {
        let p = shape_frame_pieces(m, shape, f);
        let mut t = Texture::from_words(m.u32(p + 0x10), m.u32(p + 0x14));
        if s.magic == 0x241 && t.page == 0x3cc0 {
            t.page = 0x34c0;
            t.format = 0x13;
        } else if s.map_id == 0x1ed9 && t.page == 0x3720 {
            t.page = 0x3721;
        }
        if (t.page, t.format) != last {
            texture = Some(t);
            let asked =
                Texture { height: Texture::shape_query(m.u32(p + 0x10), m.u32(p + 0x14)).height, ..t };
            file = match lookup.body_file(shape, t.page) {
                Some(own) => Some(own),
                None => Some(lookup.file_of(asked, s.map_part)?),
            };
            last = (t.page, t.format);
        }
    }
    let blend_of = |p: u32, k: u32| m.u8(p.wrapping_add(m.u32(p + 4)) + k * 8 + 4);
    let first = blend_group(blend_of(shape_frame_pieces(m, shape, 0), 0));
    let mixed = s.magic != 7
        && (0..frames).any(|f| {
            let p = shape_frame_pieces(m, shape, f);
            (0..(m.u16(p + 2) as i16).max(0) as u32).any(|k| blend_group(blend_of(p, k)) != first)
        });
    let groups =
        if mixed { GROUP_PROPERTIES.iter().map(|g| create & !0x332 | g).collect() } else { vec![create | 8] };
    Some(ShapeEntry { groups, texture, file })
}

/// The remaster's colour adjustments for some magics' shapes (by the texture page of the shape's first
/// frame): the colour's red, green and blue become 0x80.
fn shape_colour(m: &Space, shape: u32, mut c: [u8; 4], magic: u32) -> [u8; 4] {
    let page = m.u32(shape_frame_pieces(m, shape, 0) + 0x10) & 0x3fff;
    let neutral = if magic == 0x12e {
        page == 0x3960
    } else {
        (matches!(magic, 0x274 | 0x99 | 0x9a) && page == 0x3400)
            || (matches!(magic, 0x259 | 0x98 | 0x215) && page == 0x39a0)
            || (matches!(magic, 0x123 | 0x154) && page == 0x3800)
    };
    if neutral {
        c[0] = 0x80;
        c[1] = 0x80;
        c[2] = 0x80;
    }
    c
}

/// One piece of a shape frame: its corners (sixteenths), its texture rectangle (u, v, width, height in
/// 4096ths, as stored), and its header's colour bytes and blend.
struct Piece {
    corners: [[f32; 2]; 4],
    texels: [i16; 4],
    colour: [u8; 4],
    blend: u8,
}

impl Piece {
    /// The corners as the columns of a matrix (z 0, w 1), the form the draw matrix takes them in.
    fn corner_matrix(&self) -> Mat {
        let mut quad = [0.0f32; 16];
        for (j, p) in self.corners.iter().enumerate() {
            quad[j * 4] = p[0];
            quad[j * 4 + 1] = p[1];
            quad[j * 4 + 3] = 1.0;
        }
        quad
    }

    /// The four corners' texture coordinates (v flipped): (u, v), (u + w, v), (u, v − h), (u + w, v − h).
    fn uvs(&self, [u, v, w, h]: [f32; 4]) -> [[f32; 2]; 4] {
        let v0 = 1.0 - v;
        let u1 = w + u;
        let v1 = v0 - h;
        [[u, v0], [u1, v0], [u, v1], [u1, v1]]
    }

    fn texel_units(&self) -> [f32; 4] {
        self.texels.map(|t| f32::from(t) * 0.000_244_140_62)
    }
}

/// The pieces of a frame record: rectangles (x0, y0, x1, y1, then the texture rectangle; 0x10 bytes each), or
/// with the record's flag bit 3 four corners each (then the texture rectangle; 0x18 bytes).
fn frame_pieces(m: &Space, frame: u32) -> Vec<Piece> {
    let corners = m.u8(frame) & 8 != 0;
    let count = (m.u16(frame + 2) as i16).max(0) as u32;
    let headers = frame.wrapping_add(m.u32(frame + 4));
    let sixteenth = |at: u32| f32::from(m.u16(at) as i16) * 0.0625;
    let (stride, texels_at) = if corners { (0x18, 0x10) } else { (0x10, 8) };
    (0..count)
        .map(|k| {
            let piece = frame + 0x20 + k * stride;
            let header = headers + k * 8;
            let corners = if corners {
                std::array::from_fn(|j| {
                    [sixteenth(piece + 4 * j as u32), sixteenth(piece + 2 + 4 * j as u32)]
                })
            } else {
                let (x0, y0, x1, y1) =
                    (sixteenth(piece), sixteenth(piece + 2), sixteenth(piece + 4), sixteenth(piece + 6));
                [[x0, y0], [x1, y0], [x0, y1], [x1, y1]]
            };
            Piece {
                corners,
                texels: std::array::from_fn(|j| m.u16(piece + texels_at + 2 * j as u32) as i16),
                colour: std::array::from_fn(|j| m.u8(header + j as u32)),
                blend: m.u8(header + 4),
            }
        })
        .collect()
}

/// The depth fade (draw flag 0x400) of a point through `fade_matrix` (the screen matrix times the draw
/// matrix): its w · 8 − 32, nothing below 0 (or NaN), 1/128 steps up to 128, full beyond.
fn depth_fade(fade_matrix: &Mat, x: f32, y: f32) -> f32 {
    let w = apply4(fade_matrix, [x, y, 0.0, 1.0])[3] * 8.0 - 32.0;
    if w.is_nan() || w < 0.0 {
        0.0
    } else if w <= 128.0 {
        w * 0.007_812_5
    } else {
        1.0
    }
}

/// A piece's quad into `seg`: its corners through the draw matrix (and the work matrix, when there is one, for
/// the depth correction; a quad the correction's clip test drops has its indices zeroed), its colour and
/// texture coordinates (with a fade taken after the correction, the colour the renderer replaces).
fn push_quad(
    seg: &mut Segment,
    placed: &Mat,
    work: Option<Mat>,
    fade: Option<CorrectedFade>,
    colour: [f32; 4],
    uvs: [[f32; 2]; 4],
) {
    let base = seg.positions.len() as u16;
    if let Some(work) = work {
        seg.z_quads.push(ZQuad { first: base, drawn: *placed, work, fade });
    }
    for j in 0..4 {
        seg.positions.push([placed[j * 4], placed[j * 4 + 1], placed[j * 4 + 2]]);
        seg.normals.push([0.0, 0.0, 1.0]);
        seg.colours.push(colour);
    }
    seg.uvs.extend(uvs);
    seg.indices.extend([base, base + 2, base + 1, base + 2, base + 3, base + 1]);
}

/// A quad left out: vertices kept (as zero here) and its indices zeroed.
fn push_dropped_quad(seg: &mut Segment) {
    seg.positions.extend([[0.0; 3]; 4]);
    seg.normals.extend([[0.0; 3]; 4]);
    seg.colours.extend([[0.0; 4]; 4]);
    seg.uvs.extend([[0.0; 2]; 4]);
    seg.indices.extend([0; 6]);
}

/// The world a shape entry is drawn with: the inverse view, its w column (0, 0, 0, 1).
fn shape_world(s: &Scene) -> Mat {
    let mut world = s.inverse_view;
    world[3] = 0.0;
    world[7] = 0.0;
    world[11] = 0.0;
    world[15] = 1.0;
    world
}

/// The depth correction a work matrix asks for.
fn z_correction_for(work_matrix: Option<Mat>, s: &Scene) -> Option<ZCorrection> {
    work_matrix.map(|_| ZCorrection {
        view_space: correction_view_space(&s.view),
        hold_at_w: !(s.map_id == 0x21e8 || s.map_id == 0x4a6 || s.magic == 0x2b9),
    })
}

/// The work matrix's quad (for the clip test and the correction), or none; `None` overall when the clip
/// test drops the quad.
fn work_quad(
    placed: &Mat,
    work_matrix: Option<Mat>,
    quad: &Mat,
    screen: &Mat,
    corners: bool,
) -> Option<Option<Mat>> {
    match work_matrix.map(|w| mul(&w, quad)) {
        Some(work) if z_clipped(placed, &work, screen, corners) => None,
        work => Some(work),
    }
}

/// One frame of a shape entry (updateVFXRenderDataShp and the shape filler): each piece of the frame a quad —
/// its corners through the draw matrix; its colour bytes / 256 times the draw colour / 128, faded by the
/// depth with the fade flag — in the group of its blend; the entry's world is the inverse view, and the whole
/// draw is dim when no colour component passes 0.5. Meshes for the groups that got pieces.
pub fn shape(m: &Space, d: &ShapeInput, entry: &ShapeEntry, s: &Scene) -> Vec<Mesh> {
    let mut matrix = d.matrix;
    if s.map_id == 0x76f && matches!(s.map_part, Some(3..=5)) && matrix[14] < 300.0 {
        matrix[14] = -10000.0;
    }
    let colour = shape_colour(m, d.shape, d.colour, s.magic);
    let draw_colour: [f32; 4] = std::array::from_fn(|i| f32::from(colour[i]) * 0.007_812_5);
    let fade_matrix = mul(&s.screen, &matrix);
    let frame = shape_frame_pieces(m, d.shape, d.frame);
    let corners = m.u8(frame) & 8 != 0;
    let split = entry.groups.len() > 1;
    let blank = Segment { texture: entry.texture, file: entry.file.clone(), ..Segment::default() };
    let mut segments = vec![blank; entry.groups.len()];
    let mut dim = true;
    let sorted_through = match d.work_matrix {
        Some(work) if s.map_id != 0xea7 => work,
        _ => matrix,
    };
    let sort_matrix = mul(&s.screen, &sorted_through);
    let pieces = frame_pieces(m, frame);
    let last = pieces.len().wrapping_sub(1);
    let mut depth = None;
    for (index, piece) in pieces.into_iter().enumerate() {
        let seg = &mut segments[if split { blend_group(piece.blend) } else { 0 }];
        let quad = piece.corner_matrix();
        let placed = mul(&matrix, &quad);
        let Some(work) = work_quad(&placed, d.work_matrix, &quad, &s.screen, corners) else {
            push_dropped_quad(seg);
            continue;
        };
        if index == last {
            let [x, y] = piece.corners[3];
            depth = Some(screen_depth(apply4(&sort_matrix, [x, y, 0.0, 1.0])));
        }
        let piece_colour: [f32; 4] = std::array::from_fn(|i| f32::from(piece.colour[i]) * 0.003_906_25);
        // (With a work matrix the fade reads the corrected first corner: the renderer's.)
        let corrected_fade = (work.is_some() && d.flags & SHAPE_DEPTH_FADE != 0).then_some(CorrectedFade {
            matrix: fade_matrix,
            piece: piece_colour,
            draw: draw_colour,
        });
        let vertex_colour: [f32; 4] = match corrected_fade {
            Some(_) => [0.0; 4],
            None => {
                let fade = if d.flags & SHAPE_DEPTH_FADE != 0 {
                    depth_fade(&fade_matrix, placed[0], placed[1])
                } else {
                    1.0
                };
                std::array::from_fn(|i| draw_colour[i] * (piece_colour[i] * fade))
            }
        };
        if vertex_colour.iter().any(|&c| 0.5 < c) {
            dim = false;
        }
        push_quad(seg, &placed, work, corrected_fade, vertex_colour, piece.uvs(piece.texel_units()));
    }
    let world = shape_world(s);
    let z_correction = z_correction_for(d.work_matrix, s);
    let depth = if d.flags & UNSORTED != 0 {
        Depth::Unsorted
    } else {
        // (Its place does not show when no piece is left.)
        let shows = segments.iter().any(|seg| seg.indices.iter().any(|&i| i != 0));
        Depth::At(depth.unwrap_or_else(|| if shows { unknown_depth() } else { -1.0 }))
    };
    segments
        .into_iter()
        .zip(&entry.groups)
        .filter(|(seg, _)| !seg.indices.is_empty())
        .map(|(seg, &properties)| Mesh {
            ref_index: d.key.1,
            object: d.key.0,
            properties,
            world,
            z_matrix: None,
            depth,
            finals: false,
            flash: None,
            specular: None,
            body_copy: None,
            lights: None,
            ps2_light: None,
            situation: None,
            frame_event: None,
            dim,
            z_correction,
            camera_fadeout: None,
            distortion: None,
            life: 0,
            motion: Motion::Parts(vec![Placed {
                slot: 0,
                age: d.age,
                first: 0,
                count: seg.positions.len() as u32,
                drawn: matrix,
                work: d.work_matrix,
            }]),
            segments: vec![seg],
        })
        .collect()
}

/// A shape field's entry (createVFXRenderDataBufferShapeField): its render state | 8 (and the YIQ bit on event
/// 0x188 while a map effect part runs), one blend group, and the texture of the shape's first frame (the
/// field's filler only fills the entry's first segment).
/// `None` when a texture of its frames is not loaded: the entry is not made.
pub fn shape_field_entry(
    m: &Space,
    shape: u32,
    create: u32,
    s: &Scene,
    lookup: &super::textures::Lookup,
) -> Option<ShapeEntry> {
    let mut properties = create | 8;
    if s.map_part.is_some() && s.event == 0x188 {
        properties |= 0x8_0000;
    }
    let first = shape_frame_pieces(m, shape, 0);
    let texture = Texture::from_words(m.u32(first + 0x10), m.u32(first + 0x14));
    let mut file = None;
    for f in 0..(m.u16(shape + 6) as i16).max(0) as u32 {
        let p = shape_frame_pieces(m, shape, f);
        let t = Texture::shape_query(m.u32(p + 0x10), m.u32(p + 0x14));
        let found = match lookup.body_file(shape, t.page) {
            Some(own) => own,
            None => lookup.file_of(t, s.map_part)?,
        };
        file = file.or(Some(found));
    }
    Some(ShapeEntry { groups: vec![properties], texture: Some(texture), file })
}

/// A shape field's frame (updateVFXRenderDataShapeField for each live sprite): each sprite's frame pieces
/// appended as quads to the one entry — corners through the sprite's draw matrix; colour the piece bytes / 256
/// (alpha / the frame's alpha scale) times the sprite's / 128, faded by the depth of the piece's first corner
/// with the fade flag; a quad left out where either alpha is 0. Map 0x672's page 0x32c0 pieces take their
/// texture rectangle at half-texel offsets and double size.
pub fn shape_field(
    m: &Space,
    d: &ShapeFieldDraw,
    entry: &ShapeEntry,
    s: &Scene,
    alpha_scale: f32,
) -> Option<Mesh> {
    let mut seg = Segment { texture: entry.texture, file: entry.file.clone(), ..Segment::default() };
    let mut dim = true;
    let mut work_used = None;
    let mut depth = None;
    let mut parts = Vec::with_capacity(d.sprites.len());
    for sprite in &d.sprites {
        let first = seg.positions.len() as u32;
        let frame = shape_frame_pieces(m, d.shape, u32::from(sprite.frame));
        let corners = m.u8(frame) & 8 != 0;
        let page = m.u32(frame + 0x10) & 0x3fff;
        let fade_matrix = mul(&s.screen, &sprite.matrix);
        let sprite_colour: [f32; 4] = std::array::from_fn(|i| f32::from(sprite.colour[i]) * 0.007_812_5);
        for piece in frame_pieces(m, frame) {
            let quad = piece.corner_matrix();
            let placed = mul(&sprite.matrix, &quad);
            let Some(work) = work_quad(&placed, sprite.work_matrix, &quad, &s.screen, corners) else {
                depth = depth.or_else(|| Some(Depth::At(unknown_depth())));
                push_dropped_quad(&mut seg);
                continue;
            };
            depth = depth.or_else(|| {
                Some(match work {
                    _ if s.map_id == 0x1bbd && page == 0x3980 => Depth::At(-1.0),
                    None => Depth::At(quad_depth(&s.screen, &placed)),
                    Some(work) => Depth::OfQuad {
                        quad: ZQuad { first: 0, drawn: placed, work, fade: None },
                        screen: s.screen,
                    },
                })
            });
            if sprite.colour[3] == 0 || piece.colour[3] == 0 {
                push_dropped_quad(&mut seg);
                continue;
            }
            let fade = if d.flags & SHAPE_DEPTH_FADE != 0 {
                depth_fade(&fade_matrix, piece.corners[0][0], piece.corners[0][1])
            } else {
                1.0
            };
            let piece_colour = [
                f32::from(piece.colour[0]) * 0.003_906_25,
                f32::from(piece.colour[1]) * 0.003_906_25,
                f32::from(piece.colour[2]) * 0.003_906_25,
                f32::from(piece.colour[3]) / alpha_scale,
            ];
            let colour: [f32; 4] = std::array::from_fn(|i| fade * (piece_colour[i] * sprite_colour[i]));
            // (The original tests green and blue as "not at most 0.5", so a NaN counts as bright.)
            let bright = |c: f32| c.is_nan() || 0.5 < c;
            if 0.5 < colour[0] || bright(colour[1]) || bright(colour[2]) || 0.5 < colour[3] {
                dim = false;
            }
            let mut texels = piece.texel_units();
            if s.map_id == 0x672 && page == 0x32c0 {
                if matches!(texels[0], 0.125 | 0.375 | 0.625 | 0.875) {
                    texels[0] -= 0.125;
                }
                if matches!(texels[1], 0.25 | 0.75) {
                    texels[1] -= 0.25;
                }
                texels[2] = f32::from(piece.texels[2]) * 2.0 * 0.000_244_140_62;
                texels[3] = f32::from(piece.texels[3]) * 2.0 * 0.000_244_140_62;
            }
            push_quad(&mut seg, &placed, work, None, colour, piece.uvs(texels));
            work_used = work_used.or(sprite.work_matrix);
        }
        parts.push(Placed {
            slot: sprite.slot,
            age: sprite.age,
            first,
            count: seg.positions.len() as u32 - first,
            drawn: sprite.matrix,
            work: sprite.work_matrix,
        });
    }
    let depth = if d.flags & UNSORTED != 0 { Depth::Unsorted } else { depth.unwrap_or(Depth::Unsorted) };
    (!seg.indices.is_empty()).then(|| Mesh {
        ref_index: d.ref_index,
        object: d.object,
        properties: entry.groups[0],
        world: shape_world(s),
        z_matrix: None,
        depth,
        finals: false,
        flash: None,
        specular: None,
        body_copy: None,
        lights: None,
        ps2_light: None,
        situation: None,
        frame_event: None,
        segments: vec![seg],
        dim,
        z_correction: z_correction_for(work_used, s),
        camera_fadeout: None,
        distortion: None,
        life: 0,
        motion: Motion::Parts(parts),
    })
}

/// A thread emitter's entry (clearVFXRenderDataShpWithMemset): untextured, with room for so many threads (20 at
/// most).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadsEntry {
    pub properties: u32,
    pub held: u32,
}

pub fn threads_entry(d: &ThreadsDraw) -> ThreadsEntry {
    ThreadsEntry { properties: d.create, held: d.held.min(20) }
}

/// A thread emitter's frame: a ribbon for each thread its entry has room for, in world space.
pub fn threads(d: &ThreadsDraw, entry: &ThreadsEntry, s: &Scene) -> Option<Mesh> {
    let back = mul(&vu0_inverse(&s.view), &vu0_inverse(&s.screen));
    let segments: Vec<Segment> =
        d.threads.iter().take(entry.held as usize).map(|t| ribbon(d, t, &back)).collect();
    (!segments.is_empty()).then_some(Mesh {
        ref_index: d.ref_index,
        object: d.object,
        properties: entry.properties,
        world: IDENTITY,
        z_matrix: None,
        depth: Depth::Unsorted,
        finals: false,
        flash: None,
        specular: None,
        body_copy: None,
        lights: None,
        ps2_light: None,
        situation: None,
        frame_event: None,
        segments,
        dim: false,
        z_correction: None,
        camera_fadeout: None,
        distortion: None,
        life: 0,
        motion: Motion::Vertices,
    })
}

/// A ribbon's colour as it steps from point to point.
struct RibbonColour {
    now: [f32; 4],
    step: [f32; 4],
    part: [f32; 4],
}

impl RibbonColour {
    fn new(colour: [u8; 4], step: [i8; 4], part: [f32; 4]) -> RibbonColour {
        RibbonColour { now: colour.map(f32::from), step: step.map(f32::from), part }
    }

    /// `points` points on (each component held in 0 to 255).
    fn step(&mut self, points: f32) {
        for (c, s) in self.now.iter_mut().zip(self.step) {
            let v = (f64::from(*c) + f64::from(points) * f64::from(s)) as f32;
            *c = v.clamp(0.0, 255.0);
        }
    }

    /// The colour, scaled by the part's.
    fn value(&self) -> [f32; 4] {
        std::array::from_fn(|i| self.now[i] * self.part[i])
    }
}

/// A place on the screen: its point after the perspective divide (`w` kept) and the inverse of `w`.
#[derive(Clone, Copy)]
struct OnScreen {
    at: [f32; 4],
    nearness: f32,
}

impl OnScreen {
    fn new(clip: &Mat, place: [f32; 4]) -> OnScreen {
        let mut at = apply4(clip, place);
        let nearness = if at[3] == 0.0 { 0.0 } else { (1.0 / f64::from(at[3])) as f32 };
        for v in &mut at[..3] {
            *v *= nearness;
        }
        OnScreen { at, nearness }
    }

    /// The unit direction to `next` on the screen (none when they are on one place).
    fn toward(&self, next: &OnScreen) -> [f32; 2] {
        unit([next.at[0] - self.at[0], next.at[1] - self.at[1]])
    }

    /// The place `part` of `by` aside of it.
    fn aside(&self, by: [f32; 2], part: f32) -> [f32; 4] {
        let moved = |i: usize| (f64::from(self.at[i]) + f64::from(part) * f64::from(by[i])) as f32;
        [moved(0), moved(1), self.at[2], self.at[3]]
    }
}

fn unit(v: [f32; 2]) -> [f32; 2] {
    let length = (f64::from(v[0]) * f64::from(v[0]) + f64::from(v[1]) * f64::from(v[1])).sqrt() as f32;
    let inverse = if length == 0.0 { 0.0 } else { (1.0 / f64::from(length)) as f32 };
    [v[0] * inverse, v[1] * inverse]
}

/// The state a ribbon is walked with.
struct Ribbon<'a> {
    draw: &'a ThreadsDraw,
    back: &'a Mat,
    centre: RibbonColour,
    edge: RibbonColour,
    width: f32,
    /// The last place, the one the ribbon is at, the direction between them, and the last place's half width
    /// across the screen.
    behind: OnScreen,
    here: OnScreen,
    direction: [f32; 2],
    across: [f32; 2],
}

impl Ribbon<'_> {
    /// A vertex: the screen place back in the world, its colour (of 256), its alpha given.
    fn vertex(&self, seg: &mut Segment, at: [f32; 4], colour: [f32; 4], alpha: f32) {
        let clip = [at[0] * at[3], at[1] * at[3], at[2] * at[3], at[3]];
        let world = apply4(self.back, clip);
        seg.positions.push([world[0], world[1], world[2]]);
        seg.normals.push([0.0; 3]);
        seg.uvs.push([0.0; 2]);
        seg.colours.push([colour[0], colour[1], colour[2], alpha].map(|c| c * 0.003_906_25));
    }

    /// Half the ribbon's width across the screen where it is, turned square to its way to `next`; `roughness` is
    /// the next point's. The ribbon's direction becomes the way to `next`.
    fn turn(&mut self, next: &OnScreen, roughness: f32) -> [f32; 2] {
        let thin = (1.0 - f64::from(roughness) * f64::from(self.draw.style.thinning)) as f32;
        let direction = self.here.toward(next);
        let way = unit([self.direction[0] + direction[0], self.direction[1] + direction[1]]);
        self.direction = direction;
        std::array::from_fn(|i| {
            let side = if i == 0 { way[1] } else { -way[0] };
            (f64::from(self.width)
                * f64::from(side)
                * f64::from(thin)
                * f64::from(self.here.nearness)
                * f64::from(self.draw.scale[i])) as f32
        })
    }

    /// On to `next`.
    fn advance(&mut self, next: OnScreen, across: [f32; 2]) {
        self.across = across;
        self.behind = self.here;
        self.here = next;
    }

    /// The width steps at the ribbon's two ends.
    fn step_width(&mut self) {
        self.width = (self.width + self.draw.style.width_step).max(0.0);
    }

    /// The ribbon's start: a fan from its first point to the five places across the second.
    fn start(&mut self, seg: &mut Segment, next: &ThreadPoint) {
        self.vertex(seg, self.behind.at, self.edge.value(), 0.0);
        self.edge.step(1.0);
        let edge = self.edge.value();
        let ahead = OnScreen::new(&self.draw.clip, next.place);
        self.step_width();
        let across = self.turn(&ahead, next.roughness);
        self.centre.step(1.0);
        let centre = self.centre.value();
        self.five(seg, self.here, across, edge, centre);
        self.advance(ahead, across);
    }

    /// The five vertices across a place: an edge (clear), its inner edge, the centre, the other two.
    fn five(&self, seg: &mut Segment, place: OnScreen, across: [f32; 2], edge: [f32; 4], centre: [f32; 4]) {
        let inner = self.draw.style.inner;
        self.vertex(seg, place.aside(across, 1.0), edge, 0.0);
        self.vertex(seg, place.aside(across, inner), edge, edge[3]);
        self.vertex(seg, place.at, centre, centre[3]);
        self.vertex(seg, place.aside(across, -inner), edge, edge[3]);
        self.vertex(seg, place.aside(across, -1.0), edge, 0.0);
    }

    /// The ribbon's end: a fan from its last point to the five places across the one before.
    fn end(&mut self, seg: &mut Segment) {
        self.vertex(seg, self.here.at, self.edge.value(), 0.0);
        self.edge.step(1.0);
        self.centre.step(1.0);
        let (edge, centre) = (self.edge.value(), self.centre.value());
        self.five(seg, self.behind, self.across, edge, centre);
    }

    /// The ribbon's pieces along `points`: each ten vertices, the five across the place behind and the five
    /// across the next one in turn.
    fn pieces(&mut self, points: &[ThreadPoint]) -> Segment {
        let mut seg = Segment::default();
        for p in points {
            let ahead = OnScreen::new(&self.draw.clip, p.place);
            let (edge_behind, centre_behind) = (self.edge.value(), self.centre.value());
            self.edge.step(1.0);
            self.centre.step(1.0);
            let (edge, centre) = (self.edge.value(), self.centre.value());
            let across = self.turn(&ahead, p.roughness);
            let (mut from, mut to) = (Segment::default(), Segment::default());
            self.five(&mut from, self.behind, self.across, edge_behind, centre_behind);
            self.five(&mut to, self.here, across, edge, centre);
            for i in 0..5 {
                for half in [&from, &to] {
                    seg.positions.push(half.positions[i]);
                    seg.normals.push(half.normals[i]);
                    seg.uvs.push(half.uvs[i]);
                    seg.colours.push(half.colours[i]);
                }
            }
            self.advance(ahead, across);
        }
        seg
    }
}

/// A thread's ribbon (KeThBP_MkGifPk): its start's fan, its end's fan, then its pieces. The remaster writes the
/// second run's pieces over the first's, so a thread whose ring has wrapped shows only the second's.
fn ribbon(d: &ThreadsDraw, t: &ThreadList, back: &Mat) -> Segment {
    let [first, second] = &t.runs;
    let style = &d.style;
    let mut centre = RibbonColour::new(style.centre, style.centre_step, d.colour);
    let mut edge = RibbonColour::new(style.edge, style.edge_step, d.colour);
    centre.part = centre.part.map(|c| c.clamp(0.0, 1.0));
    edge.part = centre.part;
    let mut width = style.width;
    if let Some(stepped) = t.stepped {
        centre.step(stepped);
        edge.step(stepped);
        width = (f64::from(stepped) * f64::from(style.width_step) + f64::from(width)) as f32;
        width = width.max(0.0);
    }
    let points: Vec<&ThreadPoint> = first.iter().chain(second).collect();
    let behind = OnScreen::new(&d.clip, points[0].place);
    let here = OnScreen::new(&d.clip, points[1].place);
    let mut walk = Ribbon {
        draw: d,
        back,
        centre,
        edge,
        width,
        behind,
        here,
        direction: behind.toward(&here),
        across: [0.0; 2],
    };
    let mut seg = Segment::default();
    walk.start(&mut seg, points[2]);
    let mut pieces =
        if first.len() > 2 { walk.pieces(&first[3..]) } else { walk.pieces(&second[3 - first.len()..]) };
    if first.len() > 2 && !second.is_empty() {
        pieces = walk.pieces(second);
    }
    walk.end(&mut seg);
    for fan in [0u16, 6] {
        for k in 0..4 {
            seg.indices.extend([fan, fan + k + 1, fan + k + 2]);
        }
    }
    for piece in 0..(pieces.positions.len() / 10) as u16 {
        for k in 0..8 {
            let at = 12 + piece * 10 + k;
            seg.indices.extend([at, at + 1, at + 2]);
        }
    }
    seg.positions.append(&mut pieces.positions);
    seg.normals.append(&mut pieces.normals);
    seg.uvs.append(&mut pieces.uvs);
    seg.colours.append(&mut pieces.colours);
    seg
}

/// The shader properties of a distortion's entry.
const DISTORTION: u32 = 0x1000;

/// Where the engine's screen holds the remaster's frame: its middle, and the size the frame's copy spans there.
const SCREEN_MIDDLE: f64 = 2048.0;
const SCREEN_SIZE: [f64; 2] = [682.0, 448.0];

/// The magics whose model distortions are drawn among the other effects, not last.
fn distorts_among_effects(magic: u32, kind: u8) -> bool {
    match magic {
        0x10e => kind == 1,
        0x46 | 0x49 | 0x6a | 0x119 | 0x133 | 0x182 | 0x1ae | 0x1bd | 0x1db | 0x203 | 0x20a | 0x233
        | 0x23a | 0x241 | 0x25d | 0x264 | 0x29b => true,
        _ => false,
    }
}

/// The magics while whose effects run every frame is kept for the next one's distortions. (Two of them, 0x46 and
/// 0x23a, only while the frame shown is the last one: those have distortions then, which keep it anyway.)
pub fn keeps_frame(magic: u32) -> bool {
    matches!(
        magic,
        0x49 | 0x6a
            | 0x92
            | 0x10e
            | 0x119
            | 0x133
            | 0x182
            | 0x1ae
            | 0x1bd
            | 0x203
            | 0x20a
            | 0x233
            | 0x241
            | 0x25d
            | 0x264
            | 0x29b
    )
}

/// The magics whose model distortions are one entry, not four bands of depth.
fn distorts_in_one(magic: u32) -> bool {
    matches!(magic, 0x46 | 0x15c | 0x15e | 0x182 | 0x1db | 0x203 | 0x20a | 0x23a | 0x241 | 0x29b)
}

/// The texture coordinates distortions keep, a triangle's by its place in the effect's memory (the original keeps them there).
pub type KeptCoordinates = std::collections::HashMap<u32, [[f32; 2]; 3]>;

/// The room a triangle's coordinates take there.
pub const KEPT_TRIANGLE: u32 = 0x30;

/// How many triangles the packets a model distortion draws have.
pub fn model_triangles(m: &Space, model: u32) -> u32 {
    let mut packet = model.wrapping_add(m.u32(model + 4));
    let mut all = 0;
    while m.u8(packet + 1) == 0 {
        let count = (m.u16(packet + 2) as i16).max(0) as u32;
        all += count;
        packet = packet.wrapping_add(0x10 + count * 0x14);
    }
    all
}

/// A model distortion's geometry (JobSchedule_pppPart_fillBuffer_drawMdlDtt): the model's triangles that are
/// whole on the engine's screen, in four bands by their depth, each vertex showing the frame's copy moved on the
/// screen away from the model's middle.
pub fn model_distortion(m: &Space, d: &DistortDraw, s: &Scene, kept: &mut KeptCoordinates) -> Vec<Mesh> {
    let mut keeps = d.pointer.map(|p| p.1);
    let mut screen = d.screen;
    screen[8] -= s.shake[0];
    screen[9] -= s.shake[1];
    let from_screen = matches!(s.magic, 0x29e | 0x29f) && s.map_part.is_none();
    let unscreen = vu0_inverse(&d.screen);
    let middle = [d.work_matrix[12], d.work_matrix[13], d.work_matrix[14]];
    let scale = [d.screen[0] * d.scale, d.screen[5] * d.scale];
    let placed = |i: u16| -> [f32; 4] {
        let v = d.model.wrapping_add(m.u32(d.model + 8)) + 6 * u32::from(i);
        let of = |at: u32| f32::from(m.u16(at) as i16);
        apply4(&d.work_matrix, [of(v), of(v + 2), of(v + 4), 1.0])
    };
    let depth = |i: u16| {
        let p = apply4(&screen, placed(i));
        (f64::from(p[2]) / f64::from(p[3])) as f32
    };
    let vertices = (m.u16(d.model + 0x12) as i16).max(0) as u16;
    let (mut far, mut near) = (0.0f32, 16_777_216.0f32);
    for z in (0..vertices).map(depth) {
        far = if far < z { z } else { far };
        near = if z < near { z } else { near };
    }
    let bands = depth_bands(near, far);
    let one = distorts_in_one(s.magic);
    let mut segments: [Segment; 4] = Default::default();
    let mut packet = d.model.wrapping_add(m.u32(d.model + 4));
    for _ in 0..0x1d {
        if m.u8(packet + 1) != 0 {
            break;
        }
        let count = (m.u16(packet + 2) as i16).max(0) as u32;
        for t in 0..count {
            let record = packet + 0x10 + t * 0x14;
            let corners: [u16; 3] = std::array::from_fn(|j| m.u16(record + 0xc + 2 * j as u32));
            let keep = keeps;
            keeps = keeps.map(|at| at.wrapping_add(KEPT_TRIANGLE));
            let band = if one {
                0
            } else {
                let sum = (f64::from(depth(corners[1])) + f64::from(depth(corners[0])))
                    + f64::from(depth(corners[2]));
                let z = (sum * 0.33333) as f32;
                band_of(&bands, z)
            };
            let seg = &mut segments[band];
            let on_screen = corners.map(|i| {
                let p = placed(i);
                let c = apply4(&screen, p);
                let nearness = (1.0 / f64::from(c[3])) as f32;
                (p, c, [nearness * c[0], c[1] * nearness], nearness)
            });
            if on_screen.iter().any(|(_, _, at, _)| at.iter().any(|&x| !(0.0 < x && x < 4096.0))) {
                continue;
            }
            let first = seg.positions.len() as u16;
            for (j, (p, c, at, nearness)) in on_screen.iter().enumerate() {
                let shown = if from_screen { apply4(&unscreen, *c) } else { *p };
                seg.positions.push([shown[0], shown[1], shown[2]]);
                seg.normals.push([0.0; 3]);
                seg.indices.push(first + j as u16);
                let bytes = record + 4 * j as u32;
                seg.colours.push(std::array::from_fn(|i| {
                    let byte = f32::from(m.u8(bytes + i as u32));
                    (f64::from(byte) * f64::from(d.colour[i]) * 0.003_921_568_859_368_563) as f32
                }));
                let away = [p[0] - middle[0], p[1] - middle[1], p[2] - middle[2]];
                let squared = ((f64::from(away[0]) * f64::from(away[0])
                    + f64::from(away[1]) * f64::from(away[1]))
                    + f64::from(away[2]) * f64::from(away[2])) as f32;
                let length = f64::from(squared).sqrt() as f32;
                let mut shown = *at;
                if 1e-6 <= f64::from(length) {
                    let inverse = (1.0 / f64::from(length)) as f32;
                    let turned = if d.kind == 0 { 1.0 } else { f64::from(inverse) * f64::from(away[2]) };
                    for i in 0..2 {
                        let moved = f64::from(inverse) * f64::from(away[i]) * turned * f64::from(scale[i]);
                        shown[i] = (f64::from(at[i]) + f64::from(*nearness) * moved) as f32;
                    }
                }
                let u = (f64::from(shown[0]) - (SCREEN_MIDDLE + 0.5)) / SCREEN_SIZE[0] + 0.5;
                let v = 0.5 - (f64::from(shown[1]) - (SCREEN_MIDDLE + 0.5)) / SCREEN_SIZE[1];
                seg.uvs.push([
                    (u + f64::from(s.screen_offset[0]) * 0.5) as f32,
                    (v + f64::from(s.screen_offset[1]) * 0.5) as f32,
                ]);
            }
            if let Some(at) = keep {
                let shown = seg.uvs.len() - 3;
                if d.mode & 8 == 0 {
                    kept.insert(at, std::array::from_fn(|k| seg.uvs[shown + k]));
                } else if let Some(uvs) = kept.get(&at) {
                    seg.uvs[shown..].copy_from_slice(uvs);
                }
            }
        }
        packet += 0x10 + count * 0x14;
    }
    let distortion = Distortion { mode: Some(d.mode), last: !distorts_among_effects(s.magic, d.kind) };
    let drawn = if one { 1 } else { 4 };
    segments
        .into_iter()
        .take(drawn)
        .zip(&bands)
        .map(|(seg, band)| {
            let middle = ((f64::from(band[1]) + f64::from(band[0])) * 0.5) as f32;
            let depth = match (s.magic, d.pointer) {
                (0x46 | 0x23a, None) => 1.0,
                (0x46 | 0x23a, Some(_)) if d.mode & 8 == 0 => -1.0,
                _ => middle,
            };
            distortion_mesh((d.object, d.ref_index), seg, distortion, depth, s)
        })
        .collect()
}

fn distortion_mesh(key: (u32, u32), seg: Segment, distortion: Distortion, depth: f32, s: &Scene) -> Mesh {
    Mesh {
        ref_index: key.1,
        object: key.0,
        properties: DISTORTION,
        world: shape_world(s),
        z_matrix: None,
        depth: Depth::At(depth),
        finals: false,
        flash: None,
        specular: None,
        body_copy: None,
        lights: None,
        ps2_light: None,
        situation: None,
        frame_event: None,
        segments: vec![seg],
        dim: false,
        z_correction: None,
        camera_fadeout: None,
        distortion: Some(distortion),
        life: 0,
        motion: Motion::Vertices,
    }
}

/// The picture over the whole screen (715a40 makes its entry, 71ce20 fills it), with the frame's distortions, showing
/// their copy of the frame. (The other distortions count the places up the screen as this grid does, and their shader turns
/// them over for the copy; the screen filter's does not: the picture stands on its head.)
pub fn ripple(d: &super::RippleDraw) -> Mesh {
    const SIDE: usize = 33;
    let mut seg = Segment::default();
    for (n, uv) in d.points.iter().enumerate() {
        let at = |k: usize| k as f32 * 2.0 * 0.03125 - 1.0;
        seg.positions.push([at(n % SIDE), at(n / SIDE), 0.0]);
        seg.normals.push([0.0; 3]);
        seg.colours.push([d.light, d.light, d.light, 1.0]);
        seg.uvs.push(*uv);
        if n % SIDE + 1 < SIDE && n / SIDE + 1 < SIDE {
            let n = n as u16;
            let up = n + SIDE as u16;
            seg.indices.extend([n, n + 1, up, n + 1, up + 1, up]);
        }
    }
    Mesh {
        ref_index: 0,
        object: d.object,
        properties: aerugo_formats::vfx_shader::SCREEN_FILTER,
        depth: Depth::At(0.0),
        flash: None,
        segments: vec![seg],
        distortion: Some(Distortion { mode: Some(0), last: true }),
        ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false)
    }
}

/// The picture under a colour with lines of it moved (716050 makes the entry, 71dbd0 fills it): a line fades to nothing at its
/// upper and lower ends. It shows the frame as it stood before the effects (`D3D11FrameBuffer`), among them.
pub fn strips(d: &super::StripsDraw) -> Mesh {
    let mut seg = Segment::default();
    let [red, green, blue, strength] = d.colour.map(|c| f32::from(c) * 0.003_906_25);
    for (n, &[left, right, at, high]) in d.lines.iter().enumerate() {
        let middle = high * 0.5;
        for (up, strength) in [(0.0, 0.0), (middle, strength), (middle, strength), (high, 0.0)] {
            // (The middle's place is added to the lower end's, its texture's to the height.)
            let (y, v) = (up + (at - 1.0), (at + up) * 0.5);
            for (x, u) in [(left, 0.0), (right, 1.0)] {
                seg.positions.push([x, y, 0.0]);
                seg.normals.push([0.0; 3]);
                seg.colours.push([0.5, 0.5, 0.5, strength]);
                seg.uvs.push([u, v]);
            }
        }
        let n = n as u16 * 8;
        seg.indices.extend([0, 1, 2, 1, 3, 2, 4, 5, 6, 5, 7, 6].map(|k| n + k));
    }
    let n = seg.positions.len() as u16;
    for [u, v] in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
        seg.positions.push([u * 2.0 - 1.0, v * 2.0 - 1.0, 0.0]);
        seg.normals.push([0.0; 3]);
        seg.colours.push([red, green, blue, strength]);
        seg.uvs.push([u, v]);
    }
    seg.indices.extend([0, 1, 2, 1, 3, 2].map(|k| n + k));
    Mesh {
        ref_index: 0,
        object: 6,
        properties: aerugo_formats::vfx_shader::NOISE_BLUR,
        depth: Depth::At(0.0),
        flash: None,
        segments: vec![seg],
        distortion: Some(Distortion { mode: None, last: false }),
        ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false)
    }
}

/// An effect's points, lines or triangles: in the camera's space by their matrix, among the sorted effects (their key is
/// never set).
pub fn specks(d: &super::SpecksDraw, s: &Scene, lookup: &super::textures::Lookup) -> Mesh {
    use super::SpecksKind;
    let segment = |places: &[[f32; 3]], colours: &[[f32; 4]]| Segment {
        positions: places.to_vec(),
        normals: vec![[0.0; 3]; places.len()],
        colours: colours.to_vec(),
        uvs: vec![[0.0; 2]; places.len()],
        indices: (0..places.len() as u16).collect(),
        ..Segment::default()
    };
    let mut properties = blend_properties(d.blend) & !aerugo_formats::vfx_shader::ENABLE_TEXTURE;
    let segments = match &d.kind {
        SpecksKind::Points => vec![Segment { points: true, ..segment(&d.places, &d.colours) }],
        SpecksKind::Lines(runs) => runs
            .iter()
            .map(|(places, colours, indices)| Segment {
                lines: true,
                indices: indices.clone(),
                ..segment(places, colours)
            })
            .collect(),
        SpecksKind::Pieces { uvs, texture } => {
            properties |=
                aerugo_formats::vfx_shader::ENABLE_TEXTURE | aerugo_formats::vfx_shader::ZWRITE_ENABLE;
            let texture =
                texture.map(|(page, [width, height])| Texture { page, format: 0x13, width, height });
            let file = texture.and_then(|t| lookup.file_of(t, None));
            if file.is_none() {
                log::error!("GAP: effect {}: no texture for a body's pieces ({texture:?})", s.magic);
            }
            vec![Segment { uvs: uvs.clone(), texture, file, wraps: true, ..segment(&d.places, &d.colours) }]
        }
    };
    let mut world = mul(&s.inverse_view, &d.matrix);
    (world[3], world[7], world[11], world[15]) = (0.0, 0.0, 0.0, 1.0);
    Mesh {
        ref_index: d.ref_index,
        object: d.object,
        properties,
        world,
        depth: Depth::At(-1.0),
        flash: None,
        segments: segments.into_iter().filter(|s| !s.indices.is_empty()).collect(),
        ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false)
    }
}

/// The texture a veil asks for (its size's powers of two, 929910).
pub fn veil_texture(d: &super::VeilDraw) -> Texture {
    let power = |v: u32| (1..16).find(|&k| v as i32 <= 1 << k).unwrap_or(16);
    let [width, height] = d.size.map(|v| 1u32 << (power(v) & 0xf));
    Texture { page: d.page, format: 0x13, width, height }
}

/// A veil's mesh (756d20): a quad across the picture just in front of the camera, over everything, whatever its depth.
pub fn veil(d: &super::VeilDraw, file: std::sync::Arc<str>, s: &Scene) -> Mesh {
    const AWAY: f32 = 1.01;
    let mut seg =
        Segment { texture: Some(veil_texture(d)), file: Some(file), wraps: true, ..Segment::default() };
    for (y, v) in [(-1.0, d.start[1]), (1.0, d.end[1])] {
        for (x, u) in [(-1.0, d.start[0]), (1.0, d.end[0])] {
            seg.positions.push([x, y, AWAY]);
            seg.normals.push([0.0; 3]);
            seg.colours.push(d.colour.map(|c| (f64::from(c) / 255.0) as f32));
            seg.uvs.push([u, 1.0 - v]);
        }
    }
    seg.indices.extend([0, 1, 2, 1, 3, 2]);
    Mesh {
        object: d.object,
        properties: blend_properties(d.blend) | aerugo_formats::vfx_shader::ZTEST_DISABLE,
        world: shape_world(s),
        flash: None,
        segments: vec![seg],
        ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(true)
    }
}

/// A sheen's mesh: added to the picture, sorted by a key that is never set. (712690 makes a second one of another texture,
/// but reads its corners 16 bytes before the place 0434 has them at: they all fall on one point, and it is never seen.)
pub fn sheen(d: &super::SheenDraw, lookup: &super::textures::Lookup) -> Option<Mesh> {
    use aerugo_formats::vfx_shader::{ALPHA_ADDITIVE, ENABLE_TEXTURE};
    let texture = Texture { page: d.page, format: 0x13, width: 0x80, height: 0x80 };
    let file = lookup.file_of(texture, None)?;
    let mut seg = Segment { texture: Some(texture), file: Some(file), wraps: true, ..Segment::default() };
    for (n, &(at, uv, strength)) in d.corners.iter().enumerate() {
        seg.positions.push(at);
        seg.normals.push([0.0; 3]);
        seg.colours.push([128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, strength]);
        seg.uvs.push(uv);
        seg.indices.push(n as u16);
    }
    let bare = crate::et::trail::mesh(&crate::et::trail::TrailDraw {
        object: d.object,
        pairs: Vec::new(),
        inner: [0.0; 4],
        across: false,
        blend: ENABLE_TEXTURE | ALPHA_ADDITIVE,
    });
    Some(Mesh { segments: vec![seg], motion: Motion::World, ..bare })
}

/// The page of the reflection of the remaster's fake environment.
const REFLECTION: u32 = 15040;

/// The three layers of a fake environment (715af0 makes their entries, 71cf90 fills them): the model's own texture and
/// the reflection added, the frame's picture as it is between them. None is made while a texture is not loaded.
pub fn environment(
    m: &Space,
    d: &super::EnvironmentDraw,
    s: &Scene,
    lookup: &super::textures::Lookup,
) -> Vec<Mesh> {
    use aerugo_formats::vfx_shader::{ALPHA_ADDITIVE, ALPHA_NO_BLENDING, ENABLE_TEXTURE};
    let vertices = d.model.wrapping_add(m.u32(d.model + 8));
    let normals = d.model.wrapping_add(m.u32(d.model + 0xc));
    let shorts = |at: u32| [0, 2, 4].map(|o| f32::from(m.u16(at + o) as i16));
    let mut world = mul(&s.inverse_view, &d.matrix);
    (world[3], world[7], world[11], world[15]) = (0.0, 0.0, 0.0, 1.0);
    let mut layers = Vec::new();
    for layer in 0..3u32 {
        let mut segments = Vec::new();
        let mut picture = d.picture.iter();
        let mut left = i32::from(m.u16(d.model + 0x10) as i16);
        let mut packet = d.model.wrapping_add(m.u32(d.model + 4));
        while left > 0 {
            let count = m.u16(packet + 2) as i16;
            if m.u8(packet + 1) != 3 || count <= 0 {
                log::error!("GAP: a fake environment's packet of kind {}", m.u8(packet + 1));
                return Vec::new();
            }
            let texture = match layer {
                0 => Texture::from_words(m.u32(packet + 8), m.u32(packet + 0xc)),
                1 => Texture { page: 0x1a00, format: 0, width: 0, height: 0 },
                _ => Texture { page: REFLECTION, format: 0x13, width: 0x80, height: 0x80 },
            };
            let file = match layer {
                1 => None,
                _ => {
                    let Some(file) = lookup.file_of(texture, s.map_part) else { return Vec::new() };
                    Some(file)
                }
            };
            let mut seg =
                Segment { texture: Some(texture), file, wraps: segments.is_empty(), ..Segment::default() };
            for corner in 0..count as u32 * 3 {
                let record = packet + 0x10 + corner / 3 * 0x28;
                let j = corner % 3;
                let [x, y, z] = shorts(vertices + 6 * u32::from(m.u16(record + 0xc + 2 * j)));
                let y = (f64::from(y) / 1.777_777_791_023_254_4 - 350.0) as f32;
                let (uv, alpha) = match layer {
                    0 => {
                        let uv =
                            [0, 2].map(|o| f32::from(m.u16(record + 0x14 + 4 * j + o)) * 0.000_244_140_62);
                        (uv, f32::from(m.u8(record + 4 * j + 3)) * d.own * 0.007_812_5)
                    }
                    1 => (picture.next().copied().unwrap_or_default(), 128.0),
                    _ => {
                        let n = shorts(normals + 6 * u32::from(m.u16(record + 0x20 + 2 * j)))
                            .map(|v| v * 0.000_244_140_62);
                        let n = apply4(&d.turn, [n[0], n[1], n[2], 1.0]);
                        ([(n[0] + 1.0) * 0.5, (n[1] + 1.0) * 0.5], d.reflection)
                    }
                };
                let c = [0, 1, 2].map(|o| f32::from(m.u8(record + 4 * j + o)) * 0.003_906_25);
                seg.positions.push([x, y, z]);
                seg.uvs.push(uv);
                seg.colours.push([c[0], c[1], c[2], alpha * 0.003_906_25]);
                seg.indices.push(corner as u16);
            }
            seg.normals = vec![[0.0; 3]; seg.positions.len()];
            segments.push(seg);
            left -= i32::from(count);
            packet = packet.wrapping_add(0x10 + count as u32 * 0x28);
        }
        layers.push(Mesh {
            ref_index: layer,
            object: d.model,
            properties: ENABLE_TEXTURE | if layer == 1 { ALPHA_NO_BLENDING } else { ALPHA_ADDITIVE },
            world,
            depth: Depth::At(0.0),
            flash: None,
            segments,
            ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false)
        });
    }
    layers
}

/// The three layers of a scrolled model (a5c130 makes their entries, 7269a0 fills them): its own texture blended, the
/// scrolling one and the surroundings added. A layer is not made while its texture is not loaded.
pub fn scroll_model(
    m: &Space,
    d: &super::ScrollModelDraw,
    s: &Scene,
    lookup: &super::textures::Lookup,
) -> Vec<Mesh> {
    use aerugo_formats::vfx_shader::{ALPHA_ADDITIVE, ENABLE_TEXTURE};
    /// A part in 4096, and in 256.
    const UNIT: f32 = 0.000_244_140_62;
    const BYTE: f32 = 0.003_906_25;
    let vertices = d.model.wrapping_add(m.u32(d.model + 8));
    let normals = d.model.wrapping_add(m.u32(d.model + 0xc));
    let packet = d.model.wrapping_add(m.u32(d.model + 4));
    let scrolled = d.scrolled.wrapping_add(m.u32(d.scrolled + 4));
    let shorts = |at: u32| [0, 2, 4].map(|o| f32::from(m.u16(at + o) as i16));
    let mut world = mul(&s.inverse_view, &d.matrix);
    (world[3], world[7], world[11], world[15]) = (0.0, 0.0, 0.0, 1.0);
    let count = m.u16(packet + 2) as i16;
    if m.u8(packet + 1) != 3 || count <= 0 || count != m.u16(d.model + 0x10) as i16 {
        log::error!("GAP: a scrolled model's packet of kind {}, {count} triangles", m.u8(packet + 1));
        return Vec::new();
    }
    let mut layers = Vec::new();
    for layer in 0..3u32 {
        let texture = match layer {
            0 => Texture::from_words(m.u32(packet + 8), m.u32(packet + 0xc)),
            n => d.textures[n as usize - 1],
        };
        let Some(file) = lookup.file_of(texture, s.map_part) else { continue };
        let mut seg = Segment {
            texture: Some(texture),
            file: Some(file),
            wraps: m.u8(d.model) & 4 != 0,
            ..Segment::default()
        };
        for corner in 0..count as u32 * 3 {
            let (at, j) = (0x10 + corner / 3 * 0x28, corner % 3);
            let record = packet + at;
            let [x, y, z] = shorts(vertices + 6 * u32::from(m.u16(record + 0xc + 2 * j)));
            let point = |from: u32| [0, 2].map(|o| f32::from(m.u16(from + at + 0x14 + 4 * j + o)) * UNIT);
            let (uv, colour) = match layer {
                0 => {
                    let c = [0, 1, 2, 3].map(|o| f32::from(m.u8(record + 4 * j + o)));
                    (point(packet), [c[0], c[1], c[2], c[3] * d.alpha * 0.007_812_5])
                }
                1 => {
                    let [u, v] = point(scrolled);
                    ([u + d.scroll[0], v + d.scroll[1]], [d.red, 64.0, 128.0, d.strength[0]])
                }
                _ => {
                    let n = shorts(normals + 6 * u32::from(m.u16(record + 0x20 + 2 * j))).map(|v| v * UNIT);
                    let n = apply4(&d.turn, [n[0], n[1], n[2], 1.0]);
                    ([(n[0] + 1.0) * 0.5, (n[1] + 1.0) * 0.5], [128.0, 128.0, 128.0, d.strength[1]])
                }
            };
            // (Low and flat, as the remaster's fake environment is.)
            seg.positions.push([x, y * 0.5625 - 350.0, z]);
            seg.uvs.push(uv);
            seg.colours.push([colour[0] * BYTE, colour[1] * BYTE, colour[2] * BYTE, colour[3] * BYTE * 0.5]);
            seg.indices.push(corner as u16);
        }
        seg.normals = vec![[0.0; 3]; seg.positions.len()];
        layers.push(Mesh {
            ref_index: d.ref_index + 1000 * layer,
            object: d.object,
            properties: ENABLE_TEXTURE | if layer == 0 { 0 } else { ALPHA_ADDITIVE },
            world,
            depth: Depth::At(0.0),
            flash: None,
            segments: vec![seg],
            ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false)
        });
    }
    layers
}

/// A broken body's pieces: places in the world, the body's texture in greys.
pub fn pieces(d: &crate::et::pieces::PiecesDraw) -> Mesh {
    let n = d.positions.len();
    Mesh {
        ref_index: 0,
        object: d.object,
        properties: aerugo_formats::vfx_shader::GRAY_SCALE,
        world: crate::chr::elements::IDENTITY,
        z_matrix: None,
        depth: Depth::At(0.0),
        finals: false,
        flash: None,
        specular: None,
        body_copy: None,
        lights: None,
        ps2_light: None,
        situation: None,
        frame_event: None,
        segments: vec![Segment {
            positions: d.positions.clone(),
            normals: vec![[0.0; 3]; n],
            colours: d.colours.clone(),
            uvs: d.uvs.clone(),
            indices: (0..n as u16).collect(),
            file: Some(d.texture.clone()),
            wraps: true,
            ..Segment::default()
        }],
        dim: false,
        z_correction: None,
        camera_fadeout: None,
        distortion: None,
        life: 0,
        motion: Motion::Vertices,
    }
}

/// A model's loose triangles (0348's 100058e0): their places as the camera sees them, the world the inverse view times the
/// model's matrix (so the matrix twice, as the original has it); none while the lookup has not all their textures.
pub fn triangles(
    d: &super::metamorphosis_first::TrianglesDraw,
    s: &Scene,
    lookup: &super::textures::Lookup,
) -> Option<Mesh> {
    let mut segments = Vec::with_capacity(d.packets.len());
    for p in &d.packets {
        let Some(file) = lookup.file_of(p.texture, s.map_part) else {
            log::error!("GAP: effect {}: no texture for its loose triangles", s.magic);
            return None;
        };
        segments.push(Segment {
            positions: p.positions.clone(),
            normals: vec![[0.0; 3]; p.positions.len()],
            colours: p.colours.clone(),
            uvs: p.uvs.clone(),
            indices: p.indices.clone(),
            texture: Some(p.texture),
            file: Some(file),
            wraps: true,
            ..Segment::default()
        });
    }
    let mut world = crate::chr::elements::mul(&s.inverse_view, &d.model);
    for (k, v) in [(3, 0.0), (7, 0.0), (11, 0.0), (15, 1.0)] {
        world[k] = v;
    }
    Some(Mesh {
        ref_index: 0,
        object: 0,
        properties: blend_properties(0x48),
        world,
        depth: Depth::At(0.0),
        segments,
        motion: Motion::Vertices,
        ..Flash { rgba: [0.0; 4], blend: 0 }.mesh(false)
    })
}

/// An octagon distortion's geometry (pppKeShpDtt's draw): its middle and its eight corners at one depth, each
/// showing the frame's copy from where it is, moved by the shift and, around the middle, by the shift's depth;
/// nothing while the middle is off the remaster's frame.
pub fn shape_distortion(d: &ShapeDistortDraw, s: &Scene) -> Mesh {
    let own = s.map_part.is_none();
    let distortion = Distortion { mode: d.mode, last: !(s.magic == 0x92 && own) };
    let key = (d.object, d.ref_index);
    let clip = apply4(&d.screen, d.place);
    let nearness = (1.0 / f64::from(clip[3])) as f32;
    let depth = (1.0 / f64::from(nearness)) as f32;
    let middle = [clip[0] * nearness, clip[1] * nearness, clip[2] * nearness];
    let inside = |x: f32, range: [f32; 2]| range[0] <= x && x <= range[1];
    let mut seg = Segment::default();
    if !inside(middle[0], [1707.0, 2389.0]) || !inside(middle[1], [1840.0, 2256.0]) {
        return distortion_mesh(key, seg, distortion, middle[2], s);
    }
    const DIAGONAL: f32 = 0.707_106_77;
    let scale = [d.screen[0], d.screen[5]];
    let size: [f32; 2] = std::array::from_fn(|i| d.size[i] * scale[i] * nearness);
    let corner: [f32; 2] = std::array::from_fn(|i| d.size[i] * scale[i] * DIAGONAL * nearness);
    let bulge: [f32; 2] = std::array::from_fn(|i| nearness * (d.shift[2] * scale[i]));
    let bulge_corner: [f32; 2] = std::array::from_fn(|i| scale[i] * DIAGONAL * d.shift[2] * nearness);
    let moved: [f32; 2] = std::array::from_fn(|i| -0.5 + scale[i] * d.shift[i] * nearness);
    let unscreen = vu0_inverse(&d.screen);
    let colour = d.colour.map(|c| (f64::from(c) / 255.0) as f32);
    let mut rim = colour;
    if !d.solid_rim {
        rim[3] = 0.0;
    }
    // The middle, then the corners from below (the engine's screen runs down) around through +x.
    let around: [([f32; 2], bool); 9] = [
        ([0.0, 0.0], false),
        ([0.0, 1.0], false),
        ([1.0, 1.0], true),
        ([1.0, 0.0], false),
        ([1.0, -1.0], true),
        ([0.0, -1.0], false),
        ([-1.0, -1.0], true),
        ([-1.0, 0.0], false),
        ([-1.0, 1.0], true),
    ];
    for (k, (toward, diagonal)) in around.into_iter().enumerate() {
        let (reach, swell) = if diagonal { (corner, bulge_corner) } else { (size, bulge) };
        let at: [f32; 2] = std::array::from_fn(|i| middle[i] + toward[i] * reach[i]);
        let back = apply4(&unscreen, [at[0] * depth, at[1] * depth, middle[2] * depth, clip[3]]);
        seg.positions.push([back[0], back[1], back[2]]);
        seg.normals.push([0.0; 3]);
        seg.colours.push(if k == 0 { colour } else { rim });
        let from: [f32; 2] = std::array::from_fn(|i| (at[i] - moved[i]) + toward[i] * swell[i]);
        let u = (f64::from(from[0]) - SCREEN_MIDDLE) / SCREEN_SIZE[0] + 0.5;
        let v = 0.5 - (f64::from(from[1]) - SCREEN_MIDDLE) / SCREEN_SIZE[1];
        seg.uvs.push([u as f32, v as f32]);
        if k > 0 {
            seg.indices.extend([0, if k == 8 { 1 } else { k as u16 + 1 }, k as u16]);
        }
    }
    distortion_mesh(key, seg, distortion, middle[2], s)
}

/// The view space the remaster's effect projection is built on (UpdatePhyreViewProjectionMatrix): the
/// camera's view inverted, x and y of each column negated, the w row (0, 0, 0, 1).
pub fn correction_view_space(view: &Mat) -> Mat {
    let mut n = crate::chr::elements::vu0_inverse(view);
    for c in 0..4 {
        n[c * 4] = -n[c * 4];
        n[c * 4 + 1] = -n[c * 4 + 1];
    }
    n[3] = 0.0;
    n[7] = 0.0;
    n[11] = 0.0;
    n[15] = 1.0;
    n
}

/// A sum of products the way the original's x87 code keeps it: each partial sum stored to single precision.
fn single_sum(start: f32, terms: [(f32, f32); 4]) -> f32 {
    terms.iter().fold(start, |a, &(x, y)| (f64::from(a) + f64::from(x) * f64::from(y)) as f32)
}

/// A quotient, 0 for a zero divisor.
fn ratio_or_zero(z: f32, w: f32) -> f32 {
    if w == 0.0 { 0.0 } else { (f64::from(z) / f64::from(w)) as f32 }
}

/// VertexGroupApplyZMatZClip's clip test: the quad is dropped when its depths through the PS2 screen matrix
/// all fall outside [0, 2²³]. Rectangle pieces test the work matrix's first corner (over its last corner's w)
/// and the drawn last corner; four-corner pieces first test the work matrix's first two corners (a w that
/// runs on across corners), then its third and the drawn last corner. (For that last one the original adds
/// a stack word it never wrote; 0 here.)
fn z_clipped(drawn: &Mat, work: &Mat, screen: &Mat, corners: bool) -> bool {
    let s = screen;
    let depth = |m: &Mat, c: usize, start: f32| {
        single_sum(
            start,
            [(s[2], m[c * 4]), (s[6], m[c * 4 + 1]), (s[10], m[c * 4 + 2]), (s[14], m[c * 4 + 3])],
        )
    };
    let w_of = |m: &Mat, c: usize, start: f32| {
        single_sum(
            start,
            [(s[3], m[c * 4]), (s[7], m[c * 4 + 1]), (s[11], m[c * 4 + 2]), (s[15], m[c * 4 + 3])],
        )
    };
    let inside = |v: f32| (0.0..=8_388_608.0).contains(&v);
    let (third, last) = if corners {
        let mut w = 0.0;
        let mut d = [0.0f32; 3];
        for (c, out) in d.iter_mut().enumerate() {
            let z = depth(work, c, 0.0);
            w = w_of(work, c, w);
            *out = ratio_or_zero(z, w);
        }
        if inside(d[0]) || inside(d[1]) {
            return false;
        }
        (d[2], ratio_or_zero(depth(drawn, 3, 0.0), w_of(drawn, 3, 0.0)))
    } else {
        (
            ratio_or_zero(depth(work, 0, 0.0), w_of(work, 3, 0.0)),
            ratio_or_zero(depth(drawn, 3, 0.0), w_of(drawn, 3, 0.0)),
        )
    };
    !inside(third) && !inside(last)
}

/// A segment's depth correction, done by the renderer: each corrected quad's corners (see [`z_correct`]) and,
/// with a fade taken after the correction, its colour from the corrected first corner. Whether a corrected
/// colour passes 0.5 (the draw is then not dim).
pub fn correct_segment(seg: &mut Segment, projection: &Mat, inverse: &Mat, hold_at_w: bool) -> bool {
    let mut bright = false;
    for q in &seg.z_quads {
        let corners = z_correct(q, projection, inverse, hold_at_w);
        let first = usize::from(q.first);
        for (j, c) in corners.iter().enumerate() {
            if let Some(at) = seg.positions.get_mut(first + j) {
                *at = *c;
            }
        }
        if let Some(fade) = &q.fade {
            let colour = fade.colour(corners[0]);
            bright |= colour.iter().any(|&c| 0.5 < c);
            for at in seg.colours.iter_mut().skip(first).take(4) {
                *at = colour;
            }
        }
    }
    bright
}

/// The rest of VertexGroupApplyZMatZClip, which needs the renderer's projection `projection` (its view
/// projection times [`ZCorrection::view_space`]) and its inverse: both corner sets through it; each drawn
/// corner's depth becomes the work corner's depth scaled by the drawn w over the work w; a depth whose sign
/// differs from w's goes to 0, one past w is held at w (with `hold_at_w`); back through the inverse, divided by
/// w. The four corrected corners.
pub fn z_correct(q: &ZQuad, projection: &Mat, inverse: &Mat, hold_at_w: bool) -> [[f32; 3]; 4] {
    let mut v = mul(projection, &q.drawn);
    let l = mul(projection, &q.work);
    for c in 0..4 {
        let k = ratio_or_zero(v[c * 4 + 3], l[c * 4 + 3]);
        v[c * 4 + 2] = k * l[c * 4 + 2];
    }
    for c in 0..4 {
        let (z, w) = (v[c * 4 + 2], v[c * 4 + 3]);
        let product = w * z;
        if product.is_nan() || product > 0.0 {
            if hold_at_w && w.abs() < z.abs() {
                v[c * 4 + 2] = w;
            }
        } else {
            v[c * 4 + 2] = 0.0;
        }
    }
    let v = mul(inverse, &v);
    std::array::from_fn(|c| {
        let w = v[c * 4 + 3];
        let k = if w == 0.0 { 0.0 } else { (1.0 / f64::from(w)) as f32 };
        [k * v[c * 4], v[c * 4 + 1] * k, v[c * 4 + 2] * k]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight thread: its two fans and a piece for each point past the third; the second run's pieces take
    /// the place of the first's.
    #[test]
    fn effects_order() {
        // Three sorted draws (two in one step of depth), one unsorted, and one of the frame's end.
        let effects = [
            ((false, 0), Some(2000.0)),
            ((false, 0), None),
            ((true, 0), Some(0.0)),
            ((false, 0), Some(100.0)),
            ((false, 0), Some(2000.5)),
        ];
        assert_eq!(draw_order(&effects, SortMode::Steps), [1, 3, 0, 4, 2]);
        assert_eq!(draw_order(&effects, SortMode::AsDrawn), [1, 0, 3, 4, 2]);
        assert_eq!(sort_mode(None, 0x482), SortMode::AsDrawn);
        assert!(fades_in_scene(Some(0x6a)) && !fades_in_scene(Some(0x94)) && !fades_in_scene(None));
        assert_eq!(sort_mode(Some(0x203), 0x482), SortMode::Exact);
        assert_eq!(sort_mode(Some(0xe), 0x482), SortMode::Steps);
        // Long enough for the quicksort's partitions, with repeats.
        let many: Vec<(FramePart, Option<f32>)> =
            (0..40).map(|i| ((false, 0), Some(((i * 7) % 13) as f32))).collect();
        let order = draw_order(&many, SortMode::Exact);
        assert!(order.windows(2).all(|w| many[w[0]].1 <= many[w[1]].1));
        let mut all = order.clone();
        all.sort();
        assert_eq!(all, (0..40).collect::<Vec<_>>());
        // What comes after a split is drawn after everything before it, however far.
        let mut meshes =
            vec![depth_clear(0.0), frame_event(FrameEvent::Sync), depth_clear(0.0), depth_clear(0.0)];
        meshes[0].depth = Depth::At(9000.0);
        meshes[3].depth = Depth::At(1.0);
        let depths = [Some(9000.0), None, None, Some(1.0)];
        let keys: Vec<_> = frame_parts(&meshes).into_iter().zip(depths).collect();
        assert_eq!(draw_order(&keys, SortMode::Steps), [0, 1, 2, 3]);
    }

    /// The textures given to untextured packets (magics 0x18d and 0x207), and the alpha scale of 0x203's fifth
    /// texture variant, on a model of one textured triangle and one untextured quad.
    #[test]
    fn given_textures_and_alpha_scale() {
        let mut bytes = vec![0u8; 0x100];
        let mut put = |at: usize, v: u32| bytes[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(4, 0x20);
        put(0x10, 2);
        put(0x20, 1 << 16 | 2 << 8);
        put(0x28, 0x3400 | 0x13 << 20 | (7 << 2) << 24);
        put(0x50, 1 << 16 | 4 << 8);
        let m = Space {
            regions: vec![crate::ppp::Region { base: 0x1000, bytes }],
            faults: std::cell::Cell::new(0),
        };
        let mut d = ModelDraw {
            object: 0,
            ref_index: 0xb,
            record: 0,
            model: 0x1000,
            flags: 0,
            blend: 0x48,
            texture_word: 0,
            offsets: (0, 0),
            colour: [128; 4],
            matrix: IDENTITY,
            work: 0,
            work_matrix: None,
            vertices: 0,
            second: 0,
            part_word: 0,
            create: 0,
            semi: true,
            finish: false,
            fade: None,
            lights: None,
        };
        let mut s = Scene {
            screen: IDENTITY,
            view: IDENTITY,
            inverse_view: IDENTITY,
            magic: 0x18d,
            map_id: 0,
            event: 0,
            map_part: None,
            texture_variant: 0,
            shake: [0.0; 2],
            screen_offset: [0.0; 2],
        };
        let list = |names: &[&str]| crate::ppp::textures::Lookup {
            magic_list: crate::ppp::textures::loaded("m", names),
            magic: Some(0x18d),
            own: true,
            ..Default::default()
        };
        let own = "13312_19_0_0_128_128.dds.phyre";
        let given = |files: Option<Vec<Option<PacketFile>>>| files.map(|f| f.into_iter().nth(1).flatten());
        let l = list(&[own, "99999_19_0_0_128_128.dds.phyre"]);
        let file = given(model_files(&m, &d, &s, &l)).flatten().expect("a texture");
        assert!(file.given && file.file.ends_with("99999_19_0_0_128_128.dds.phyre"));
        // Not loaded: no entry; another magic's stay untextured.
        assert_eq!(model_files(&m, &d, &s, &list(&[own])), None);
        s.magic = 0x207;
        let l = list(&[own, "30000_19_0_0_128_128.dds.phyre"]);
        assert_eq!(given(model_files(&m, &d, &s, &l)), Some(None));
        d.flags = 0x40;
        assert!(given(model_files(&m, &d, &s, &l)).flatten().is_some());
        assert_eq!(given(model_files(&m, &d, &s, &list(&[own]))), Some(None));
        // 0x203: page 0, blend 0x48, reference 0xb.
        s.magic = 0x203;
        assert_eq!(model_alpha_scale(&m, &d, &s), 256.0);
        let mut page0 = m.clone();
        page0.regions[0].bytes[0x28..0x2c].fill(0);
        assert_eq!(model_alpha_scale(&page0, &d, &s), 256.0);
        s.texture_variant = 0x1f;
        assert_eq!(model_alpha_scale(&page0, &d, &s), 512.0);
        s.texture_variant = 0x3f;
        assert_eq!(model_alpha_scale(&page0, &d, &s), 256.0);
    }

    #[test]
    fn thread_ribbons() {
        let run = |from: u8, n: u8| -> Vec<ThreadPoint> {
            (from..from + n)
                .map(|i| ThreadPoint { place: [f32::from(i), 0.0, 1.0, 1.0], roughness: 0.0 })
                .collect()
        };
        let style = crate::ppp::ThreadStyle {
            centre: [128; 4],
            edge: [64; 4],
            centre_step: [0; 4],
            edge_step: [0; 4],
            width: 2.0,
            width_step: 0.0,
            inner: 0.5,
            thinning: 0.0,
        };
        let draw = ThreadsDraw {
            object: 0,
            ref_index: 0,
            create: 2,
            held: 1,
            clip: IDENTITY,
            scale: [1.0; 2],
            colour: [1.0; 4],
            style,
            threads: vec![],
        };
        let pieces = |runs: [Vec<ThreadPoint>; 2]| {
            let seg = ribbon(&draw, &ThreadList { runs, stepped: Some(0.0) }, &IDENTITY);
            assert!(seg.indices.iter().all(|&i| usize::from(i) < seg.positions.len()));
            assert_eq!(seg.indices.len(), 24 + (seg.positions.len() - 12) / 10 * 24);
            (seg.positions.len() - 12) / 10
        };
        assert_eq!(pieces([run(0, 5), vec![]]), 2);
        assert_eq!(pieces([run(0, 2), run(2, 3)]), 2);
        assert_eq!(pieces([run(0, 6), run(6, 2)]), 2);
        let seg = ribbon(&draw, &ThreadList { runs: [run(0, 3), vec![]], stepped: Some(0.0) }, &IDENTITY);
        // Across the second point: the edges 2 away, the inner edges 1, the centre on it.
        let across: Vec<f32> = seg.positions[1..6].iter().map(|p| p[1]).collect();
        assert_eq!(across, [-2.0, -1.0, 0.0, 1.0, 2.0]);
    }

    /// A depth-faded quad with a work matrix (727110): the fade is read from the corrected first corner (here x
    /// 12 over w 2: 6, so w · 8 − 32 = 16, 1/8), not the drawn one (12: 64, 1/2); the colour is the draw colour
    /// times the piece colour times the fade.
    #[test]
    fn fade_after_the_depth_correction() {
        let mut drawn = IDENTITY;
        drawn[0..4].copy_from_slice(&[12.0, 0.0, 0.5, 2.0]);
        let mut work = IDENTITY;
        work[0..4].copy_from_slice(&[12.0, 0.0, 0.5, 1.0]);
        let mut fade_matrix = IDENTITY;
        fade_matrix[3] = 1.0;
        fade_matrix[15] = 0.0;
        let fade =
            CorrectedFade { matrix: fade_matrix, piece: [0.5, 0.25, 1.0, 0.5], draw: [1.0, 1.0, 0.5, 2.0] };
        assert_eq!(depth_fade(&fade_matrix, 12.0, 0.0), 0.5);
        let mut seg = Segment::default();
        push_quad(&mut seg, &drawn, Some(work), Some(fade), [0.0; 4], [[0.0; 2]; 4]);
        let bright = correct_segment(&mut seg, &IDENTITY, &IDENTITY, true);
        assert_eq!(seg.positions[0], [6.0, 0.0, 0.5]);
        assert_eq!(seg.colours[0..4], [[0.0625, 0.031_25, 0.0625, 0.125]; 4]);
        assert!(!bright);
    }
}
