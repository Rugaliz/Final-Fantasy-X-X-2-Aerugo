//! The engine calls an event effect's toolkit driver makes in the field (the effect toolkit's and the Ego
//! library's files used as event effects: their ids are the event kind 0x80, MsSetWeaponEffectAttribute(count,
//! 0x80, worker)). The calls a field event has no answer for keep the trait's loud default.
//!
//! Body handles here are the worker's index + 1 (0: none): 0x674 (86ae90) gives the actor's worker's body when
//! it is bound (+0xaa 1, +0x9c set).

use super::FieldState;
use crate::ppp::sdk::{EffectApi, EffectSound};

/// The field's side of the effect calls.
#[derive(Debug)]
pub struct FieldEngine<'a> {
    pub st: &'a mut FieldState,
    /// The rcef framework's main block (a battle's; none in the field).
    pub rcef: Vec<u8>,
}

fn is_event(id: u32) -> bool {
    id >> 8 & 0xff == 0x80
}

impl FieldEngine<'_> {
    fn body(&self, handle: u32) -> Option<&crate::chr::Chr> {
        let w = (handle as usize).checked_sub(1)?;
        self.st.chrs.get(w)?.as_ref()
    }

    /// A body with a model that no batch has posed yet (one hidden since it was made): the matrices of its elements and its
    /// own are as they were allocated, unit ones (828b60).
    fn never_posed(&self, handle: u32) -> bool {
        let w = handle.wrapping_sub(1) as usize;
        self.body(handle).is_some()
            && self.st.actors.get(w).is_some_and(|a| a.model.is_some())
            && self.st.chr_frames.get(w).is_none_or(Option::is_none)
    }

    fn body_mut(&mut self, handle: u32) -> Option<&mut crate::chr::Chr> {
        let w = (handle as usize).checked_sub(1)?;
        self.st.chrs.get_mut(w)?.as_mut()
    }
}

impl FieldEngine<'_> {
    /// op_oef2_se_3d_on (7ffe10): a sequence starts; a stream stops the one playing and starts when it is one of
    /// the two cued.
    fn effect_sound(&mut self, sound: EffectSound, pan: i32, volume: i32) {
        let s = &mut self.st.sound;
        match sound.kind {
            1 if sound.sequence >= 0 => s.play_simple(sound.sequence, pan, volume),
            2 => {
                s.cmd(0x0a, [0, 0, 0, 0]);
                let e = &self.st.effect_sounds;
                if e.streams.contains(&sound.record) && e.stream_sequence != -1 {
                    let sequence = e.stream_sequence;
                    self.st.sound.cmd(0x40, [sequence, volume, pan, 0]);
                }
            }
            _ => {}
        }
    }
}

/// What a scene setting asks of the background colour (opus_background_rgba_set): this one, the one before kept once;
/// none: the kept one back. Gives what is kept then.
pub(super) fn background(
    engine: &mut impl EffectApi,
    kept: Option<[i32; 4]>,
    colour: Option<[f32; 4]>,
) -> Option<[i32; 4]> {
    if let Some(c) = colour {
        let before = kept.unwrap_or_else(|| engine.back_colour());
        engine.set_back_colour(c.map(|v| v as i32));
        return Some(before);
    }
    if let Some(c) = kept {
        engine.set_back_colour(c);
    }
    None
}

/// The scene's render settings the ET sets, in a battle or not; what is left to do is [`background`]'s.
pub(super) fn scene_render(
    st: &mut FieldState,
    op: crate::ppp::sdk::SceneRender,
) -> Option<Option<[f32; 4]>> {
    let mut colour = None;
    use crate::ppp::sdk::SceneRender as S;
    match op {
        S::ColourScale(c) => {
            st.map_display |= 4;
            st.globals.colour_mul = c;
        }
        S::MapColourFree => {
            st.map_display &= !4;
            st.globals.colour_mul = [1.0; 4];
            colour = Some(None);
        }
        S::Bright => {
            st.map_display = st.map_display & !4 | 1;
            st.globals.colour_mul = [1.0; 4];
            colour = Some(None);
            st.map_colour = Some([1.0; 3]);
        }
        S::Dark => {
            st.map_display = st.map_display & !1 | 4;
            st.globals.colour_mul = [0.0; 4];
            colour = Some(Some([0.0; 4]));
            st.map_colour = Some([0.0; 3]);
        }
        S::Scissor => st.map_display |= 0x100,
        S::Sky => st.map_display &= !0x100,
        S::Background(c) => colour = Some(Some(c)),
        S::DrawMask(on) => {
            if on {
                st.hidden_map_groups &= !4;
            } else {
                st.hidden_map_groups |= 4;
            }
        }
        S::Clut(scale, shift) => {
            st.map_yiq.on = true;
            st.map_yiq.effect = (scale, shift);
        }
        S::ClutOff => st.map_yiq.on = false,
        S::ClutKeep(scale, shift) => st.map_yiq.own = (scale, shift),
    }
    colour
}

impl EffectApi for FieldEngine<'_> {
    fn scene_render(&mut self, op: crate::ppp::sdk::SceneRender) {
        if let Some(colour) = scene_render(self.st, op) {
            let kept = self.st.kept_background.take();
            self.st.kept_background = background(self, kept, colour);
        }
    }
    fn in_battle(&self) -> bool {
        false
    }
    fn busy(&self) -> bool {
        // 7fce10: the ET machine's latch (DAT 11a0061, opcode c0) is set.
        self.st.et.latch != 0
    }
    fn effect_ready(&mut self, id: u32, _n: i32) {
        // MsEffectReady (788200): an event effect's loader state 4 → 5.
        if is_event(id) && self.st.effects.state == 4 {
            self.st.effects.state = 5;
        }
    }
    fn motion_level(&self, id: u32) -> i32 {
        // MsEffectMotionLevel (787ca0): 1 for an event effect.
        i32::from(is_event(id))
    }
    fn effect_done(&mut self, id: u32) {
        // btl_on_event_done (788920): an event effect's loader state 6.
        if is_event(id) {
            self.st.effects.state = 6;
        }
    }
    fn magic_id(&self) -> i32 {
        // MagicFile_GetMagicId (DAT c64ca0): the file loaded; 9da7a0 takes 0x2c7 as 0x296.
        match (self.st.effects.state, self.st.effects.id) {
            (0, _) => -1,
            (_, 0x2c7) => 0x296,
            (_, id) => id,
        }
    }
    fn map_package_number(&self) -> u32 {
        self.st.globals.map_package_number
    }
    fn battle_label(&self) -> u32 {
        // 782970: 0 with no battle.
        0
    }
    fn effect_camera_open(&mut self) -> u32 {
        // (MsBattleSpecialCameraPause(1) is the battle's camera's.) 7877d0(4, 0, 7), both sides' moves stopped.
        let st = &mut *self.st;
        if st.effects.camera == 0 {
            st.effects.camera = st.cam.camera_get(4, 0, 7);
        }
        let h = st.effects.camera;
        st.cam.move_stop(h, 0);
        st.cam.move_stop(h, 1);
        h
    }
    fn effect_camera_close(&mut self, handle: u32) {
        // With no battle (MsBattleGetStatus 0) the effect cameras are freed (MsEffectCameraEnd(0)).
        if handle != 0 {
            super::effects::camera_end(self.st);
        }
    }
    fn camera_get(&mut self, owner: u32, n: u32, kind: u32) -> u32 {
        if n >= 8 {
            return 0;
        }
        if self.st.effects.camera == 0 {
            self.st.effects.camera = self.st.cam.camera_get(owner, n, kind);
        }
        self.st.effects.camera
    }
    fn place_chr(&mut self, handle: u32, mut p: [f32; 3]) {
        let Some(c) = self.body_mut(handle) else { return };
        if c.u8(crate::chr::HEIGHT_MODE) != 0 {
            p[1] = c.pos()[1];
        }
        c.set_pos(p);
        if let Some(a) = self.st.actors.get_mut(handle as usize - 1) {
            a.pos = p;
        }
    }
    fn camera_move_stop(&mut self, handle: u32, side: u32) {
        self.st.cam.move_stop(handle, side);
    }
    fn special_camera_pause(&mut self, v: u8) {
        if let Some(b) = self.st.battle_state.as_mut() {
            crate::battle::camera::special_camera_pause(b, v);
        }
    }
    fn cloth_reset(&mut self, handle: u32) {
        if let Some(reset) = (handle as usize).checked_sub(1).and_then(|w| self.st.cloth_reset.get_mut(w)) {
            *reset = true;
        }
    }
    fn chr_scale(&self, handle: u32, _slot: u8, _in_battle: bool) -> [f32; 3] {
        self.body_scale(handle)
    }
    fn chr_root(&self, handle: u32) -> Option<crate::chr::elements::Mat> {
        if self.never_posed(handle) {
            return Some(crate::chr::elements::IDENTITY);
        }
        let w = (handle as usize).checked_sub(1)?;
        crate::ppp::driver::Bodies::body_root_matrix(&*self.st, w)
    }
    fn element_base(&self, handle: u32, element: u32) -> Option<crate::chr::elements::Mat> {
        // Ch_ElemGetBaseMatrix (833b80): a listed element's translation × 1000.
        if self.never_posed(handle) {
            return Some(crate::chr::elements::IDENTITY);
        }
        let w = (handle as usize).checked_sub(1)?;
        let frame = self.st.chr_frames.get(w)?.as_ref()?;
        let mut m = *frame.elems.get(element as usize)?;
        if self.st.element_listed(w, element as i32) {
            for t in &mut m[12..15] {
                *t = (f64::from(*t) * 1000.0) as f32;
            }
        }
        Some(m)
    }
    fn option_element(&self, handle: u32, point: u32) -> Option<(i32, [f32; 4])> {
        let w = (handle as usize).checked_sub(1)?;
        let model = self.st.actors.get(w)?.model?;
        let points = self.st.model_optpos.get(&model).cloned().flatten()?;
        points.element(point).map(|(e, offset, _)| (e, offset))
    }
    fn set_event_bit(&mut self, bit: u8) {
        // [1326b70], as native 017a sets it.
        self.st.engine.event_bits |= 1 << (bit & 31);
    }
    fn event_bit(&self, bit: u8) -> bool {
        self.st.engine.event_bits & 1 << (bit & 31) != 0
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
        // 90a040: the bytes, and the remaster's background (r, g, b / 255) unless magic 0x2c2 is loaded (the
        // magic file the event effect loaded).
        self.st.ps_fog.back = c.map(|v| v as u8);
        if self.st.effects.id != 0x2c2 {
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
    fn sounds_loading(&self) -> bool {
        // TkSndReportStatus: with no bank loading, none is busy.
        false
    }
    fn sounds_cue(&mut self, sounds: &[EffectSound], mask: u32) {
        // 7ffeb0: each sequence's project loaded, the sequence kept under the mask (0x20 at most).
        for project in sounds.iter().flat_map(|s| s.projects).flatten() {
            self.st.sound.load_projects(&[i32::from(project)]);
        }
        let list = &mut self.st.effect_sounds.banks;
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
        // op_oef2_se_3d_move (7ffc60): a sequence still playing follows its place; a stream always.
        let view = self.st.cam_view.unwrap_or(crate::chr::elements::IDENTITY);
        let (volume, pan) = crate::battle::sounds::volume_pan(&view, place, volume);
        let s = &mut self.st.sound;
        match sound.kind {
            1 if sound.sequence >= 0 => {
                if !s.is_playing(sound.sequence) {
                    return false;
                }
                s.cmd(0x3d, [sound.sequence & 0x7FFF_FFFF, pan & 0x7f, 0, 0]);
                s.cmd(0x3b, [sound.sequence & 0x7FFF_FFFF, volume & 0x7f, 0, 0]);
                true
            }
            2 => {
                s.cmd(0x0e, [volume, 0, 0, 0]);
                s.cmd(0x0c, [pan, 0, 0, 0]);
                true
            }
            _ => false,
        }
    }
    fn vibration(&mut self, channel: i32, n: u32, table: std::sync::Arc<[u8]>) {
        self.st.vibration.play_from(channel, n, table);
    }
    fn vibration_stop(&mut self, channel: i32) {
        self.st.vibration.stop(channel);
    }
    fn sounds_free(&mut self, mask: u32) {
        super::sound::effect_banks_free(self.st, mask);
    }
    fn sound_stream(&mut self, sound: EffectSound, n: i32) {
        // op_oef2_stream_cue: the slot's record kept; 800170 hands it to 81cef0, which takes the stream's sequence
        // (DAT c49498) only while a magic file is loaded (c64ca0): never on the field, where the original prints
        // its "FMOD SFX ERROR" and keeps none.
        if sound.kind == 2 {
            self.st.effect_sounds.streams[(n & 1) as usize] = sound.record;
            static NO_MAGIC: std::sync::Once = std::sync::Once::new();
            NO_MAGIC.call_once(|| {
                log::warn!(
                    "a field effect cued a battle stream with no magic file (81cef0's FMOD SFX ERROR): none"
                )
            });
        }
    }
    fn sound_fade(&mut self, sound: EffectSound, frames: i32) {
        if sound.kind == 1 {
            super::sound::sound_volume(&mut self.st.sound, sound.sequence, frames, 0);
        }
    }
    fn music_fade(&mut self, frames: i32) {
        let music = self.st.sound.music_slot;
        self.st.sound.volume_over(music, frames, 0);
    }
    fn effect_random(&mut self) -> u32 {
        self.st.rng_streams.next_master()
    }
    fn actor_handle(&self, actor: i32) -> u32 {
        let Some(w) = self.st.workers.list.iter().position(|wk| wk.i32(0x40) == actor) else { return 0 };
        let wk = &self.st.workers.list[w];
        if wk.u8(0xaa) == 1 && wk.u32(0x9c) != 0 && self.st.chrs.get(w).is_some_and(Option::is_some) {
            w as u32 + 1
        } else {
            0
        }
    }
    fn chr_position(&self, handle: u32) -> [f32; 3] {
        self.body(handle).map_or([0.0; 3], crate::chr::Chr::pos)
    }
    fn chr_point(&self, handle: u32, point: u32) -> [f32; 4] {
        match (handle as usize).checked_sub(1) {
            Some(w) => super::blitz_shot::option_point(self.st, w, point as usize),
            None => [0.0; 4],
        }
    }
    fn chr_centre(&self, handle: u32) -> [f32; 4] {
        self.body(handle).map_or([0.0; 4], |c| std::array::from_fn(|k| c.f32(0x694 + 4 * k as u32)))
    }
    fn water_height(&self) -> f32 {
        self.st.water_level
    }
    fn chr_ground(&self, handle: u32) -> f32 {
        self.body(handle).map_or(0.0, |c| c.f32(crate::chr::GROUND))
    }
    fn chr_facing(&self, handle: u32) -> f32 {
        self.body(handle).map_or(0.0, |c| c.f32(crate::chr::FACING))
    }
    fn set_chr_facing(&mut self, handle: u32, f: f32) {
        if let Some(c) = self.body_mut(handle) {
            c.set_f32(crate::chr::FACING, f);
        }
    }
    fn rcef_main(&mut self) -> &mut Vec<u8> {
        crate::ppp::sdk::outside_battle("rcef_main");
        &mut self.rcef
    }
    fn screen_offset(&mut self, x: u32, y: u32) {
        // 0x3e8 (7bc0c0): the screen's shake offsets.
        self.st.cam.set_screen_shake([x, y]);
    }
    fn light_dir(&self, i: i32) -> [f32; 4] {
        // (Only lights 0–2 have one; others leave the vector as it was: zero here.)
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
    fn light_colour(&self, i: i32) -> [f32; 4] {
        match i {
            0..=3 => {
                let l = &self.st.lights.0[i as usize];
                [l.color[0], l.color[1], l.color[2], l.color_w]
            }
            _ => [0.0; 4],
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
    fn chr_motion_stop(&mut self, handle: u32) {
        if let Some(c) = self.body_mut(handle) {
            c.stop_motion();
        }
    }
    fn chr_set_motion(&mut self, handle: u32, motion: u32) {
        if let Some(w) = (handle as usize).checked_sub(1).filter(|&w| self.body(w as u32 + 1).is_some()) {
            self.st.set_motion(w, motion as i32);
        }
    }
    fn chr_motion_length(&self, handle: u32) -> i32 {
        let w = (handle as usize).wrapping_sub(1);
        let player = self.st.actors.get(w).and_then(|a| a.player.as_ref());
        player.zip(self.body(handle)).map_or(-1, |(p, ch)| p.sequence_length(ch))
    }
    fn chr_motion_repeat(&mut self, handle: u32, n: i32) {
        if let Some(c) = self.body_mut(handle) {
            c.set_next_blend(n);
        }
    }
    fn wait_motion(&self, handle: u32) -> i32 {
        self.body(handle).map_or(0, |c| i32::from(c.i8(crate::chr::MOTION_WAIT)))
    }
    fn chr_transparency(&mut self, handle: u32, to: f32, frames: i32) {
        if let Some(c) = self.body_mut(handle) {
            crate::battle::bodies::move_value(c, crate::chr::TRANSPARENCY, to, frames);
        }
    }
    fn hide_effect(&mut self, handle: u32, hide: bool) {
        if let Some(c) = self.body_mut(handle) {
            crate::battle::bodies::set_hide_bits(c, hide, crate::battle::bodies::HIDE_EFFECT);
        }
    }
    fn effect_pause(&self) -> bool {
        // DAT 12fbbbb: the battle's effect pause; none in the field.
        false
    }
    fn point_element_matrix(&self, handle: u32, point: u32) -> Option<crate::chr::elements::Mat> {
        let w = (handle as usize).checked_sub(1)?;
        let element = super::blitz_shot::option_point_element(self.st, w, point as u16);
        self.st.body_element_matrix(w, i32::from(element))
    }
    fn motion_clock(&self, handle: u32) -> i32 {
        self.body(handle).map_or(0, |c| c.i32(crate::chr::MOTION_CLOCK))
    }
    fn camera_set_vec(&mut self, handle: u32, side: u32, v: [f32; 4]) {
        self.st.cam.set_vec(handle, side, v);
    }
    fn camera_set_roll(&mut self, handle: u32, roll: f32) {
        self.st.cam.set_roll(handle, roll);
    }
    fn camera_set_distance(&mut self, handle: u32, distance: f32) {
        self.st.cam.set_screen_distance(handle, distance);
    }
    fn camera_shown(&self, side: u32) -> [f32; 3] {
        self.st.cam.shown_output(side)
    }
    fn camera_distance(&self) -> f32 {
        let cam = &self.st.cam;
        cam.f32(cam.screen_record + 0xc9c)
    }
    fn camera_active(&self, record: u32) -> u32 {
        self.st.cam.active_handle(record)
    }
    fn body_scale(&self, handle: u32) -> [f32; 3] {
        self.body(handle).map_or([0.0; 3], |c| [c.f32(0x5c), c.f32(0x60), c.f32(0x64)])
    }
    fn set_body_scale(&mut self, handle: u32, mask: u32, v: [f32; 3]) {
        if let Some(c) = self.body_mut(handle) {
            for (k, x) in v.iter().enumerate() {
                if mask >> k & 1 != 0 {
                    c.set_f32(0x5c + 4 * k as u32, *x);
                }
            }
        }
    }
    fn data_scale(&self, handle: u32) -> f32 {
        // Ch_GetDataScale (82ab60): the model's size (its info block's +0x30).
        let model =
            (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get(w)).and_then(|a| a.model);
        model.and_then(|m| self.st.model_optpos.get(&m).cloned().flatten()).map_or(1.0, |o| o.size)
    }
    fn radius_base(&self, handle: u32) -> f32 {
        // 82ad70: the model block's +0x1c (the character data's info block +4).
        let model =
            (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get(w)).and_then(|a| a.model);
        match model.and_then(|m| self.st.model_radii.get(&m).copied().flatten()) {
            Some(r) => r,
            None => {
                log::error!("GAP: a field body's radius base (82ad70) without character data");
                0.0
            }
        }
    }
    fn set_chr_clip(&mut self, handle: u32, on: bool) {
        if let Some(c) = self.body_mut(handle) {
            let f = c.u32(crate::chr::FLAGS);
            c.set_u32(crate::chr::FLAGS, f & !0x800 | u32::from(on) << 11);
        }
    }
    fn chr_hold(&mut self, handle: u32, on: bool) -> bool {
        // 82ba30(handle, on, 1): the field's hide bit (+0x180 bit 0, as natives 5008 / 500d set it; showing
        // marks +0x820 bit 2); the body drawn as the bit says. (0xa7c's map exception is a battle's: 782970 is 0
        // in the field.)
        let Some(c) = self.body_mut(handle) else { return false };
        let held = c.u8(0x180);
        if on {
            c.set_u8(0x180, held | 1);
        } else {
            let v = c.u32(0x820) | 4;
            c.set_u32(0x820, v);
            c.set_u8(0x180, held & !1);
        }
        held & 1 != 0
    }
    fn chr_motion_blend(&mut self, handle: u32, frames: i32) {
        if let Some(c) = self.body_mut(handle) {
            c.set_blend(frames);
        }
    }
    fn set_org(&mut self, handle: u32, m: Option<crate::chr::elements::Mat>) {
        let w = (handle as usize).wrapping_sub(1);
        if let Some(a) = self.st.actors.get_mut(w) {
            a.org = m;
        }
    }
    fn chr_org(&self, handle: u32) -> Option<crate::chr::elements::Mat> {
        let w = (handle as usize).checked_sub(1)?;
        self.st.actors.get(w)?.org
    }
    fn element_place(&self, handle: u32, element: u32) -> Option<[f32; 3]> {
        let w = (handle as usize).checked_sub(1)?;
        let m = self.st.body_element_matrix(w, element as i32)?;
        Some([m[12], m[13], m[14]])
    }
    fn set_bone_param(&mut self, handle: u32, name: &str, value: [f32; 4]) {
        let Some(a) = (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get_mut(w)) else {
            return;
        };
        if let Some(slot) = a.bone_params.iter_mut().find(|(n, _)| n == name) {
            slot.1 = value;
        } else {
            a.bone_params.push((name.to_string(), value));
        }
    }
    fn body_of_model(&self, model: u32) -> u32 {
        let own = |b: &u32| self.st.actors[*b as usize - 1].model.map(u32::from) == Some(model);
        self.model_bodies().into_iter().find(own).unwrap_or(0)
    }
    fn model_bodies(&self) -> Vec<u32> {
        (0..self.st.actors.len())
            .filter(|&w| {
                self.st.actors[w].model.is_some() && self.st.chrs.get(w).is_some_and(Option::is_some)
            })
            .map(|w| w as u32 + 1)
            .collect()
    }
    fn effect_cameras_end(&mut self) {
        super::effects::camera_end(self.st);
    }
    fn last_part_matrix(&self, handle: u32) -> Option<crate::chr::elements::Mat> {
        let w = (handle as usize).checked_sub(1)?;
        let a = self.st.actors.get(w)?;
        let solid = self.st.model_solids.get(&a.model?)?.as_ref()?;
        let frame = self.st.chr_frames.get(w)?.as_ref()?;
        let shown = |k: usize| !a.parts_hidden.get(k).copied().unwrap_or(false);
        let part = solid.parts.iter().enumerate().rev().find(|(k, _)| shown(*k))?.1;
        Some(crate::chr::elements::mul(&frame.world, frame.elems.get(usize::from(part.bone))?))
    }
    fn put_away(&mut self, handle: u32) {
        if let Some(c) = self.body_mut(handle) {
            c.set_u8(0x180, 1);
            for k in 0..3 {
                c.set_f32(crate::chr::POS + 4 * k, 100_000.0);
            }
        }
    }
    fn set_surface(&mut self, handle: u32, mode: u32) {
        let Some(a) = (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get_mut(w)) else {
            return;
        };
        // (6dfad0: characters swapped already keep what they have.)
        if a.surface.as_ref().is_none_or(|s| s.effect.is_none()) {
            a.surface = crate::ppp::Surface::new(mode);
        }
    }
    fn set_surface_texture(&mut self, handle: u32, magic: u32, name: &'static str, page: u32) {
        let asked = crate::ppp::vfx::Texture { page, format: 0x13, width: 0, height: 0 };
        let file = super::effects::texture_lookup(self.st, Some(magic), true).file_of(asked, None);
        let Some(a) = (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get_mut(w)) else {
            return;
        };
        let (Some(surface), Some(file)) = (a.surface.as_mut(), file) else { return };
        match surface.textures.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = file,
            None => surface.textures.push((name, file)),
        }
    }
    fn clear_bone_params(&mut self) {
        for a in &mut self.st.actors {
            a.surface = None;
            a.bone_params.clear();
        }
    }
    fn chr_bit13(&mut self, handle: u32, on: bool) {
        if let Some(c) = self.body_mut(handle) {
            let v = c.u32(0x194) & !0x2000 | u32::from(on) << 13;
            c.set_u32(0x194, v);
        }
    }
    fn map_groups(&self) -> u32 {
        // DAT 18ded0c: a bit per group drawn (Aerugo keeps the groups not drawn).
        !self.st.hidden_map_groups
    }
    fn set_map_groups(&mut self, v: u32) {
        self.st.hidden_map_groups = !v;
    }
    fn set_texture_base(&mut self, handle: u32, clut: bool, record: i32, base: i32) {
        // The PS2 texture records' bases (as 505a keeps the image records'): the remaster's draw takes the
        // character's own materials.
        let Some(a) = (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get_mut(w)) else {
            return;
        };
        let bases = if clut { &mut a.chr_textures.clut_bases } else { &mut a.chr_textures.bases };
        let key = (record != -1).then_some(record);
        if key.is_none() {
            bases.clear();
        }
        bases.retain(|(k, _)| *k != key);
        bases.push((key, base));
    }
    fn set_calc_norm(&mut self, handle: u32, on: bool) {
        if let Some(c) = self.body_mut(handle) {
            let f = c.u32(crate::chr::FLAGS);
            c.set_u32(crate::chr::FLAGS, f & !1 | u32::from(on));
        }
    }
    fn texture_anim_timer(&mut self, handle: u32, t: u8) {
        // As 508d keeps it.
        if let Some(a) = (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get_mut(w)) {
            a.chr_textures.anim_timer = Some(t);
        }
    }
    fn clut_copy(&mut self, handle: u32, on: bool) {
        // The CLUT copy is the PS2 texture records' (Ch_ClutEnable swaps their +0x30 CLUT pointers); the shade
        // ID Ch_ClutDispose puts back (83c6f0 → Ch_SetShadeID) is the body's own +0x36c, which the draw takes
        // every frame. (Ch_ClutDisposeCheck skips 642a10 for magic 0x2a0, the one file that calls this here.)
        if let Some(a) = (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get_mut(w)) {
            a.chr_textures.clut_copy = on;
        }
    }
    fn hsv_make(&mut self, handle: u32) {
        // (The CLUT colours kept are the PS2 records'.)
        if let Some(a) = (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get_mut(w)) {
            a.hsv_pass = true;
            a.hsv_scale = Some([0.0, 0.0, 0.0, -1.0]);
        }
    }
    fn body_key(&self, handle: u32) -> Option<usize> {
        // A worker's body is keyed by the worker (the bodies snapshot's `worker`).
        let w = (handle as usize).checked_sub(1)?;
        self.st.actors.get(w).filter(|a| a.model.is_some()).map(|_| w)
    }
    fn hsv_set(&mut self, handle: u32, h: i32, s: i32, v: i32, alpha: i32) {
        // The CLUT shift (807b70) is the PS2 records'; the remaster draws the hsv_scale. With s + v = 0 the shade
        // ID put back is the body's own (+0x36c + 0 / 128).
        if let Some(a) = (handle as usize).checked_sub(1).and_then(|w| self.st.actors.get_mut(w)) {
            a.hsv_scale = Some([h as f32, s as f32, v as f32, alpha as f32]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Ego ambient set (0xc5c, 643270) is the fog colour the getter (908980) gives while the colour transform
    /// (display bit 2) is on, × 255; without the transform the getter keeps the scene's fog colour.
    #[test]
    fn the_ambient_set_is_the_transformed_fog_colour() {
        let mut g = FieldState::default();
        let fog = super::super::fog::colour(&g);
        FieldEngine { st: &mut g, rcef: Vec::new() }.set_ambient([0.5, 0.25, 1.0]);
        assert_eq!(super::super::fog::colour(&g), fog);
        g.map_display |= 4;
        let c = super::super::fog::colour(&g);
        assert_eq!(&c[..3], &[127, 63, 255]);
    }
}
