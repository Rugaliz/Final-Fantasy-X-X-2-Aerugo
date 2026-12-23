//! The PS2 map's pre-rendered background layers, kept with the original's record layouts, and the remaster's
//! 2D layer switches they drive.
//!
//! A PS2 map package (`mapout.vpa`, `MAP1` +0x10) carries a chunk stream: 0x10-byte headers (a four-letter tag, the
//! body size in 16-byte units, +0xa a u16) each followed by its body. `YNDT` opens it and `YNED` closes it. `YNPR`
//! holds the scene count; each `YNSC` fills the next scene with its layers; `YNGM` (in the stream at +0x3c) adds a
//! guide map page to the scene its header names. A scene is 0x110 bytes: +4 layer count, +0x18 page count, +0x1a
//! page, +0x64, +0x68/+0x78/+0x88 camera vectors, +0xa8 the field of view, +0xb8/+0xbc screen offsets, +0xc0–+0xd8
//! a screen shake, +0xdc–+0xf0 a roll shake, +0xf4 a scale (10.0), +0xf8/+0xfc load flags, +0x104. A layer is 0xc0
//! bytes: +0 flags (bits 0–1 hidden, bit 4 a texture placed in memory), +4/+8 size, +0xc/+0x10 position, +0x14,
//! +0x34/+0x36 memory places, +0x40 colour (+0x43 alpha), +0x44/+0x48 scale (+0x54…+0x60 a scale move over +0x74
//! frames, +0x78 its count), +0x4c/+0x50 centre (+0x64…+0x70 a centre move over +0x7c frames, +0x80 its count),
//! then its frame animation (+0x90 flags: bit 0 paused, bit 1 backwards, bits 8–11 the end mode; +0x94 hold count,
//! +0x96 frame, +0x98 frame count, +0xa4 speed (0x100 one hold step a frame), +0xa8 its accumulator), its texture
//! (+0xa0, whose frame the animation sets) and a palette cycle (+0xb0…+0xbb, its texture at +0xbc).
//!
//! The remaster draws each layer as node `layer<i>` of the map's 2D model: natives and the per-frame step show and
//! hide it, set its alpha, move it, scale it and pick its texture animation frame. Those calls are kept here per
//! layer for the renderer.

use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::Value;

use super::FieldState;
use crate::event_camera::SceneView;

pub const LAYER: usize = 0xc0;
pub const SCENE: usize = 0x110;

macro_rules! access {
    ($get:ident, $set:ident, $t:ty, $n:expr) => {
        pub fn $get(&self, a: usize) -> $t {
            <$t>::from_le_bytes(self.b[a..a + $n].try_into().unwrap())
        }
        pub fn $set(&mut self, a: usize, v: $t) {
            self.b[a..a + $n].copy_from_slice(&v.to_le_bytes());
        }
    };
}

/// One layer record.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    b: Vec<u8>,
    /// The frame animation's entries (+0x9c: 4 bytes each, byte 0 the texture frame, byte 1 the hold).
    pub frames: Vec<[u8; 4]>,
    /// The frame of the layer's texture (+0xa0 → +0x3c), when it has one.
    pub texture_frame: Option<u32>,
    // (The palette texture +0xbc's frame, its width − 1, which the palette cycle sets each frame (929b60 →
    // 92d670), only picks the image the PS2 GS upload takes (92d230 / 92d5a0, sent by the empty sceDmaSend):
    // rcbgSceneProcLayer 920b00 hands the remaster only the +0xa0 texture's frame. Not kept.)
}

impl Layer {
    access!(u8, set_u8, u8, 1);
    access!(i16, set_i16, i16, 2);
    access!(u32, set_u32, u32, 4);
    access!(i32, set_i32, i32, 4);
    access!(f32, set_f32, f32, 4);

    /// The defaults.
    fn new() -> Layer {
        let mut l = Layer { b: vec![0; LAYER], frames: Vec::new(), texture_frame: None };
        l.set_u32(0x90 + 0x14, 0x100);
        l.set_f32(0x48, 1.0);
        l.set_f32(0x44, 1.0);
        l.set_u32(0x30, 0x100);
        l.set_u32(0x2c, 0x100);
        l.set_u32(0x38, 0x44);
        l.set_u32(0x3c, 0);
        l.set_u32(0x40, 0x8080_8080);
        l
    }

    pub fn hidden(&self) -> bool {
        self.u32(0) & 3 != 0
    }

    /// One frame of the frame animation; the entry it stood on (none without entries).
    fn animate(&mut self) -> Option<[u8; 4]> {
        let count = self.i32(0x98);
        if count == 0 {
            return None;
        }
        let at = self.i16(0x96) as i32;
        let entry = usize::try_from(at).ok().and_then(|i| self.frames.get(i)).copied().unwrap_or([0; 4]);
        let flags = self.u32(0x90);
        if flags & 1 == 0 {
            let acc = self.i32(0xa8).wrapping_add(self.i32(0xa4));
            self.set_i32(0xa8, acc);
            if acc > 0xff {
                let steps = acc.wrapping_add(acc >> 31 & 0xff) >> 8;
                let mut hold = self.i16(0x94).wrapping_add(steps as i16);
                self.set_i16(0x94, hold);
                self.set_i32(0xa8, acc.wrapping_sub(steps << 8));
                let limit = i16::from(entry[1]);
                while limit < hold {
                    hold = hold.wrapping_add(-1 - limit);
                    self.set_i16(0x94, hold);
                    let mut frame = self.i16(0x96);
                    if flags & 2 == 0 {
                        frame = frame.wrapping_add(1);
                        if count <= i32::from(frame) {
                            match flags & 0xf00 {
                                0 => frame = 0,
                                0x100 => frame = (count as i16).wrapping_sub(1),
                                _ => {}
                            }
                        }
                    } else {
                        frame = frame.wrapping_sub(1);
                        if frame < 0 {
                            match flags & 0xf00 {
                                0 => frame = (count as i16).wrapping_sub(1),
                                0x100 => frame = 0,
                                _ => {}
                            }
                        }
                    }
                    self.set_i16(0x96, frame);
                }
            }
        }
        Some(entry)
    }

    /// The palette cycle's counters (929b60: modes 1 and 2 without bit 0; the palette copies themselves and the
    /// palette texture's frame are PS2 memory and not kept).
    fn cycle_palette(&mut self) {
        let mode = self.u8(0xb0 + 10);
        if self.u8(0xb0) & 1 == 0 && (mode == 1 || mode == 2) {
            let n = self.i16(0xb4).wrapping_add(1);
            self.set_i16(0xb4, n);
            if i16::from(self.u8(0xbb)) < n {
                let mut p = self.i16(0xb6).wrapping_add(1);
                if p > 0xff {
                    p -= 0x100;
                }
                self.set_i16(0xb6, p);
                self.set_i16(0xb4, 0);
            }
        }
    }

    /// The scale and centre moves; the scale is passed on to the remaster (layer, width, height, x, y).
    fn moves(&mut self) -> Option<(i32, i32, f32, f32)> {
        let mut scale = None;
        let n = self.i32(0x74);
        if n != 0 {
            let i = self.i32(0x78).wrapping_add(1);
            self.set_i32(0x78, i);
            let t = f64::from((f64::from(i as f32) / f64::from(n as f32)) as f32);
            let lerp = |a: f32, b: f32| ((f64::from(b) - f64::from(a)) * t + f64::from(a)) as f32;
            let x = lerp(self.f32(0x54), self.f32(0x58));
            self.set_f32(0x44, x);
            let y = lerp(self.f32(0x5c), self.f32(0x60));
            self.set_f32(0x48, y);
            if n <= i {
                self.set_i32(0x74, 0);
            }
            scale = Some((self.i32(4), self.i32(8), x, y));
        }
        let n = self.i32(0x7c);
        if n != 0 {
            let i = self.i32(0x80).wrapping_add(1);
            self.set_i32(0x80, i);
            let t = f64::from((f64::from(i as f32) / f64::from(n as f32)) as f32);
            let lerp = |a: f32, b: f32| ((f64::from(b) - f64::from(a)) * t + f64::from(a)) as f32;
            let x = lerp(self.f32(0x64), self.f32(0x68));
            self.set_f32(0x4c, x);
            let y = lerp(self.f32(0x6c), self.f32(0x70));
            self.set_f32(0x50, y);
            if n <= i {
                self.set_i32(0x7c, 0);
            }
        }
        scale
    }
}

/// One scene record and its layers.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    b: Vec<u8>,
    pub layers: Vec<Layer>,
    /// Its guide map pages (the pointers at +0x1c, +0x18 of them; none: the chunk did not read).
    pub guide_pages: Vec<Option<std::sync::Arc<super::guide_map::model::Model>>>,
}

impl Scene {
    access!(i16, set_i16, i16, 2);
    access!(u32, set_u32, u32, 4);
    access!(i32, set_i32, i32, 4);
    access!(f32, set_f32, f32, 4);

    /// Cleared, +0xf4 = 10.0, +0 = 1.
    fn new() -> Scene {
        let mut s = Scene { b: vec![0; SCENE], layers: Vec::new(), guide_pages: Vec::new() };
        s.set_u32(0xf4, 0x4120_0000);
        s.set_u32(0, 1);
        s
    }

    /// The layer count (+4).
    pub fn count(&self) -> i32 {
        self.i32(4)
    }

    /// A scene of these layers (tests).
    #[cfg(test)]
    fn with_layers(layers: Vec<Layer>) -> Scene {
        let mut s = Scene::new();
        s.set_i32(4, layers.len() as i32);
        s.layers = layers;
        s
    }
}

/// A scene's own camera, in the game's units, and its vertical field of view (degrees) before the remaster takes it
/// for its 4:3 frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneCamera {
    pub eye: [f32; 3],
    pub at: [f32; 3],
    pub up: [f32; 3],
    pub fov: f32,
}

impl SceneCamera {
    /// The remaster's vertical field of view (radians) for its 4:3 frame.
    pub fn fov_y(&self) -> f32 {
        2.0 * (0.75 * (self.fov * 0.5).to_radians().tan()).atan()
    }
}

/// How far a pre-rendered picture is moved down over the screen (the part of its height the screen does not show).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bias {
    Fixed(f32),
    /// After the player.
    Player,
}

impl Bias {
    /// The bias with the player's feet at `y` of the screen (−1 bottom, 1 top, before the crop).
    pub fn of_player(y: f32) -> f32 {
        (0.375 + y * 0.5).clamp(0.035, 0.295)
    }
}

/// The title's maps (`titl00`, `titl01`).
pub const TITLE_MAPS: [u32; 2] = [0xcbc, 0x199f];

/// The maps with a 3D model whose picture is cropped all the same (the list at b421c8).
const CROPPED_3D: [u32; 30] = [
    0x159c, 0x9ce, 0xfd1, 0x37, 0xd88, 0xa5, 0xa3c, 0x2394, 0x16b1, 0x1e63, 0x8d7, 0x15ba, 0x1dfe, 0x11ee,
    0xa27, 0x170a, 0x245b, 0x107, 0x1b3b, 0xe58, 0x2039, 0x605, 0x13c4, 0x20a7, 0x2114, 0x28e, 0x182b,
    0x229d, 0xc58, 0x2470,
];

/// Whether the picture of a map shows 336 of its 448 rows (all of them else).
pub fn cropped(map_id: u32, has_model: bool) -> bool {
    !has_model || CROPPED_3D.contains(&map_id)
}

/// What the 3D scene is moved by besides the picture (+0xf9c0, set by PhyreScene::fieldMapInitialize 65b8a0 from the
/// map id: 0x3e6b851f, 0xbc23d70a).
pub fn scene_bias(map_id: u32) -> f32 {
    match map_id {
        0xec1 => 0.23,
        0xc58 => -0.01,
        _ => 0.0,
    }
}

/// How a map's picture is moved while the player has a body (it stays as it is, at 0 from the map's load, without one):
/// 65d860's choice of +0xf9bc. `music_0x25`: music 0x25 is the one 0104 last played ([1325b40]); `bg_alternate`:
/// 8006 asked for page 2 on map 0x159c at story 0x7e4 ([193bf68]).
pub fn bias(
    map_id: u32,
    map: &str,
    scene: usize,
    event: u32,
    story: u16,
    music_0x25: bool,
    bg_alternate: bool,
) -> Bias {
    match map_id {
        0x220 => Bias::Fixed(0.285),
        0x11ee if (music_0x25 && story == 0x1c7) || matches!(story, 0x1e8 | 0x1ea) => Bias::Fixed(0.285),
        0x1e63 if story == 0x194 => Bias::Fixed(0.285),
        0x226d if event == 0x133 => Bias::Fixed(0.2),
        0x159c if story == 0x7e4 && bg_alternate => Bias::Fixed(0.035),
        // (A map that starts without following begins to once its second scene is shown.)
        _ if map.contains("znkd12") && scene != 1 => Bias::Fixed(0.035),
        _ => Bias::Player,
    }
}

/// What the remaster's 2D layer `layer<i>` was told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer2d {
    pub hidden: bool,
    /// The material visibility switch (graphicTextureAnimationSetMaterialVisiability).
    pub material_visible: bool,
    /// The texture animation plays by itself.
    pub auto: bool,
    /// The texture animation frame set this frame.
    pub frame: Option<u32>,
    /// The alpha (×1/128 of the material colour).
    pub alpha: Option<i32>,
    /// The layer's node as the moves and scales left it.
    pub node: LayerNode,
}

/// The node of a remaster layer: its two axes and its place, both −2.5 times the picture's pixels (658350, 658570).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerNode {
    axes: [f32; 2],
    /// From where the file has it.
    place: [f32; 2],
}

/// The size of a picture's pixel in the layers' nodes.
const LAYER_PIXEL: f32 = 2.5;

impl Default for LayerNode {
    fn default() -> Self {
        LayerNode { axes: [-LAYER_PIXEL; 2], place: [0.0; 2] }
    }
}

impl LayerNode {
    /// graphicChange2DLayerPos (658350): moved by picture pixels at the scale it has.
    fn shift(&mut self, by: [i32; 2]) {
        for ((place, axis), by) in self.place.iter_mut().zip(self.axes).zip(by) {
            *place += by as f32 * axis;
        }
    }

    /// graphicChange2DLayerScale (658570): a new scale about the middle of the layer's size.
    fn set_scale(&mut self, size: [i32; 2], scale: [f32; 2]) {
        for (k, axis) in self.axes.iter_mut().enumerate() {
            self.place[k] += size[k] as f32 * (*axis + scale[k] * LAYER_PIXEL) * 0.5;
            *axis = -scale[k] * LAYER_PIXEL;
        }
    }

    /// The scale and the shift in the picture's pixels.
    pub fn pixels(&self) -> ([f32; 2], [f32; 2]) {
        (self.axes.map(|a| a / -LAYER_PIXEL), self.place.map(|p| p / -LAYER_PIXEL))
    }
}

impl Default for Layer2d {
    fn default() -> Self {
        Layer2d {
            hidden: false,
            material_visible: true,
            auto: true,
            frame: None,
            alpha: None,
            node: LayerNode::default(),
        }
    }
}

/// The background: its scenes (none when the map has no stream), the current one and the remaster's layers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PreBg {
    /// The main record exists (its first word).
    pub main: bool,
    pub scenes: Vec<Scene>,
    pub current: usize,
    pub remaster: Vec<Layer2d>,
    /// What the remaster's layers of the scenes not shown were last told (its layers are named by their scene).
    others: std::collections::BTreeMap<usize, Vec<Layer2d>>,
    /// The last switch of all the remaster's layers hid them.
    pub all_hidden: bool,
    /// The map's name (its folder, e.g. `genk12`) for the per-map cases.
    pub map: String,
}

/// A chunk stream reader (rcdt parse: a cursor that copies and skips).
struct Parse<'a> {
    d: &'a [u8],
    at: usize,
}

impl Parse<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.d.get(self.at..self.at + n)?;
        self.at += n;
        Some(s)
    }
    fn skip(&mut self, n: usize) {
        self.at += n;
    }
    fn i32(&mut self) -> Option<i32> {
        self.take(4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

const TAGS: [&[u8; 4]; 13] = [
    b"YNDT", b"YNPR", b"YNSC", b"YNTX", b"YNTM", b"YNSM", b"YNST", b"YNSP", b"YNTT", b"YNSE", b"YNFT",
    b"YNGM", b"YNED",
];

/// A map's texture transfer (its background object 0x20006, a `YNFT` chunk): the picture's size and its frames. The
/// PS2 sends a frame to the texture's page; the remaster shows the file `trxtex_<frame>_<width>_<height>` instead,
/// and only for the seas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureTransfer {
    pub size: [i16; 2],
    pub frames: i32,
}

/// The texture transfers of a map's package, in their order (921c60 takes them by it).
pub fn texture_transfers(vpa: &[u8]) -> Vec<TextureTransfer> {
    let mut out = Vec::new();
    if !vpa.starts_with(b"MAP1") {
        return out;
    }
    let word = |at: usize| {
        let b = vpa.get(at..at + 4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    for start in [0x10, 0x40, 0x3c].into_iter().filter_map(word).filter(|&at| at != 0) {
        let mut at = start as usize + 0x10;
        if vpa.get(start as usize..start as usize + 4) != Some(&TAGS[0][..]) {
            continue;
        }
        while let (Some(tag), Some(size)) = (vpa.get(at..at + 4), word(at + 4)) {
            if tag == TAGS[12] || !TAGS.iter().any(|t| &t[..] == tag) {
                break;
            }
            let body = at + 0x10;
            // (The size; 0xc skipped; the picture's transfer 92b710: three pairs, its frames, a frame's bytes.)
            if tag == TAGS[10]
                && let (Some(size), Some(frames)) = (word(body), word(body + 0x28))
            {
                out.push(TextureTransfer { size: [size as i16, (size >> 16) as i16], frames: frames as i32 });
            }
            at = body + size as usize * 0x10;
        }
    }
    out
}

impl PreBg {
    pub fn scene(&self) -> Option<&Scene> {
        self.main.then(|| self.scenes.get(self.current)).flatten()
    }

    /// The scene shown (rcbgGuideSetModel 9217e0: record +8, 639d90 → 6587d0, 642d90): false when there is none of
    /// that number. The remaster links every layer of the new scene in again, whatever hid it.
    pub fn switch_scene(&mut self, scene: usize) -> bool {
        if !self.main || scene >= self.scenes.len() {
            return false;
        }
        if scene != self.current {
            let before =
                std::mem::replace(&mut self.remaster, self.others.remove(&scene).unwrap_or_default());
            self.others.insert(self.current, before);
            self.current = scene;
        }
        for l in &mut self.remaster {
            l.hidden = false;
        }
        self.all_hidden = false;
        true
    }

    pub(crate) fn scene_mut(&mut self) -> Option<&mut Scene> {
        if !self.main {
            return None;
        }
        self.scenes.get_mut(self.current)
    }

    /// The current scene's layer `i` when `i` is below its count.
    fn layer(&mut self, i: i32) -> Option<&mut Layer> {
        let s = self.scene_mut()?;
        if i >= s.count() {
            return None;
        }
        s.layers.get_mut(usize::try_from(i).ok()?)
    }

    pub fn count(&self) -> i32 {
        self.scene().map_or(0, Scene::count)
    }

    /// The current scene's layer `i`'s first word (91a770): 0 past the layers.
    pub fn layer_flags(&self, i: i32) -> u32 {
        let Some(s) = self.scene() else { return 0 };
        if i >= s.count() {
            return 0;
        }
        usize::try_from(i).ok().and_then(|i| s.layers.get(i)).map_or(0, |l| l.u32(0))
    }

    /// The film mode's switch of the remaster's layer `i` (graphic2DHideLayer / ShowLayer with the layer's
    /// material visibility: 638f30 / 638f60 and 644120).
    pub fn film_layer(&mut self, i: i32, shown: bool) {
        if let Some(r) = self.layer2d(i) {
            r.hidden = !shown;
            r.material_visible = shown;
        }
    }

    /// A background of one scene whose layers have these first words (tests).
    #[cfg(test)]
    pub fn with_layer_flags(flags: &[u32]) -> PreBg {
        let layers = flags
            .iter()
            .map(|&f| {
                let mut l = Layer::new();
                l.set_u32(0, f);
                l
            })
            .collect();
        PreBg { main: true, scenes: vec![Scene::with_layers(layers)], ..PreBg::default() }
    }

    fn layer2d(&mut self, i: i32) -> Option<&mut Layer2d> {
        let i = usize::try_from(i).ok()?;
        if self.remaster.len() <= i {
            let d = Layer2d { hidden: self.all_hidden, ..Layer2d::default() };
            self.remaster.resize(i + 1, d);
        }
        self.remaster.get_mut(i)
    }

    /// The streams of a `MAP1` package (map load: +0x10, then +0x40 and +0x3c).
    pub fn from_map_package(vpa: &[u8], map: &str) -> PreBg {
        let mut p = PreBg { map: map.to_owned(), ..PreBg::default() };
        let u32_at = |at: usize| vpa.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if !vpa.starts_with(b"MAP1") {
            return p;
        }
        for off in [0x10, 0x40, 0x3c] {
            if let Some(o) = u32_at(off).filter(|&o| o != 0) {
                p.load(vpa, o as usize);
            }
        }
        p
    }

    /// The background load: one chunk stream.
    fn load(&mut self, d: &[u8], at: usize) {
        let tag = |at: usize| d.get(at..at + 4).and_then(|t| TAGS.iter().position(|k| &k[..] == t));
        if tag(at) != Some(0) {
            return;
        }
        let mut at = at + 0x10;
        let mut next_scene = 0usize;
        loop {
            let Some(size) =
                d.get(at + 4..at + 8).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            else {
                return;
            };
            let body = at + 0x10;
            let mut r = Parse { d, at: body };
            match tag(at) {
                Some(1) => {
                    // A new main record and its scenes.
                    let n = r.i32().unwrap_or(0).max(0) as usize;
                    self.main = true;
                    self.scenes = (0..n).map(|_| Scene::new()).collect();
                    self.current = 0;
                    next_scene = 0;
                }
                Some(2) => {
                    if let Some(s) = self.scenes.get_mut(next_scene) {
                        load_layers(s, &mut r);
                    }
                    next_scene += 1;
                }
                Some(11) => {
                    // A guide map page: the load makes a main record with one scene when there is none.
                    if !self.main {
                        self.main = true;
                        self.scenes = vec![Scene::new()];
                        self.current = 0;
                    }
                    let k = d.get(at + 10..at + 12).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) as usize;
                    let model =
                        d.get(body..body + size * 0x10).and_then(super::guide_map::model::Model::read);
                    if model.is_none() {
                        log::error!("GAP: a guide map page of {} did not read", self.map);
                    }
                    if let Some(s) = self.scenes.get_mut(k) {
                        let n = s.i16(0x18);
                        s.set_i16(0x18, n.wrapping_add(1));
                        s.guide_pages.push(model.map(std::sync::Arc::new));
                    }
                }
                Some(12) => return,
                // 5/6 scene values, 8/10 effect models, the rest skipped (unknown tags report an error first).
                _ => {}
            }
            at = body + size * 0x10;
        }
    }

    /// The current scene's own camera, when it has one.
    pub fn camera(&self) -> Option<SceneCamera> {
        let s = self.scene()?;
        let fov = s.f32(0xa8);
        let units = s.f32(0xf4);
        let v = |at: usize, k: f32| std::array::from_fn(|i| s.f32(at + i * 4) * k);
        (fov != 0.0).then(|| SceneCamera { eye: v(0x68, units), at: v(0x78, units), up: v(0x88, 1.0), fov })
    }

    /// What the engine's camera takes of the current scene's camera: its view (`screen` gives the first screen slot's
    /// projection values) and the screen's offset.
    pub fn engine_view(&self, screen: impl Fn(u32) -> f32) -> Option<(SceneView, [f32; 2])> {
        let s = self.scene()?;
        let fov = s.f32(0xa8);
        if fov == 0.0 {
            return None;
        }
        let v4 = |at: usize, k: f32| -> [f32; 4] { std::array::from_fn(|i| s.f32(at + i * 4) * k) };
        let offset = [s.f32(0xb8), s.i32(0x64) as f32 + s.f32(0xbc)];
        let tan = (f64::from(fov) * 0.5 * 0.017_453_292_384_743_69).tan() as f32;
        let distance = screen(0x1c);
        let sx = 512.0 / (tan * distance * 2.0);
        let sy = (f64::from(sx) * 1.166_666_626_930_236_8) as f32;
        let middle = [screen(0x20) + offset[0], screen(0x24) + offset[1]];
        // (A scene with layers in the PS2's own memory has deeper planes.)
        let planes = match s.u32(0xfc) {
            0 => [screen(8), screen(0xc)],
            _ => [screen(8) * 10.0, screen(0xc) * 65536.0 * 2.0],
        };
        use crate::event_camera::view::{projection, view_matrix};
        let units = s.f32(0xf4);
        let view = SceneView {
            focus: v4(0x78, 1.0),
            eye: v4(0x68, 1.0),
            distance: 256.0 / tan + 256.0,
            view: view_matrix(v4(0x68, units), v4(0x78, units), v4(0x88, 1.0), s.f32(0xac)),
            screen: projection(distance, [sx, sy], middle, [screen(0), screen(4)], planes),
        };
        Some((view, offset))
    }

    /// The scene step (once a frame after the scripts): the current scene's shakes and layers.
    pub fn frame(
        &mut self,
        rand: &mut super::face::CrtRand,
        sine: &[f32],
        map_id: u32,
        language: Option<u32>,
    ) {
        if !self.main {
            return;
        }
        let map = self.map.clone();
        let Some(s) = self.scenes.get_mut(self.current) else { return };
        shake(s, rand, sine);
        roll(s, sine);
        // The layers.
        let n = usize::try_from(s.count()).unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..n {
            out.push((i, Op::Auto(false)));
        }
        for (i, l) in s.layers.iter_mut().enumerate().take(n) {
            if let Some(e) = l.animate() {
                l.texture_frame = l.texture_frame.map(|_| u32::from(e[0]));
                l.set_i16(0xb0 + 8, i16::from(e[0]));
            }
            l.cycle_palette();
            if let Some(sc) = l.moves() {
                out.push((i, Op::Scale(sc)));
            }
            let auto_on = match i {
                2 => {
                    if map.contains("genk12") {
                        l.set_u32(0xa4, 0x80);
                    }
                    map.contains("genk05")
                }
                3 => map.contains("genk12"),
                _ => false,
            };
            if auto_on {
                out.push((i, Op::Auto(true)));
            } else {
                if i == 0xd && map_id == 0xcbc && language == Some(9) {
                    l.texture_frame = l.texture_frame.map(|_| 1);
                }
                if let Some(f) = l.texture_frame {
                    out.push((i, Op::Frame(f)));
                }
            }
            if l.hidden() {
                out.push((i, Op::Hide));
            }
        }
        for r in &mut self.remaster {
            r.frame = None;
        }
        for (i, op) in out {
            self.apply(i as i32, op);
        }
    }

    /// The nodes a move or a scale of layer `i` reaches: every node whose name has `layer<i>` in it, so those of all the
    /// scenes, and layers 10 to 19 with layer 1.
    fn each_node(&mut self, i: i32, f: impl Fn(&mut LayerNode)) {
        if self.layer2d(i).is_none() {
            return;
        }
        let name = i.to_string();
        for scene in 0..self.scenes.len().max(1) {
            let count = self.scenes.get(scene).map_or(0, |s| s.layers.len());
            let hidden = self.all_hidden;
            let layers = if scene == self.current {
                &mut self.remaster
            } else {
                self.others.entry(scene).or_default()
            };
            if layers.len() < count {
                layers.resize(count, Layer2d { hidden, ..Layer2d::default() });
            }
            for (_, l) in layers.iter_mut().enumerate().filter(|(k, _)| k.to_string().starts_with(&name)) {
                f(&mut l.node);
            }
        }
    }

    fn apply(&mut self, i: i32, op: Op) {
        if let Op::Scale((w, h, x, y)) = op {
            self.each_node(i, |n| n.set_scale([w, h], [x, y]));
            return;
        }
        let Some(r) = self.layer2d(i) else { return };
        match op {
            Op::Scale(_) => {}
            Op::Auto(on) => r.auto = on,
            Op::Frame(f) => {
                r.auto = false;
                r.frame = Some(f);
            }
            Op::Hide => {
                r.hidden = true;
                r.material_visible = false;
            }
            Op::Show => {
                r.hidden = false;
                r.material_visible = true;
            }
        }
    }

    /// Layer 0's flag, then all of the remaster's 2D layers the other way.
    pub(crate) fn layer0(&mut self, on: bool) {
        let Some(l) = self.scene_mut().and_then(|s| s.layers.first_mut()) else { return };
        let f = l.u32(0);
        l.set_u32(0, if on { f & !1 } else { f | 1 });
        self.all_hidden = on;
        for r in &mut self.remaster {
            r.hidden = on;
        }
    }

    /// Hidden; 800f: shown. The remaster's range is the layer count, 0x1c
    /// in scenes 0x15b and 0xd4.
    fn display(&mut self, i: i32, on: bool, scene: Option<u16>) {
        let mut range = self.count();
        if let Some(l) = self.layer(i) {
            let f = l.u32(0);
            l.set_u32(0, if on { f & !1 } else { f | 1 });
        }
        if matches!(scene, Some(0x15b | 0xd4)) {
            range = 0x1c;
        }
        if i < range {
            self.apply(i, if on { Op::Show } else { Op::Hide });
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Op {
    Auto(bool),
    Frame(u32),
    Hide,
    Show,
    Scale((i32, i32, f32, f32)),
}

/// The layer load: the layers, the camera values and the load flags.
fn load_layers(s: &mut Scene, r: &mut Parse<'_>) {
    let n = r.i32().unwrap_or(0);
    s.set_i32(4, n);
    r.skip(0xc);
    s.layers.clear();
    for _ in 0..n.max(0) {
        let mut l = Layer::new();
        if let Some(raw) = r.take(0x90) {
            l.b[..0x90].copy_from_slice(raw);
        }
        let frames = r.i32().unwrap_or(0);
        r.skip(0xc);
        if frames > 0 {
            l.set_i32(0x98, frames);
            l.frames = (0..frames).map(|_| r.take(4).map_or([0; 4], |b| [b[0], b[1], b[2], b[3]])).collect();
            if frames & 3 != 0 {
                r.skip((0x10 - (frames & 3) * 4) as usize);
            }
            // The texture (frame −1), its header and image.
            l.texture_frame = Some(u32::MAX);
            texture(r);
        }
        if let Some(b) = r.take(2) {
            l.b[0xba] = b[0];
            l.b[0xbb] = b[1];
        }
        r.skip(0xe);
        texture(r);
        // The centres.
        let w = (f64::from(l.i32(4) as f32) * 0.5) as f32;
        let h = (f64::from(l.i32(8) as f32) * 0.5) as f32;
        for a in [0x68, 0x64, 0x4c] {
            l.set_f32(a, w);
        }
        for a in [0x70, 0x6c, 0x50] {
            l.set_f32(a, h);
        }
        s.layers.push(l);
    }
    for (a, n) in [(0x68, 0x10), (0x78, 0x10), (0x88, 0x10), (0xa8, 4), (0x64, 4)] {
        if let Some(b) = r.take(n) {
            s.b[a..a + n].copy_from_slice(b);
        }
    }
    // The load flags, then the memory places of the layers with bit 4.
    if s.layers.iter().any(|l| l.i32(8) > 0x1bf) {
        s.set_u32(0xf8, 1);
    }
    if s.layers.iter().any(|l| l.u32(0) & 0x10 != 0) {
        s.set_u32(0xfc, 1);
    }
    place(s);
}

/// A texture's header (three 8-byte words, width, height) and its image; the width.
fn texture(r: &mut Parse<'_>) -> u32 {
    r.skip(0x18);
    let w = r.i32().unwrap_or(0);
    let h = r.i32().unwrap_or(0);
    r.skip(w.wrapping_mul(h).max(0) as usize);
    w as u32
}

/// Where the bit-4 layers' textures go (+0x34 image, +0x36 palette, in 64-byte units).
fn place(s: &mut Scene) {
    let mut total: i32 = 0;
    let mut half = false;
    for l in s.layers.iter_mut() {
        if l.u32(0) & 0x10 != 0 {
            l.set_i16(0x34, (total.wrapping_add(total >> 31 & 0x3f) >> 6) as i16);
            let mut size =
                (l.i32(4).wrapping_add(0x7f) & !0x7f).wrapping_mul(l.i32(8).wrapping_add(0x3f) & !0x3f);
            if half {
                size = size.wrapping_add(size >> 31 & 3) >> 2;
            }
            total = total.wrapping_add(size);
            if !half && total > 0x67fff {
                half = true;
                l.b[0x34] = 0;
                l.b[0x35] = 0x2f;
                total = 0xbc000;
            }
        }
    }
    if !half {
        total = 0xbc000;
    }
    for l in s.layers.iter_mut() {
        if l.u32(0) & 0x10 != 0 {
            l.set_i16(0x36, (total.wrapping_add(total >> 31 & 0x3f) >> 6) as i16);
            total = total.wrapping_add(0x100);
            l.texture_frame = l.texture_frame.map(|_| 0);
            l.set_i16(0xb0 + 8, 0);
        }
    }
}

/// x87 `__ftol2`: truncation toward zero, the low 32 bits.
fn ftol(x: f64) -> i32 {
    if x.is_finite() && x.abs() < 9.2e18 { (x.trunc() as i64) as i32 } else { 0 }
}

/// The screen shake (+0xc0 mode: odd → +0xb8, even → +0xbc; modes 3–4 fade over +0xc8 frames).
fn shake(s: &mut Scene, rand: &mut super::face::CrtRand, sine: &[f32]) {
    let mode = s.i32(0xc0);
    if mode == 0 {
        return;
    }
    let tau = f64::from_bits(0x4019_21fb_6000_0000);
    let k = ftol(f64::from(s.f32(0xd4)) * -65536.0 / tau);
    let mut v = sine.get(((0x4000 - k) >> 4 & 0xfff) as usize).copied().unwrap_or(0.0);
    let total = s.i32(0xc8);
    if (mode - 1) / 2 == 1 && total > 0 {
        let left = s.i32(0xd8);
        v = (f64::from(total.wrapping_sub(left) as f32) / f64::from(total as f32) * f64::from(v)) as f32;
    }
    let base = s.i32(0xcc);
    let r = if s.i32(0xd0) > 0 { rand.rand() % s.i32(0xd0) + base } else { base };
    let off = (f64::from(r as f32) * f64::from(v)) as f32;
    s.set_f32(if mode & 1 != 0 { 0xb8 } else { 0xbc }, off);
    let n = s.i32(0xd8).wrapping_add(1);
    s.set_i32(0xd8, n);
    s.set_f32(0xd4, (f64::from(s.f32(0xc4)) + f64::from(s.f32(0xd4))) as f32);
    if total > 0 && total <= n {
        s.set_u32(0xbc, 0);
        s.set_u32(0xb8, 0);
        s.set_u32(0xc0, 0);
    }
}

/// The roll shake (+0xdc mode; mode 2 fades over +0xe4 frames) into +0xac.
fn roll(s: &mut Scene, sine: &[f32]) {
    let mode = s.i32(0xdc);
    if mode == 0 {
        return;
    }
    let tau = f64::from_bits(0x4019_21fb_6000_0000);
    let k = ftol(f64::from(s.f32(0xec)) * 65536.0 / tau);
    let mut v = sine.get((k >> 4 & 0xfff) as usize).copied().unwrap_or(0.0);
    let total = s.i32(0xe4);
    if mode == 2 && total > 0 {
        v = (f64::from(total.wrapping_sub(s.i32(0xf0)) as f32) / f64::from(total as f32) * f64::from(v))
            as f32;
    }
    let n = s.i32(0xf0).wrapping_add(1);
    s.set_i32(0xf0, n);
    s.set_f32(0xac, (f64::from(s.f32(0xe8)) * f64::from(v)) as f32);
    s.set_f32(0xec, (f64::from(s.f32(0xe0)) + f64::from(s.f32(0xec))) as f32);
    if total > 0 && total <= n {
        s.set_u32(0xac, 0);
        s.set_u32(0xdc, 0);
    }
}

/// MenuManager's localized title layers: map id, then the layer per language type 0–5, 9, 10.
const LOCALIZED: [(u32, [i32; 9]); 2] =
    [(0xcbc, [0, 0xd, 7, 0xb, 9, 5, 0xd, 3, 0xd]), (0x199f, [2, 0, 6, 8, 7, 5, 2, 2, 8])];

/// GetLocMenuPageLayer: the layer of map `map` for language type `lang`, −1 when it has none.
fn localized_layer(lang: Option<u32>, map: u32) -> i32 {
    let Some(lang) = lang else { return -1 };
    let Some((_, t)) = LOCALIZED.iter().find(|(m, _)| *m == map) else { return -1 };
    match lang {
        0..=5 => t[lang as usize],
        9 | 10 => t[lang as usize - 3],
        _ => -1,
    }
}

pub fn register(n: &mut Natives<FieldState>) {
    // 8010(i): the layer hidden (+0 |= 1) and the remaster's layer hidden; 800f(i): shown (its localized layer on
    // the title maps). Both return 1.
    n.register(
        0x8010,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            g.pre_bg.display(i, false, g.scene);
            Value::Int(1)
        }),
    );
    n.register(
        0x800F,
        Native::result(|g, c| {
            let mut i = c.stack.pop_int();
            let l = localized_layer(g.language_type, g.map_id);
            if l != -1 {
                i = l;
            }
            g.pre_bg.display(i, true, g.scene);
            Value::Int(1)
        }),
    );
    // 802c: layer 0 hidden (+0 |= 1), then every remaster 2D layer shown; 802d: layer 0 shown, then
    // every remaster 2D layer hidden. Both return 1.
    n.register(
        0x802C,
        Native::result(|g, _| {
            g.pre_bg.layer0(false);
            Value::Int(1)
        }),
    );
    n.register(
        0x802D,
        Native::result(|g, _| {
            g.pre_bg.layer0(true);
            Value::Int(1)
        }),
    );
    // Animation switches of layer i (return 1): 801e paused, 801f running, 8020 backwards, 8021 forwards; 8022(i,
    // mode) the end mode (+0x90 bits 8–11 = mode, unmasked); 801d(i, frame); 802f(i) the last frame; 802e(i, v)
    // the speed.
    fn flags(g: &mut FieldState, i: i32, f: impl Fn(u32) -> u32) {
        if let Some(l) = g.pre_bg.layer(i) {
            let v = l.u32(0x90);
            l.set_u32(0x90, f(v));
        }
    }
    n.register(
        0x801E,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            flags(g, i, |v| v | 1);
            Value::Int(1)
        }),
    );
    n.register(
        0x801F,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            flags(g, i, |v| v & !1);
            Value::Int(1)
        }),
    );
    n.register(
        0x8020,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            flags(g, i, |v| v | 2);
            Value::Int(1)
        }),
    );
    n.register(
        0x8021,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            flags(g, i, |v| v & !2);
            Value::Int(1)
        }),
    );
    n.register(
        0x8022,
        Native::result(|g, c| {
            let mode = c.stack.pop_int() as u32;
            let i = c.stack.pop_int();
            flags(g, i, |v| v & 0xffff_f0ff | mode);
            Value::Int(1)
        }),
    );
    n.register(
        0x801D,
        Native::result(|g, c| {
            let f = c.stack.pop_int();
            let i = c.stack.pop_int();
            if let Some(l) = g.pre_bg.layer(i) {
                l.set_i16(0x96, f as i16);
            }
            Value::Int(1)
        }),
    );
    n.register(
        0x802F,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            if let Some(l) = g.pre_bg.layer(i) {
                let last = l.i16(0x98).wrapping_sub(1);
                l.set_i16(0x96, last);
            }
            Value::Int(1)
        }),
    );
    n.register(
        0x802E,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let i = c.stack.pop_int();
            if let Some(l) = g.pre_bg.layer(i) {
                l.set_i32(0xa4, v);
            }
            Value::Int(1)
        }),
    );
    // 805d: every map effect's state 0, then every layer's frame 0; returns 1.
    n.register(
        0x805D,
        Native::result(|g, _| {
            g.map_effects.0.iter_mut().for_each(|e| e.state = 0);
            for i in 0..g.pre_bg.count() {
                if let Some(l) = g.pre_bg.layer(i) {
                    l.set_i16(0x96, 0);
                }
            }
            Value::Int(1)
        }),
    );
    // 8011(i, x, y): the layer's place (+0xc, +0x10); the remaster's layer moves by the difference. Layer 0x1a of
    // event 0x17e: y one less on the 0th row of 18 from 0x54, one more on the 14th.
    n.register(
        0x8011,
        Native::result(|g, c| {
            let mut y = c.stack.pop_int();
            let x = c.stack.pop_int();
            let i = c.stack.pop_int();
            let scene = g.scene;
            if let Some(l) = g.pre_bg.layer(i) {
                if i == 0x1a && scene == Some(0x17e) {
                    let d = y.wrapping_sub(0x54);
                    let s = d >> 31;
                    let row = d / 0x12 + s;
                    if row == s {
                        y -= 1;
                    } else if row - s == 0xe {
                        y += 1;
                    }
                }
                let moved = [x.wrapping_sub(l.i32(0xc)), y.wrapping_sub(l.i32(0x10))];
                l.set_i32(0x10, y);
                l.set_i32(0xc, x);
                g.pre_bg.each_node(i, |n| n.shift(moved));
            }
            Value::Int(1)
        }),
    );
    // 8014(i, v): layer +0x14 = v (a float); returns 1.
    n.register(
        0x8014,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            let i = c.stack.pop_int();
            if let Some(l) = g.pre_bg.layer(i) {
                l.set_f32(0x14, v);
            }
            Value::Int(1)
        }),
    );
    // 8030(i, a): the remaster's layer alpha and the layer's colour alpha byte (+0x43); returns 1.
    n.register(
        0x8030,
        Native::result(|g, c| {
            let a = c.stack.pop_int();
            let i = c.stack.pop_int();
            if let Some(l) = g.pre_bg.layer(i) {
                l.b[0x43] = a as u8;
                if let Some(r) = g.pre_bg.layer2d(i) {
                    r.alpha = Some(a);
                }
            }
            Value::Int(1)
        }),
    );
    // 804f(i, scale, frames): the scale for both axes: a scale move from the current scale over
    // `frames` frames (scale 0 keeps the current one); returns 1.
    n.register(
        0x804F,
        Native::result(|g, c| {
            let frames = c.stack.pop_int();
            let v = c.stack.pop_float();
            let i = c.stack.pop_int();
            if let Some(l) = g.pre_bg.layer(i) {
                let (sx, sy) = (l.u32(0x44), l.u32(0x48));
                l.set_u32(0x54, sx);
                if v == 0.0 {
                    l.set_u32(0x58, sx);
                } else {
                    l.set_f32(0x58, v);
                }
                l.set_u32(0x5c, sy);
                if v == 0.0 {
                    l.set_u32(0x60, sy);
                } else {
                    l.set_f32(0x60, v);
                }
                l.set_i32(0x74, frames);
                l.set_i32(0x78, 0);
            }
            Value::Int(1)
        }),
    );
    // 8026(mode, step, frames, base, spread): the screen shake (+0xc0 …, +0xd4 and +0xd8 cleared); returns 1.
    n.register(
        0x8026,
        Native::result(|g, c| {
            let spread = c.stack.pop_int();
            let base = c.stack.pop_int();
            let frames = c.stack.pop_int();
            let step = c.stack.pop_float();
            let mode = c.stack.pop_int();
            if let Some(s) = g.pre_bg.scene_mut() {
                s.set_i32(0xc0, mode);
                s.set_f32(0xc4, step);
                s.set_i32(0xc8, frames);
                s.set_u32(0xd4, 0);
                s.set_i32(0xcc, base);
                s.set_i32(0xd0, spread);
                s.set_u32(0xd8, 0);
            }
            Value::Int(1)
        }),
    );
    // 806a(v): scene +0x104 = v; returns 1.
    n.register(
        0x806A,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            if let Some(s) = g.pre_bg.scene_mut() {
                s.set_i32(0x104, v);
            }
            Value::Int(1)
        }),
    );
    // 8006(page): the walk mesh page switch for the next frame (switch on, the page, no second page)
    // and the map-change record (room, page: save +6/+0xa = +4/+8, or +0xc6/+0xca when +0x2a is
    // set; +4 = the room (unchanged), +0x2a = 0, +8 = page). On map 0x159c at story 0x7e4, page 2 sets the background's alternate flag.
    // The wait is done at once.
    n.register(
        0x8006,
        Native {
            init: Some(|g, c| {
                let page = c.stack.pop_int();
                let save = &mut c.memory.global[0];
                let u16_at =
                    |s: &[u8], a: usize| s.get(a..a + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
                if g.map_id == 0x159c && u16_at(save, 0xbec) == 0x7e4 && page == 2 {
                    g.globals.bg_alternate = true;
                }
                g.page_switch = (1, page as i8, -1);
                if save.len() >= 0xcc {
                    let room = u16_at(save, 4);
                    let (p6, pa) = if save[0x2a] != 0 {
                        (u16_at(save, 0xc6), u16_at(save, 0xca))
                    } else {
                        (u16_at(save, 4), u16_at(save, 8))
                    };
                    save[6..8].copy_from_slice(&p6.to_le_bytes());
                    save[0xa..0xc].copy_from_slice(&pa.to_le_bytes());
                    save[4..6].copy_from_slice(&room.to_le_bytes());
                    save[0x2a] = 0;
                    save[8..0xa].copy_from_slice(&(page as u16).to_le_bytes());
                }
            }),
            wait: Some(|_, _| 1),
            result: None,
        },
    );
    // (8032 / 805e: the guide map's farthest camera distance and page, in guide_map.)
    // 8001(on) (91c5b0): map display bit 0x10 on or off, and 643df0(on ≠ 0): the remaster's sky instances
    // linked to their bounds or not (66e7b0); returns on.
    n.register(
        0x8001,
        Native::result(|g, c| {
            let on = c.stack.pop_int();
            if on != 0 {
                g.map_display |= 0x10;
            } else {
                g.map_display &= !0x10;
            }
            g.sky_off = on == 0;
            Value::Int(on)
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer_with(frames: &[[u8; 4]]) -> Layer {
        let mut l = Layer::new();
        l.frames = frames.to_vec();
        l.set_i32(0x98, frames.len() as i32);
        l.texture_frame = Some(u32::MAX);
        l
    }

    #[test]
    fn animation_holds_then_steps() {
        // Hold 1: each entry shows for two frames at speed 0x100.
        let mut l = layer_with(&[[5, 1, 0, 0], [6, 1, 0, 0]]);
        let seen: Vec<u8> = (0..5).map(|_| l.animate().unwrap()[0]).collect();
        assert_eq!(seen, [5, 5, 6, 6, 5]);
        // The end mode 0x100 stays on the last frame.
        let mut l = layer_with(&[[1, 0, 0, 0], [2, 0, 0, 0]]);
        l.set_u32(0x90, 0x100);
        let seen: Vec<u8> = (0..4).map(|_| l.animate().unwrap()[0]).collect();
        assert_eq!(seen, [1, 2, 2, 2]);
    }

    #[test]
    fn the_picture_follows_the_player() {
        assert_eq!(Bias::of_player(0.0), 0.295);
        assert_eq!(Bias::of_player(-1.0), 0.035);
        assert!((Bias::of_player(-0.5) - 0.125).abs() < 1e-6);
        assert_eq!(bias(0x1234, "znkd13", 0, 1, 0, false, false), Bias::Player);
        assert_eq!(bias(0x1234, "znkd12", 0, 1, 0, false, false), Bias::Fixed(0.035));
        assert_eq!(bias(0x1234, "znkd12", 1, 1, 0, false, false), Bias::Player);
        assert_eq!(bias(0x11ee, "x", 1, 1, 0x1c7, true, false), Bias::Fixed(0.285));
        assert_eq!(bias(0x11ee, "x", 1, 1, 0x1c7, false, false), Bias::Player);
        assert_eq!(bias(0x159c, "x", 1, 1, 0x7e4, false, true), Bias::Fixed(0.035));
        assert_eq!(bias(0x159c, "x", 1, 1, 0x7e5, false, true), Bias::Player);
        assert!(cropped(0x1234, false) && !cropped(0x1234, true) && cropped(0x2470, true));
    }

    #[test]
    fn scene_cameras_lens() {
        // 50 degrees, for the 4:3 frame.
        let c = SceneCamera { eye: [0.0; 3], at: [0.0; 3], up: [0.0; 3], fov: 50.0 };
        assert!((c.fov_y() - 2.0 * (0.75f32 * 25f32.to_radians().tan()).atan()).abs() < 1e-6);
    }

    #[test]
    fn localized_title_layers() {
        assert_eq!(localized_layer(Some(1), 0xcbc), 0xd);
        assert_eq!(localized_layer(Some(10), 0x199f), 2);
        assert_eq!(localized_layer(Some(7), 0xcbc), -1);
        assert_eq!(localized_layer(Some(1), 5), -1);
    }

    /// A scale keeps the layer's middle where it was, and a move after it counts in scaled pixels.
    #[test]
    fn layer_nodes_scale_about_their_middle() {
        let mut n = LayerNode::default();
        n.set_scale([512, 448], [6.0, 6.0]);
        let ([sx, sy], [mx, my]) = n.pixels();
        assert_eq!([256.0 * sx + mx, 224.0 * sy + my], [256.0, 224.0]);
        n.shift([1, 2]);
        assert_eq!(n.pixels(), ([6.0, 6.0], [mx + 6.0, my + 12.0]));
        n.set_scale([512, 448], [1.0, 1.0]);
        assert_eq!(n.pixels(), ([1.0, 1.0], [6.0, 12.0]));
    }

    /// The texture transfers read from the seas' maps against the pictures the game has for them.
    #[test]
    fn the_seas_have_their_transfers() {
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&install).unwrap();
        for map in ["bsil00", "bsil01", "bsil03", "slik11", "bltz02", "lchb08", "swin02", "znkd06", "bjyt00"]
        {
            let place = &map[..4];
            let package = format!("ffx_ps2/ffx/master/jppc/map/{place}/{map}/bin/mapout.vpa");
            let transfers = crate::field::pre_bg::texture_transfers(&vfs.read(&package).unwrap());
            assert!(!transfers.is_empty(), "{map}");
            let folder = format!("ffx_data/gamedata/ps3data/map/{place}/{map}/fp/tex");
            let lookup = crate::ppp::textures::Lookup {
                map: crate::ppp::textures::read_list(&vfs, &folder).into(),
                ..Default::default()
            };
            let [w, h] = transfers[0].size;
            let found = |frame: i32| lookup.map_file(&format!("trxtex_{frame}_{w}_{h}")).is_some();
            assert!((0..transfers[0].frames).all(found), "{map}: {transfers:?}");
            assert!(!found(transfers[0].frames), "{map}: {transfers:?}");
        }
    }
}
