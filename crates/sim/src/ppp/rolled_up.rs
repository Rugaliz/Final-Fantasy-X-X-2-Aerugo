//! 0708: a death (command 4124). The body leaves its place upwards and back, reddens and pales, is drawn into a ball and shrinks to
//! a point, motes leaving its skin and the picture flashing; the point bursts, and the body is gone.
//!
//! Decompile: work/decomp/magic0708.

use super::actor_parts::{turn_x, turn_y};
use super::driver::{Effect, Host};
use super::event_effects_bsil::place_block;
use super::foe_commands::white_flash;
use super::own_commands::{OwnPart, Ready, turns};
use super::sdk::EffectSound;
use super::vfx::{Flash, Texture};
use super::{RenderCall, SpecularDraw, SpecularParameters, relocate};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul};

/// The motions: as it leaves, and from that one's end on.
const LEAVES: u32 = 0x48;
const HANGS: u32 = 0x49;
/// The way it goes in so many frames: ahead (its facing turned round) and up; the frame it bursts at.
const WAY: f32 = 370.0;
const AHEAD: f32 = 200.0;
const ABOVE: f32 = 100.0;
const BURSTS: i32 = 0x172;
/// The frames its colours go in, from when, and how far.
const PALES: i32 = 0x78;
const PALE: i32 = 0x96;
/// From when it is a ball, and the frames until it is a point.
const ROUND: i32 = 0xdc;
const SHRINKS: i32 = 0xb4;
/// The motes: how many at most, the frame the last ones start before, the frames between two starts.
const MOTES: usize = 0x10;
const MOTES_END: i32 = 0x163;
const MOTES_EVERY: i32 = 8;
/// The parts' records.
const MOTE: u32 = 0;
const BURST: u32 = 1;
/// The picture's dark: how much, the frames it comes and goes in, when it goes.
const DARK: i32 = 0x58;
const DARK_IN: i32 = 0x5a;
const DARK_ENDS: i32 = 0x1cc;
/// The red over the body: the frames it starts, is whole, starts to go and is gone.
const RED: [i32; 4] = [0xf, 0x69, 0x78, 0x78 + 100];
/// The flashes: from when, for how many frames, how many of them may start one; the last one's length.
const FLASHES: i32 = 0xbe;
const FLASHES_FOR: i32 = 0xb4;
const FLASHES_START: i32 = 0x96;
const LAST_FLASH: i32 = 0xc;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RolledUp {
    id: u32,
    pub(super) ready: Ready,
    slot: u8,
    body: u32,
    facing: i32,
    /// Where it stood, and its width.
    from: [f32; 4],
    width: f32,
    /// The matrix it is held by.
    held: Mat,
    /// The ball's middle, and the places of its skin.
    middle: [f32; 3],
    skin: Vec<[f32; 3]>,
    motion: u32,
    length: i32,
    at: i32,
    frame: i32,
    motes: Vec<OwnPart>,
    burst: OwnPart,
    /// The flashes: the frames until the next one, when this one started, its length.
    next_flash: i32,
    flash_from: i32,
    flash_for: i32,
}

/// 10001070: how strong a white flash is at its frame `n` of `frames`: whole at once, then fading.
fn flash(n: i32, frames: i32) -> Option<i32> {
    (n <= frames).then(|| if n < 2 { n << 7 } else { (frames - n + 1) * 0x80 / frames })
}

/// 10001000: how dark the picture is at a frame.
fn dark(frame: i32) -> Option<u8> {
    if DARK_ENDS + DARK_IN <= frame {
        return None;
    }
    Some(if frame <= DARK_IN {
        frame * DARK / DARK_IN
    } else if DARK_ENDS < frame {
        (DARK_ENDS - frame + DARK_IN) * DARK / DARK_IN
    } else {
        DARK
    } as u8)
}

/// How much red is over the body at a frame, of 128.
fn red(frame: i32) -> Option<i32> {
    let [starts, whole, goes, gone] = RED;
    match frame {
        f if f < starts || gone <= f => None,
        f if f < whole => Some((f - starts) * 0x80 / (whole - starts)),
        f if f < goes => Some(0x80),
        f => Some((gone - f) * 0x80 / (gone - goes)),
    }
}

/// How round the body is and how large the ball at a frame (of its width); none once it is a point.
fn ball(frame: i32) -> Option<(f32, f32)> {
    let at = frame - ROUND;
    if at < 0 {
        return Some((0.0, 0.0));
    }
    if SHRINKS <= at {
        return None;
    }
    let at = at as f32 / SHRINKS as f32;
    Some(((at * 2.0).min(1.0), 1.0 - at * at))
}

/// 0x4cc: a random number from 1 to 2.
fn from_one(h: &mut Host) -> f32 {
    let r = h.api.as_deref_mut().map_or(0, |a| a.effect_random());
    f32::from_bits((r & 0x7f_ffff) + 0x3f80_0000)
}

impl RolledUp {
    /// 10001340: the body's skin drawn into the ball: the shader's numbers, and the places the motes start from.
    fn roll(&mut self, h: &mut Host, round: f32, range: f32) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let [x, y, z] = self.middle;
        api.set_bone_param(self.body, "Ball_Center", [-x, -y, z, 1.0]);
        api.set_bone_param(self.body, "Ball_Range", [range; 4]);
        api.set_bone_param(self.body, "Ball_Rate", [round; 4]);
        let Some(standing) = api.standing_mesh(self.body) else {
            log::error!("GAP: effect 708: the body has no mesh to start its motes from");
            return;
        };
        self.skin.clear();
        for part in &standing.parts {
            let mut bone = part.bone;
            bone[12..15].iter_mut().for_each(|v| *v *= 1000.0);
            let m = mul(&self.held, &bone);
            for v in &part.vertices {
                let p = apply4(&m, [v[0], v[1], v[2], 1.0]);
                let off: [f32; 3] = std::array::from_fn(|k| p[k] - self.middle[k]);
                let far = f64::from(off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt() as f32;
                self.skin.push(std::array::from_fn(|k| {
                    off[k] / far * range * round + off[k] * (1.0 - round) + self.middle[k]
                }));
            }
        }
    }
}

impl Effect {
    /// 10001780 with 10001180.
    pub(super) fn rolled_start(&mut self, s: &mut RolledUp, h: &mut Host, id: u32) {
        let Some(api) = h.api.as_deref_mut() else { return };
        let slot = id as u8;
        let body = api.chr_handle(slot);
        let held = api.chr_root(body);
        if held.is_none() {
            log::error!("GAP: effect 708: the body has no matrix yet to be held by");
        }
        *s = RolledUp {
            id,
            slot,
            body,
            facing: i32::from(turns(api.battle_facing(slot)) as i16),
            from: api.home_place_now(slot),
            width: api.chr_width(slot),
            held: held.unwrap_or(IDENTITY),
            motes: vec![OwnPart::default(); MOTES],
            ..RolledUp::default()
        };
    }

    fn rolled_sound(&self, h: &mut Host, n: u32) {
        let sound = EffectSound::of(&self.space, relocate::oef2_get(&self.space, self.layout.oef2, 6, n));
        if let Some(api) = h.api.as_deref_mut() {
            api.sound_on(sound, 0x40, 0x100);
        }
    }

    /// 10001880.
    pub(super) fn rolled_run(&mut self, s: &mut RolledUp, h: &mut Host) {
        if !s.ready.step(h, s.id) {
            return;
        }
        let frame = s.frame;
        if frame == 0 {
            if let Some(api) = h.api.as_deref_mut() {
                for beside in 1..=2 {
                    api.set_visible(s.slot + beside, 1, 0);
                }
                api.set_texture_base(s.body, false, -1, 0x3c00);
                api.set_texture_base(s.body, true, -1, 12000);
                api.clut_copy(s.body, true);
            }
            self.rolled_sound(h, 0);
            if let Some(api) = h.api.as_deref_mut() {
                api.hsv_make(s.body);
            }
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        let paling = frame - PALES;
        if 0 < paling && paling <= PALE {
            let n = paling * 0xff / PALE;
            api.hsv_set(s.body, 0, -n, n, 0);
        }
        if frame == 0 {
            (s.motion, s.at) = (LEAVES, 0);
            s.length = api.effect_motion(s.slot, LEAVES);
        }
        if frame < BURSTS {
            let along = frame as f32 / WAY;
            let turn = turn_y((-0x8000 - s.facing) as u32);
            let to = apply4(&turn, [along * AHEAD, 0.0, 0.0, 1.0]);
            s.middle = [to[0] + s.from[0], s.from[1] - along * ABOVE, to[2] + s.from[2]];
        }
        s.held[12..15].copy_from_slice(&s.middle);
        s.held[15] = 1.0;
        api.set_org(s.body, Some(s.held));
        if s.motion == LEAVES && s.at == s.length {
            (s.motion, s.at) = (HANGS, 0);
            s.length = api.effect_motion(s.slot, HANGS);
        }
        if let Some((round, size)) = ball(frame) {
            s.roll(h, round, size * s.width);
        }
        if frame < MOTES_END && frame % MOTES_EVERY == 0 && !s.skin.is_empty() {
            for k in 0..MOTES {
                if s.motes[k].on {
                    continue;
                }
                let at = s.skin[(s.skin.len() as f32 * (from_one(h) - 1.0)) as usize];
                let turn = ((from_one(h) - 1.0) * 65536.0) as i32;
                let size = (from_one(h) - 1.0) * 0.075 + 0.15;
                let mut part = self.event_part(h, MOTE);
                part.place = place_block(at, [0, turn, 0], size);
                s.motes[k] = OwnPart { part, on: true };
            }
        }
        if frame == BURSTS {
            self.rolled_sound(h, 1);
            let mut part = self.event_part(h, BURST);
            part.place = place_block(s.middle, [0; 3], 1.0);
            s.burst = OwnPart { part, on: true };
        }
        s.at += 1;
    }

    /// 10001f80.
    pub(super) fn rolled_draw(&mut self, s: &mut RolledUp, h: &mut Host) {
        let frame = s.frame;
        if 0 < frame
            && let Some(there) = dark(frame)
        {
            let dark = Flash::new([0, 0, 0, there], 0x44, 0, Some(self.magic));
            self.render.push(RenderCall::Flash(dark));
        }
        if let Some(there) = red(frame) {
            self.rolled_red(s, h, there);
        }
        let flashing = frame - FLASHES;
        if (0..FLASHES_FOR).contains(&flashing) {
            if s.next_flash == 0 && flashing < FLASHES_START {
                s.flash_from = flashing;
                s.flash_for = ((from_one(h) - 1.0) * 20.0 + 10.0) as i32;
                s.next_flash = ((from_one(h) - 1.0) * 20.0 + s.flash_for as f32) as i32;
            }
            s.next_flash -= 1;
            let n = flashing - s.flash_from;
            if 0 < n {
                flash(n, s.flash_for).into_iter().for_each(|there| white_flash(h, there));
            }
        }
        for p in s.motes.iter_mut().chain([&mut s.burst]) {
            p.on = p.on && self.reaper_placed(&mut p.part, h);
        }
        if BURSTS < frame {
            flash(frame - BURSTS, LAST_FLASH).into_iter().for_each(|there| white_flash(h, there));
            if !s.burst.on
                && let Some(api) = h.api.as_deref_mut()
            {
                api.set_texture_base(s.body, false, -1, -1);
                api.set_texture_base(s.body, true, -1, -1);
                api.clut_copy(s.body, false);
                api.set_org(s.body, None);
                api.set_visible(s.slot, 1, 0);
                api.end_motion(s.slot, 0);
                api.effect_done(s.id);
            }
        }
        if h.ticking {
            s.frame += 1;
        }
    }

    /// The file's texture over the body in red, turning about X.
    fn rolled_red(&mut self, s: &RolledUp, h: &Host, there: i32) {
        let words = relocate::oef2_get(&self.space, self.layout.oef2, 2, 0);
        let texture = Texture::from_words(self.space.u32(words), self.space.u32(words + 4));
        let Some(body) = h.api.as_deref().and_then(|api| api.body_key(s.body)) else { return };
        self.render.push(RenderCall::Specular(Box::new(SpecularDraw {
            last: false,
            body,
            mode: 0,
            texture,
            parameters: SpecularParameters {
                uv_offset: [0.0; 2],
                float1: there as f32 * 0.007_812_5,
                matrix: turn_x((s.frame << 10) as u32),
                vector1: Some([1.0, 0.0, 0.0, there as f32 * 0.007_812_5]),
                vector2: [texture.width as f32, texture.height as f32, 1.0, 0.0],
                lit: None,
            },
        })));
    }

    /// 10001830 (which frees the copies alone: the parts are over by then, but for a stopped effect's).
    pub(super) fn rolled_stop(&mut self, s: &mut RolledUp, h: &mut Host) {
        for p in s.motes.iter_mut().chain([&mut s.burst]).filter(|p| p.on) {
            self.event_part_free(h, &mut p.part);
            p.on = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0708.dll")).unwrap();
        let e = Effect::load(708, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for record in [MOTE, BURST] {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + record * 4), 0, "record {record}");
        }
        assert_ne!(relocate::oef2_get(&e.space, e.layout.oef2, 2, 0), 0);
    }

    #[test]
    fn it_darkens_reddens_and_rolls_up_in_time() {
        assert_eq!([1, 0x5a, 0x100, 0x1cc + 0x59].map(dark), [Some(0), Some(0x58), Some(0x58), Some(0)]);
        assert_eq!(dark(0x1cc + 0x5a), None);
        assert_eq!([14, 15, 0x69, 0x78, 0x78 + 100].map(red), [None, Some(0), Some(0x80), Some(0x80), None]);
        assert_eq!(ball(0), Some((0.0, 0.0)));
        assert_eq!(ball(ROUND), Some((0.0, 1.0)));
        assert_eq!(ball(ROUND + SHRINKS / 2), Some((1.0, 0.75)));
        assert_eq!(ball(ROUND + SHRINKS), None);
        assert_eq!([1, 2, 12].map(|n| flash(n, 12)), [Some(0x80), Some(0x75), Some(10)]);
        assert_eq!(flash(13, 12), None);
    }
}
