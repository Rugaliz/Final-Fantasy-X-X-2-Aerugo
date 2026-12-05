//! A frame of the grid (8e26d0 → eiAbmCalc a53570) and its modes.

use super::layout::NONE;
use super::pad::{bit, push};
use super::rules::{self, Kernel, Use, byte, panel, rec, word};
use super::{Answer, GridAsk, Mode, Overlay, SphereGrid, Tables, levels, sound, zoom_of};
use crate::main_menu::PartyList;

/// The windows by their use.
mod win {
    pub const STATS: usize = 1;
    pub const TITLE: usize = 6;
    pub const COMMAND: usize = 7;
    pub const SPHERES: usize = 8;
    pub const MOVE_HERE: usize = 9;
    pub const LEAVE: usize = 10;
    pub const YES_NO: usize = 11;
}

/// The pages Triangle turns through (0 the title, 1 the stats, then the lists 3, 2, 4, 5).
const PAGES: [usize; 6] = [win::TITLE, win::STATS, 3, 2, 4, 5];

/// A frame's input: the pad word as it is and the left stick's bytes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    pub held: u16,
    pub stick: [u8; 2],
}

/// What a frame needs besides the grid.
#[derive(Debug)]
pub struct Frame<'a, 'b> {
    pub t: Tables<'a>,
    pub save: &'b mut [u8],
    pub party: &'b mut PartyList,
    pub choosable: usize,
    pub out: &'b mut Vec<GridAsk>,
}

impl Frame<'_, '_> {
    fn play(&mut self, n: u32) {
        self.out.push(GridAsk::Play(n));
    }
}

impl SphereGrid {
    /// eiAbmCalc (a53570).
    pub fn calc(&mut self, f: &mut Frame, input: Input) {
        if self.opening == 0 {
            self.windows[win::TITLE].shown = true;
        }
        if self.opening < 0x15 {
            let n = self.opening;
            self.fade = match n {
                0 => 0.0,
                1..=14 => f32::from(n) / 15.0,
                _ => 1.0,
            };
            let k = i32::from(n) - 10;
            if k < 1 {
                self.fade_words = 0.0;
                self.alpha = 0;
            } else if k < 10 {
                self.fade_words = k as f32 / 10.0;
                self.alpha = (128.0 * self.fade_words) as u8;
            } else {
                self.fade_words = 1.0;
                self.alpha = 0x80;
            }
            self.opening += 1;
        } else {
            self.pad.read(input.held, input.stick[1]);
            if self.current.is_none() || self.zoom_frames > 0 {
                self.zoom_frame();
            }
            if self.current.is_none() || self.turn_frames > 0 {
                self.turn_frame();
            }
            match self.current {
                None => self.run_mode(f, input),
                Some(win::COMMAND) => {
                    // a58ec0, then the glide it may start, else the window's own pick (a583e0).
                    self.change_character(f);
                    if self.mode == Mode::Glide {
                        self.run_mode(f, input);
                    } else {
                        self.pick(f, win::COMMAND);
                    }
                }
                Some(w) => self.pick(f, w),
            }
            for w in self.windows.iter_mut() {
                w.frame_step();
            }
        }
        self.pulse_frame();
        self.frames = self.frames.wrapping_add(1);
        self.frames_b += 1;
        self.frames_c = (self.frames_c + 1).min(100);
        self.camera_frame();
        self.chr_levels = super::levels(f.save, self.chr);
        self.second_face = crate::main_menu::u8_at(f.save, 0xd1) == 1;
        // (eiAbmCalc's end: the tags laid out again when asked.)
        if self.relayout {
            self.relayout_tags();
            self.relayout = false;
        }
        self.first_frame = false;
    }

    /// a47440: the pulse of the marks (a sine of the frame count, scaled by the brightness).
    pub(crate) fn pulse_frame(&mut self) {
        let s = crate::traced_tables::sine()[(self.frames & 0x1f) as usize * 0x80];
        self.pulse_sine = s;
        let p = ((f64::from(s) + 1.0) * 8.0).round_ties_even() as i32 as u8;
        self.pulse = ((u32::from(self.brightness) * u32::from(p.wrapping_add(b'p'))) >> 7) as u8;
    }

    /// The camera follows its target, kept inside the clusters' bounds; the windows go to the other side when the
    /// camera nears the left edge (a53570's second half).
    fn camera_frame(&mut self) {
        self.camera = self.camera_target;
        let z = self.zoom;
        let half = [341.0 / z, 208.0 / z];
        // (Not past the left margin: a NaN counts as near, as the game's comparison does.)
        let near_left =
            (half[0] + self.bounds[0] + 128.0).partial_cmp(&self.camera[0]).is_none_or(|o| o.is_gt());
        if near_left {
            if !self.side {
                self.side = true;
                if !self.first_frame {
                    self.side_sliding = true;
                }
            }
        } else if self.camera[0] > (self.bounds[2] - 128.0) - half[0] && self.side {
            self.side = false;
            if !self.first_frame {
                self.side_sliding = true;
            }
        }
        let edge = [(341.0 - 96.0) / z, (208.0 - 96.0) / z];
        for (a, e) in edge.into_iter().enumerate() {
            let (lo, hi) = (e + self.bounds[a], self.bounds[a + 2] - e);
            if lo <= hi {
                if self.camera[a] < lo {
                    self.camera[a] = lo;
                } else if hi < self.camera[a] {
                    self.camera[a] = hi;
                }
            } else {
                self.camera[a] = 0.0;
            }
        }
    }

    /// a490c0: Select steps the zoom (three steps, over 30 frames).
    fn zoom_frame(&mut self) {
        if self.current.is_none() && self.pad.pressed & bit::SELECT != 0 {
            self.zoom_step += 1;
            if self.zoom_step > 2 {
                self.zoom_step = 0;
            }
            self.zoom_frames = 0x1e;
            self.zoom_from = self.zoom;
            self.zoom_to = zoom_of(self.zoom_step);
        }
        if self.zoom_frames > 0 {
            self.zoom_frames -= 1;
            if self.zoom_frames == 0 {
                self.zoom = self.zoom_to;
                self.relayout = true;
                return;
            }
            let k = (0x1e - i32::from(self.zoom_frames)) * 0x4000 / 0x1e;
            let s = crate::traced_tables::sine()[(k >> 4 & 0xfff) as usize];
            self.zoom = ((f64::from(self.zoom_to) - f64::from(self.zoom_from)) * f64::from(s)
                + f64::from(self.zoom_from)) as f32;
            if self.zoom <= 0.375 && self.far >= 0 {
                self.far = -2;
            }
            if self.zoom > 0.375 && self.far < 1 {
                self.far = 2;
            }
            if self.links_dirty == 0 {
                self.links_dirty = 1;
            }
        }
    }

    /// a48f50: R2 / L2 turn the grid (three steps, over 30 frames).
    fn turn_frame(&mut self) {
        if self.current.is_none() {
            let p = self.pad.pressed;
            let stepped = if p & bit::R2 != 0 {
                self.turn_step += 1;
                if self.turn_step > 2 {
                    self.turn_step = 0;
                }
                true
            } else if p & bit::L2 != 0 {
                self.turn_step = self.turn_step.wrapping_sub(1);
                if self.turn_step > 2 {
                    self.turn_step = 2;
                }
                true
            } else {
                false
            };
            if stepped {
                self.turn_frames = 0x1e;
                self.turn_from = self.turn as f32;
                self.turn_to = match self.turn_step {
                    1 => f32::from_bits(0xc563_8000),
                    2 => f32::from_bits(0xc5e3_8800),
                    _ => 0.0,
                };
            }
        }
        if self.turn_frames > 0 {
            self.turn_frames -= 1;
            if self.turn_frames == 0 {
                self.turn = self.turn_to as i32;
                self.relayout = true;
                return;
            }
            let k = (0x1e - i32::from(self.turn_frames)) * 0x4000 / 0x1e;
            let s = crate::traced_tables::sine()[((k / 16) & 0xfff) as usize];
            let v = ((f64::from(self.turn_to) - f64::from(self.turn_from)) * f64::from(s)
                + f64::from(self.turn_from)) as f32;
            self.turn = v as i32;
        }
    }

    fn run_mode(&mut self, f: &mut Frame, input: Input) {
        match self.mode {
            Mode::Free => self.free(f, input),
            Mode::ChooseMove => self.choose_move(f, input),
            Mode::ChooseNode => self.choose_node(f, input),
            Mode::Activating => self.activating(),
            Mode::PanelChange => self.panel_change(f),
            Mode::Teleport => self.teleport(f),
            Mode::Walk => self.walk(),
            Mode::Glide => self.glide(),
            Mode::GlideToMenu => {
                self.glide();
                if self.anim.t >= 1.0 {
                    self.command_window(f);
                }
            }
            Mode::AskMove => {
                // a48230: the move's question.
                self.windows[win::COMMAND].shown = false;
                self.windows[win::MOVE_HERE].shown = true;
                let w = &mut self.windows[win::YES_NO];
                w.pick();
                w.flags |= 0xc;
                w.cursor = 0;
                self.current = Some(win::YES_NO);
                self.answer = Answer::Move;
            }
        }
    }

    /// a5aca0 and a59950 / a5a020: Move / Use (Move needs sphere levels, Use spheres held), then the command
    /// window has the pad.
    fn command_window(&mut self, f: &mut Frame) {
        self.refresh_command_entries(f);
        let w = &mut self.windows[win::COMMAND];
        w.pick();
        w.flags |= 8;
        self.current = Some(win::COMMAND);
        self.answer = Answer::Command;
    }

    /// a58ff0: the cursor's frame (`only`: the nodes it may stop on). The stick moves it freely and it takes the
    /// nearest node within its ring; the d-pad (or the stick let go) glides it to a node.
    fn cursor_frame(&mut self, f: &mut Frame, input: Input, only: Option<u8>) {
        if self.next_mode.is_some() {
            return;
        }
        if self.speed < 0.0 {
            self.speed = 1.0;
        }
        let (v, stick) = push(&self.pad, input.stick, &mut self.speed, &mut self.hold);
        let ok = |m: u8| only.is_none_or(|b| m & b != 0);
        if !stick {
            if self.free {
                self.free = false;
                if let Some(n) = self.nearest(self.cursor, &ok) {
                    f.play(sound::MOVE);
                    self.glide_to(n, 0.5);
                }
                return;
            }
            if v == [0.0, 0.0] {
                return;
            }
            if let Some(n) = self.toward(v, &ok) {
                f.play(sound::MOVE);
                self.glide_to(n, 0.25);
            }
            return;
        }
        self.free = true;
        self.cursor[0] = (self.cursor[0] + v[0]).clamp(self.cursor_bounds[0], self.cursor_bounds[2]);
        self.cursor[1] = (self.cursor[1] + v[1]).clamp(self.cursor_bounds[1], self.cursor_bounds[3]);
        self.camera_target = self.cursor;
        let Some(n) = self.nearest(self.cursor, &ok) else { return };
        let d = self.distance(n, self.cursor);
        if d <= self.cursor_radius {
            self.cursor_node = n;
            let r = self.node_radius(n);
            if self.cursor_radius > r {
                self.cursor_radius = (self.cursor_radius - 2.0).max(r);
            } else if self.cursor_radius < r {
                self.cursor_radius = (self.cursor_radius + 2.0).min(r);
            }
        }
    }

    fn distance(&self, n: u16, p: [f32; 4]) -> f32 {
        let q = self.node_pos(n);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        (dx * dx + dy * dy).sqrt()
    }

    /// a56a40: the nearest node to `p` (of those `ok` takes by their marks).
    fn nearest(&self, p: [f32; 4], ok: &dyn Fn(u8) -> bool) -> Option<u16> {
        let mut best = (1e9f32, None);
        for (i, n) in self.layout.nodes.iter().enumerate() {
            if n.panel == NONE || !ok(n.marks) {
                continue;
            }
            let d = self.distance(i as u16, p);
            if d < best.0 {
                best = (d, Some(i as u16));
            }
        }
        best.1
    }

    /// a56860: the node the push points at: of those ahead (more than half the push along), the one weighing most
    /// by the push over the distance squared.
    fn toward(&self, v: [f32; 2], ok: &dyn Fn(u8) -> bool) -> Option<u16> {
        let mut best = (0.0f32, None);
        for (i, n) in self.layout.nodes.iter().enumerate() {
            if n.panel == NONE || !ok(n.marks) {
                continue;
            }
            let (dx, dy) = (f32::from(n.x) - self.cursor[0], f32::from(n.y) - self.cursor[1]);
            let along = dx * v[0] + dy * v[1];
            if along > 0.5 {
                let d = (dx * dx + dy * dy).sqrt();
                if d > 0.0 {
                    let w = along / (d * d);
                    if best.0 < w {
                        best = (w, Some(i as u16));
                    }
                }
            }
        }
        best.1
    }

    /// a48d70 (and a48d20's mode): the cursor glides to node `n` at `speed` a frame.
    fn glide_to(&mut self, n: u16, speed: f32) {
        self.glide_setup(n, speed);
        self.then(Mode::Glide);
    }

    /// a48d70.
    fn glide_setup(&mut self, n: u16, speed: f32) {
        self.anim.from = self.cursor;
        self.anim.t = 0.0;
        self.anim.speed = speed;
        self.anim.radius_from = self.cursor_radius;
        self.anim.radius_to = self.node_radius(n);
        self.anim.target = n;
        self.cursor_node = n;
    }

    /// a59e80: a frame of the glide.
    fn glide(&mut self) {
        let to = self.node_pos(self.anim.target);
        self.anim.t += self.anim.speed;
        if self.anim.t >= 1.0 {
            self.cursor[0] = to[0];
            self.cursor[1] = to[1];
            self.camera_target = self.cursor;
            self.cursor_radius = self.anim.radius_to;
            if let Some(m) = self.next_mode.take() {
                self.mode = m;
            }
            return;
        }
        let t = self.anim.t;
        self.cursor[0] = inter(to[0], self.anim.from[0], t);
        self.cursor[1] = inter(to[1], self.anim.from[1], t);
        self.cursor_radius = ((f64::from(self.anim.radius_to) - f64::from(self.anim.radius_from))
            * f64::from(t)
            + f64::from(self.anim.radius_from)) as f32;
        self.camera_target = self.cursor;
    }

    /// a58ec0: L1 / R1 change the character (L1 the next, R1 the one before).
    fn change_character(&mut self, f: &mut Frame) {
        if self.next_mode.is_some() {
            return;
        }
        let rep = self.pad.repeat;
        let n = f.choosable.max(1);
        if rep & bit::L1 != 0 {
            f.party.current = if f.party.current + 1 >= n { 0 } else { f.party.current + 1 };
            self.chr_turn = 1;
        } else if rep & bit::R1 != 0 {
            self.chr_turn = 2;
            f.party.current = if f.party.current == 0 { n - 1 } else { f.party.current - 1 };
        } else {
            self.set_light();
            return;
        }
        self.face_frame = 0;
        self.prev_chr = self.chr;
        self.chr = f.party.at(f.party.current as i32);
        if self.prev_chr == self.chr {
            self.chr_turn = 0;
        } else {
            self.links_dirty = 1;
            self.changed_node = -1;
            f.play(sound::BACK);
        }
        let n = self.tokens[usize::from(self.chr) & 7].node;
        self.glide_setup(n, 0.25);
        self.then(Mode::Glide);
        self.refresh_command_entries(f);
        self.set_light();
    }

    /// a5aca0 alone (the command window stays).
    fn refresh_command_entries(&mut self, f: &mut Frame) {
        let has_levels = levels(f.save, self.chr) != 0;
        let has_spheres = super::spheres_held(f.save, &f.t.battle.items) != 0;
        for (i, e) in self.windows[win::COMMAND].entries.iter_mut().enumerate() {
            e.disabled = match i {
                0 => !has_levels,
                1 => !has_spheres,
                _ => false,
            };
        }
    }

    /// a45010: the free cursor. Confirm: the command window (the cursor glides to the character first); cancel:
    /// leave?; Triangle: the next page.
    fn free(&mut self, f: &mut Frame, input: Input) {
        self.cursor_frame(f, input, None);
        if self.free || self.next_mode.is_some() {
            return;
        }
        self.change_character(f);
        if self.next_mode.is_some() {
            return;
        }
        if !self.title_in {
            self.title_in = true;
            self.windows[win::TITLE].slide_in();
        }
        let p = self.pad.pressed;
        let pages_out = |g: &mut SphereGrid| {
            for w in [win::TITLE, 1, 2, 3, 4, 5] {
                g.windows[w].slide_out();
            }
        };
        if p & bit::CONFIRM != 0 {
            f.play(sound::MOVE);
            self.message.frames = 0;
            pages_out(self);
            // (+0x115c8 takes the low byte a48c20 left in ECX.)
            self.page = 0;
            let n = self.tokens[usize::from(self.chr) & 7].node;
            if n == self.cursor_node {
                self.command_window(f);
            } else {
                self.glide_setup(n, 0.25);
                self.then(Mode::GlideToMenu);
            }
            return;
        }
        if p & bit::CANCEL != 0 {
            f.play(sound::MOVE);
            pages_out(self);
            self.page = 0;
            self.windows[win::LEAVE].shown = true;
            let w = &mut self.windows[win::YES_NO];
            w.pick();
            w.flags |= 0xc;
            w.cursor = 0;
            self.current = Some(win::YES_NO);
            self.answer = Answer::Leave;
            return;
        }
        let moving = PAGES.iter().any(|&w| self.windows[w].step.is_some());
        if !moving && p & bit::TRIANGLE != 0 {
            f.play(sound::MOVE);
            self.page = (self.page + 1) % 6;
            let (from, to) = (PAGES[usize::from((self.page + 5) % 6)], PAGES[usize::from(self.page)]);
            if self.page == 0 {
                self.windows[from].slide_out();
            } else {
                self.windows[from].shown = false;
            }
            if self.page >= 2 {
                self.learned_marks(f.save, to);
            }
            self.windows[to].slide_in();
        }
    }

    /// a5a2e0: a list's entries the character has not learned may not be chosen.
    fn learned_marks(&mut self, save: &[u8], w: usize) {
        let r = crate::main_menu::record_at(self.chr);
        for e in self.windows[w].entries.iter_mut() {
            let k = e.value;
            let bits = crate::main_menu::u16_at(save, r + 0x3e + (k >> 4) as usize * 2);
            e.disabled = bits & (1 << (k & 0xf)) == 0;
        }
    }

    /// a44ef0: choosing where to move (the nodes marked reachable). Confirm walks there; cancel goes back to the
    /// command window.
    fn choose_move(&mut self, f: &mut Frame, input: Input) {
        self.cursor_frame(f, input, Some(1));
        if self.free || self.next_mode.is_some() {
            return;
        }
        let m = self.layout.nodes.get(usize::from(self.cursor_node)).map_or(NONE, |n| n.moves);
        self.moves = (i32::from(m) + 3) >> 2;
        let p = self.pad.pressed;
        if p & bit::CONFIRM != 0 {
            for l in self.layout.links.iter_mut() {
                l.marks &= 0xf8;
            }
            self.mode = Mode::AskMove;
            self.overlay = None;
            self.choosing = 0;
            // a48c80: the walk from the character's node to the cursor's.
            let chr = self.chr;
            let at = self.tokens[usize::from(chr) & 7].node;
            self.anim.at = at;
            self.anim.start = at;
            self.anim.target = self.cursor_node;
            self.anim.t = 1.0;
            self.anim.speed = 0.0;
            self.anim.chr = chr;
            self.then(Mode::Walk);
        } else if p & bit::CANCEL != 0 {
            for l in self.layout.links.iter_mut() {
                l.marks &= 0xf0;
            }
            f.play(sound::BACK);
            self.choosing = 0;
            self.moves = 0;
            self.command_window(f);
            self.windows[win::COMMAND].shrink();
        }
    }

    /// a452d0: choosing the node to activate with the sphere chosen. Confirm uses it there; cancel goes back to
    /// the spheres.
    fn choose_node(&mut self, f: &mut Frame, input: Input) {
        self.cursor_frame(f, input, Some(1));
        if self.free || self.next_mode.is_some() || self.windows[win::SPHERES].step.is_some() {
            return;
        }
        let p = self.pad.pressed;
        if p & bit::CONFIRM != 0 {
            let w = &mut self.windows[win::SPHERES];
            let item = w.entries.get(w.cursor.max(0) as usize).map_or(0, |e| e.value as u16);
            w.shown = false;
            w.reset();
            self.free_mode();
            let (chr, node) = (self.chr, self.cursor_node);
            self.use_sphere(f, chr, node, item);
            self.spheres_list(f.save, &f.t.battle.items);
            let w = &mut self.windows[win::SPHERES];
            let n = w.entries.len() as i16;
            if n <= w.cursor {
                w.cursor = n - 1;
            }
            w.cursor = w.cursor.max(0);
            if n - w.rows < w.top {
                w.top = n - w.rows;
            }
            w.top = w.top.max(0);
            self.clear_node_marks(0xfc);
        } else if p & bit::CANCEL != 0 {
            self.sphere_window(f);
            self.windows[win::SPHERES].shrink();
            self.clear_node_marks(0xfc);
            f.play(sound::BACK);
        }
    }

    /// a47400.
    fn clear_node_marks(&mut self, keep: u8) {
        for n in self.layout.nodes.iter_mut() {
            if n.panel != NONE {
                n.marks &= keep;
            }
        }
    }

    /// a5b930: back to the free cursor.
    fn free_mode(&mut self) {
        self.title_in = false;
        self.mode = Mode::Free;
        self.overlay = Some(Overlay::NodeHelp);
        self.choosing = 0;
    }

    /// a598a0: the spheres window has the pad (those the character may not use anywhere from here greyed).
    fn sphere_window(&mut self, f: &mut Frame) {
        let at = self.tokens[usize::from(self.chr) & 7].node;
        let k = f.t.kernel();
        let u_points = self.points();
        let joined = self.joined;
        let chr = self.chr;
        let mut disabled = Vec::new();
        for e in &self.windows[win::SPHERES].entries {
            let ok = k.is_some_and(|k| {
                rules::sphere_of(k, f.save, e.value as u16).is_some_and(|s| {
                    let u = Use { sphere: s, chr, points: u_points, joined };
                    rules::usable(k, &self.layout, &u, at)
                })
            });
            disabled.push(!ok);
        }
        let w = &mut self.windows[win::SPHERES];
        for (e, d) in w.entries.iter_mut().zip(disabled) {
            e.disabled = d;
        }
        w.pick();
        self.current = Some(win::SPHERES);
        self.answer = Answer::Sphere;
    }

    /// a583e0 and the answer (+0x2704).
    fn pick(&mut self, f: &mut Frame, w: usize) {
        let mut sounds = Vec::new();
        let chosen = self.windows[w].pick_frame(&self.pad, &mut |s| sounds.push(s));
        for s in sounds {
            f.play(s);
        }
        let Some((entry, confirmed)) = chosen else { return };
        self.current = None;
        match self.answer {
            Answer::Command => self.on_command(f, entry, confirmed),
            Answer::Sphere => self.on_sphere(f, entry, confirmed),
            Answer::Move => self.on_move(f, entry),
            Answer::Leave => self.on_leave(f, entry, confirmed),
        }
    }

    /// a56330: Move (where the character's levels reach) or Use (the spheres).
    fn on_command(&mut self, f: &mut Frame, entry: usize, confirmed: bool) {
        if !confirmed {
            self.free_mode();
            return;
        }
        match entry {
            0 => {
                f.play(sound::CHOOSE_MOVE);
                self.start_move(f);
                let w = &mut self.windows[win::COMMAND];
                w.shown = true;
                w.grow(super::windows::Rect::new(0x30, 0x164, 0x50, 0x14));
            }
            1 => {
                f.play(sound::MOVE);
                self.sphere_window(f);
            }
            _ => {}
        }
    }

    /// a5b7b0: choosing where to move: the moves from the character's node within its levels; those reached are
    /// marked.
    fn start_move(&mut self, f: &mut Frame) {
        let at = self.tokens[usize::from(self.chr) & 7].node;
        self.mode = Mode::ChooseMove;
        self.overlay = Some(Overlay::NodeHelp);
        let lv = u16::from(levels(f.save, self.chr));
        if let Some(k) = f.t.kernel() {
            rules::moves(k, &mut self.layout, at, lv, self.chr);
        }
        for n in self.layout.nodes.iter_mut() {
            if n.panel != NONE {
                n.marks &= 0xfc;
                if n.moves <= lv << 2 {
                    n.marks |= 3;
                }
            }
        }
        self.frames_c = 0;
        self.frames_b = 0;
        self.moves = 0;
        self.glide_setup(at, 0.25);
        if self.next_mode.is_none() {
            self.next_mode = Some(self.mode);
            self.mode = Mode::Glide;
        }
        self.choosing = 1;
    }

    /// a560d0: the sphere chosen: the nodes it fits are marked and the cursor goes to the nearest.
    fn on_sphere(&mut self, f: &mut Frame, entry: usize, confirmed: bool) {
        if !confirmed {
            self.command_window(f);
            return;
        }
        let w = &mut self.windows[win::SPHERES];
        w.shown = true;
        w.grow(super::windows::Rect::new(0x30, 0x164, if self.narrow { 0x90 } else { 0xb0 }, 0x14));
        let item = w.entries.get(entry).map_or(0, |e| e.value as u16);
        // a5b980.
        self.clear_node_marks(0xfc);
        let at = self.tokens[usize::from(self.chr) & 7].node;
        if let Some(k) = f.t.kernel()
            && let Some(s) = rules::sphere_of(k, f.save, item)
        {
            let u = Use { sphere: s, chr: self.chr, points: self.points(), joined: self.joined };
            rules::mark_usable(k, &mut self.layout, &u, at, 3);
        }
        self.frames_c = 0;
        self.frames_b = 0;
        self.mode = Mode::ChooseNode;
        self.overlay = Some(Overlay::NodeHelp);
        let tok = self.tokens[usize::from(self.chr) & 7].pos;
        let n = self.nearest(tok, &|m| m & 1 != 0);
        if let Some(n) = n
            && n != self.cursor_node
        {
            self.glide_setup(n, 0.5);
            if self.next_mode.is_none() {
                self.next_mode = Some(self.mode);
                self.mode = Mode::Glide;
            }
        }
        self.choosing = 1;
    }

    /// a56160: move here? Yes spends the levels; no walks back.
    fn on_move(&mut self, f: &mut Frame, entry: usize) {
        self.free_mode();
        let chr = self.chr;
        if entry == 0 {
            f.play(sound::MOVED);
            // 786ef0: the levels spent, the levels used to 100.
            let r = crate::main_menu::record_at(chr);
            let lv = i32::from(levels(f.save, chr));
            if lv - self.moves >= 0 {
                let used = i32::from(crate::main_menu::u8_at(f.save, r + 0x3c)) + self.moves;
                if let Some(b) = f.save.get_mut(r + 0x3b) {
                    *b = (lv - self.moves) as u8;
                }
                if let Some(b) = f.save.get_mut(r + 0x3c) {
                    *b = used.clamp(0, 0x65) as u8;
                }
            }
        } else if entry == 1 {
            f.play(sound::BACK);
            for l in self.layout.links.iter_mut() {
                if l.marks & 8 != 0 {
                    l.travelled &= !(1 << chr);
                    self.links_dirty = 1;
                }
            }
            let who = self.anim.chr;
            let start = self.anim.start;
            self.tokens[usize::from(who) & 7].node = start;
            self.place_token(who);
            self.relayout = true;
            self.set_light();
            self.glide_setup(start, 0.5);
            if self.next_mode.is_none() {
                self.next_mode = Some(self.mode);
                self.mode = Mode::Glide;
            }
        }
        for l in self.layout.links.iter_mut() {
            l.marks &= 0xf0;
        }
        self.windows[win::MOVE_HERE].shown = false;
        self.windows[win::COMMAND].reset();
        self.moves = 0;
    }

    /// endMenuEndQues_2 (a56060): yes leaves (the grid into the save, the stats again); no takes the title back.
    fn on_leave(&mut self, f: &mut Frame, entry: usize, confirmed: bool) {
        self.windows[win::LEAVE].shown = false;
        if confirmed && entry == 0 {
            self.write_save(f.save);
            f.out.push(GridAsk::Recompute);
            f.out.push(GridAsk::End);
            return;
        }
        f.play(sound::BACK);
        self.windows[win::TITLE].slide_in();
    }

    /// a5a990: a token on its node.
    fn place_token(&mut self, chr: u8) {
        let n = self.tokens[usize::from(chr) & 7].node;
        let (pos, r) = (self.node_pos(n), self.node_radius(n));
        let t = &mut self.tokens[usize::from(chr) & 7];
        t.pos = pos;
        t.radius = r;
    }

    /// a59990: a frame of the walk, node by node along the way back of the fewest moves, marking the links
    /// travelled; a link with an anchor bends round it.
    fn walk(&mut self) {
        let chr = self.anim.chr;
        let ti = usize::from(chr) & 7;
        self.anim.t += self.anim.speed;
        if self.links_dirty == 0 {
            self.links_dirty = 1;
        }
        let mut to = self.node_pos(self.anim.at);
        while self.anim.t >= 1.0 {
            self.travelled_link = None;
            if self.anim.at == self.anim.target {
                return self.arrive(ti, to);
            }
            let (next, link) = self.layout.step_towards(self.anim.at, self.anim.target);
            self.anim.at = next;
            if next == NONE {
                return self.arrive(ti, to);
            }
            if let Some(k) = link {
                let l = &mut self.layout.links[k];
                self.anim.anchor = l.anchor;
                if l.travelled & (1 << chr) == 0 {
                    l.travelled |= 1 << chr;
                    l.marks |= 8;
                    self.travelled_link = Some(k);
                }
            }
            self.tokens[ti].node = next;
            self.anim.from = self.tokens[ti].pos;
            to = self.node_pos(next);
            let d = length(to[0] - self.anim.from[0], to[1] - self.anim.from[1]);
            self.anim.speed = if d <= 0.0 { 0.533_333_36 } else { (8.0 / f64::from(d)) as f32 };
            self.anim.t -= 1.0;
            self.anim.radius_from = self.tokens[ti].radius;
            self.anim.radius_to = self.node_radius(next);
        }
        let t = self.anim.t;
        let from = self.anim.from;
        let p = if self.anim.anchor == NONE {
            [inter(to[0], from[0], t), inter(to[1], from[1], t)]
        } else {
            arc(from, to, self.node_pos(self.anim.anchor), t)
        };
        let tk = &mut self.tokens[ti];
        tk.pos[0] = p[0];
        tk.pos[1] = p[1];
        tk.radius = ((f64::from(self.anim.radius_to) - f64::from(self.anim.radius_from)) * f64::from(t)
            + f64::from(self.anim.radius_from)) as f32;
        self.relayout = true;
        self.set_light();
    }

    /// The walk's end: the token on the node it reached; the mode waiting comes back.
    fn arrive(&mut self, ti: usize, at: [f32; 4]) {
        self.tokens[ti].pos = at;
        self.relayout = true;
        if let Some(m) = self.next_mode.take() {
            self.mode = m;
        }
    }

    /// abmCalcSpheUseCurMove (a5bca0): the sphere used on node `n` (one taken from the items): a special one's
    /// work, else the node activated.
    fn use_sphere(&mut self, f: &mut Frame, chr: u8, n: u16, item: u16) {
        let Some(k) = f.t.kernel() else { return };
        let i = usize::from(n);
        if self.layout.nodes.get(i).is_none_or(|x| x.marks & 3 == 0) {
            return;
        }
        let Some(s) = rules::sphere_of(k, f.save, item) else { return };
        let u = Use { sphere: s, chr, points: self.points(), joined: self.joined };
        if rules::fits(k, &self.layout, i, &u) == 0 {
            return;
        }
        let special = byte(s, rules::sphere::SPECIAL);
        if !crate::items::add_item(f.save, item, -1) {
            return;
        }
        if special != 0 {
            self.special(f, k, special, n, chr);
            return;
        }
        f.play(sound::ACTIVATE);
        self.activate(f, k, chr, n);
    }

    /// a48910: node `n` activated for the character: the effect, the save, the stats, the message.
    fn activate(&mut self, f: &mut Frame, k: Kernel, chr: u8, n: u16) {
        self.start_effect(f, if self.grid_type == 2 { 4 } else { 0 }, self.node_pos(n));
        let i = usize::from(n);
        self.layout.nodes[i].activated |= 1 << chr;
        self.changed_node = i32::from(n);
        self.write_save(f.save);
        f.out.push(GridAsk::Recompute);
        self.panel_message(f, k, chr, n);
        self.then_overlay(Overlay::Message);
        self.then(Mode::Activating);
    }

    /// abmap_get_panel (a5aa30): what the node gave.
    fn panel_message(&mut self, f: &mut Frame, k: Kernel, chr: u8, n: u16) {
        let p = rec(k.panel, u32::from(self.layout.nodes[usize::from(n)].panel));
        let raises = word(p, panel::RAISES);
        let second = crate::main_menu::second_text(f.save);
        let mmain =
            |id: u32| crate::main_menu::table_text(f.t.battle.main_menu_text.as_ref(), id, false, second);
        let status = |id: u32| crate::main_menu::table_text(f.t.menu.status_text.as_ref(), id, false, second);
        self.message = super::Message {
            head: mmain(0x21),
            first: crate::main_menu::character_name(f.save, chr),
            second: Vec::new(),
            value: u32::from(byte(p, panel::AMOUNT)),
            kind: 0,
            frames: 0x78,
        };
        let stat =
            [(1u16, 7u32), (2, 8), (4, 9), (8, 10), (0x10, 0xb), (0x20, 0xc), (0x40, 0xd), (0x80, 0xe)];
        if let Some(&(_, id)) = stat.iter().find(|(b, _)| raises & b != 0) {
            self.message.second = status(id);
        } else if raises & 0x100 != 0 {
            self.message.second = status(0);
            self.message.value *= 0x32;
        } else if raises & 0x200 != 0 {
            self.message.second = status(1);
            self.message.value *= 5;
        } else {
            let cmd = word(p, panel::COMMAND);
            if cmd != 0 {
                self.message.head = mmain(0x20);
                self.message.second =
                    crate::battle::kernel_record(&f.t.battle.command, u32::from(cmd) & 0xfff)
                        .and_then(|r| f.t.battle.command.text(&r, if second { 4 } else { 0 }))
                        .unwrap_or_default()
                        .to_vec();
                self.message.kind = 1;
            }
        }
    }

    /// a5cf30: a special sphere's work on node `n`.
    fn special(&mut self, f: &mut Frame, k: Kernel, kind: u8, n: u16, chr: u8) {
        match kind {
            1..=4 => {
                self.change_panel(f, k, 1, n);
                f.play(sound::UNLOCKED);
            }
            5 | 6 | 7 | 0x10..=0x16 => {
                let to = match kind {
                    5 => 0x19,
                    6 => 0x23,
                    7 => 0x24,
                    0x10 => 5,
                    0x11 => 9,
                    0x12 => 0xd,
                    0x13 => 0x11,
                    0x14 => 0x15,
                    0x15 => 0x1d,
                    _ => 0x21,
                };
                self.change_panel(f, k, to, n);
                f.play(sound::FILLED);
            }
            8..=0xb | 0x18 => {
                f.play(sound::ACTIVATE);
                self.activate(f, k, chr, n);
            }
            0xc..=0xf => {
                self.start_teleport(f, chr, n);
                self.relayout = true;
            }
            0x17 => {
                self.change_panel(f, k, 1, n);
                for c in 0..7 {
                    self.layout.nodes[usize::from(n)].activated &= !(1 << c);
                }
                f.play(sound::UNLOCKED);
            }
            _ => {}
        }
    }

    /// a48740: node `n` changes to panel `to` (the effect, the message).
    fn change_panel(&mut self, f: &mut Frame, k: Kernel, to: u16, n: u16) {
        let kind = if f.save_grid_type() == 2 { 5 } else { 3 };
        self.start_effect(f, kind, self.node_pos(n));
        self.anim.radius_from = self.node_radius(n);
        let w = self.panel_sizes.get(usize::from(to)).map_or(0, |s| s.0);
        self.anim.radius_to = f32::from(w >> 1) + 3.0;
        self.anim.frames = 0;
        self.anim.phase = to;
        self.anim.node = n;
        // abmap_cheng_panel (a5a640).
        let second = crate::main_menu::second_text(f.save);
        let name = |id: u16| {
            let p = rec(k.panel, u32::from(id));
            let _ = p;
            crate::main_menu::table_text(Some(k.panel), u32::from(id), false, second)
        };
        self.message = super::Message {
            head: crate::main_menu::table_text(f.t.battle.main_menu_text.as_ref(), 0x22, false, second),
            first: name(self.layout.nodes[usize::from(n)].panel),
            second: name(to),
            value: 0,
            kind: 2,
            frames: 0x78,
        };
        self.then_overlay(Overlay::Message);
        self.then(Mode::PanelChange);
    }

    /// a47d50: the change: the tokens on the node change size over 40 frames; at the 20th the node takes the new
    /// panel; it ends with the effect.
    fn panel_change(&mut self, f: &mut Frame) {
        let n = self.anim.node;
        let k = f32::from(self.anim.frames) / 40.0;
        for c in 0..8 {
            if self.tokens[c].radius > 0.0 && self.tokens[c].node == n {
                self.tokens[c].radius =
                    (self.anim.radius_to - self.anim.radius_from) * k + self.anim.radius_from;
            }
        }
        if self.anim.frames == 0x13 {
            self.write_save(f.save);
            f.out.push(GridAsk::Recompute);
            self.layout.nodes[usize::from(n)].panel = self.anim.phase;
            self.changed_node = i32::from(n);
            // (The line buffer from its start, a5a800: the links' lines again.)
            self.lines = super::hd::lines(&self.layout, &|n| self.line_radius(n));
            self.links_dirty = 1;
        }
        self.anim.frames = self.anim.frames.wrapping_add(1);
        if !self.effect_running() {
            for c in 0..8 {
                if self.tokens[c].radius > 0.0 && self.tokens[c].node == n {
                    self.tokens[c].radius = self.anim.radius_to;
                }
            }
            self.back();
        }
    }

    /// a48a80: a teleport of the character to node `n`.
    fn start_teleport(&mut self, f: &mut Frame, chr: u8, n: u16) {
        f.play(sound::TELEPORT);
        self.anim.phase = 0;
        self.anim.phase_frames = 0;
        let from = self.node_pos(self.tokens[usize::from(chr) & 7].node);
        self.camera_target[0] = from[0];
        self.camera_target[1] = from[1];
        self.anim.from = from;
        self.anim.t = 0.0;
        self.anim.target = n;
        self.anim.chr = chr;
        self.start_effect(f, 2, from);
        self.then_overlay(Overlay::TeleportMessage);
        self.then(Mode::Teleport);
    }

    /// a47f00: the teleport: the grid darkens, the camera goes to the node, the character is there, it brightens.
    fn teleport(&mut self, f: &mut Frame) {
        match self.anim.phase {
            0 => {
                self.anim.phase_frames = self.anim.phase_frames.wrapping_add(1);
                self.brightness =
                    (0x80u32.wrapping_sub((u32::from(self.anim.phase_frames) << 7) / 0x28)) as u8;
                if self.brightness > 0x7f {
                    self.brightness = 0x80;
                }
                if !self.effect_running() {
                    self.tokens[usize::from(self.anim.chr) & 7].radius = 0.0;
                    self.anim.phase = 1;
                    self.brightness = 0;
                }
            }
            1 => {
                let to = self.node_pos(self.anim.target);
                self.anim.t += 0.083_333_336;
                if self.anim.t >= 1.0 {
                    self.anim.phase = 2;
                    self.anim.phase_frames = 0;
                    f.play(sound::TELEPORT);
                    self.camera_target = to;
                    self.start_effect(f, 1, to);
                    let c = self.anim.chr;
                    self.tokens[usize::from(c) & 7].node = self.anim.target;
                    self.place_token(c);
                    self.relayout = true;
                    self.set_light();
                    return;
                }
                let t = self.anim.t;
                self.camera_target[0] = inter(to[0], self.anim.from[0], t);
                self.camera_target[1] = inter(to[1], self.anim.from[1], t);
            }
            2 => {
                self.anim.phase_frames = self.anim.phase_frames.wrapping_add(1);
                self.brightness = ((u32::from(self.anim.phase_frames) << 7) / 0x28) as u8;
                if self.brightness > 0x7f {
                    self.brightness = 0x80;
                }
                if !self.effect_running() {
                    self.brightness = 0x80;
                    self.back();
                }
            }
            _ => {}
        }
    }

    /// a48280: the activation's effect ends, then the mode comes back.
    fn activating(&mut self) {
        if !self.effect_running() {
            self.back();
        }
    }

    /// a5bad0 on dna.pdt's part `kind` at the grid's effect slot ([1a86060]), at grid point `at`.
    fn start_effect(&mut self, f: &Frame, kind: u8, at: [f32; 4]) {
        if self.effects.is_none() {
            let dna = f.t.data.files.first().and_then(Option::as_deref);
            self.effects = dna.and_then(super::effects::GridEffects::new).map(Box::new);
        }
        match self.effects.as_mut() {
            Some(e) => e.start(kind, at[0], at[1]),
            None => log::error!("GAP: the sphere grid's dna.pdt is missing: its effect {kind} is not run"),
        }
    }

    /// [1a8607e]: the effect still runs.
    fn effect_running(&mut self) -> bool {
        self.effects.as_ref().is_some_and(|e| e.running)
    }
}

impl Frame<'_, '_> {
    fn save_grid_type(&self) -> u32 {
        crate::main_menu::u32_at(self.save, crate::main_menu::save::SETTINGS) >> 14 & 3
    }
}

/// FFXVu0InterVectorXYZ (62fd70): a·t + b·(1 − t), in the FPU's precision.
pub fn inter(a: f32, b: f32, t: f32) -> f32 {
    (f64::from(a) * f64::from(t) + f64::from(b) * (1.0 - f64::from(t))) as f32
}

/// A vector's length as the grid takes it (the squares stored, their sum, the root).
fn length(dx: f32, dy: f32) -> f32 {
    let (x2, y2) = (dx * dx, dy * dy);
    let sum = y2 + x2;
    f64::from(sum.abs()).sqrt() as f32
}

/// a563b0: the point at `t` on the arc from `from` to `to` around `c`: the angle (the short way) and the
/// distance from `c` each eased linearly; the angle to the sine table's 0x10000 a turn.
fn arc(from: [f32; 4], to: [f32; 4], c: [f32; 4], t: f32) -> [f32; 2] {
    const PI: f64 = std::f32::consts::PI as f64;
    const TAU: f64 = std::f32::consts::TAU as f64;
    let d0 = [from[0] - c[0], from[1] - c[1]];
    let a0 = f64::from(d0[1]).atan2(f64::from(d0[0])) as f32;
    let d1 = [to[0] - c[0], to[1] - c[1]];
    let a1 = f64::from(d1[1]).atan2(f64::from(d1[0])) as f32;
    let r0 = length(d0[0], d0[1]);
    let r1 = length(d1[0], d1[1]);
    let mut d = (f64::from(a1) - f64::from(a0)) as f32;
    if a0 > a1 {
        if f64::from(d) < -PI {
            d = (f64::from(d) + TAU) as f32;
        }
    } else if f64::from(d) > PI {
        d = (f64::from(d) - TAU) as f32;
    }
    let r = ((f64::from(r1) - f64::from(r0)) * f64::from(t) + f64::from(r0)) as f32;
    let a = (f64::from(t) * f64::from(d) + f64::from(a0)) as f32;
    let ang = ((f64::from(a) * 32768.0) / PI) as i32 as u16;
    let sine = crate::traced_tables::sine();
    let cos = sine[((u32::from(ang) + 0x4000) >> 4 & 0xfff) as usize];
    let sin = sine[usize::from(ang >> 4)];
    [
        (f64::from(r) * f64::from(cos) + f64::from(c[0])) as f32,
        (f64::from(r) * f64::from(sin) + f64::from(c[1])) as f32,
    ]
}
