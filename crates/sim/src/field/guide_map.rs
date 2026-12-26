//! The guide map (the field's mini-map): the PS2 Yn_GuideMap* layer over the remaster's rcbgGuide* object.
//! Trace: re/spec/guide-map.md.
//!
//! Two parts. The settings are statics that outlive every map: the display word [c5e350] (bit 0 the display on,
//! bit 8 set by every guide object made; 0x10d at start), the mode [c5e354] (3), the size [c5e358] (128) and the
//! centre [c5e35c] / [c5e360] (432, 352) in the PS2 512×416 frame, the fade's hold [c5e364] (2) and length
//! [c5e368] (6) with its state [193bf6c] / count [193bf70] / step [193bf74] / alpha [193bf78], the farthest
//! camera distance kept over a battle [193bf7c], and the debug menu's switch [c5e478] (1). The guide object
//! (0x78 bytes, main work [193bf80] +4) is made again by every map's set-up (yiMapSetup 909680 → 909ea0:
//! 919a60 frees the old, 921ce0 → 91d4e0 → 91d490 makes the new): its model (+0 / +8), the model's box
//! (+0x50…+0x68), the farthest camera distance +0x6c (350.0), the walk table +0x70 and a frame count +0x74.

use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::Value;

use std::sync::Arc;

use super::FieldState;

pub mod camera;
#[cfg(test)]
mod checks;
pub mod draw;
pub mod fog;
pub mod markers;
pub mod model;

use model::Model;

/// The save image's menu settings word (MsGetSaveMenu); its bit 6 lets the guide map show.
const MENU_SETTINGS: usize = 0x3d0c;

/// The guide map's statics (one set for the whole game).
#[derive(Debug, Clone, PartialEq)]
pub struct GuideMapGlobals {
    /// [c5e350]: bit 0 the display on (Yn_GuideMapSetDispProg 91d560), bit 3 (91d510), bit 8 (each guide
    /// object made sets it; the draw's model pass reads it).
    pub display: u32,
    /// [c5e354]: the mode 00f3 set (0–3 a corner, 4 the centre).
    pub mode: i32,
    /// [c5e358]: the size (256 the full scale: 91da30 divides by 256).
    pub size: i32,
    /// [c5e35c] / [c5e360]: the centre in the PS2 frame.
    pub pos: (i32, i32),
    /// [c5e364] / [c5e368]: the frames before the fade in or out starts, and the fade's steps.
    pub fade_hold: i32,
    pub fade_steps: i32,
    pub fade: Fade,
    /// [193bf7c]: the farthest camera distance kept from a battle's start (Yn_BattleBegin) to its end, and
    /// [1326b68]: the guide map page kept then (Yn_GuideMapGetMapNo 919c70; −1 none).
    pub kept_max_camera_dist: f32,
    pub kept_page: i32,
    /// [c5e478]: the debug menu's guide map switch (gotoGameSection 6b7630 toggles it); 1 from the start.
    pub enabled: bool,
}

impl Default for GuideMapGlobals {
    fn default() -> Self {
        GuideMapGlobals {
            display: 0x10d,
            mode: 3,
            size: 0x80,
            pos: (0x1b0, 0x160),
            fade_hold: 2,
            fade_steps: 6,
            fade: Fade::default(),
            kept_max_camera_dist: 0.0,
            kept_page: 0,
            enabled: true,
        }
    }
}

/// The fade (91d280): 0 hidden, 1 fading in, 2 shown, 3 fading out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Fade {
    pub state: i32,
    pub count: i32,
    pub step: i32,
    /// 0–128: step · 128 / the fade's steps.
    pub alpha: i32,
}

/// The events whose model is drawn once over any place of the screen, its overlapping floors not added up (6a4800 →
/// PhyreScene +0xf9c6: the "EnableStencilTest" pass counts the stencil up where it draws).
const STENCIL_EVENTS: [u16; 4] = [0x10a, 0xdf, 0xcd, 0xdd];

/// Set beside the corner in Luca's stadium pool: a match's map stands at the right, lower than its corner.
pub const POOL: u32 = 8;

/// What the guide map hands the remaster in a frame: its 2D pieces (graphicDrawUIElement), its model and the
/// unexplored squares.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub elements: Vec<draw::Element>,
    /// The screen corner it stands in (PhyreScene +0x74: 1 top left, 2 bottom left, 3 top right, 4 bottom right), with [`POOL`]
    /// the stadium pool's own place.
    pub corner: u32,
    pub model: Option<ShownModel>,
    pub fog: Vec<[[f32; 3]; 4]>,
    /// The event's number (the model's place on the screen goes by it).
    pub event: u16,
    pub three_d: bool,
    /// The guide camera's own vertical field of view (none: the scene's).
    pub lens: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShownModel {
    pub model: Arc<Model>,
    /// Its place in the scene, and the camera's view (both the game's; the remaster's space flips x and y).
    pub world: [f32; 16],
    pub view: [f32; 16],
    /// What its corners' colours are taken times (the draw block's +0x38 … +0x3b / 128, the alpha halved: 717620).
    pub colour: [f32; 4],
    /// Each place of the screen drawn once ([`STENCIL_EVENTS`]).
    pub stencil: bool,
}

/// The guide object of the map set up last.
#[derive(Debug, Clone, PartialEq)]
pub struct GuideMap {
    /// +0 / +8 (91d590): a guide map page of the map package's scene (`YNGM`), or one made from the map's walk mesh.
    pub model: Option<Arc<Model>>,
    /// +0x6c: the farthest camera distance (8032; 350.0 when made).
    pub max_camera_dist: f32,
    /// +0x74: the frames drawn (the draw's blink).
    pub frames: i32,
    /// The constructor's writes to the statics (91d490: display bit 8, the fade reset) and AtelEventSetUp's
    /// (with a map: AtelEventSetupGuideMap 866490, mode 0; then the display on), done before the next script
    /// frame: a new event is handed the statics it carries only after it is made.
    pub(crate) made_pending: bool,
    pub(crate) event_setup_pending: Option<bool>,
    /// What the last frame drew (none: hidden).
    pub shown: Option<Arc<Shown>>,
}

impl GuideMap {
    /// A map's set-up makes the object again (921ce0 → 91d4e0).
    pub fn new() -> Self {
        GuideMap {
            model: None,
            max_camera_dist: 350.0,
            frames: 0,
            made_pending: true,
            event_setup_pending: None,
            shown: None,
        }
    }

    /// The end of rcbgGuideSetModel 9217e0: with a main record (a scene), the first scene's page +0x1a picks its
    /// guide page (91d590); a page it has none for takes the walk mesh's model (`walk_mesh`: its section of the map
    /// package).
    fn set_model_from_scenes(&mut self, pre_bg: &super::pre_bg::PreBg, walk_mesh: Option<&[u8]>) {
        let Some(scene) = pre_bg.main.then(|| pre_bg.scenes.first()).flatten() else { return };
        let page = usize::try_from(scene.i16(0x1a)).ok().and_then(|i| scene.guide_pages.get(i));
        self.model = match page {
            Some(page) => page.clone(),
            None => walk_mesh.and_then(Model::of_walk_mesh).map(Arc::new),
        };
    }
}

/// The walk-mesh section of a map package's page (844bc0: the section `page + 2`).
fn walk_mesh_section(package: &[u8], page: usize) -> Option<&[u8]> {
    if !package.starts_with(b"MAP1") {
        return None;
    }
    let at = 0x18 + 4 * page;
    let offset = package.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))?;
    package.get(Some(offset as usize).filter(|&o| o != 0)?..)
}

impl Default for GuideMap {
    fn default() -> Self {
        Self::new()
    }
}

impl GuideMapGlobals {
    /// Yn_GuideMapSetMode 91d930: the mode, and for modes 0–4 its size and centre.
    pub fn set_mode(&mut self, mode: i32) {
        self.mode = mode;
        let (size, pos) = match mode {
            0 => (0x80, (0x50, 0x40)),
            1 => (0x80, (0x1b0, 0x40)),
            2 => (0x80, (0x50, 0x160)),
            3 => (0x80, (0x1b0, 0x160)),
            4 => (0x100, (0x100, 0xd0)),
            _ => return,
        };
        self.size = size;
        self.pos = pos;
    }

    /// Yn_GuideMapSetDispProg 91d560: display bit 0.
    pub fn set_display(&mut self, on: bool) {
        if on {
            self.display |= 1;
        } else {
            self.display &= !1;
        }
    }

    /// 91d3a0.
    pub fn fade_reset(&mut self) {
        self.fade = Fade::default();
    }

    /// 91d280: one frame of the fade toward shown or hidden.
    pub fn fade_step(&mut self, show: bool) {
        let f = &mut self.fade;
        let (hold, steps) = (self.fade_hold, self.fade_steps);
        if show {
            match f.state {
                0 => {
                    f.count += 1;
                    if hold <= f.count {
                        f.count = 0;
                        f.state = 1;
                    }
                }
                1 => {
                    if steps <= f.step || {
                        f.step += 1;
                        steps <= f.step
                    } {
                        f.state = 2;
                    }
                }
                3 => f.state = 1,
                _ => {}
            }
        } else {
            match f.state {
                1 => f.state = 3,
                2 => {
                    f.count += 1;
                    if f.count > hold {
                        f.count = 0;
                        f.state = 3;
                    }
                }
                3 => {
                    if f.step < 1 || {
                        f.step -= 1;
                        f.step < 1
                    } {
                        f.state = 0;
                    }
                }
                _ => {}
            }
        }
        f.alpha = (f.step << 7) / steps;
    }
}

/// A map's set-up (yiMapSetup 909680 → 909ea0: the guide object made again) and the read of its package's
/// background chunks (yiResetObj → 91aa60: rcbgGuideSetModel(0)). Also the field's map read again after a battle
/// on its own map (MAPREG 861650). `package` is the map's.
pub fn map_set_up(g: &mut FieldState, package: Option<&[u8]>) {
    let mut m = GuideMap::new();
    m.set_model_from_scenes(&g.pre_bg, package.and_then(|d| walk_mesh_section(d, 0)));
    g.guide_map = Some(m);
}

/// rcbgGuideSetModel 9217e0 for another scene of the background (8006's page: 90a6f0, once the walk mesh is that
/// page's): the scene becomes the current one, here and in the remaster (639d90, 642d90), and the model is taken
/// again from the first scene's page.
pub fn set_scene(g: &mut FieldState, scene: usize) {
    if g.guide_map.is_none() || !g.pre_bg.switch_scene(scene) {
        return;
    }
    let package = g.map_package.clone();
    let section = package.as_deref().and_then(|d| walk_mesh_section(d, scene));
    if let Some(m) = &mut g.guide_map {
        m.set_model_from_scenes(&g.pre_bg, section);
    }
}

/// The constructor's and the event set-up's writes, before the script frame (see `GuideMap::made_pending`).
pub fn before_frame(g: &mut FieldState) {
    let Some(m) = g.guide_map.as_mut() else { return };
    let gl = &mut g.globals.guide_map;
    if std::mem::take(&mut m.made_pending) {
        gl.display |= 0x100;
        gl.fade_reset();
    }
    if let Some(map) = m.event_setup_pending.take() {
        if map {
            gl.set_mode(0);
        }
        gl.set_display(true);
    }
}

/// A battle's start (AtelEventRemoveForBattle 865dc0): Yn_BattleBegin keeps the farthest camera distance
/// (91ccc0), the display off (919d70(0)), and the page kept ([1326b68] = Yn_GuideMapGetMapNo).
pub fn battle_start(g: &mut FieldState) {
    g.globals.guide_map.kept_page = map_no(g);
    let gl = &mut g.globals.guide_map;
    if let Some(m) = &g.guide_map {
        gl.kept_max_camera_dist = m.max_camera_dist;
        gl.set_display(false);
    }
}

/// The field back after a battle (AtelEventSetupGuideMap2 8615b0; after a battle on its own map MAPREG 861650, once
/// its read of the field's map made the guide object again, `map_set_up`): the kept page (Yn_GuideMapSetMapNo), then the
/// farthest camera distance back (919a40 → 91cce0).
/// `map_read_again`: the field's map package, when its map was.
pub fn battle_map_back(g: &mut FieldState, map_read_again: Option<Option<&[u8]>>) {
    if let Some(package) = map_read_again {
        map_set_up(g, package);
    }
    set_map_no(g, g.globals.guide_map.kept_page);
    if let Some(m) = &mut g.guide_map {
        m.max_camera_dist = g.globals.guide_map.kept_max_camera_dist;
    }
}

/// Yn_GuideMapGetMapNo 919c70: the current scene's guide page with a guide object, else −1.
pub fn map_no(g: &FieldState) -> i32 {
    match (&g.guide_map, g.pre_bg.main, g.pre_bg.scene()) {
        (Some(_), true, Some(s)) => i32::from(s.i16(0x1a)),
        _ => -1,
    }
}

/// 919d70(on): the display bit when there is a guide object (the battle's last task DONE2 861510 and
/// AtelRecoverFromMenuCallback 86e700 turn it on, the menu's start 8655e0 off).
pub fn set_display(g: &mut FieldState, on: bool) {
    if g.guide_map.is_some() {
        g.globals.guide_map.set_display(on);
    }
}

/// AtelDrawSemiTrans 872ca0 (Sg_MainLoop's draw stage, before the message windows): with the system block on and
/// no battle, the guide map shows while control is not held (holds bit 4) and 00f2's bit (5) is set, or 015e's
/// force bit (6) is set — and the menu settings' bit 6 allows it — or 015d's blitzball bit (3) is set; never in
/// the setup's first three frames (+500). Then Yn_GuideMapProcEx → rcbgGuideUpdateEx 91da80.
/// `three_d`: graphicIs3DScene.
pub fn frame(g: &mut FieldState, image: &mut [u8], three_d: bool) {
    use crate::workers::holds;
    if let Some(m) = &mut g.guide_map {
        m.shown = None;
    }
    let sys = &g.workers.sys;
    if sys.state & crate::workers::state::ON == 0 || g.battle.is_some() {
        return;
    }
    let b = sys.holds;
    let mut show = b & holds::NO_CONTROL == 0 && b & holds::GUIDE_MAP_DRAW != 0;
    if b & holds::GUIDE_MAP_FORCE != 0 {
        show = true;
    }
    show &= image.get(MENU_SETTINGS).is_some_and(|s| s & 0x40 != 0);
    if b & holds::GUIDE_MAP_BLITZ != 0 {
        show = true;
    }
    let show = show && sys.frames as u32 >= 3;
    update(g, show, image, three_d);
}

/// rcbgGuideUpdateEx 91da80: nothing with the debug switch off or no model; the display bit off resets the fade; else
/// the fade steps, the remaster is handed its alpha (6425f0) and, while it is above 0, the guide map is drawn and the
/// frame count runs.
pub fn update(g: &mut FieldState, show: bool, image: &mut [u8], three_d: bool) {
    let gl = &mut g.globals.guide_map;
    let Some(m) = g.guide_map.as_mut() else { return };
    if !gl.enabled || m.model.is_none() {
        return;
    }
    if gl.display & 1 == 0 {
        gl.fade_reset();
        return;
    }
    gl.fade_step(show);
    if gl.fade.alpha != 0 {
        let shown = draw_frame(g, image, three_d).map(Arc::new);
        if let Some(m) = &mut g.guide_map {
            m.shown = shown;
            m.frames += 1;
        }
    }
}

/// The draw of rcbgGuideUpdateEx, at the fade's alpha: the camera, the frame and the grid, the unexplored ground, the
/// model, the markers and doors.
fn draw_frame(g: &mut FieldState, image: &mut [u8], three_d: bool) -> Option<Shown> {
    let word = |at: usize| image.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let (event, map, story) = (word(0), word(4), word(0xbec));
    let gl = g.globals.guide_map.clone();
    let m = g.guide_map.as_ref()?;
    let (model, frames, farthest) = (m.model.clone()?, m.frames, m.max_camera_dist);
    // (With no scene the original reads its scale and page through a null pointer; every model comes with one.)
    let scene = g.pre_bg.scene()?;
    let turn = g.guide_markers.turn(scene.i16(0x1a));
    let mut listed = markers::shown(g);
    // (Event 0x99's marker 6 at story 0x618 is drawn by these flags, whatever its own.)
    if event == 0x99 && story == 0x618 {
        for (_, marker) in listed.iter_mut().filter(|(i, _)| *i == 6) {
            marker.drawn_as = Some(0x107);
        }
    }
    let listed: Vec<markers::Marker> = listed.into_iter().map(|(_, marker)| marker).collect();
    let screen = |at: u32| g.cam.f32(crate::event_camera::SCREENS + at);
    let around = camera::Surroundings {
        event,
        three_d,
        distance: screen(0x1c),
        middle: [screen(0x20), screen(0x24)],
        depth: [screen(0), screen(4)],
        planes: [screen(8), screen(0xc)],
        units: scene.f32(0xf4),
        deep: scene.u32(0xfc) != 0,
        turn,
        player: listed.iter().find(|marker| marker.flags & markers::PLAYER != 0).map(|marker| marker.pos),
    };
    let (scale, x, y) = draw::scale_and_centre(gl.size, gl.pos);
    let camera = camera::camera(&model, scale, [x, y], farthest, &around);

    let alpha = gl.fade.alpha;
    let pool = g.in_stadium_pool;
    let margins = if pool { draw::Margins::SCENE_SET } else { draw::Margins::SCENE_UNSET };
    let mut shapes = draw::Shapes::new(margins);
    let frame = draw::frame_box(gl.size, gl.pos);
    draw::frame(&mut shapes, gl.size, gl.pos, alpha);
    let corner = shapes.elements.last().and_then(|e| e.screen_corner).unwrap_or(0);
    draw::grid(&mut shapes, gl.size, gl.pos, alpha, camera.project(draw::GRID_ORIGIN));
    let table = fog::table_of(map).filter(|t| t.end <= image.len());
    let fog = match &table {
        Some(t) => fog::squares(&image[t.clone()], &model, &camera, &frame, corner),
        None => Vec::new(),
    };
    if model.flags & 1 != 0 {
        log::error!("GAP: a guide map model the engine's camera may cull (92af60) is drawn unculled");
    }
    let shown_model = (gl.display & 0x100 != 0 && model.drawn).then(|| ShownModel {
        world: camera.model_world,
        view: camera.view,
        // +0x38 … +0x3b: (0x20, 0x20, 0x40, alpha · 0x60 / 128).
        colour: [0x20, 0x20, 0x40, (alpha * 0x60 / 128) >> 1].map(|c| c as f32 * 0.007_812_5),
        stencil: STENCIL_EVENTS.contains(&event),
        model: model.clone(),
    });
    let look = markers::Look { alpha_factor: alpha as f32 * 0.007_812_5, turn, frames, frame };
    let mut kept = std::mem::take(&mut g.workers.list);
    let angles = std::cell::RefCell::new(&mut kept);
    markers::draw(
        &mut shapes,
        &listed,
        &camera,
        &look,
        |w| angles.borrow().get(w).map_or(0.0, |worker| worker.f32(markers::DOOR_ANGLE)),
        |w, angle| {
            if let Some(worker) = angles.borrow_mut().get_mut(w) {
                worker.set_f32(markers::DOOR_ANGLE, angle);
            }
        },
    );
    g.workers.list = kept;
    if let (Some(t), Some([x, _, z])) = (table, around.player) {
        fog::walk(&mut image[t], &model, x, z);
    }
    // PhyreScene 66cda0: the guide camera takes the scene's lens, but on three maps with layers.
    let lens = match g.map_id {
        0x107 => Some(0.673),
        0xf48 => Some(0.817),
        0xec1 => Some(0.471),
        _ => None,
    }
    .filter(|_| g.map_has_layers);
    let corner = if pool { corner | POOL } else { corner };
    Some(Shown { elements: shapes.elements, corner, model: shown_model, fog, event, three_d, lens })
}

/// The guide map natives.
pub fn register(n: &mut Natives<FieldState>) {
    // 00f3(mode) (857c40 → 919e20): the mode when there is a guide object; returns the mode.
    n.register(
        0x00F3,
        Native::result(|g, c| {
            let mode = c.stack.pop_int();
            if g.guide_map.is_some() {
                g.globals.guide_map.set_mode(mode);
            }
            Value::Int(mode)
        }),
    );
    // 0145(x, y) (857fc0 → 919e50 → Yn_GuideMapSetPos 91d900): the centre; returns 1.
    n.register(
        0x0145,
        Native::result(|g, c| {
            let y = c.stack.pop_int();
            let x = c.stack.pop_int();
            if g.guide_map.is_some() {
                g.globals.guide_map.pos = (x, y);
            }
            Value::Int(1)
        }),
    );
    // 0146(size) (8581a0 → 919e80 → Yn_GuideMapSetSize 91d920): the size; returns the size.
    n.register(
        0x0146,
        Native::result(|g, c| {
            let size = c.stack.pop_int();
            if g.guide_map.is_some() {
                g.globals.guide_map.size = size;
            }
            Value::Int(size)
        }),
    );
    // 0147(flags) (858250): the running worker's own marker flags over the event's list (bit 31 set; 0 gives the
    // list's back), its door's angle forgotten; returns them. (0148 the same for another worker.)
    n.register(
        0x0147,
        Native::result(|g, c| {
            let flags = c.stack.pop_int() as u32;
            let stored = if flags != 0 { flags | 0x8000_0000 } else { 0 };
            if let Some(worker) = g.workers.list.get_mut(c.worker) {
                worker.set_u32(markers::SCRIPT_FLAGS, stored);
                worker.set_f32(markers::DOOR_ANGLE, -10000.0);
            }
            Value::Int(stored as i32)
        }),
    );
    // 8032(v) (91b740 → 919df0 → Yn_GuideMapSetMaxCameraDist 91d580): the object's +0x6c; returns 1.
    n.register(
        0x8032,
        Native::result(|g, c| {
            let v = c.stack.pop_float();
            if let Some(m) = &mut g.guide_map {
                m.max_camera_dist = v;
            }
            Value::Int(1)
        }),
    );
    // 805e(page) (91c4d0 → Yn_GuideMapSetMapNo 919da0): with a guide object and the current scene, a page the
    // scene has becomes its +0x1a and the object's model (91d590); returns 1.
    n.register(
        0x805E,
        Native::result(|g, c| {
            let page = c.stack.pop_int();
            set_map_no(g, page);
            Value::Int(1)
        }),
    );
}

/// Yn_GuideMapSetMapNo 919da0.
pub fn set_map_no(g: &mut FieldState, page: i32) {
    let Some(m) = g.guide_map.as_mut() else { return };
    let Some(s) = g.pre_bg.scene_mut() else { return };
    if page < 0 || page >= i32::from(s.i16(0x18)) {
        return;
    }
    s.set_i16(0x1a, page as i16);
    m.model = s.guide_pages.get(page as usize).cloned().flatten();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_place_and_size() {
        let mut gl = GuideMapGlobals::default();
        assert_eq!((gl.display, gl.mode, gl.size, gl.pos), (0x10d, 3, 0x80, (0x1b0, 0x160)));
        gl.set_mode(0);
        assert_eq!((gl.size, gl.pos), (0x80, (0x50, 0x40)));
        gl.set_mode(4);
        assert_eq!((gl.size, gl.pos), (0x100, (0x100, 0xd0)));
        // Another mode keeps the size and place.
        gl.set_mode(7);
        assert_eq!((gl.mode, gl.size, gl.pos), (7, 0x100, (0x100, 0xd0)));
    }

    #[test]
    fn fade_in_holds_then_steps() {
        let mut gl = GuideMapGlobals::default();
        let mut alphas = Vec::new();
        for _ in 0..10 {
            gl.fade_step(true);
            alphas.push((gl.fade.state, gl.fade.alpha));
        }
        // Two frames of hold (the second turns to fading in), six steps, then shown.
        assert_eq!(
            alphas,
            [(0, 0), (1, 0), (1, 21), (1, 42), (1, 64), (1, 85), (1, 106), (2, 128), (2, 128), (2, 128)]
        );
    }

    #[test]
    fn fade_out_holds_then_steps() {
        let mut gl = GuideMapGlobals::default();
        gl.fade = Fade { state: 2, count: 0, step: 6, alpha: 128 };
        let mut alphas = Vec::new();
        for _ in 0..10 {
            gl.fade_step(false);
            alphas.push((gl.fade.state, gl.fade.alpha));
        }
        assert_eq!(
            alphas,
            [(2, 128), (2, 128), (3, 128), (3, 106), (3, 85), (3, 64), (3, 42), (3, 21), (0, 0), (0, 0)]
        );
        // Fading in, a hidden frame turns to fading out at once; fading out, a shown frame back to fading in.
        gl.fade = Fade { state: 1, count: 0, step: 3, alpha: 64 };
        gl.fade_step(false);
        assert_eq!(gl.fade.state, 3);
        gl.fade_step(true);
        assert_eq!(gl.fade.state, 1);
    }

    #[test]
    fn object_made_and_event_set_up() {
        let mut g = FieldState::default();
        g.globals.guide_map.display = 0;
        g.globals.guide_map.fade.step = 4;
        let mut m = GuideMap::new();
        m.event_setup_pending = Some(true);
        g.guide_map = Some(m);
        before_frame(&mut g);
        let gl = &g.globals.guide_map;
        assert_eq!((gl.display, gl.fade, gl.mode, gl.pos), (0x101, Fade::default(), 0, (0x50, 0x40)));
        assert_eq!(g.guide_map.as_ref().unwrap().max_camera_dist, 350.0);
    }

    #[test]
    fn battle_keeps_camera_distance() {
        let mut g = FieldState::default();
        let mut m = GuideMap::new();
        m.max_camera_dist = 500.0;
        g.guide_map = Some(m);
        battle_start(&mut g);
        assert_eq!(g.globals.guide_map.display & 1, 0);
        g.guide_map = Some(GuideMap::new());
        battle_map_back(&mut g, None);
        assert_eq!(g.guide_map.as_ref().unwrap().max_camera_dist, 500.0);
    }

    #[test]
    fn natives_need_the_object() {
        let mut g = FieldState::default();
        set_display(&mut g, false);
        assert_eq!(g.globals.guide_map.display, 0x10d);
        g.guide_map = Some(GuideMap::new());
        set_display(&mut g, false);
        assert_eq!(g.globals.guide_map.display, 0x10c);
    }

    #[test]
    fn update_needs_model_and_display() {
        let mut g = FieldState::default();
        g.guide_map = Some(GuideMap::new());
        let mut image = vec![0; 0x68c0];
        update(&mut g, true, &mut image, true);
        assert_eq!(g.globals.guide_map.fade.count, 0);
        let model = Model {
            flags: 6,
            min: [0.0; 4],
            max: [1.0; 4],
            local: crate::chr::elements::IDENTITY,
            triangles: Vec::new(),
            drawn: true,
        };
        g.guide_map.as_mut().unwrap().model = Some(Arc::new(model));
        update(&mut g, true, &mut image, true);
        assert_eq!(g.globals.guide_map.fade.count, 1);
        g.globals.guide_map.set_display(false);
        update(&mut g, true, &mut image, true);
        assert_eq!(g.globals.guide_map.fade, Fade::default());
    }
}
