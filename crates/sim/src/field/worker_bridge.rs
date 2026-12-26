//! The worker records and the field's actors: a character worker takes its body's position before its turn, its
//! engine step hands the body a speed, a rise and a heading, and the other workers' positions and facings are what
//! the actors show.

use crate::workers::engine::Env;
use crate::workers::{self, Worker, p};

use super::{Actor, FieldState};

/// The engine's view of the field while one worker steps.
struct Bridge<'a> {
    actors: &'a mut Vec<Actor>,
    chrs: &'a mut [Option<crate::chr::Chr>],
    signals: Vec<u8>,
    once: Vec<u8>,
    /// Where bound map parts go: the binding's kind and id, the facing and the place.
    binds: Vec<(u8, u16, [f32; 4], [f32; 4])>,
    /// Camera points (the handle, the point): 8629c0's cam_set_vec(handle, 1, point) for a camera-bound worker.
    camera_points: Vec<(u32, [f32; 4])>,
}

impl Bridge<'_> {
    fn actor(&mut self, w: usize) -> &mut Actor {
        if self.actors.len() <= w {
            self.actors.resize(w + 1, Actor::default());
        }
        &mut self.actors[w]
    }
}

impl Bridge<'_> {
    fn chr(&self, w: usize) -> Option<&crate::chr::Chr> {
        self.chrs.get(w)?.as_ref()
    }
    fn chr_mut(&mut self, w: usize) -> Option<&mut crate::chr::Chr> {
        self.chrs.get_mut(w)?.as_mut()
    }
}

impl Env for Bridge<'_> {
    /// 872310 → Ch_SetPos3 (82b480): the previous place too, and the triangle looked up again.
    fn chr_set_pos(&mut self, w: usize, pos: [f32; 3]) {
        self.actor(w).pos = pos;
        if let Some(ch) = self.chrs.get_mut(w).and_then(Option::as_mut) {
            ch.set_pos(pos);
        }
    }
    fn chr_mode(&self, w: usize) -> i8 {
        self.chr(w).map_or(0, |ch| ch.i8(crate::chr::MOVE_MODE))
    }
    fn chr_set_speed(&mut self, w: usize, v: f32) {
        if let Some(ch) = self.chr_mut(w) {
            ch.set_f32(crate::chr::SPEED, v);
        }
    }
    fn chr_set_rise(&mut self, w: usize, v: f32) {
        if let Some(ch) = self.chr_mut(w) {
            ch.set_f32(crate::chr::VEL + 4, (f64::from(v) * 0.05) as f32);
        }
    }
    fn chr_set_dir(&mut self, w: usize, v: f32) {
        if let Some(ch) = self.chr_mut(w) {
            ch.set_f32(crate::chr::HEADING, v);
        }
    }
    fn chr_dir(&self, w: usize) -> f32 {
        self.chr(w).map_or(0.0, |ch| ch.f32(crate::chr::HEADING))
    }
    fn chr_turns_itself(&mut self, w: usize, on: bool) {
        if let Some(ch) = self.chr_mut(w) {
            ch.set_flag(crate::chr::AUTO_FACE, on);
        }
    }
    fn chr_yaw(&self, w: usize) -> f32 {
        self.chr(w).map_or(0.0, |ch| ch.f32(crate::chr::FACING))
    }
    fn chr_set_yaw(&mut self, w: usize, v: f32) {
        match self.chr_mut(w) {
            Some(ch) if ch.is_second() => crate::ffx2::body::take_facing(ch, v),
            Some(ch) => ch.set_facing(v),
            None => {}
        }
        self.actor(w).yaw = if v.is_finite() { v } else { 0.0 };
    }
    fn camera_point(&mut self, handle: u32, v: [f32; 4]) {
        self.camera_points.push((handle, v));
    }
    fn bind_place(&mut self, kind: u8, id: u16, rot: [f32; 4], pos: [f32; 4]) {
        self.binds.push((kind, id, rot, pos));
    }
    fn signal(&mut self, _w: usize, t: u8) {
        self.signals.push(t);
    }
    fn signal_once(&mut self, _w: usize, t: u8) {
        if !self.once.contains(&t) {
            self.once.push(t);
        }
    }
    fn path_point(&self, _table: u32, _cubic: bool, _t: f32) -> [f32; 3] {
        [0.0; 3]
    }
}

impl FieldState {
    /// The worker records the event's script sets up.
    pub fn setup_workers(&mut self, kinds: &[u8]) {
        self.workers.list = kinds.iter().enumerate().map(|(i, &k)| Worker::setup(k, i as u16)).collect();
        self.workers.turn_in_no_frames_is_done = self.rules().turn_in_no_frames_is_done;
    }

    /// Before a worker's turn (866800, for kind 1): it keeps where it was, a character worker takes its body's place
    /// (and a pending placement puts the body on the worker first), and the player's place moves on; the player's
    /// records the save's ground and place, and writes the autosave when one is due (graphicShowAutoSavePrompt
    /// 869e40).
    pub(super) fn worker_pre_run(&mut self, w: usize, save: &mut [u8]) {
        let Some(wk) = self.workers.list.get(w) else { return };
        if wk.kind == 1 && wk.chr_bound() && wk.u16(workers::PLACE) & 1 != 0 {
            let pos = wk.position();
            let story = save.get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
            if wk.u16(workers::BIND_ID) == 0x20e5 && (0x5be..0x5ce).contains(&story) {
                log::error!(
                    "GAP: body 0x20e5's placement at story {story:#x}: 866800 drops it 0.1 unless the level's name \
                     hash (or the previous level's) is 0x1cd6; the hash is not ported"
                );
            }
            self.place_body(w, [pos[0], (f64::from(pos[1]) - 0.1) as f32, pos[2]]);
            let wk = &mut self.workers.list[w];
            wk.set_u16(workers::PLACE, wk.u16(workers::PLACE) & 0xfffe);
        }
        let body =
            self.chrs.get(w).and_then(Option::as_ref).map(|ch| (ch.pos(), ch.u8(crate::chr::MOVE_MODE)));
        let wk = &mut self.workers.list[w];
        if wk.pos().is_none() {
            return;
        }
        let pos = wk.position();
        for (k, v) in pos.into_iter().enumerate() {
            wk.set_pf(p::PREV + k as u32 * 4, v);
        }
        if wk.chr_bound()
            && let Some((bp, mode)) = body
        {
            wk.set_position(bp);
            wk.set_u8(0xac, mode);
        }
        if self.workers.sys.player == w as i16 {
            let pos = self.workers.list[w].position();
            let s = &mut self.workers.sys;
            s.player_prev = s.player_pos;
            s.player_pos = [pos[0], pos[1], pos[2], 1.0];
            // The save's ground (+0x10: the body's ground flags' bits 7–8) and place (+0xe: AtelSetSaveDicIndex
            // with bits 11–12); without a body both by 0. With one, the autosave when due (647e10).
            let body = self.workers.list[w].u32(workers::CHR) != 0;
            let flags = if body {
                self.chrs.get(w).and_then(Option::as_ref).map_or(0, |ch| ch.u32(0x828))
            } else {
                0
            };
            if let Some(b) = save.get_mut(0x10) {
                *b = (flags >> 7 & 3) as u8;
            }
            let place = self.area_word(flags >> 11 & 3);
            if let Some(b) = save.get_mut(0xe..0x10) {
                b.copy_from_slice(&place.to_le_bytes());
            }
            if body && let Some(file) = self.globals.autosave.player_turn() {
                self.autosave_file = Some(file);
            }
        }
        // 869df0: a worker whose placement word asks for it (bit 2) takes its body's heading while a battle's end
        // holds the workers, and faces along it.
        let wk = &self.workers.list[w];
        if wk.kind == 1
            && wk.u16(workers::PLACE) & 4 != 0
            && self.workers.sys.holds & workers::holds::BATTLE_END != 0
        {
            let heading = wk
                .chr_bound()
                .then(|| self.chrs.get(w).and_then(Option::as_ref).map(|ch| ch.f32(crate::chr::HEADING)))
                .flatten();
            let wk = &mut self.workers.list[w];
            if let Some(h) = heading {
                wk.set_pf(p::DIR_YAW, h);
            }
            wk.set_pf(p::YAW, wk.pf(p::DIR_YAW));
        }
    }

    /// A worker's engine step after its turn; returns the signal types it raises.
    pub(super) fn worker_engine_step(&mut self, w: usize, level: u8) -> Vec<u8> {
        if w >= self.workers.list.len() {
            return Vec::new();
        }
        self.workers.list[w].set_u8(workers::LEVEL, level);
        self.workers.sys.player = self.player.map_or(-1, |p| p as i16);
        self.workers.sys.talk_reach = self.talk_reach;
        let mut bridge = Bridge {
            actors: &mut self.actors,
            chrs: &mut self.chrs,
            signals: Vec::new(),
            once: Vec::new(),
            binds: Vec::new(),
            camera_points: Vec::new(),
        };
        self.workers.step(w, &mut bridge);
        let mut out = bridge.signals;
        out.extend(bridge.once);
        for (kind, id, rot, pos) in bridge.binds {
            self.keyframes.place(self.map_objects.as_deref(), kind, id, rot, pos);
        }
        // The camera's side 1 (the eye) fixed at the drifted point, as the place natives do (place_worker).
        for (handle, v) in bridge.camera_points {
            self.cam.set_vec(handle, 1, v);
        }
        // Only the signal types the worker's mask lets through.
        let mask = self.workers.list[w].u8(workers::SIGNAL_MASK);
        out.retain(|&t| mask & (1 << t) != 0);
        self.show_worker(w);
        out
    }

    /// The actor shows a worker that has no body of its own where the worker is and how it faces.
    pub(super) fn show_worker(&mut self, w: usize) {
        let Some(wk) = self.workers.list.get(w) else { return };
        if wk.chr_bound() || wk.pos().is_none() {
            return;
        }
        let (pos, yaw) = (wk.position(), wk.pf(p::YAW));
        let a = self.actor(w);
        a.pos = pos;
        a.yaw = yaw;
    }

    /// The map parts a worker is bound to go where it is, facing as it does.
    pub(super) fn bind_follow(&mut self, w: usize) {
        let Some(wk) = self.workers.list.get(w).filter(|wk| matches!(wk.bind(), 4 | 5) && wk.pos().is_some())
        else {
            return;
        };
        let rot = [wk.pf(p::PITCH), wk.pf(p::YAW), wk.pf(p::ROLL), 0.0];
        let [x, y, z] = wk.position();
        let (kind, id) = (wk.bind(), wk.u16(workers::BIND_ID));
        self.keyframes.place(self.map_objects.as_deref(), kind, id, rot, [x, y, z, 1.0]);
    }

    /// The worker record takes the actor's binding (kind and id; a character binding has a body).
    pub(super) fn sync_bind(&mut self, w: usize) {
        let (kind, id) = self.actors.get(w).map_or((0, 0), |a| (a.bind_kind, a.bind_id));
        if let Some(wk) = self.workers.list.get_mut(w) {
            wk.set_u8(workers::BIND, kind);
            wk.set_u16(workers::BIND_ID, id);
            wk.set_u32(workers::CHR, u32::from(kind == 1));
        }
    }

    /// The talk of this frame starts: the system looks for a target while the workers step.
    pub(super) fn talk_begin(&mut self) {
        let s = &mut self.workers.sys;
        s.talk_mode = u8::from(self.talk.is_some());
        s.talk_signal = self.talk.as_ref().map_or(0, |t| t.signal);
        if s.talk_mode == 1 {
            s.talk_target = -1;
        }
    }

    /// After every worker stepped: the talk target found, with its signal.
    pub(super) fn talk_end(&mut self) -> Option<(usize, u8)> {
        let s = &self.workers.sys;
        (s.talk_mode == 1 && s.talk_target != -1).then_some((s.talk_target as usize, s.talk_signal))
    }
}
