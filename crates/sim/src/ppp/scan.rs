//! Scan's effect (magic_0020, its own driver): the bodies but its targets hidden, the scene darkened, the scan
//! grid faded in over the screen, then the Libra window opened on the first target until the player closes it,
//! and all of it faded back. Trace: re/spec/libra-window.md (decomp work/decomp/magic0020).
//!
//! Its work runs as four schedules of steps (10002dd0: an entry from its start frame on, its start, run and end
//! callbacks; a run answer of 0 ends one of length −1), stepped by the frame-final callback (100012e0).

use super::Part;
use super::driver::{Effect, Host, rigid_inverse};
use super::sdk::EffectSound;
use crate::chr::elements::{IDENTITY, apply4, mul};

/// What a schedule entry runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The two rings' parts (100016e0 / 100017b0, 100013d0 / 10001470, 100016b0).
    RingA,
    RingB,
    /// 10001080: the grid's step every 5 frames, to 7.
    GridStep,
    /// 100010d0: the scene darkened to half and back.
    Darken,
    /// 10001180: the grid's fade.
    Grid,
    /// 10001000 / 10001030 / 10001060: the Libra window.
    Libra,
}

/// A schedule (0x110 bytes: its frame, entry count, entries on, their flags, its table).
#[derive(Debug, Clone, PartialEq)]
struct Schedule {
    frame: i32,
    on: u32,
    entries: Vec<(i32, i32, Step, bool)>,
}

impl Schedule {
    fn new(entries: &[(i32, Step)]) -> Schedule {
        Schedule {
            frame: 0,
            on: entries.len() as u32,
            entries: entries.iter().map(|&(s, k)| (s, -1, k, true)).collect(),
        }
    }
}

/// The driver's state (the file's globals).
#[derive(Debug, Clone, PartialEq)]
pub struct Scan {
    id: u32,
    /// The target link list (e818, count 974c), their handles (696c0) and the first's weapons' (695c4 / 695c8).
    targets: Vec<u8>,
    handles: Vec<u32>,
    weapons: [u32; 2],
    /// The scan plays (695d4): the hits turn on Scan or the first target already has it.
    plays: bool,
    /// The ready sequence's stages (695b4, 695d0, 695bc, 695b8).
    not_busy: bool,
    ready_sent: bool,
    moving: bool,
    set_up: bool,
    /// The final callback on (0x5e4).
    final_on: bool,
    /// The grid's fade (695b0), the darkening (695cc), the closing (695c0), the grid's step (ea58), done (e814),
    /// the frames waited for the end (e6f0).
    fade: f32,
    dark: f32,
    closing: bool,
    grid_step: i32,
    done: bool,
    waited: u32,
    /// The schedules e700 (ring A), e5c0 (ring B), e820 (step, darken, grid), e940 (Libra).
    schedules: [Schedule; 4],
    /// The OEF2's sound record 0 (0xb3c(file, 6, 0)).
    sound: Option<EffectSound>,
    /// The draw situation's gap has been said.
    situation_said: bool,
    z_clear_said: bool,
    /// The rings' particle parts (DLL 100694b0 and 10069530).
    rings: [Part; 2],
}

const OEF2: u32 = 0x1000_5020;
/// Ring B's depth and how far it sinks next (DLL 10068d70, 100690c8: 70 and 1 in the file).
const RING_DEPTH: u32 = 0x1006_8d70;
const RING_SINK: u32 = 0x1006_90c8;
/// The rings' scale (0.1319) and ring A's across (0.1759).
const RING_SCALE: u32 = 0x3e07_2325;
const RING_A_ACROSS: u32 = 0x3e34_2edc;

impl Scan {
    pub fn new() -> Scan {
        Scan {
            id: 0,
            targets: Vec::new(),
            handles: Vec::new(),
            weapons: [0; 2],
            plays: false,
            not_busy: false,
            ready_sent: false,
            moving: false,
            set_up: false,
            final_on: false,
            fade: 0.0,
            dark: 0.0,
            closing: false,
            grid_step: 0,
            done: false,
            waited: 0,
            schedules: [
                Schedule::new(&[(0, Step::RingA)]),
                Schedule::new(&[(0xf, Step::RingB)]),
                Schedule::new(&[(0x50, Step::GridStep), (0x64, Step::Darken), (0, Step::Grid)]),
                Schedule::new(&[(0x5a, Step::Libra)]),
            ],
            sound: None,
            situation_said: false,
            z_clear_said: false,
            rings: Default::default(),
        }
    }
}

impl Default for Scan {
    fn default() -> Scan {
        Scan::new()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Call {
    Start,
    Run,
    End,
}

impl Effect {
    /// 10001a10 (the start, with the effect's id): the sounds cued, the target link list and its handles, the
    /// first target's weapons, whether the scan plays.
    pub(super) fn scan_start(&mut self, s: &mut Scan, h: &mut Host, id: u32) {
        let Some(api) = h.api.as_deref_mut() else {
            log::error!("GAP: effect {}: a battle effect's driver runs without the battle", self.magic);
            return;
        };
        *s = Scan::new();
        s.id = id;
        log::trace!("effect {}: its textures (7e4830) come from its HD texture folder", self.magic);
        api.sounds_cue(&EffectSound::sequences(&self.space, OEF2, 0, 1000), 0x2000);
        s.sound = Some(EffectSound::of(&self.space, super::relocate::oef2_get(&self.space, OEF2, 6, 0)));
        let attacker = id as u8;
        s.targets = api.target_link_list(attacker);
        s.handles = s.targets.iter().map(|&t| api.chr_handle(t)).collect();
        let first = s.targets.first().copied().unwrap_or(0xff);
        s.weapons = [api.weapon_handle(first, 0), api.weapon_handle(first, 1)];
        // (0x5c8: the focus channels 0 and 1 kept; the file never puts them back.)
        let falls = api.damage_status(attacker, first);
        let scanned = api.status_word_b(first) & 1 != 0;
        s.plays = falls.words_on[1] & 1 != 0 || scanned;
    }

    /// 10001d90 (MsEffectFree): 0xd38 and the light colour back to white.
    pub(super) fn scan_stop(&mut self, _s: &mut Scan, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        log::error!(
            "GAP: effect 20: 0xd38 (6578e0: the characters' cluster back in the scene's first world) is not ported"
        );
        api.set_light_colour([1.0; 3]);
    }

    /// 10001e00 (entry 3, ticking frames): the ready sequence; then, when the scan plays, the set-up once: the
    /// final callback on, the draw situations, the monsters hidden but the targets.
    pub(super) fn scan_run(&mut self, s: &mut Scan, h: &mut Host) {
        if !h.ticking {
            return;
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        if !s.not_busy {
            if api.busy() {
                return;
            }
            s.not_busy = true;
        }
        if !s.ready_sent {
            s.ready_sent = true;
            api.effect_ready(s.id, 1);
        }
        if !s.moving {
            if api.motion_level(s.id) < 1 {
                return;
            }
            s.moving = true;
        }
        if !s.plays || s.set_up {
            return;
        }
        s.final_on = true;
        log::trace!("effect 20: 0x5f4 (op_wot_triger 1) is the PS2's texture upload switch");
        for &hd in s.handles.iter().chain(s.weapons.iter().filter(|&&w| w != 0)) {
            api.set_draw_situation(hd, 1);
        }
        for m in api.battle_list(0x10) {
            api.set_visible(m, 2, 0);
        }
        for &t in &s.targets {
            api.set_visible(t, 2, 1);
        }
        // (0x5b8 / 0x5b4 / 0x5b0 / 0x348 / 0x514 read the first target's centre, size and root into the file's
        // own words 1006ea60, 1006e5a4, 1006ea54, 1006e6e0 and 1006965c: nothing of the file reads them.)
        s.set_up = true;
    }

    /// 10002120 (entry 4) and the frame-final callback after it (100012e0): without the scan the hits land and
    /// the effect ends; with it the schedules run until the grid's fade-out, then they end and the scene is put
    /// back.
    pub(super) fn scan_draw(&mut self, s: &mut Scan, h: &mut Host) {
        if !s.moving {
            return;
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        if !s.plays {
            api.set_damage_all(s.id as u8, -5, 0);
            api.effect_done(s.id);
            return;
        }
        if !s.done {
            if s.waited == 0
                && let Some(sound) = s.sound
            {
                api.sound_on(sound, 0x40, 0x100);
            }
            s.waited += 1;
        } else {
            for k in 0..4 {
                let entries = s.schedules[k].entries.clone();
                for (i, e) in entries.iter().enumerate() {
                    if e.3 {
                        self.scan_call(s, h, e.2, Call::End);
                        s.schedules[k].entries[i].3 = false;
                        s.schedules[k].on -= 1;
                    }
                }
            }
            s.final_on = false;
            let Some(api) = h.api.as_deref_mut() else { return };
            for &hd in s.handles.iter().chain(s.weapons.iter().filter(|&&w| w != 0)) {
                api.set_draw_situation(hd, 0);
            }
            for m in api.battle_list(0x10) {
                api.set_visible(m, 2, 1);
            }
            api.effect_done(s.id);
            return;
        }
        if s.final_on {
            self.scan_final(s, h);
        }
    }

    /// 100012e0: the focus channels off, the grid's schedule; with the grid in, the rest.
    fn scan_final(&mut self, s: &mut Scan, h: &mut Host) {
        if let Some(api) = h.api.as_deref_mut() {
            api.set_focus(0, 0);
            api.set_focus(1, 0);
        }
        self.scan_schedule(s, h, 2);
        if s.fade == 1.0 {
            if !s.z_clear_said {
                s.z_clear_said = true;
                log::error!(
                    "GAP: effect 20: op_zbuf_clear (0x4ec: the effects' depth cleared before the rings, \
                     updateVFXZBufClearRenderData) is not ported: the rings are drawn against the scene's depth"
                );
            }
            log::trace!("effect 20: the PS2 texture uploads (0x378, 0x5e8..0x5f0)");
            self.scan_schedule(s, h, 1);
            self.scan_schedule(s, h, 0);
            self.scan_schedule(s, h, 3);
        }
    }

    /// A ring's callbacks (100016e0 / 100017b0 for A, 100013d0 / 10001470 for B, 100016b0 the end of both).
    /// The start: the group's part (its second record for A, its first for B) started with the own flag up, at
    /// the zero point, its scale 0.1319 (A: 0.1759 across). The run: the part in front of the camera — the
    /// camera's inverse, scaled, moved along its depth by 72 (A, at half alpha) or by B's depth, which from its
    /// schedule's frame 0x4c on sinks by one more each frame with its alpha at 0.8 of the frame before; then the
    /// part's step with the own flag up: a finished part is freed and its entry ends. The end: the part freed.
    fn scan_ring(&mut self, s: &mut Scan, h: &mut Host, which: usize, call: Call) -> bool {
        let scale = f32::from_bits(RING_SCALE);
        let across = if which == 0 { f32::from_bits(RING_A_ACROSS) } else { scale };
        let mut part = std::mem::take(&mut s.rings[which]);
        let more = match call {
            Call::Start => {
                let group = self.group;
                let index = if which == 0 { 1 } else { 0 };
                self.run_part(h, true, &mut part, |r, p| {
                    let record = r.m.u32(r.m.u32(group + 0x10) + index * 4);
                    *p = Part::start(r, 0x1000, record);
                    p.place =
                        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, f32::from_bits(1), across, scale, scale, 1.0];
                });
                false
            }
            Call::Run => {
                let depth = if which == 0 {
                    part.colour[3] = 0x800;
                    72.0
                } else {
                    let mut depth = self.space.f32(RING_DEPTH);
                    if s.schedules[1].frame > 0x4b {
                        let sink = self.space.f32(RING_SINK);
                        depth -= sink;
                        self.space.set_f32(RING_SINK, sink + 1.0);
                        self.space.set_f32(RING_DEPTH, depth);
                        part.colour[3] = (f32::from(part.colour[3]) * 0.8) as i32 as u16;
                    }
                    depth
                };
                // 0xb4c / 0xb50: the frame's screen and view matrices; then the part's frame, camera and view.
                self.world = h.view;
                let inverse = rigid_inverse(&h.view);
                let mut sizes = IDENTITY;
                sizes[0] = across;
                sizes[5] = scale;
                sizes[10] = scale;
                let mut frame = mul(&inverse, &sizes);
                let along = apply4(&inverse, [0.0, 0.0, depth, 0.0]);
                for k in 0..3 {
                    frame[12 + k] += along[k];
                }
                self.frame = frame;
                self.camera = mul(&self.world, &self.frame);
                self.view = self.camera;
                let done = self.run_part(h, true, &mut part, |r, p| p.update(r, 0x30));
                if done {
                    self.run_part(h, false, &mut part, |r, p| p.free(r));
                }
                !done
            }
            Call::End => {
                self.run_part(h, false, &mut part, |r, p| p.free(r));
                true
            }
        };
        s.rings[which] = part;
        more
    }

    /// 10002dd0: a schedule's step.
    fn scan_schedule(&mut self, s: &mut Scan, h: &mut Host, k: usize) {
        if s.schedules[k].on == 0 {
            return;
        }
        for i in 0..s.schedules[k].entries.len() {
            let (start, len, step, on) = s.schedules[k].entries[i];
            let frame = s.schedules[k].frame;
            if !on || start > frame {
                continue;
            }
            if frame == start {
                self.scan_call(s, h, step, Call::Start);
            }
            let more = self.scan_call(s, h, step, Call::Run);
            let ended = if len == -1 { !more } else { frame == start - 1 + len };
            if ended {
                self.scan_call(s, h, step, Call::End);
                s.schedules[k].entries[i].3 = false;
                s.schedules[k].on -= 1;
                if s.schedules[k].on == 0 {
                    return;
                }
            }
        }
        if h.ticking {
            s.schedules[k].frame += 1;
        }
    }

    /// A schedule entry's callback: whether it goes on (a run's answer; 0x309 for none).
    fn scan_call(&mut self, s: &mut Scan, h: &mut Host, step: Step, call: Call) -> bool {
        let Some(api) = h.api.as_deref_mut() else { return false };
        match (step, call) {
            (Step::RingA, _) => return self.scan_ring(s, h, 0, call),
            (Step::RingB, _) => return self.scan_ring(s, h, 1, call),
            (Step::GridStep, Call::Run) => {
                if s.schedules[2].frame % 5 == 0 {
                    s.grid_step += 1;
                }
                s.grid_step = s.grid_step.clamp(0, 7);
                s.grid_step != 7
            }
            (Step::Darken, Call::Run) => {
                if s.closing {
                    s.dark = (s.dark - 0.033_333_335).max(0.0);
                } else {
                    s.dark = (s.dark + 0.033_333_335).min(1.0);
                }
                let v = 1.0 - s.dark * 0.5;
                api.set_light_colour([v; 3]);
                s.dark != 0.0
            }
            (Step::Grid, Call::Run) => {
                if !s.closing {
                    if s.schedules[2].frame > 5 {
                        s.fade = (s.fade + 0.025).min(1.0);
                    }
                } else {
                    s.fade = (s.fade - 0.025).max(0.0);
                }
                // 10002b00: the remaster's radial blur on (0xcd4(0)), white at the fade / 1.1 (0xcd8), scale 1
                // (0xcdc), its centre between the file's two corner offsets (0xce0); the PS2 sprite it fills in
                // goes nowhere.
                let corner = |at: u32| self.space.f32(at) * 4.0;
                let (x0, y0) = (corner(0x1006_9088) - 1.0, corner(0x1006_908c) - 1.0);
                let (x1, y1) = (corner(0x1006_9090) + 1.0, corner(0x1006_9094) + 1.0);
                let centre = [
                    ((x0 + x1) * 0.5 - 0.001_953_125) * 0.5 + 0.5,
                    ((y0 + y1) * 0.5 - f32::from_bits(0x3b31_3b14)) * 0.5 + 0.5,
                    0.0,
                    0.0,
                ];
                match h.et.as_deref_mut() {
                    Some(m) => {
                        m.blur_effect(0);
                        m.blur_params([1.0, 1.0, 1.0, s.fade / 1.1], [1.0, 1.0], centre);
                    }
                    None => {
                        log::error!("effect 20: the radial blur is asked for without the engine's ET machine")
                    }
                }
                if s.grid_step == 7 && !s.situation_said {
                    s.situation_said = true;
                    log::error!(
                        "GAP: effect 20: 0xd34 (65a550: the characters' cluster moved to the scene's second world, \
                         the draw situation's) is not ported: the renderer draws no draw situation"
                    );
                }
                if !s.closing {
                    return true;
                }
                for &hd in s.handles.iter().chain(s.weapons.iter().filter(|&&w| w != 0)) {
                    api.set_draw_situation(hd, 0);
                }
                s.done = true;
                false
            }
            (Step::Libra, Call::Start) => {
                api.libra_reset();
                api.libra_open(s.targets.first().copied().unwrap_or(0xff));
                false
            }
            (Step::Libra, Call::Run) => {
                if api.libra_state() == 5 {
                    s.closing = true;
                    return false;
                }
                true
            }
            (Step::Libra, Call::End) => {
                api.libra_close();
                false
            }
            (_, Call::Start | Call::End) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file loads with all its programs, and holds what the driver reads of it: the blur's corner offsets
    /// (DLL 10069088..) and the sound record 0 of its OEF2.
    #[test]
    fn the_file_holds_what_the_driver_reads() {
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        let file = vfs.read("FFX/magic_0020.dll").unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(20, &dll).expect("magic_0020 loads");
        assert!(e.missing.is_empty(), "programs missing: {:?}", e.missing);
        let corners: Vec<f32> = (0..4).map(|i| e.space.f32(0x1006_9088 + i * 4)).collect();
        assert_eq!(corners, [-0.001_953_125, 0.0, -0.001_953_125, 0.0]);
        let sound = EffectSound::of(&e.space, super::super::relocate::oef2_get(&e.space, OEF2, 6, 0));
        assert_eq!(sound.kind, 1, "the scan's sound is a sequence");
    }
}
