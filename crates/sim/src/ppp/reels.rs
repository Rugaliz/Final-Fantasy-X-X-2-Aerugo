//! Wakka's reels (magic_0565; 0644 in the special variant): the overdrive toolkit's timeline runs the reel game
//! (script 0x1000eb1c: the window, the reels spun and stopped by the circle or the time limit, the stopped
//! symbols handed to MsSetReelResult), then one script per result (table 0x1000e108 by the result's kind) for
//! its attack. The battle's side is battle::reels; the reel window's scenes and timer battle::limit_windows.
//! The block's values (DAT 10323990 +): the actor's place (+0x2f80) and facing (+0xebf0), the results (+0xebf4,
//! 0x28 each: kind, hits, the targets' indices from +8), their count (+0xec98) and the next (+0xec9c), the
//! timeline's state (+0xeca0) and the end (+0xeca4). Trace: work/decomp/magic0565/port-notes.md.

use super::battle_magic::{Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::OverdriveState;
use super::timeline::{Script, ScriptState};

/// The reel game's script and the result scripts by kind (1..0x12).
pub const MAIN_SCRIPT: u32 = 0x1000_eb1c;
const RESULT_SCRIPTS: u32 = 0x1000_e108;
/// The reel sets by kind (1000eca8) and their strips (three per set: count, symbols).
const SETS: u32 = 0x1000_eca8;
const STRIPS: [u32; 4] = [0x1000_eae8, 0x1000_ec74, 0x1000_eed8, 0x1000_ec5c];
/// The stop's bounce (1000ee88, by the frames left).
const BOUNCE: u32 = 0x1000_ee88;
/// The OEF2 of the reels' textures and sounds.
pub const REEL_OEF2: u32 = 0x1001_3c50;
/// The reels' time limit (seconds) and the timer's place.
const LIMIT: f32 = 20.0;
const TIMER_PLACE: (i16, i16) = (0x138, 0x81);
/// The circle in the pad word.
const CIRCLE: u16 = 0x20;

/// One reel (7 words): its strip ({count, symbols}), place (16.16: the symbol is the high half), speed, frame
/// counter, stop place, its blink step (+0x14, the draw's) and state (0 stopped, 1 speeding up, 2 spinning, 3
/// stopping, 4 bouncing).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reel {
    pub strip: u32,
    pub place: i32,
    pub speed: i32,
    pub counter: i32,
    pub stop: i32,
    pub blink: i32,
    pub state: i32,
}

/// A group of three reels (0x78 at 1014cf28): its top speed, x and y on the screen (512 × 416), counter, the
/// reel to stop next, state (0 sliding in … 4 done), the plate's fade, won, shown.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReelGroup {
    pub reels: [Reel; 3],
    pub top: i32,
    pub x: i32,
    pub y: i32,
    pub counter: i32,
    pub turn: i32,
    pub state: i32,
    pub plate: i32,
    pub won: bool,
    pub shown: bool,
}

/// A result to play (+0xebf4): its kind (MsSetReelResult's result), hits and targets (indices in the effect's
/// target list, −1 the actor).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResultEntry {
    pub kind: u8,
    pub hits: u8,
    pub targets: Vec<i8>,
}

/// The reel game's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReelGame {
    /// The window's frame count ([1014ced8]), state ([1014d18c]), the pause set ([1014cee4]), the reel window
    /// drawn ([10332648]), the dim task ([10332644]).
    pub window_count: i32,
    pub window_state: i32,
    pub paused: bool,
    pub drawing: bool,
    pub dim: bool,
    /// The groups' sets ([1014d108]), the groups, the current one ([1014d118]), the game's state ([1014d120]),
    /// the reels' task ([1033264c]).
    pub sets: Vec<i32>,
    pub groups: Vec<ReelGroup>,
    pub current: usize,
    pub game_state: i32,
    pub reel_task: bool,
    /// The pad's buttons newly down this frame ([10337a78]).
    pub pad: u16,
    /// The timeline's chain (+0xeca0), the results, the next, the end.
    pub chain: i32,
    pub results: Vec<ResultEntry>,
    pub next: usize,
    pub playing: Option<usize>,
    pub done: bool,
    /// The actor's place and facing (+0x2f80, +0xebf0).
    pub place: [f32; 4],
    pub facing: f32,
}

/// A turn wrapped into ±π.
fn wrap(v: f32) -> f32 {
    if v > std::f32::consts::PI {
        v - 6.283_185_5
    } else if v < -std::f32::consts::PI {
        v + 6.283_185_5
    } else {
        v
    }
}

/// The reel's functions the timeline names (op 7 / 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReelStep {
    /// 10001650: the window armed; 100016c0: its frame (the reel game); 100017b0: its end.
    Arm,
    Window,
    Disarm,
}

impl ReelStep {
    pub fn of(addr: u32) -> Option<ReelStep> {
        Some(match addr {
            0x1000_1650 => ReelStep::Arm,
            0x1000_16c0 => ReelStep::Window,
            0x1000_17b0 => ReelStep::Disarm,
            _ => return None,
        })
    }
}

impl Effect {
    fn reels<'a>(&self, od: &'a mut OverdriveState) -> &'a mut ReelGame {
        od.reels.get_or_insert_with(Default::default)
    }

    /// The set-up (10007920 with 10006c90 / 10006d00): the actor's weapon textures' bases (image 0x3c00, CLUT
    /// 12000, then both put back: −1), its place and facing (3π/2 less its facing, wrapped), the display bits 4,
    /// the reels' textures; the timeline (kind 1), the sprites (kind 0) and the parts (kind 2).
    pub(super) fn reels_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions.done = true;
        let mut g = ReelGame::default();
        if let Some(api) = h.api.as_deref_mut() {
            let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
            api.set_texture_base(weapon, false, -1, 0x3c00);
            api.set_texture_base(weapon, true, -1, 12000);
            api.set_texture_base(weapon, false, -1, -1);
            api.set_texture_base(weapon, true, -1, -1);
            let handle = t.frame.targets.attacker_handle;
            let p = api.chr_position(handle);
            g.place = [p[0], p[1], p[2], 1.0];
            g.facing = wrap(4.712_389 - api.chr_facing(handle));
            api.display_set(4);
        }
        log::trace!(
            "effect {}: the reels' textures (OEF2 {REEL_OEF2:#x} kind 2, 0x16) are the HD folder's",
            self.magic
        );
        od.reels = Some(Box::new(g));
        od.sprites = Some(super::timeline::SpritePool::with_size(0x200));
        t.frame.tasks.add(1, Job::ReelScript);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::OverdriveParts);
    }

    /// The timeline task (10007a50): the pad read (1000a310: pad 0's buttons newly down); the chain's state: 0
    /// the reel game's script; 1 its frame until it ends, then the magic camera again (0xa1c) and the results
    /// read (10006ba0) → 2: the next result's script (by its kind) → 3: its frame until it ends, then the next or,
    /// with none left, the end (the pause off, the motion ended: 10006dd0). The motions each frame (10008330).
    pub(super) fn reels_script(&mut self, t: &mut Toolkit, h: &mut Host) -> super::sdk::TaskEnd {
        use super::sdk::TaskEnd;
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Keep };
        let pad = h.api.as_deref().map_or(0, |a| a.pad_pressed(0));
        self.reels(&mut od).pad = pad;
        let mut out = TaskEnd::Keep;
        loop {
            match self.reels(&mut od).chain {
                0 => {
                    od.script = Script { pc: MAIN_SCRIPT, ..Script::default() };
                    self.reels(&mut od).chain = 1;
                    break;
                }
                1 => {
                    if !self.step_overdrive_script(t, &mut od, h) {
                        break;
                    }
                    let actor = t.frame.targets.attacker;
                    if let Some(api) = h.api.as_deref_mut() {
                        api.restart_magic_camera(actor);
                    }
                    self.reels_collect(t, &mut od, h);
                    self.reels(&mut od).chain = 2;
                    break;
                }
                2 => {
                    let g = self.reels(&mut od);
                    let Some(entry) = g.results.get(g.next).cloned() else {
                        log::error!(
                            "GAP: effect {}: no reel result to play (the original runs the table's empty script)",
                            self.magic
                        );
                        self.reels_end(t, &mut od, h);
                        out = TaskEnd::Free;
                        break;
                    };
                    g.playing = Some(g.next);
                    g.next += 1;
                    g.chain = 3;
                    let pc = self.space.u32(RESULT_SCRIPTS + u32::from(entry.kind) * 4);
                    od.script = Script { pc, ..Script::default() };
                }
                _ => {
                    if !self.step_overdrive_script(t, &mut od, h) {
                        break;
                    }
                    let g = self.reels(&mut od);
                    if g.results.len() <= g.next {
                        g.done = true;
                        self.reels_end(t, &mut od, h);
                        out = TaskEnd::Free;
                        break;
                    }
                    g.chain = 2;
                    break;
                }
            }
        }
        if !self.reels(&mut od).done {
            self.step_motions(t, &mut od, h);
        }
        t.overdrive = Some(od);
        out
    }

    /// 10006dd0: the pause off; the motion ended unless the record's own motions run (+0x1014ce0c).
    fn reels_end(&mut self, _t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = true;
        if let Some(api) = h.api.as_deref_mut() {
            api.set_effect_pause(false);
            if !od.motions.done && od.motions.mode != 1 {
                api.end_motion(od.motions.slot, 0);
            }
        }
        od.motions.done = true;
    }

    /// 10006ba0: the four re-commands read back (0xa14): each with a result its kind, hits and targets (their
    /// indices in the effect's target list).
    fn reels_collect(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let actor = t.frame.targets.attacker;
        let slots = t.frame.targets.slots.clone();
        let mut results = Vec::new();
        for n in 0..4 {
            let Some(api) = h.api.as_deref_mut() else { break };
            let (hits, result, targets) = api.reel_read(actor, n);
            if result == 0 {
                continue;
            }
            let indices = targets
                .iter()
                .take(usize::from(hits))
                .map(|&s| slots.iter().position(|&x| x == s).map_or(-1, |i| i as i8))
                .collect();
            results.push(ResultEntry { kind: result, hits, targets: indices });
        }
        self.reels(od).results = results;
    }

    /// A reel function by its step.
    pub(super) fn reel_step(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, s: ReelStep) {
        match s {
            ReelStep::Arm => self.reels_arm(od, h),
            ReelStep::Window => self.reels_window(t, od, h),
            ReelStep::Disarm => {
                // 100017b0: the pause off, the dim task gone.
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_effect_pause(false);
                }
                self.reels(od).dim = false;
            }
        }
    }

    /// 10001650: the window's count 10, state 0, no pause yet, not drawn; the dim task (100013f0); both focus
    /// channels off (Sg_SetFocus(0 / 1, 0)).
    fn reels_arm(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let g = self.reels(od);
        g.window_count = 10;
        g.window_state = 0;
        g.paused = false;
        g.drawing = false;
        g.dim = true;
        if let Some(api) = h.api.as_deref_mut() {
            api.set_focus(0, 0);
            api.set_focus(1, 0);
        }
    }

    /// The dim task's frame (100013f0, a frame-final like the other windows' dim): the effect paused once; the
    /// screen's dim (10 − count) · 64 / 10 and (10 − count) · 128 / 10 in three UI rectangles; while drawn the
    /// reel window (0xa28). The drawing is not ported yet.
    pub(super) fn reels_dim(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let g = self.reels(od);
        if !g.dim {
            return;
        }
        if !g.paused {
            g.paused = true;
            if let Some(api) = h.api.as_deref_mut() {
                api.set_effect_pause(true);
            }
        }
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
            log::error!(
                "GAP: effect {}: the reel window's dim and the reels' drawing (graphicDrawUIElement, 0xa28) are not drawn",
                self.magic
            );
        }
    }

    /// 100016c0 (the timeline's callback): 0 the count down, then the reel window prepared and opened (0xa3c,
    /// 0xa40), drawn → 1 once its scene has played (0xa30) the reels start (100017e0) → 2 the reel game
    /// (10001f30) until done, then the window closed (0xa24), not drawn → 3 the count up to 10, then the timeline
    /// on.
    fn reels_window(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        use crate::battle::limit_windows::ReelCall;
        match self.reels(od).window_state {
            0 => {
                let g = self.reels(od);
                g.window_count -= 1;
                if g.window_count < 1 {
                    g.drawing = true;
                    g.window_state = 1;
                    if let Some(api) = h.api.as_deref_mut() {
                        api.reel_call(ReelCall::Prepare);
                        api.reel_call(ReelCall::Open);
                    }
                }
            }
            1 => {
                if h.api.as_deref().is_some_and(|a| a.reel_window_ready()) {
                    self.reels_start(t, od, h);
                    self.reels(od).window_state = 2;
                }
            }
            2 => {
                if self.reels_game(t, od, h) {
                    if let Some(api) = h.api.as_deref_mut() {
                        api.reel_call(ReelCall::Close);
                    }
                    let g = self.reels(od);
                    g.drawing = false;
                    g.window_count = 0;
                    g.window_state = 3;
                }
            }
            3 => {
                let g = self.reels(od);
                g.window_count += 1;
                if g.window_count > 9 {
                    g.window_state = 4;
                    od.script.state = ScriptState::Running;
                }
            }
            _ => {}
        }
    }

    /// 100017e0: the reels by the command (0xa18: set [1000eca8 + kind · 4]), one group, its state 0, the reels'
    /// task on.
    fn reels_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let actor = t.frame.targets.attacker;
        let kind = h.api.as_deref().map_or(0, |a| a.reel_kind(actor));
        let set = self.space.u32(SETS + kind as u32 * 4) as i32;
        let g = self.reels(od);
        g.sets = vec![set];
        g.groups = vec![ReelGroup::default(); 1];
        g.current = 0;
        g.game_state = 0;
        g.reel_task = true;
    }

    /// 10001f30: the current group set up (10001870), its frames (10001c10) until done, the next group or, with
    /// none left, the results (10001fc0) and the reels' task gone; true then.
    fn reels_game(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> bool {
        match self.reels(od).game_state {
            0 => {
                self.reels_group_set_up(od);
                self.reels(od).game_state = 1;
                false
            }
            1 => {
                if self.reels_group_frame(od, h) {
                    let g = self.reels(od);
                    g.game_state = if g.current + 1 < g.groups.len() { 0 } else { 2 };
                    g.current += 1;
                }
                false
            }
            _ => {
                self.reels_result(t, od, h);
                self.reels(od).reel_task = false;
                true
            }
        }
    }

    /// 10001870: the current group's three strips by its set (1000eae8 / 1000ec74 / 1000eed8 / 1000ec5c, each
    /// reel's 8 bytes on), its top speed 0x3000, x 512, y 0xa2, 15 frames to slide in, state 0, shown.
    fn reels_group_set_up(&mut self, od: &mut OverdriveState) {
        let g = self.reels(od);
        let i = g.current;
        let set = g.sets.get(i).copied().unwrap_or(0);
        let strips = STRIPS[usize::try_from(set).ok().filter(|&s| s < 4).unwrap_or(0)];
        let group = &mut g.groups[i];
        *group = ReelGroup {
            reels: std::array::from_fn(|k| Reel { strip: strips + 8 * k as u32, ..Reel::default() }),
            top: 0x3000,
            x: 0x200,
            y: 0xa2,
            counter: 15,
            shown: true,
            ..ReelGroup::default()
        };
    }

    /// A reel strip's symbol count and symbol `k`.
    fn strip_count(&self, strip: u32) -> i32 {
        self.space.u32(strip) as i32
    }
    fn strip_symbol(&self, strip: u32, k: i32) -> u8 {
        self.space.u8(self.space.u32(strip + 4) + k as u32)
    }

    /// The symbol after the reel's place (its high half + 1, wrapping).
    fn reel_symbol(&self, r: &Reel) -> u8 {
        let mut k = (r.place >> 16) + 1;
        if self.strip_count(r.strip) <= k {
            k = 0;
        }
        self.strip_symbol(r.strip, k)
    }

    /// 10001c10: the group's frame: 0 sliding in over 15 frames (a quartic, x 512 → 166), then the timer reset,
    /// set to 20 s at (0x138, 0x81), stopped and started (0xa38, 0xa44, 0xa48, 0xa4c, 0xa50), x 0xa6, the reels
    /// spun up (100019b0) → 1: the reels (100019f0) until all stopped, the timer stopped (0xa58); a win (10001b90:
    /// three equal symbols) plays its sound (10008610) and "bgood" (0xa54), 1 frame, else 5 → 2: (a win waits for
    /// "bgood") the frames, then the timer off (0xa20), 10 frames → 3: sliding out (166 → −231), then not shown,
    /// the plate 8, x 0xb5 → 4: done (true).
    fn reels_group_frame(&mut self, od: &mut OverdriveState, h: &mut Host) -> bool {
        use crate::battle::limit_windows::ReelCall;
        let i = self.reels(od).current;
        let state = self.reels(od).groups[i].state;
        match state {
            0 => {
                let grp = &mut self.reels(od).groups[i];
                grp.counter -= 1;
                if grp.counter < 1 {
                    grp.x = 0xa6;
                    for r in &mut grp.reels {
                        r.speed = 0;
                        r.counter = 0x14;
                        r.state = 1;
                    }
                    grp.state = 1;
                    if let Some(api) = h.api.as_deref_mut() {
                        api.reel_call(ReelCall::TimerReset);
                        api.reel_call(ReelCall::SetTimer(LIMIT));
                        api.reel_call(ReelCall::TimerPlace(TIMER_PLACE.0, TIMER_PLACE.1));
                        api.reel_call(ReelCall::TimerStop);
                        api.reel_call(ReelCall::TimerStart);
                    }
                    return false;
                }
                let t = grp.counter as f32 / 15.0;
                let u = 1.0 - t;
                let (u2, t2) = (u * u, t * t);
                let f = ((u2 * u2 * 0.0 - u * t * u2 * 4.0 * 0.05) - t2 * u2 * 4.0 * 0.1)
                    + t2 * u * t * 4.0 * 0.2
                    + t2 * t2;
                grp.x = ((1.0 - f) * 166.0 + f * 512.0) as i32;
                false
            }
            1 => {
                if self.reels_spin(od, h) {
                    if let Some(api) = h.api.as_deref_mut() {
                        api.reel_call(ReelCall::TimerStop);
                    }
                    let won = {
                        let grp = &self.reels(od).groups[i];
                        let s = grp.reels.map(|r| self.reel_symbol(&r));
                        s[0] == s[1] && s[0] == s[2]
                    };
                    let grp = &mut self.reels(od).groups[i];
                    grp.won = won;
                    grp.state = 2;
                    if won {
                        grp.counter = 1;
                        // 10008610: the win's sound (OEF2 kind 6 entry 1).
                        let record = super::relocate::oef2_get(&self.space, REEL_OEF2, 6, 1);
                        let sound = super::sdk::EffectSound::of(&self.space, record);
                        if let Some(api) = h.api.as_deref_mut() {
                            api.sound_on(sound, 0x40, 0x100);
                            api.reel_call(ReelCall::Good);
                        }
                    } else {
                        grp.counter = 5;
                    }
                }
                false
            }
            2 => {
                let good = h.api.as_deref().is_some_and(|a| a.reel_good_done());
                let grp = &mut self.reels(od).groups[i];
                if !grp.won || good {
                    grp.counter -= 1;
                    if grp.counter < 1 {
                        grp.counter = 10;
                        grp.state = 3;
                        if let Some(api) = h.api.as_deref_mut() {
                            api.reel_call(ReelCall::TimerOff);
                        }
                    }
                }
                false
            }
            3 => {
                let grp = &mut self.reels(od).groups[i];
                grp.counter -= 1;
                if grp.counter < 1 {
                    grp.shown = false;
                    grp.plate = 8;
                    grp.x = 0xb5;
                    grp.state = 4;
                    return false;
                }
                let t = grp.counter as f32 / 10.0;
                let u = 1.0 - t;
                let (u2, t2) = (u * u, t * t);
                let f = u * t * u2 * 4.0 * 0.6
                    + u2 * u2 * 0.0
                    + t2 * u2 * 4.0 * 0.9
                    + t2 * u * t * 4.0 * 0.999
                    + t2 * t2;
                grp.x = ((1.0 - f) * -231.0 + f * 166.0) as i32;
                false
            }
            _ => true,
        }
    }

    /// 100019f0: each reel's frame: 1 speeding up over 20 frames, 2 spinning; on its turn the circle or the
    /// timer at 0 stops it (its sound: OEF2 kind 6 entry 0) → 3 on to the next symbol, snapped → 4 the bounce
    /// (1000ee88 by the frames left) → 0. Below 0 the place wraps by the strip. True with all three stopped.
    fn reels_spin(&mut self, od: &mut OverdriveState, h: &mut Host) -> bool {
        let i = self.reels(od).current;
        let pad = self.reels(od).pad;
        let left = h.api.as_deref().map_or(0.0, |a| a.reel_time_left());
        let mut stopped = 0;
        let mut snapped = false;
        for k in 0..3 {
            let grp = self.reels(od).groups[i];
            let mut r = grp.reels[k];
            let mut state = r.state;
            if state == 0 {
                stopped += 1;
            }
            if state == 1 {
                r.counter -= 1;
                if r.counter < 1 {
                    r.place -= grp.top;
                    r.state = 2;
                    r.speed = grp.top;
                } else {
                    let v = ((0x14 - r.counter) * grp.top) / 0x14;
                    r.place -= v;
                    r.speed = v;
                }
            }
            if state == 2 {
                if grp.turn == k as i32 && (pad & CIRCLE != 0 || left == 0.0) {
                    let record = super::relocate::oef2_get(&self.space, REEL_OEF2, 6, 0);
                    let sound = super::sdk::EffectSound::of(&self.space, record);
                    if let Some(api) = h.api.as_deref_mut() {
                        api.sound_on(sound, 0x40, 0x100);
                    }
                    r.state = 3;
                    state = 3;
                } else {
                    r.place -= r.speed;
                }
            }
            if state == 3 {
                let low = r.place & 0xffff;
                if low <= r.speed {
                    let at = r.place - low;
                    r.place = at;
                    r.stop = at;
                    r.counter = 8;
                    r.state = 4;
                    snapped = true;
                    state = 4;
                } else {
                    r.place -= r.speed;
                }
            }
            if state == 4 {
                r.counter -= 1;
                if r.counter < 1 {
                    r.place = r.stop;
                    r.speed = 0;
                    r.state = 0;
                } else {
                    r.place = self.space.u32(BOUNCE + r.counter as u32 * 4) as i32 + r.stop;
                }
            }
            if r.place < 0 {
                r.place += self.strip_count(r.strip) * 0x10000;
            }
            self.reels(od).groups[i].reels[k] = r;
        }
        if snapped {
            self.reels(od).groups[i].turn += 1;
        }
        stopped > 2
    }

    /// 10001fc0: each group's three symbols (after each reel's place; 0xff for the groups not played) to
    /// MsSetReelResult with the time left and the limit (0xca0).
    fn reels_result(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let mut symbols = [[0xffu8; 3]; 4];
        let groups = self.reels(od).groups.clone();
        for (n, grp) in groups.iter().enumerate().take(4) {
            symbols[n] = grp.reels.map(|r| self.reel_symbol(&r));
        }
        let actor = t.frame.targets.attacker;
        if let Some(api) = h.api.as_deref_mut() {
            let left = api.reel_time_left();
            api.reel_result(actor, symbols, left, LIMIT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// magic_0565 loads with all its programs; the reel game's script (0x1000eb1c) names only ported functions.
    #[test]
    fn the_reel_game_script_names_ported_functions() {
        use super::super::overdrives::Overdrive;
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let file = vfs.read("FFX/magic_0565.dll").unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(565, &dll).expect("effect 0565 loads");
        assert!(e.missing.is_empty(), "programs missing: {:?}", e.missing);
        let mut pc = MAIN_SCRIPT;
        loop {
            let op = e.space.u16(pc);
            let word = |k: u32| e.space.u32(pc + 4 * k);
            pc += match op {
                0 | 37 => 4,
                7 | 8 => {
                    assert!(Overdrive::Reels.handler(word(1)).is_some(), "function {:#x}", word(1));
                    8
                }
                12 => break,
                _ => panic!("opcode {op} at {pc:#x}"),
            };
        }
        assert_eq!(e.space.u32(SETS + 3 * 4), 3);
    }

    #[test]
    fn the_steps_are_the_files() {
        assert_eq!(ReelStep::of(0x1000_16c0), Some(ReelStep::Window));
        assert_eq!(ReelStep::of(0x1000_2000), None);
        assert!((wrap(4.0) - (4.0 - 6.283_185_5)).abs() < 1e-6);
    }
}
