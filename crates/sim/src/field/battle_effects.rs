//! The engine the battle's effect programs run on (op_effect_run_after and the program calls), and the effect
//! file loads.
//!
//! The battle records' programs run after the battle's frame (the run, kind 0) and in the draw phase (the draw,
//! kind 1), each for a record whose effect is at state 4 or 5. Their engine calls answer from the battle (the
//! records, the bodies, the hits) and from the field's display state (the colour transform, the background, the
//! fog, the motion blur, the screen offsets).

use super::FieldState;
use crate::battle::Battle;
use crate::battle::records::{self as r, Fields};
use crate::battle::scripts::BattleScripts;
use crate::battle::sounds::SoundCall;
use crate::ppp::driver::{Effect, Host, NoBodies};
use crate::ppp::sdk::{EffectApi, EffectSound};

/// The battle's side of the engine for a program call.
pub struct BattleEngine<'a> {
    pub st: &'a mut FieldState,
    pub b: &'a mut Battle,
    pub scripts: &'a mut BattleScripts,
    pub globals: &'a mut [Vec<u8>; 2],
    /// The battle holds the camera island (its frame runs: op_effect_run_after(0)); else the field has it back
    /// (the draw phase).
    pub battle_holds_cam: bool,
}

impl BattleEngine<'_> {
    /// opus_background_rgba_set: the background colour, the one before kept once.
    fn background_kept(&mut self, c: [f32; 4]) {
        if self.st.kept_background.is_none() {
            self.st.kept_background = Some(EffectApi::back_colour(self));
        }
        EffectApi::set_back_colour(self, c.map(|v| v as i32));
    }

    /// The kept background colour back.
    fn background_back(&mut self) {
        if let Some(c) = self.st.kept_background.take() {
            EffectApi::set_back_colour(self, c);
        }
    }

    /// The camera island where it is now.
    fn cam(&mut self) -> &mut crate::event_camera::CamMem {
        if self.battle_holds_cam { &mut self.b.cam } else { &mut self.st.cam }
    }
    /// A call that runs the battle's scripts: they draw from the game's random streams and move its camera, wherever the
    /// frame keeps both at that point.
    fn with_scripts<R>(
        &mut self,
        f: impl FnOnce(&mut BattleScripts, &mut crate::battle::Battle, &mut [Vec<u8>; 2]) -> R,
    ) -> R {
        let lend = |e: &mut Self| {
            std::mem::swap(&mut e.b.random, &mut e.st.rng_streams);
            if !e.battle_holds_cam {
                std::mem::swap(&mut e.b.cam, &mut e.st.cam);
            }
        };
        lend(self);
        let out = f(self.scripts, self.b, self.globals);
        lend(self);
        out
    }
    fn cam_ref(&self) -> &crate::event_camera::CamMem {
        if self.battle_holds_cam { &self.b.cam } else { &self.st.cam }
    }
    /// Ch_DrawCalcShade (82eaf0): the body's colour × its shade value (DAT c496ea, a debug toggle, on: × the shade
    /// ID's too).
    fn drawn_shade_rgb(&self, handle: u32) -> Option<[f32; 3]> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        let c = &body.chr;
        let d = |at: u32| f64::from(c.f32(at));
        let f = (d(0x36c) * d(0x360)) as f32 as f64;
        Some([
            (d(0xbc) * f * d(0x330)) as f32,
            (d(0x33c) * f * d(0xc0)) as f32,
            (f * d(0x348) * d(0xc4)) as f32,
        ])
    }
}

impl std::fmt::Debug for BattleEngine<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BattleEngine")
    }
}

/// Ch_ElemGetMatrix (8342c0): the element is one the body's motion relation lists (any below the count without
/// one).
fn body_listed(body: &crate::battle::bodies::Body, e: usize) -> bool {
    crate::battle::bodies::element_listed(body, e)
}

/// A handle names a slot's body (slot + 1; 0 none).
fn handle_slot(h: u32) -> Option<usize> {
    let s = h.checked_sub(1)? as usize;
    (s < r::SLOTS + crate::battle::bodies::EFFECT_BODIES).then_some(s)
}

/// Report a gap once per kind.
fn gap_once(what: &'static str) {
    static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !seen.contains(&what) {
        seen.push(what);
        log::error!("GAP: battle effects: {what}");
    }
}

impl BattleEngine<'_> {
    fn ask_sound(&mut self, call: SoundCall) {
        self.b.field_calls.push(crate::battle::FieldCall::Sound(call));
    }

    /// op_oef2_se_3d_on: a sequence starts; a stream stops the one playing and starts when it is one of the two
    /// cued.
    fn effect_sound(&mut self, sound: EffectSound, pan: i32, volume: i32) {
        match sound.kind {
            1 if sound.sequence >= 0 => {
                self.ask_sound(SoundCall::Play { sound: sound.sequence, pan, volume });
            }
            2 => {
                self.ask_sound(SoundCall::StreamStop);
                let cued = self.b.sounds.streams.contains(&sound.record);
                let sequence = self.b.sounds.stream_sequence;
                if cued && sequence != -1 {
                    self.ask_sound(SoundCall::Stream { sequence, volume, pan });
                }
            }
            _ => {}
        }
    }
}

impl EffectApi for BattleEngine<'_> {
    fn busy(&self) -> bool {
        // 7fce10: the ET machine's latch (DAT 11a0061, opcode c0) is set.
        self.st.et.latch != 0
    }
    fn effect_ready(&mut self, id: u32, n: i32) {
        self.with_scripts(|scripts, b, globals| crate::battle::effects::ready(scripts, b, globals, id, n));
    }
    fn motion_level(&self, id: u32) -> i32 {
        crate::battle::effects::motion_level(self.b, id)
    }
    fn effect_done(&mut self, id: u32) {
        crate::battle::effects::done(self.b, id);
    }
    fn damage_status(&self, attacker: u8, target: u8) -> crate::battle::effects::DamageStatus {
        crate::battle::effects::damage_status(self.b, attacker, target)
    }
    fn target_sort_list(&mut self, slot: u8, mode: i32) -> Vec<u8> {
        crate::battle::effects::target_sort_list(self.b, slot, mode)
    }
    fn target_list(&mut self, slot: u8) -> Vec<u8> {
        crate::battle::effects::target_list(self.b, slot)
    }
    fn target_random_list(&mut self, slot: u8) -> Vec<u8> {
        crate::battle::effects::target_random_list(self.b, slot, None)
    }
    fn chr_handle(&self, slot: u8) -> u32 {
        let s = usize::from(slot);
        let at = self.b.bodies.slot_of(s);
        if s < r::SLOTS && self.b.bodies.get(s).is_some() { at as u32 + 1 } else { 0 }
    }
    fn chr_position(&self, handle: u32) -> [f32; 3] {
        handle_slot(handle).and_then(|s| self.b.bodies.get(s)).map_or([0.0; 3], |body| body.chr.pos())
    }
    fn place_chr(&mut self, handle: u32, p: [f32; 3]) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_pos(p);
        }
    }
    fn chr_point(&self, handle: u32, point: u32) -> [f32; 4] {
        // 8354f0 over the body's last batch: the option point when any of it is set, else the body's draw place
        // (w 1) when point 0 has no w, else point 0 (chr::elements::point).
        let Some(s) = handle_slot(handle).filter(|&s| self.b.bodies.get(s).is_some()) else {
            return [0.0; 4];
        };
        crate::battle::places::option_point(self.b, s, point as usize)
    }
    fn chr_centre(&self, _handle: u32) -> [f32; 4] {
        gap_once("a battle body's centre (0x74, +0x694) is not kept");
        [0.0; 4]
    }
    fn chr_ground(&self, handle: u32) -> f32 {
        handle_slot(handle)
            .and_then(|s| self.b.bodies.get(s))
            .map_or(0.0, |body| body.chr.f32(crate::chr::GROUND))
    }
    fn paid_gil(&self) -> i32 {
        self.b.globals.paid_gil
    }
    fn chr_id(&self, slot: u8) -> u32 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { self.b.records.get(s).u32_at(4) } else { 0 }
    }
    fn drain_order(&self, attacker: u8) -> Vec<u8> {
        crate::battle::effects::drain_order(self.b, attacker)
    }
    fn damage_info(&self, attacker: u8, target: u8) -> [i32; 4] {
        crate::battle::effects::damage_info(self.b, attacker, target)
    }
    fn set_damage_all(&mut self, attacker: u8, target: i32, flags: u32) -> i32 {
        let run = crate::ppp::driver::RUNS.load(std::sync::atomic::Ordering::Relaxed);
        log::trace!(
            "battle: effect hits on slot {target:#x} by {attacker:#x} ({flags:#x}) at effect run {run}"
        );
        let left = crate::battle::hits::set_damage_all(
            self.b,
            attacker,
            target,
            flags,
            &mut self.st.rng_streams,
            &mut self.globals[0],
        );
        self.with_scripts(crate::battle::commands::run_reactions);
        left
    }
    fn colour_mul(&self) -> [f32; 4] {
        self.st.globals.colour_mul
    }
    fn set_colour_mul(&mut self, c: [f32; 4]) {
        self.st.globals.colour_mul = c;
    }
    fn colour_add(&self) -> [i32; 4] {
        // 908660: each offset + 128.0 (double), __ftol2.
        self.st.globals.colour_add.map(|v| (f64::from(v) + 128.0) as i32)
    }
    fn set_colour_add(&mut self, c: [i32; 4]) {
        self.st.globals.colour_add = c.map(|v| (v - 0x80) as f32);
    }
    fn back_colour(&self) -> [i32; 4] {
        super::fog::back(self.st)
    }
    fn set_back_colour(&mut self, c: [i32; 4]) {
        // 90a040: the bytes, and the remaster's background (r, g, b / 255) unless magic 0x2c2 is loaded.
        self.st.ps_fog.back = c.map(|v| v as u8);
        if self.b.magic_file != Some(0x2c2) {
            let back = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0];
            self.st.globals.hd_scene.back = back;
            self.st.background = Some(back);
        }
    }
    fn display_clear(&mut self, bits: u32) {
        self.st.map_display &= !bits;
    }
    fn display_set(&mut self, bits: u32) {
        self.st.map_display |= bits;
    }
    fn map_effects_on(&mut self, id: i32) {
        super::ship_spray::id_on(&mut self.st.map_effects, id);
    }
    fn map_effects_off(&mut self, id: i32) {
        super::ship_spray::id_off(&mut self.st.map_effects, id);
    }
    fn hide_map_effects(&mut self, id: i32) {
        super::map_fx::set_flag_10(self.st, id, true);
    }
    fn fog_limit(&self) -> f32 {
        self.st.globals.hd_scene.fog.limit
    }
    fn set_fog_limit(&mut self, v: f32) {
        self.st.globals.hd_scene.set_limit(v);
    }
    fn scene_render(&mut self, op: crate::ppp::sdk::SceneRender) {
        use crate::ppp::sdk::SceneRender as S;
        match op {
            S::ColourScale(c) => {
                self.st.map_display |= 4;
                self.st.globals.colour_mul = c;
            }
            S::MapColourFree => {
                self.st.map_display &= !4;
                self.st.globals.colour_mul = [1.0; 4];
                self.background_back();
            }
            S::Bright => {
                self.st.map_display = self.st.map_display & !4 | 1;
                self.st.globals.colour_mul = [1.0; 4];
                self.background_back();
                self.set_light_colour([1.0; 3]);
            }
            S::Dark => {
                self.st.map_display = self.st.map_display & !1 | 4;
                self.st.globals.colour_mul = [0.0; 4];
                self.background_kept([0.0; 4]);
                self.set_light_colour([0.0; 3]);
            }
            S::Scissor => self.st.map_display |= 0x100,
            S::Sky => self.st.map_display &= !0x100,
            S::Background(c) => self.background_kept(c),
            S::DrawMask(on) => {
                if on {
                    self.st.hidden_map_groups &= !4;
                } else {
                    self.st.hidden_map_groups |= 4;
                }
            }
            S::Clut(scale, shift) => {
                self.st.map_yiq.on = true;
                self.st.map_yiq.effect = (scale, shift);
            }
            S::ClutOff => self.st.map_yiq.on = false,
            S::ClutKeep(scale, shift) => self.st.map_yiq.own = (scale, shift),
        }
    }
    fn fog_colour(&self) -> [i32; 4] {
        super::fog::colour(self.st)
    }
    fn set_fog_colour(&mut self, c: [i32; 4]) {
        super::fog::set_colour(self.st, c);
    }
    fn scale_light_colour(&mut self, k: [f32; 3]) {
        // 66d3b0: the scale kept (+0xfc78) times k (1 until an effect sets one).
        let c = self.st.map_colour.unwrap_or([1.0; 3]);
        self.st.map_colour = Some([c[0] * k[0], c[1] * k[1], c[2] * k[2]]);
    }
    fn set_light_colour(&mut self, c: [f32; 3]) {
        self.st.map_colour = Some(c);
    }
    fn ambient(&self) -> [f32; 3] {
        self.st.globals.hd_scene.transformed_fog_colour
    }
    fn set_ambient(&mut self, c: [f32; 3]) {
        // 643270: a plain store (no fog manager copy).
        self.st.globals.hd_scene.transformed_fog_colour = c;
    }
    fn blur(&mut self, v: i32) {
        self.st.globals.screen.blur(v as i16);
    }
    fn screen_offset(&mut self, x: u32, y: u32) {
        self.cam().set_screen_shake([x, y]);
    }
    fn magic_id(&self) -> i32 {
        self.b.magic_file.unwrap_or(-1)
    }
    fn effect_camera_open(&mut self) -> u32 {
        // MsSetMouseCamera (an empty function in this build), then the pause and the camera.
        crate::battle::camera::special_camera_pause(self.b, 1);
        let mut cam = std::mem::take(self.cam());
        let h = crate::battle::camera::effect_camera(self.b, &mut cam, 4, 0, 7);
        cam.move_stop(h, 0);
        cam.move_stop(h, 1);
        *self.cam() = cam;
        h
    }
    fn effect_camera_close(&mut self, handle: u32) {
        // MsSetMouseCamera only with the debug flag (DAT 2322790), off in the game.
        if handle != 0 {
            crate::battle::camera::special_camera_pause(self.b, 0);
            // MsBattleGetStatus: a battle runs while its effects do, so MsEffectCameraEnd(0) is not called here.
        }
    }
    fn effect_cameras_end(&mut self) {
        let mut cam = std::mem::take(self.cam());
        let owed = crate::battle::camera::effect_camera_end(self.b, &mut cam, false, true);
        *self.cam() = cam;
        let end = crate::battle::commands::END_CAMERA;
        if owed && crate::battle::scripts::request(self.scripts, self.b, 0, Some(0), end).is_none() {
            log::trace!("battle: no script has the end camera event an effect asks for");
        }
    }
    fn camera_get(&mut self, owner: u32, n: u32, kind: u32) -> u32 {
        // 7877d0: effect camera n kept once taken; one the field's effects kept is the same table's first.
        let field = std::mem::take(&mut self.st.effects.camera);
        if field != 0 && self.b.globals.effect_cameras[0] == 0 {
            self.b.globals.effect_cameras[0] = field;
        }
        let mut cam = std::mem::take(self.cam());
        let h = crate::battle::camera::effect_camera(self.b, &mut cam, owner, n, kind);
        *self.cam() = cam;
        h
    }
    fn camera_open(&mut self, owner: u32, record: u32, kind: u32) -> u32 {
        self.cam().camera_get(owner, record, kind)
    }
    fn camera_free(&mut self, handle: u32) {
        self.cam().free_handle(handle);
    }
    fn screen_slot(&mut self, slot: u32, on: bool, record: u8) {
        self.cam().screen_set_on_record(slot, u8::from(on), record);
    }
    fn screen_rectangles(&mut self, slot: u32, rectangle: [i32; 4], kind: u32) {
        self.cam().screen_set_rect_a(slot, rectangle, kind);
        self.cam().screen_set_rect_b(slot, rectangle);
    }
    fn screen_trail(&mut self, alpha: i16, frames: i16) {
        self.st.globals.screen.accumulation(alpha, frames);
    }
    fn camera_move_stop(&mut self, handle: u32, side: u32) {
        self.cam().move_stop(handle, side);
    }
    fn special_camera_pause(&mut self, v: u8) {
        crate::battle::camera::special_camera_pause(self.b, v);
    }
    fn camera_active(&self, record: u32) -> u32 {
        self.cam_ref().active_handle(record)
    }
    fn camera_move_time(&mut self, handle: u32, side: u32, by_angles: u8, profile: [i16; 4]) {
        self.cam().set_move_time(handle, side, by_angles, profile);
    }
    fn battle_event(&self) -> Option<u16> {
        self.b.event
    }
    fn camera_set_vec(&mut self, handle: u32, side: u32, v: [f32; 4]) {
        self.cam().set_vec(handle, side, v);
    }
    fn camera_set_roll(&mut self, handle: u32, roll: f32) {
        self.cam().set_roll(handle, roll);
    }
    fn camera_set_distance(&mut self, handle: u32, distance: f32) {
        self.cam().set_screen_distance(handle, distance);
    }
    fn camera_shown(&self, side: u32) -> [f32; 3] {
        self.cam_ref().shown_output(side)
    }
    fn camera_distance(&self) -> f32 {
        let cam = self.cam_ref();
        cam.f32(cam.screen_record + 0xc9c)
    }
    fn effect_view(&mut self, focus: [f32; 4], eye: [f32; 4], distance: f32, roll: f32) {
        self.cam().effect_view_set(Some(focus), Some(eye), distance, roll);
    }
    fn effect_view_off(&mut self) {
        self.cam().effect_view_off();
    }
    fn sounds_cue(&mut self, sounds: &[EffectSound], mask: u32) {
        // (Not magic 0x1fb's.)
        if self.b.magic_file == Some(0x1fb) {
            return;
        }
        for project in sounds.iter().flat_map(|s| s.projects).flatten() {
            self.ask_sound(SoundCall::Load(i32::from(project)));
        }
        let list = &mut self.b.sounds.effect_banks;
        for s in sounds {
            if list.len() < 0x20 && !list.iter().any(|e| e.0 == s.sequence) {
                list.push((s.sequence, mask));
            }
        }
    }
    fn sound_on(&mut self, sound: EffectSound, pan: i32, volume: i32) {
        self.effect_sound(sound, pan, volume * 0x7f / 256);
    }
    fn sound_play(&mut self, sound: EffectSound, place: [f32; 4], volume: i32) {
        let view = self.st.cam_view.unwrap_or(crate::chr::elements::IDENTITY);
        let (volume, pan) = crate::battle::sounds::volume_pan(&view, place, volume);
        self.effect_sound(sound, pan, volume);
    }
    fn sound_move(&mut self, sound: EffectSound, place: [f32; 4], volume: i32) -> bool {
        let view = self.st.cam_view.unwrap_or(crate::chr::elements::IDENTITY);
        let (volume, pan) = crate::battle::sounds::volume_pan(&view, place, volume);
        match sound.kind {
            1 if sound.sequence >= 0 => {
                if !self.st.sound.is_playing(sound.sequence) {
                    return false;
                }
                self.ask_sound(SoundCall::Pan(sound.sequence, pan));
                self.ask_sound(SoundCall::Volume(sound.sequence, volume));
                true
            }
            2 => {
                self.ask_sound(SoundCall::StreamVolume(volume));
                self.ask_sound(SoundCall::StreamPan(pan));
                true
            }
            _ => false,
        }
    }
    fn sounds_free(&mut self, mask: u32) {
        crate::battle::sounds::effect_banks_free(self.b, mask);
    }
    fn sounds_loading(&self) -> bool {
        // TkSndReportStatus: with no bank loading, none is busy.
        false
    }
    fn sound_stream(&mut self, sound: EffectSound, n: i32) {
        // op_oef2_stream_cue (the slot's record), and 800170's take of it through 81cef0: the stream's sequence
        // (DAT c49498) while a magic file is loaded (c64ca0), else the original's "FMOD SFX ERROR" and none.
        if sound.kind == 2 {
            let magic = self.b.magic_file.is_some();
            let s = &mut self.b.sounds;
            s.streams[(n & 1) as usize] = sound.record;
            if magic {
                s.stream_sequence = sound.sequence;
            } else {
                log::warn!("a battle stream cued with no magic file (81cef0's FMOD SFX ERROR): none");
            }
        }
    }
    fn sound_fade(&mut self, sound: EffectSound, frames: i32) {
        if sound.kind == 1 {
            self.ask_sound(SoundCall::Fade { sound: sound.sequence, frames, volume: 0 });
        }
    }
    fn screen_fade(&mut self, frames: i16, fade_in: bool, white: bool) {
        self.st.globals.screen.fade(frames, fade_in, white);
    }
    fn music_fade(&mut self, frames: i32) {
        self.ask_sound(SoundCall::MusicVolume { volume: 0, frames });
    }
    fn rcef_main(&mut self) -> &mut Vec<u8> {
        &mut self.st.rcef_main
    }
    fn world_to_texture(&mut self, ask: crate::ppp::vfx::WorldToTexture) {
        self.b.world_textures_asked += 1;
        let asked = self.b.world_textures_asked;
        self.b.world_texture = Some(crate::ppp::vfx::WorldToTexture { asked, ..ask });
    }
    fn set_draw_situation(&mut self, handle: u32, v: u8) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_u8(0x187, v);
        }
        // (graphicCharacterInstanceSetDrawSituation: the render instance's +0x15, read by the scene's draw
        // situation events — 6589e0 and processVFXDrawEvent's case 0, made by Ch_SysDrawSetSituation.)
    }
    fn hsv_make(&mut self, handle: u32) {
        // (The CLUT colours kept are the PS2 records'.) The remaster draws the body's meshes in HSVPass.
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::note_hsv(body, [0.0, 0.0, 0.0, -1.0]);
        }
    }
    fn hsv_set(&mut self, handle: u32, h: i32, s: i32, v: i32, a: i32) {
        // The CLUT shift is the PS2 records'. With s + v = 0 the shade ID put back is the body's own.
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::note_hsv(body, [h as f32, s as f32, v as f32, a as f32]);
        }
    }
    fn body_key(&self, handle: u32) -> Option<usize> {
        // A slot's body is keyed by its slot after the field's workers (the bodies snapshot's `worker`).
        let s = handle_slot(handle).filter(|&s| self.b.bodies.get(s).is_some())?;
        Some(crate::battle::bodies::BODY_KEYS + self.b.bodies.slot_of(s))
    }
    fn body_scale(&self, handle: u32) -> [f32; 3] {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get(s)) else { return [0.0; 3] };
        [body.chr.f32(0x5c), body.chr.f32(0x60), body.chr.f32(0x64)]
    }
    fn set_body_scale(&mut self, handle: u32, mask: u32, v: [f32; 3]) {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        for (k, x) in v.iter().enumerate() {
            if mask >> k & 1 != 0 {
                body.chr.set_f32(0x5c + 4 * k as u32, *x);
            }
        }
    }
    fn home_place_now(&self, slot: u8) -> [f32; 4] {
        crate::battle::places::chr_place(self.b, usize::from(slot))
    }
    fn facing(&self, slot: u8) -> Option<f32> {
        crate::battle::places::facing(self.b, usize::from(slot))
    }
    fn set_scripts_byte(&mut self, slot: u8, v: u8) {
        if usize::from(slot) < r::FULL_SLOTS {
            self.b.records.get_mut(usize::from(slot)).set_u8(0x420, v);
        }
    }
    fn take_pushes(&mut self, handle: u32, on: bool) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            let f = body.chr.u32(crate::chr::FLAGS);
            body.chr.set_u32(crate::chr::FLAGS, if on { f & !0x100 } else { f | 0x100 });
        }
    }
    fn set_body_motion_speed(&mut self, handle: u32, speed: u16) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_u16(crate::chr::MOTION_SPEED, speed);
        }
    }
    fn set_bone_param(&mut self, handle: u32, name: &str, value: [f32; 4]) {
        let Some(b) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        match b.bone_params.iter_mut().find(|(n, _)| n == name) {
            Some(slot) => slot.1 = value,
            None => b.bone_params.push((name.to_string(), value)),
        }
    }
    fn set_surface(&mut self, handle: u32, mode: u32) {
        let Some(b) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        // (6dfad0: characters swapped already keep what they have.)
        if b.surface.as_ref().is_none_or(|s| s.effect.is_none()) {
            b.surface = crate::ppp::Surface::new(mode);
        }
    }
    fn set_surface_texture(&mut self, handle: u32, magic: u32, name: &'static str, page: u32) {
        let asked = crate::ppp::vfx::Texture { page, format: 0x13, width: 0, height: 0 };
        let file = super::effects::texture_lookup(self.st, Some(magic), true).file_of(asked, None);
        let Some(b) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        let (Some(surface), Some(file)) = (b.surface.as_mut(), file) else { return };
        match surface.textures.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = file,
            None => surface.textures.push((name, file)),
        }
    }
    fn replace_texture(&mut self, handle: u32, magic: u32, page: u32) {
        let asked = crate::ppp::vfx::Texture { page, format: 0x13, width: 0, height: 0 };
        let file = super::effects::texture_lookup(self.st, Some(magic), true).file_of(asked, None);
        let Some(b) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        let Some(file) = file else {
            log::error!("GAP: effect {magic}: its texture {page} for a body is not loaded");
            return;
        };
        let textures = vec![("TextureSampler", file)];
        b.surface = Some(crate::ppp::Surface { effect: None, textures });
        b.face_layers.clear();
    }
    fn texture_animation(&mut self, handle: u32, on: bool) {
        if let Some(b) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            b.texture_animation_off = !on;
        }
    }
    fn clear_bone_params(&mut self) {
        for s in 0..r::FULL_SLOTS {
            if let Some(b) = self.b.bodies.get_mut(s) {
                b.surface = b.surface.take().filter(|s| s.effect.is_none());
                b.bone_params.clear();
            }
        }
    }
    fn chr_heading(&self, handle: u32) -> f32 {
        handle_slot(handle)
            .and_then(|s| self.b.bodies.get(s))
            .map_or(0.0, |body| body.chr.f32(crate::chr::HEADING))
    }
    fn chr_facing(&self, handle: u32) -> f32 {
        handle_slot(handle)
            .and_then(|s| self.b.bodies.get(s))
            .map_or(0.0, |body| body.chr.f32(crate::chr::FACING))
    }
    fn height_mode(&self, slot: u8) -> i32 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { i32::from(self.b.records.get(s).u8_at(0x505) as i8) } else { 0 }
    }
    fn effect_motion(&mut self, slot: u8, motion: u32) -> i32 {
        crate::battle::bodies::effect_motion(self.b, slot, motion)
    }
    fn chr_motion_stop(&mut self, handle: u32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.stop_motion();
        }
    }
    fn chr_motion_blend(&mut self, handle: u32, frames: i32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_blend(frames);
        }
    }
    fn map_groups(&self) -> u32 {
        // DAT 18ded0c: a bit per group drawn (Aerugo keeps the groups not drawn).
        !self.st.hidden_map_groups
    }
    fn set_map_groups(&mut self, v: u32) {
        self.st.hidden_map_groups = !v;
    }
    fn hide_switch(&self) -> bool {
        self.b.globals.hide_switch
    }
    fn motion_flag(&mut self, slot: u8) {
        if usize::from(slot) < r::FULL_SLOTS {
            let rec = self.b.records.get_mut(usize::from(slot));
            rec.set_u8(0x3f3, 1);
            rec.set_u8(r::MOTION_NUMBER, 0xff);
        }
    }
    fn own_body_motion(&mut self, handle: u32, motion: u32) -> i32 {
        handle_slot(handle).map_or(-1, |s| crate::battle::bodies::own_body_motion(self.b, s, motion as i32))
    }
    fn motion_clock(&self, handle: u32) -> i32 {
        handle_slot(handle)
            .and_then(|s| self.b.bodies.get(s))
            .map_or(0, |body| body.chr.i32(crate::chr::MOTION_CLOCK))
    }
    fn effect_speed(&mut self, slot: u8, speed: i32) {
        let s = usize::from(slot);
        if s >= r::FULL_SLOTS {
            return;
        }
        let rec = self.b.records.get_mut(s);
        if speed < 0 {
            rec.set_u8(r::USES_OWN_MOTION_SPEED, 0);
        } else {
            rec.set_u16(r::OWN_MOTION_SPEED, speed as u16);
            rec.set_u8(r::USES_OWN_MOTION_SPEED, 1);
        }
        crate::battle::bodies::motion_speed(self.b, s);
    }
    fn motion_speed(&self, slot: u8) -> u16 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { self.b.records.get(s).u16_at(r::MOTION_SPEED) } else { 0 }
    }
    fn shade_rgb(&mut self, handle: u32, rgb: [f32; 3], frames: i32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::shade_rgb(&mut body.chr, rgb, frames);
        }
    }
    fn keep_part_masks(&mut self, handle: u32, keep: bool) {
        self.st.et.status_keep(handle, keep);
    }
    fn voice_standby(&mut self) -> bool {
        use crate::battle::natives::VoiceRequest;
        let g = &mut self.b.globals;
        if g.voice_id == 0 {
            return false;
        }
        if !g.voice_stream {
            g.voice_requests.push(VoiceRequest::Standby(g.voice_id as i32));
        }
        g.voice_stream
    }
    fn voice_start(&mut self) -> bool {
        use crate::battle::natives::VoiceRequest;
        let g = &mut self.b.globals;
        if g.voice_id == 0 {
            return false;
        }
        // (The system text set beside it, 79d090, only a development switch shows.)
        if !g.voice_stream {
            g.voice_requests.push(VoiceRequest::Start);
        }
        g.voice_stream
    }
    fn voice_running(&self) -> bool {
        self.b.globals.voice_stream
    }
    fn set_vertex_colours(&mut self, handle: u32, v: crate::ppp::party_skills::VertexColours) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.vertex_colours = Some(v);
        }
    }
    fn end_motion(&mut self, slot: u8, how: i32) {
        if usize::from(slot) < r::FULL_SLOTS {
            self.with_scripts(|scripts, b, globals| {
                crate::battle::effects::end_motion(scripts, b, globals, usize::from(slot), how)
            });
        }
    }
    fn second_motion(&mut self, id: u32) {
        self.with_scripts(|scripts, b, globals| {
            crate::battle::effects::effect_second_motion(scripts, b, globals, id)
        });
    }
    fn motion_number(&self, slot: u8) -> u8 {
        self.b.records.get(usize::from(slot)).u8_at(r::MOTION_NUMBER)
    }
    fn motion_check(&self, slot: u8) -> i32 {
        let s = usize::from(slot);
        if s >= r::FULL_SLOTS {
            return -1;
        }
        let rec = self.b.records.get(s);
        match self.b.bodies.get(s) {
            Some(body) if rec.u16_at(r::MOTION_SPEED) != 0 && body.chr.motion_plays() => 0,
            _ => -1,
        }
    }
    fn cloth_reset(&mut self, handle: u32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.cloth_reset = true;
        }
    }
    fn damage_limit(&self, attacker: u8, target: u8) -> i32 {
        crate::battle::effects::damage_limit(self.b, attacker, target)
    }
    fn open_limit_window(&mut self, id: u32) {
        crate::battle::effects::open_limit_window(self.b, id);
    }
    fn limit_sync(&self, slot: u8) -> i32 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS && self.b.records.get(s).u8_at(0xd24) != 0 { -1 } else { 0 }
    }
    fn set_effect_pause(&mut self, on: bool) {
        self.b.effect_pause = on;
    }
    fn effect_pause(&self) -> bool {
        self.b.effect_pause
    }
    fn set_menu_dim(&mut self, v: i32) {
        self.b.menu_dim = v;
    }
    fn vibration(&mut self, channel: i32, n: u32, table: std::sync::Arc<[u8]>) {
        self.st.vibration.play_from(channel, n, table);
    }
    fn vibration_stop(&mut self, channel: i32) {
        self.st.vibration.stop(channel);
    }
    fn effect_random(&mut self) -> u32 {
        self.st.rng_streams.next_master()
    }
    fn chr_hold(&mut self, handle: u32, on: bool) -> bool {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return false };
        let held = body.chr.u8(0x180);
        if on {
            body.chr.set_u8(0x180, held | 1);
        } else {
            let v = body.chr.u32(0x820) | 4;
            body.chr.set_u32(0x820, v);
            body.chr.set_u8(0x180, held & !1);
        }
        held & 1 != 0
    }
    fn model_parts(&self, handle: u32) -> Option<Vec<(u16, bool)>> {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get(s)) else {
            return Some(Vec::new());
        };
        if matches!(body.model, 0x10fb..=0x10fd | 0x1100) {
            return None;
        }
        let d = &body.data;
        Some(
            (0..d.parts)
                .map(|k| {
                    let bone = d.part_bones.get(k).copied().unwrap_or(0);
                    (bone, body.part_hidden.get(k).copied().unwrap_or(false))
                })
                .collect(),
        )
    }
    fn part_packet_sizes(&self, handle: u32) -> Option<Vec<u32>> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        Some(self.st.model_solids.get(&body.model)?.as_ref()?.packet_sizes())
    }
    fn set_hide_battle(&mut self, handle: u32, hide: bool) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::set_hide_bits(&mut body.chr, hide, crate::battle::bodies::HIDE_BATTLE);
        }
    }
    fn chr_map_id(&mut self, handle: u32, on: i32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::set_map_id(&mut body.chr, on);
        }
    }
    fn chr_bit13(&mut self, handle: u32, on: bool) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            let v = body.chr.u32(0x194) & !0x2000 | u32::from(on) << 13;
            body.chr.set_u32(0x194, v);
        }
    }
    fn shadow_part(&mut self, slot: u8, v: u8) {
        crate::battle::bodies::set_shadow_part_all(self.b, usize::from(slot), 2, v);
    }
    fn set_place_xz(&mut self, slot: u8, x: f32, z: f32) {
        if let Some(body) =
            self.b.bodies.get_mut(usize::from(slot)).filter(|_| usize::from(slot) < r::FULL_SLOTS)
        {
            let y = body.chr.pos()[1];
            body.chr.set_pos([x, y, z]);
        }
    }
    fn path_clear(&mut self, path: usize) {
        if let Some(n) = self.b.globals.spline_counts.get_mut(path) {
            *n = 0;
        }
    }
    fn path_add(&mut self, path: usize, slot: u8, kind: u8, point: Option<[f32; 4]>) {
        crate::battle::script_calls::spline_add(self.b, path, usize::from(slot), kind, point);
    }
    fn path_move(&mut self, path: usize, slot: u8, frames: u16, speed: f32, turn: u8) {
        crate::battle::script_calls::spline_move(self.b, path, usize::from(slot), frames, speed, turn);
    }
    fn set_place(&mut self, slot: u8, p: [f32; 4]) {
        if usize::from(slot) < r::FULL_SLOTS {
            crate::battle::places::set_body_place(self.b, usize::from(slot), p);
        }
    }
    fn home_place(&self, slot: u8) -> [f32; 4] {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { crate::battle::places::battle_place(self.b, s) } else { [0.0; 4] }
    }
    fn reach(&self, slot: u8) -> f32 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS && self.b.bodies.get(s).is_some() {
            let rec = self.b.records.get(s);
            rec.f32_at(0x4e4) * rec.f32_at(0x3a8)
        } else {
            0.0
        }
    }
    fn set_visible(&mut self, slot: u8, part: usize, on: u8) {
        if usize::from(slot) < r::FULL_SLOTS {
            crate::battle::natives::set_visible(self.b, usize::from(slot), part, on);
        }
    }
    fn body_hits(&mut self, slot: u8, on: u8) {
        crate::battle::bodies::set_shadow_part_all(self.b, usize::from(slot), 2, on);
    }
    fn pause_effects(&mut self, on: bool) {
        self.b.et_calls.extend((0..0x1f).map(|s| crate::et::status::EtCall::Pause(s, on)));
    }
    fn shade(&mut self, slot: u8, a: i32, frames: i32) {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS {
            crate::battle::bodies::transparency_all(self.b, s, f32::from_bits(a as u32), frames);
        }
    }
    fn battle_list(&self, kind: u32) -> Vec<u8> {
        crate::battle::effects::battle_list(self.b, kind)
    }
    fn set_texture_base(&mut self, _handle: u32, _clut: bool, _record: i32, _base: i32) {
        // (The PS2 texture records' bases: the remaster's draw takes the character's own materials.)
    }
    fn step_back_rows(&mut self) {
        for s in 0..0x12 {
            let rec = self.b.records.get_mut(s);
            let row = rec.u8_at(0x4fc).wrapping_sub(1);
            rec.set_u8(0x4fc, row);
            rec.set_u8(0x509, row);
        }
    }
    fn set_calc_norm(&mut self, handle: u32, on: bool) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::set_calc_norm(&mut body.chr, i32::from(on));
        }
    }
    fn drawn_by_effects(&mut self, handle: u32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.by_effects = true;
        }
    }
    fn hide_effect(&mut self, handle: u32, hide: bool) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::set_hide_bits(&mut body.chr, hide, crate::battle::bodies::HIDE_EFFECT);
        }
    }
    /// A motion sequence's code −3: the body's next blend (as the field's).
    fn chr_motion_repeat(&mut self, handle: u32, n: i32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_next_blend(n);
        }
    }
    /// 0x98 chr_set_shade_a (82b900 → 82b990): the body's transparency (+0x354) to `to` over `frames`.
    fn chr_transparency(&mut self, handle: u32, to: f32, frames: i32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::move_value(&mut body.chr, crate::chr::TRANSPARENCY, to, frames);
        }
    }
    fn set_cloth_wind(&mut self, handle: u32, wind: Option<[f32; 3]>) {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        let c = &mut body.chr;
        for (k, v) in wind.into_iter().flatten().enumerate() {
            c.set_f32(0x804 + 4 * k as u32, v);
        }
        let f = c.u32(crate::chr::FLAGS2);
        c.set_u32(crate::chr::FLAGS2, if wind.is_some() { f | 2 } else { f & !2 });
    }
    fn weapon_handle(&self, slot: u8, k: usize) -> u32 {
        let w = crate::battle::bodies::weapon_handle(self.b, usize::from(slot), k);
        w.map_or(0, |w| self.b.bodies.slot_of(w) as u32 + 1)
    }
    fn detach_weapon(&mut self, slot: u8, k: usize) {
        crate::battle::bodies::detach_weapon(self.b, usize::from(slot), k);
    }
    fn weapon_hide_effect(&mut self, slot: u8, hide: bool) {
        let body = crate::battle::bodies::weapon_handle(self.b, usize::from(slot), 0);
        if let Some(body) = body.and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::set_hide_bits(&mut body.chr, hide, crate::battle::bodies::HIDE_EFFECT);
        }
    }
    fn weapon_flag(&mut self, slot: u8, on: bool) {
        let body = crate::battle::bodies::weapon_handle(self.b, usize::from(slot), 0);
        if let Some(body) = body.and_then(|s| self.b.bodies.get_mut(s)) {
            let f = body.chr.u32(crate::chr::FLAGS2);
            body.chr.set_u32(crate::chr::FLAGS2, f & !8 | u32::from(on) << 3);
        }
    }
    fn chr_effect_level(&self, handle: u32) -> u32 {
        handle_slot(handle).and_then(|s| self.b.bodies.get(s)).map_or(0, |body| body.chr.u32(0x408))
    }
    fn set_chr_effect_level(&mut self, handle: u32, level: u32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_u32(0x408, level);
        }
    }
    fn motion_signals(&self, slot: u8) -> u32 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { self.b.records.get(s).u32_at(r::MOTION_SIGNALS) } else { 0 }
    }
    fn wait_motion(&self, handle: u32) -> i32 {
        handle_slot(handle).and_then(|s| self.b.bodies.get(s)).map_or(0, |body| i32::from(body.chr.i8(0x736)))
    }
    fn wait_motion_check(&mut self, slot: u8) -> i32 {
        let s = usize::from(slot);
        if s >= r::FULL_SLOTS {
            return -1;
        }
        let waiting = self.b.bodies.get(s).is_some_and(|body| body.chr.i8(0x736) != 0);
        let rec = self.b.records.get(s);
        if self.b.bodies.get(s).is_some()
            && rec.u16_at(r::MOTION_SPEED) != 0
            && waiting
            && rec.u8_at(r::MOTION_STARTING) == 0
        {
            // 7878a0: the slot and its motion (+0x3f0) noted as the one waited for (DAT ca08 / ca09).
            self.b.globals.waiting_slot = slot;
            self.b.globals.waiting_motion = self.b.records.get(s).u8_at(r::MOTION_NUMBER);
            return 0;
        }
        -1
    }
    fn summoner(&self, slot: u8) -> u8 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { self.b.records.get(s).u8_at(0x6d1) } else { 0 }
    }
    fn enable_draw(&mut self, on: bool) {
        gap_once("the scene's draw switches (Sg_EnableDrawMap / Chr / Menu / Gui) are not ported");
        log::trace!("battle: the scene's draws on {on}");
    }
    fn chr_height(&self, slot: u8) -> f32 {
        let s = usize::from(slot);
        match self.b.bodies.get(s) {
            Some(body) if s < r::FULL_SLOTS => body.chr.f32(0x4f0) * self.b.records.get(s).f32_at(0x3a4),
            _ => 0.0,
        }
    }
    fn chr_width(&self, slot: u8) -> f32 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { crate::battle::places::width(self.b, s) } else { 0.0 }
    }
    fn set_event_bit(&mut self, bit: u8) {
        self.st.engine.event_bits |= 1 << (bit & 31);
    }
    fn event_bit(&self, bit: u8) -> bool {
        self.st.engine.event_bits & 1 << (bit & 31) != 0
    }
    fn motion_done(&self, slot: u8) -> u8 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { self.b.records.get(s).u8_at(0x3f4) } else { 0 }
    }
    fn record_u8(&self, slot: u8, at: usize) -> u8 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { self.b.records.get(s).u8_at(at) } else { 0 }
    }
    fn effect_number(&self) -> u32 {
        self.b.commands.effect_id
    }
    fn damage_result(&self, attacker: u8, target: u8) -> (i32, u32) {
        let (code, _, _, left) =
            crate::battle::hits::damage_result(self.b, usize::from(attacker), usize::from(target));
        (code, left)
    }
    fn set_chr_motion_speed(&mut self, handle: u32, v: u16) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_u16(crate::chr::MOTION_SPEED, v);
        }
    }
    fn chr_effect_index(&self, handle: u32) -> u32 {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get(s)) else { return 0 };
        let c = &body.chr;
        if c.u8(0x186) == 2 {
            return !(c.u32(crate::chr::FLAGS) >> 29) & 1 | 8;
        }
        let table = (c.u32(0x828) >> 9 & 3) as usize;
        u32::from(self.st.engine.id_effects.get(self.st.engine.id_set * 4 + table).copied().unwrap_or(0))
    }
    fn face(&mut self, slot: u8, f: f32) {
        if usize::from(slot) < r::FULL_SLOTS {
            crate::battle::places::set_facing(self.b, usize::from(slot), f);
        }
    }
    fn timed_move(
        &mut self,
        slot: u8,
        kind: u8,
        other: u8,
        start: f32,
        frames: i32,
        speed_up: i32,
        slow_down: i32,
        short: f32,
        extra: f32,
        lower: f32,
        rise: f32,
    ) {
        if usize::from(slot) < r::FULL_SLOTS {
            crate::battle::moves::set_move(
                self.b,
                usize::from(slot),
                kind,
                other,
                start,
                frames,
                speed_up,
                slow_down,
                short,
                extra,
                lower,
                rise,
            );
        }
    }
    fn move_reset(&mut self, slot: u8) {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS {
            let rec = self.b.records.get_mut(s);
            rec.set_u8(0x415, 0);
            rec.set_u16(0x417, 0);
        }
    }
    fn home_height(&self, slot: u8) -> f32 {
        let s = usize::from(slot);
        if s >= r::FULL_SLOTS {
            return 0.0;
        }
        let rec = self.b.records.get(s);
        let keeps = (rec.u8_at(0x608) == 0 && (rec.u8_at(0xdcc) == 0 || rec.u8_at(0xde7) != 0))
            || rec.u8_at(0x50d) != 0;
        if keeps { rec.f32_at(0x534) } else { 0.0 }
    }
    fn chr_u8(&self, handle: u32, at: u32) -> u8 {
        handle_slot(handle).and_then(|s| self.b.bodies.get(s)).map_or(0, |body| body.chr.u8(at))
    }
    fn chr_step(&self, handle: u32) -> [f32; 3] {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get(s)) else { return [0.0; 3] };
        let c = &body.chr;
        std::array::from_fn(|k| {
            c.f32(crate::chr::PREV + k as u32 * 4) - c.f32(crate::chr::POS + k as u32 * 4)
        })
    }
    fn water_height(&self) -> f32 {
        gap_once("the battle's water surface (Sg_GetSuimen, DAT 013009d8) is not kept");
        0.0
    }
    fn battle_facing(&self, slot: u8) -> f32 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { crate::battle::places::battle_facing(self.b.records.get(s)) } else { 0.0 }
    }
    fn formation_special(&self) -> bool {
        self.b.special()
    }
    fn effect_body(&mut self, model: u16) -> u32 {
        let data = self.st.battle_model_data(model);
        // (Every file asks for the model's motions with it: 0x6c(model, 1).)
        self.st.read_motion_file((0, 1, model));
        self.b.bodies.groups = self.st.motion_groups.clone();
        let slot = crate::battle::bodies::allocate_effect_body(self.b, model, data);
        log::trace!(
            "battle effect: body {slot:#x} of model {model:#x} (its ET status entry, op_et_monster_init, is not made)"
        );
        slot as u32 + 1
    }
    fn chr_attach(&mut self, child: u32, parent: u32, key: u32) {
        let Some(c) = child.checked_sub(1) else { return };
        let p = parent.checked_sub(1).map(|p| p as usize);
        crate::battle::bodies::chr_attach(self.b, c as usize, p, key);
    }
    fn reel_kind(&self, slot: u8) -> i32 {
        crate::battle::reels::reel_kind(self.b, slot)
    }
    fn reel_read(&mut self, slot: u8, n: usize) -> (u8, u8, Vec<u8>) {
        let (hits, result) = crate::battle::reels::read_result(self.b, slot, n);
        let rec = self.b.records.get(usize::from(slot));
        (hits, result, rec[0xd40..0xd60].to_vec())
    }
    fn reel_result(&mut self, slot: u8, symbols: [[u8; 3]; 4], left: f32, total: f32) {
        // Applied in the battle's next frame, where its hit calculation has what it needs (as MsMenuLimitSet).
        self.b.commands.reel_result = Some((slot, symbols, left, total));
    }
    fn reel_call(&mut self, call: crate::battle::limit_windows::ReelCall) {
        crate::battle::limit_windows::reel_call(self.b, call);
    }
    fn reel_time_left(&self) -> f32 {
        self.b.commands.reel_window.map_or(0.0, |w| w.timer.left)
    }
    fn reel_window_ready(&self) -> bool {
        // 8977c0: shown and "bwakk" played to its end.
        self.b.commands.reel_window.is_some_and(|w| w.shown)
            && crate::battle::limit_windows::scene_played(self.b, "bwakk")
    }
    fn reel_good_done(&self) -> bool {
        // 8977e0: "bgood" played to its end.
        crate::battle::limit_windows::scene_played(self.b, "bgood")
    }
    fn set_focus(&mut self, channel: usize, value: i32) {
        let g = &mut self.b.globals;
        if let Some(f) = g.focus.get_mut(channel) {
            *f = value;
        }
        if value == 0 {
            g.focus_bits &= !1;
        } else {
            g.focus_bits |= 1 << (value as u32 & 31);
            g.scene_focus = true;
        }
    }
    fn switch_focus(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.b.globals.scene_focus, on)
    }
    fn model_effect_data(&mut self, model: u16) -> Option<std::sync::Arc<Vec<u8>>> {
        self.st.battle_model_data(model).effect
    }
    fn restart_magic_camera(&mut self, slot: u8) {
        self.b.motion_requests.push(crate::battle::moves::Deferred::MagicCamera { slot, entry: 0x88 });
    }
    fn weapon_model(&self, slot: u8) -> u16 {
        let save = &self.globals[0];
        let piece = save.get(0x55cc + usize::from(slot) * 0x94 + 0x2d).copied().unwrap_or(0xff);
        crate::battle::bodies::equipment_model(save, piece)
    }
    fn texture_anim_timer(&mut self, handle: u32, t: u8) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.anim_timer = Some(t);
        }
    }
    fn ui_draw(&mut self, c: crate::ui2d::UiCommand) {
        if c == crate::ui2d::UiCommand::ReelWindow {
            let mut list = Vec::new();
            crate::battle::limit_windows::draw_reel_window(self.b, &mut list);
            self.b.effect_ui.extend(list);
            return;
        }
        self.b.effect_ui.push(c);
    }
    fn depth_clear(&mut self, value: i32, in_entry: bool) -> Option<f32> {
        crate::battle::effects::depth_clear(self.b, value, in_entry)
    }
    fn summon_variant(&self) -> i32 {
        i32::from(self.b.summon_variant)
    }
    fn clear_doubled_wait(&mut self, slot: u8) {
        if usize::from(slot) < r::FULL_SLOTS {
            self.b.records.get_mut(usize::from(slot)).set_u8(r::DOUBLES_WAIT, 0);
        }
    }
    fn target_link_list(&mut self, slot: u8) -> Vec<u8> {
        crate::battle::effects::target_link_list(self.b, slot)
    }
    fn status_word_b(&self, slot: u8) -> u16 {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS { self.b.records.get(s).u16_at(0x616) } else { 0 }
    }
    fn libra_reset(&mut self) {
        crate::battle::menu::libra::reset(self.b);
    }
    fn libra_open(&mut self, target: u8) {
        crate::battle::menu::libra::open(self.b, target);
    }
    fn libra_state(&self) -> u16 {
        crate::battle::menu::libra::state(self.b)
    }
    fn libra_close(&mut self) {
        crate::battle::menu::libra::close(self.b);
    }
    fn loop_count(&self) -> u32 {
        self.b.loop_count
    }
    fn pad_pressed(&self, pad: usize) -> u16 {
        if pad == 0 { self.b.pad_pressed as u16 } else { 0 }
    }
    fn free_effect_body(&mut self, handle: u32) {
        let Some(s) = handle_slot(handle) else { return };
        crate::battle::bodies::free_effect_body(self.b, s);
    }
    fn blitz_partner(&self) -> i32 {
        use crate::battle::records::Fields;
        let save = &self.globals[0];
        let mut best = (-1i32, -1i32);
        for s in 0..7usize {
            let rec = self.b.records.get(s);
            if rec.u8_at(0x590) >> 1 & 1 == 0 || !crate::battle::setup::save_joined(save, s) {
                continue;
            }
            if rec.u8_at(0xdcc) != 0 || rec.u8_at(0xdce) != 0 {
                continue;
            }
            let affection = save
                .get(0x2c + s * 4..0x30 + s * 4)
                .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            if (!self.b.special() || s == 6) && best.1 < affection {
                best = (s as i32, affection);
            }
        }
        best.0
    }
    fn aeon(&self, slot: u8) -> bool {
        let record =
            self.b.tables.as_ref().and_then(|t| crate::battle::kernel_record(&t.ply_rom, u32::from(slot)));
        record.is_some_and(|k| k.bytes.get(0x10).is_some_and(|f| f & 4 != 0))
    }
    fn chosen(&self, slot: u8) -> bool {
        let s = usize::from(slot);
        s < r::FULL_SLOTS && self.b.records.get(s).u8_at(0xdda) != 0
    }
    fn set_hold_switch(&mut self, on: bool) {
        // 788b20: MsEffectStart's hold (DAT c9d6; 792e80 and MsBattleProcess read it too).
        self.b.globals.hold_switch = on;
    }
    fn chr_thickness(&self, handle: u32) -> f32 {
        handle_slot(handle).and_then(|s| self.b.bodies.get(s)).map_or(0.0, |b| b.data.block.thickness)
    }
    fn chr_model_height(&self, handle: u32) -> f32 {
        handle_slot(handle).and_then(|s| self.b.bodies.get(s)).map_or(0.0, |b| b.chr.f32(0x4f0))
    }
    fn hold_body(&mut self, slot: u8, held: bool) {
        // 100014e0 / 10001470 / 10004ce0: held, the effect's matrix takes the body's root (0x348
        // opus_chara_root_m_get) and the body follows it (0x34c); let go, a record's place becomes where its body
        // is (0x364 / 0x3fc) and the body its own again.
        let handle = self.chr_handle(slot);
        if handle == 0 {
            return;
        }
        if held {
            match self.chr_root(handle) {
                Some(m) => self.set_org(handle, Some(m)),
                None => gap_once("an effect holds a body before its first frame (no root matrix to take)"),
            }
        } else {
            let s = usize::from(slot);
            if s < 0x20 {
                let p = crate::battle::places::body_place(self.b, s);
                self.set_place(slot, p);
            }
            self.set_org(handle, None);
        }
    }
    fn set_chr_facing(&mut self, handle: u32, f: f32) {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        body.chr.set_f32(crate::chr::FACING, if f.is_finite() { f } else { 0.0 });
    }
    fn map_package_number(&self) -> u32 {
        self.st.globals.map_package_number
    }
    fn battle_label(&self) -> u32 {
        u32::from(self.b.area_id) << 16 | u32::from(self.b.encounter.battle.formation_id)
    }
    fn fixed_body(&self, slot: u8) -> bool {
        let s = usize::from(slot);
        s < r::FULL_SLOTS && self.b.records.get(s).u8_at(0x41f) != 0
    }
    fn unpushable(&self, slot: u8) -> bool {
        let s = usize::from(slot);
        s < r::FULL_SLOTS && {
            let rec = self.b.records.get(s);
            rec.u8_at(0x41e) != 0 || rec.u8_at(0xdce) != 0
        }
    }
    fn set_footsteps(&mut self, slot: u8, on: u8) {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS {
            self.b.records.get_mut(s).set_u8(0x40f, on);
        }
    }
    fn element_place(&self, handle: u32, element: u32) -> Option<[f32; 3]> {
        // Ch_ElemGetPos (833d10) without a vector: the place of the world matrix times the element's (past the
        // last element the world's own).
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        let Some(f) = body.frame.as_ref() else { return Some([0.0; 3]) };
        let e = element as usize;
        let m = crate::chr::elements::element_matrix(&f.world, &f.elems, e, body_listed(body, e))
            .unwrap_or(f.world);
        Some([m[12], m[13], m[14]])
    }
    fn standing_mesh(&self, handle: u32) -> Option<crate::chr::solid::Standing> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        let solid = self.st.model_solids.get(&body.model)?.as_ref()?;
        let path = crate::field::model_path(self.st.game?, body.model)?;
        solid.standing(&body.frame.as_ref()?.elems, &body.part_hidden, &path)
    }
    fn drawn_reach(&self, handle: u32, joints: bool) -> Option<crate::chr::drawn_bounds::Reach> {
        use crate::chr::drawn_bounds::{DrawnModel, part_places};
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        let elems = &body.frame.as_ref()?.elems;
        let rig = self.st.model_rigs.get(&body.model)?.as_ref()?;
        let path = crate::field::model_path(self.st.game?, body.model)?;
        let model = DrawnModel::read(self.st.vfs.as_ref()?.read(&path).ok()?)?;
        let places = part_places(rig, elems);
        let reach = if joints { model.joints_reach(&places, elems) } else { model.reach(&places, elems) };
        Some(reach.map(|c| c.map(|v| v * 1000.0)))
    }
    fn place_part(&mut self, handle: u32, part: usize, m: crate::chr::elements::Mat) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.placed_parts.retain(|(k, _)| *k != part);
            body.placed_parts.push((part, m));
        }
    }
    fn listen_to_steps(&mut self, handle: u32, on: bool) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.steps = on.then(Vec::new);
        }
    }
    fn steps_made(&mut self, handle: u32) -> Vec<u16> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s));
        body.and_then(|b| b.steps.as_mut()).map(std::mem::take).unwrap_or_default()
    }
    fn hold_cut(&mut self, slots: &[u8]) {
        self.b.cut = slots.to_vec();
    }
    fn hide_as_scripts(&mut self, handle: u32, hide: bool) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            crate::battle::bodies::set_hide_bits(&mut body.chr, hide, crate::battle::bodies::HIDE_BY_SCRIPT);
        }
    }
    fn clut_copy(&mut self, _handle: u32, _on: bool) {
        // (The PS2 texture records' palettes: the remaster's draw takes the character's own materials.)
    }
    fn element_base(&self, handle: u32, element: u32) -> Option<crate::chr::elements::Mat> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        let Some(f) = body.frame.as_ref() else { return Some(crate::chr::elements::IDENTITY) };
        let e = element as usize;
        let mut m = *f.elems.get(e)?;
        if body_listed(body, e) {
            for t in &mut m[12..15] {
                *t = (f64::from(*t) * 1000.0) as f32;
            }
        }
        Some(m)
    }
    fn drive_element(&mut self, handle: u32, element: u32, m: &crate::chr::elements::Mat) {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        let mut m = *m;
        for t in &mut m[12..15] {
            *t = (f64::from(*t) / 1000.0) as f32;
        }
        let e = element as usize;
        body.driven.retain(|(d, _)| *d != e);
        body.driven.push((e, m));
    }
    fn elements_again(&mut self, handle: u32) {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        let Some(rig) = self.st.model_rigs.get(&body.model).cloned().flatten() else { return };
        let (Some(f), Some((_, joints))) = (body.frame.as_mut(), body.joints.as_ref()) else { return };
        // (The elements it drove and what hangs on them; the others are the last batch's already.)
        let mut again = vec![false; f.elems.len()];
        for (i, j) in joints.iter().enumerate().take(f.elems.len()) {
            let parent = rig.bones.get(i).and_then(|b| b.parent);
            again[i] =
                f.driven.contains(&i) || parent.is_some_and(|p| again.get(p).copied().unwrap_or(false));
            if again[i] {
                let p =
                    parent.and_then(|p| f.elems.get(p).copied()).unwrap_or(crate::chr::elements::IDENTITY);
                f.elems[i] = crate::chr::elements::mul(&p, &crate::chr::elements::element_local(j));
            }
        }
        f.driven.clear();
    }
    fn chr_root(&self, handle: u32) -> Option<crate::chr::elements::Mat> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        // A body no batch has posed yet keeps the unit matrices it was allocated with (828b60).
        Some(body.frame.as_ref().map_or(crate::chr::elements::IDENTITY, |f| f.world))
    }
    fn set_shade_effect(&mut self, handle: u32, rgb: [f32; 3]) {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        let c = &mut body.chr;
        for (k, at) in [(0usize, 0xbc), (1, 0xc0), (2, 0xc4)] {
            c.set_f32(at, rgb[k]);
        }
        c.set_f32(0x334, rgb[0]);
        c.set_f32(0x340, rgb[1]);
        c.set_f32(0x34c, rgb[2]);
    }
    fn set_shadow_type(&mut self, handle: u32, v: u8) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_u8(crate::chr::SHADOW_TYPE, v);
        }
    }
    fn set_org(&mut self, handle: u32, m: Option<crate::chr::elements::Mat>) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.org = m;
        }
    }
    fn chr_org(&self, handle: u32) -> Option<crate::chr::elements::Mat> {
        handle_slot(handle).and_then(|s| self.b.bodies.get(s)).and_then(|b| b.org)
    }
    fn set_chr_clip(&mut self, handle: u32, on: bool) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            let f = body.chr.u32(crate::chr::FLAGS);
            body.chr.set_u32(crate::chr::FLAGS, f & !0x800 | u32::from(on) << 11);
        }
    }
    fn chr_scale(&self, handle: u32, slot: u8, in_battle: bool) -> [f32; 3] {
        if in_battle && slot < 0x20 {
            // 795720: the record's scale for a record slot (MsBtlChrNumCheck: ≤ 0x1e); else the values stay as they
            // were (0 here).
            let s = usize::from(slot);
            if s <= 0x1e {
                let rec = self.b.records.get(s);
                return [rec.f32_at(0x3a0), rec.f32_at(0x3a4), rec.f32_at(0x3a8)];
            }
            return [0.0; 3];
        }
        handle_slot(handle)
            .and_then(|s| self.b.bodies.get(s))
            .map_or([0.0; 3], |b| [b.chr.f32(0x5c), b.chr.f32(0x60), b.chr.f32(0x64)])
    }
    fn set_chr_rgba(&mut self, handle: u32, rgba: [f32; 4]) {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return };
        let c = &mut body.chr;
        let [mut r, mut g, mut b, a] = rgba;
        // 82b5d0: the largest of the three (later ones on ties and NaN) at most 1.3.
        let m1 = if g >= r || g.is_nan() || r.is_nan() { g } else { r };
        let big = if b < m1 { m1 } else { b };
        if big > 1.3 {
            let k = (1.2999999523162842f64 / f64::from(big)) as f32;
            r = (f64::from(r) * f64::from(k)) as f32;
            g = (f64::from(g) * f64::from(k)) as f32;
            b = (f64::from(b) * f64::from(k)) as f32;
        }
        for (at, v) in [(0x330, r), (0x33c, g), (0x348, b), (0x354, a)] {
            c.set_f32(at, v);
            c.set_f32(at + 4, v);
            c.set_u32(at + 8, 0);
        }
    }
    fn set_part_hidden(&mut self, handle: u32, part: i32, hidden: i32) {
        if let Some(s) = handle_slot(handle) {
            crate::battle::script_calls::model_set_hide(self.b, s, part, hidden);
        }
    }
    fn set_part_alpha(&mut self, handle: u32, part: i32, alpha: f32) -> bool {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) else { return false };
        let Ok(p) = usize::try_from(part) else { return false };
        if p >= body.data.parts {
            return false;
        }
        if body.part_alpha.len() < body.data.parts {
            body.part_alpha.resize(body.data.parts, None);
        }
        body.part_alpha[p] = Some(alpha);
        // (Its drawing is switched with it: off at 0, on above.)
        if alpha >= 0.0 {
            if body.part_hidden.len() < body.data.parts {
                body.part_hidden.resize(body.data.parts, false);
            }
            body.part_hidden[p] = alpha == 0.0;
        }
        true
    }
    fn element_raw(&self, handle: u32, element: u32) -> Option<crate::chr::elements::Mat> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        body.frame.as_ref()?.elems.get(element as usize).copied()
    }
    fn calc_shade(&self, handle: u32) -> [f32; 3] {
        self.drawn_shade_rgb(handle).unwrap_or([0.0; 3])
    }
    fn light_dir(&self, i: i32) -> [f32; 4] {
        // (The character engine's one light set, the field's and the battle's: only lights 0–2 have a direction.)
        match i {
            0..=2 => self.st.lights.0[i as usize].dir,
            _ => [0.0; 4],
        }
    }
    fn set_light_dir(&mut self, i: i32, v: [f32; 4]) {
        if (0..=2).contains(&i) {
            self.st.lights.0[i as usize].dir = v;
        }
    }
    fn set_light_colour3(&mut self, i: i32, c: [f32; 4]) {
        if let Some(i) = usize::try_from(i).ok().filter(|&i| i < 4) {
            let l = &mut self.st.lights.0[i];
            l.color = [c[0], c[1], c[2]];
            l.color_w = c[3];
            self.st.light_colour_set(i);
        }
    }
    fn light_colour(&self, i: i32) -> [f32; 4] {
        match i {
            0..=3 => {
                let l = &self.st.lights.0[i as usize];
                [l.color[0], l.color[1], l.color[2], l.color_w]
            }
            _ => [0.0; 4],
        }
    }
    fn drawn_shade(&self, handle: u32) -> Option<([f32; 3], f32)> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        let rgb = self.drawn_shade_rgb(handle)?;
        let d = |at: u32| f64::from(body.chr.f32(at));
        let part = body.part_alpha.first().copied().flatten()?;
        Some((rgb, (f64::from(part) * d(0x354)) as f32))
    }
    fn chr_model(&self, handle: u32) -> u32 {
        handle_slot(handle).and_then(|s| self.b.bodies.get(s)).map_or(0, |b| u32::from(b.model))
    }
    fn element_count(&self, handle: u32) -> u32 {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get(s)) else { return 0 };
        self.st.model_rigs.get(&body.model).cloned().flatten().map_or(0, |r| r.bones.len() as u32)
    }
    fn element_parent(&self, handle: u32, element: u32) -> Option<i16> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        let rig = self.st.model_rigs.get(&body.model).cloned().flatten()?;
        rig.bones.get(element as usize).map(|b| b.parent.map_or(-1, |p| p as i16))
    }
    fn radius_base(&self, handle: u32) -> f32 {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get(s)) else { return 0.0 };
        match self.st.model_radii.get(&body.model).copied().flatten() {
            Some(r) => r,
            None => {
                gap_once("a body's radius base (82ad70: the model block's +0x1c) without character data");
                0.0
            }
        }
    }
    fn data_scale(&self, handle: u32) -> f32 {
        let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get(s)) else { return 1.0 };
        self.st.model_optpos.get(&body.model).cloned().flatten().map_or(1.0, |o| o.size)
    }
    fn option_element(&self, handle: u32, point: u32) -> Option<(i32, [f32; 4])> {
        let body = handle_slot(handle).and_then(|s| self.b.bodies.get(s))?;
        let o = self.st.model_optpos.get(&body.model).cloned().flatten()?;
        o.element(point).map(|(e, off, _)| (e, off))
    }
    fn step_out(&mut self, slot: u8) {
        // 7b7e20: once, the party stepped away (DAT ca10), the record's kind + 3 (+0x4fd, kept in +0x50a), not
        // falling (+0x436), its motion script 0x12 with a wait.
        let s = usize::from(slot);
        if s >= r::FULL_SLOTS || self.b.records.get(s).u8_at(0xdff) != 0 {
            return;
        }
        self.b.globals.party_away = true;
        let rec = self.b.records.get_mut(s);
        let kind = rec.u8_at(r::KIND).wrapping_add(3);
        rec.set_u8(r::KIND, kind);
        rec.set_u8(0xdff, 1);
        rec.set_u8(0x50a, kind);
        rec.set_u8(0x436, 0);
        self.with_scripts(|scripts, b, globals| {
            crate::battle::bodies::request_motion(scripts, b, globals, slot, 0x12, true, 0, 1)
        });
    }
    fn step_in(&mut self, slot: u8) {
        // MsEffectChrMotionIn: once stepped out, the kind back (+0x4fd − 3, kept in +0x50a), +0x3f0 0xff, +0x41c
        // 1, the move flag off, the body reset at its escaping place (MsGetChrEscapePos: the place table's
        // point of the record's set, kind + 3 and index), its motion script 0x32 with a wait.
        let s = usize::from(slot);
        if s >= r::FULL_SLOTS || self.b.records.get(s).u8_at(0xdff) == 0 {
            return;
        }
        let rec = self.b.records.get_mut(s);
        let kind = rec.u8_at(r::KIND).wrapping_sub(3);
        rec.set_u8(r::KIND, kind);
        rec.set_u8(0xdff, 0);
        rec.set_u8(0x50a, kind);
        rec.set_u8(0x3f0, 0xff);
        rec.set_u8(0x41c, 1);
        rec.set_u8(0x412, 0);
        let p = crate::battle::places::escape_place(self.b, s);
        crate::battle::places::reset_body_place(self.b, s, p);
        log::trace!("battle: the display updates (79eff0, 79ed40) are not run");
        self.with_scripts(|scripts, b, globals| {
            crate::battle::bodies::request_motion(scripts, b, globals, slot, 0x32, true, 0, 1)
        });
    }
    fn set_gravity(&mut self, slot: u8, mode: i32) -> i32 {
        let s = usize::from(slot);
        if s >= r::FULL_SLOTS {
            return 1;
        }
        let old = self.b.records.get(s).u8_at(r::GRAVITY_MODE) as i8;
        self.b.records.get_mut(s).set_u8(r::GRAVITY_MODE, mode as u8);
        if let Some(body) = self.b.bodies.get_mut(s) {
            body.chr.set_u8(crate::chr::HEIGHT_MODE, mode as u8);
        }
        i32::from(old)
    }
    fn set_weight(&mut self, slot: u8, mode: i32) {
        let s = usize::from(slot);
        if s >= r::FULL_SLOTS {
            return;
        }
        let w = match mode {
            m if m >= 1 => self.b.records.get(s).f32_at(r::WEIGHT),
            0 => 0.0,
            _ => -1.0,
        };
        if let Some(body) = self.b.bodies.get_mut(s) {
            body.chr.set_f32(crate::chr::PUSH_WEIGHT, w);
        }
    }
    fn body_hit_all(&mut self, on: i32) {
        for s in 0..r::FULL_SLOTS {
            crate::battle::bodies::set_body_hit(self.b, s, 2, on);
        }
    }
    fn move_flags(&mut self, flag: u8) {
        for s in 0..r::FULL_SLOTS {
            let rec = self.b.records.get_mut(s);
            rec.set_u8(0x412, flag);
            rec.set_u8(0x404, 0);
            if flag != 0 {
                crate::battle::bodies::set_body_hit(self.b, s, 2, 0);
            }
        }
        // MsSetChrSpecular(s, 0, 30) (796360 -> Ch_SetSpecularAlpha 82b860) only interpolates chr +0x378, whose
        // one reader is the PS2 packet builder Ch_CreateVu1Packet 82e610: no call or pointer to it in the
        // remaster, so nothing it sets is drawn (the remaster's specular reads +0x354; re/spec/battle-bodies.md).
    }
    fn set_move_flag(&mut self, slot: u8, flag: u8) {
        let s = usize::from(slot);
        if s < r::FULL_SLOTS {
            self.b.records.get_mut(s).set_u8(0x412, flag);
        }
    }
    fn battle_centre(&self) -> [f32; 4] {
        self.b.globals.map_centre.map_or_else(|| self.st.ps_fog.map_centre(), |c| c.map(f32::from_bits))
    }
    fn set_camera_float(&mut self, i: u32, v: f32) {
        if let Some(w) = self.b.globals.camera_floats.get_mut(i as usize) {
            *w = v;
        }
    }
    fn screen_filter(&mut self, rgb: [u8; 3], value: i16) {
        self.st.globals.screen.filter(rgb, value, 7);
    }
    fn stand_free(&mut self, handle: u32) {
        if let Some(body) = handle_slot(handle).and_then(|s| self.b.bodies.get_mut(s)) {
            body.chr.set_u8(crate::chr::MOVE_MODE, 1);
            body.chr.set_u8(crate::chr::MODE, 1);
            body.chr.set_u8(crate::chr::HEIGHT_MODE, 0);
        }
    }
    fn set_camera_buf(&mut self, i: u32, v: i32) {
        if let Some(w) = self.b.globals.camera_buf.get_mut(i as usize) {
            *w = v;
        }
    }
    fn turn(&mut self, slot: u8, mode: u8, delay: u8, other: u8, frames: i32, slow: i32) {
        crate::battle::moves::turn(self.b, usize::from(slot), mode, delay, other, frames, slow);
    }
    fn damage_motion(&mut self, slot: u8, motion: i32, flag: i32) {
        crate::battle::moves::queue_damage_motion(self.b, usize::from(slot), motion, flag as u8);
    }
    fn motion_running(&self, slot: u8) -> bool {
        let s = usize::from(slot);
        s < r::FULL_SLOTS && self.b.records.get(s).u8_at(r::MOTION_RUNNING) != 0
    }
}

/// The effect file `magic`'s program, when its driver is ported.
pub fn load(st: &FieldState, magic: u32) -> Option<Box<Effect>> {
    crate::ppp::driver::driver(magic)?;
    let file = st.vfs.as_ref()?.read(&format!("FFX/magic_{magic:04}.dll")).ok()?;
    let dll = aerugo_formats::magic::DllData::read(&file)?;
    Effect::load(magic, &dll).map(Box::new)
}

/// When a program call runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Run,
    Draw,
}

/// Run `f` on a program with the engine around it.
fn with_engine(e: &mut BattleEngine, program: &mut Effect, f: impl FnOnce(&mut Effect, &mut Host)) {
    let mut paused = e.st.particle_pause != 0;
    let mut vu = e.st.effects.vu;
    let mut crt = e.st.crt_rand;
    let view = e.st.cam_view.unwrap_or(crate::chr::elements::IDENTITY);
    let screen = e.st.cam_screen.unwrap_or(crate::chr::elements::IDENTITY);
    let event = u32::from(e.st.scene.unwrap_or(0));
    let map_id = e.st.map_id;
    let mut et = crate::et::lend(&mut e.st.et);
    {
        let mut h = Host {
            ticking: true,
            busy: false,
            event_bits: 0,
            view,
            screen,
            paused: &mut paused,
            vu: &mut vu,
            crt: &mut crt,
            event,
            map_id,
            bodies: &NoBodies,
            api: Some(e),
            et: Some(&mut et),
            streams: None,
        };
        f(program, &mut h);
    }
    crate::et::give_back(&mut e.st.et, et, "battle program host");
    e.st.crt_rand = crt;
    if paused {
        e.st.particle_pause = 1;
    }
    e.st.effects.vu = vu;
}

/// The ET calls the battle made (its bodies' status entries, the body table, the bind effects), in order.
fn et_calls(e: &mut BattleEngine) {
    use crate::et::status::{EtCall, EtFile};
    for call in std::mem::take(&mut e.b.et_calls) {
        if e.st.et.trace {
            eprintln!("ETCALL {:.160}", format!("{call:?}"));
        }
        let handle = |e: &BattleEngine, slot: u8| e.chr_handle(slot);
        match call {
            EtCall::MonsterInit { slot, model, effect } => {
                let h = handle(e, slot);
                let file = effect.map_or(0, |d| e.st.et.chr_file(model, &d));
                if e.st.et.monster_init(h, u32::from(model), file) {
                    e.set_chr_effect_level(h, 1);
                }
            }
            EtCall::Dispose(slot) => {
                if let Some(mask) = e.st.et.body_dispose(u32::from(slot) + 1) {
                    crate::battle::sounds::effect_banks_free(e.b, mask);
                }
            }
            EtCall::WeaponInit { slot, data } => e.st.et.weapon_init(slot, &data),
            EtCall::WeaponFree(slot) => e.st.et.weapon_free(slot),
            EtCall::BattleBodies => {
                let handles: [u32; 0x20] = std::array::from_fn(|s| e.chr_handle(s as u8));
                e.st.et.battle_bodies(&handles);
            }
            EtCall::BindEffectsOn(slot) => {
                let h = handle(e, slot);
                e.st.et.bind_effects_on(h);
            }
            EtCall::FfxBindEffect(slot) => {
                let h = handle(e, slot);
                let model = e.b.bodies.get(usize::from(slot)).map_or(0, |b| b.model);
                e.st.et.ffx_bind_effect(h, model);
            }
            EtCall::ResetBindEffect(slot) => {
                let h = handle(e, slot);
                if h != 0 {
                    e.b.records.get_mut(usize::from(slot)).set_u8(0x1f, 0);
                    e.set_chr_effect_level(h, 0);
                    e.st.et.status_bind_flags(h, 0x4000, true);
                }
            }
            EtCall::Signal(slot, bits) => {
                let h = handle(e, slot);
                if h != 0 {
                    e.st.et.status_signal(h, bits);
                }
            }
            EtCall::BindEffect { file, n, thread, id } => {
                let f = match file {
                    EtFile::Battle => e.st.et.battle_file,
                    EtFile::Body(slot) => {
                        let h = handle(e, slot);
                        e.st.et.record_file(slot, h)
                    }
                };
                let mut et = crate::et::lend(&mut e.st.et);
                et.bind_effect(f, n, thread, id, Some(e));
                crate::et::give_back(&mut e.st.et, et, "battle bind effect");
            }
            EtCall::BindFlags(id, flags) => e.st.et.bind_owner_flags(id, flags),
            EtCall::StatusLook { slot, look } => {
                let h = handle(e, slot);
                e.st.et.status_look(h, look);
            }
            EtCall::StatusLookOff(slot) => {
                let h = handle(e, slot);
                let Ok(i) = usize::try_from(e.st.et.status.find(h)) else { continue };
                if h == 0 {
                    continue;
                }
                e.st.et.astatus_off(crate::et::status::STATUS_LOOK + i as u32);
                e.st.et.status.set_u32(i, 0x10, 0x8080_8080);
                e.st.et.status.set_u32(i, 0x18, 0x8080_8080);
                // 0x80 / 128 each; the status shade 0x80 · 0x80 / 16384 (the weapons' are the weapon models').
                e.set_chr_rgba(h, [1.0; 4]);
                e.set_shade_effect(h, [1.0; 3]);
                // +0x17 bit 0: the body's own palette (Ch_ClutDispose, the renderer's) let go.
                e.st.et.status.set_u8(i, 0x17, 0);
            }
            EtCall::WeaponAfterImage(slot) => {
                let h = handle(e, slot);
                let id = e.st.et.weapon_afterimage(h);
                if id != 0 {
                    e.b.records.get_mut(usize::from(slot)).set_u32(0xea8, id);
                }
            }
            EtCall::Pause(slot, on) => {
                let h = handle(e, slot);
                if h != 0 && e.b.records.get(usize::from(slot)).u32_at(0x4c) != 0 {
                    e.st.et.status_mask(h, 4, 1, !on);
                }
            }
        }
    }
}

/// The magic file whose effects run: the field's event effect, or the battle's event effect or first running
/// record's (the engine keeps one number, the last file it handed control to).
pub fn running_magic(g: &FieldState) -> Option<u32> {
    if let Some(e) = &g.effects.effect {
        return Some(e.magic);
    }
    let b = g.battle_state.as_ref()?;
    let event = b.event_program.as_ref().filter(|_| matches!(b.globals.event_effect_state, 4 | 5));
    let record = || {
        (0..r::FULL_SLOTS)
            .filter(|&slot| matches!(b.records.get(slot).u8_at(r::EFFECT_STATE), 4 | 5))
            .find_map(|slot| b.programs[slot].as_ref())
    };
    event.or_else(record).map(|p| p.magic)
}

/// The geometry of what the battle's effect programs drew this frame: the event effect's, then each record's
/// (those op_effect_run_after ran).
pub fn frame_draw(g: &mut FieldState) {
    if g.battle_state.is_some() {
        super::effects::et_draw(g);
    }
    let Some(mut battle) = g.battle_state.take() else { return };
    let event = matches!(battle.globals.event_effect_state, 4 | 5);
    let world = battle.world_texture.map(|w| w.page);
    let program = |g: &mut FieldState, p: &mut Effect| {
        let scene = super::effects::vfx_scene(g, p.magic, None);
        let mut textures = super::effects::texture_lookup(g, Some(p.magic), true);
        textures.world = world;
        let mut alpha_scale = g.vfx_alpha_scale;
        let vfx = std::sync::Arc::make_mut(&mut g.vfx);
        let first = vfx.len();
        let (entry, finals) =
            p.render.split_at(p.finals_from().unwrap_or(p.render.len()).min(p.render.len()));
        p.shape_entries.draws(vfx, &p.space, entry, &scene, &textures, &mut alpha_scale);
        if !finals.is_empty() {
            let first = vfx.len();
            p.shape_entries.draws(vfx, &p.space, finals, &scene, &textures, &mut alpha_scale);
            vfx[first..].iter_mut().for_each(|m| m.finals = true);
        }
        if p.draws_in_finals() {
            vfx[first..].iter_mut().for_each(|m| m.finals = true);
        }
        g.vfx_alpha_scale = alpha_scale;
        super::effects::ask_point_lights(&mut g.point_lights, &p.render);
    };
    if event && let Some(p) = &mut battle.event_program {
        program(g, p);
    }
    for slot in 0..r::FULL_SLOTS {
        if matches!(battle.records.get(slot).u8_at(r::EFFECT_STATE), 4 | 5)
            && let Some(p) = &mut battle.programs[slot]
        {
            program(g, p);
        }
    }
    g.battle_state = Some(battle);
}

/// The program calls the battle made (the starts and stops), then op_effect_run_after(`phase`): every record's
/// program at state 4 or 5 runs (or draws).
pub fn programs(e: &mut BattleEngine, phase: Phase) {
    if matches!(phase, Phase::Draw) {
        for body in e.b.bodies.slots.iter_mut().flatten() {
            body.by_effects = false;
            body.placed_parts.clear();
        }
    }
    // The ET base table's run / draw (800610 / 800670): instance 0 first, after the ET calls the battle made.
    crate::field::effects::et_boot(e.st);
    et_calls(e);
    {
        let view = e.st.cam_view.unwrap_or(crate::chr::elements::IDENTITY);
        let screen = e.st.cam_screen.unwrap_or(crate::chr::elements::IDENTITY);
        let mut et = crate::et::lend(&mut e.st.et);
        // (The battle's files are in before its first frame.)
        et.battle_ready = true;
        let mut paused = e.st.particle_pause != 0;
        let mut vu = e.st.effects.vu;
        let mut crt = e.st.crt_rand;
        let (map_id, event) = (e.st.map_id, u32::from(e.st.scene.unwrap_or(0)));
        {
            let mut host = crate::et::eternal::EternalHost {
                paused: &mut paused,
                vu: &mut vu,
                crt: &mut crt,
                view,
                screen,
                map_id,
                event,
            };
            et.eternal_frame(matches!(phase, Phase::Draw), &mut host, Some(e));
        }
        e.st.effects.vu = vu;
        e.st.crt_rand = crt;
        if paused {
            e.st.particle_pause = 1;
        }
        crate::et::give_back(&mut e.st.et, et, "battle ET frame");
    }
    for call in std::mem::take(&mut e.b.program_calls) {
        match call {
            crate::battle::effects::ProgramCall::Start(slot, id) => {
                let Some(mut p) = e.b.programs[usize::from(slot)].take() else { continue };
                e.b.program_out = Some(usize::from(slot));
                with_engine(e, &mut p, |p, h| p.start(h, id));
                e.b.program_out = None;
                e.b.programs[usize::from(slot)] = Some(p);
                log::trace!(
                    "battle: slot {slot:#x}'s effect program {} starts ({id:#x})",
                    e.b.commands.effect_id
                );
            }
            crate::battle::effects::ProgramCall::Stop(mut p) => {
                with_engine(e, &mut p, |p, h| p.stop(h));
                // (The magic file's stop gives the map its colours back.)
                e.st.map_colour = None;
            }
            crate::battle::effects::ProgramCall::OwnEnd => {
                if let Some(p) = e.b.event_program.as_mut() {
                    p.ask_own_end();
                }
            }
            crate::battle::effects::ProgramCall::EndLists => {
                if let Some(mut p) = e.b.event_program.take_if(|p| p.et_running()) {
                    with_engine(e, &mut p, |p, h| p.et_end_lists(h));
                    e.b.event_program = Some(p);
                } else if let Some(slot) =
                    e.b.programs.iter().position(|p| p.as_ref().is_some_and(|p| p.et_running()))
                    && let Some(mut p) = e.b.programs[slot].take()
                {
                    e.b.program_out = Some(slot);
                    with_engine(e, &mut p, |p, h| p.et_end_lists(h));
                    e.b.program_out = None;
                    e.b.programs[slot] = Some(p);
                }
            }
            crate::battle::effects::ProgramCall::StartEvent(id) => {
                let Some(mut p) = e.b.event_program.take() else { continue };
                with_engine(e, &mut p, |p, h| p.start(h, id));
                e.b.event_program = Some(p);
            }
        }
    }
    // The event effect's program at state 4 or 5 runs (or draws) first.
    if matches!(e.b.globals.event_effect_state, 4 | 5)
        && let Some(mut p) = e.b.event_program.take()
    {
        with_engine(e, &mut p, |p, h| {
            match phase {
                Phase::Run => p.run(h),
                Phase::Draw => p.draw(h),
            };
        });
        e.b.event_program = Some(p);
    }
    for slot in 0..r::FULL_SLOTS {
        let st = e.b.records.get(slot).u8_at(r::EFFECT_STATE);
        if st != 4 && st != 5 {
            continue;
        }
        log::trace!(
            "battle: slot {slot:#x}'s effect program {phase:?} at state {st} level {}",
            e.b.records.get(slot).u8_at(0xe0d)
        );
        let Some(mut p) = e.b.programs[slot].take() else { continue };
        e.b.program_out = Some(slot);
        with_engine(e, &mut p, |p, h| {
            match phase {
                Phase::Run => p.run(h),
                Phase::Draw => p.draw(h),
            };
        });
        e.b.program_out = None;
        e.b.programs[slot] = Some(p);
    }
    if matches!(phase, Phase::Draw) {
        // 7ec470 after op_effect_run_after(1): the ET's frame finals.
        for call in e.st.et.take_finals() {
            if let crate::et::Final::BrokenScreen { work, pc, face } = call {
                e.st.et.eternal_broken_screen(work, pc, face);
                continue;
            }
            if let crate::et::Final::Wave { work } = call {
                e.st.et.eternal_wave(work);
                continue;
            }
            if let crate::et::Final::Flash { eternal, obj, pc } = call {
                if eternal {
                    e.st.et.eternal_flash(obj, pc);
                } else if let Some(p) = e.b.programs.iter().flatten().find(|p| p.et_running()) {
                    let flash = crate::et::ops::final_flash(&p.space, obj, pc, Some(p.magic));
                    e.st.et.flashes.push((flash, true));
                }
                continue;
            }
            if call == crate::et::Final::Instance(0) {
                let view = e.st.cam_view.unwrap_or(crate::chr::elements::IDENTITY);
                let screen = e.st.cam_screen.unwrap_or(crate::chr::elements::IDENTITY);
                let mut et = crate::et::lend(&mut e.st.et);
                let mut paused = e.st.particle_pause != 0;
                let mut vu = e.st.effects.vu;
                let mut crt = e.st.crt_rand;
                let (map_id, event) = (e.st.map_id, u32::from(e.st.scene.unwrap_or(0)));
                {
                    let mut host = crate::et::eternal::EternalHost {
                        paused: &mut paused,
                        vu: &mut vu,
                        crt: &mut crt,
                        view,
                        screen,
                        map_id,
                        event,
                    };
                    et.eternal_final(&mut host, Some(e));
                }
                e.st.effects.vu = vu;
                e.st.crt_rand = crt;
                crate::et::give_back(&mut e.st.et, et, "battle ET final");
                continue;
            }
            for slot in 0..r::FULL_SLOTS {
                let Some(mut p) = e.b.programs[slot].take() else { continue };
                if p.et_running() {
                    e.b.program_out = Some(slot);
                    with_engine(e, &mut p, |p, h| p.et_final(h));
                    e.b.program_out = None;
                }
                e.b.programs[slot] = Some(p);
            }
        }
    }
}
