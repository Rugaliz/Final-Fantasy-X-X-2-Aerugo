//! The water surface the scripts set (0212 / c02f: the camera water check and its height; 0114 forces the
//! state; 022e the map effects seen only under water). The shapes' draw (AtelExecDrawShape 88d4f0 → 872c90)
//! works out whether the camera is under water (AtelUpdateWaterStatus 871e50); the next frame, after the
//! positional sounds (872bd0 → 8682f0), the event's own positional sounds step and the under-water switch
//! (865740) follows the state: the save's +0x28 byte, the event's background sounds (AtelEventKickBGSep 865780)
//! and the map effects (AtelEventExecBGVolumeInWater 8682a0, despite its name).

use aerugo_script::memory::{Memory, Place};

use super::FieldState;
use super::pos_sound::Slot;
use super::sound::sound_volume;
use crate::workers::{holds, scene, state};

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32_at(d: &[u8], at: usize) -> f32 {
    u32_at(d, at).map_or(0.0, f32::from_bits)
}

/// The save's under-water byte (+0x28) and the map's (+0x29).
const SAVE_UNDER_WATER: usize = 0x28;
const SAVE_MAP_UNDER_WATER: usize = 0x29;

/// AtelUpdateWaterStatus (871e50): outside a battle the map package's +4 word (yiGetMapStatus 908dd0, −1 without
/// a package) sets the save's +0x29 to its bit 0, and with that byte the camera counts as under water. Otherwise,
/// with the camera water check on, it is under water when the camera's y (MsCameraGetPosNow side 1; y grows
/// downwards) is at or below the surface height (unordered: not).
pub fn update_status(g: &mut FieldState, save: &mut [u8]) {
    if g.battle.is_none() {
        let status = g.map_package.as_deref().and_then(|vpa| u32_at(vpa, 4)).map_or(-1, |w| w as i32);
        if status >= 0
            && let Some(b) = save.get_mut(SAVE_MAP_UNDER_WATER)
        {
            *b = (status & 1) as u8;
        }
        if save.get(SAVE_MAP_UNDER_WATER).is_some_and(|&b| b != 0) {
            g.workers.sys.camera_under_water = true;
            return;
        }
    }
    if g.workers.sys.scene & scene::CAMERA_WATER_CHECK == 0 {
        g.workers.sys.camera_under_water = false;
        return;
    }
    let camera_y = g.cam.shown_output(1)[1];
    g.workers.sys.camera_under_water = g.workers.sys.water_surface_height <= camera_y;
}

/// 8682f0, each frame after the positional sounds: with the block on, the frame count running, no battle end
/// holding and no battle, the event's positional sounds (the script header's table +0x2c, its +0x24: a count,
/// then 0x3c-byte entries — the source description, then the slot: sound, source, place or worker, second point,
/// pan and volume) take their volume and pan (AtelCalcSound2(slot, 0, the frame count)), then the under-water
/// switch follows the forced state (0114) or the camera's.
pub fn frame(g: &mut FieldState, mem: &mut Memory) {
    let sys = &g.workers.sys;
    if sys.state & state::ON == 0
        || mem.script.is_empty()
        || sys.state & state::COUNT_FRAMES == 0
        || sys.holds & holds::BATTLE_END != 0
        || g.battle.is_some()
    {
        return;
    }
    let frames = sys.frames;
    let scene_id = g.scene.unwrap_or(0);
    let story = mem.global[0].get(0xbec..0xbee).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let list = u32_at(&mem.script, 0x2c)
        .filter(|&t| t != 0)
        .and_then(|t| u32_at(&mem.script, t as usize + 0x24))
        .filter(|&l| l != 0)
        .map(|l| l as usize);
    if let Some(list) = list {
        let count = u32_at(&mem.script, list).map_or(0, |n| n as i32);
        for i in 0..count.max(0) as usize {
            let source = list + 4 + i * 0x3c;
            let at = source + 0x18;
            let d = &mem.script;
            let slot = Slot {
                sound: u32_at(d, at).map_or(0, |v| v as i32),
                source: Some(Place::Script(source)),
                place: [f32_at(d, at + 8), f32_at(d, at + 0xc), f32_at(d, at + 0x10)],
                worker: d.get(at + 8..at + 10).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])),
                second: [f32_at(d, at + 0x14), f32_at(d, at + 0x18), f32_at(d, at + 0x1c)],
                pan: d.get(at + 0x20).copied().unwrap_or(0),
                volume: d.get(at + 0x21).copied().unwrap_or(0),
            };
            let kept =
                g.pos_sounds.calc_slot(slot, false, frames, mem, &g.workers, scene_id, story, &mut g.sound);
            if let Some((pan, volume)) = kept
                && let Some(b) = mem.script.get_mut(at + 0x20..at + 0x22)
            {
                b.copy_from_slice(&[pan, volume]);
            }
        }
    }
    let flags = g.workers.sys.scene;
    let under = if flags & scene::FORCE_UNDERWATER != 0 {
        flags & scene::FORCED_UNDERWATER_VALUE != 0
    } else {
        g.workers.sys.camera_under_water
    };
    let Memory { script, global, .. } = mem;
    switch(g, script, &mut global[0], under);
}

/// 865740: a change of the save's +0x28 byte kicks the event's background sounds and the under-water map effects.
fn switch(g: &mut FieldState, script: &[u8], save: &mut [u8], under: bool) {
    let Some(kept) = save.get_mut(SAVE_UNDER_WATER) else { return };
    if *kept == u8::from(under) {
        return;
    }
    *kept = u8::from(under);
    kick_background(g, script, under);
    effects_in_water(g, under);
}

/// AtelEventKickBGSep (865780): of the event's background sounds (the header's table +0x2c, its +0xc: a count, then
/// (sound, flags)) those with flag 2 follow the water. One starts (SndSepPlay(sound, 0x3f, 0x7f)) when the frame
/// count runs past 3 and its flag 0x100 asks for it above water or 0x200 under it. A flag 0x80 sound plays
/// under water (88c830 before it, without flag 0x40, only reads the save) and stops above it (SndSepStop); the
/// others not starting go to 0x3f under water and 0x7f above it over 12 frames, unless flag 0x40.
fn kick_background(g: &mut FieldState, script: &[u8], under: bool) {
    let Some(list) = u32_at(script, 0x2c)
        .filter(|&t| t != 0)
        .and_then(|t| u32_at(script, t as usize + 0xc))
        .filter(|&l| l != 0)
        .map(|l| l as usize)
    else {
        return;
    };
    let count = u32_at(script, list).map_or(0, |n| n as i32);
    let sys = &g.workers.sys;
    let running = sys.scene & scene::ENCOUNTERS_ON != 0 && (sys.frames as u32) > 3;
    for i in 0..count.max(0) as usize {
        let sound = u32_at(script, list + 4 + i * 8).map_or(0, |v| v as i32);
        let flags = u32_at(script, list + 8 + i * 8).unwrap_or(0);
        if flags & 2 == 0 {
            continue;
        }
        let starts = running && ((flags & 0x100 != 0 && !under) || (flags & 0x200 != 0 && under));
        if flags & 0x80 != 0 {
            if !under {
                g.sound.stop_sequence(sound);
                if !starts {
                    continue;
                }
            }
        } else if !starts {
            if flags & 0x40 == 0 {
                sound_volume(&mut g.sound, sound, 12, if under { 0x3f } else { 0x7f });
            }
            continue;
        }
        g.sound.play_simple(sound, 0x3f, 0x7f);
    }
}

/// AtelEventExecBGVolumeInWater (8682a0): each map effect 022e named (not −1) shows under water — started again
/// (pppFpIDon 729700: state 0, mode 0) and its flag 0x10 cleared (pppFpIDdispOn 7295b0) — and above water takes
/// flag 0x10 (pppFpIDdispOff 729570).
fn effects_in_water(g: &mut FieldState, under: bool) {
    for id in g.globals.underwater_effects {
        if id < 0 {
            continue;
        }
        let id = i32::from(id as i16);
        if under {
            g.map_effects.each(id, |e| {
                e.state = 0;
                e.mode = 0;
            });
        }
        super::map_fx::set_flag_10(g, id, !under);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An event file whose background table (+0x2c → +0xc) lists `sounds` as (sound, flags).
    fn event_with(sounds: &[(u32, u32)]) -> Vec<u8> {
        let mut d = vec![0u8; 0x100];
        d[0x2c..0x30].copy_from_slice(&0x40u32.to_le_bytes());
        d[0x4c..0x50].copy_from_slice(&0x60u32.to_le_bytes());
        d[0x60..0x64].copy_from_slice(&(sounds.len() as u32).to_le_bytes());
        for (i, &(s, f)) in sounds.iter().enumerate() {
            d[0x64 + i * 8..0x68 + i * 8].copy_from_slice(&s.to_le_bytes());
            d[0x68 + i * 8..0x6c + i * 8].copy_from_slice(&f.to_le_bytes());
        }
        d
    }

    #[test]
    fn camera_below_the_surface_is_under_water() {
        let mut g = FieldState::default();
        let mut save = vec![0u8; 0x40];
        g.workers.sys.water_surface_height = 10.0;
        update_status(&mut g, &mut save);
        assert!(!g.workers.sys.camera_under_water, "the check is off");
        g.workers.sys.scene |= scene::CAMERA_WATER_CHECK;
        g.workers.sys.water_surface_height = f32::NAN;
        update_status(&mut g, &mut save);
        assert!(!g.workers.sys.camera_under_water, "unordered");
        g.workers.sys.water_surface_height = g.cam.shown_output(1)[1];
        update_status(&mut g, &mut save);
        assert!(g.workers.sys.camera_under_water, "at the surface");
        // The map package's bit 0 puts the camera under water outside battles.
        let mut vpa = vec![0u8; 8];
        vpa[4] = 1;
        g.map_package = Some(vpa.into());
        g.workers.sys.scene = 0;
        update_status(&mut g, &mut save);
        assert!(g.workers.sys.camera_under_water);
        assert_eq!(save[SAVE_MAP_UNDER_WATER], 1);
    }

    #[test]
    fn the_switch_kicks_the_background_sounds_once() {
        let mut g = FieldState::default();
        let script = event_with(&[(0x10, 2), (0x11, 0x82), (0x12, 0x42), (0x13, 0x202), (0x14, 0)]);
        let mut save = vec![0u8; 0x40];
        g.workers.sys.scene |= scene::ENCOUNTERS_ON;
        g.workers.sys.frames = 4;
        switch(&mut g, &script, &mut save, true);
        let got: Vec<(u32, [i32; 4])> = g.sound.cmds.iter().map(|c| (c.id, c.args)).collect();
        assert_eq!(
            got,
            vec![(0x3c, [0x10, 0x3f, 12, 0]), (0x33, [0x11, 0x7f, 0x3f, 0]), (0x33, [0x13, 0x7f, 0x3f, 0])]
        );
        assert_eq!(save[SAVE_UNDER_WATER], 1);
        g.sound.cmds.clear();
        switch(&mut g, &script, &mut save, true);
        assert!(g.sound.cmds.is_empty(), "no change, no kick");
        switch(&mut g, &script, &mut save, false);
        let got: Vec<(u32, [i32; 4])> = g.sound.cmds.iter().map(|c| (c.id, c.args)).collect();
        assert_eq!(
            got,
            vec![(0x3c, [0x10, 0x7f, 12, 0]), (0x36, [0x11, 0, 0, 0]), (0x3c, [0x13, 0x7f, 12, 0])]
        );
    }

    #[test]
    fn the_named_map_effects_show_only_under_water() {
        let mut d = vec![0u8; 0x200];
        d[..4].copy_from_slice(b"MAP1");
        d[0x38..0x3c].copy_from_slice(&0x40u32.to_le_bytes());
        d[0x44..0x46].copy_from_slice(&2u16.to_le_bytes());
        d[0x40 + 0x64..0x40 + 0x66].copy_from_slice(&7i16.to_le_bytes());
        d[0x40 + 0x50..0x40 + 0x54].copy_from_slice(&9u32.to_le_bytes());
        let mut g = FieldState::default();
        g.map_effects = super::super::map_fx::MapEffects::from_map_package(&d);
        g.map_effects.0[0].mode = 1;
        effects_in_water(&mut g, true);
        assert_eq!((g.map_effects.0[0].state, g.map_effects.0[0].mode), (9, 1), "none named");
        g.globals.underwater_effects = [7, -1, -1, -1];
        effects_in_water(&mut g, false);
        assert!(g.map_effects.0[0].flags & super::super::map_fx::FLAG_10 != 0);
        assert!(g.map_effects.0[1].flags & super::super::map_fx::FLAG_10 == 0);
        effects_in_water(&mut g, true);
        let e = g.map_effects.0[0];
        assert_eq!((e.state, e.mode, e.flags & super::super::map_fx::FLAG_10), (0, 0, 0));
    }
}
