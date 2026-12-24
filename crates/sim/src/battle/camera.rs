//! The battle's side of the camera system: the battle holds the camera island while its frame runs (the camera
//! natives on its machine, the camera's frame step), its workers keep their camera handles, and battle-character
//! queries (kind-5 handles) answer from the records and bodies (795170 → MsGetChrInfo). The magic camera
//! request (MsAtelRequestMagicCamera) starts a command's camera script.

use super::Battle;
use super::places;
use super::records::{self as r, Fields};
use super::scripts::{self, BattleScripts, Target};
use crate::event_camera::{CamEnv, CamMem};
use crate::field::cam_natives::CamHost;
use crate::field::rng_streams::RngStreams;

/// The camera system's view of the battle.
struct BattleWorld<'a> {
    b: &'a Battle,
    random: &'a mut RngStreams,
    current: i32,
}

impl BattleWorld<'_> {
    fn slot_of(&self, w: i32) -> Option<usize> {
        let w = if w < 0 || w as usize >= self.b.worker_slots.len() { self.current } else { w };
        let s = usize::from(*self.b.worker_slots.get(usize::try_from(w).ok()?)?);
        (s < r::FULL_SLOTS).then_some(s)
    }
}

impl CamEnv for BattleWorld<'_> {
    fn worker_pos(&self, w: i32) -> [f32; 3] {
        self.slot_of(w).map_or([0.0; 3], |s| {
            let p = places::body_place(self.b, s);
            [p[0], p[1], p[2]]
        })
    }
    fn worker_yaw(&self, w: i32) -> f32 {
        self.slot_of(w).and_then(|s| places::facing(self.b, s)).unwrap_or(0.0)
    }
    fn worker_count(&self) -> i32 {
        self.b.worker_slots.len() as i32
    }
    fn worker_shown(&self, i: i32) -> bool {
        let Some(&s) = self.b.worker_slots.get(i.max(0) as usize) else { return false };
        let s = usize::from(s);
        s < r::FULL_SLOTS
            && self.b.bodies.get(s).is_some()
            && self.b.records.get(s).u8_at(r::DISPLAY_READY) != 0
    }
    fn current_worker(&self) -> i32 {
        self.current
    }
    fn battle_chr_info(&self, what: u32, mask: u32, id: i32, out: &mut [f32; 4]) -> i32 {
        if what & 0x100 != 0 {
            let (v, n) = places::atel_chr_info(self.b, id, what & 0xff, self.current);
            if let Some(v) = v {
                *out = v;
            }
            return n;
        }
        let (v, n) = places::average_info(self.b, what, mask, id);
        *out = v;
        n
    }
    fn rng9(&mut self) -> i32 {
        self.random.next(9) as i32
    }
    /// 79dd70 (the battle runs, the special camera not paused: its mode) and MsSpCameraProcess (79dfe0: its switch on):
    /// the focus and the eye, then a new up vector (MsSetNormalUpVector 7c0ab0), through MsTransSpPos.
    fn special_camera(&mut self, focus: &mut [f32; 4], eye: &mut [f32; 4], up: &mut [f32; 4]) {
        let g = &self.b.globals;
        let running = g.running_started == 1 && g.special_camera_paused == 0;
        if !running || g.special_mode == 0 || !g.special_camera_on {
            return;
        }
        places::trans_special(self.b, focus);
        places::trans_special(self.b, eye);
        *up = [0.0, -1.0, 0.0, 1.0];
        places::trans_special(self.b, up);
    }
    fn battle_select(&self, selector: i32) -> u32 {
        let slot = self.slot_of(self.current).unwrap_or(0xff) as u8;
        super::natives::select(self.b, slot, selector, false, true)
    }
}

impl CamHost for Battle {
    fn cam(&mut self) -> &mut CamMem {
        &mut self.cam
    }
    fn cam_slot(&self, w: usize) -> u32 {
        self.cam_slots.get(w).copied().unwrap_or(0)
    }
    fn set_cam_slot(&mut self, w: usize, h: u32) {
        if self.cam_slots.len() <= w {
            self.cam_slots.resize(w + 1, 0);
        }
        self.cam_slots[w] = h;
    }
    fn camera_worker(&self) -> u16 {
        self.camera_worker
    }
    fn magic_file(&self) -> Option<i32> {
        self.magic_file
    }
    fn place_fix(&mut self, side: u32, at: &mut [f32; 3], _story: u16) {
        const BEFORE_CUT: [f32; 3] = [164.686_52, -37.04, 48.669_38];
        if self.hides_late() && self.magic_file == Some(0xfa) && *at == BEFORE_CUT {
            self.late_hide.before_cut = true;
        }
        let x = (f64::from(at[0]) * 1000.0) as i32;
        if side == 1 && self.event == Some(0xf8) && self.label() == 0x139_0000 && x == -71056 {
            at[0] = f32::from_bits(0xc288_1cb3);
        }
    }
    fn attach_fix(&mut self, side: u32, kind: u32, share: &mut f32, size: &mut f32) {
        // (Compared in single precision, as the exe's floating-point unit runs.)
        let is = |v: f32, hundredfold: f32| v * 100.0 == hundredfold;
        let add = |v: f32, by: f64| (f64::from(v) + by) as f32;
        let magic = self.magic_file;
        match self.label() {
            0xd4_0000 => {
                if self.hides_late() && magic == Some(0xfb) && is(*size, -150.0) && is(*share, 88.999_99) {
                    for slot in std::mem::take(&mut self.late_hide.bodies) {
                        if let Some(b) = self.bodies.get_mut(slot) {
                            super::bodies::set_hide_bits(&mut b.chr, true, super::bodies::HIDE_BATTLE);
                        }
                    }
                    self.late_hide.before_cut = false;
                }
            }
            0x1a3_0004 if magic == Some(0x58) && is(*size, 228.999_97) => *size = add(*size, -0.9),
            0x1f6_0004 if magic == Some(0xc9) && is(*share, 3.999_999) => *share = add(*share, 0.9),
            0x25c_0013 if side == 1 && kind == 2 && matches!(magic, Some(0x4c | 0x137)) => {
                let actor = self.bodies.get(usize::from(self.globals.actor));
                if actor.is_some_and(|b| b.chr.u16(0) == 0x10c1) && *size == 1.5 {
                    *size *= 3.0;
                }
            }
            0x159_0000 if magic == Some(0xa3) && side == 1 && kind == 2 => {
                if (f64::from(*size) * 100.0 + 0.5) as i32 == 0x208 {
                    *size = add(*size, -0.5);
                }
            }
            0x1ae_000a if magic == Some(0x92) => {
                if (*share * 100.0) as i32 == 0x12 && (*size * 100.0) as i32 == 1000 {
                    (*share, *size) = (0.222_099_8, 9.0);
                }
            }
            _ => {}
        }
    }
    fn with_env(&mut self, current: i32, f: &mut dyn FnMut(&mut CamMem, &mut dyn CamEnv)) {
        let mut cam = std::mem::take(&mut self.cam);
        let mut random = std::mem::take(&mut self.random);
        {
            let mut world = BattleWorld { b: self, random: &mut random, current };
            f(&mut cam, &mut world);
        }
        self.cam = cam;
        self.random = random;
    }
    fn draw(&mut self, stream: usize) -> u32 {
        self.random.next(stream)
    }
    fn blur(&mut self, v: i16) {
        log::trace!("battle: the screen blur {v} (607d) is not shown in battle");
    }
    /// 6016 (7b9b40): with magic 0x92 playing and its count on, the eye's second stop sets the coin (DAT 12fb7e0)
    /// and ends the count (DAT c494c8 = −1).
    fn eye_stopped(&mut self) {
        if self.magic_file == Some(0x92) && self.magic_stop_count >= 0 {
            self.magic_stop_count += 1;
            if self.magic_stop_count == 2 {
                self.magic_coin = true;
                self.magic_stop_count = -1;
            }
        }
    }
    /// 6080 (7b89a0): with magic 0x92 playing, the coin is taken once set.
    fn take_coin(&mut self) -> bool {
        if self.magic_file != Some(0x92) || !self.magic_coin {
            return false;
        }
        self.magic_coin = false;
        true
    }
}

/// 7921c0 (each battle frame, with the camera island the battle's): when the effect switch (DAT a8fc) changed
/// since the last time (DAT 11334c8, −1 at the battle's start), every camera record's four sub-cameras are held
/// (+0xc68 + sub · 8 + 5) by its bit 0.
pub fn effect_switch_to_cameras(b: &mut Battle) {
    let v = i32::from(b.globals.effect_switch);
    if b.globals.camera_switch_applied == v {
        return;
    }
    for rec in 0..3 {
        for sub in 0..4 {
            let at = crate::event_camera::RECORDS + rec * crate::event_camera::RECORD + 0xc68 + sub * 8 + 5;
            b.cam.set_u8(at, (v & 1) as u8);
        }
    }
    b.globals.camera_switch_applied = v;
}

/// The camera's frame step on the battle (after its scripts): the records' cameras, then each screen slot.
pub fn frame(b: &mut Battle) {
    b.with_env(-1, &mut |cam, world| {
        cam.process(world);
        for i in 0..3 {
            cam.screen_step(world, i);
        }
        cam.screen_settles();
    });
}

/// Whether MsAtelRequestMagicCamera returns at once when the hold byte is clear: `force` is off while a battle
/// event is in state 2 or the battle waits on an effect.
pub fn magic_camera_blocked(event_running: u8, effect_wait: bool, force: bool) -> bool {
    !force && (event_running == 2 || effect_wait)
}

/// MsAtelRequestMagicCamera(space, slot, command id, entry, entry2, …): the camera worker of `space` runs the
/// first of `entry` / `entry2` (and the kind's own by the command id's kind: 2 → 0x44, 3 → 0x41, 4 → 0x47, 6 →
/// 0x4a, at the id's number) that the battle's script, the slot's monster script, the effect's camera script or
/// system_01 has. Not while the camera is held (DAT a8fe, only ever cleared here) or, without `force`, while a
/// battle event is in state 2 (DAT a8e4) or the battle waits on an effect (DAT c9d7). Returns whose script the camera runs
/// (none when none comes).
#[allow(clippy::too_many_arguments)]
pub fn request_magic_camera(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    space: usize,
    slot: u8,
    command: u32,
    entry: u32,
    entry2: u32,
) -> Option<Target> {
    // The callers here pass force 0. The hold byte stays 0: every writer found clears it.
    if magic_camera_blocked(b.globals.event_running, b.effect_wait, false) {
        return None;
    }
    let own = match command >> 12 {
        2 => Some(0x44),
        3 => Some(0x41),
        4 => Some(0x47),
        6 => Some(0x4a),
        _ => None,
    };
    let number = (command & 0xfff) as usize;
    let mut targets: Vec<(Target, usize, usize)> = Vec::new();
    let mut add = |t: Target, s: usize, e: usize| targets.push((t, s, e));
    if let Some(k) = own {
        add(Target::BattleScript(1), k + space, number);
    }
    for e in [entry, entry2] {
        if e != 0xffff {
            add(Target::BattleScript(1), space, e as usize);
        }
    }
    if r::is_monster_slot(usize::from(slot)) {
        let m = Target::Monster(usize::from(slot));
        if let Some(k) = own {
            add(m, k + space, number);
        }
        for e in [entry, entry2] {
            if e != 0xffff {
                add(m, space, e as usize);
            }
        }
    }
    // The effect's own script (797b70 kind 4).
    if scripts.magic.is_some() {
        for e in [entry, entry2] {
            if e != 0xffff {
                add(Target::Magic, space, e as usize);
            }
        }
    }
    if let Some(k) = own {
        add(Target::BattleScript(0), k + space, number);
    }
    for e in [entry, entry2] {
        if e != 0xffff {
            add(Target::BattleScript(0), space, e as usize);
        }
    }
    let (worker, from) = scripts::request_exe_from(scripts, b, Target::BattleScript(0), space, &targets)?;
    scripts::run_now(scripts, b, globals, worker);
    Some(from)
}

/// MsBattleSpecialCameraPause(v) (79ddb0): the special camera paused or not; the value before the first pause is
/// kept for 79dd90.
pub fn special_camera_pause(b: &mut Battle, v: u8) {
    let g = &mut b.globals;
    if !g.pause_kept {
        g.pause_kept = true;
        g.pause_before = g.special_camera_paused;
    }
    g.special_camera_paused = v;
}

/// 79dd90: the special camera's pause back to the value kept before the first pause.
pub fn special_camera_resume(b: &mut Battle) {
    let g = &mut b.globals;
    if g.pause_kept {
        g.pause_kept = false;
        g.special_camera_paused = g.pause_before;
    }
}

/// 7877d0(owner, n, kind): effect camera `n` (< 8): its kept handle, else MsCameraGet(owner, n, kind) kept.
pub fn effect_camera(b: &mut Battle, cam: &mut CamMem, owner: u32, n: u32, kind: u32) -> u32 {
    let Some(&kept) = b.globals.effect_cameras.get(n as usize) else { return 0 };
    if kept != 0 {
        return kept;
    }
    let h = cam.camera_get(owner, n, kind);
    b.globals.effect_cameras[n as usize] = h;
    h
}

/// MsEffectCameraEnd(keep) (787760): every effect camera freed (MsCameraFree). Without `keep`, in a battle whose
/// command still owes its end camera, that is owed no more and battle event 0x1c is asked for (797bc0(0, 0, 0x1c)):
/// returns whether to ask. (Its only caller without `keep`, ET opcode 39 2, calls it when no battle runs.)
pub fn effect_camera_end(b: &mut Battle, cam: &mut CamMem, keep: bool, in_battle: bool) -> bool {
    for h in &mut b.globals.effect_cameras {
        if *h != 0 {
            cam.free_handle(*h);
            *h = 0;
        }
    }
    if !keep && in_battle && b.globals.camera_end_owed {
        b.globals.camera_end_owed = false;
        return true;
    }
    false
}

/// MsScreenFocusResetAll (7bbda0): every screen slot's kept value (+0xd0) back to −1, the scene's focus off
/// (Sg_EnFocus(0)).
pub fn screen_focus_reset_all(b: &mut Battle, cam: &mut CamMem) {
    cam.screens_reset_d0();
    b.globals.scene_focus = false;
}

#[cfg(test)]
mod tests {
    use super::magic_camera_blocked;

    #[test]
    fn an_effect_camera_waits_out_a_battle_event_and_an_effect_wait() {
        assert!(magic_camera_blocked(2, false, false));
        assert!(magic_camera_blocked(0, true, false));
        assert!(!magic_camera_blocked(0, false, false));
        assert!(!magic_camera_blocked(2, true, true));
    }
}
