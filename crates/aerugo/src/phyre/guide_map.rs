//! The guide map on the screen: PhyreScene 650340 (before the rest of the 2D layer, when the guide map is shown), its
//! frame and its model. Trace: re/spec/guide-map.md ("On the screen").
//!
//! In order, over the finished picture: the unexplored squares into the stencil (the 2D camera, the effect's
//! "SetStencilFlag" pass); the scissor on the guide map's place in its screen corner (65e3f0, 65e4a0, 65e560, 65e320);
//! the menu manager's list 1 (the frame); the model through the guide camera (the scene's lens, the view taken back
//! from the model's own world) with `VfxNZAdditiveShaderNT`, which moves it to the corner after the divide
//! (GuildMapDynamicGeometry 6a5070: OffsetX, OffsetY). The grid and the markers are list 2, in their turn among the
//! rest of the 2D layer ([`super::ui`]), under the same scissor.

use aerugo_formats::dxbc::ResourceKind;
use aerugo_gfx::Renderer;
use aerugo_gfx::game::{
    BufferHandle, GameDraw, GameFrame, GameOp, IndexBinding, TargetDesc, TargetHandle, TargetRef,
    VertexBinding,
};
use aerugo_sim::chr::elements::vu0_inverse;
use aerugo_sim::field::guide_map::draw::{CIRCLE_PATH, Element, PLAIN_KIND, Texture, WIDE_KIND};
use aerugo_sim::field::guide_map::{POOL, Shown, ShownModel};
use aerugo_sim::ui2d::{Canvas, HD_H, HD_W, Image};
use aerugo_vfs::Vfs;
use glam::{Mat4, Vec4};

use super::vfx::push_aligned;
use super::{ProgramKey, Programs, Value, render_state};

/// The effect of shader properties 0x802 (additive, no depth test: 712c30 of the model's blend 0x48, 7133e0).
const EFFECT: &str = "ffx_data/gamedata/ps3data/shaders/d3d11/vfxnzadditiveshadernt.fx.phyre";

/// How far the model is moved from the screen's middle (c34180 … c34198): x in three dimensions (two events apart)
/// and over a cropped picture, y the same.
const OFFSET_X: f32 = -0.66;
const OFFSET_X_APART: f32 = -0.666_898;
const APART: [u16; 2] = [0x66, 0xdf];
const OFFSET_Y: f32 = 0.599;
const FLAT_OFFSET: [f32; 2] = [-0.661, 0.589];
/// In Luca's stadium pool (c3418c, c34190), whatever the corner.
const POOL_OFFSET: [f32; 2] = [0.657, -0.233];

/// The guide map's place in its screen corner, for an area of these pixels: x, y, width, height (65e3f0, 65e4a0,
/// 65e560, 65e320).
pub fn place(corner: u32, (width, height): (u32, u32)) -> [u32; 4] {
    let (w, h) = (f64::from(width), f64::from(height));
    let pool = corner & POOL != 0;
    let left: f64 = match corner & !POOL {
        1 | 2 => 39.0,
        3 | 4 if pool => 368.75,
        3 | 4 => 377.0,
        _ => 0.0,
    };
    let bottom: f64 = match corner & !POOL {
        1..=4 if pool => 316.125,
        1 | 3 => 136.0,
        2 | 4 => 384.0,
        _ => 0.0,
    };
    let x = (f64::from((w * left) as f32) * 0.001_953_125) as u32;
    let across = (f64::from((w * if pool { 111.0 } else { 96.0 }) as f32) * 0.001_953_125) as u32;
    let down = if pool {
        (w * 120.25 * 0.0625 * 9.0 / 416.0) as u32
    } else {
        (f64::from((width * 0x68) as f32) * 0.0625 * 9.0 / 416.0) as u32
    };
    let y = height as i32 - (h - bottom * h / 416.0) as i32 - down as i32;
    [x, y.max(0) as u32, across, down]
}

/// Where the 2D area lies in the output.
fn area_origin(size: (u32, u32), area: (u32, u32)) -> [u32; 2] {
    [size.0.saturating_sub(area.0) / 2, size.1.saturating_sub(area.1) / 2]
}

/// The scissor for [`place`] in an area in the middle of the output.
pub fn scissor(corner: u32, size: (u32, u32), area: (u32, u32)) -> [u32; 4] {
    let [x, y, w, h] = place(corner, area);
    let [left, top] = area_origin(size, area);
    [left + x, top + y, w, h]
}

fn image_of(e: &Element) -> Option<Image> {
    match e.texture {
        Texture::None => None,
        Texture::Circle => Some(Image::Asset(CIRCLE_PATH.into())),
    }
}

/// The most the map turns (radians), and an unexplored square moves (HD units), in a step.
const MAP_TURN: f32 = 0.5;
const MAP_STEP: f32 = 8.0;

/// The guide map's grid, markers (list 2) and doors (list 0) into the 2D layer.
pub fn onto(canvas: &mut Canvas, shown: &Shown) {
    for e in shown.elements.iter().filter(|e| e.kind != WIDE_KIND) {
        if e.kind == PLAIN_KIND {
            canvas.quad_corners(e.corners, image_of(e));
        } else {
            canvas.guide_quad(e.corners, image_of(e), shown.corner);
        }
    }
}

/// The map `t` of the way from where it was a step ago, for its model and its unexplored ground (its lines and markers go
/// with the 2D layer's own way between the steps).
pub fn between(prev: &Shown, now: &Shown, t: f32) -> Shown {
    let mut out = now.clone();
    if prev.event != now.event || prev.corner != now.corner {
        return out;
    }
    let mat = Mat4::from_cols_array;
    if let (Some(a), Some(b)) = (&prev.model, &mut out.model) {
        b.view = crate::blend::matrix(&mat(&a.view), &mat(&b.view), t, MAP_TURN).to_cols_array();
        b.world = crate::blend::matrix(&mat(&a.world), &mat(&b.world), t, MAP_TURN).to_cols_array();
        b.colour = std::array::from_fn(|k| a.colour[k] + (b.colour[k] - a.colour[k]) * t);
    }
    // (The same squares moved; with one more or less explored they are others.)
    if prev.fog.len() == now.fog.len() {
        for (a, b) in prev.fog.iter().flatten().zip(out.fog.iter_mut().flatten()) {
            if (0..2).all(|k| (a[k] - b[k]).abs() < MAP_STEP) {
                *b = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
            }
        }
    }
    out
}

/// The scene's lens: the vertical field of view and the frame's shape.
#[derive(Debug, Clone, Copy)]
pub struct Lens {
    pub fov_y: f32,
    pub aspect: f32,
}

#[derive(Debug, Default)]
pub struct GuideMapRenderer {
    /// The depth-stencil target the unexplored squares go into, at the output's size.
    stencil: Option<((u32, u32), TargetHandle)>,
}

/// One draw's geometry: positions and colours, three corners a triangle.
struct Geometry {
    positions: Vec<[f32; 3]>,
    colours: Vec<[f32; 4]>,
    indices: Vec<u16>,
}

impl GuideMapRenderer {
    fn stencil(&mut self, renderer: &mut Renderer, size: (u32, u32)) -> Option<TargetHandle> {
        let size = (size.0.max(1), size.1.max(1));
        if let Some((at, t)) = self.stencil {
            if at == size {
                return Some(t);
            }
            renderer.destroy_target(t);
            self.stencil = None;
        }
        let desc = TargetDesc { width: size.0, height: size.1, dxgi_format: 44, samples: 1 };
        let t = renderer
            .create_target(&desc)
            .map_err(|e| log::error!("GAP: the guide map's stencil target: {e:#}"))
            .ok()?;
        self.stencil = Some((size, t));
        Some(t)
    }

    /// 650340: the guide map up to its model, over the output.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        ui: &mut super::ui::UiRenderer,
        shown: &Shown,
        lens: Lens,
        lang: &str,
        size: (u32, u32),
        area: (u32, u32),
        frame: &mut GameFrame,
    ) {
        let stencilled = shown.model.as_ref().is_some_and(|m| m.stencil);
        let depth = if stencilled || !shown.fog.is_empty() { self.stencil(renderer, size) } else { None };
        let targets = |depth| GameOp::SetTargets { colors: vec![TargetRef::Output], depth };
        if let Some(t) = depth {
            frame.ops.push(GameOp::ClearDepth(t, 1.0, 0, 2));
            if !shown.fog.is_empty() {
                // The 2D camera over the HD space (as the menus').
                let view = Mat4::from_diagonal(Vec4::new(2.0 / HD_W, -2.0 / HD_H, 1.0 / 65536.0, 1.0));
                let geometry = squares(&shown.fog);
                frame.ops.push(targets(Some(t)));
                for g in &geometry {
                    self.effect(
                        vfs,
                        renderer,
                        programs,
                        "SetStencilFlag",
                        g,
                        view,
                        [0.0; 2],
                        (size, area),
                        frame,
                    );
                }
            }
        }
        let cut = Some(scissor(shown.corner, size, area));
        frame.ops.push(GameOp::SetScissor(cut));
        let mut canvas = Canvas::in_window(area, size);
        for e in shown.elements.iter().filter(|e| e.kind == WIDE_KIND) {
            canvas.quad_corners(e.corners, image_of(e));
        }
        ui.draw(vfs, renderer, programs, &canvas, lang, size, area, frame);
        if let Some(m) = &shown.model {
            frame.ops.push(targets(depth));
            let pass = if m.stencil { "EnableStencilTest" } else { "Transparent" };
            let g = triangles(m);
            let offset = offset(shown);
            let lens = Lens { fov_y: shown.lens.unwrap_or(lens.fov_y), ..lens };
            // (A model past 16-bit indices: the original's are 16 bits as well, three a triangle.)
            self.effect(vfs, renderer, programs, pass, &g, through(m, lens), offset, (size, area), frame);
        }
        frame.ops.push(GameOp::SetScissor(None));
    }

    #[allow(clippy::too_many_arguments)]
    fn effect(
        &mut self,
        vfs: &Vfs,
        renderer: &mut Renderer,
        programs: &mut Programs,
        pass: &str,
        g: &Geometry,
        world_view_projection: Mat4,
        offset: [f32; 2],
        (size, area): ((u32, u32), (u32, u32)),
        frame: &mut GameFrame,
    ) {
        let key = ProgramKey { cluster: EFFECT.into(), pass: pass.into(), shader: 0, index: 0 };
        let Some(p) = programs.get(vfs, renderer, &key) else {
            log::error!("GAP: the guide map's effect ({EFFECT}, {pass}) did not load");
            return;
        };
        let bytes = |v: &mut dyn Iterator<Item = f32>| v.flat_map(f32::to_le_bytes).collect::<Vec<u8>>();
        let mut vertex_buffers: Vec<VertexBinding> = Vec::new();
        for e in &p.inputs {
            if vertex_buffers.iter().any(|v| v.slot == e.slot) {
                continue;
            }
            let (data, stride) = match e.semantic.to_ascii_uppercase().as_str() {
                "POSITION" => (bytes(&mut g.positions.iter().flatten().copied()), 12),
                "COLOR" => (bytes(&mut g.colours.iter().flatten().copied()), 16),
                // (The normals and texture points: handed through and not read.)
                "NORMAL" => (vec![0; g.positions.len() * 12], 12),
                "TEXCOORD" => (vec![0; g.positions.len() * 8], 8),
                _ => continue,
            };
            let at = push_aligned(&mut frame.transient, &data);
            vertex_buffers.push(VertexBinding {
                slot: e.slot,
                buffer: BufferHandle::TRANSIENT,
                offset: at,
                stride,
            });
        }
        let indices: Vec<u8> = g.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let index_at = push_aligned(&mut frame.transient, &indices);
        let value = |name: &str| match name {
            "World" => Some(Value::Matrix(Mat4::IDENTITY)),
            "WorldViewProjection" => Some(Value::Matrix(world_view_projection)),
            "OffsetX" => Some(Value::Floats(vec![offset[0]])),
            "OffsetY" => Some(Value::Floats(vec![offset[1]])),
            "globalColorMask" | "globalColorMaskN" => Some(Value::Floats(vec![0.0; 4])),
            _ => None,
        };
        let mut missing = Vec::new();
        let constants = p.constants(&mut |n| value(n), &mut |n| missing.push(n.to_owned()));
        for shader in [&p.vs, &p.ps] {
            for r in shader.resources.iter().filter(|r| r.kind == ResourceKind::Texture) {
                missing.push(r.name.clone());
            }
        }
        if !missing.is_empty() {
            log::error!("GAP: the guide map's effect wants {missing:?}");
        }
        let [left, top] = area_origin(size, area).map(|v| v as f32);
        frame.ops.push(GameOp::Draw(Box::new(GameDraw {
            program: p.handle,
            state: render_state(&p.state),
            topology: 4,
            vertex_buffers,
            index: Some(IndexBinding { buffer: BufferHandle::TRANSIENT, offset: index_at, wide: false }),
            count: g.indices.len() as u32,
            first: 0,
            base_vertex: 0,
            instances: 1,
            constants: constants.into(),
            images: Vec::new(),
            samplers: Vec::new(),
            viewport: [left, top, area.0 as f32, area.1 as f32, 0.0, 1.0],
            blend_factor: [1.0; 4],
            sample_mask: u32::MAX,
            stencil_ref: p.state.stencil_ref,
        })));
    }
}

/// 6a5070: where on the screen the model is moved to (clip space, y up).
fn offset(shown: &Shown) -> [f32; 2] {
    if shown.three_d && shown.corner & POOL != 0 {
        return POOL_OFFSET;
    }
    let corner = shown.corner & !POOL;
    let [x, y] = match (shown.three_d, APART.contains(&shown.event)) {
        (true, true) => [OFFSET_X_APART, OFFSET_Y],
        (true, false) => [OFFSET_X, OFFSET_Y],
        (false, _) => FLAT_OFFSET,
    };
    [if matches!(corner, 3 | 4) { -x } else { x }, if matches!(corner, 2 | 4) { -y } else { y }]
}

/// The model's clip space: its world (66d810: the remaster's space flips x and y) through the guide camera, which
/// stands where 642410 puts it: the view's inverse with the first and last columns' x and y and the other two's z the
/// other way.
fn through(m: &ShownModel, lens: Lens) -> Mat4 {
    let flip = Vec4::new(-1.0, -1.0, 1.0, 1.0);
    let mut camera = Mat4::from_cols_array(&vu0_inverse(&m.view));
    camera.x_axis *= flip;
    camera.y_axis *= Vec4::new(1.0, 1.0, -1.0, 1.0);
    camera.z_axis *= Vec4::new(1.0, 1.0, -1.0, 1.0);
    camera.w_axis *= flip;
    let world = Mat4::from_diagonal(flip) * Mat4::from_cols_array(&m.world);
    let projection = Mat4::perspective_rh(lens.fov_y, lens.aspect, super::scene::NEAR, super::scene::FAR);
    projection * camera.inverse() * world
}

/// 717620: the model's corners in its own units, coloured by their bytes / 256 times the draw block's.
fn triangles(m: &ShownModel) -> Geometry {
    let colour = |c: [u8; 4]| std::array::from_fn(|k| m.colour[k] * f32::from(c[k]) * 0.003_906_25);
    let list = &m.model.triangles;
    Geometry {
        positions: list.iter().flat_map(|t| t.corners).map(|c| c.map(f32::from)).collect(),
        colours: list.iter().flat_map(|t| t.colours).map(colour).collect(),
        indices: (0..list.len() * 3).map(|i| i as u16).collect(),
    }
}

/// 71a330: the unexplored squares, two triangles each, without colour (as many to a draw as 16-bit indices reach).
fn squares(fog: &[[[f32; 3]; 4]]) -> Vec<Geometry> {
    fog.chunks(0x3fff)
        .map(|part| Geometry {
            positions: part.iter().flatten().copied().collect(),
            colours: vec![[0.0; 4]; part.len() * 4],
            indices: (0..part.len() as u16).flat_map(|q| [0, 1, 2, 2, 1, 3].map(|k| q * 4 + k)).collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_of_each_corner() {
        // The original's four functions run offline (re/tools/emu/guide_map_place.py).
        let corners = |size| [1, 2, 3, 4].map(|c| place(c, size));
        assert_eq!(
            corners((1920, 1080)),
            [[146, 84, 360, 270], [146, 727, 360, 270], [1413, 84, 360, 270], [1413, 727, 360, 270]]
        );
        assert_eq!(
            corners((1366, 768)),
            [[104, 60, 256, 192], [104, 517, 256, 192], [1005, 60, 256, 192], [1005, 517, 256, 192]]
        );
        // The stadium pool's (the scene's first byte set).
        let pool = |size| [1, 2, 3, 4].map(|c| place(c | POOL, size));
        let sides = |l, r| [l, l, r, r];
        assert_eq!(pool((1920, 1080)), sides([146, 509, 416, 312], [1382, 509, 416, 312]));
        assert_eq!(pool((1366, 768)), sides([104, 362, 296, 222], [983, 362, 296, 222]));
    }
}
