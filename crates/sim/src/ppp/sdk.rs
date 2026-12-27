//! The frame most effect files are built on (the effect toolkit their drivers share), and the engine calls those
//! drivers make.
//!
//! - The task list: a pool of 0x100 tasks, each with a kind and the job it runs. The run entry and the draw entry
//!   each run the tasks of some kinds, in the order they were made (a task made during a pass runs in it too).
//! - The part list: the particle parts in flight, in the order they started (a pool of 0x3ff list nodes). Each
//!   frame the parts task places and steps every live part (see [`Effect::update_sdk_parts`]).
//! - The sound sequences a part may carry: a list of events in the effect file (0 a sound on, 2 a sound that
//!   follows the part, 3 a wait, 5 the end).
//! - The targets: the attacker and its targets (MsGetTargetList), their character handles and what each one is
//!   hit by (MsGetDamageInfo).
//!
//! The engine calls are [`EffectApi`]'s; the battle and the field each answer the ones they have.

use super::driver::{Effect, Host};
use super::{Part, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x, rot_y, rot_z};

/// The engine calls an effect driver makes, by what they do (the effect API's slots in the comments).
/// What opcode 90 asks of the remaster's renderer (yiRenderEnable, graphicSkyBoxSetVisibility, yiSetColorScale,
/// opus_background_rgba_set 80a4d0, 80a470 / 80a4b0, opus_map_rgba_free 80ac00, TODrawScissorXY2 90a1d0,
/// yiSetDrawMask, yiEnableCluteffect / yiSetCluteffectParamYIQ, 643b10 / 643b30 / 908400 / 908440 / 6449c0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SceneRender {
    /// 0 / the rest: render bit 4 on, the colour scale (the object's colour / 128 cut to 0..1).
    ColourScale([f32; 4]),
    /// 1: the map colours freed.
    MapColourFree,
    /// 2: sky 4, render bit 1, scale 1, 80a4b0, 80a470(1, 1, 1).
    Bright,
    /// 3: render bit 4, sky 1, scale 0, the background colour, 80a470(0, 0, 0).
    Dark,
    /// 4: render bit 0x100 and a scissor.
    Scissor,
    /// 5: sky 0x100.
    Sky,
    /// 6: the background colour.
    Background([f32; 4]),
    /// 7 / 8: draw mask bit 2 on / off.
    DrawMask(bool),
    /// 9: the clut effect (YIQ) from the colour / 256 and the place / 16, on (643b10(1), 643b30(.., 0)).
    Clut([f32; 3], [f32; 3]),
    /// 10: 908440, 643b10(0).
    ClutOff,
    /// 11: 908400, 908440, 643b30(.., 1).
    ClutKeep([f32; 3], [f32; 3]),
}

/// A sound record of an effect file (OEF2 kind 6): its kind (1 a sequence, 2 a stream) and the sequence its data
/// names (−1 none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectSound {
    pub record: u32,
    pub kind: u8,
    pub sequence: i32,
    /// The projects its data and its wave bank are in.
    pub projects: [Option<u16>; 2],
}

impl EffectSound {
    pub fn of(m: &super::Space, record: u32) -> EffectSound {
        let kind = if record == 0 { 0 } else { m.u8(record) };
        let data = if matches!(kind, 1 | 2) { m.u32(record + 8) } else { 0 };
        let number = |at: u32| m.u8(at) as u16 | (m.u8(at + 1) as u16) << 8;
        let wave = if kind == 1 { m.u32(record + 0xc) } else { 0 };
        EffectSound {
            record,
            kind,
            sequence: if data != 0 { m.u32(data + 8) as i32 } else { -1 },
            projects: [
                (kind == 1 && data != 0).then(|| number(data + 0x11)),
                (wave as i32 > 0 && number(wave) == 0x4457).then(|| number(wave + 2)),
            ],
        }
    }

    /// The sequences among a file's records `from` ..= `to` (opu_texture_load).
    pub fn sequences(m: &super::Space, file: u32, from: u32, to: u32) -> Vec<EffectSound> {
        let count = u32::from(m.u16(file + 0x4c));
        (from..count.min(to + 1))
            .map(|n| EffectSound::of(m, relocate::oef2_get(m, file, 6, n)))
            .filter(|s| s.kind == 1)
            .collect()
    }
}

/// A vibration table of an effect file (875fb0's third argument: a u32 offset per entry from the table, an entry
/// the second motor's data length and the first's flag, then the streams of (level, hold) pairs, a hold of 0xff
/// their end) copied from the table's start as far as entry `n`'s streams reach (with the level after each end,
/// which the last segment reads). Empty for no table or an entry past 0x40.
pub fn vibration_bytes(m: &super::Space, table: u32, n: u32) -> std::sync::Arc<[u8]> {
    if table == 0 || n >= 0x40 {
        return std::sync::Arc::from(&[][..]);
    }
    let mut end = 4 * (n + 1);
    let o = m.u32(table + 4 * n);
    if o != 0 {
        let entry = table.wrapping_add(o);
        let scan = |start: u32| {
            let mut at = start;
            for _ in 0..0x8000 {
                if m.u8(at + 1) == 0xff {
                    break;
                }
                at += 2;
            }
            at + 3 - table
        };
        end = end.max(o + 4);
        let second = u32::from(m.u16(entry));
        if second != 0 {
            end = end.max(scan(entry + 4));
        }
        if m.u16(entry + 2) != 0 {
            end = end.max(scan(entry + 4 + second));
        }
    }
    (0..end).map(|i| m.u8(table + i)).collect()
}

/// An engine call a host does not answer (the field's, for the effect toolkit's event effects): reported once.
pub fn outside_battle(name: &'static str) {
    static SEEN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !seen.contains(&name) {
        seen.push(name);
        log::error!("GAP: effect engine call {name} has no answer outside the battle");
    }
}

#[allow(unused_variables)]
pub trait EffectApi: std::fmt::Debug {
    /// MsBattleGetStatus: the calls are a battle's (the field answers for its event effects too).
    fn in_battle(&self) -> bool {
        true
    }
    /// 0x384 (7fce10): the effect system is busy (the ET machine's latch, DAT 11a0061, set by its opcode c0).
    fn busy(&self) -> bool {
        outside_battle("busy");
        Default::default()
    }
    /// 0x388 MsEffectReady(id, n).
    fn effect_ready(&mut self, id: u32, n: i32) {
        outside_battle("effect_ready");
    }
    /// 0x38c MsEffectMotionLevel(id).
    fn motion_level(&self, id: u32) -> i32 {
        outside_battle("motion_level");
        Default::default()
    }
    /// 0x358 btl_on_event_done(id).
    fn effect_done(&mut self, id: u32) {
        outside_battle("effect_done");
    }
    /// 0x368 MsGetTargetList(slot): the attacker's targets in the order the battle lists them.
    fn target_list(&mut self, slot: u8) -> Vec<u8> {
        outside_battle("target_list");
        Default::default()
    }
    /// MsGetTargetSortList(slot, &n, mode): the targets nearest the line between the two sides first.
    fn target_sort_list(&mut self, slot: u8, mode: i32) -> Vec<u8> {
        outside_battle("target_sort_list");
        Default::default()
    }
    /// MsGetTargetRandomList(slot, list, 0): the targets, each once per hit it takes (MsGetDamageInfo), up to 0x40.
    fn target_random_list(&mut self, slot: u8) -> Vec<u8> {
        outside_battle("target_random_list");
        Default::default()
    }
    /// 0x35c MsGetChrHandle(slot): a handle for the slot's character (0: none).
    fn chr_handle(&self, slot: u8) -> u32 {
        outside_battle("chr_handle");
        Default::default()
    }
    /// 0x418 Sg_GetPlayerPos(handle).
    fn chr_position(&self, handle: u32) -> [f32; 3] {
        outside_battle("chr_position");
        Default::default()
    }
    /// 0x430 (8354f0): the character's option point `point`.
    fn chr_point(&self, handle: u32, point: u32) -> [f32; 4] {
        outside_battle("chr_point");
        Default::default()
    }
    /// 0x30 MsGetChrGround(handle).
    fn chr_ground(&self, handle: u32) -> f32 {
        outside_battle("chr_ground");
        Default::default()
    }
    /// 0x940 (7b7f20): the gil the running command pays.
    fn paid_gil(&self) -> i32 {
        outside_battle("paid_gil");
        0
    }
    /// 0x618 (795610): the slot's character id (record +4).
    fn chr_id(&self, slot: u8) -> u32 {
        outside_battle("chr_id");
        Default::default()
    }
    /// 0x48c MsGetDamageInfo(attacker, target): (hits, and the three sums).
    /// 0x9a4: the slots a draining technique's hits come back from, in the order drawn when they were worked out.
    fn drain_order(&self, attacker: u8) -> Vec<u8> {
        outside_battle("drain_order");
        Default::default()
    }
    fn damage_info(&self, attacker: u8, target: u8) -> [i32; 4] {
        outside_battle("damage_info");
        Default::default()
    }
    /// 0x5bc (79aa50): whether the attacker's queued hits fell the target (and the statuses they change).
    fn damage_status(&self, attacker: u8, target: u8) -> crate::battle::effects::DamageStatus {
        outside_battle("damage_status");
        Default::default()
    }
    /// 0x3bc (78d980): the hits of the attacker's command on `target` land.
    fn set_damage_all(&mut self, attacker: u8, target: i32, flags: u32) -> i32 {
        outside_battle("set_damage_all");
        Default::default()
    }
    /// 0x8b0 / 0x584: the scene's colour multipliers.
    fn colour_mul(&self) -> [f32; 4] {
        outside_battle("colour_mul");
        Default::default()
    }
    fn set_colour_mul(&mut self, c: [f32; 4]) {
        outside_battle("set_colour_mul");
    }
    /// 0x8ac / 0x634: the colour offsets as 0–255 values (offset + 128).
    fn colour_add(&self) -> [i32; 4] {
        outside_battle("colour_add");
        Default::default()
    }
    fn set_colour_add(&mut self, c: [i32; 4]) {
        outside_battle("set_colour_add");
    }
    /// 0x52c / 0x530: the background colour bytes (as the display flags transform them) / set.
    fn back_colour(&self) -> [i32; 4] {
        outside_battle("back_colour");
        Default::default()
    }
    fn set_back_colour(&mut self, c: [i32; 4]) {
        outside_battle("set_back_colour");
    }
    /// 0x42c / 0x43c: the display flags cleared / set.
    fn display_clear(&mut self, bits: u32) {
        outside_battle("display_clear");
    }
    fn display_set(&mut self, bits: u32) {
        outside_battle("display_set");
    }
    /// 0xc58 / 0xc44: the remaster's fog limit.
    fn fog_limit(&self) -> f32 {
        outside_battle("fog_limit");
        Default::default()
    }
    fn set_fog_limit(&mut self, v: f32) {
        outside_battle("set_fog_limit");
    }
    /// Opcode 90 (opu_rgba_map)'s scene render state for the remaster's renderer (colour scale, render and sky
    /// switches, the map and background colours, the draw mask, the clut effect).
    fn scene_render(&mut self, op: SceneRender) {
        outside_battle("scene_render");
    }
    /// 0x8b8 (908980): the fog colour as the getters see it (natives 8042–8044's).
    fn fog_colour(&self) -> [i32; 4] {
        outside_battle("fog_colour");
        Default::default()
    }
    /// 0xa74 (90a2c0): the fog colour set (native 803e's).
    fn set_fog_colour(&mut self, c: [i32; 4]) {
        let _ = c;
        outside_battle("set_fog_colour");
    }
    /// 0xc84 (643630 → 66d3b0): the scene's colour scale (the map materials' clrScaleFactor, 0xe94's) times `k`.
    fn scale_light_colour(&mut self, k: [f32; 3]) {
        let _ = k;
        outside_battle("scale_light_colour");
    }
    /// 0xe94 (643670): the scene's character light colour.
    fn set_light_colour(&mut self, c: [f32; 3]) {
        outside_battle("set_light_colour");
    }
    /// 0xc60 (641230): the same as they are.
    fn ambient(&self) -> [f32; 3] {
        outside_battle("ambient");
        Default::default()
    }
    /// 0xc5c (643270): the scene context's first three floats (the application's +0x50..+0x58), which the fog
    /// colour getter (908980 through 641230) takes while the colour transform (display bit 2) is on.
    fn set_ambient(&mut self, c: [f32; 3]) {
        let _ = c;
        outside_battle("set_ambient");
    }
    /// 0x87c (82bee0): the motion blur.
    fn blur(&mut self, v: i32) {
        outside_battle("blur");
    }
    /// 0x3e8 (7bc0c0): the screen's shake offsets.
    fn screen_offset(&mut self, x: u32, y: u32) {
        outside_battle("screen_offset");
    }
    /// MagicFile_GetMagicId (9da3b0): the magic file playing (−1 none).
    fn magic_id(&self) -> i32 {
        outside_battle("magic_id");
        Default::default()
    }
    /// ET opcode 39 1: the effect camera taken: the special camera paused (MsBattleSpecialCameraPause(1)), effect
    /// camera 0 (7877d0(4, 0, 7)) with both sides' moves stopped (cam_move_stop); its handle.
    fn effect_camera_open(&mut self) -> u32 {
        outside_battle("effect_camera_open");
        Default::default()
    }
    /// ET opcode 39 2: the effect camera let go: with a handle, the special camera unpaused and, when no battle
    /// runs (MsBattleGetStatus), MsEffectCameraEnd(0).
    fn effect_camera_close(&mut self, handle: u32) {
        outside_battle("effect_camera_close");
    }
    /// 0x47c (7877d0): effect camera `n` for `owner` and `kind`, kept once taken.
    fn camera_get(&mut self, owner: u32, n: u32, kind: u32) -> u32 {
        let _ = (owner, n, kind);
        outside_battle("camera_get");
        Default::default()
    }
    /// 0x84 Ch_SetPos3 (82b480), or 0x80 MsSetChrPos (82b440: x and z only) for a body whose height mode (0x2c) is not
    /// 0: an actor's body put at a place, its previous place with it.
    fn place_chr(&mut self, handle: u32, p: [f32; 3]) {
        let _ = (handle, p);
        outside_battle("place_chr");
    }
    /// 0x46c (7bed60): one side of a camera stops moving.
    fn camera_move_stop(&mut self, handle: u32, side: u32) {
        let _ = (handle, side);
        outside_battle("camera_move_stop");
    }
    /// 0xa88 (7bc0e0): the screen's shake offsets (0x3e8's), if this camera is the one shown.
    fn camera_screen_offset(&mut self, handle: u32, x: f32, y: f32) {
        if self.camera_active(handle & 0xff) == handle {
            self.screen_offset(x.to_bits(), y.to_bits());
        }
    }
    /// 0xabc (7bd110): a camera of record `record`, not one of the effects' own table.
    fn camera_open(&mut self, owner: u32, record: u32, kind: u32) -> u32 {
        let _ = (owner, record, kind);
        outside_battle("camera_open");
        Default::default()
    }
    /// 0xab8 (7bd000): a camera let go.
    fn camera_free(&mut self, handle: u32) {
        let _ = handle;
        outside_battle("camera_free");
    }
    /// 0xad0 (7bc950): screen slot `slot` on or off, and the camera record it shows.
    fn screen_slot(&mut self, slot: u32, on: bool, record: u8) {
        let _ = (slot, on, record);
        outside_battle("screen_slot");
    }
    /// 0xacc (7bc890) and 0xac8 (7bc750): a screen slot's two rectangles, and the value kept with the first (1: a slot drawn before
    /// the picture's own).
    fn screen_rectangles(&mut self, slot: u32, rectangle: [i32; 4], kind: u32) {
        let _ = (slot, rectangle, kind);
        outside_battle("screen_rectangles");
    }
    /// 0xad4 (82bd10): the screen's trail to `alpha` over `frames`, as the scripts' 401a.
    fn screen_trail(&mut self, alpha: i16, frames: i16) {
        let _ = (alpha, frames);
        outside_battle("screen_trail");
    }
    /// 0xac4 (788dd0): the battle's hide switch (native 70d8's): a summoning is cut short.
    fn hide_switch(&self) -> bool {
        outside_battle("hide_switch");
        Default::default()
    }
    /// 0xac0 MsEffectSetMotionFlag(slot): the slot's record is held in an effect motion and plays none (+0x3f3, +0x3f0).
    fn motion_flag(&mut self, slot: u8) {
        outside_battle("motion_flag");
    }
    /// 0x464 (79ddb0): the battle's special camera paused.
    fn special_camera_pause(&mut self, v: u8) {
        let _ = v;
        outside_battle("special_camera_pause");
    }
    /// 0xe50 (7bd860): a handle's side moves to its next place in time: the frames speeding up, steady and slowing
    /// down, and the lead.
    fn camera_move_time(&mut self, handle: u32, side: u32, by_angles: u8, profile: [i16; 4]) {
        let _ = (handle, side, by_angles, profile);
        outside_battle("camera_move_time");
    }
    /// 0xe54 (9db170): the number of the event the battle is fought in.
    fn battle_event(&self) -> Option<u16> {
        outside_battle("battle_event");
        None
    }
    /// cam_set_vec (7bf940): a handle's side fixed at a point.
    fn camera_set_vec(&mut self, handle: u32, side: u32, v: [f32; 4]) {
        outside_battle("camera_set_vec");
    }
    /// cam_set_roll (7bfa80).
    fn camera_set_roll(&mut self, handle: u32, roll: f32) {
        outside_battle("camera_set_roll");
    }
    /// cam_set_scr_dpt (7bfbd0).
    fn camera_set_distance(&mut self, handle: u32, distance: f32) {
        outside_battle("camera_set_distance");
    }
    /// MsCameraGetPosNow (7bd470): a side's output of the record shown.
    fn camera_shown(&self, side: u32) -> [f32; 3] {
        outside_battle("camera_shown");
        Default::default()
    }
    /// 7bd510: the shown record's screen distance (+0xc9c).
    fn camera_distance(&self) -> f32 {
        outside_battle("camera_distance");
        Default::default()
    }
    /// cam_active_handle (7bd300): the handle of a camera record's active sub-camera (0 when it is suspended or
    /// held).
    fn camera_active(&self, record: u32) -> u32 {
        let _ = record;
        outside_battle("camera_active");
        Default::default()
    }
    /// Ch_MotionSetHokan (82afb0, slot 0xa78): the frames a body's next motion blends over (+0x73a); 0 also
    /// blends every channel again.
    fn chr_motion_blend(&mut self, handle: u32, frames: i32) {
        let _ = (handle, frames);
        outside_battle("chr_motion_blend");
    }
    /// TkSetMapGroupDrawStatus (908960, slot 0x8b4) / 90a2b0 (slot 0x8c0): the map groups drawn (a bit each).
    fn map_groups(&self) -> u32 {
        outside_battle("map_groups");
        Default::default()
    }
    fn set_map_groups(&mut self, v: u32) {
        let _ = v;
        outside_battle("set_map_groups");
    }
    /// 0x590 Ch_TextureSetClutBase (831390) / 0x594 (8313c0): the body's CLUT records (+0x6e4, `clut`) or image
    /// records (+0x6ec) take base `base` (`record` −1: every record, each the next base on), through
    /// Ch_TextureSetImageBase (832050: the PS2 texture records' +0x38 / +0x3a and their GS word, +0x24).
    fn set_texture_base(&mut self, handle: u32, clut: bool, record: i32, base: i32) {
        outside_battle("set_texture_base");
    }
    /// 0x63c Ch_SetCalcNorm (835750): the body's flag bit 0 (+0x194).
    fn set_calc_norm(&mut self, handle: u32, on: bool) {
        outside_battle("set_calc_norm");
    }
    /// 0x92c (83d070): with texture animations (+0x6fc), the body's texture animation timer (Ch_TextureSetAnimTimer
    /// on +0x700).
    fn texture_anim_timer(&mut self, handle: u32, t: u8) {
        outside_battle("texture_anim_timer");
    }
    /// 0x564 Ch_ClutCreate (83c710) / 0x568 Ch_ClutDispose (83c810): the body's own copy of its CLUTs (+0x704),
    /// mapped and enabled / its shade ID put back (83c6f0, the body's +0x36c), disabled and freed.
    fn clut_copy(&mut self, handle: u32, on: bool) {
        outside_battle("clut_copy");
    }
    /// 0x574 op_chara_hsv_make (8079f0): the body's CLUT colours kept as hue, saturation, value; its render
    /// instance's meshes drawn with their HSVPass (640100 → 64faa0: UseVFXOptimizedTrans(mesh, "Transparent",
    /// "HSVPass")), its hsv_scale (0, 0, 0, −1) (graphicSetHSVParam, 643340).
    fn hsv_make(&mut self, handle: u32) {
        outside_battle("hsv_make");
    }
    /// The key among the frame's drawn bodies of the body `handle` names (its render instance, chr +0x830, which
    /// a specular slot names: 6c5b80).
    fn body_key(&self, handle: u32) -> Option<usize> {
        let _ = handle;
        log::error!("GAP: effect engine call body_key (a body's render instance) has no answer here");
        None
    }
    /// 0x570 (807870): the body's CLUTs from the kept colours shifted by hue `h`, saturation `s`, value `v`
    /// (807b70), and its render instance's hsv_scale (h, s, v, `a`). With s + v = 0 its shade ID is put back first
    /// (83c6f0: the body's +0x36c plus v / 128).
    fn hsv_set(&mut self, handle: u32, h: i32, s: i32, v: i32, a: i32) {
        outside_battle("hsv_set");
    }
    /// 7bbb10(focus, eye, distance, roll): the effect's own view on.
    fn effect_view(&mut self, focus: [f32; 4], eye: [f32; 4], distance: f32, roll: f32) {
        outside_battle("effect_view");
    }
    /// 7bbb00: the effect's own view off.
    fn effect_view_off(&mut self) {
        outside_battle("effect_view_off");
    }
    /// The effect file's sounds: 0x374 cue them (entries `from`..=`to`), 0x370 one on (record, a, b), 0x624 one
    /// that follows a place (record, place, volume), 0x660 move it (whether it still plays).
    fn sounds_cue(&mut self, sounds: &[EffectSound], mask: u32) {
        outside_battle("sounds_cue");
    }
    fn sound_on(&mut self, sound: EffectSound, pan: i32, volume: i32) {
        outside_battle("sound_on");
    }
    fn sound_play(&mut self, sound: EffectSound, place: [f32; 4], volume: i32) {
        outside_battle("sound_play");
    }
    fn sound_move(&mut self, sound: EffectSound, place: [f32; 4], volume: i32) -> bool {
        outside_battle("sound_move");
        Default::default()
    }
    /// op_oef2_sep_free_all(mask): the effect sound banks of `mask` let go; TkSndReportStatus: a bank still
    /// loading; op_oef2_stream_cue(record, n); op_oef2_se_fade_out(record, frames).
    fn sounds_free(&mut self, mask: u32) {
        outside_battle("sounds_free");
    }
    fn sounds_loading(&self) -> bool {
        outside_battle("sounds_loading");
        Default::default()
    }
    fn sound_stream(&mut self, sound: EffectSound, n: i32) {
        outside_battle("sound_stream");
    }
    fn sound_fade(&mut self, sound: EffectSound, frames: i32) {
        outside_battle("sound_fade");
    }
    /// The screen's fade channel (82cdc0): in from or out to black, or white, over `frames`.
    fn screen_fade(&mut self, frames: i16, fade_in: bool, white: bool) {
        outside_battle("screen_fade");
    }
    /// 8863f0 / 886b40: the music that plays faded to nothing over `frames`.
    fn music_fade(&mut self, frames: i32) {
        outside_battle("music_fade");
    }
    /// The rcef framework's main context as the last rcef effect left it (the engine's global).
    fn rcef_main(&mut self) -> &mut Vec<u8>;
    /// 0xd68 (642fe0): the map drawn once into a texture, which every texture of its page then shows.
    fn world_to_texture(&mut self, ask: super::vfx::WorldToTexture) {
        let _ = ask;
        outside_battle("world_to_texture");
    }
    /// 830160 (slot 0x450): the body's draw situation (+0x187; its render instance's).
    fn set_draw_situation(&mut self, handle: u32, v: u8) {
        outside_battle("set_draw_situation");
    }
    /// Ch_GetScale (82ad00, slot 0x38): the body's scale (chr +0x5c..).
    fn body_scale(&self, handle: u32) -> [f32; 3] {
        outside_battle("body_scale");
        Default::default()
    }
    /// 0x8c (82b560): the body's scale set (chr +0x5c / +0x60 / +0x64 by the mask's bits 1 / 2 / 4).
    fn set_body_scale(&mut self, handle: u32, mask: u32, v: [f32; 3]) {
        outside_battle("set_body_scale");
    }
    /// 7956e0: the slot's body's place (796ea0; zero for a slot with no record).
    fn home_place_now(&self, slot: u8) -> [f32; 4] {
        outside_battle("home_place_now");
        Default::default()
    }
    /// MsMoveSpline (794d20): the slot's body's facing; none without a body.
    fn facing(&self, slot: u8) -> Option<f32> {
        outside_battle("facing");
        Default::default()
    }
    /// 0x3d8 (82ab80): the way the character travels.
    fn chr_heading(&self, handle: u32) -> f32 {
        let _ = handle;
        outside_battle("chr_heading");
        0.0
    }
    /// 0x534 (82ace0): the character's facing.
    fn chr_facing(&self, handle: u32) -> f32 {
        outside_battle("chr_facing");
        Default::default()
    }
    /// 0x858 (794f70): the slot's height mode (record +0x505, signed).
    fn height_mode(&self, slot: u8) -> i32 {
        outside_battle("height_mode");
        Default::default()
    }
    /// 0x390 MsEffectSetMotion(slot, motion): the record plays an effect motion; its length.
    fn effect_motion(&mut self, slot: u8, motion: u32) -> i32 {
        outside_battle("effect_motion");
        Default::default()
    }
    /// 0x848 MsEffectSetSpeed(slot, speed): the record's own motion speed (+0x402, +0x404 1; below 0: the
    /// base one again, +0x404 0), its motion speed worked out again (MsCalcMotionSpeed).
    fn effect_speed(&mut self, slot: u8, speed: i32) {
        let _ = (slot, speed);
        outside_battle("effect_speed");
    }
    /// 0x860 (7956a0): the record's motion speed (+0x400).
    fn motion_speed(&self, slot: u8) -> u16 {
        let _ = slot;
        outside_battle("motion_speed");
        0x100
    }
    /// 0x88c / 0x890 (7fc130, 7fc190): the body's ET part masks kept aside and cleared, or put back.
    fn keep_part_masks(&mut self, handle: u32, keep: bool) {
        let _ = (handle, keep);
        outside_battle("keep_part_masks");
    }
    /// 0x944 (7b2b70): the voice the command's script named (MsVoiceSetID) stood by; true while the voice layer is
    /// not free for it (msVoiceCheckStanby). No voice named: nothing.
    fn voice_standby(&mut self) -> bool {
        outside_battle("voice_standby");
        false
    }
    /// 0x94c (7b2ba0): the voice standing by started; true while the voice layer is not free.
    fn voice_start(&mut self) -> bool {
        outside_battle("voice_start");
        false
    }
    /// 0x948 (7b2be0): whether a sound stream or a system message runs.
    fn voice_running(&self) -> bool {
        outside_battle("voice_running");
        false
    }
    /// 0xcc8 (642110, on the body's render instance): its materials' vertex colours; they stay until set again.
    fn set_vertex_colours(&mut self, handle: u32, v: super::party_skills::VertexColours) {
        let _ = (handle, v);
        outside_battle("set_vertex_colours");
    }
    /// 0x400 chr_set_shade_rgb (82b5d0): the body's colour to `rgb` (its largest at most 1.3) over `frames`.
    fn shade_rgb(&mut self, handle: u32, rgb: [f32; 3], frames: i32) {
        let _ = (handle, rgb, frames);
        outside_battle("shade_rgb");
    }
    /// 0x354 MsEffectEndMotion(slot, how).
    fn end_motion(&mut self, slot: u8, how: i32) {
        outside_battle("end_motion");
    }
    /// 0x844 (787c30): the effect's second motion for the id's record.
    fn second_motion(&mut self, id: u32) {
        outside_battle("second_motion");
    }
    /// 0x66c (787840): 0 while the slot's body plays its motion, else −1.
    fn motion_check(&self, slot: u8) -> i32 {
        outside_battle("motion_check");
        Default::default()
    }
    /// 0xc Ch_ClothReset(handle).
    fn cloth_reset(&mut self, handle: u32) {
        outside_battle("cloth_reset");
    }
    /// 0x9b8 MsGetDamageLimit(attacker, target).
    fn damage_limit(&self, attacker: u8, target: u8) -> i32 {
        outside_battle("damage_limit");
        Default::default()
    }
    /// 0x9d8 TOBtlOpenLuluLimitWindow(id) / 0x9d4 MsEffectLimitSync(slot).
    fn open_limit_window(&mut self, id: u32) {
        outside_battle("open_limit_window");
    }
    fn limit_sync(&self, slot: u8) -> i32 {
        outside_battle("limit_sync");
        Default::default()
    }
    /// 0x9d0 / 0x8c4: the effect pause (DAT 12fbbbb; the characters' animation holds while it is set).
    fn set_effect_pause(&mut self, on: bool) {
        outside_battle("set_effect_pause");
    }
    fn effect_pause(&self) -> bool {
        outside_battle("effect_pause");
        Default::default()
    }
    /// 0xc88 (8ab570): DAT c59f38.
    fn set_menu_dim(&mut self, v: i32) {
        outside_battle("set_menu_dim");
    }
    /// 0x4c8 (875fb0): pad vibration channel `channel` plays entry `n` of an effect file's table (its bytes as far
    /// as the entry reaches: [`vibration_bytes`]).
    fn vibration(&mut self, channel: i32, n: u32, table: std::sync::Arc<[u8]>) {
        let _ = (channel, n, table);
        outside_battle("vibration");
    }
    /// TkStopVibrate (876290): a pad vibration channel stopped.
    fn vibration_stop(&mut self, channel: i32) {
        let _ = channel;
        outside_battle("vibration_stop");
    }
    /// 0x510 (7989a0): the random streams' master generator (DAT c42200).
    /// 0x674 (86ae90): the body of the worker playing `actor` when it is bound (0: none).
    fn actor_handle(&self, actor: i32) -> u32 {
        outside_battle("actor_handle");
        Default::default()
    }
    /// The character engine's motion calls on a body (an event effect's actor): 0x78 chr_motion_stop (82b080),
    /// 0x90 chr_set_motion (837ac0), 0x48 (836af0) the motion sequence's length, 0x5c (82b010) the motion's
    /// repeat count (+0x73c).
    fn chr_motion_stop(&mut self, handle: u32) {
        outside_battle("chr_motion_stop");
    }
    fn chr_set_motion(&mut self, handle: u32, motion: u32) {
        outside_battle("chr_set_motion");
    }
    /// In the battle, a body no record holds: 837d00's motion of its set 1 played (stopped first); its length.
    fn own_body_motion(&mut self, handle: u32, motion: u32) -> i32 {
        outside_battle("own_body_motion");
        let _ = (handle, motion);
        -1
    }
    fn chr_motion_length(&self, handle: u32) -> i32 {
        outside_battle("chr_motion_length");
        Default::default()
    }
    fn chr_motion_repeat(&mut self, handle: u32, n: i32) {
        outside_battle("chr_motion_repeat");
    }
    /// 0x98 chr_set_shade_a (82b900): the body's transparency (+0x354) to `to` over `frames` (82b990).
    fn chr_transparency(&mut self, handle: u32, to: f32, frames: i32) {
        outside_battle("chr_transparency");
    }
    /// 0x930 Sg_LightGetDir / 0x938 Sg_LightSetDir3: light `i`'s direction (0–2).
    fn light_dir(&self, i: i32) -> [f32; 4] {
        outside_battle("light_dir");
        Default::default()
    }
    fn set_light_dir(&mut self, i: i32, v: [f32; 4]) {
        outside_battle("set_light_dir");
    }
    /// 0x880 Sg_LightGetColor / 0x934 Sg_LightSetColor3: light `i`'s colour (0–3, 3 the ambient).
    fn light_colour(&self, i: i32) -> [f32; 4] {
        outside_battle("light_colour");
        Default::default()
    }
    fn set_light_colour3(&mut self, i: i32, c: [f32; 4]) {
        outside_battle("set_light_colour3");
    }
    /// 0x9b4 (8356b0): the world matrix of the element the body's option point `point` hangs on.
    fn point_element_matrix(&self, handle: u32, point: u32) -> Option<crate::chr::elements::Mat> {
        outside_battle("point_element_matrix");
        Default::default()
    }
    /// 0x58 (839860): the body's motion clock (+0x740, 1/256 frames).
    fn motion_clock(&self, handle: u32) -> i32 {
        outside_battle("motion_clock");
        Default::default()
    }
    fn effect_random(&mut self) -> u32 {
        outside_battle("effect_random");
        Default::default()
    }
    /// 0x950 MsMoveSplineSet: one of the three move paths emptied.
    fn path_clear(&mut self, path: usize) {
        let _ = path;
        outside_battle("path_clear");
    }
    /// 0x954 MsMoveSplineRegist: a point added to a path: `point`, else the slot's move point of `kind`.
    fn path_add(&mut self, path: usize, slot: u8, kind: u8, point: Option<[f32; 4]>) {
        let _ = (path, slot, kind, point);
        outside_battle("path_add");
    }
    /// 0x958 (7ab010): the slot's record moves along a path over `frames`.
    fn path_move(&mut self, path: usize, slot: u8, frames: u16, speed: f32, turn: u8) {
        let _ = (path, slot, frames, speed, turn);
        outside_battle("path_move");
    }
    /// 0x3fc (796150): the slot's body goes to a place (gravity mode 0: all of it, else x and z).
    fn set_place(&mut self, slot: u8, p: [f32; 4]) {
        outside_battle("set_place");
    }
    /// 82ba30(handle, on, 1): a body's hold bit 0 (+0x180; letting go also re-blends, +0x820 bit 2); the old bit.
    fn chr_hold(&mut self, handle: u32, on: bool) -> bool {
        let _ = (handle, on);
        log::error!("GAP: 82ba30 (a body's hold bit) has no engine here");
        false
    }
    /// 0x968 Ch_EnMapID(handle, on) (82aa70): the body follows the walk mesh, or not (the ground normal (0, −1, 0)).
    fn chr_map_id(&mut self, handle: u32, on: i32) {
        let _ = (handle, on);
        outside_battle("chr_map_id");
    }
    /// Ch_GetNbModel / Ch_ModelGetHide / each part's bone (its model record's first u16, 830500): the body's model
    /// parts in order, each its bone and whether it is hidden; none for the special models (80f630: 0x10fb–0x10fd,
    /// 0x1100), empty without a model.
    fn model_parts(&self, handle: u32) -> Option<Vec<(u16, bool)>> {
        let _ = handle;
        outside_battle("model_parts");
        Some(Vec::new())
    }
    /// 830450: the bytes each of the body's model parts takes copied as PS2 packets; none when its model's mesh is not
    /// read.
    fn part_packet_sizes(&self, handle: u32) -> Option<Vec<u32>> {
        let _ = handle;
        outside_battle("part_packet_sizes");
        None
    }
    /// The element matrix table's own entry (chr +0x328 + 0x88 + element × 0x160, what 830500 points at): as the
    /// last batch left it, its translation as kept (not × 1000).
    fn element_raw(&self, handle: u32, element: u32) -> Option<crate::chr::elements::Mat> {
        let _ = (handle, element);
        outside_battle("element_raw");
        None
    }
    /// Ch_DrawCalcShade (82eaf0): the body's shade (its colour × the shade value, by the shade ID: DAT c496ea on).
    fn calc_shade(&self, handle: u32) -> [f32; 3] {
        let _ = handle;
        outside_battle("calc_shade");
        [0.0; 3]
    }
    /// Ch_SetHideBattle (82b260): a body's battle-hide bit (+0x180 bit 4).
    fn set_hide_battle(&mut self, handle: u32, hide: bool) {
        let _ = (handle, hide);
        outside_battle("set_hide_battle");
    }
    /// 82eb60(handle, on): a body's +0x194 bit 13.
    fn chr_bit13(&mut self, handle: u32, on: bool) {
        let _ = (handle, on);
        log::error!("GAP: 82eb60 (a body's +0x194 bit 13) has no engine here");
    }
    /// 7962b0(slot, v): shadow part 2 of the slot (its weapons' and the records it carries too; 7962d0).
    fn shadow_part(&mut self, slot: u8, v: u8) {
        let _ = (slot, v);
        log::error!("GAP: 7962b0 (a body's shadow part) has no engine here");
    }
    /// MsDetachWeapon (793f10)(slot, k): the slot lets its weapon go.
    fn detach_weapon(&mut self, slot: u8, k: usize) {
        let _ = (slot, k);
        log::error!("GAP: MsDetachWeapon has no engine here");
    }
    /// A body's own cloth wind (its heading, pitch and strength), or the scene's again.
    fn set_cloth_wind(&mut self, _handle: u32, _wind: Option<[f32; 3]>) {}
    /// MsGetWeaponHandle: the slot's weapon (or its `k`th) body's handle, 0 none.
    fn weapon_handle(&self, _slot: u8, _k: usize) -> u32 {
        0
    }
    /// 92eb70: the effect-hide bit of the slot's weapon (MsGetWeaponHandle(slot, 0), Ch_SetHideEffect).
    fn weapon_hide_effect(&mut self, slot: u8, hide: bool) {
        let _ = (slot, hide);
        log::error!("GAP: 92eb70 (a weapon's effect hide) has no engine here");
    }
    /// 0x978 (82b970) on the slot's weapon (MsGetWeaponHandle(slot, 0)): its body's +0x198 bit 3.
    fn weapon_flag(&mut self, slot: u8, on: bool) {
        let _ = (slot, on);
        outside_battle("weapon_flag");
    }
    /// 7961d0: the slot's body's x and z (MsSetChrPos; its height kept).
    fn set_place_xz(&mut self, slot: u8, x: f32, z: f32) {
        let _ = (slot, x, z);
        log::error!("GAP: MsSetChrPos (a body's x / z) has no engine here");
    }
    /// 0x95c / 0x960 (794280, 795d40) over the first 18 records: every one's row in the battle's place table (+0x4fc, and
    /// the one kept at +0x509) one further back.
    fn step_back_rows(&mut self) {
        outside_battle("step_back_rows");
    }
    /// 0x84c MsGetChrBtlPos: the slot's battle place.
    fn home_place(&self, slot: u8) -> [f32; 4] {
        outside_battle("home_place");
        Default::default()
    }
    /// 0x3ec MsVectorLen(slot): the record's width × its scale (+0x4e4 · +0x3a8; 0 without a body).
    fn reach(&self, slot: u8) -> f32 {
        outside_battle("reach");
        Default::default()
    }
    /// 0x3b8 MsSetChrVisibleAppear / 0x4a0 MsSetMonVisible: a part (1 / 2) of the slot's shown state (797080).
    fn set_visible(&mut self, slot: u8, part: usize, on: u8) {
        outside_battle("set_visible");
    }
    /// 0x8d8 (79eae0): every battle character's bind effects drawn, or not.
    fn pause_effects(&mut self, on: bool) {
        let _ = on;
        outside_battle("pause_effects");
    }
    /// 0x49c (7962d0): the slot's body hits (Ch_EnBodyHit).
    fn body_hits(&mut self, slot: u8, on: u8) {
        outside_battle("body_hits");
    }
    /// 0x874 MsWeaponRead(slot, a, b): the slot's (and its weapons') shade alpha.
    fn shade(&mut self, slot: u8, a: i32, b: i32) {
        outside_battle("shade");
    }
    /// 100014e0 (0x364 / 0x348 / 0x34c): the slot's body held by the effect's own matrix.
    fn hold_body(&mut self, slot: u8, held: bool) {
        outside_battle("hold_body");
    }
    /// 0x88 (82b520): the character's facing set (+0x158; 0 when it is not a rotation).
    fn set_chr_facing(&mut self, handle: u32, f: f32) {
        outside_battle("set_chr_facing");
    }
    /// DAT 018ded30 (908f40): the number of the last map package read (the field's map, or a battle's own).
    fn map_package_number(&self) -> u32;
    /// 0x820 (782970, native 7024): the battle's label (area id << 16 | formation).
    fn battle_label(&self) -> u32 {
        outside_battle("battle_label");
        Default::default()
    }
    /// 0x850 (794d70): the slot's record keeps its body in place (+0x41f, stat 0x7e).
    fn fixed_body(&self, slot: u8) -> bool {
        outside_battle("fixed_body");
        Default::default()
    }
    /// 0x854 (794db0): the slot's record is not to be pushed (+0x41e or +0xdce set).
    fn unpushable(&self, slot: u8) -> bool {
        outside_battle("unpushable");
        Default::default()
    }
    /// 0x840 MsChrSEfoot: the slot's footstep sounds (+0x40f).
    fn set_footsteps(&mut self, slot: u8, on: u8) {
        outside_battle("set_footsteps");
    }
    /// 0x3b4 (833d10): the place of element `element` of the character's body (its matrix times the element's);
    /// none while the battle bodies' element matrices are not computed.
    fn element_place(&self, handle: u32, element: u32) -> Option<[f32; 3]> {
        outside_battle("element_place");
        Default::default()
    }
    /// 0xd64 (63d940): a named parameter on the character's meshes, four floats (x, y, z, scale).
    fn set_bone_param(&mut self, handle: u32, name: &str, value: [f32; 4]) {
        let _ = (handle, name, value);
        outside_battle("set_bone_param");
    }
    /// A body hidden by its hide byte (+0x180) and put 100000 away on each axis, as 0297's stop writes them itself.
    fn put_away(&mut self, handle: u32) {
        let _ = handle;
        outside_battle("put_away");
    }
    /// The body's world matrix by the matrix of the last of its model parts that is shown (803360, 0x348).
    fn last_part_matrix(&self, handle: u32) -> Option<crate::chr::elements::Mat> {
        let _ = handle;
        outside_battle("last_part_matrix");
        None
    }
    /// 0x540 (7fcd10): the first body of the model numbered `model` (0 none).
    fn body_of_model(&self, model: u32) -> u32 {
        let _ = model;
        outside_battle("body_of_model");
        0
    }
    /// 0x53c (7fccc0): every body there is.
    fn model_bodies(&self) -> Vec<u32> {
        outside_battle("model_bodies");
        Vec::new()
    }
    /// 0x538 MsEffectCameraEnd(0).
    fn effect_cameras_end(&mut self) {
        outside_battle("effect_cameras_end");
    }
    /// 0xd5c (63d810): the character's materials swapped for those of an effect of the engine's ([`super::Surface`]).
    fn set_surface(&mut self, handle: u32, mode: u32) {
        let _ = (handle, mode);
        outside_battle("set_surface");
    }
    /// 0xdd4 (645450) for the running magic's texture of this page (format 0x13, no size asked), then 0xe28 (63d8e0):
    /// the texture put on the swapped materials' parameter `name`; not found: the parameter as it was.
    fn set_surface_texture(&mut self, handle: u32, magic: u32, name: &'static str, page: u32) {
        let _ = (handle, magic, name, page);
        outside_battle("set_surface_texture");
    }
    /// graphicCharacterReplaceSummonTexture (63d400): the running magic's texture of this page (format 0x13) over all of
    /// the body's own (63c0c0: TextureSampler of each material; not found: as it was), its texture animation's layers
    /// off (63dad0).
    fn replace_texture(&mut self, handle: u32, magic: u32, page: u32) {
        let _ = (handle, magic, page);
        outside_battle("replace_texture");
    }
    /// Ch_TextureAnimSetEnable (830d10): the body's texture animation (its face player) runs, or stands still.
    fn texture_animation(&mut self, handle: u32, on: bool) {
        let _ = (handle, on);
        outside_battle("texture_animation");
    }
    /// 0xd60 (63d870): every character's own materials back, the parameters set gone with the swapped ones.
    fn clear_bone_params(&mut self) {
        outside_battle("clear_bone_params");
    }
    /// Ch_ElemGetBaseMatrix (833b80): element `element`'s matrix in the body's model space (a listed element's
    /// translation × 1000, Ch_ElemGetMatrix); none past the last element or before the body's first batch.
    /// 803360: the body's PS2 mesh as it stands.
    fn standing_mesh(&self, handle: u32) -> Option<crate::chr::solid::Standing> {
        let _ = handle;
        outside_battle("standing_mesh");
        None
    }
    /// The same with the parts not shown (803220).
    fn whole_mesh(&self, handle: u32) -> Option<crate::chr::solid::Standing> {
        outside_battle("whole_mesh");
        let _ = handle;
        None
    }
    fn element_base(&self, handle: u32, element: u32) -> Option<crate::chr::elements::Mat> {
        outside_battle("element_base");
        Default::default()
    }
    /// 0x24 (833e30): an element's matrix in the model for the body's next batch, in place of its motion's (+0xc8, let
    /// go once used; its translation in thousandths, as the batch takes it).
    fn drive_element(&mut self, handle: u32, element: u32, m: &crate::chr::elements::Mat) {
        let _ = (handle, element, m);
        outside_battle("drive_element");
    }
    /// 0xe70 / 0xe98 (63a410, 63a610) of the body with its parts where its elements have them and nowhere else (0xd28 with
    /// the unit matrix): the least and greatest corners of its drawn model, or (`joints`) of the joints in it, in
    /// thousandths.
    fn drawn_reach(&self, handle: u32, joints: bool) -> Option<crate::chr::drawn_bounds::Reach> {
        let _ = (handle, joints);
        outside_battle("drawn_reach");
        None
    }
    /// 0xd28 (63c430): a drawn part of the body's this frame at `m` in the world.
    fn place_part(&mut self, handle: u32, part: usize, m: crate::chr::elements::Mat) {
        let _ = (handle, part, m);
        outside_battle("place_part");
    }
    /// 0x90c (833940): whether the steps of the body's motions are listened to; the numbers of those made since.
    fn listen_to_steps(&mut self, handle: u32, on: bool) {
        let _ = (handle, on);
        outside_battle("listen_to_steps");
    }
    fn steps_made(&mut self, handle: u32) -> Vec<u16> {
        let _ = handle;
        outside_battle("steps_made");
        Vec::new()
    }
    /// The targets of a Zanmato that cuts them (their count and handles at 0xe5c = 1133398): from then on the battle makes
    /// none of their motions (7a8c80).
    fn hold_cut(&mut self, slots: &[u8]) {
        let _ = slots;
        outside_battle("hold_cut");
    }
    /// 0xa7c (82b2c0): a body hidden as the scripts hide one (024b). (Model 0x108a in the battle 0x2370000 never hides:
    /// none of the effects that call this can reach it.)
    fn hide_as_scripts(&mut self, handle: u32, hide: bool) {
        let _ = (handle, hide);
        outside_battle("hide_as_scripts");
    }
    /// 0x4 (832760): the body's element matrices worked out again, now: a driven element is its motion's again.
    fn elements_again(&mut self, handle: u32) {
        let _ = handle;
        outside_battle("elements_again");
    }
    /// opus_chara_root_m_get (833f80): the body's world matrix (+0x1d0); none before its first batch.
    fn chr_root(&self, handle: u32) -> Option<crate::chr::elements::Mat> {
        outside_battle("chr_root");
        Default::default()
    }
    /// Ch_SetShadeColEffect (82b6e0): the body's shade effect colour (chr +0xbc.. and +0x334 / +0x340 / +0x34c).
    fn set_shade_effect(&mut self, handle: u32, rgb: [f32; 3]) {
        outside_battle("set_shade_effect");
    }
    /// 0x86c (7960d0): the record's byte its scripts read and set (0x701c, 0x701d; +0x420).
    fn set_scripts_byte(&mut self, slot: u8, v: u8) {
        let _ = (slot, v);
        outside_battle("set_scripts_byte");
    }
    /// 0x3f8 Ch_DisableBodyHit: whether the bodies push each other apart at this one.
    fn take_pushes(&mut self, handle: u32, on: bool) {
        let _ = (handle, on);
        outside_battle("take_pushes");
    }
    /// 0x3e4 (82b380): how fast a body's motions play (0x100: as they are).
    fn set_body_motion_speed(&mut self, handle: u32, speed: u16) {
        let _ = (handle, speed);
        outside_battle("set_body_motion_speed");
    }
    /// 0x350 (82b820): the body's shadow type (0 none).
    fn set_shadow_type(&mut self, handle: u32, v: u8) {
        let _ = (handle, v);
        outside_battle("set_shadow_type");
    }
    /// The body's origin matrix (Ch_SetOrgMatrix's, chr +0x10c) as the effect machine last read it; none: off.
    fn set_org(&mut self, handle: u32, m: Option<crate::chr::elements::Mat>) {
        outside_battle("set_org");
    }
    fn chr_org(&self, handle: u32) -> Option<crate::chr::elements::Mat> {
        outside_battle("chr_org");
        Default::default()
    }
    /// Ch_EnClip (82aa30): the body's clip flag (+0x194 bit 11).
    fn set_chr_clip(&mut self, handle: u32, on: bool) {
        outside_battle("set_chr_clip");
    }
    /// opus_rt_m_chara's scale: in a battle a record slot's (+0x3a0..), else the body's (chr +0x5c..).
    fn chr_scale(&self, handle: u32, slot: u8, in_battle: bool) -> [f32; 3] {
        outside_battle("chr_scale");
        Default::default()
    }
    /// opus_chara_rgba_set (80a560): the body's shade colour (Ch_SetShadeCol, cut so the largest is at most 1.3)
    /// and alpha (Ch_SetTransparent), at once.
    fn set_chr_rgba(&mut self, handle: u32, rgba: [f32; 4]) {
        outside_battle("set_chr_rgba");
    }
    /// Ch_ModelSetHide (82aea0): a part's hide bit (refused past the model's part count).
    fn set_part_hidden(&mut self, handle: u32, part: i32, hidden: i32) {
        outside_battle("set_part_hidden");
    }
    /// Ch_ModelSetAlpha (82ae30): a part's alpha; false past the model's part count ("VIRTUOS ERROR").
    fn set_part_alpha(&mut self, handle: u32, part: i32, alpha: f32) -> bool {
        outside_battle("set_part_alpha");
        Default::default()
    }
    /// Ch_DrawCalcShade (82eaf0) and Ch_DrawGetModelAlpha(0) (82eba0): the body's drawn shade and part 0's alpha
    /// times its transparency; none without a body, or with part 0's alpha never set.
    fn drawn_shade(&self, handle: u32) -> Option<([f32; 3], f32)> {
        outside_battle("drawn_shade");
        Default::default()
    }
    /// Ch_GetId: the body's model id.
    fn chr_model(&self, handle: u32) -> u32 {
        outside_battle("chr_model");
        Default::default()
    }
    /// Ch_GetNbElem (8303f0): the body's element count.
    fn element_count(&self, handle: u32) -> u32 {
        outside_battle("element_count");
        Default::default()
    }
    /// 833cf0: an element's parent (−1 none).
    fn element_parent(&self, handle: u32, element: u32) -> Option<i16> {
        outside_battle("element_parent");
        Default::default()
    }
    /// 82ad70: the body's radius base (its model block's +0x1c: the character data's info block +4).
    fn radius_base(&self, handle: u32) -> f32 {
        outside_battle("radius_base");
        Default::default()
    }
    /// Ch_GetDataScale (82ab60): the body's model size (its info block's +0x30).
    fn data_scale(&self, handle: u32) -> f32 {
        outside_battle("data_scale");
        Default::default()
    }
    /// Ch_OptposGetElement: option point `point`'s element and offset (x, y, z, 1).
    fn option_element(&self, handle: u32, point: u32) -> Option<(i32, [f32; 4])> {
        outside_battle("option_element");
        Default::default()
    }
    /// 0x9f0 (7b7e20) / 0x9ec MsEffectChrMotionIn: a party member steps out of the effect's way and back; 0x9f4
    /// (7b7e80) whether its motion script still runs (+0x432).
    fn step_out(&mut self, slot: u8) {
        outside_battle("step_out");
    }
    fn step_in(&mut self, slot: u8) {
        outside_battle("step_in");
    }
    fn motion_running(&self, slot: u8) -> bool {
        outside_battle("motion_running");
        Default::default()
    }
    /// 0x868 (796070): the slot's gravity mode (+0x34, its body's height mode +0x182); the old one.
    fn set_gravity(&mut self, slot: u8, mode: i32) -> i32 {
        outside_battle("set_gravity");
        Default::default()
    }
    /// 0x878 (7968e0): the slot's body's push weight (Ch_SetWeight): its record's (+0x4dc) for a mode above 0,
    /// 0 for 0, −1 below.
    fn set_weight(&mut self, slot: u8, mode: i32) {
        outside_battle("set_weight");
    }
    /// 0x9c4 (795da0): body hit part 2 of every record; 0x9c8 (788e90): every record's move flag (+0x412) and
    /// +0x404 cleared, the specular off, body hit part 2 off with a flag; 0x870 MsSetChrMoveFlag (+0x412).
    fn body_hit_all(&mut self, on: i32) {
        outside_battle("body_hit_all");
    }
    fn move_flags(&mut self, flag: u8) {
        outside_battle("move_flags");
    }
    fn set_move_flag(&mut self, slot: u8, flag: u8) {
        outside_battle("set_move_flag");
    }
    /// 0x490 (782ae0): the battle's centre (native 70a5's, else MsGetMapCenter).
    fn battle_centre(&self) -> [f32; 4] {
        outside_battle("battle_centre");
        Default::default()
    }
    /// 0x614 (7b7f50): a number the effect's camera scripts read (70c7; 16 of them, apart from the whole ones).
    fn set_camera_float(&mut self, i: u32, v: f32) {
        outside_battle("set_camera_float");
        let _ = (i, v);
    }
    /// 0x61c Sg_FilterAdd (82cc20): the screen's colour filter (mode 7) at `value`, 0 off.
    fn screen_filter(&mut self, rgb: [u8; 3], value: i16) {
        outside_battle("screen_filter");
        let _ = (rgb, value);
    }
    /// 0x60c / 0x604 with 1, 0x608 with 0 (82b3a0, 82b1e0, 82b240): a body of the effect's own takes no motion by how it
    /// moves and does not keep to the ground.
    fn stand_free(&mut self, handle: u32) {
        outside_battle("stand_free");
        let _ = handle;
    }
    /// 0x82c (7b7f30): word `i` of the effect camera's buffer (DAT 1136b18).
    fn set_camera_buf(&mut self, i: u32, v: i32) {
        outside_battle("set_camera_buf");
    }
    /// 0x864 (795eb0): the slot's facing turn (moves::turn).
    fn turn(&mut self, slot: u8, mode: u8, delay: u8, other: u8, frames: i32, slow: i32) {
        outside_battle("turn");
    }
    /// 0x67c (7a9a20): the motion the slot's character plays (its record's +0x3f0).
    fn motion_number(&self, slot: u8) -> u8 {
        outside_battle("motion_number");
        Default::default()
    }
    /// 0x610 (78ca20): the slot's damage motion.
    fn damage_motion(&mut self, slot: u8, motion: i32, flag: i32) {
        outside_battle("damage_motion");
    }
    /// 0x480 MsGetBattleList(kind).
    fn battle_list(&self, kind: u32) -> Vec<u8> {
        outside_battle("battle_list");
        Default::default()
    }
    /// 0x404 Ch_SetHideEffect(handle, hide): a body's effect-hide bit (a handle not in the battle's records).
    fn hide_effect(&mut self, handle: u32, hide: bool) {
        outside_battle("hide_effect");
    }
    /// 0xe68 (63c390) with 0: this frame the scene does not draw the body, only the effect's own draws of it do.
    fn drawn_by_effects(&mut self, handle: u32) {
        let _ = handle;
        outside_battle("drawn_by_effects");
    }
    /// Ch_EffectGetEffectLevel / Ch_EffectSetEffectLevel: a body's effect level (+0x408).
    fn chr_effect_level(&self, handle: u32) -> u32 {
        outside_battle("chr_effect_level");
        Default::default()
    }
    /// 0xb14 pppFpIDon / 0xb10 pppFpIDoff: the map's effects of this id run again from their start / drain.
    fn map_effects_on(&mut self, id: i32) {
        outside_battle("map_effects_on");
    }
    fn map_effects_off(&mut self, id: i32) {
        outside_battle("map_effects_off");
    }
    /// 0x9ac pppFpIDdispOff: the map's effects of this id are not drawn.
    fn hide_map_effects(&mut self, id: i32) {
        outside_battle("hide_map_effects");
    }
    fn set_chr_effect_level(&mut self, handle: u32, level: u32) {
        outside_battle("set_chr_effect_level");
    }
    /// MsGetChrMotionSignal(slot): the motion signals the record's scripts sent (+0x39c).
    fn motion_signals(&self, slot: u8) -> u32 {
        outside_battle("motion_signals");
        Default::default()
    }
    /// Ch_GetWaitMotion(handle): the body plays a motion a script set (+0x736).
    fn wait_motion(&self, handle: u32) -> i32 {
        outside_battle("wait_motion");
        Default::default()
    }
    /// 7878a0: 0 while the slot's body plays a motion a script set (its speed set, no motion starting), else −1.
    fn wait_motion_check(&mut self, slot: u8) -> i32 {
        outside_battle("wait_motion_check");
        Default::default()
    }
    /// MsGetSummonerNum(slot): the record's summoner (+0x6d1).
    fn summoner(&self, slot: u8) -> u8 {
        outside_battle("summoner");
        Default::default()
    }
    /// Sg_EnableDrawMap / Chr / Menu / Gui together.
    fn enable_draw(&mut self, on: bool) {
        outside_battle("enable_draw");
    }
    /// 0x4c (82ad90): the body's thickness (its model block's +0x20).
    fn chr_thickness(&self, handle: u32) -> f32 {
        outside_battle("chr_thickness");
        let _ = handle;
        0.0
    }
    /// 0x5b0 MsGetChrHeight(handle): the body's model height (+0x4f0).
    fn chr_model_height(&self, handle: u32) -> f32 {
        outside_battle("chr_model_height");
        let _ = handle;
        0.0
    }
    /// MsSetChrHeight(slot): the body's height (its model's +0x4f0 × the record's y scale +0x3a4); 0 without one.
    fn chr_height(&self, slot: u8) -> f32 {
        outside_battle("chr_height");
        Default::default()
    }
    /// MsVectorLen(slot): the body's width (+0x4e4 × the record's z scale +0x3a8); 0 without one.
    fn chr_width(&self, slot: u8) -> f32 {
        outside_battle("chr_width");
        Default::default()
    }
    /// AtelSetEffectFlag / AtelGetEffectFlag: the engine's event bits ([1326b70]).
    fn set_event_bit(&mut self, bit: u8) {
        outside_battle("set_event_bit");
    }
    fn event_bit(&self, bit: u8) -> bool {
        outside_battle("event_bit");
        Default::default()
    }
    /// 795a60: the record's +0x3f4 byte (its motion ended); 0 for a slot not in the battle.
    fn motion_done(&self, slot: u8) -> u8 {
        outside_battle("motion_done");
        Default::default()
    }
    /// 788b20: the battle's DAT 112c9d6 switch.
    fn set_hold_switch(&mut self, on: bool) {
        outside_battle("set_hold_switch");
    }
    /// btl_get_chr(slot)[at]: a byte of the slot's battle record (0 for a slot not in the battle).
    fn record_u8(&self, slot: u8, at: usize) -> u8 {
        outside_battle("record_u8");
        Default::default()
    }
    /// 787be0: the effect number the battle read last (DAT 112c8e8).
    fn effect_number(&self) -> u32 {
        outside_battle("effect_number");
        Default::default()
    }
    /// MsGetDamageResult(attacker, target): the result code of the next hit, and how many buffers still hold hits.
    fn damage_result(&self, attacker: u8, target: u8) -> (i32, u32) {
        outside_battle("damage_result");
        Default::default()
    }
    /// Ch_SetMotionSpeed(handle, v): the body's +0x750.
    fn set_chr_motion_speed(&mut self, handle: u32, v: u16) {
        outside_battle("set_chr_motion_speed");
    }
    /// 83d7e0: the body's effect index (mode 2 bodies: 8 | not +0x194 bit 29; else the engine's character ID effect
    /// byte of its table, +0x828 bits 9..10, in the current set).
    fn chr_effect_index(&self, handle: u32) -> u32 {
        outside_battle("chr_effect_index");
        Default::default()
    }
    /// MsSetBtlPosReset(slot, f): the slot's body faces `f` and heads that way.
    fn face(&mut self, slot: u8, f: f32) {
        outside_battle("face");
    }
    /// 7ab540: a timed move of the slot (kind, other, start, frames, speed-up / slow-down 128ths, short, extra,
    /// lower, rise).
    #[allow(clippy::too_many_arguments)]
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
        outside_battle("timed_move");
    }
    /// msMoveReset (7aaff0 on the record): +0x415 and +0x417 cleared.
    fn move_reset(&mut self, slot: u8) {
        outside_battle("move_reset");
    }
    /// MsGetChrBtlPosHeight: the record's battle height (+0x534) when it keeps one, else 0.
    fn home_height(&self, slot: u8) -> f32 {
        outside_battle("home_height");
        Default::default()
    }
    /// A byte of the body's character record (Ch_GetFieldMode +0x185, 82abd0 +0x180, ...); 0 without one.
    fn chr_u8(&self, handle: u32, at: u32) -> u8 {
        outside_battle("chr_u8");
        Default::default()
    }
    /// 834000: the body's step: its previous place (+0x1c) less its place (+0xc).
    fn chr_step(&self, handle: u32) -> [f32; 3] {
        outside_battle("chr_step");
        Default::default()
    }
    /// 835600 (0x74): a body's centre (+0x694, its shadow's: between its points 1, 7 and 8; four floats).
    fn chr_centre(&self, handle: u32) -> [f32; 4] {
        outside_battle("chr_centre");
        Default::default()
    }
    /// Sg_GetSuimen: the water surface's height (DAT 013009d8).
    fn water_height(&self) -> f32 {
        outside_battle("water_height");
        Default::default()
    }
    /// 7948a0: the record's battle facing (+0x514 by its +0x511).
    fn battle_facing(&self, slot: u8) -> f32 {
        outside_battle("battle_facing");
        Default::default()
    }
    /// 0x0 Ch_Allocate(model) with 0x68 (its motion group) and 0x28 Ch_EnClip(·, 0): a body of the effect's own
    /// (Blitz Ace's ball); its handle (0: none).
    fn effect_body(&mut self, model: u16) -> u32 {
        outside_battle("effect_body");
        let _ = model;
        0
    }
    /// 0x9e0 chr_attach(child, parent, key): a body hung on another's option point `key` (parent 0: on nothing).
    fn chr_attach(&mut self, child: u32, parent: u32, key: u32) {
        outside_battle("chr_attach");
        let _ = (child, parent, key);
    }
    /// 0x9cc (7b7d00): Blitz Ace's partner: of party slots 0–6 in the battle's party (+0x590 bit 1), joined, not
    /// out (+0xdcc, +0xdce), with the formation not special or slot 6, the one with the most affection (save
    /// +0x2c + slot · 4); −1 none.
    fn blitz_partner(&self) -> i32 {
        outside_battle("blitz_partner");
        -1
    }
    /// 0xa18 MsGetWakkaLimitReel: the reels the slot's command plays (0–3).
    fn reel_kind(&self, slot: u8) -> i32 {
        outside_battle("reel_kind");
        let _ = slot;
        0
    }
    /// 0xa14 (7b1910): re-command `n`'s hits, result and targets.
    fn reel_read(&mut self, slot: u8, n: usize) -> (u8, u8, Vec<u8>) {
        outside_battle("reel_read");
        let _ = (slot, n);
        (0, 0, Vec::new())
    }
    /// 0xca0 MsSetReelResult: the stopped symbols (three per group), the time left and the total.
    fn reel_result(&mut self, slot: u8, symbols: [[u8; 3]; 4], left: f32, total: f32) {
        outside_battle("reel_result");
        let _ = (slot, symbols, left, total);
    }
    /// The reel window's calls (0xa20–0xa58 but 0xa28 / 0xa2c / 0xa30 / 0xa34).
    fn reel_call(&mut self, call: crate::battle::limit_windows::ReelCall) {
        outside_battle("reel_call");
        let _ = call;
    }
    /// 0xa2c (897780): the reels' time left; 0xa30 (8977c0): "bwakk" played (shown); 0xa34 (8977e0): "bgood"
    /// played.
    fn reel_time_left(&self) -> f32 {
        outside_battle("reel_time_left");
        0.0
    }
    fn reel_window_ready(&self) -> bool {
        outside_battle("reel_window_ready");
        false
    }
    fn reel_good_done(&self) -> bool {
        outside_battle("reel_good_done");
        false
    }
    /// 0x5cc Sg_SetFocus(channel, value).
    fn set_focus(&mut self, channel: usize, value: i32) {
        outside_battle("set_focus");
        let _ = (channel, value);
    }
    /// Sg_EnFocus (82cb60): the scene's focus switched; what it was.
    fn switch_focus(&mut self, on: bool) -> bool {
        outside_battle("switch_focus");
        let _ = on;
        false
    }
    /// The own ET data of a model's character file.
    fn model_effect_data(&mut self, model: u16) -> Option<std::sync::Arc<Vec<u8>>> {
        outside_battle("model_effect_data");
        let _ = model;
        None
    }
    /// 0xa1c MsRestartMagicCamera(slot): the magic camera's entry 0x88 asked for again.
    fn restart_magic_camera(&mut self, slot: u8) {
        outside_battle("restart_magic_camera");
        let _ = slot;
    }
    /// 0xa04 (7abba0): the model of the slot's weapon (the save's party record's weapon, 7abbd0's +0xc).
    fn weapon_model(&self, slot: u8) -> u16 {
        outside_battle("weapon_model");
        let _ = slot;
        0
    }
    /// The UI's 2D draws (0xcb4 / 0xcb8 the scissor, 0xcb0 a rectangle, 0xa28 the reel window's draw), kept for
    /// the screen's draw.
    fn ui_draw(&mut self, c: crate::ui2d::UiCommand) {
        outside_battle("ui_draw");
        let _ = c;
    }
    /// 0x4ec op_zbuf_clear(value): the effects' depth clear; the depth when its render data draws this call
    /// (crate::battle::effects::depth_clear). `in_entry`: called inside the effect's run or draw entry.
    fn depth_clear(&mut self, value: i32, in_entry: bool) -> Option<f32> {
        outside_battle("depth_clear");
        let _ = (value, in_entry);
        None
    }
    /// 0x45c (887d00): the variant of the summonings the battle plays.
    fn summon_variant(&self) -> i32 {
        outside_battle("summon_variant");
        Default::default()
    }
    /// The slot's status counter that doubles the wait for its turn (its record's +0x614) at nothing.
    fn clear_doubled_wait(&mut self, slot: u8) {
        outside_battle("clear_doubled_wait");
        let _ = slot;
    }
    /// 0x5c0 MsGetTargetLinkList(slot): the attacker's targets, then the bodies linked to them (7b7440) in slot
    /// order.
    fn target_link_list(&mut self, slot: u8) -> Vec<u8> {
        outside_battle("target_link_list");
        let _ = slot;
        Vec::new()
    }
    /// 0x5d8 (897dc0) / 0x5dc (898bd0) / 0x5d4 (897770) / 0x5d0 (890ec0): the Libra window reset, opened on a
    /// target, its state, closed by the effect.
    /// 0x5c4 (78f950): the record's second status word (+0x616; bit 0 Scanned).
    fn status_word_b(&self, slot: u8) -> u16 {
        outside_battle("status_word_b");
        let _ = slot;
        0
    }
    fn libra_reset(&mut self) {
        outside_battle("libra_reset");
    }
    fn libra_open(&mut self, target: u8) {
        outside_battle("libra_open");
        let _ = target;
    }
    fn libra_state(&self) -> u16 {
        outside_battle("libra_state");
        0
    }
    fn libra_close(&mut self) {
        outside_battle("libra_close");
    }
    /// The context's +0xbf0: the main loop's frame count ([23cbbf0]).
    fn loop_count(&self) -> u32 {
        outside_battle("loop_count");
        0
    }
    /// 0x4c0 (888e80): pad `pad`'s buttons newly down (the controller history's +6; 0x20 circle).
    fn pad_pressed(&self, pad: usize) -> u16 {
        outside_battle("pad_pressed");
        let _ = pad;
        0
    }
    /// 0x600 Ch_Dispose: an effect's own body given back.
    fn free_effect_body(&mut self, handle: u32) {
        outside_battle("free_effect_body");
        let _ = handle;
    }
    /// 7821e0: the formation's special flag (DAT 112c9ce).
    fn formation_special(&self) -> bool {
        outside_battle("formation_special");
        Default::default()
    }
    /// 0xae8 (784ff0): the character's ply_rom record says it is an aeon (+0x10 bit 2).
    fn aeon(&self, slot: u8) -> bool {
        let _ = slot;
        outside_battle("aeon");
        Default::default()
    }
    /// 787c10: the record's +0xdda (a target the command chose).
    fn chosen(&self, slot: u8) -> bool {
        outside_battle("chosen");
        Default::default()
    }
}

/// One task: its kind (the pass that runs it), its job (the driver's), and the count it keeps (+0x14).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Task<J> {
    pub kind: u8,
    pub job: J,
    pub count: i32,
}

/// The task list (a pool of 0x100).
#[derive(Debug, Clone, PartialEq)]
pub struct Tasks<J> {
    pub list: Vec<Task<J>>,
}

impl<J> Default for Tasks<J> {
    fn default() -> Self {
        Tasks { list: Vec::new() }
    }
}

/// What a task's job asks of the list after it ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskEnd {
    Keep,
    Free,
}

impl<J: Copy> Tasks<J> {
    const POOL: usize = 0x100;

    /// A new task at the end of the list (none when the pool is used up).
    pub fn add(&mut self, kind: u8, job: J) -> Option<usize> {
        if self.list.len() >= Self::POOL {
            log::error!("effect: the task pool (0x100) is used up");
            return None;
        }
        self.list.push(Task { kind, job, count: 0 });
        Some(self.list.len() - 1)
    }

    /// Run the tasks of `kind` in order with `f` (it may change the task, free it, or add tasks); how many ran.
    pub fn run<S>(
        &mut self,
        kind: u8,
        state: &mut S,
        mut f: impl FnMut(&mut S, &mut Tasks<J>, usize) -> TaskEnd,
    ) -> u32 {
        let mut ran = 0;
        let mut i = 0;
        while i < self.list.len() {
            if self.list[i].kind == kind {
                ran += 1;
                if f(state, self, i) == TaskEnd::Free {
                    self.list.remove(i);
                    continue;
                }
            }
            i += 1;
        }
        ran
    }
}

/// A part in the part list: the particle part and how the driver places and times it.
#[derive(Debug, Clone, PartialEq)]
pub struct SdkPart<C> {
    /// Where the part lies in the driver's data (what scripts name it by; 0 when none needs it).
    pub addr: u32,
    pub part: Part,
    /// +0x80: the matrix placement mode 2 uses as it is.
    pub matrix: Mat,
    /// +0xc0 / +0xc4 / +0xc8: the turns about X, Y and Z.
    pub turn: [f32; 3],
    /// +0xd0: the place added to the turned origin; +0xe0: the point the turns move.
    pub offset: [f32; 4],
    pub origin: [f32; 4],
    /// +0xf0: the colour the driver hands the programs.
    pub colour: [f32; 4],
    /// +0x100 / +0x11c: the callback run on one frame; +0x104: the callback run every frame.
    pub at_frame: Option<C>,
    pub callback_frame: i32,
    pub each_frame: Option<C>,
    /// +0x108: the file's own draw for one of the part's programs.
    pub draw_hook: Option<super::DrawHook>,
    /// +0x10c: the callback run on every object of the definitions from the one index to the other after each step
    /// (pppCallUsrFunc 716710 with the file's function table).
    pub object_call: Option<([u8; 2], C)>,
    /// +0x110: the sound sequence that follows the part.
    pub sounds: Option<usize>,
    /// +0x114 frames before it starts, +0x118 frames run, +0x120 the driver's value.
    pub delay: i32,
    pub frames: i32,
    pub value: u32,
    /// +0x124: 0x8000 live, 1 held, 0x4000 stopping; +0x126 the placement mode (1: one turn by the three
    /// angles, 2: the matrix, else Z, X then Y).
    pub flags: u16,
    pub mode: u8,
}

impl<C> SdkPart<C> {
    /// The part's set-up as the toolkit's part reset leaves it (10002030): live, no callbacks, nothing turned,
    /// the offset and origin at the zero point (w 1), the colour 1.0 each.
    pub fn new(part: Part, callback_frame: i32, at_frame: Option<C>) -> SdkPart<C> {
        SdkPart {
            addr: 0,
            part,
            matrix: IDENTITY,
            turn: [0.0; 3],
            offset: [0.0, 0.0, 0.0, 1.0],
            origin: [0.0, 0.0, 0.0, 1.0],
            colour: [1.0; 4],
            at_frame,
            callback_frame,
            each_frame: None,
            draw_hook: None,
            object_call: None,
            sounds: None,
            delay: 0,
            frames: 0,
            value: 0,
            flags: 0x8000,
            mode: 0,
        }
    }
}

/// A sound sequence: the place its sounds follow, the sounds playing, the effect file and the event list, the
/// next event, the wait, and the flags (0x8000 ended, 0x4000 ended with nothing playing).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoundSeq {
    pub place: [f32; 4],
    pub playing: Vec<u32>,
    pub file: u32,
    pub events: u32,
    pub at: u32,
    pub wait: i32,
    pub flags: u16,
}

/// The attacker and its targets as the driver keeps them (10001750 / 10001a90): the slots, their handles, and
/// per target the hits it takes (MsGetDamageInfo; the per-target sums 79aa50 gives are kept by the files but
/// never read, so they are not taken).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Targets {
    pub attacker: u8,
    /// The attacker is an event actor's body (a toolkit event effect's), not a battle slot.
    pub actor: bool,
    pub attacker_handle: u32,
    pub slots: Vec<u8>,
    pub handles: [u32; 0x20],
    /// The effect's own bodies a file adds to the list (Blitz Ace's 100019f0: the ball at 0x20, the partner's
    /// model at 0x21; their handles at 102f8024 + slot · 4 past the slots').
    pub own: Vec<(u8, u32)>,
    pub hits: Vec<[i32; 4]>,
    pub total_hits: i32,
}

impl Targets {
    /// The set-up from the effect's id (its low byte is the attacker's slot).
    pub fn read(api: &mut dyn EffectApi, id: u32) -> Targets {
        let attacker = id as u8;
        let mut t = Targets { attacker, attacker_handle: api.chr_handle(attacker), ..Targets::default() };
        t.slots = api.target_list(attacker);
        for &s in &t.slots {
            if let Some(h) = t.handles.get_mut(usize::from(s)) {
                *h = api.chr_handle(s);
            }
            let info = api.damage_info(attacker, s);
            t.total_hits += info[0];
            t.hits.push(info);
        }
        t
    }

    /// The handle of target `i` (`i` = −1: the attacker's).
    pub fn handle(&self, i: i32) -> u32 {
        if i == -1 {
            return self.attacker_handle;
        }
        let s = self.slots.get(i as usize).copied().unwrap_or(0xff);
        if let Some(&(_, h)) = self.own.iter().find(|&&(o, _)| o == s) {
            return h;
        }
        self.handles.get(usize::from(s)).copied().unwrap_or(0)
    }

    /// An effect's own body added to the list as `slot` (the count up by one), taking no hits.
    pub fn add_own(&mut self, slot: u8, handle: u32) {
        self.slots.push(slot);
        self.hits.push([0; 4]);
        self.own.retain(|&(o, _)| o != slot);
        self.own.push((slot, handle));
    }
}

/// The SDK state an effect driver built on the toolkit keeps: its tasks, parts (an arena; `order` is the part
/// list), sound sequences and targets.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame<J, C> {
    pub tasks: Tasks<J>,
    pub parts: Vec<SdkPart<C>>,
    pub order: Vec<usize>,
    pub sounds: Vec<SoundSeq>,
    pub targets: Targets,
    /// The object an object callback runs on ([`SdkPart::object_call`]).
    pub object: u32,
}

impl<J, C> Default for Frame<J, C> {
    fn default() -> Self {
        Frame {
            tasks: Tasks::default(),
            parts: Vec::new(),
            order: Vec::new(),
            sounds: Vec::new(),
            targets: Targets::default(),
            object: 0,
        }
    }
}

/// The part list's node pool.
const PART_NODES: usize = 0x3ff;

impl<J, C> Frame<J, C> {
    /// Put part `i` at the end of the part list (10002140's tail; dropped when the node pool is used up).
    pub fn list_part(&mut self, i: usize) {
        if self.order.len() >= PART_NODES {
            log::error!("effect: the part list's node pool (0x3ff) is used up");
            return;
        }
        self.order.push(i);
    }
}

impl Effect {
    /// Start part record `index` of the particle group's list (0xeb4 on the group's +0x10, then the part start
    /// with the step 0x1000 a frame) as a toolkit part (10002140 / 10001c00): placed at the zero point (w 1),
    /// unturned, scaled by `scale` on all four.
    pub fn start_sdk_part<C>(
        &mut self,
        h: &mut Host,
        index: u32,
        scale: f32,
        callback_frame: i32,
        at_frame: Option<C>,
    ) -> SdkPart<C> {
        let group = self.group;
        let mut part = Part::default();
        self.run_part(h, false, &mut part, |r, part| {
            let list = r.m.u32(group + 0x10);
            let record = r.m.u32(list + index * 4);
            *part = Part::start(r, 0x1000, record);
        });
        part.place = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, scale, scale, scale, scale];
        SdkPart::new(part, callback_frame, at_frame)
    }

    /// A part taken out of the part list when it is in it (10003a70) and freed (0xb24), no longer live. False
    /// when it was not listed.
    pub fn free_sdk_part<J, C>(&mut self, f: &mut Frame<J, C>, h: &mut Host, i: usize) -> bool {
        let Some(k) = f.order.iter().position(|&x| x == i) else { return false };
        f.order.remove(k);
        let mut part = f.parts[i].part;
        self.run_part(h, false, &mut part, |r, part| part.free(r));
        f.parts[i].part = part;
        f.parts[i].flags &= 0x7fff;
        true
    }

    /// The parts task's step (10002230 / 10001cf0): every live part not held, once its delay has run out, runs
    /// its every-frame callback, then (on its callback frame) its one-frame callback; is placed (the frame from
    /// its placement mode, its rows scaled by the part's scale, at its offset plus its turned origin; the camera
    /// and the view: world · frame), stepped with the effect's own flag up (a finished or stopping part is freed
    /// and leaves the list), its sound sequence moved to its place and stepped, and its frame count goes on.
    /// True when no live part was in the list. `callback` runs a part's callback (the driver's).
    pub fn update_sdk_parts<J, C: Copy>(
        &mut self,
        f: &mut Frame<J, C>,
        h: &mut Host,
        mut callback: impl FnMut(&mut Effect, &mut Frame<J, C>, &mut Host, usize, C),
    ) -> bool {
        self.world = h.view;
        let mut live = 0;
        let mut k = 0;
        while k < f.order.len() {
            let i = f.order[k];
            if f.parts[i].flags & 0x8000 == 0 {
                k += 1;
                continue;
            }
            live += 1;
            if f.parts[i].flags & 1 != 0 {
                k += 1;
                continue;
            }
            if f.parts[i].delay != 0 {
                f.parts[i].delay -= 1;
                k += 1;
                continue;
            }
            if let Some(c) = f.parts[i].each_frame {
                callback(self, f, h, i, c);
            }
            if let Some(c) = f.parts[i].at_frame
                && f.parts[i].callback_frame == f.parts[i].frames
            {
                callback(self, f, h, i, c);
            }
            let p = &f.parts[i];
            let mut m: Mat = match p.mode {
                1 => {
                    log::error!(
                        "GAP: effect {}: placement mode 1 (FFXSamp0RotMatrix) is not ported",
                        self.magic
                    );
                    IDENTITY
                }
                2 => {
                    let mut m = p.matrix;
                    m[12..16].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
                    m
                }
                _ => rot_y(&rot_x(&rot_z(&IDENTITY, p.turn[2]), p.turn[0]), p.turn[1]),
            };
            let at = apply4(&m, p.origin);
            for (row, s) in [(0usize, 8usize), (4, 9), (8, 10)] {
                for c in 0..3 {
                    m[row + c] *= p.part.place[s];
                }
            }
            let place = [p.offset[0] + at[0], p.offset[1] + at[1], p.offset[2] + at[2], m[15]];
            m[12] = place[0];
            m[13] = place[1];
            m[14] = place[2];
            // (Kept by the engine until another part brings its own.)
            if p.draw_hook.is_some() {
                self.draw_hook = p.draw_hook;
            }
            let mut part = p.part;
            part.place[0] = place[0];
            part.place[1] = place[1];
            part.place[2] = place[2];
            self.frame = m;
            self.camera = mul(&self.world, &self.frame);
            self.view = self.camera;
            let stopping = f.parts[i].flags & 0x4000 != 0;
            let done = if stopping {
                f.parts[i].flags &= !0x4000;
                true
            } else {
                let done = self.run_part(h, true, &mut part, |r, part| part.update(r, 0x30));
                if !done && let Some(([first, last], c)) = f.parts[i].object_call {
                    // 716710: the part's objects, each by its definition's index (the next read before the call).
                    f.parts[i].part = part;
                    let mut next = part.objects;
                    while next != 0 {
                        let object = next;
                        next = self.space.u32(object);
                        if (first..=last).contains(&self.space.u8(self.space.u32(object + 8) + 0xe)) {
                            f.object = object;
                            callback(self, f, h, i, c);
                        }
                    }
                }
                done
            };
            let mut removed = false;
            if done {
                self.run_part(h, false, &mut part, |r, part| part.free(r));
                f.parts[i].flags &= 0x7fff;
                f.order.remove(k);
                removed = true;
            }
            f.parts[i].part = part;
            if let Some(s) = f.parts[i].sounds {
                f.sounds[s].place = [place[0], place[1], place[2], place[3]];
                self.step_sounds(&mut f.sounds[s], h);
            }
            f.parts[i].frames += 1;
            if !removed {
                k += 1;
            }
        }
        live == 0
    }

    /// A sound sequence's frame (100018d0): its wait counts down; every sound playing follows its place until
    /// it stops; with the wait over, events run until a wait or the end.
    pub fn step_sounds(&mut self, s: &mut SoundSeq, h: &mut Host) {
        let Some(api) = h.api.as_deref_mut() else { return };
        if s.wait > 0 {
            s.wait -= 1;
        }
        let mut n = 0;
        while n < s.playing.len() {
            let ev = s.playing[n];
            let record = relocate::oef2_get(&self.space, s.file, 6, self.space.u32(ev + 4));
            let record = EffectSound::of(&self.space, record);
            if !api.sound_move(record, s.place, i32::from(self.space.u16(ev + 0xa) as i16)) {
                s.playing.remove(n);
            } else {
                n += 1;
            }
        }
        if s.wait == 0 {
            loop {
                let ev = s.events + s.at * 0xc;
                s.at += 1;
                let record = |e: &Effect| {
                    EffectSound::of(&e.space, relocate::oef2_get(&e.space, s.file, 6, e.space.u32(ev + 4)))
                };
                let a = i32::from(self.space.u16(ev + 8) as i16);
                let b = i32::from(self.space.u16(ev + 0xa) as i16);
                match self.space.u32(ev) {
                    0 => api.sound_on(record(self), a, b),
                    // (Where the part is now; it does not follow it.)
                    1 => api.sound_play(record(self), s.place, b),
                    2 => {
                        s.playing.push(ev);
                        api.sound_play(record(self), s.place, b);
                    }
                    3 => {
                        s.wait = self.space.u32(ev + 4) as i32;
                        break;
                    }
                    5 => {
                        s.at -= 1;
                        s.flags |= 0x8000;
                        break;
                    }
                    _ => {}
                }
            }
        }
        if s.flags & 0x8000 != 0 && s.playing.is_empty() {
            s.flags |= 0x4000;
        }
    }

    /// A float of the effect file's read-only data or data.
    pub fn file_f32(&self, at: u32) -> f32 {
        self.space.f32(at)
    }
}
