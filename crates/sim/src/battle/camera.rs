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
        let mut n = 0;
        let mut first: Option<f32> = None;
        let mut sum = [0.0f32; 4];
        for s in (0..r::FULL_SLOTS).filter(|&s| mask >> s & 1 != 0) {
            if let Some(v) = chr_info(self.b, s, what, id, first.unwrap_or(0.0)) {
                sum = places::add(sum, v);
                n += 1;
                first.get_or_insert(sum[0]);
            }
        }
        if n > 0 {
            let k = n as f32;
            *out = [sum[0] / k, sum[1] / k, sum[2] / k, sum[3] / k];
        }
        n
    }
    fn rng9(&mut self) -> i32 {
        self.random.next(9) as i32
    }
    fn battle_select(&self, selector: i32) -> u32 {
        let slot = self.slot_of(self.current).unwrap_or(0xff) as u8;
        super::natives::select(self.b, slot, selector, false, true)
    }
}

/// MsGetChrInfo for the camera: 1 the body's place, 2 its facing, 4 its width, 5 its battle place, 6 its battle
/// facing pair, 7 its target facing nearest `near` (+0x53c with +0x510, else +0x49c), 9 its camera place, 10 its
/// camera height (+0x4f4 of its model × +0x3a4), 0xb its camera width (+0x4ec × +0x3a8), 0xc its place ahead.
fn chr_info(b: &Battle, slot: usize, what: u32, _id: i32, near: f32) -> Option<places::Vec4> {
    let rec = b.records.get(slot);
    let one = |v: f32| Some([v, 0.0, 0.0, 0.0]);
    let body = b.bodies.get(slot);
    match what {
        1 => Some(places::body_place(b, slot)),
        2 => one(places::facing(b, slot).unwrap_or(0.0)),
        4 => one(places::width(b, slot)),
        5 => Some(places::battle_place(b, slot)),
        6 => {
            let k = 4 * (rec.u8_at(0x511) as i8) as usize;
            Some([rec.f32_at(r::DIRECTION + k), rec.f32_at(0x524 + k), 0.0, 0.0])
        }
        7 => {
            let v = if rec.u8_at(0x510) == 0 { rec.f32_at(0x49c) } else { rec.f32_at(0x53c) };
            one(places::near(near, v))
        }
        9 => {
            if body.is_some() {
                log::error!(
                    "GAP: battle the model's origin matrix (Ch_GetOrgMatrix) is not kept: the camera place is the \
                     body's"
                );
            }
            let mut p = places::body_place(b, slot);
            if rec.u8_at(0x505) != 0 {
                log::error!(
                    "GAP: battle a record's height (MsSetChrHeight) for its camera place is not ported"
                );
            }
            p[3] = 1.0;
            Some(p)
        }
        10 => one(body.map_or(0.0, |body| body.chr.f32(0x4f4) * rec.f32_at(0x3a4))),
        0xb => one(body.map_or(0.0, |body| body.chr.f32(0x4ec) * rec.f32_at(0x3a8))),
        0xc => Some(places::move_target_place(b, slot)),
        k => {
            log::error!("GAP: battle camera character info {k} (MsGetChrInfo) is not ported");
            None
        }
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
}

/// The camera's frame step on the battle (after its scripts): the records' cameras, then each screen slot.
pub fn frame(b: &mut Battle) {
    b.with_env(-1, &mut |cam, world| {
        cam.process(world);
        for i in 0..3 {
            cam.screen_step(world, i);
        }
    });
}

/// MsAtelRequestMagicCamera(space, slot, command id, entry, entry2, …): the camera worker of `space` runs the
/// first of `entry` / `entry2` (and the kind's own by the command id's kind: 2 → 0x44, 3 → 0x41, 4 → 0x47, 6 →
/// 0x4a, at the id's number) that the battle's script, the slot's monster script, the effect's camera script or
/// system_01 has. Not while the camera is held (DAT a8fe) or a battle event runs without `force`.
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
) -> bool {
    if b.globals.event_running == 2 {
        return false;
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
    if b.magic_file.is_some() {
        log::error!(
            "GAP: battle the effect's own camera script (kind 4, the magic file's +0x1c) is not ported"
        );
    }
    if let Some(k) = own {
        add(Target::BattleScript(0), k + space, number);
    }
    for e in [entry, entry2] {
        if e != 0xffff {
            add(Target::BattleScript(0), space, e as usize);
        }
    }
    match scripts::request_exe(scripts, b, Target::BattleScript(0), space, &targets) {
        Some(worker) => {
            scripts::run_now(scripts, b, globals, worker);
            true
        }
        None => false,
    }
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
