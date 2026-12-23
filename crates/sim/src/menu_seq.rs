//! The menu scene player (TOSeq / TkMenuExecScene): a menu script file's scenes started and stopped by name in
//! eight slots, each scene's tracks running their programs a frame at a time while the scene is drawn, the keys
//! of a track drawn between one and the next. The battle's overdrive windows play the battle script's scenes
//! (file 2). Trace: re/spec/menu-seq.md.

use aerugo_formats::menu_script::MenuScript;

use crate::ui2d::{Corner, Fill, UiCommand};

/// The instructions' lengths in words (DAT c89c40, by kind).
const WORDS: [u16; 11] = [2, 2, 2, 2, 10, 10, 12, 12, 2, 2, 16];

/// A scene slot (DAT 1865f20 + file · 0x100, eight of 0x20 bytes): its status (0 free, 1 asked, 2 running,
/// 3 held, 4 ending), whether stopping them all passes it over (+2), whether it is held once played (+4), its
/// name (+8) and its scene (+0x1c).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Slot {
    pub status: u16,
    pub kept: bool,
    pub hold: bool,
    pub name: String,
    pub scene: Option<usize>,
}

/// A track's state (20 bytes of the scene's track list): running (bit 31 of its first word), its key's frames
/// left (+4) and all (+6, −1 none), its pc (+8, words), the key held (+10), the track waited on (+0xc), the
/// loop's start (+0xe) and the repeats left (+0x10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Track {
    pub running: bool,
    pub left: u16,
    pub key: i16,
    pub pc: u16,
    pub held: u16,
    pub waited: i16,
    pub loop_pc: u16,
    pub repeats: i16,
}

/// A scene's state (its entry's +4 bits: 31 running, 30 not yet ended; its tracks) and its offset (+8 / +10).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneState {
    pub running: bool,
    pub live: bool,
    pub tracks: Vec<Track>,
    pub offset: [i16; 2],
}

/// A file's scenes as they play.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Player {
    pub slots: [Slot; 8],
    pub scenes: Vec<SceneState>,
}

/// TOMakePktSeqPrimFunc: the key's point by its frames left over all (the key word's bits 12–14 pick the curve:
/// 2 eased out, 3 eased in, 4 by a cosine of (1 − t) · π; frames 0: 1).
fn curve(op: u16, left: u16, frames: i16) -> f32 {
    let t = f32::from(left) / f32::from(frames);
    if frames == 0 {
        return 1.0;
    }
    match op & 0x7000 {
        0x2000 => 1.0 - (1.0 - t) * (1.0 - t),
        0x3000 => t * t,
        // The angle (1 − t) · π, kept in [0, π]; (cos + 1) / 2.
        0x4000 => {
            let angle = (f64::from(1.0 - t) * f64::from(std::f32::consts::PI)) as f32;
            let angle = angle.clamp(0.0, std::f32::consts::PI);
            let c = f64::from(angle).cos() as f32;
            ((f64::from(c + 1.0)) * 0.5) as f32
        }
        _ => t,
    }
}

/// A field between a key and the next (`t` of the key left: (1 − t) · next + t · key, truncated), the key's own
/// when they are the same.
fn lerp(key: i32, next: i32, t: f32) -> i32 {
    if key == next {
        return key;
    }
    let t = f64::from(t);
    ((1.0 - t) * f64::from(next as f32) + f64::from(key as f32) * t) as i32
}

fn word(p: &[u16], at: usize) -> u16 {
    p.get(at).copied().unwrap_or(0)
}

fn short(p: &[u16], at: usize) -> i16 {
    word(p, at) as i16
}

fn colour(p: &[u16], at: usize) -> u32 {
    u32::from(word(p, at)) | u32::from(word(p, at + 1)) << 16
}

impl Player {
    pub fn new(script: &MenuScript) -> Player {
        Player {
            slots: Default::default(),
            scenes: script
                .scenes
                .iter()
                .map(|s| SceneState {
                    tracks: vec![Track { waited: -1, ..Track::default() }; s.tracks.len()],
                    offset: s.offset,
                    ..SceneState::default()
                })
                .collect(),
        }
    }

    /// TOSeqGetSceneStatus: the named scene's slot's status (0 none).
    pub fn status(&self, name: &str) -> u16 {
        self.slots.iter().find(|s| s.name == name).map_or(0, |s| s.status)
    }

    /// 8af0d0 / TOSeqStartSceneDrawContinue (`hold`) / 8af2a0 (`kept`): the named scene asked for in a free slot,
    /// unless a slot already has it (or none is free, or the file has no such scene).
    pub fn start(&mut self, script: &MenuScript, name: &str, hold: bool, kept: bool) -> bool {
        if self.slots.iter().any(|s| s.name == name) {
            return false;
        }
        let Some(free) = self.slots.iter().position(|s| s.status == 0) else { return false };
        let Some(scene) = script.scene(name) else { return false };
        self.slots[free] = Slot { status: 1, kept, hold, name: name.to_owned(), scene: Some(scene) };
        true
    }

    /// 8af4f0: the named scene's slot (asked, running or held) to its end.
    pub fn stop(&mut self, name: &str) {
        if let Some(s) = self.slots.iter_mut().find(|s| matches!(s.status, 1..=3) && s.name == name) {
            s.status = 4;
            s.name.clear();
        }
    }

    /// TOSeqInitScene: every slot not kept (asked, running or held) to its end.
    pub fn stop_all(&mut self) {
        for s in &mut self.slots {
            if !s.kept && matches!(s.status, 1..=3) {
                s.status = 4;
                s.name.clear();
            }
        }
    }

    /// The scene's start (a7c880 → a7ba70(…, 1)): running and not ended, each track running from its start.
    fn start_scene(&mut self, scene: usize) {
        let Some(s) = self.scenes.get_mut(scene) else { return };
        s.running = true;
        s.live = true;
        for t in &mut s.tracks {
            t.running = true;
            t.pc = 0;
            t.held = 0;
            t.waited = -1;
            t.left = 0;
            t.loop_pc = 0;
            t.repeats = 0;
        }
    }

    /// The scene's stop (a7c8a0 → a7ba70(…, 0)).
    fn stop_scene(&mut self, scene: usize) {
        let Some(s) = self.scenes.get_mut(scene) else { return };
        s.running = false;
        s.live = false;
        for t in &mut s.tracks {
            t.running = false;
            t.pc = 0;
            t.held = 0;
            t.waited = -1;
            t.left = 0;
            t.loop_pc = 0;
            t.repeats = 0;
        }
    }

    /// 8ae0f0 (each menu frame): an asked scene starts (running); a running one is held once played if it holds,
    /// else ends once every track has ended; an ending one stops and its slot is free. The used slots move to the
    /// front.
    pub fn frame(&mut self) {
        for k in 0..8 {
            let (status, hold, scene) = (self.slots[k].status, self.slots[k].hold, self.slots[k].scene);
            match status {
                1 | 2 => {
                    if status == 1 {
                        if let Some(n) = scene {
                            self.start_scene(n);
                        }
                        self.slots[k].status = 2;
                    }
                    if hold {
                        self.slots[k].status = 3;
                    } else if scene.is_some_and(|n| !self.scenes[n].live) {
                        self.slots[k].status = 4;
                    }
                }
                4 => {
                    if let Some(n) = scene {
                        self.stop_scene(n);
                    }
                    self.slots[k].status = 0;
                }
                _ => {}
            }
        }
        let used: Vec<Slot> = self.slots.iter().filter(|s| s.status != 0).cloned().collect();
        let mut slots: [Slot; 8] = Default::default();
        for (k, s) in used.into_iter().enumerate() {
            slots[k] = s;
        }
        self.slots = slots;
    }

    /// TOSeqDraw(file, layer, no boxes): each running or held scene of the layer plays a frame and is drawn.
    pub fn draw(&mut self, script: &MenuScript, layer: usize, no_boxes: bool, out: &mut Vec<UiCommand>) {
        let wanted: Vec<usize> = self
            .slots
            .iter()
            .filter(|s| matches!(s.status, 2 | 3))
            .filter_map(|s| s.scene)
            .filter(|n| script.layers.get(layer).is_some_and(|l| l.contains(n)))
            .collect();
        for n in wanted {
            self.play(script, n, no_boxes, out);
        }
    }

    /// a7b460: a running scene's tracks each run a frame (TkMenuExecScene) and draw; with none still busy the
    /// scene has ended.
    fn play(&mut self, script: &MenuScript, n: usize, no_boxes: bool, out: &mut Vec<UiCommand>) {
        if !self.scenes[n].running {
            return;
        }
        let bwakk_held = self.status("bwakk") == 3;
        let scene = &script.scenes[n];
        let offset = self.scenes[n].offset;
        let mut busy = false;
        for t in 0..scene.tracks.len() {
            let program = &script.programs[scene.tracks[t]];
            busy |= exec(&mut self.scenes[n].tracks, t, &scene.track_ids, program);
            let track = self.scenes[n].tracks[t];
            draw_track(&track, program, offset, no_boxes, bwakk_held, out);
        }
        if !busy {
            self.scenes[n].live = false;
        }
    }
}

/// TkMenuExecScene (a7b510): a key's frames count down (the track busy); else its instructions run: the end (the
/// track ended, idle), a skip, a wait on another track (busy while it runs), a wait of some frames, a key held
/// its frames (the key kept for the draw), a repeat back to the loop's start (bit 11: always), the loop's start.
fn exec(tracks: &mut [Track], t: usize, ids: &[u32], p: &[u16]) -> bool {
    let tr = &mut tracks[t];
    if tr.left != 0 {
        tr.left -= 1;
        return true;
    }
    loop {
        let tr = &mut tracks[t];
        let pc = usize::from(tr.pc);
        let op = word(p, pc);
        let kind = op & 0x7ff;
        let len = WORDS.get(usize::from(kind)).copied().unwrap_or(0);
        match kind {
            0 => {
                tr.left = 0;
                tr.key = -1;
                tr.running = false;
                return false;
            }
            1 => {
                tr.held = tr.pc;
                tr.pc += len;
            }
            2 => {
                tr.left = 0;
                tr.key = -1;
                if tr.waited < 0 {
                    let id = u32::from(word(p, pc + 1) as i16 as u16);
                    if let Some(k) = ids.iter().position(|&x| x & 0x3fff_ffff == id) {
                        tr.waited = k as i16;
                    }
                }
                let waited = tr.waited;
                if waited < 0 || !tracks[waited as usize].running {
                    let tr = &mut tracks[t];
                    tr.waited = -1;
                    tr.key = 0;
                    tr.pc += len;
                } else {
                    return true;
                }
            }
            3 => {
                let n = word(p, pc + 1);
                tr.left = n;
                tr.key = -1;
                tr.held = tr.pc;
                tr.pc += len;
                if n != 0 {
                    tr.left = n - 1;
                    return true;
                }
            }
            4..=7 | 10 => {
                let n = word(p, pc + 1);
                tr.held = tr.pc;
                tr.pc += len;
                tr.left = n;
                tr.key = n as i16;
                if n != 0 {
                    tr.left = n - 1;
                    return true;
                }
            }
            8 => {
                let count = if op & 0x800 != 0 {
                    1
                } else if tr.repeats < 1 {
                    short(p, pc + 1)
                } else {
                    tr.repeats - 1
                };
                tr.repeats = count;
                if count < 1 {
                    tr.pc += len;
                    tr.repeats = 0;
                } else {
                    tr.pc = tr.loop_pc;
                }
            }
            9 => {
                tr.pc += len;
                tr.loop_pc = tr.pc;
            }
            _ => {
                log::error!("GAP: a menu scene instruction of kind {kind} (TkMenuExecScene) is not known");
                tr.running = false;
                return false;
            }
        }
    }
}

/// a7b290: a track's draw: inside a key, between the key held and the next instruction by the key's curve (the
/// same kind of instruction), or the one the curve is nearer (other kinds); at the key's last frame the next
/// alone; out of a key the key held.
fn draw_track(
    tr: &Track,
    p: &[u16],
    offset: [i16; 2],
    no_boxes: bool,
    bwakk: bool,
    out: &mut Vec<UiCommand>,
) {
    let next = p.get(usize::from(tr.pc)..).unwrap_or(&[]);
    let held = p.get(usize::from(tr.held)..).unwrap_or(&[]);
    let (op_next, op_held) = (word(next, 0), word(held, 0));
    if tr.key >= 0 {
        if tr.left == 0 {
            prim(op_next, next, next, 0.0, offset, no_boxes, bwakk, out);
            return;
        }
        if tr.left as i16 != tr.key {
            let t = curve(op_held, tr.left, tr.key);
            if (op_held ^ op_next) & 0x7ff == 0 {
                prim(op_next, held, next, t, offset, no_boxes, bwakk, out);
                return;
            }
            if t.is_nan() || t < 0.5 {
                prim(op_next, next, next, 0.0, offset, no_boxes, bwakk, out);
                return;
            }
        }
    }
    prim(op_held, held, held, 0.0, offset, no_boxes, bwakk, out);
}

/// a7bbc0: an instruction drawn between `key` and `next` at `t` (the colours byte by byte, the place, the
/// kind's own fields), the scene's offset added with bit 15: a box (TOMakePktSeqPrimBox: a rectangle coloured
/// from its left to its right; not with `no_boxes`; the held "bwakk"'s 7-high box 0x16 tall at 0x43), an image
/// (TkMn2DrawStatusBG), a picture (TOBtlDrawChangeSeqAnm0); lines and texts draw nothing in the remaster.
#[allow(clippy::too_many_arguments)]
fn prim(
    op: u16,
    key: &[u16],
    next: &[u16],
    t: f32,
    offset: [i16; 2],
    no_boxes: bool,
    bwakk: bool,
    out: &mut Vec<UiCommand>,
) {
    let kind = op & 0x7ff;
    if !matches!(kind, 4 | 6 | 10) {
        return;
    }
    let mix = |a: u32, b: u32| -> [u8; 4] {
        let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
        std::array::from_fn(|i| lerp(i32::from(a[i]), i32::from(b[i]), t) as u8)
    };
    let c0 = mix(colour(key, 2), colour(next, 2));
    let c1 = mix(colour(key, 4), colour(next, 4));
    let field = |at: usize| lerp(i32::from(short(key, at)), i32::from(short(next, at)), t);
    let (mut x, mut y) = (field(6), field(7));
    if op & 0x8000 != 0 {
        x += i32::from(offset[0]);
        y += i32::from(offset[1]);
    }
    match kind {
        4 => {
            let (w, h) = (field(8), field(9));
            if no_boxes {
                return;
            }
            if bwakk && y == 7 && h == 0x16 {
                y = 0x43;
            }
            let a = Corner { x: x as f32, y: y as f32, u: 0.0, v: 0.0, rgba: c0 };
            let b = Corner { x: (x + w) as f32, y: (y + h) as f32, u: 0.0, v: 0.0, rgba: c1 };
            out.push(UiCommand::Rect { a, b, image: None, fill: Fill::Columns });
        }
        6 => {
            let (sx, sy, part) = (field(8), field(9), field(10));
            status_image([x, y], [sx, sy], part, [c0, c1], out);
        }
        _ => {
            static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                log::error!("GAP: menu scene pictures (TOBtlDrawChangeSeqAnm0) are not drawn");
            }
        }
    }
}

/// TOAdpEasyShapeXYWHC2 (8ed380) at its own size (width and height 0) for the battle texture's parts 400–599
/// (DAT 18716e8 / 18716ec taken as 0): each piece at the place moved by its offsets, mirrored where it flips,
/// its texels (u, v) to (u + w, v + h) over 256, coloured from left to right. The timer's dot and digits (479–489)
/// stand 1.25 × tall (480–489), move 1 right (offset under 5) or 2 left when taller than 10, and take their
/// texels one in; Fury's digits (490–499) take their texels one in on x (and one off a texel bottom at 8 with
/// the height), 1.4444 × tall with their y offset, never mirrored on y.
pub(crate) fn easy_shape(part: i32, at: [i32; 2], left: [u8; 4], right: [u8; 4], out: &mut Vec<UiCommand>) {
    use crate::ui2d::Image;
    let Some(pieces) =
        (part - 400).try_into().ok().and_then(|i: usize| crate::traced_tables::STATUS_PARTS.get(i))
    else {
        return;
    };
    for p in pieces.iter() {
        let [u, v, ox, oy, w, h, fx, fy] = p.map(i32::from);
        let width = w as f32;
        let mut height = h as f32;
        if (480..490).contains(&part) {
            height = height * 10.0 * 0.125;
        }
        let x0 = (ox + at[0]) as f32;
        let (mut xa, mut xb) = if fx == 1 { (x0 + width, x0) } else { (x0, x0 + width) };
        let y0 = (oy + at[1]) as f32;
        let (mut ya, mut yb) = if fy == 1 { (y0 + height, y0) } else { (y0, y0 + height) };
        let (mut u0, mut u1, mut v0, mut v1) = (u as f32, (u + w) as f32, v as f32, (v + h) as f32);
        if (479..490).contains(&part) {
            if 10.0 < height {
                let d = if ox < 5 { 1.0 } else { -2.0 };
                xa += d;
                xb += d;
            }
            u0 -= 1.0;
            u1 -= 1.0;
            v0 -= 1.0;
            v1 -= 1.0;
        }
        if (490..500).contains(&part) {
            if v1 == 8.0 {
                v1 -= 1.0;
                height -= 1.0;
            }
            u0 -= 1.0;
            u1 -= 1.0;
            height *= 1.4444;
            ya = oy as f32 * 1.4444 + at[1] as f32;
            yb = ya + height;
        }
        let mut uu0 = u0 / 256.0;
        let mut uu1 = u1 / 256.0;
        if uu0 == 0.0 {
            uu0 = 0.01;
        }
        if uu1 == 0.0 {
            uu1 = 0.01;
        }
        let a = Corner { x: xa, y: ya, u: uu0, v: v0 / 256.0, rgba: left };
        let b = Corner { x: xb, y: yb, u: uu1, v: v1 / 256.0, rgba: right };
        out.push(UiCommand::Rect { a, b, image: Some(Image::Battle), fill: Fill::Columns });
    }
}

/// graphicUiRemapX2 / Y2: a 1920 × 1080 length on the 512 × 416 screen.
fn remap_x(v: f64) -> f64 {
    v * 512.0 / 1920.0
}
fn remap_y(v: f64) -> f64 {
    v * 416.0 / 1080.0
}

/// TOMakePktBtlDamageNumRGBA: a piece of the battle texture (400) or of the battle frame texture (−1, its texels
/// over 2048 × 1024) at a place and size, coloured from left to right.
fn texture_piece(
    id: i32,
    at: [f64; 4],
    uv: [f32; 4],
    left: [u8; 4],
    right: [u8; 4],
    out: &mut Vec<UiCommand>,
) {
    use crate::ui2d::Image;
    let (image, uv) = if id == -1 {
        (Image::BattleFrame, [uv[0] / 2048.0, uv[1] / 1024.0, uv[2] / 2048.0, uv[3] / 1024.0])
    } else {
        (Image::Battle, uv)
    };
    let [x, y, w, h] = at.map(|v| v as f32);
    let a = Corner { x, y, u: uv[0], v: uv[1], rgba: left };
    let b = Corner { x: x + w, y: y + h, u: uv[2], v: uv[3], rgba: right };
    out.push(UiCommand::Rect { a, b, image: Some(image), fill: Fill::Columns });
}

/// TkMn2DrawStatusBG (8fe0b0): a status image `part` at a place, scaled by the key's percentages, coloured by the
/// key's colours. Parts 400–599 are pieces of the battle texture (texture 0x3f00, 256 × 256 texels:
/// [`crate::traced_tables::STATUS_PARTS`]); each piece from the place moved by its offsets (× scale / 100 when
/// the scale is not 100, truncated), mirrored on an axis whose flip is 1, its texels' corners (u, v) to
/// (u + w − 1, v + h − 1), in the first colour. Parts 411, 412, 415, 419 and 507 draw nothing in the remaster.
/// Their own draws: 413 (only above y 300) a plate of the battle frame texture (8f59c0) and a title piece; 417
/// a ring of the frame texture 120 × the scale large at 160 or 388 (y below 0x14b); 503 a piece of the battle
/// texture; 414 / 508 the piece moved (ShapeDataModify 0x102d / 0x1fc). Parts below 400 are the message window
/// texture's (not ported).
pub(crate) fn status_image(
    at: [i32; 2],
    scale: [i32; 2],
    part: i32,
    colours: [[u8; 4]; 2],
    out: &mut Vec<UiCommand>,
) {
    use crate::ui2d::Image;
    let [c0, c1] = colours;
    if matches!(part, 411 | 412 | 415 | 419 | 507) {
        return;
    }
    if part == 417 {
        let (sx, sy) = (scale[0] as f32 / 100.0, scale[1] as f32 / 100.0);
        if at[1] < 0x14b {
            let (h, w) = (f64::from(sy * 120.0), f64::from(sx * 120.0));
            let left = if at[0] == 0x74 { 160.0 } else { 388.0 };
            let place = [left - remap_x(0.5 * w), remap_y(535.0 - 0.5 * h), remap_x(w), remap_y(h)];
            texture_piece(-1, place, [1759.0, 1.0, 1835.0, 77.0], c0, c1, out);
        }
        return;
    }
    // The world map's pointer, a piece of the message window texture of its own size.
    if part == 0xf0 {
        let at = [
            (f64::from(at[0]) - remap_x(10.0)) as f32,
            (f64::from(at[1]) - remap_y(185.0)) as f32,
            remap_x(89.0) as f32,
            remap_y(186.0) as f32,
        ];
        let uv = [0.007_812_5, 0.0, 0.094_726_56, 0.181_640_62];
        out.push(UiCommand::Image { image: Image::Meswin, at, uv, rgba: [0x80; 4] });
        return;
    }
    if !(400..600).contains(&part) {
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
            log::error!(
                "GAP: menu scene image part {part} (the message window texture's, TkMn2DrawStatusBG) is not drawn"
            );
        }
        return;
    }
    let Some(pieces) = crate::traced_tables::STATUS_PARTS.get((part - 400) as usize) else { return };
    let scaled = |v: i32, s: i32| if s == 100 { v } else { (f64::from(v) / 100.0 * f64::from(s)) as i32 };
    let alpha = c0[3];
    for p in pieces.iter() {
        let [u, v, ox, oy, w, h, fx, fy] = p.map(i32::from);
        let (x0, x1) = (scaled(ox, scale[0]), scaled(ox + w, scale[0]));
        let (y0, y1) = (scaled(oy, scale[1]), scaled(oy + h, scale[1]));
        let (xa, xb) = if fx == 1 { (x1, x0) } else { (x0, x1) };
        let (ya, yb) = if fy == 1 { (y1, y0) } else { (y0, y1) };
        let texel = |t: i32| (f64::from(t) / 256.0) as f32;
        let mut a =
            Corner { x: (at[0] + xa) as f32, y: (at[1] + ya) as f32, u: texel(u), v: texel(v), rgba: c0 };
        let mut b = Corner {
            x: (at[0] + xb) as f32,
            y: (at[1] + yb) as f32,
            u: (u + w - 1) as f32 / 256.0,
            v: (v + h - 1) as f32 / 256.0,
            rgba: c0,
        };
        let shade = [0x80, 0x80, 0x80, alpha];
        match part {
            413 => {
                if 300.0 < a.y {
                    return;
                }
                // 8f59c0: the battle frame texture's plate (texels 274, 61; 332 × 32) in the 1920 × 1080 layout.
                let px = (f64::from(a.x) * 1920.0 * 0.001_953_125 - 21.0) as i32;
                let py = (f64::from(a.y) * 1080.0 / 416.0 - 18.0) as i32;
                let hd = |v: i32, k: f32, n: f32| (v as f32 * k) / n;
                let white = [0xff, 0xff, 0xff, alpha];
                let pa = Corner {
                    x: hd(px, 512.0, 1920.0),
                    y: hd(py, 416.0, 1080.0),
                    u: 274.0 / 2048.0,
                    v: 61.0 / 1024.0,
                    rgba: white,
                };
                let pb = Corner {
                    x: hd(px + 332, 512.0, 1920.0),
                    y: hd(py + 32, 416.0, 1080.0),
                    u: 606.0 / 2048.0,
                    v: 93.0 / 1024.0,
                    rgba: white,
                };
                out.push(UiCommand::Rect {
                    a: pa,
                    b: pb,
                    image: Some(Image::BattleFrame),
                    fill: Fill::Columns,
                });
                let place = [
                    remap_x(13.0) + f64::from(a.x),
                    f64::from(a.y) - remap_y(14.0),
                    remap_x(201.0),
                    remap_y(24.0),
                ];
                texture_piece(
                    400,
                    place,
                    [0.0625, 0.456_054_7, 0.334_960_94, 0.492_187_5],
                    shade,
                    shade,
                    out,
                );
                return;
            }
            503 => {
                let place = [
                    f64::from(a.x) - remap_x(53.0),
                    f64::from(a.y) - remap_y(14.0),
                    remap_x(58.0),
                    remap_y(48.0),
                ];
                texture_piece(
                    400,
                    place,
                    [0.688_476_56, 0.631_835_94, 0.745_117_2, 0.678_710_94],
                    shade,
                    shade,
                    out,
                );
                return;
            }
            // ShapeDataModify 0x102d: both corners 30 up, the right 25 in, alphas over 0x45 full.
            414 => {
                a.y -= 30.0;
                b.y -= 30.0;
                b.x -= 25.0;
                for c in [&mut a, &mut b] {
                    if c.rgba[3] > 0x45 {
                        c.rgba[3] = 0x80;
                    }
                }
            }
            // ShapeDataModify 0x1fc: the first corner 10 up and 15 right, the second 35 right.
            508 => {
                a.y -= 10.0;
                a.x += 15.0;
                b.x += 35.0;
            }
            _ => {}
        }
        out.push(UiCommand::Rect { a, b, image: Some(Image::Battle), fill: Fill::Columns });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_mix_from_the_key_to_the_next() {
        assert_eq!(lerp(10, 20, 1.0), 10);
        assert_eq!(lerp(10, 20, 0.0), 20);
        assert_eq!(lerp(10, 20, 0.5), 15);
        assert_eq!(curve(0x1006, 3, 4), 0.75);
        assert_eq!(curve(0x2006, 2, 4), 0.75);
        assert_eq!(curve(0x3006, 2, 4), 0.25);
    }

    /// Part 416's four corner pieces: the place moved by each piece's offsets, mirrored where it flips, scaled.
    #[test]
    fn status_image_pieces_are_placed_flipped_and_scaled() {
        let mut out = Vec::new();
        status_image([100, 50], [100, 100], 416, [[0x80; 4]; 2], &mut out);
        assert_eq!(out.len(), 4);
        let UiCommand::Rect { a, b, .. } = &out[1] else { panic!() };
        // (104, 176, 0, 0, 24, 24, 1, 1): both axes mirrored.
        assert_eq!((a.x, a.y, b.x, b.y), (124.0, 74.0, 100.0, 50.0));
        assert_eq!((a.u, b.u), (104.0 / 256.0, 127.0 / 256.0));
        let mut out = Vec::new();
        status_image([0, 0], [200, 50], 420, [[0x80; 4]; 2], &mut out);
        let UiCommand::Rect { a, b, .. } = &out[0] else { panic!() };
        assert_eq!((a.x, b.x, a.y, b.y), (0.0, 48.0, 0.0, 12.0));
        let mut out = Vec::new();
        status_image([0, 0], [100, 100], 411, [[0x80; 4]; 2], &mut out);
        assert!(out.is_empty());
    }

    /// The battle script's "bwakk" plays to its end over its tracks' keys and waits, and is held drawn after.
    #[test]
    fn the_reel_window_scene_plays_and_holds() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let d = vfs.read("ffx_ps2/ffx/master/uspc/menu/battle_script.bin").unwrap();
        let script = MenuScript::parse(&d).unwrap();
        let mut p = Player::new(&script);
        assert!(p.start(&script, "bwakk", true, false));
        p.frame();
        assert_eq!(p.status("bwakk"), 3);
        let n = script.scene("bwakk").unwrap();
        let mut frames = 0;
        while p.scenes[n].live && frames < 200 {
            let mut out = Vec::new();
            p.draw(&script, 4, false, &mut out);
            p.frame();
            frames += 1;
        }
        assert!(!p.scenes[n].live, "bwakk never ended");
        assert!(frames > 4 && frames < 60, "{frames} frames");
        let mut out = Vec::new();
        p.draw(&script, 4, false, &mut out);
        assert!(!out.is_empty(), "the held scene draws its last keys");
        p.stop("bwakk");
        p.frame();
        assert_eq!(p.status("bwakk"), 0);
    }
}
