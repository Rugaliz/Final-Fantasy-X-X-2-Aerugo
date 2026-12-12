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

use super::FieldState;

pub mod draw;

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

/// Where the guide object's model comes from (91d590): a guide map page of the map package's scene (`YNGM`,
/// the scene's +0x1c table), or one built from the map's walk mesh (rcbgGuideSetModelFromIdMap 91d5e0, when the
/// page has none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideModel {
    Page { scene: usize, page: i16 },
    WalkMesh,
}

/// The guide object of the map set up last.
#[derive(Debug, Clone, PartialEq)]
pub struct GuideMap {
    pub model: Option<GuideModel>,
    /// +0x6c: the farthest camera distance (8032; 350.0 when made).
    pub max_camera_dist: f32,
    /// +0x74: the frames drawn (the draw's blink).
    pub frames: i32,
    /// The constructor's writes to the statics (91d490: display bit 8, the fade reset) and AtelEventSetUp's
    /// (with a map: AtelEventSetupGuideMap 866490, mode 0; then the display on), done before the next script
    /// frame: a new event is handed the statics it carries only after it is made.
    pub(crate) made_pending: bool,
    pub(crate) event_setup_pending: Option<bool>,
    draw_gap_logged: bool,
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
            draw_gap_logged: false,
        }
    }

    /// rcbgGuideSetModel 9217e0 for scene 0, after the map package's background chunks are read (91aa60 from
    /// yiResetObj): with a main record (a scene), the scene's page +0x1a picks its guide page; a page the scene
    /// has none for takes the walk mesh's model.
    pub fn set_model_from_scenes(&mut self, pre_bg: &super::pre_bg::PreBg) {
        let Some(scene) = pre_bg.main.then(|| pre_bg.scenes.first()).flatten() else { return };
        self.model = Some(page_model(scene, 0, scene.i16(0x1a)));
    }
}

impl Default for GuideMap {
    fn default() -> Self {
        Self::new()
    }
}

fn page_model(scene: &super::pre_bg::Scene, index: usize, page: i16) -> GuideModel {
    if page >= 0 && page < scene.i16(0x18) {
        GuideModel::Page { scene: index, page }
    } else {
        log::error!(
            "GAP: the guide map's walk-mesh model (rcbgGuideSetModelFromIdMap 91d5e0: its 0x1ff vertex limit and \
             the model) is not ported"
        );
        GuideModel::WalkMesh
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
/// on its own map (MAPREG 861650).
pub fn map_set_up(g: &mut FieldState) {
    let mut m = GuideMap::new();
    m.set_model_from_scenes(&g.pre_bg);
    g.guide_map = Some(m);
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

/// The field back after a battle (AtelEventSetupGuideMap2 8615b0; after a battle on its own map MAPREG 861650,
/// whose read of the field's map makes the guide object again): the kept page (Yn_GuideMapSetMapNo), then the
/// farthest camera distance back (919a40 → 91cce0).
pub fn battle_map_back(g: &mut FieldState, map_read_again: bool) {
    if map_read_again {
        map_set_up(g);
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
pub fn frame(g: &mut FieldState, image: &[u8]) {
    use crate::workers::holds;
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
    update(g, show);
}

/// rcbgGuideUpdateEx 91da80 as far as the statics and the object go: nothing with the debug switch off or no
/// model; the display bit off resets the fade; else the fade steps, the remaster is handed its alpha (6425f0)
/// and, while it is above 0, the guide map is drawn and the frame count runs.
pub fn update(g: &mut FieldState, show: bool) {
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
        if !m.draw_gap_logged {
            m.draw_gap_logged = true;
            log::error!(
                "GAP: the guide map's draw (rcbgGuideUpdateEx 91da80: the camera (91cb40 / 9204b0 / 9202e0) the grid \
                 and markers are projected with, the model through InitGuildMapRenderData / \
                 updateGuildMapRenderData, rcbgGuideUpdateWalk 91ecb0, the PhyreScene flag that picks \
                 rcPrimDraw2D's margins) is not ported; its 2D shapes are (guide_map::draw)"
            );
        }
        m.frames += 1;
    }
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
    let current = g.pre_bg.current;
    let Some(s) = g.pre_bg.scene_mut() else { return };
    if page < 0 || page >= i32::from(s.i16(0x18)) {
        return;
    }
    s.set_i16(0x1a, page as i16);
    m.model = Some(GuideModel::Page { scene: current, page: page as i16 });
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
        battle_map_back(&mut g, false);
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
        update(&mut g, true);
        assert_eq!(g.globals.guide_map.fade.count, 0);
        g.guide_map.as_mut().unwrap().model = Some(GuideModel::Page { scene: 0, page: 0 });
        update(&mut g, true);
        assert_eq!(g.globals.guide_map.fade.count, 1);
        g.globals.guide_map.set_display(false);
        update(&mut g, true);
        assert_eq!(g.globals.guide_map.fade, Fade::default());
    }
}
