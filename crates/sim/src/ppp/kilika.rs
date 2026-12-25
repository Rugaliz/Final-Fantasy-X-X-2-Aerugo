//! 0249 (klyt0100, after the battle with Geneaux): the body of actor 0x14 bursts. Six parts on it, its shell swelling at
//! six places until they reach their full size, motes streaming from its element 0x45, a screen fade, the scene dimmed;
//! the end waits for the motions, the parts and the shells, and hides the body. Decompile: work/decomp/magic0249.
//! 0562 (ssbt0200: Sinspawn Genais's end) is the same on the battle slot that dies, with motions of its own.

use super::battle_magic::{Callback, Job, Toolkit, element_frame, element_point};
use super::driver::{Effect, Host};
use super::overdrives::{Fade, OverdriveState, motion, turned};
use super::relocate;
use super::sdk::TaskEnd;
use super::timeline::SpritePool;
use std::f32::consts::PI;

const MOTIONS: u32 = 0x1000_7088;
const SOUNDS: u32 = 0x1000_70d8;
/// The shells' places on the body's model (four floats each).
const PLACES: u32 = 0x1000_7108;
/// The element the first burst and the motes come from.
const MOUTH: u32 = 0x45;
/// The frames between the shells starting and their growing to full size, and that size.
const SWELL: i32 = 0x50;
const FULL: f32 = 100.0;

/// One place the shell swells at: up and down over some frames, then up until it is full.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shell {
    place: [f32; 3],
    size: f32,
    most: f32,
    left: i32,
    frames: i32,
    growing: bool,
}

/// What the effect keeps beside the toolkit's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Burst {
    shells: [Shell; 6],
    /// The sixth part started (10246e68); its frame 0x50 came (10246e6c).
    started: bool,
    grow: bool,
    /// The three streams of motes: the frames before each, and left.
    motes: [(i32, i32); 3],
}

impl Effect {
    /// 100013e0.
    pub(super) fn burst_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let handle = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return };
        let at = api.chr_position(handle);
        let yaw = turned(api.chr_facing(handle));
        // (Record, scale, delay, how far over the body's place, how far ahead.)
        for (record, scale, delay, over, ahead) in [
            (3, 0x1000_6300, 10, 30.0, 0.0),
            (3, 0x1000_6300, 0x23, 30.0, 0.0),
            (1, 0x1000_6310, 0x62, 0.0, 0.0),
            (4, 0x1000_62fc, 0x76, 10.0, -20.0),
            (5, 0x1000_630c, 0xa8, 20.0, -5.0),
            (2, 0x1000_6304, 0xd0, 12.0, -7.0),
        ] {
            let callback = match record {
                1 => Some(Callback::BurstBody),
                2 => Some(Callback::BurstShells),
                _ => None,
            };
            let scale = self.file_f32(scale);
            let mut p = self.start_sdk_part(h, record, scale, 0, callback);
            p.delay = delay;
            if record == 1 {
                // (Placed by the body's element when it starts.)
                p.origin[0] = 500.0;
            } else {
                p.offset = [at[0], at[1] - over, at[2], 1.0];
                p.turn[1] = yaw;
                p.origin[2] = ahead;
            }
            t.frame.parts.push(p);
            t.frame.list_part(t.frame.parts.len() - 1);
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.set_surface(handle, 1);
            api.set_texture_base(handle, false, -1, 0x3c00);
            api.set_texture_base(handle, true, -1, 12000);
            api.chr_bit13(handle, true);
        }
        log::trace!(
            "effect 249: the copy of the body's PS2 models (803360) is read by nothing in the remaster"
        );
        if let Some(m) = h.et.as_deref_mut() {
            m.status_hold(handle);
        }
        let shells = std::array::from_fn(|k| Shell {
            place: std::array::from_fn(|c| self.space.f32(PLACES + 0x10 * k as u32 + 4 * c as u32)),
            size: 0.0,
            most: 0.0,
            left: 1,
            frames: 0,
            growing: false,
        });
        let sounds = self.file_sounds(&mut t.frame, SOUNDS);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        od.fades.push(Fade {
            from: [0x40, 0x40, 0x40, 0x80],
            to: [0x40, 0x40, 0x40, 0],
            delay: 0,
            left: 0x18,
            frames: 0x18,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        // The scene to 0.45 (its green to a half) over 90 frames, back over 90 from frame 0x15e.
        self.add_light(t, 1.0, 0.45, 0x5a, 0);
        self.add_light(t, 0.45, 1.0, 0x5a, 0x15e);
        let n = t.lights.len();
        t.lights[n - 2].to[1] = 0.5;
        t.lights[n - 1].from[1] = 0.5;
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.motions = motion(t, MOTIONS, u16::from(t.frame.targets.actor));
        od.sprites = Some(SpritePool::with_size(0x100));
        od.burst = Some(Box::new(Burst {
            shells,
            started: false,
            grow: false,
            motes: [(0, 0x19), (0x3c, 0x1a), (0x69, 0xc)],
        }));
        t.frame.tasks.add(1, Job::SpriteParams);
        for n in 0..3 {
            t.frame.tasks.add(0, Job::BurstMotes(n));
        }
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::BurstEnd);
    }

    /// 10001b20: a stream of motes: each frame one still and turning before the element, three drifting about it.
    pub(super) fn burst_motes(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let Some(s) = od.burst.as_mut().map(|b| &mut b.motes[n]) else { return TaskEnd::Free };
        if s.0 != 0 {
            s.0 -= 1;
            return TaskEnd::Keep;
        }
        s.1 -= 1;
        if s.1 == 0 {
            return TaskEnd::Free;
        }
        let Some(mut pool) = od.sprites.take() else { return TaskEnd::Free };
        for k in 0..4 {
            let Some(i) = pool.take() else { break };
            let still = k == 0;
            let shape = relocate::oef2_get(&self.space, self.layout.oef2, 9, u32::from(!still));
            let about = if still {
                [1200.0, 0.0, 0.0, 1.0]
            } else {
                let y = self.reel_random(h, 500.0);
                [1200.0, y, self.reel_random(h, 500.0), 1.0]
            };
            let at = h.api.as_deref().and_then(|a| element_point(a, handle, MOUTH, about));
            let Some(at) = at else {
                log::error!("GAP: effect 249: the body its motes come from has no matrices yet");
                break;
            };
            let drift = if still { [0.0; 3] } else { std::array::from_fn(|_| self.reel_random(h, 0.3)) };
            let angle = self.reel_random(h, PI);
            let m = &mut pool.sprites[i];
            m.shape = shape;
            m.animating = true;
            m.frame = -1;
            m.frame_time = 0x200;
            m.position = at;
            m.velocity = drift;
            m.acceleration = [0.0; 3];
            m.angle = angle;
            m.scale = if still { 0.5 } else { 0.1 };
            m.life = 0x20;
            m.fade_frames = 0;
            m.colour_to[3] = 0x40;
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.sprites = Some(pool);
        }
        TaskEnd::Keep
    }

    /// 10001f30: the shells' sizes on the body's model; true once every one is full.
    /// (The remaster gives its shader the places as the PS2's model had them, a hundred times the units of its own: none of
    /// the holes meets the body, there as here, and the body goes all at once at the end.)
    fn burst_shells(&mut self, b: &mut Burst, handle: u32, h: &mut Host) -> bool {
        if !b.started {
            return false;
        }
        let mut full = true;
        for (k, s) in b.shells.iter_mut().enumerate() {
            if s.growing {
                s.size += 0.75;
                if s.size > FULL {
                    s.size = FULL;
                } else {
                    full = false;
                }
            } else {
                full = false;
                s.left -= 1;
                if s.left == 0 {
                    s.most = self.reel_unit(h, 20.0) + 20.0;
                    s.frames = h.crt.rand() % 0x15 + 0x14;
                    s.left = s.frames;
                    s.growing = b.grow;
                }
                let left = s.left as f32 / s.frames as f32;
                let gone = 1.0 - left;
                s.size = gone * left * 2.0 * s.most + gone * gone * 0.0 + left * left * 0.0;
            }
            if let Some(api) = h.api.as_deref_mut() {
                let [x, y, z] = s.place;
                api.set_bone_param(handle, &format!("sphere{k}"), [x, y, z, s.size / 2.5]);
            }
        }
        full
    }

    /// 10001a20: the motions, the shells, the parts; all done, the body let go and hidden.
    pub(super) fn burst_end(&mut self, t: &mut Toolkit, h: &mut Host) -> bool {
        let handle = t.frame.targets.attacker_handle;
        let Some(mut od) = t.overdrive.take() else { return true };
        let moved = self.step_motions(t, &mut od, h);
        let Some(mut b) = od.burst.take() else {
            t.overdrive = Some(od);
            return true;
        };
        let full = self.burst_shells(&mut b, handle, h);
        t.overdrive = Some(od);
        let mut frame = std::mem::take(&mut t.frame);
        let none = self.update_sdk_parts(&mut frame, h, |e, f, h, i, c| match c {
            // 10001ea0, then 10001ed0 at its frame 0x50.
            Callback::BurstShells if !b.started => {
                b.started = true;
                f.parts[i].callback_frame = SWELL;
            }
            Callback::BurstShells => b.grow = true,
            // 10001d70: the part by the element's matrix, at a point ahead of it.
            Callback::BurstBody => {
                let api = h.api.as_deref();
                let frame = api.and_then(|a| element_frame(a, handle, MOUTH));
                let at = api.and_then(|a| element_point(a, handle, MOUTH, [600.0, 0.0, 0.0, 1.0]));
                let (Some(m), Some(at)) = (frame, at) else {
                    log::error!("GAP: effect 249: the body its burst stands at has no matrices yet");
                    return;
                };
                let p = &mut f.parts[i];
                p.offset = at;
                p.matrix = m;
                p.mode = 2;
            }
            c => e.toolkit_callback(f, h, i, c),
        });
        t.frame = frame;
        if let Some(od) = t.overdrive.as_mut() {
            od.burst = Some(b);
        }
        if !(none && moved && full) {
            return false;
        }
        if let Some(m) = h.et.as_deref_mut() {
            m.status_release(handle);
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.chr_bit13(handle, false);
            api.set_texture_base(handle, false, -1, -1);
            api.set_texture_base(handle, true, -1, -1);
            if t.frame.targets.actor {
                api.hide_effect(handle, true);
            } else {
                // 0249: 0x4a0 MsSetMonVisible; 0562: 0x3b8 MsSetChrVisibleAppear.
                api.set_visible(t.frame.targets.attacker, if self.magic == 562 { 1 } else { 2 }, 0);
            }
            api.clear_bone_params();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file holds what the set-up reads: five part records, the motes' two shapes, the shells' places, its motions.
    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0249.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(249, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let records = e.space.u32(e.group + 0x10);
        assert!((1..6).all(|k| e.space.u32(records + 4 * k) != 0));
        for n in 0..2 {
            let shape = relocate::oef2_get(&e.space, e.layout.oef2, 9, n);
            assert!((1..64).contains(&e.space.u16(shape + 6)), "shape {n}");
        }
        // (Each a place in the model's units, w 1, none of them its origin.)
        for k in 0..6 {
            let p: [f32; 4] = std::array::from_fn(|c| e.space.f32(PLACES + 0x10 * k + 4 * c as u32));
            assert!(p[3] == 1.0 && p[1] < -400.0 && p[1] > -4000.0, "shell {k}: {p:?}");
        }
        assert_eq!(e.space.u32(MOTIONS), 0x1066_1013);
        assert_eq!([0, 12, 24, 36].map(|o| e.space.u32(SOUNDS + o)), [2, 3, 2, 5]);
        let scales = [0x1000_6300, 0x1000_6310, 0x1000_62fc, 0x1000_630c, 0x1000_6304];
        assert_eq!(scales.map(|a| e.space.f32(a)), [0.06, 0.6, 0.03, 0.52, 0.32]);
    }
}
