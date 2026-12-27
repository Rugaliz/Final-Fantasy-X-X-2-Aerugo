//! The battle's bodies: each record's character object (MsBtlChrRegist) with its model's motion lists and a
//! motion player on the character engine's motion groups, the motion scripts the records run (7ab360), the
//! read processes that start them (MsBtlReadPlayerProcess, MsBtlReadMonsterProcess), the motion natives (7007,
//! 7008, 7016) and the frame step that fires the motions' events (Ch_MotEvent: event 5 is the motion signal).
//!
//! The motion of a number comes from the model's chr data (+4): its lists 5–8 by the record's motion set (DAT
//! c49784 = 5, 6, 7, 8), each a motion id by number, else list 5's first. The battle model (+8) gives the motion
//! file, `resident<set>.mgrp`.

use std::sync::Arc;

use super::Battle;
use super::records::{self as r, Fields};
use super::scripts::{self, BattleScripts, Target};
use crate::field::motion_engine::{Groups, Player, Relation};
use crate::field::rng_streams::RngStreams;

/// What a model's chr data gives the battle: its joints, its motion lists 5–8 and its joint relations.
#[derive(Debug, Clone, Default)]
pub struct ModelData {
    /// The model block values a new character record takes.
    pub block: crate::chr::Block,
    pub joints: usize,
    /// The motion table's nine lists (block +0x6c), by list.
    pub lists: Option<Vec<Vec<u32>>>,
    pub relations: Vec<Arc<Relation>>,
    /// The model's own ET data (the block's +0x124), none without one.
    pub effect: Option<Arc<Vec<u8>>>,
    /// The model's part count (its header +6: the parts Ch_ModelSetAlpha addresses) and each part's bone (its part
    /// record's first u16: what 830500 reads through the character's part table +0x1bc).
    pub parts: usize,
    pub part_bones: Vec<u16>,
    /// The model's option points (Ch_OptposGetElement: each key's element and offset).
    pub optpos: Option<Arc<crate::field::OptPos>>,
}

/// A record's character object.
#[derive(Debug, Clone)]
pub struct Body {
    pub model: u16,
    /// The character engine's record (Ch_Allocate): its place and facing.
    pub chr: crate::chr::Chr,
    pub data: ModelData,
    pub player: Player,
    /// The element values the batch keeps (with the model they came from) and its last frame: the element and
    /// world matrices and the option points.
    pub joints: Option<(u16, Vec<crate::chr::elements::Joint>)>,
    pub frame: Option<crate::field::ChrFrame>,
    /// The origin matrix an effect object gives the body (Ch_SetOrgMatrix), as last read: its world matrix.
    pub org: Option<crate::chr::elements::Mat>,
    /// The values an effect gave its materials' parameters, and the effect it put on them (see [`crate::ppp::Surface`]).
    pub bone_params: Vec<(String, [f32; 4])>,
    pub surface: Option<crate::ppp::Surface>,
    /// The texture animation stands still (flag 0x100 of +0x198 off: 830d10).
    pub texture_animation_off: bool,
    /// The parts' alphas Ch_ModelSetAlpha set (the part table's +0x14), by part; none: as the model left it.
    pub part_alpha: Vec<Option<f32>>,
    /// The elements an effect drives in the next batch, with their matrices in the model (0x24).
    pub driven: Vec<(usize, crate::chr::elements::Mat)>,
    /// The parts Ch_ModelSetHide hid (the part table's +0x18 bit 0), by part.
    pub part_hidden: Vec<bool>,
    /// Its cloth (none: its model has none) and what the last frame of it gave the draw.
    pub cloth: Option<crate::chr::cloth::ClothState>,
    pub cloth_draw: Option<std::sync::Arc<crate::chr::cloth::ClothDraw>>,
    /// Ch_ClothReset was asked for: the cloth starts over from the mesh before its next frame.
    pub cloth_reset: bool,
    /// What it takes from the effects' point lights.
    pub point_light: crate::field::point_lights::BodyLight,
    /// Its face player (its model's face data) and the face layers it reports to (as the field's actors').
    pub face: Option<crate::field::face::Face>,
    pub face_layers: Vec<crate::field::face::FaceLayer>,
    /// Its model's face sprites the layers take their textures from, and whether the batch has looked its model's
    /// face data up yet (Ch_Allocate's chr_texanim_set: the original has its slot from the start).
    pub face_sprites: Option<Arc<crate::field::face::CharFace>>,
    pub face_known: bool,
    /// Its texture animation timer (Ch_TextureSetAnimTimer through 83d070: the face holds' drop a tick), when
    /// set.
    pub anim_timer: Option<u8>,
    /// op_chara_hsv_make (0x574): its meshes draw with HSVPass, and the hsv_scale the effect last set (0x570).
    pub hsv_pass: bool,
    /// Hidden from the scene's own draw this frame (0xe68 = 63c390 with 0): only what the effects ask for shows it.
    pub by_effects: bool,
    /// Its drawn parts an effect places itself this frame (0xd28 = 63c430), with their matrices in the world.
    pub placed_parts: Vec<(usize, crate::chr::elements::Mat)>,
    /// The steps its motions made since they were last asked after (chr +0x7f8, set by 0x90c: called with each motion
    /// event of kind 2, with its number); none: nobody asks.
    pub steps: Option<Vec<u16>>,
    pub hsv_scale: Option<[f32; 4]>,
    /// Its materials' vertex colours as an effect last set them (0xcc8); none: the model's own.
    pub vertex_colours: Option<crate::ppp::party_skills::VertexColours>,
}

/// The first key of a battle's bodies among the frame's drawn bodies (above every field worker): a slot's is this
/// plus the slot.
pub const BODY_KEYS: usize = 0x1_0000;

/// The battle's bodies (one per record slot) and the character engine's motion groups they play from.
#[derive(Debug, Clone, Default)]
pub struct Bodies {
    pub slots: Vec<Option<Body>>,
    /// A record whose body is another record's (a weapon with a full record of its own: the record, the weapon's
    /// record).
    pub aliases: Vec<(usize, usize)>,
    pub groups: Groups,
    /// The motion speed table (DAT 112a954, MsSetMotBinAddress) is missing: reported once.
    speed_table_reported: bool,
    /// MsBtlChrFree's releases not ported, reported.
    free_release_reported: bool,
}

impl Bodies {
    /// The slot the body of record `slot` is kept at.
    pub fn slot_of(&self, slot: usize) -> usize {
        self.aliases.iter().find(|&&(from, _)| from == slot).map_or(slot, |&(_, to)| to)
    }

    pub fn get(&self, slot: usize) -> Option<&Body> {
        self.slots.get(self.slot_of(slot)).and_then(Option::as_ref)
    }

    pub fn get_mut(&mut self, slot: usize) -> Option<&mut Body> {
        let slot = self.slot_of(slot);
        self.slots.get_mut(slot).and_then(Option::as_mut)
    }
}

/// msSetChrBodyHit: part `part` (< 4) of the record's body hit set to `on` (unchanged when negative); the body
/// hit is on (+0x2d) only with all four parts on, and the body takes it (Ch_DisableBodyHit: +0x194 bit 0x100
/// while off: the collision push leaves it out).
pub fn set_body_hit(b: &mut Battle, slot: usize, part: usize, on: i32) {
    if slot >= r::SLOTS {
        return;
    }
    let rec = b.records.get_mut(slot);
    if on >= 0 && part < 4 {
        rec.set_u8(0x2e + part, on as u8);
    }
    let all = (0..4).all(|k| rec.u8_at(0x2e + k) != 0);
    rec.set_u8(0x2d, u8::from(all));
    if let Some(body) = b.bodies.get_mut(slot) {
        let f = body.chr.u32(crate::chr::FLAGS);
        body.chr.set_u32(crate::chr::FLAGS, if all { f & !0x100 } else { f | 0x100 });
    }
}

/// Ch_EnBodyHit on a record: part `part` (< 3) of its shadow mode set (+0x26..); the first part not negative
/// (stopping at one that is 0) picks (+0x25) which of +0x2a.. is the mode (+0x29), and the body takes it
/// (Ch_SetShadowMode, +0x183).
pub fn set_shadow_part(b: &mut Battle, slot: usize, part: usize, v: u8) {
    if slot >= r::SLOTS {
        return;
    }
    let rec = b.records.get_mut(slot);
    if part < 3 {
        rec.set_u8(0x26 + part, v);
    }
    let mut pick = 0u8;
    for k in 0..3 {
        let p = rec.u8_at(0x26 + k) as i8;
        if p >= 0 {
            pick = p as u8;
            if p == 0 {
                break;
            }
        }
    }
    rec.set_u8(0x25, pick);
    let mode = rec.u8_at(0x2a + usize::from(pick));
    rec.set_u8(0x29, mode);
    if let Some(body) = b.bodies.get_mut(slot) {
        body.chr.set_u8(0x183, mode);
    }
}

/// 7962d0: a slot's shadow part set (Ch_EnBodyHit on its record and its weapons') and so for the records it
/// carries (+0x43f, with +0x440). Its weapons are MsGetWeapon's (795b10) records, 0x1f + slot and 0x3e + slot.
pub fn set_shadow_part_all(b: &mut Battle, slot: usize, part: usize, v: u8) {
    if slot >= r::FULL_SLOTS {
        return;
    }
    set_shadow_part(b, slot, part, v);
    for k in 0..2 {
        set_shadow_part(b, weapon_slot(slot, k), part, v);
    }
    if b.records.get(slot).u8_at(0x440) != 0 {
        for s in 0..r::FULL_SLOTS {
            if usize::from(b.records.get(s).u8_at(0x43f)) == slot {
                set_shadow_part_all(b, s, part, v);
            }
        }
    }
}

/// The model of a worn piece of equipment (MsGetSaveWeaponModel 7abdc0 → 7abbd0: the save's equipment record's
/// +0xc; 0 for none). A record's equipment byte never names 7abbd0's two other tables (indexes 0x7nnn, DAT
/// 2310f9e, and 0xbnnn, 2310dde, eight entries each), which only its treasure callers pass.
pub fn equipment_model(save: &[u8], equipment: u8) -> u16 {
    if equipment == 0xff {
        return 0;
    }
    let index = usize::from(equipment);
    let index = if index < crate::items::EQUIPMENT_SLOTS { index } else { 0 };
    let at = crate::items::offset::EQUIPMENT + index * crate::items::EQUIPMENT_SIZE + 0xc;
    save.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

/// MsGetWeapon (795b10): a slot's weapon records are short records, 0x1f + slot for its weapon (`k` 0) and
/// 0x3e + slot for its armour piece (`k` 1); a weapon's body is that record's.
pub fn weapon_slot(slot: usize, k: usize) -> usize {
    super::script_calls::weapon_slot(slot as u32, k)
}

/// MsGetWeaponSpecial (795bb0): the full record a slot's weapon also has (Wakka's ball 0x1c, Lulu's doll 0x1d,
/// slot 0xe's 0x1e): that record's body is the weapon's.
pub fn weapon_special(slot: usize, k: usize) -> Option<usize> {
    match (slot, k) {
        (4, 0) => Some(0x1c),
        (5, 0) => Some(0x1d),
        (0xe, 0) => Some(0x1e),
        _ => None,
    }
}

/// The hide bits of a body (+0x180): Ch_SetHideEffect's and Ch_SetHideBattle's (82b2a0, 82b260).
pub const HIDE_BY_SCRIPT: u8 = 1;
pub const HIDE_EFFECT: u8 = 2;
pub const HIDE_BATTLE: u8 = 0x10;

/// chr_set_hide_bits (82ba30): the body's hide bits `bits` set or cleared (clearing also sets +0x820 bit 2);
/// whether one was set before.
pub fn set_hide_bits(chr: &mut crate::chr::Chr, on: bool, bits: u8) -> bool {
    let v = chr.u8(0x180);
    if on {
        chr.set_u8(0x180, v | bits);
    } else {
        let w = chr.u32(0x820) | 4;
        chr.set_u32(0x820, w);
        chr.set_u8(0x180, v & !bits);
    }
    v & bits != 0
}

/// MsGetWeaponHandle (795b40): the slot's weapon body `k` — its weapon record's, or for a record that leads
/// others (+0x440) and has none, the `k`th record following it (+0x43f; the last when there are fewer).
pub fn weapon_handle(b: &Battle, slot: usize, k: usize) -> Option<usize> {
    let w = weapon_slot(slot & 0xff, k);
    if b.bodies.get(w).is_some() || b.records.get(w).u8_at(0x440) == 0 {
        return b.bodies.get(w).map(|_| w);
    }
    let mut found = None;
    let mut n = 0;
    for s in 0..r::FULL_SLOTS {
        if usize::from(b.records.get(s).u8_at(0x43f)) == slot & 0xff {
            found = b.bodies.get(s).map(|_| s);
            n += 1;
            if k < n {
                break;
            }
        }
    }
    found
}

/// MsBtlReadCueRegistWeapon (7ad470)(slot, `mask`): the reads of the slot's weapon models (bit 0 the weapon,
/// bit 1 the armour piece; none for model 0) — the chr data, then for a model with a motion file of its own
/// (7ad130's list; the weapon record's +8 is that model, else 0) the file — ending in the weapon's registering
/// (processes 4 and 5).
pub fn cue_weapons(b: &mut Battle, save: &[u8], slot: usize, mask: u32) {
    for k in 0..2 {
        if mask >> k & 1 == 0 {
            continue;
        }
        let model = equipment_model(save, b.records.get(slot).u8_at(r::WEAPON + k));
        if model == 0 {
            continue;
        }
        let w = weapon_slot(slot, k);
        let own_motions = crate::traced_tables::WEAPON_MOTION_MODELS.contains(&model);
        b.records.get_mut(w).set_u32(8, if own_motions { u32::from(model) } else { 0 });
        let entry = |kind, process| super::ReadCueEntry {
            kind,
            slot: w as u8,
            other: slot as u8,
            file: model,
            process,
        };
        let entries =
            if own_motions { vec![entry(0, 0), entry(2, 4 + k as u8)] } else { vec![entry(0, 4 + k as u8)] };
        for e in entries {
            if b.read_cue.len() < 0x20 {
                b.read_cue.push(e);
            }
        }
    }
}

/// The bodies' moving draw values (value, target, frames; seven from +0x330, Ch_Anim's 833281 loop): among them the
/// shade (+0x360), its colour, its id's and the transparency (+0x354).
const MOVING: u32 = 0x330;
const MOVING_COUNT: u32 = 7;

/// 82b990: a moving value to `target` over `frames` (at once with none).
pub fn move_value(c: &mut crate::chr::Chr, at: u32, target: f32, frames: i32) {
    c.set_f32(at + 4, target);
    c.set_u32(at + 8, frames as u32);
    if frames == 0 {
        c.set_f32(at, target);
    }
}

/// chr_set_shade_rgb (82b5d0): the body's colour to `rgb` over `frames`, all three scaled so that the largest is at
/// most 1.3. (Its render instance's colour, set at once, is the drawn frame's own.)
pub fn shade_rgb(c: &mut crate::chr::Chr, mut rgb: [f32; 3], frames: i32) {
    let two = if rgb[0] <= rgb[1] { rgb[1] } else { rgb[0] };
    let big = if two <= rgb[2] { rgb[2] } else { two };
    if big > 1.3 {
        let k = 1.3 / big;
        rgb = rgb.map(|v| k * v);
    }
    for (at, v) in [0x330, 0x33c, 0x348].into_iter().zip(rgb) {
        move_value(c, at, v, frames);
    }
}

/// A frame of the moving values (Ch_Anim, for every body in use and not held: Ch_MotionApply 836020 on each): a value
/// not at its target moves a frame's share of the way (its frames as an integer), or there at once with none left;
/// the frames count down while not 0.
pub(crate) fn step_values(c: &mut crate::chr::Chr) {
    for k in 0..MOVING_COUNT {
        let at = MOVING + k * 0xc;
        let (value, target, frames) = (c.f32(at), c.f32(at + 4), c.u32(at + 8));
        if target != value {
            let v = if f32::from_bits(frames) == 0.0 {
                target
            } else {
                (target - value) / frames as i32 as f32 + value
            };
            c.set_f32(at, v);
        }
        if f32::from_bits(frames) != 0.0 {
            c.set_u32(at + 8, (frames as i32).wrapping_sub(1) as u32);
        }
    }
}

/// Ch_SetTransparent on the body of record `slot`.
pub fn set_transparency(b: &mut Battle, slot: usize, to: f32, frames: i32) {
    if let Some(body) = b.bodies.get_mut(slot) {
        move_value(&mut body.chr, crate::chr::TRANSPARENCY, to, frames);
    }
}

/// MsBtlWeaponFadeIn (7ad570): a weapon appears over `frames`.
pub fn weapon_fade_in(b: &mut Battle, slot: usize, k: usize, frames: i32) {
    let Some(w) = weapon_body(slot, k) else { return };
    set_transparency(b, w, 0.0, 0);
    set_transparency(b, w, 1.0, frames);
}

/// MsBtlWeaponFadeOut (7ad5b0): weapon `k` of `slot` (any non-zero `k` is the second) fades to 0 over `frames`.
/// No weapon past slot 0x1e (MsGetWeapon returns none).
pub fn weapon_fade_out(b: &mut Battle, slot: usize, k: usize, frames: i32) {
    let Some(w) = weapon_body(slot, k) else { return };
    set_transparency(b, w, 0.0, frames);
}

/// The body slot MsGetWeapon names, or none past slot 0x1e.
pub fn weapon_body(slot: usize, k: usize) -> Option<usize> {
    (slot <= 0x1e).then(|| weapon_slot(slot, k))
}

/// 796480: a record's transparency (+0x40) and its body's, and its two weapons', to `to` over `frames`.
pub fn transparency_all(b: &mut Battle, slot: usize, to: f32, frames: i32) {
    for s in std::iter::once(slot).chain((0..2).map(|k| weapon_slot(slot, k))) {
        if s < r::SLOTS {
            b.records.get_mut(s).set_f32(0x40, to);
            set_transparency(b, s, to, frames);
        }
    }
}

/// MsBtlChrFree (793410)(slot, flags), as a switch's end uses it (flags 0xc) and an aeon's going (7): the body hidden
/// (MsSetChrVisibleAppear 0); 788e60 (+0x1f 0, its effect level 0, its bind effects reset); its status looks ended
/// (79f110); the battle script's requests on its space (slot + 5) cancelled (MsAtelRequestCancel(2, 0, ·)); 796dc0 and
/// MsWeaponDispose on it and its two weapons; 793570's record fields cleared.
pub fn free(scripts: &mut super::scripts::BattleScripts, b: &mut Battle, slot: usize, flags: u32) {
    super::natives::set_visible(b, slot, 1, 0);
    if let Some(body) = b.bodies.get_mut(slot) {
        body.chr.set_u32(0x408, 0);
        b.records.get_mut(slot).set_u8(0x1f, 0);
        b.et_calls.push(crate::et::status::EtCall::ResetBindEffect(slot as u8));
    }
    super::display::clear_status_looks(b, slot);
    super::scripts::request_cancel(scripts, b, super::scripts::Target::BattleScript(0), slot + 5);
    dispose_packet(b, slot, flags);
    let rec = b.records.get(slot);
    if rec.u8_at(r::OWN_FILE) != 0 && rec.u8_at(r::IS_PART) == 0 {
        // 788b30 (the weapon file's ET data, as MsEffectWeaponInit took it).
        super::effects::weapon_free(b, slot);
        let rec = b.records.get_mut(slot);
        if flags & 4 != 0 && rec.u32_at(8) != 0 && rec.u8_at(0x3e) == 0 {
            rec.set_u8(r::DISPLAY_READY, 0);
        }
        if !b.bodies.free_release_reported {
            b.bodies.free_release_reported = true;
            log::error!(
                "GAP: battle MsBtlChrFree (796dc0): the motion file's release (836830), the record's block \
                 (+0x48, Sg_FreeA) and its sounds (MsSEPchrClear) are not ported"
            );
        }
    }
    for k in 0..2 {
        // MsWeaponDispose (7ad750): the weapon record's packet; its motion file let go (+8 0, +0x38 0); a weapon
        // with a full record of its own (MsGetWeaponSpecial) takes the weapon record's state.
        let w = weapon_slot(slot, k);
        dispose_packet(b, w, flags);
        let rec = b.records.get_mut(w);
        if flags & 4 != 0 && rec.u32_at(8) != 0 && rec.u8_at(0x3e) == 0 {
            rec.set_u32(8, 0);
            rec.set_u8(r::DISPLAY_READY, 0);
        }
        if let Some(special) = weapon_special(slot, k) {
            clear_free_fields(b, special);
            let (motions, ready) = (b.records.get(w).u32_at(8), b.records.get(w).u8_at(r::DISPLAY_READY));
            let rec = b.records.get_mut(special);
            rec.set_u32(8, motions);
            rec.set_u8(r::DISPLAY_READY, ready);
        }
    }
    clear_free_fields(b, slot);
}

/// 796dc0 / 7ad750: with flag 8 the body's packet let go (Ch_ModelPurgePacket(body, 1)) and remade at its next
/// registration (+0x3a, 793d90: Ch_ModelCreatePacket 827280, which starts the cloth from the rest vertices); with
/// flag 1 the body itself (Ch_Dispose; the record has none until it is registered again).
fn dispose_packet(b: &mut Battle, slot: usize, flags: u32) {
    if flags & 8 != 0
        && let Some(body) = b.bodies.get_mut(slot)
    {
        body.cloth = None;
        body.cloth_draw = None;
        b.records.get_mut(slot).set_u8(0x3a, 1);
    }
    if flags & 1 != 0 && b.bodies.get(slot).is_some() {
        // 7fc650: its looks and its own ET data end with it.
        b.et_calls.push(crate::et::status::EtCall::Dispose(slot as u8));
        b.bodies.slots[slot] = None;
    }
}

/// 793570: +0x508, +0x432, +0x42e, +0x41c, +0x415 and +0x4c cleared.
fn clear_free_fields(b: &mut Battle, slot: usize) {
    let rec = b.records.get_mut(slot);
    for at in [0x508, 0x432, 0x42e, 0x41c, 0x415] {
        rec.set_u8(at, 0);
    }
    rec.set_u32(0x4c, 0);
}

/// MsBtlWeaponRegist (7938e0)(slot, `keep`, `k`): the slot's weapon body for the piece the record wears
/// (+0x592 + k; a body of another model is let go first; `data` the model's when it was read), the weapon
/// record's engine set-up (796f70: off the walk mesh, height mode 1), the record's weapon flag (+0x4b5) and the
/// weapon hung on the slot's body (793330). A weapon with a full record of its own (MsGetWeaponSpecial) is that
/// record's body too: the record is carried by the slot (+0x13 / +0x14), shown, and with a motion file starts
/// motions 0x27 and 0; slot 0xe's stands at its own battle place and is not hung. A weapon whose owner's weapons
/// are not shown (+0x1d) is hidden. The weapon's packet is made anew when it was let go (793d90, +0x3a); a full
/// record's body takes that record's push weight (Ch_SetWeight); without `keep`, the weapon's looks (79ed40).
pub fn register_weapon(
    b: &mut Battle,
    save: &[u8],
    slot: usize,
    keep: bool,
    k: usize,
    data: Option<(u16, ModelData)>,
) {
    if b.bodies.slots.len() < r::SLOTS {
        b.bodies.slots.resize(r::SLOTS, None);
    }
    let w = weapon_slot(slot, k);
    let model = equipment_model(save, b.records.get(slot).u8_at(r::WEAPON + k));
    if b.records.get(w).u32_at(4) != u32::from(model) {
        b.records.get_mut(w).set_u32(4, u32::from(model));
        if b.bodies.slots[w].take().is_some() {
            b.et_calls.push(crate::et::status::EtCall::Dispose(w as u8));
        }
    }
    b.records.get_mut(w).set_u8(0x3a, 0);
    let mut new = false;
    if b.bodies.slots[w].is_none() {
        if model == 0 {
            return;
        }
        let Some((_, data)) = data.filter(|(m, _)| *m == model) else {
            log::error!("GAP: battle slot {slot:#x}'s weapon {k}: model {model:#x} was not read");
            return;
        };
        new = true;
        let player = Player::new(data.joints);
        b.et_calls.push(crate::et::status::EtCall::MonsterInit {
            slot: w as u8,
            model,
            effect: data.effect.clone(),
        });
        let chr = crate::chr::Chr::allocate(model, data.block);
        b.bodies.slots[w] = Some(Body {
            model,
            chr,
            data,
            player,
            joints: None,
            frame: None,
            org: None,
            bone_params: Vec::new(),
            surface: None,
            texture_animation_off: false,
            part_alpha: Vec::new(),
            driven: Vec::new(),
            part_hidden: Vec::new(),
            cloth: None,
            cloth_draw: None,
            cloth_reset: false,
            point_light: Default::default(),
            face: None,
            face_layers: Vec::new(),
            anim_timer: None,
            face_sprites: None,
            face_known: false,
            hsv_pass: false,
            by_effects: false,
            placed_parts: Vec::new(),
            steps: None,
            hsv_scale: None,
            vertex_colours: None,
        });
    }
    let special = weapon_special(slot, k);
    let mut hung = true;
    // (+0x2b, +0x2e, +0x32, +0x34 of the weapon's records.)
    let (mut on, mut gravity) = (0u8, 1u8);
    if let Some(sp) = special {
        b.bodies.aliases.retain(|&(from, _)| from != sp);
        b.bodies.aliases.push((sp, w));
        match sp {
            0x1c => gravity = 0,
            0x1d => on = 1,
            _ => {
                let rec = b.records.get_mut(sp);
                rec.set_u16(0x4fc, 0xe00);
                rec.set_u8(0x4fe, slot as u8);
                for i in 0..3 {
                    let v = rec.u8_at(0x4fc + i);
                    rec.set_u8(0x509 + i, v);
                }
                let p = super::places::battle_place(b, sp);
                super::places::reset_body_place(b, sp, p);
                let (d0, d1) = (b.records.get(slot).f32_at(0x514), b.records.get(slot).f32_at(0x518));
                let rec = b.records.get_mut(sp);
                rec.set_f32(0x514, d0);
                rec.set_f32(0x518, d1);
                let f = super::places::battle_facing(b.records.get(sp));
                super::places::set_facing(b, sp, f);
                hung = false;
                on = 1;
            }
        }
        b.records.get_mut(slot).set_u8(0x13, sp as u8);
        let rec = b.records.get_mut(sp);
        rec.set_u8(0x14, slot as u8);
        rec.set_u8(0x12, 1);
        rec.set_u8(0x15, 1);
        rec.set_u8(0x2b, on);
        rec.set_u8(0x2e, on);
        rec.set_u8(r::MAP_ID, on);
        rec.set_u8(r::GRAVITY_MODE, gravity);
        set_mot_bin_address(b, sp);
        // TkChSetBattleChrNum, then Ch_SetWeight from the record's push weight (+0x4dc).
        let weight = b.records.get(sp).f32_at(r::WEIGHT);
        if let Some(body) = b.bodies.get_mut(sp) {
            body.chr.set_u32(0x18c, sp as u32);
            body.chr.set_f32(crate::chr::PUSH_WEIGHT, weight);
        }
        if b.records.get(w).u32_at(8) != 0 {
            b.records.get_mut(sp).set_u8(r::DISPLAY_READY, 1);
            for motion in [0x27, 0] {
                b.motion_requests.push(super::moves::Deferred::Motion(super::moves::MotionRequest {
                    slot: sp as u8,
                    motion,
                    wait: false,
                    command_wait: 0,
                    mode: 1,
                }));
            }
        }
    }
    let rec = b.records.get_mut(w);
    rec.set_u8(0x2b, on);
    rec.set_u8(0x2e, on);
    rec.set_u8(r::MAP_ID, on);
    rec.set_u8(r::GRAVITY_MODE, gravity);
    body_setup(b, w);
    b.records.get_mut(slot).set_u8(0x4b5, u8::from(hung));
    let shown = hung && b.records.get(slot).u8_at(0x1d) != 0;
    if shown {
        if new {
            weapon_fade_in(b, slot, k, 8);
        }
    } else if let Some(body) = b.bodies.get_mut(w) {
        set_hide_bits(&mut body.chr, true, HIDE_BATTLE);
        set_hide_bits(&mut body.chr, true, HIDE_EFFECT);
    }
    attach_weapon(b, slot, k);
    if !keep {
        super::display::weapon_looks(b, slot as u8);
    }
}

/// chr_attach (832630)(the body of `slot`, the body of `parent`, `key`): the body hangs on its parent (+0x19c
/// the parent's handle, slot + 1; +0x1b8 the parent's +0x190) at the element of the parent's option point `key`
/// (+0x1a0 the element, +0x1a4 the offset; element 0 and (0, 0, 0, 1) for none); with no parent it hangs on
/// nothing (+0x19c 0, +0x1b8 −1).
pub fn chr_attach(b: &mut Battle, slot: usize, parent: Option<usize>, key: u32) {
    let Some(p) = parent.and_then(|p| b.bodies.get(p).map(|body| (p, body))) else {
        if let Some(body) = b.bodies.get_mut(slot) {
            body.chr.set_u32(crate::chr::PARENT, 0);
            body.chr.set_u32(0x1b8, 0xffff_ffff);
        }
        return;
    };
    let (parent, p) = p;
    let tag = p.chr.u32(0x190);
    let (elem, off) = p
        .data
        .optpos
        .as_ref()
        .and_then(|o| o.element(key))
        .map_or((0, [0.0, 0.0, 0.0, 1.0]), |(e, off, _)| (e, off));
    let Some(body) = b.bodies.get_mut(slot) else { return };
    let c = &mut body.chr;
    c.set_u32(crate::chr::PARENT, parent as u32 + 1);
    c.set_u32(0x1b8, tag);
    c.set_i32(0x1a0, elem);
    for (i, v) in off.into_iter().enumerate() {
        c.set_f32(0x1a4 + 4 * i as u32, v);
    }
}

/// MsAttachWeapon (795c00)(slot, on): slot 6 with battle model 7 shows or hides part 1 of its body.
fn weapon_part(b: &mut Battle, slot: usize, hide: i32) {
    if slot == 6 && b.records.get(6).u32_at(r::MODEL) == 7 && b.bodies.get(6).is_some() {
        super::script_calls::model_set_hide(b, 6, 1, hide);
    }
}

/// 793330: the slot's weapon `k` back in its hand — hung on the slot's body at the weapon record's mount (+0xd:
/// option point 0xe, 0xf for the armour piece), when the slot has its weapons (+0x4b5); a weapon let go before
/// (+0x4b6 + k) is taken back (Lulu's doll then turns to its place, 795eb0, its record's +0x420 2). Whether.
pub fn attach_weapon(b: &mut Battle, slot: usize, k: usize) -> bool {
    let w = weapon_slot(slot, k);
    if b.bodies.get(w).is_none() || b.bodies.get(slot).is_none() || b.records.get(slot).u8_at(0x4b5) == 0 {
        return false;
    }
    weapon_part(b, slot, 1);
    let mount = u32::from(b.records.get(w).u8_at(0xd));
    chr_attach(b, w, Some(slot), mount);
    if b.records.get(slot).u8_at(0x4b6 + k) != 0 {
        b.records.get_mut(slot).set_u8(0x4b6 + k, 0);
        if slot == 5
            && let Some(sp) = weapon_special(5, k)
        {
            let frames = super::natives::get_stat(b, 5, 0xdb, -13);
            super::moves::turn(b, 5, 1, 0, 0xff, frames, 0);
            b.records.get_mut(sp).set_u8(0x420, 2);
        }
    }
    true
}

/// MsDetachWeapon (793f10)(slot, `k`): the slot lets its weapon go — the weapon's own record takes the slot's
/// +0x49c, the weapon is marked let go (+0x4b6 + k), hangs on nothing and stays where the mount was (the slot's
/// option point, Ch_OptposGet) facing as the slot's body does. Whether.
pub fn detach_weapon(b: &mut Battle, slot: usize, k: usize) -> bool {
    if let Some(sp) = weapon_special(slot, k) {
        let v = b.records.get(slot).u32_at(0x49c);
        b.records.get_mut(sp).set_u32(0x49c, v);
    }
    let w = weapon_slot(slot, k);
    if b.bodies.get(w).is_none() || b.records.get(slot).u8_at(0x4b5) == 0 {
        return false;
    }
    b.records.get_mut(slot).set_u8(0x4b6 + k, 1);
    weapon_part(b, slot, 0);
    let mount = usize::from(b.records.get(w).u8_at(0xd));
    let p = super::places::option_point(b, slot, mount);
    let facing = super::places::facing(b, slot).unwrap_or(0.0);
    chr_attach(b, w, None, 0);
    if let Some(body) = b.bodies.get_mut(w) {
        body.chr.set_pos([p[0], p[1], p[2]]);
    }
    super::places::set_facing(b, w, facing);
    true
}

/// 797080's end: the slot's two weapons follow its visibility — shown with the slot (+0x15) and its weapons
/// (+0x1d): the battle's and the effects' hide bits off, the weapon record's walk mesh (+0x32) and normals
/// (+0x33), its body hit part 1 on; else hidden, off the walk mesh, no normals, body hit part 1 off.
pub fn weapons_visible(b: &mut Battle, slot: usize, shown: bool) {
    let shown = shown && b.records.get(slot).u8_at(0x1d) != 0;
    for k in 0..2 {
        let w = weapon_slot(slot, k);
        let (map, norm) = (b.records.get(w).u8_at(r::MAP_ID) as i8, b.records.get(w).u8_at(0x33) as i8);
        let Some(body) = b.bodies.get_mut(w) else { continue };
        set_hide_bits(&mut body.chr, !shown, HIDE_BATTLE);
        set_hide_bits(&mut body.chr, !shown, HIDE_EFFECT);
        set_map_id(&mut body.chr, if shown { i32::from(map) } else { 0 });
        set_calc_norm(&mut body.chr, if shown { i32::from(norm) } else { 0 });
        set_shadow_part(b, w, 1, if shown { 0xff } else { 0 });
        set_body_hit(b, w, 1, i32::from(shown));
    }
}

/// Ch_EnMapID: the body follows the walk mesh (+0x194 bit 0x80 clear, bit 0x40000 set) with bit 0 of `on`, else
/// not (bit 0x80 set, 0x40000 clear, the ground normal (0, −1, 0)).
pub fn set_map_id(chr: &mut crate::chr::Chr, on: i32) {
    let f = chr.u32(crate::chr::FLAGS);
    if on & 1 != 0 {
        chr.set_u32(crate::chr::FLAGS, (f & !0x80) | 0x4_0000);
    } else {
        chr.set_u32(crate::chr::FLAGS, (f | 0x80) & !0x4_0000);
        chr.set_f32(0x7c, 0.0);
        chr.set_f32(0x80, -1.0);
        chr.set_f32(0x84, 0.0);
    }
}

/// Ch_SetCalcNorm 835750: +0x194 bit 0. The remaster draws nothing from it: its one reader in the draw is 832110 (the
/// skinned vertices), where it only clears the one-shot bits 8 (835710, with the count 13009e4) and 0x10 (835730),
/// which nothing else reads; the vertices and normals are made every time either way (re/spec/battle-bodies.md).
pub fn set_calc_norm(chr: &mut crate::chr::Chr, on: i32) {
    let f = chr.u32(crate::chr::FLAGS);
    chr.set_u32(crate::chr::FLAGS, (f & !1) | (on as u32 & 1));
}

/// 796f70: a battle body's engine set-up from its record — no offset (+0x6c..), its hide calc (+0x181 = +0x37),
/// its motion type and field mode (+0x186 / +0x185 = +0x20), the walk mesh (Ch_EnMapID +0x32), its height mode
/// (Ch_SetGravMode, +0x182 = +0x34), its normals (Ch_SetCalcNorm +0x33), no clip (+0x194 bit 0x800 off), the clip
/// distance 5000 (+0x174 ×100), body hit part 2 on, shadow part 2 none.
fn body_setup(b: &mut Battle, slot: usize) {
    let rec = b.records.get(slot);
    let (hide, motion, map, grav, norm) = (
        rec.u8_at(0x37),
        rec.u8_at(r::MOTION_SET),
        rec.u8_at(r::MAP_ID),
        rec.u8_at(r::GRAVITY_MODE),
        rec.u8_at(0x33),
    );
    let Some(body) = b.bodies.get_mut(slot) else { return };
    let c = &mut body.chr;
    for k in 0..3 {
        c.set_f32(0x6c + k * 4, 0.0);
    }
    c.set_u8(0x181, hide);
    c.set_u8(0x186, motion);
    c.set_u8(0x185, motion);
    set_map_id(c, i32::from(map as i8));
    c.set_u8(crate::chr::HEIGHT_MODE, grav);
    set_calc_norm(c, i32::from(norm as i8));
    log::trace!("battle: the character engine's fast mode (Ch_EngineSetFast) does nothing");
    let f = c.u32(crate::chr::FLAGS);
    c.set_u32(crate::chr::FLAGS, f & !0x800);
    c.set_f32(0x174, 5000.0 * 100.0);
    set_body_hit(b, slot, 2, 1);
    set_shadow_part(b, slot, 2, 0xff);
}

/// Ch_Dispose of an effect's own body: let go of what it hangs on and gone; the slots past the last body still
/// held are dropped.
pub fn free_effect_body(b: &mut Battle, slot: usize) {
    if slot < r::SLOTS {
        log::error!(
            "GAP: battle: Ch_Dispose of a record's body (slot {slot:#x}) from an effect is not ported"
        );
        return;
    }
    chr_attach(b, slot, None, 0);
    if let Some(s) = b.bodies.slots.get_mut(slot) {
        *s = None;
    }
    while b.bodies.slots.len() > r::SLOTS && b.bodies.slots.last().is_some_and(Option::is_none) {
        b.bodies.slots.pop();
    }
}

/// The effect bodies kept past the records' slots at most (an effect's handles reach them).
pub const EFFECT_BODIES: usize = 0x20;

/// Ch_Allocate from an effect (0x0, then its motion group 0x68 and the clip bit off, 0x28): a body of `model` that
/// no record holds, kept after the records' slots (the draw and the frame take every body). Its slot.
pub fn allocate_effect_body(b: &mut Battle, model: u16, data: ModelData) -> usize {
    if b.bodies.slots.len() >= r::SLOTS + EFFECT_BODIES {
        log::error!(
            "GAP: battle: no room for another effect body (model {model:#x}); the last one is reused"
        );
        return b.bodies.slots.len() - 1;
    }
    if b.bodies.slots.len() < r::SLOTS {
        b.bodies.slots.resize(r::SLOTS, None);
    }
    let slot = b.bodies.slots.len();
    let player = Player::new(data.joints);
    let mut chr = crate::chr::Chr::allocate(model, data.block);
    // Ch_EnClip(handle, 0): +0x194 bit 11 off.
    let f = chr.u32(crate::chr::FLAGS);
    chr.set_u32(crate::chr::FLAGS, f & !0x800);
    b.bodies.slots.push(Some(Body {
        model,
        chr,
        data,
        player,
        joints: None,
        frame: None,
        org: None,
        bone_params: Vec::new(),
        surface: None,
        texture_animation_off: false,
        part_alpha: Vec::new(),
        driven: Vec::new(),
        part_hidden: Vec::new(),
        cloth: None,
        cloth_draw: None,
        cloth_reset: false,
        point_light: Default::default(),
        face: None,
        face_layers: Vec::new(),
        anim_timer: None,
        face_sprites: None,
        face_known: false,
        hsv_pass: false,
        by_effects: false,
        placed_parts: Vec::new(),
        steps: None,
        hsv_scale: None,
        vertex_colours: None,
    }));
    slot
}

/// MsBtlChrRegist: a record without a body gets one for `model` (Ch_Allocate) and its battle slot (+0x18c,
/// TkChSetBattleChrNum); its height (7ab300); a new body (or one with +0x506) is put at its battle place
/// (82b480: all of it, moved, its triangle looked up afresh) and starts over there (MsSetChrPosReset); the motion
/// speed (+0x400) and its battle facing (+0x514 / +0x518) go to the body, its speed 0 (82b840), the engine
/// set-up (796f70), its look (MsSetChrVisibleAppear) and its part of the motion speed table (79cd80).
pub fn register(b: &mut Battle, slot: usize, model: u16, data: ModelData) {
    if b.bodies.slots.len() < r::SLOTS {
        b.bodies.slots.resize(r::SLOTS, None);
    }
    // 793d90: a body whose packet was let go (+0x3a, MsBtlChrFree) has it made anew (the cloth from the rest
    // vertices: `dispose_packet` dropped it, the next frame starts it again); +0x3a cleared either way.
    b.records.get_mut(slot).set_u8(0x3a, 0);
    let new = b.bodies.get(slot).is_none();
    if new {
        let player = Player::new(data.joints);
        // Ch_Allocate → op_et_monster_init(chr, model): the body's ET status entry (and its own ET data).
        b.et_calls.push(crate::et::status::EtCall::MonsterInit {
            slot: slot as u8,
            model,
            effect: data.effect.clone(),
        });
        let chr = crate::chr::Chr::allocate(model, data.block);
        b.bodies.slots[slot] = Some(Body {
            model,
            chr,
            data,
            player,
            joints: None,
            frame: None,
            org: None,
            bone_params: Vec::new(),
            surface: None,
            texture_animation_off: false,
            part_alpha: Vec::new(),
            driven: Vec::new(),
            part_hidden: Vec::new(),
            cloth: None,
            cloth_draw: None,
            cloth_reset: false,
            point_light: Default::default(),
            face: None,
            face_layers: Vec::new(),
            anim_timer: None,
            face_sprites: None,
            face_known: false,
            hsv_pass: false,
            by_effects: false,
            placed_parts: Vec::new(),
            steps: None,
            hsv_scale: None,
            vertex_colours: None,
        });
    }
    if let Some(body) = b.bodies.get_mut(slot) {
        body.chr.set_u32(0x18c, slot as u32);
    }
    height(b, slot);
    if new || b.records.get(slot).u8_at(0x506) != 0 {
        let p = super::places::battle_place(b, slot);
        if let Some(body) = b.bodies.get_mut(slot) {
            body.chr.set_pos([p[0], p[1], p[2]]);
        }
        super::places::reset_body(b, slot);
    }
    // 82ad90: the thickness from the model block unless a script set it (+0x44c).
    if b.records.get(slot).u8_at(r::MODEL_PARAMETER_SET) == 0 {
        let thickness = b.bodies.get(slot).map_or(0.0, |body| body.data.block.thickness);
        b.records.get_mut(slot).set_f32(r::MODEL_PARAMETER, thickness);
    }
    let speed = b.records.get(slot).u16_at(r::MOTION_SPEED) as i16;
    if let Some(body) = b.bodies.get_mut(slot) {
        body.chr.set_i16(crate::chr::MOTION_SPEED, speed);
    }
    let facing = super::places::battle_facing(b.records.get(slot));
    super::places::set_facing(b, slot, facing);
    if let Some(body) = b.bodies.get_mut(slot) {
        body.chr.set_f32(crate::chr::SPEED, 0.0);
    }
    // The rest of MsBtlChrRegist's settings: +0x4e8 13/14 of its height unless a script set it (+0x44d); the
    // body's width (82b880: +0x4e4; the model block's +0x1c for one not above 0), push weight (82b940: the record's, −1 while it
    // falls), scale (Ch_SetScale from +0x3a0..), +0x1b4 from +0x3ac (832610), +0x154 0 (82b840), its alpha, its effect
    // level (82a9d0, +0xe2c); 7969c0; then body_setup (796f70).
    if b.records.get(slot).u8_at(0x44d) == 0 {
        let h = super::natives::chr_height(b, slot);
        b.records.get_mut(slot).set_f32(0x4e8, (f64::from(h) * 13.0 / 14.0) as f32);
    }
    let rec = b.records.get(slot);
    let width = rec.f32_at(r::MODEL_PARAMETER);
    let weight = if rec.u8_at(r::FALLING) != 0 { -1.0 } else { rec.f32_at(r::WEIGHT) };
    let scale = [rec.f32_at(r::SCALE), rec.f32_at(r::SCALE + 4), rec.f32_at(r::SCALE + 8)];
    let (v1b4, level) = (rec.u32_at(0x3ac), rec.u32_at(0xe2c));
    if let Some(body) = b.bodies.get_mut(slot) {
        let c = &mut body.chr;
        if !width.is_nan() && (width < 0.0) != (width == 0.0) {
            log::error!(
                "GAP: battle 82b880: a width of {width} takes the model block's +0x1c, not read here"
            );
        }
        c.set_f32(0x4e4, width);
        c.set_f32(crate::chr::PUSH_WEIGHT, weight);
        for (k, v) in scale.into_iter().enumerate() {
            c.set_f32(0x5c + 4 * k as u32, v);
        }
        c.set_u32(0x1b4, v1b4);
        c.set_u32(0x154, 0);
    }
    // chr_set_shade_a(1, 0): fully shown at once.
    set_transparency(b, slot, 1.0, 0);
    let rec = b.records.get(slot);
    let norm2 = rec.u8_at(0x3c) != 0 || rec.u8_at(0x3d) != 0;
    if let Some(body) = b.bodies.get_mut(slot) {
        let c = &mut body.chr;
        c.set_u32(0x408, level);
        // 7969c0: Ch_SetCalcNorm2 (835780: flag bit 2) on while +0x3c or +0x3d is.
        let flags = c.u32(crate::chr::FLAGS) & !4 | u32::from(norm2) << 2;
        c.set_u32(crate::chr::FLAGS, flags);
    }
    body_setup(b, slot);
    // Its look: +0x43d bit 0 keeps it hidden and fading in (+0x423 bit 0), bit 2 hidden; a new body with bit 3
    // hidden and fading in; a waiting show (+0x1e) marks +0x1f; shown or not (MsSetChrVisibleAppear).
    let rec = b.records.get_mut(slot);
    let look = rec.u8_at(0x43d);
    let mut shown = look & 1 == 0 && look & 4 == 0;
    if look & 1 != 0 {
        let v = rec.u8_at(0x423) | 1;
        rec.set_u8(0x423, v);
    }
    if new && look & 8 != 0 {
        shown = false;
        let v = rec.u8_at(0x423) | 1;
        rec.set_u8(0x423, v);
    }
    // +0x4c: the body's ET data (opus_get_chr_status_index) once; the battle's bodies into the ET body table
    // (7fe200); a waiting show (+0x1e) turns the body's bind effects on (7fb290).
    if rec.u32_at(0x4c) == 0 {
        let has = b.bodies.get(slot).is_some_and(|body| body.data.effect.is_some());
        b.records.get_mut(slot).set_u32(0x4c, u32::from(has));
    }
    b.et_calls.push(crate::et::status::EtCall::BattleBodies);
    let rec = b.records.get_mut(slot);
    if rec.u8_at(0x1e) != 0 {
        rec.set_u8(0x1f, 1);
        b.et_calls.push(crate::et::status::EtCall::BindEffectsOn(slot as u8));
    }
    super::natives::set_visible(b, slot, 1, u8::from(shown));
    set_mot_bin_address(b, slot);
}

/// MsSetMotBinAddress (79cd80)(record, kind +0x4bb): the record's part of the motion speed table (+0x4f8: here
/// its offset + 1; 0 for none, a kind past the table or no table).
fn set_mot_bin_address(b: &mut Battle, slot: usize) {
    let kind = usize::from(b.records.get(slot).u8_at(0x4bb));
    let at = match b.tables.as_ref().and_then(|t| t.motion_speeds.as_deref()) {
        Some(t) if kind < usize::from(t.u16_at(0)) => usize::from(t.u16_at(2 + kind * 2)) + 1,
        Some(_) => 0,
        None => {
            if !b.bodies.speed_table_reported {
                b.bodies.speed_table_reported = true;
                log::error!("GAP: battle the motion speed table (battle/mot/mot.bin) is missing");
            }
            0
        }
    };
    b.records.get_mut(slot).set_u32(0x4f8, at as u32);
}

/// MsMotionSpeedSetNormal (79cb40)(record, motion, last): the blend frames from the last motion into `motion`
/// by the record's part of the speed table: its motion entry (binary search), then the first of its rules
/// whose list names the last motion (or 0xffff) with no exclusion that does (the exclusions are read on from
/// where the list's search stopped, as the original reads them); 0 for none.
pub fn motion_blend(b: &Battle, slot: usize, motion: u32, last: u32) -> u8 {
    let at = b.records.get(slot).u32_at(0x4f8) as usize;
    let Some(t) = b.tables.as_ref().and_then(|t| t.motion_speeds.as_deref()) else { return 0 };
    if at == 0 {
        return 0;
    }
    let base = at - 1;
    let w = |o: usize| t.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]));
    let n = i32::from(w(base));
    let (mut lo, mut hi) = (0i32, n - 1);
    let entry = loop {
        if hi < lo {
            return 0;
        }
        let mid = (hi + lo) / 2;
        let id = u32::from(w(base + 2 + mid as usize * 4));
        if id == motion {
            break mid as usize;
        }
        if (motion as i32) < id as i32 {
            hi = mid - 1;
        } else {
            lo = mid + 1;
        }
    };
    let rules = base + usize::from(w(base + 2 + entry * 4 + 2));
    let count = usize::from(w(rules));
    let mut value = 0u8;
    for k in 0..count {
        let rule = rules + usize::from(w(rules + 2 + k * 2));
        let (n1, n2) = (t.get(rule + 1).copied().unwrap_or(0), t.get(rule + 2).copied().unwrap_or(0));
        let mut p = rule + 4;
        for _ in 0..n1 {
            let id = w(p);
            p += 2;
            if id == 0xffff || u32::from(id) == last {
                value = t.get(rule).copied().unwrap_or(0);
                break;
            }
        }
        let mut excluded = false;
        for _ in 0..n2 {
            let id = w(p);
            p += 2;
            if id == 0xffff || u32::from(id) == last {
                value = 0;
                excluded = true;
                break;
            }
        }
        if !excluded && value != 0 {
            return value;
        }
    }
    value
}

/// The battle's base height (DAT bde8: −14, MsBattleInit).
const BASE_HEIGHT: f32 = -14.0;

/// 7ab300: the record's height (+0x534): with +0x50c 0 the battle's base height less half the record's
/// (MsSetChrHeight) plus its own offset (+0x538); with 1 none.
pub(super) fn height(b: &mut Battle, slot: usize) {
    match b.records.get(slot).u8_at(r::HEIGHT_MODE) {
        0 => {
            let h = super::natives::chr_height(b, slot);
            let rec = b.records.get_mut(slot);
            let v = (f64::from(BASE_HEIGHT) - f64::from(h) * 0.5) + f64::from(rec.f32_at(r::HEIGHT_OFFSET));
            rec.set_f32(r::HEIGHT, v as f32);
        }
        1 => b.records.get_mut(slot).set_u32(r::HEIGHT, 0),
        _ => {}
    }
}

/// ms_motion_trans: a motion number as the record plays it: 1 its idle motion (+0x3f1); 2–5, 0xc and 0xd by its
/// motion variant (+0x408, the second +0x409 for 0xc / 0xd); 6 0x5d; 0x82 0x2a while motion 0x29 plays.
pub fn motion_number(rec: &[u8], number: i32) -> i32 {
    let variant = rec.u8_at(r::MOTION_VARIANT);
    let by = |variant: u8, normal: i32, others: [i32; 4]| match variant {
        2..=5 => others[usize::from(variant - 2)],
        _ => normal,
    };
    match number {
        1 => i32::from(rec.u8_at(r::IDLE_MOTION)),
        2 => match variant {
            1 => -1,
            v => by(v, 0x58, [0xb0, 0xb8, 0xc0, 200]),
        },
        3 => match variant {
            1 => 0x5c,
            v => by(v, 0x59, [0xb1, 0xb9, 0xc1, 0xc9]),
        },
        6 => 0x5d,
        4 => by(variant, 0x5a, [0xb2, 0xba, 0xc2, 0xca]),
        0xc => by(rec.u8_at(r::MOTION_VARIANT2), 0x5a, [0xb2, 0xba, 0xc2, 0xca]),
        5 => by(variant, 0x5b, [0xb3, 0xbb, 0xc3, 0xcb]),
        0xd => by(rec.u8_at(r::MOTION_VARIANT2), 0x5b, [0xb3, 0xbb, 0xc3, 0xcb]),
        0x82 if rec.u8_at(r::MOTION_NUMBER) == 0x29 => 0x2a,
        n => n,
    }
}

/// DAT c49784: the motion table's list for each motion set.
const SET_LISTS: [usize; 8] = [5, 6, 7, 8, 2, 0, 0, 0];

/// 837d00 for a model with motion lists (block +0x70 bit 0): the motion id of `number` in the motion set's list
/// (DAT c49784), else (set ≠ 0) the first of set 0's (list 5).
fn motion_id(data: &ModelData, set: i8, number: i32) -> Option<i32> {
    let Some(lists) = &data.lists else {
        log::error!(
            "GAP: battle a model without motion lists (its key tables, block +0x108) plays no motion"
        );
        return None;
    };
    let Ok(mut set) = usize::try_from(set) else { return None };
    if set >= SET_LISTS.len() {
        log::error!("battle: motion set {set} reads past DAT c49784 in the original");
        return None;
    }
    let mut number = number;
    loop {
        let list = lists.get(SET_LISTS[set])?;
        if list.is_empty() {
            return None;
        }
        if let Some(&id) = usize::try_from(number).ok().and_then(|n| list.get(n))
            && id != 0
        {
            return Some(id as i32);
        }
        if set == 0 {
            return None;
        }
        set = 0;
        number = 0;
    }
}

/// MsCalcMotionSpeed: the motion speed factor in eighths (+0x406): a part's is its owner's; a falling record's
/// 0; under status bit 11 with no +0x5c6, 0 unless a motion runs or +0x508; 0x10 with +0x613; 4 with +0x614 in
/// motions 0x10–0x2a; else 8. The speed is the record's own (+0x402 while +0x404 is 1) or the base × the factor;
/// a change goes to the body (+0x400). Returns the speed.
pub fn motion_speed(b: &mut Battle, slot: usize) -> u16 {
    let rec = b.records.get(slot);
    let factor = if rec.u8_at(r::IS_PART) != 0 {
        b.records.get(usize::from(rec.u8_at(r::FILE_SLOT))).u8_at(r::MOTION_SPEED_FACTOR)
    } else if rec.u8_at(r::FALLING) != 0 {
        0
    } else if rec.u16_at(r::STATUS) & 0x800 != 0 && rec.u8_at(0x5c6) == 0xff {
        if rec.u8_at(r::MOTION_RUNNING) == 0 && rec.u8_at(0x508) == 0 { 0 } else { 8 }
    } else if rec.u8_at(0x613) != 0 {
        0x10
    } else if rec.u8_at(0x614) != 0 && rec.u8_at(r::MOTION_NUMBER).wrapping_sub(0x10) < 0x1b {
        4
    } else {
        8
    };
    let rec = b.records.get_mut(slot);
    rec.set_u8(r::MOTION_SPEED_FACTOR, factor);
    let speed = if rec.u8_at(r::USES_OWN_MOTION_SPEED) == 1 {
        rec.u16_at(r::OWN_MOTION_SPEED)
    } else {
        ((u32::from(rec.u16_at(r::MOTION_SPEED_BASE)) * u32::from(factor)) >> 3) as u16
    };
    let shown = rec.u8_at(r::DISPLAY_READY) != 0;
    let before = rec.u16_at(r::MOTION_SPEED);
    if speed != before
        && shown
        && let Some(body) = b.bodies.get_mut(slot)
    {
        // 83d070: the faces stop with the motion (speed 0) and play on as it starts again.
        if before == 0 && speed != 0 {
            body.anim_timer = Some(1);
        }
        if before != 0 && speed == 0 {
            body.anim_timer = Some(0);
        }
        body.chr.set_i16(crate::chr::MOTION_SPEED, speed as i16);
        b.records.get_mut(slot).set_u16(r::MOTION_SPEED, speed);
    }
    speed
}

/// [`motion_number`]; for a body Zanmato cuts none of its own any more: it is held (+0x3f3) at motion 0.
fn motion_unless_cut(b: &mut Battle, slot: usize, number: i32) -> i32 {
    if b.cut.iter().any(|&s| usize::from(s) == slot) {
        b.records.get_mut(slot).set_u8(r::MOTIONS_HELD, 1);
        return 0;
    }
    motion_number(b.records.get(slot), number)
}

/// 82b080 then 837d00 (native 702f): the body's motion stopped (+0x730 1, +0x736 0, +0x728 0) and motion
/// `number` (as the record plays it) set at once, without the record's motion bookkeeping.
pub fn set_motion_now(b: &mut Battle, slot: usize, number: i32) {
    let translated = motion_unless_cut(b, slot, number);
    let rec = b.records.get(slot);
    let set = rec.u8_at(r::MOTION_SET) as i8;
    let at = b.bodies.slot_of(slot);
    let groups = &b.bodies.groups;
    let Some(body) = b.bodies.slots.get_mut(at).and_then(Option::as_mut) else { return };
    body.chr.stop_motion();
    if let Some(id) = motion_id(&body.data, set, translated) {
        body.player.set_motion(&mut body.chr, groups, body.model, &body.data.relations, id);
    }
}

/// 82b080, 837d00(body, 1, number), 836af0: a body no record holds plays the motion `number` of its set 1; its length.
pub fn own_body_motion(b: &mut Battle, at: usize, number: i32) -> i32 {
    let groups = &b.bodies.groups;
    let Some(body) = b.bodies.slots.get_mut(at).and_then(Option::as_mut) else { return -1 };
    body.chr.stop_motion();
    if let Some(id) = motion_id(&body.data, 1, number) {
        body.player.set_motion(&mut body.chr, groups, body.model, &body.data.relations, id);
    }
    body.player.sequence_length(&body.chr)
}

/// chr_motion_update (835bb0) of the bodies no record holds, which keep the character engine's own motion mode: each
/// turns towards its heading, then, with no motion an effect set, stands, walks or runs by its speed.
pub fn effect_body_motions(b: &mut Battle) {
    use crate::chr::{FLAGS, MOTION_WAIT, MOVE_MODE, RUN_AT, SPEED};
    let groups = &b.bodies.groups;
    for body in b.bodies.slots.iter_mut().skip(r::SLOTS).flatten() {
        let ch = &mut body.chr;
        let shown = ch.u8(0x180) & 0x13 == 0 || ch.u8(0x181) != 0;
        if ch.u8(2) == 0 || !shown || ch.u32(FLAGS) & 0x40 != 0 || ch.u8(MOVE_MODE) != 0 {
            continue;
        }
        crate::chr::turn_to_heading(ch);
        let speed = ch.f32(SPEED);
        let plays = ch.motion_plays();
        ch.set_flag(27, !plays && speed != 0.0);
        if plays {
            continue;
        }
        let slot = if speed == 0.0 {
            0
        } else if speed <= ch.f32(RUN_AT) {
            1
        } else {
            2
        };
        let value = ch.motion_slot(slot);
        let id = if value & 0xffff < 0x1000 { motion_id(&body.data, 0, value & 0xffff) } else { Some(value) };
        if let Some(id) = id {
            body.player.set_motion(ch, groups, body.model, &body.data.relations, id);
        }
        ch.set_u8(MOTION_WAIT, 0);
        ch.set_flag(26, speed == 0.0 || ch.u32(FLAGS) & 0x400_0000 != 0);
        ch.set_i16(crate::chr::NEXT_PLAYS, 0);
    }
}

/// atel_btl_play_motion (7007): the record plays its motion `number` (bit 15: without a blend) unless its
/// motions are held. Returns the motion's length in frames at its speed (×256), or 1.
pub fn play_motion(b: &mut Battle, slot: u8, number: i32, flag: u8) -> i32 {
    let slot = usize::from(slot);
    if slot >= r::FULL_SLOTS {
        return 1;
    }
    b.records.get_mut(slot).set_u8(r::MOTION_STARTING, 1);
    let rec = b.records.get(slot);
    if b.bodies.get(slot).is_none() || rec.u8_at(r::DISPLAY_READY) == 0 {
        log::trace!("battle: slot {slot:#x} motion {number:#x}: no body or not shown");
        return 1;
    }
    let translated = motion_unless_cut(b, slot, number & !0x8000);
    let rec = b.records.get(slot);
    if rec.u8_at(r::MOTIONS_HELD) != 0 || translated < 0 {
        log::trace!("battle: slot {slot:#x} motion {number:#x}: held or none ({translated})");
        return 1;
    }
    let set = rec.u8_at(r::MOTION_SET) as i8;
    let blends = rec.u32_at(0x4ac) & 0x80 == 0;
    let at = b.bodies.slot_of(slot);
    let groups = &b.bodies.groups;
    let Some(body) = b.bodies.slots.get_mut(at).and_then(Option::as_mut) else { return 1 };
    body.chr.stop_motion();
    if let Some(id) = motion_id(&body.data, set, translated) {
        body.player.set_motion(&mut body.chr, groups, body.model, &body.data.relations, id);
    }
    // Ch_MotionSetNextHokan(0) (a blended start keeps it unless +0x4ac bit 7) and Ch_MotionSetHokan with
    // MsMotionSpeedSetNormal's blend; bit 15 sets both to 0.
    if number & 0x8000 != 0 || blends {
        body.chr.set_next_blend(0);
    }
    let last = u32::from(b.records.get(slot).u8_at(r::MOTION_NUMBER));
    let blend = if number & 0x8000 == 0 { motion_blend(b, slot, translated as u32, last) } else { 0 };
    let Some(body) = b.bodies.get_mut(slot) else { return 1 };
    body.chr.set_blend(i32::from(blend));
    let rec = b.records.get_mut(slot);
    if rec.u8_at(0x405) != 0 {
        // 7aa280: the move flag and its kind (+0x404 1, +0x402 0x100).
        rec.set_u8(0x405, 0);
        rec.set_u8(0x404, 1);
        rec.set_u16(0x402, 0x100);
    }
    rec.set_u8(r::MOTION_NUMBER, translated as u8);
    rec.set_u8(0x40a, flag);
    motion_speed(b, slot);
    let length = b.bodies.get(slot).map_or(-1, |body| body.player.sequence_length(&body.chr));
    log::trace!("battle: slot {slot:#x} plays motion {number:#x} ({translated:#x}): length {length}");
    if length > 0 {
        let rec = b.records.get(slot);
        let speed = if rec.u8_at(r::USES_OWN_MOTION_SPEED) == 1 {
            u32::from(rec.u16_at(r::OWN_MOTION_SPEED))
        } else {
            (u32::from(rec.u16_at(r::MOTION_SPEED_BASE)) * u32::from(rec.u8_at(r::MOTION_SPEED_FACTOR))) >> 3
        };
        let frames = if speed != 0 { (length << 8) / speed as i32 } else { length };
        b.records.get_mut(slot).set_u8(r::MOTION_STARTING, 0);
        return frames;
    }
    1
}

/// MsEffectSetMotion(slot, motion): an effect program's motion for the record (none without a body, while it is
/// not shown (+0x38) or is out (+0xdce)): +0x44f / +0x50d / +0x40a / +0x448 / +0x429 cleared, held in the effect
/// motion (+0x3f3) with a motion running (+0x432); its own speed the base one unless it has one (MsEffectSetSpeed);
/// the motion (bit 15: without a blend, else the speed table's, MsMotionSpeedSetNormal) as +0x3f0. Returns the motion's
/// length (+0x434 when under 1).
pub fn effect_motion(b: &mut Battle, slot: u8, motion: u32) -> i32 {
    let s = usize::from(slot);
    if s >= r::FULL_SLOTS || b.bodies.get(s).is_none() {
        return 0;
    }
    let rec = b.records.get(s);
    if rec.u8_at(0x38) == 0 || rec.u8_at(0xdce) != 0 {
        return 0;
    }
    let number = motion & 0xffff_7fff;
    let rec = b.records.get_mut(s);
    rec.set_u8(0x44f, 0);
    rec.set_u8(0x3f3, 1);
    rec.set_u8(0x50d, 0);
    rec.set_u8(r::MOTION_RUNNING, 1);
    rec.set_u8(0x40a, 0);
    rec.set_u8(0x448, 0);
    rec.set_u8(0x429, 0);
    if rec.u8_at(r::USES_OWN_MOTION_SPEED) == 0 {
        let base = rec.u16_at(r::MOTION_SPEED_BASE);
        rec.set_u16(r::OWN_MOTION_SPEED, base);
        rec.set_u8(r::USES_OWN_MOTION_SPEED, 1);
        motion_speed(b, s);
    }
    let set = b.records.get(s).u8_at(r::MOTION_SET) as i8;
    let blends = b.records.get(s).u32_at(0x4ac) & 0x80 == 0;
    let at = b.bodies.slot_of(s);
    let groups = &b.bodies.groups;
    let Some(body) = b.bodies.slots.get_mut(at).and_then(Option::as_mut) else { return 0 };
    body.chr.stop_motion();
    if let Some(id) = motion_id(&body.data, set, number as i32) {
        body.player.set_motion(&mut body.chr, groups, body.model, &body.data.relations, id);
    }
    if motion & 0x8000 == 0 && blends {
        body.chr.set_next_blend(0);
    }
    if motion & 0x8000 != 0 {
        body.chr.set_next_blend(0);
    }
    let last = u32::from(b.records.get(s).u8_at(r::MOTION_NUMBER));
    let blend = if motion & 0x8000 == 0 { motion_blend(b, s, number, last) } else { 0 };
    let Some(body) = b.bodies.get_mut(s) else { return 0 };
    body.chr.set_blend(i32::from(blend));
    let length = body.player.sequence_length(&body.chr);
    let rec = b.records.get_mut(s);
    rec.set_u8(r::MOTION_NUMBER, number as u8);
    rec.set_u8(0x434, u8::from(length < 1));
    log::trace!("battle: slot {s:#x} plays effect motion {motion:#x}: length {length}");
    length
}

/// 7008: whether the record's motion wait is over (5) or goes on (0): held motions keep it waiting; it ends once
/// the body stops playing, or at once while the motion's length is not known.
pub fn motion_wait(b: &Battle, slot: u8) -> u32 {
    let slot = usize::from(slot);
    if slot >= r::FULL_SLOTS {
        return 5;
    }
    let rec = b.records.get(slot);
    if rec.u8_at(r::MOTIONS_HELD) != 0 {
        return 0;
    }
    match b.bodies.get(slot) {
        Some(body) if body.chr.motion_plays() && rec.u8_at(r::MOTION_STARTING) == 0 => 0,
        _ => 5,
    }
}

/// MsTerminateMotion: the record's motion script is over (+0x432 / +0x433, +0x43e, +0x404 cleared; an effect
/// in state 2 goes on to 3).
pub fn terminate_motion(rec: &mut [u8]) {
    rec.set_u16(r::MOTION_RUNNING, 0);
    rec.set_u8(0x43e, 0);
    rec.set_u16(r::USES_OWN_MOTION_SPEED, 0);
    if rec.u8_at(r::EFFECT_STATE) == 2 {
        rec.set_u8(r::EFFECT_STATE, 3);
    }
}

/// 7ab360: the record runs its motion script `motion` (an entry of its space slot + 5, else the shared space 3;
/// a monster's 0x40 then 4 from its own script, the battle's space 4 (with +0x39 = 1) or 3). With `wait` the
/// command waits for it (+0xdf2 = `command_wait`, +0x432). Mode 1 runs it at once. Returns whether a script
/// has it; without one the waits clear again.
#[allow(clippy::too_many_arguments)]
pub fn request_motion(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: u8,
    motion: i32,
    wait: bool,
    command_wait: u8,
    mode: u8,
) -> bool {
    let s = usize::from(slot);
    if motion < 0 || s >= r::FULL_SLOTS {
        return false;
    }
    let rec = b.records.get_mut(s);
    let (kept_50d, kept_448) = (rec.u8_at(0x50d), rec.u8_at(0x448));
    let v = rec.u8_at(0x3fa);
    rec.set_u8(0x3fb, v);
    rec.set_u8(0x50d, 0);
    rec.set_u8(0x448, 0);
    rec.set_u8(r::HIT_SIGNALS, 0);
    if rec.u8_at(0x414) != 0 {
        rec.set_u32(r::MOTION_SIGNALS, 0xffff_ffff);
    }
    if wait {
        rec.set_u8(r::COMMAND_MOTION, command_wait);
        rec.set_u8(r::MOTION_RUNNING, 1);
    }
    let entry = motion as usize;
    let own = s + 5;
    let targets: Vec<(Target, usize, usize)> = if r::is_monster_slot(s) {
        let shared = if b.records.get(s).u8_at(0x39) == 1 { 4 } else { 3 };
        vec![
            (Target::Monster(s), 0x40, entry),
            (Target::BattleScript(1), shared, entry),
            (Target::Monster(s), 4, entry),
            (Target::BattleScript(0), shared, entry),
        ]
    } else {
        vec![
            (Target::BattleScript(1), own, entry),
            (Target::BattleScript(1), 3, entry),
            (Target::BattleScript(0), own, entry),
            (Target::BattleScript(0), 3, entry),
        ]
    };
    let asked = scripts::request_exe(scripts, b, Target::BattleScript(0), own, &targets);
    log::trace!("battle: slot {s:#x} motion script {motion:#x}: worker {asked:?}");
    match asked {
        Some(worker) => {
            if mode & 3 == 1 {
                scripts::run_now(scripts, b, globals, worker);
            }
            if !wait {
                b.records.get_mut(s).set_u8(r::MOTION_RUNNING, 0);
            }
            true
        }
        None => {
            let rec = b.records.get_mut(s);
            rec.set_u8(0x448, kept_448);
            rec.set_u8(0x50d, kept_50d);
            if wait {
                rec.set_u8(r::COMMAND_MOTION, 0);
                terminate_motion(rec);
            }
            false
        }
    }
}

/// 7ab360 from a native (`caller` the native's worker): the same request, made as the native returns (the
/// machine cannot run it at once from inside: with mode 1 it runs at the worker's next turn). Returns whether the
/// worker asked is the caller itself (the native then yields).
#[allow(clippy::too_many_arguments)]
pub fn request_motion_native(
    b: &mut Battle,
    effects: &mut Vec<aerugo_script::vm::Effect>,
    caller: usize,
    slot: u8,
    motion: i32,
    wait: bool,
    command_wait: u8,
    mode: u8,
) -> bool {
    let s = usize::from(slot);
    if motion < 0 || s >= r::FULL_SLOTS {
        return false;
    }
    let rec = b.records.get_mut(s);
    let (kept_50d, kept_448) = (rec.u8_at(0x50d), rec.u8_at(0x448));
    let v = rec.u8_at(0x3fa);
    rec.set_u8(0x3fb, v);
    rec.set_u8(0x50d, 0);
    rec.set_u8(0x448, 0);
    rec.set_u8(r::HIT_SIGNALS, 0);
    if rec.u8_at(0x414) != 0 {
        rec.set_u32(r::MOTION_SIGNALS, 0xffff_ffff);
    }
    if wait {
        rec.set_u8(r::COMMAND_MOTION, command_wait);
        rec.set_u8(r::MOTION_RUNNING, 1);
    }
    let targets = motion_targets(b, s, motion as usize);
    let asked = scripts::request_from_native(b, effects, Target::BattleScript(0), s + 5, &targets);
    match asked {
        Some(worker) => {
            if mode & 3 == 1 {
                log::trace!("battle: a native's motion request with mode 1 runs at the worker's next turn");
            }
            if !wait {
                b.records.get_mut(s).set_u8(r::MOTION_RUNNING, 0);
            }
            worker == caller
        }
        None => {
            let rec = b.records.get_mut(s);
            rec.set_u8(0x448, kept_448);
            rec.set_u8(0x50d, kept_50d);
            if wait {
                rec.set_u8(r::COMMAND_MOTION, 0);
                terminate_motion(rec);
            }
            false
        }
    }
}

/// The scripts 7ab360 looks in for a record's motion script, in order.
fn motion_targets(b: &Battle, s: usize, entry: usize) -> Vec<(Target, usize, usize)> {
    let own = s + 5;
    if r::is_monster_slot(s) {
        let shared = if b.records.get(s).u8_at(0x39) == 1 { 4 } else { 3 };
        vec![
            (Target::Monster(s), 0x40, entry),
            (Target::BattleScript(1), shared, entry),
            (Target::Monster(s), 4, entry),
            (Target::BattleScript(0), shared, entry),
        ]
    } else {
        vec![
            (Target::BattleScript(1), own, entry),
            (Target::BattleScript(1), 3, entry),
            (Target::BattleScript(0), own, entry),
            (Target::BattleScript(0), 3, entry),
        ]
    }
}

/// MsEffectResetMotionDisable: an effect's hold on the record's motions ends (+0xf5e bit 1, +0x3f2 / +0x3f3 =
/// 0xff / 0, +0xdf2, MsTerminateMotion).
fn reset_motion_disable(rec: &mut [u8]) {
    if rec.u8_at(r::MOTIONS_HELD) == 0 {
        return;
    }
    let v = rec.u8_at(r::DAMAGE_FLAGS) & 0xfd;
    rec.set_u8(r::DAMAGE_FLAGS, v);
    rec.set_u16(0x3f2, 0xff);
    rec.set_u8(r::COMMAND_MOTION, 0);
    terminate_motion(rec);
}

/// The read process's common start (MsBtlReadPlayerProcess / MsBtlReadMonsterProcess): shown (+0x38), the body,
/// the appear action (entry 5) and motion 0x27.
fn read_process(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: u8,
    body: Option<(u16, ModelData)>,
) {
    let s = usize::from(slot);
    b.records.get_mut(s).set_u8(r::DISPLAY_READY, 1);
    reset_motion_disable(b.records.get_mut(s));
    if let Some((model, data)) = body {
        register(b, s, model, data);
    }
    super::commands::action_request(scripts, b, globals, slot, 0xff, 5, false, Some(2));
    request_motion(scripts, b, globals, slot, 0x27, false, 0, 1);
}

/// MsBtlReadPlayerProcess(slot, `kind`): the character is shown (+0x40 = 1, +0x38), registered unless kind 2
/// registered it already, appears (entry 5, motion 0x27) and takes its stance (motion 0x31; 0x32 escaping, kind
/// 6; 0x39 for kind 10; none for kind 8), its weak state set.
pub fn read_player(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: u8,
    kind: u8,
    body: Option<(u16, ModelData)>,
) {
    let s = usize::from(slot);
    let rec = b.records.get_mut(s);
    rec.set_f32(0x40, 1.0);
    rec.set_u8(0xdfc, 0);
    rec.set_i32(0x6fc, -1);
    read_process(scripts, b, globals, slot, if kind != 2 { body } else { None });
    if s < 8 {
        b.et_calls.push(crate::et::status::EtCall::FfxBindEffect(slot));
    }
    let mut stance = 0x31;
    match kind {
        6 => {
            let rec = b.records.get_mut(s);
            rec.set_u16(r::MOTION_SPEED, 0xffff);
            rec.set_u8(r::MOTION_NUMBER, 0xff);
            rec.set_u8(0x41c, 1);
            let p = super::places::escape_place(b, s);
            super::places::reset_body_place(b, s, p);
            stance = 0x32;
        }
        8 => {
            b.records.get_mut(s).set_u8(r::MOTION_NUMBER, 0xff);
            set_body_hit(b, s, 2, 0);
            let p = super::places::battle_place(b, s);
            super::places::reset_body_place(b, s, p);
            stance = 0;
        }
        10 => {
            let rec = b.records.get_mut(s);
            rec.set_u8(r::MOTION_NUMBER, 0xff);
            rec.set_u16(r::MOTION_SPEED, 0xffff);
            stance = 0x39;
        }
        _ => {}
    }
    // Its status display (79eff0), but for kind 8.
    if kind != 8 {
        super::display::status_display(b, s);
    }
    let rec = b.records.get_mut(s);
    rec.set_u8(0x44f, 0);
    let special = b.special();
    super::setup::weak_state(b.records.get_mut(s), special);
    if b.records.get(s).u8_at(r::FALLING) == 0 {
        let mode = b.records.get(s).u8_at(r::GRAVITY_MODE);
        let away = super::moves::away_from_place(b, s, mode);
        b.records.get_mut(s).set_u8(0x508, u8::from(away));
        request_motion(scripts, b, globals, slot, stance, false, 0, 1);
    } else {
        b.records.get_mut(s).set_u8(0x508, 0);
        if kind == 10 {
            // Falling as it comes in: hidden (MsSetChrVisibleAppear 0).
            super::natives::set_visible(b, s, 1, 0);
        }
    }
}

/// MsBtlReadMonsterProcess: a monster in the formation and present is shown (+0x38), numbered among its kind
/// (+0x5c3 by +0x5c2 with +0xdd7), registered, appears (entry 5, motion 0x27) and takes its stance (motion 0;
/// 0x31 with +0x43d bit 1, its motion number 0xff and +0x433 set).
pub fn read_monster(
    scripts: &mut BattleScripts,
    b: &mut Battle,
    globals: &mut [Vec<u8>; 2],
    slot: u8,
    body: Option<(u16, ModelData)>,
) {
    let s = usize::from(slot);
    let rec = b.records.get(s);
    if rec.u16_at(r::CHARACTER) == 0xffff || rec.u8_at(r::PRESENT) == 0 {
        return;
    }
    if rec.u8_at(0xdd7) != 0 {
        let counter = match rec.u8_at(0x5c2) {
            0x14 => Some(0),
            0x15 => Some(1),
            0x16 => Some(2),
            0x17 => None,
            _ => Some(3),
        };
        let n = match counter {
            Some(k @ 0..=2) => {
                let n = b.monster_numbers[k];
                b.monster_numbers[k] = n.wrapping_add(1);
                n
            }
            Some(_) => 1,
            None => 0,
        };
        b.records.get_mut(s).set_u8(0x5c3, n);
    }
    read_process(scripts, b, globals, slot, body);
    let stance = if b.records.get(s).u8_at(0x43d) & 2 == 0 {
        // Its fade-in (MsSetChrTransparentVisible(slot, 0, 1, 8, +0x423)).
        let flags = u32::from(b.records.get(s).u8_at(0x423));
        super::natives::transparent_visible(b, s, 0.0, 1.0, 8, flags);
        0
    } else {
        let rec = b.records.get_mut(s);
        rec.set_u8(r::MOTION_NUMBER, 0xff);
        rec.set_u8(0x433, 1);
        0x31
    };
    request_motion(scripts, b, globals, slot, stance, false, 0, 1);
    super::display::status_display(b, s);
}

/// The bodies' frame (the character engine's step): each motion plays on, and the events its frames reach fire
/// (Ch_MotEvent): 5 the record's motion signal (7b74d0), 1 a sound (Ch_Sound), 3 a texture animation request
/// (77e940), 2 a step for the effect that asks after them.
pub fn frame(b: &mut Battle, random: &mut RngStreams, save: &mut [u8], batch: &mut dyn FnMut(&mut Bodies)) {
    // Ch_Anim: the bodies hold while an effect's pause (DAT 12fbbbb) is set.
    if b.effect_pause {
        return;
    }
    let mut fired = Vec::new();
    for (slot, body) in b.bodies.slots.iter_mut().enumerate() {
        // A hidden body stands still: its moving values, its motion and that motion's events wait (832e10, 833498).
        let Some(body) = body.as_mut().filter(|b| crate::chr::steps(&b.chr)) else { continue };
        step_values(&mut body.chr);
        body.player.frame(&mut body.chr, None);
        let mut events = Vec::new();
        body.player.events(&mut body.chr, &mut events);
        for e in events {
            fired.push((slot, e));
        }
    }
    // The character engine's element batch (after the motions, before their events).
    batch(&mut b.bodies);
    for (slot, e) in fired {
        match e.kind {
            5 => {
                log::trace!("battle: slot {slot:#x}'s motion signal {:#x}", e.id);
                super::hits::motion_signal(b, slot, i32::from(e.id as i16), random, save)
            }
            1 => b.motion_sounds.push((slot, e.id)),
            // The pointer at +0x7f8 (0x90c): only an effect stores one.
            2 => {
                if let Some(steps) = b.bodies.get_mut(slot).and_then(|body| body.steps.as_mut()) {
                    steps.push(e.id);
                }
            }
            // Ch_MotEvent 834350 kind 3 (with a texture animation slot, +0x6fc): tex_anim_no_set(slot, id >> 8,
            // id & 0xff) — the value's flag byte is 0.
            3 => {
                if !set_texture_animation(b, slot, u32::from(e.id >> 8), u32::from(e.id & 0xff)) {
                    super::natives::gap_once(
                        b,
                        "a body's motion event kind 3 before its face data was looked up",
                    );
                }
            }
            _ => {}
        }
    }
}

/// 795c40: each record under 0x1f whose raise marker (+0x3d) is set clears it, then 7969c0 sets calc-norm 2
/// from +0x3c alone (the marker is already 0). Returns how many markers it cleared.
pub fn settle_raised(b: &mut Battle) -> i32 {
    apply_settle(&mut b.records, &mut b.bodies)
}

fn apply_settle(records: &mut super::records::Records, bodies: &mut Bodies) -> i32 {
    use super::records::Fields;
    let mut n = 0;
    for slot in 0..0x1f {
        if records.get(slot).u8_at(0x3d) == 0 {
            continue;
        }
        n += 1;
        records.get_mut(slot).set_u8(0x3d, 0);
        let on = records.get(slot).u8_at(0x3c) != 0;
        if let Some(body) = bodies.get_mut(slot) {
            let c = &mut body.chr;
            let flags = c.u32(crate::chr::FLAGS) & !4 | u32::from(on) << 2;
            c.set_u32(crate::chr::FLAGS, flags);
        }
    }
    n
}

/// What op_chara_hsv_make and op_chara_hsv_set leave for the draw: HSVPass, and this scale.
pub(crate) fn note_hsv(body: &mut Body, scale: [f32; 4]) {
    body.hsv_pass = true;
    body.hsv_scale = Some(scale);
}

/// 83d040(chr, kind, value) / tex_anim_no_set 77e940: the body's texture animation request, through its slot
/// (+0x700) when it has one (+0x6fc: its model's face data). Version 1 data (the only kind read: FaceData) goes to
/// 77fce0, which acts on kind 4 alone: the pattern (value's low byte) takes its flag byte (the next byte); a new
/// pattern (or flag 2) restarts every group and reports frame 0 of each to the layers (77fbf0, with the model data
/// +4 and render instance +0x830 both there). False when the batch has not looked the body's face data up yet.
pub fn set_texture_animation(b: &mut Battle, slot: usize, kind: u32, value: u32) -> bool {
    b.bodies.get_mut(slot).is_none_or(|body| body_texture_animation(body, kind, value))
}

/// [`set_texture_animation`] on one body.
fn body_texture_animation(body: &mut Body, kind: u32, value: u32) -> bool {
    if !body.face_known {
        return false;
    }
    let Some(face) = body.face.as_mut() else { return true };
    if kind != 4 {
        return true;
    }
    let mut reports = Vec::new();
    face.set_pattern((value & 0xff) as u8, ((value >> 8) & 0xff) as u8, &mut reports);
    if let Some(sprites) = &body.face_sprites {
        crate::field::face::apply_reports(&mut body.face_layers, sprites, &reports);
    }
    true
}

/// 7968e0(slot, mode): the body's push weight (Ch_SetWeight): its record's (+0x4dc) for a mode above 0, 0 for 0,
/// −1 below; nothing for a slot with no record or body.
pub fn set_push_weight(b: &mut Battle, slot: usize, mode: i32) {
    if slot >= r::FULL_SLOTS {
        return;
    }
    let w = match mode {
        m if m >= 1 => b.records.get(slot).f32_at(r::WEIGHT),
        0 => 0.0,
        _ => -1.0,
    };
    if let Some(body) = b.bodies.get_mut(slot) {
        body.chr.set_f32(crate::chr::PUSH_WEIGHT, w);
    }
}

/// Whether element `e` is in the body's relation list (its translation is then × 1000; with no relation, every
/// element the batch has).
pub fn element_listed(body: &Body, e: usize) -> bool {
    let n = body.frame.as_ref().map_or(0, |f| f.elems.len());
    match body.player.relation() {
        Some(r) => r.map.iter().take(n).any(|&m| usize::from(m) == e),
        None => e < n,
    }
}

/// 8356b0(handle, key, none, out): the world matrix of the element option point `key` hangs on
/// (Ch_OptposGetElement, 833c30; the body's own world past the last element), from the last batch.
pub fn option_element_matrix(body: &Body, key: u32) -> Option<crate::chr::elements::Mat> {
    let f = body.frame.as_ref()?;
    let (e, _, _) = body.data.optpos.as_ref()?.element(key)?;
    let e = usize::try_from(e).ok()?;
    Some(
        crate::chr::elements::element_matrix(&f.world, &f.elems, e, element_listed(body, e))
            .unwrap_or(f.world),
    )
}

#[cfg(test)]
mod moving_tests {
    use super::*;

    #[test]
    fn moving_values_step_as_ch_motion_apply() {
        let mut c = crate::chr::Chr::allocate(1, Default::default());
        // The transparency 1 → 0 over 4 frames: a quarter, a third of the rest, …; the last frame lands on it.
        c.set_f32(crate::chr::TRANSPARENCY, 1.0);
        move_value(&mut c, crate::chr::TRANSPARENCY, 0.0, 4);
        let mut seen = Vec::new();
        for _ in 0..5 {
            step_values(&mut c);
            seen.push((c.f32(crate::chr::TRANSPARENCY), c.u32(crate::chr::TRANSPARENCY + 8)));
        }
        assert_eq!(seen, [(0.75, 3), (0.5, 2), (0.25, 1), (0.0, 0), (0.0, 0)]);
        // With no frames left a value off its target goes there at once (+0x378, the seventh, too).
        c.set_f32(0x378, 2.0);
        c.set_f32(0x37c, 5.0);
        step_values(&mut c);
        assert_eq!(c.f32(0x378), 5.0);
    }
}

#[cfg(test)]
mod texture_animation_tests {
    use super::*;
    use crate::field::face::{Face, FaceData, Frame, Group};

    fn body_with_face(groups: usize) -> Body {
        let group = Group {
            mode: 4,
            scroll_step: [0; 2],
            patterns: vec![vec![Frame { hold: 1, image: 0, jitter: 0 }]; 0x20],
        };
        let data = FaceData { count: groups as u8, groups: vec![group; 0x20], images: Vec::new() };
        Body {
            model: 1,
            chr: crate::chr::Chr::allocate(1, Default::default()),
            data: ModelData::default(),
            player: Player::new(0),
            joints: None,
            frame: None,
            org: None,
            bone_params: Vec::new(),
            surface: None,
            texture_animation_off: false,
            part_alpha: Vec::new(),
            driven: Vec::new(),
            part_hidden: Vec::new(),
            cloth: None,
            cloth_draw: None,
            cloth_reset: false,
            point_light: Default::default(),
            face: Some(Face::new(Arc::new(data))),
            face_layers: Vec::new(),
            anim_timer: None,
            face_sprites: None,
            face_known: true,
            hsv_pass: false,
            by_effects: false,
            placed_parts: Vec::new(),
            steps: None,
            hsv_scale: None,
            vertex_colours: None,
        }
    }

    #[test]
    fn requests_go_through_77fce0_kind_4_only() {
        let mut body = body_with_face(2);
        // Kind 3 (or any but 4) does nothing.
        assert!(body_texture_animation(&mut body, 3, 7));
        assert_eq!(body.face.as_ref().unwrap().pattern, 0);
        // 70e2's value: low byte the pattern, the next its flag byte.
        assert!(body_texture_animation(&mut body, 4, 0x0105));
        let face = body.face.as_ref().unwrap();
        assert_eq!((face.pattern, face.flags[5]), (5, 1));
        // A motion event kind 3 with id 0x0406: tex_anim_no_set(slot, 4, 6), flag byte 0.
        let id: u16 = 0x0406;
        assert!(body_texture_animation(&mut body, u32::from(id >> 8), u32::from(id & 0xff)));
        let face = body.face.as_ref().unwrap();
        assert_eq!((face.pattern, face.flags[6]), (6, 0));
    }

    #[test]
    fn a_body_not_looked_up_yet_is_reported() {
        let mut body = body_with_face(1);
        body.face_known = false;
        assert!(!body_texture_animation(&mut body, 4, 5));
        body.face_known = true;
        body.face = None;
        // No face data (+0x6fc 0): nothing, as the original.
        assert!(body_texture_animation(&mut body, 4, 5));
    }

    #[test]
    fn a_weapon_fade_names_one_weapon() {
        let first = weapon_body(3, 0).unwrap();
        let second = weapon_body(3, 1).unwrap();
        assert_ne!(first, second);
        // Any non-zero index is the second weapon (MsGetWeapon).
        assert_eq!(weapon_body(3, 5), Some(second));
        assert_eq!(weapon_body(0x1f, 0), None);
    }

    #[test]
    fn a_raise_clears_its_marker_and_the_norm_follows_the_other_byte() {
        use crate::battle::records::Records;
        let mut records = Records::default();
        records.get_mut(2)[0x3c] = 1;
        records.get_mut(2)[0x3d] = 1;
        records.get_mut(4)[0x3d] = 1;
        let mut bodies = Bodies::default();
        assert_eq!(apply_settle(&mut records, &mut bodies), 2);
        assert_eq!(records.get(2)[0x3d], 0);
        assert_eq!(records.get(2)[0x3c], 1);
        assert_eq!(records.get(4)[0x3d], 0);
        assert_eq!(apply_settle(&mut records, &mut bodies), 0);
    }

    #[test]
    fn an_effect_asks_the_body_to_draw_with_its_hsv() {
        let mut body = body_with_face(1);
        assert!(!body.hsv_pass);
        note_hsv(&mut body, [0.0, 0.0, 0.0, -1.0]);
        assert!(body.hsv_pass);
        assert_eq!(body.hsv_scale, Some([0.0, 0.0, 0.0, -1.0]));
        note_hsv(&mut body, [12.0, 3.0, -4.0, 1.0]);
        assert_eq!(body.hsv_scale, Some([12.0, 3.0, -4.0, 1.0]));
    }
}
