//! The fog natives over the two fog states the original keeps: the PS2 fog block (colour bytes, limit, near,
//! far; the background colour bytes; a distance scale that every field frame sets to 10.0; a colour transform of
//! multipliers and offsets applied while the display flags' bit 2 is set) and the remaster's scene context (one
//! object for the whole game, the application's +0x50: fog colour, near, far, curve, limit, background).
//!
//! The PS2 block is filled from the map object data's chunk 4 at map load (body +0 background bytes, +0xc colour
//! bytes, +0x10 limit, +0x14 near, +0x18 far). The scene context is filled from the map's `GlobalCamera` at the
//! map's set-up (fieldMapInitialize: 66ee70 the fog, the background from the camera's +0xf4) and written by the
//! remaster's fog setters; the fog manager (Phyre::FogEffectManager, 6e32c0) copies it at each of those, and
//! its copy is what the shaders take ([`HdScene::shown`]).

use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::{NativeCall, Value};

use super::FieldState;

/// The PS2 fog block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PsFog {
    pub rgba: [u8; 4],
    pub limit: f32,
    pub near: f32,
    pub far: f32,
    pub back: [u8; 4],
    /// The distance scale (32.0 at boot; each field frame sets 10.0, on x, y and z).
    pub scale: f32,
    /// The map centre (chunk 4 body +0x30; MsGetMapCenter gives it times the scale on x, y and z, and w by the
    /// fourth scale word, which nothing sets: 0).
    pub centre: [f32; 4],
}

impl Default for PsFog {
    fn default() -> Self {
        PsFog { rgba: [0; 4], limit: 0.0, near: 0.0, far: 0.0, back: [0; 4], scale: 10.0, centre: [0.0; 4] }
    }
}

impl PsFog {
    /// From a `mapout.vpa`: the map object data (MAP1 +0x14, magic 0x214365), chunk 4.
    pub fn from_map_package(vpa: &[u8]) -> Option<PsFog> {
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
                let b = |o: usize| -> Option<[u8; 4]> {
                    vpa.get(d + o..d + o + 4).map(|x| [x[0], x[1], x[2], x[3]])
                };
                return Some(PsFog {
                    back: b(0)?,
                    rgba: b(0xc)?,
                    limit: f32_at(d + 0x10)?,
                    near: f32_at(d + 0x14)?,
                    far: f32_at(d + 0x18)?,
                    centre: [f32_at(d + 0x30)?, f32_at(d + 0x34)?, f32_at(d + 0x38)?, f32_at(d + 0x3c)?],
                    ..PsFog::default()
                });
            }
            if size == 0 {
                return None;
            }
            at += 0x40 + size;
        }
        None
    }

    /// MsGetMapCenter: the centre times the scale (x, y, z; w times 0).
    pub fn map_centre(&self) -> [f32; 4] {
        let c = self.centre;
        [c[0] * self.scale, c[1] * self.scale, c[2] * self.scale, c[3] * 0.0]
    }

    /// The distance factor (scale · 0.03125 · 32).
    fn factor(&self) -> f64 {
        f64::from(self.scale) * 0.03125 * 32.0
    }

    /// Near, far and limit (near and far divided by the factor).
    fn set(&mut self, near: f32, far: f32, limit: f32) {
        let k = self.factor() as f32;
        self.far = (f64::from(far) / f64::from(k)) as f32;
        self.near = (f64::from(near) / f64::from(k)) as f32;
        self.limit = limit;
    }
}

/// The remaster's fog values: colour, distances, curve, and the limit as a share (0–1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HdFog {
    pub colour: [f32; 3],
    pub near: f32,
    pub far: f32,
    pub curve: f32,
    pub limit: f32,
}

/// What a map's `GlobalCamera` gives the scene context at the map's set-up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapScene {
    pub transformed_fog_colour: [f32; 3],
    /// The fog as the file stores it (its limit on the 0–255 scale).
    pub fog: HdFog,
    pub back: [f32; 3],
}

impl MapScene {
    pub fn from_settings(s: &aerugo_formats::mesh::SceneSettings) -> MapScene {
        MapScene {
            transformed_fog_colour: [s.ambient[1], s.ambient[2], s.ambient_w],
            fog: HdFog {
                colour: s.fog_color,
                near: s.fog_near,
                far: s.fog_far,
                curve: s.fog_curve,
                limit: s.fog_limit,
            },
            back: s.background,
        }
    }
}

/// The scene context's values the fog natives read and write (the application's +0x50 object, made once:
/// 61f810 → 620780), and the fog manager's copy of its fog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HdScene {
    /// What the fog getters take for the fog colour while the colour transform is on: the context's
    /// +0x0..+0x8, which fall one component into the ambient colour (its green, blue and w).
    pub transformed_fog_colour: [f32; 3],
    /// +0x10 fog colour, +0x20 near, +0x24 far, +0x28 curve, +0x2c limit.
    pub fog: HdFog,
    /// +0x30 background.
    pub back: [f32; 3],
    /// The fog manager's copy (its +0x10..+0x2c): what the shaders take.
    pub shown: HdFog,
}

impl Default for HdScene {
    fn default() -> HdScene {
        HdScene::new()
    }
}

/// The fog a map without a `GlobalCamera` sets (66ee70), and the fog manager's own at its start (6e34f0: the
/// same but for the colour).
const NO_CAMERA_FOG: HdFog =
    HdFog { colour: [0.28, 0.35, 0.6], near: 65536.0, far: 65537.0, curve: 1.0, limit: 1.0 };

impl HdScene {
    /// As the game's start makes them: the context (620780: fog colour 0.3, near 0x418745a2, far 0x44e324a4,
    /// curve 1, limit 0, no background) and the fog manager (6e34f0).
    pub fn new() -> HdScene {
        HdScene {
            transformed_fog_colour: [0.0; 3],
            fog: HdFog {
                colour: [0.3; 3],
                near: f32::from_bits(0x4187_45a2),
                far: f32::from_bits(0x44e3_24a4),
                curve: 1.0,
                limit: 0.0,
            },
            back: [0.0; 3],
            shown: HdFog { colour: [0.35; 3], ..NO_CAMERA_FOG },
        }
    }

    /// As the boot event leaves them for the events after it: its map has no `GlobalCamera`.
    pub fn past_the_boot_event() -> HdScene {
        let mut h = HdScene::new();
        h.map_setup(None);
        h
    }

    /// A map's set-up (fieldMapInitialize): with a `GlobalCamera` its background (+0xf4 → the context's +0x30)
    /// and its fog, the limit / 255 (66ee70); without one the fog of no camera. The fog manager copies the
    /// context (6e3b80).
    pub fn map_setup(&mut self, camera: Option<&MapScene>) {
        match camera {
            Some(c) => {
                self.transformed_fog_colour = c.transformed_fog_colour;
                self.back = c.back;
                self.fog = HdFog { limit: c.fog.limit / 255.0, ..c.fog };
            }
            None => self.fog = NO_CAMERA_FOG,
        }
        self.shown = self.fog;
    }

    /// 6e3480: the setters do nothing while the fog manager's copy is away from the context's fog (the sum of
    /// the squared differences of colour, near, far, curve and limit over 0.1) — from the game's start until
    /// the first map's set-up.
    fn held(&self) -> bool {
        let (a, b) = (&self.shown, &self.fog);
        let d = |x: f32, y: f32| (x - y) * (x - y);
        let sum = d(a.limit, b.limit)
            + d(a.curve, b.curve)
            + d(a.far, b.far)
            + d(a.near, b.near)
            + d(a.colour[2], b.colour[2])
            + d(a.colour[1], b.colour[1])
            + d(a.colour[0], b.colour[0]);
        sum > 0.1
    }

    /// One of the remaster's fog setters (graphicSetFogNear 6431e0, …Far 6431a0, …Limit 6431c0, …Color 643150,
    /// yiSetFogParam 643180 the curve): the context's value, then the fog manager's copy of it all.
    fn set(&mut self, change: impl FnOnce(&mut HdFog)) {
        if !self.held() {
            change(&mut self.fog);
            self.shown = self.fog;
            log::debug!("fog set: {:?}", self.shown);
        }
    }

    pub fn set_near(&mut self, v: f32) {
        self.set(|f| f.near = v);
    }

    pub fn set_far(&mut self, v: f32) {
        self.set(|f| f.far = v);
    }

    pub fn set_limit(&mut self, v: f32) {
        self.set(|f| f.limit = v);
    }

    pub fn set_curve(&mut self, v: f32) {
        self.set(|f| f.curve = v);
    }

    pub fn set_colour(&mut self, c: [f32; 3]) {
        self.set(|f| f.colour = c);
    }
}

/// x87 __ftol2 of a value (out of range: 0).
fn ftol(x: f64) -> i32 {
    if x.is_finite() && x.abs() < 9.2e18 { (x.trunc() as i64) as i32 } else { 0 }
}

/// (near, far, limit) — the PS2 block's, or the remaster's on event 0xe0.
fn values(g: &FieldState) -> (f32, f32, f32) {
    let f = &g.ps_fog;
    if g.scene == Some(0xe0) {
        let h = g.globals.hd_scene.fog;
        return (h.near, h.far, (f64::from(h.limit) * 255.0) as f32);
    }
    let k = f.factor();
    ((k * f64::from(f.near)) as f32, (f64::from(f.far) * k) as f32, f.limit)
}

/// The fog colour as the getters see it: alpha from the block (transformed with the display flags' bit 2), the
/// colour from the remaster's (+0x50 with the transform, else its fog colour) × 255.
pub(super) fn colour(g: &FieldState) -> [i32; 4] {
    let f = &g.ps_fog;
    let (mul, add) = (g.globals.colour_mul, g.globals.colour_add);
    let transform = g.map_display & 4 != 0;
    let a = if transform {
        ftol(f64::from(
            (f64::from(add[3]) + f64::from(mul[3]) * f64::from(f.rgba[3])).clamp(0.0, 255.0) as f32
        ))
    } else {
        i32::from(f.rgba[3])
    };
    let h = g.globals.hd_scene;
    let c = if transform { h.transformed_fog_colour } else { h.fog.colour };
    [ftol(f64::from(c[0]) * 255.0), ftol(f64::from(c[1]) * 255.0), ftol(f64::from(c[2]) * 255.0), a]
}

/// The background colour bytes (transformed with the display flags' bits 0 and 2).
pub(crate) fn back(g: &FieldState) -> [i32; 4] {
    let f = &g.ps_fog;
    let (mul, add) = (g.globals.colour_mul, g.globals.colour_add);
    if g.map_display & 1 == 0 || g.map_display & 4 == 0 {
        return f.back.map(i32::from);
    }
    std::array::from_fn(|i| {
        let v = (f64::from(mul[i]) * f64::from(f.back[i]) + f64::from(add[i])) as f32;
        ftol(f64::from(v.clamp(0.0, 255.0)))
    })
}

/// The PS2 block and, on event 0x140, the remaster's colour setter with the 0–255 values: the fog colour (alpha 0 from the natives).
pub(super) fn set_colour(g: &mut FieldState, c: [i32; 4]) {
    g.ps_fog.rgba = c.map(|v| v as u8);
    if g.scene == Some(0xe0) {
        g.globals.hd_scene.set_colour([c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]);
    }
    if g.scene == Some(0x140) {
        g.globals.hd_scene.set_colour([c[0] as f32, c[1] as f32, c[2] as f32]);
    }
}

/// One of the fog's distances or its limit, the other two as they read.
pub(super) fn set_near(g: &mut FieldState, v: f32) {
    let (_, far, limit) = values(g);
    if !skipped(g) {
        ps_set(g, v, far, limit);
        g.globals.hd_scene.set_near(v);
    }
}

pub(super) fn set_far(g: &mut FieldState, v: f32) {
    let (near, _, limit) = values(g);
    if !skipped(g) {
        ps_set(g, near, v, limit);
        g.globals.hd_scene.set_far(v);
    }
}

pub(super) fn set_limit(g: &mut FieldState, v: f32) {
    let (near, far, _) = values(g);
    if !skipped(g) {
        ps_set(g, near, far, v);
        g.globals.hd_scene.set_limit((f64::from(v) / 255.0) as f32);
    }
}

/// The three maps (by the remaster's map id) where 8038/803a/803c change nothing.
fn skipped(g: &FieldState) -> bool {
    matches!(g.map_id, 0xca2 | 0x1e38 | 0x699)
}

pub fn register(n: &mut Natives<FieldState>) {
    // 8037(near, far, limit): the PS2 block (on event 0xe0 also the remaster's near ×0.001, far ×0.001,
    // limit (1 − l/255)·0.4, curve 1); on event 0x140 the remaster's near, far, limit / 255 and curve 1. Returns 1.
    n.register(
        0x8037,
        Native::result(|g, c| {
            let limit = c.stack.pop_float();
            let far = c.stack.pop_float();
            let near = c.stack.pop_float();
            set_all(g, [near, far, limit]);
            Value::Int(1)
        }),
    );
    // 8038(near) / 803a(far) / 803c(limit): the PS2 block with the other two as they read, and the
    // remaster's value (limit / 255) — except on three maps. Return 1.
    n.register(
        0x8038,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            set_near(g, v);
            Value::Int(1)
        }),
    );
    n.register(
        0x803A,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            set_far(g, v);
            Value::Int(1)
        }),
    );
    n.register(
        0x803C,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            set_limit(g, v);
            Value::Int(1)
        }),
    );
    // 8039 / 803b / 803d: near, far, limit as the block gives them.
    n.register(0x8039, Native::result(|g, _| Value::Float(values(g).0)));
    n.register(0x803B, Native::result(|g, _| Value::Float(values(g).1)));
    n.register(0x803D, Native::result(|g, _| Value::Float(values(g).2)));
    // 803e(r, g, b): the fog colour (alpha 0); 803f(r) / 8040(g) / 8041(b): one channel over the colour as the block
    // holds it. Their result is undefined in the original (the frame's cookie check); 0 here.
    n.register(
        0x803E,
        Native::result(|g, c| {
            let b = c.stack.pop_int();
            let gr = c.stack.pop_int();
            let r = c.stack.pop_int();
            set_colour(g, [r, gr, b, 0]);
            Value::Int(0)
        }),
    );
    for (id, k) in [(0x803Fu16, 0usize), (0x8040, 1), (0x8041, 2)] {
        n.register(
            id,
            Native::result(match k {
                0 => |g: &mut FieldState, c: &mut NativeCall<'_>| one_channel(g, c, 0),
                1 => |g: &mut FieldState, c: &mut NativeCall<'_>| one_channel(g, c, 1),
                _ => |g: &mut FieldState, c: &mut NativeCall<'_>| one_channel(g, c, 2),
            }),
        );
    }
    // 8042 / 8043 / 8044: the fog colour's r / g / b.
    n.register(0x8042, Native::result(|g, _| Value::Int(colour(g)[0])));
    n.register(0x8043, Native::result(|g, _| Value::Int(colour(g)[1])));
    n.register(0x8044, Native::result(|g, _| Value::Int(colour(g)[2])));
    // 8045(r, g, b): the background colour (the bytes, alpha 0; the remaster's background r/255, g/255,
    // b/255 unless magic 0x2c2 is loaded). 8049 / 804a / 804b: its r / g / b as the block holds them.
    n.register(
        0x8045,
        Native::result(|g, c| {
            let b = c.stack.pop_int();
            let gr = c.stack.pop_int();
            let r = c.stack.pop_int();
            g.ps_fog.back = [r as u8, gr as u8, b as u8, 0];
            if g.magic.file != 0x2c2 {
                let back = [r as f32 / 255.0, gr as f32 / 255.0, b as f32 / 255.0];
                g.globals.hd_scene.back = back;
                g.background = Some(back);
            }
            Value::Int(0)
        }),
    );
    n.register(0x8049, Native::result(|g, _| Value::Int(back(g)[0])));
    n.register(0x804A, Native::result(|g, _| Value::Int(back(g)[1])));
    n.register(0x804B, Native::result(|g, _| Value::Int(back(g)[2])));
}

fn ps_set(g: &mut FieldState, near: f32, far: f32, limit: f32) {
    g.ps_fog.set(near, far, limit);
    if g.scene == Some(0xe0) {
        let f = g.ps_fog;
        let h = &mut g.globals.hd_scene;
        h.set_near((f64::from(f.near) * 0.001) as f32);
        h.set_far((f64::from(f.far) * 0.001) as f32);
        h.set_limit(((1.0 - f64::from(limit) / 255.0) * 0.4) as f32);
        h.set_curve(1.0);
    }
}

fn one_channel(g: &mut FieldState, c: &mut NativeCall<'_>, k: usize) -> Value {
    set_channel(g, k, c.stack.pop_int());
    Value::Int(0)
}

/// 803f / 8040 / 8041: one channel over the fog's colour.
pub(crate) fn set_channel(g: &mut FieldState, k: usize, v: i32) {
    let mut col = colour(g);
    col[k] = v;
    set_colour(g, col);
}

/// 8037: near, far and limit in the PS2 block; on event 0x140 the remaster's too, its curve 1.
pub(crate) fn set_all(g: &mut FieldState, [near, far, limit]: [f32; 3]) {
    ps_set(g, near, far, limit);
    if g.scene == Some(0x140) {
        let h = &mut g.globals.hd_scene;
        h.set_near(near);
        h.set_far(far);
        h.set_limit((f64::from(limit) / 255.0) as f32);
        h.set_curve(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// bjyt04's GlobalCamera, and what the running original's shaders took as fog on bjyt0400 (the scene
    /// block of its constant buffers: colour, near 61, far 917, curve 0.9, limit 0.32156864 = 82 / 255).
    #[test]
    fn a_map_s_set_up_gives_its_camera_s_fog() {
        let mut h = HdScene::past_the_boot_event();
        assert_eq!(h.shown, NO_CAMERA_FOG);
        let camera = MapScene {
            transformed_fog_colour: [0.0; 3],
            fog: HdFog {
                colour: [0.209_919_27, 0.236_908_88, 0.254_901_98],
                near: 61.0,
                far: 917.0,
                curve: 0.9,
                limit: 82.0,
            },
            back: [0.0; 3],
        };
        h.map_setup(Some(&camera));
        assert_eq!(h.shown, HdFog { limit: 0.321_568_64, ..camera.fog });
        // A script's limit after it (803c(63)): the context's, and the manager's copy with it.
        h.set_limit(63.0 / 255.0);
        assert_eq!((h.fog.limit, h.shown.limit), (0.247_058_82, 0.247_058_82));
        // The next set-up puts the camera's back.
        h.map_setup(Some(&camera));
        assert_eq!(h.shown.limit, 0.321_568_64);
    }

    /// From the game's start the fog manager's copy is away from the context's fog, and the setters do nothing
    /// until a map's set-up has made them one.
    #[test]
    fn the_setters_wait_for_the_first_set_up() {
        let mut h = HdScene::new();
        let before = h;
        h.set_limit(0.5);
        h.set_near(10.0);
        assert_eq!(h, before);
        h.map_setup(None);
        h.set_limit(0.5);
        assert_eq!(h.shown.limit, 0.5);
    }
}
