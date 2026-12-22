//! The blitzball special shots' effects. Map 0xad (the stadium) has a background object of type 0x20008 made at its
//! load (921a50 → 922bb0, rcbgFPm173); 8067(shooter, target, kind, _) starts it (Yn_BlitzSpecialShoot 922ef0: the
//! shooter's and the target's bodies, the kind, the frame count from 0, on) and 8068 marks it ended
//! (rcbgFPm173End). Each frame of the background step it plays its kind's frames (922be0): it switches the map's
//! own particle effects on and off and places them on the shooter's body, then turns itself off. Trace:
//! re/spec/blitzball.md.

use super::FieldState;
use crate::chr::elements::{IDENTITY, Mat};

/// The stadium's map number (the save image's +4: TkGetNowEventJumpMapIdNo).
pub const STADIUM_MAP: u16 = 0xad;

/// The object's state (+0x10 … +0x24).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpecialShot {
    /// The workers whose bodies shoot and take the shot (+0x10, +0x14: rcbgFPm173Start, the worker's body).
    pub shooter: u32,
    pub target: u32,
    /// +0x18 the kind (0 Jecht Shot, 1 Konjyo, 2, 3 Kieru), +0x1c its frame, +0x20 on, +0x24 ended (8068).
    pub kind: i32,
    pub frame: i32,
    pub on: bool,
    pub ended: bool,
    /// rcbgFPm173ProcKieru's locals: the element 0 height and option point 6's, read on its frame 0x4b and still
    /// on the stack the frames after (the original reads them uninitialised then: what the same call left).
    kieru_element_y: f32,
    kieru_point_y: f32,
}

/// The stadium's object, while the event's map is the stadium.
fn object<'a>(g: &'a mut FieldState, image: &[u8]) -> Option<&'a mut SpecialShot> {
    let map = image.get(4..6).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    if map != STADIUM_MAP {
        return None;
    }
    Some(g.special_shot.get_or_insert_with(SpecialShot::default))
}

/// 8067 → 919a80 → Yn_BlitzSpecialShoot.
pub fn start(g: &mut FieldState, image: &[u8], shooter: i32, target: i32, kind: i32) {
    if let Some(s) = object(g, image) {
        let keep = (s.kieru_element_y, s.kieru_point_y);
        *s = SpecialShot {
            shooter: shooter as u32,
            target: target as u32,
            kind,
            frame: 0,
            on: true,
            ended: false,
            kieru_element_y: keep.0,
            kieru_point_y: keep.1,
        };
    }
}

/// 8068 → Yn_BlitzSpecialShootEnd → rcbgFPm173End.
pub fn end(g: &mut FieldState, image: &[u8]) {
    if let Some(s) = object(g, image) {
        s.ended = true;
    }
}

/// The object's frame (922be0), in the background's step.
pub fn frame(g: &mut FieldState) {
    let Some(mut s) = g.special_shot.take() else { return };
    if s.on {
        match s.kind {
            0 => jecht(g, &mut s),
            1 => konjyo(g, &mut s),
            2 => kind_2(g, &mut s),
            3 => kieru(g, &mut s),
            _ => {}
        }
        s.frame += 1;
    }
    g.special_shot = Some(s);
}

/// rcbgFPm173ProcJect.
fn jecht(g: &mut FieldState, s: &mut SpecialShot) {
    match s.frame {
        0x25 => elem_pos(g, 0x53, s.shooter, 0x2f),
        0x82 => {
            stick_body(g, 0x54, s.shooter, 2);
            id_on(g, 0x54);
        }
        200 => id_off(g, 0x54),
        0x100 => {
            elem_pos(g, 0x55, s.shooter, 0x5d);
            s.on = false;
        }
        _ => {}
    }
}

/// rcbgFPm173ProcKonjyo.
fn konjyo(g: &mut FieldState, s: &mut SpecialShot) {
    match s.frame {
        0 => {
            stick_body(g, 0x58, s.shooter, 2);
            id_on(g, 0x58);
        }
        0x32 => {
            stick_body(g, 0x59, s.shooter, 0x35);
            id_on(g, 0x59);
            s.on = false;
        }
        _ => {}
    }
}

/// 922eb0: on frame 0x7c, effect 0x4e at the element of the shooter's option point 8.
fn kind_2(g: &mut FieldState, s: &mut SpecialShot) {
    if s.frame == 0x7c {
        let elem = option_point_element(g, s.shooter as usize, 8);
        elem_pos(g, 0x4e, s.shooter, elem as u32);
        s.on = false;
    }
}

/// rcbgFPm173ProcKieru: from frame 0x4b effect 0x61 on the shooter's element 0, lifted to option point 6's height
/// less a tenth of the element's; off at frame 0x96.
fn kieru(g: &mut FieldState, s: &mut SpecialShot) {
    if s.frame <= 0x4a {
        return;
    }
    let w = s.shooter as usize;
    if s.frame == 0x4b {
        if let Some(m) = g.body_element_matrix(w, 0) {
            s.kieru_element_y = m[13];
        }
        s.kieru_point_y = option_point(g, w, 6)[1];
        stick_body(g, 0x61, s.shooter, 0);
        id_on(g, 0x61);
    }
    let y = s.kieru_point_y - s.kieru_element_y * 0.1;
    stick_pos(g, 0x61, [0.0, y, 0.0]);
    if s.frame == 0x96 {
        s.on = false;
    }
}

// ---- The map effects' calls (pppFp*). ----

/// pppFpIDon: each effect with the id runs again (state 0, mode 0).
fn id_on(g: &mut FieldState, id: i32) {
    g.map_effects.each(id, |e| {
        e.state = 0;
        e.mode = 0;
    });
}

/// pppFpIDoff: each effect with the id stops (mode 1).
fn id_off(g: &mut FieldState, id: i32) {
    g.map_effects.each(id, |e| e.mode = 1);
}

/// pppFpSetStickChr: the first effect with the id bound to the worker's body element (flag 1), when it has a body.
fn stick_body(g: &mut FieldState, id: i32, worker: u32, elem: u32) {
    if g.body_element_matrix(worker as usize, 0).is_none() {
        return;
    }
    if let Some(e) = g.map_effects.first(id) {
        e.flags |= 1;
        e.bind_target = worker + 1;
        e.bind_element = elem;
    }
}

/// pppFpSetStickPos: the first effect with the id: its stick a unit matrix moved to `pos`.
fn stick_pos(g: &mut FieldState, id: i32, pos: [f32; 3]) {
    if let Some(e) = g.map_effects.first(id) {
        e.stick = IDENTITY;
        e.stick[12..15].copy_from_slice(&pos);
    }
}

/// DispFpChrElemPos: the first effect with the id placed by its stick alone (flag 0x100), on, its stick the
/// body element's matrix as it is now (833c30; unchanged without a body).
fn elem_pos(g: &mut FieldState, id: i32, worker: u32, elem: u32) {
    let m: Option<Mat> = g.body_element_matrix(worker as usize, elem as i32);
    if g.map_effects.first(id).is_none() {
        return;
    }
    if let Some(e) = g.map_effects.first(id) {
        e.flags |= 0x100;
    }
    id_on(g, id);
    if let (Some(e), Some(m)) = (g.map_effects.first(id), m) {
        e.stick = m;
    }
}

/// Ch_OptposGetElement: the element option point `key` hangs on (0 without one).
pub(crate) fn option_point_element(g: &FieldState, w: usize, key: u16) -> i16 {
    let Some(model) = g.actors.get(w).and_then(|a| a.model) else { return 0 };
    let Some(opt) = g.model_optpos.get(&model).cloned().flatten() else { return 0 };
    opt.entries.iter().find(|(k, ..)| k & 0x3fff == key).map_or(0, |&(_, e, _)| e)
}

/// Ch_OptposGet: option point `key` of the body; a point that is all zero gives point 0, or the body's place
/// when point 0's w is 0.
pub(crate) fn option_point(g: &FieldState, w: usize, key: usize) -> [f32; 4] {
    let Some(f) = g.chr_frames.get(w).and_then(Option::as_ref) else { return [0.0; 4] };
    let p = f.points.get(key).copied().unwrap_or([0.0; 4]);
    if p != [0.0; 4] {
        return p;
    }
    if f.points[0][3] == 0.0 {
        // (The body's +0x200.., as 8354f0 reads it.)
        let c = g.chrs.get(w).and_then(Option::as_ref);
        let at = |o: u32| c.map_or(0.0, |c| c.f32(o));
        return [at(0x200), at(0x204), at(0x208), 1.0];
    }
    f.points[0]
}
