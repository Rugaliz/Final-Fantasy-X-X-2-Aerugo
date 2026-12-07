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

    fn body_mut(&mut self, handle: u32) -> Option<&mut crate::chr::Chr> {
        let w = (handle as usize).checked_sub(1)?;
        self.st.chrs.get_mut(w)?.as_mut()
    }
}

impl EffectApi for FieldEngine<'_> {
    fn busy(&self) -> bool {
        // 7fce10: the battle's effect commands hold the effect system; no battle runs.
        false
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
    fn display_clear(&mut self, bits: u32) {
        self.st.map_display &= !bits;
    }
    fn display_set(&mut self, bits: u32) {
        self.st.map_display |= bits;
    }
    fn fog_limit(&self) -> f32 {
        self.st.fog.limit
    }
    fn set_fog_limit(&mut self, v: f32) {
        self.st.fog.limit = v;
    }
    fn set_light_colour(&mut self, c: [f32; 3]) {
        self.st.map_colour = Some(c);
    }
    fn blur(&mut self, v: i32) {
        self.st.screen.blur(v as i16);
    }
    fn sounds_loading(&self) -> bool {
        // TkSndReportStatus: with no bank loading, none is busy.
        false
    }
    fn sounds_cue(&mut self, _sounds: &[EffectSound], _mask: u32) {
        log::trace!("field effect: its sound banks' cue (op_oef2_sound_cue) is the event's sound system's");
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
    fn motion_clock(&self, handle: u32) -> i32 {
        self.body(handle).map_or(0, |c| c.i32(0x740))
    }
}
