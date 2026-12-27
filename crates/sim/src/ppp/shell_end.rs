//! 0353 (dome0600, after the battle with Yunalesca): the body of actor 0x14 goes. The light down and the lights out but
//! one, a light running over the body, parts about it, its colours gone pale, a burst that fades, the picture shaken; then
//! the body goes from a centre outward (the engine's own effect on its materials, [`super::Surface`] 1), and the light
//! comes back. The family of 0672 ([`super::overdrives::HueFade`]). Decompile: work/decomp/magic0353.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{Fade, HueFade, LightRamps, OverdriveState, Shake, turned};
use super::relocate;
use super::sdk::{Task, TaskEnd};
use super::timeline::Script;
use crate::chr::elements::{IDENTITY, apply4, rot_y};

/// Its tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellJob {
    /// 10001900 (kind 1): the timeline and the motions; at its end the body as it was.
    Timeline,
    /// 10001b70 (kind 0): the light over the body.
    Light,
    /// 10002300 (kind 1): its colours.
    Hue,
    /// 10002840 (kind 0): how much of it is gone.
    Going,
    /// 10001940 (kind 2): the parts, the end.
    Parts,
}

/// Its timeline's functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellStep {
    /// 10001ce0.
    Dark,
    /// 10002180.
    Light,
    /// 10002200, each frame.
    Spawn,
    /// 10002390.
    Hue,
    /// 10002460.
    Burst,
    /// 10002580.
    Shake,
    /// 10002950.
    Go,
    /// 10002aa0.
    LightBack,
    /// 10002e00.
    Over,
}

impl ShellStep {
    pub fn of(function: u32) -> Option<ShellStep> {
        Some(match function {
            0x1000_1ce0 => ShellStep::Dark,
            0x1000_2180 => ShellStep::Light,
            0x1000_2200 => ShellStep::Spawn,
            0x1000_2390 => ShellStep::Hue,
            0x1000_2460 => ShellStep::Burst,
            0x1000_2580 => ShellStep::Shake,
            0x1000_2950 => ShellStep::Go,
            0x1000_2aa0 => ShellStep::LightBack,
            0x1000_2e00 => ShellStep::Over,
            _ => return None,
        })
    }
}

/// What it keeps beside the family's block (+0x13ac..): the centre the body goes from and its size, the size it swells to
/// first, the frames left and in all of that, whether it grows for good; whether its task runs; the burst's part.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Shell {
    centre: [f32; 3],
    size: f32,
    most: f32,
    left: i32,
    frames: i32,
    growing: bool,
    runs: bool,
    burst: Option<usize>,
}

/// The centre in the space of the body's last model part.
const CENTRE: [f32; 4] = [0.0, 0.0, -90000.0, 1.0];
/// How fast it grows for good, and its full size.
const GROWS: f32 = f32::from_bits(0x3eb3_3333);
const FULL: f32 = 190.0;
/// The light's texture (kind 2), its scroll a frame, its frames in and out.
const LIGHT_TEXTURE: u32 = 12;
const LIGHT_SCROLL: f32 = f32::from_bits(0x3c75_c28f);
const LIGHT_IN: i32 = 0x78;
const LIGHT_OUT: i32 = 0xb9;
/// The frames of its colours' change; of the light's back; of the picture's shake.
const PALE: i32 = 0x50;
const LIGHTS_BACK: i32 = 0x1e;
const SHAKES: i32 = 0x55;
/// The four flashes' delays and frames.
const FLASHES: [(i32, i32); 4] = [(0, 0x3c), (0x41, 0xf), (0x50, 0xf), (0x6e, 0x3c)];

fn flash(delay: i32, frames: i32) -> Fade {
    Fade { from: [0xff, 0xff, 0xff, 0x80], to: [0; 4], delay, left: frames, frames, hold: 0, blend: 0x48 }
}

impl Effect {
    /// 10002e60 (the toolkit's start before it).
    pub(super) fn shell_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        let handle = t.frame.targets.attacker_handle;
        let mut hf = HueFade::with_pool();
        if let Some(api) = h.api.as_deref_mut() {
            hf.facing = turned(api.chr_facing(handle));
            let at = api.chr_position(handle);
            hf.place = [at[0], api.chr_ground(handle), at[2], 1.0];
            for base in [(0x3c00, 12000), (-1, -1)] {
                api.set_texture_base(handle, false, -1, base.0);
                api.set_texture_base(handle, true, -1, base.1);
            }
            api.set_calc_norm(handle, true);
            api.clut_copy(handle, true);
            api.hsv_make(handle);
            api.display_set(4);
        }
        od.hue = Some(Box::new(hf));
        od.shell = Some(Shell::default());
        od.lights = self.temple_lights_init(h).map(Box::new);
        od.motions.done = true;
        od.script = Script { pc: od.layout.script, ..Script::default() };
        t.frame.tasks.add(1, Job::Shell(ShellJob::Timeline));
        t.frame.tasks.add(1, Job::LightRamps);
        t.frame.tasks.add(2, Job::Shell(ShellJob::Parts));
    }

    pub(super) fn shell_job(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        task: &mut Task<Job>,
        job: ShellJob,
    ) -> TaskEnd {
        let _ = task;
        match job {
            ShellJob::Timeline => self.shell_timeline(t, h),
            ShellJob::Light => self.shell_light(t, h),
            ShellJob::Hue => self.shell_hue(t, h),
            ShellJob::Going => self.shell_going(t, h),
            ShellJob::Parts => {
                let none = self.toolkit_parts(t, h);
                let ended = t.overdrive.as_ref().and_then(|od| od.hue.as_ref()).is_some_and(|hf| hf.ended);
                if none
                    && ended
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.effect_done(t.id);
                }
                TaskEnd::Keep
            }
        }
    }

    fn shell_timeline(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let ended = self.step_overdrive_script(t, &mut od, h);
        self.step_motions(t, &mut od, h);
        if ended {
            if let Some(hf) = od.hue.as_mut() {
                hf.ended = true;
            }
            // 10001a70: the lights as they were (their task over), the body's palettes, normals and binds, its own materials.
            let handle = t.frame.targets.attacker_handle;
            let lights = od.lights.take();
            if let Some(api) = h.api.as_deref_mut() {
                if let Some(l) = lights {
                    l.put_back(api);
                }
                api.clut_copy(handle, false);
                api.set_calc_norm(handle, false);
                api.chr_bit13(handle, false);
                api.clear_bone_params();
            }
            if let Some(m) = h.et.as_deref_mut() {
                m.status_release(handle);
            }
        }
        t.overdrive = Some(od);
        if ended { TaskEnd::Free } else { TaskEnd::Keep }
    }

    pub(super) fn shell_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: ShellStep,
    ) {
        match step {
            ShellStep::Dark => {
                for (delay, frames) in FLASHES {
                    od.fades.push(flash(delay, frames));
                    t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
                }
                self.add_light(t, 1.0, 0.5, LIGHTS_BACK, 0);
                if let Some(l) = t.lights.last_mut() {
                    l.to[0] = f32::from_bits(0x3f26_6666);
                }
                if let Some(l) = od.lights.as_mut() {
                    for k in [0, 1, 3] {
                        l.colours[k].set([0.0, 0.0, 0.0, 1.0], 1);
                    }
                    l.colours[2].set([1.0, f32::from_bits(0x3f51_d1d2), f32::from_bits(0x3f2e_aeaf), 1.0], 1);
                    l.turns[2].set([f32::from_bits(0xbfc0_2037), 0.0, 0.0, 1.0], 1);
                }
            }
            ShellStep::Light => {
                if let Some(hf) = od.hue.as_mut() {
                    hf.scroll = 0.0;
                    (hf.in_left, hf.in_total) = (LIGHT_IN, LIGHT_IN);
                    (hf.out_left, hf.out_total) = (LIGHT_OUT, LIGHT_OUT);
                }
                t.frame.tasks.add(0, Job::Shell(ShellJob::Light));
            }
            ShellStep::Spawn => self.shell_spawn(t, od, h),
            ShellStep::Hue => {
                if let Some(hf) = od.hue.as_mut() {
                    hf.hue_left = PALE;
                }
                t.frame.tasks.add(1, Job::Shell(ShellJob::Hue));
            }
            ShellStep::Burst => {
                // Record 0 (0.3 big) 20 over the body's feet; from its frame 500 it fades away over 60.
                let Some(hf) = od.hue.as_ref() else { return };
                let mut p =
                    self.start_sdk_part(h, 0, f32::from_bits(0x3e99_999a), 500, Some(Callback::ShellFades));
                p.offset = [hf.place[0], hf.place[1] - 20.0, hf.place[2], hf.place[3]];
                p.turn[1] = hf.facing;
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
                if let Some(s) = od.shell.as_mut() {
                    s.burst = Some(k);
                }
                od.fades.push(flash(0, 0x3c));
                t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
            }
            ShellStep::Shake => {
                od.shakes.push(Shake {
                    x: [0.2, 0.1, 0.0],
                    y: [5.0, 3.0, 0.0],
                    t: 0.0,
                    step: f32::from_bits(0x3c40_c0c1),
                    delay: 0,
                    frames: SHAKES,
                    flags: 3,
                });
                t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
            }
            ShellStep::Go => {
                if let Some(s) = od.shell.as_mut() {
                    (s.size, s.left, s.growing, s.runs) = (0.0, 1, false, true);
                }
                t.frame.tasks.add(0, Job::Shell(ShellJob::Going));
                let handle = t.frame.targets.attacker_handle;
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_surface(handle, 1);
                }
            }
            ShellStep::LightBack => {
                if let Some(l) = od.lights.as_mut() {
                    l.back_over(LIGHTS_BACK);
                }
                self.add_light(t, 0.5, 1.0, LIGHTS_BACK, 0);
                if let Some(l) = t.lights.last_mut() {
                    l.from[0] = f32::from_bits(0x3f26_6666);
                }
            }
            ShellStep::Over => {
                if let Some(s) = od.shell.as_mut() {
                    s.runs = false;
                    if let Some(k) = s.burst.take() {
                        self.free_sdk_part(&mut t.frame, h, k);
                    }
                }
            }
        }
    }

    /// 10002200: register 0 counts down; at 0 it is 10–20 again and a free record of the pool takes a part (record 1, 0.2
    /// big) at the body's feet, turned as it is, up to 30 aside and ahead, 20 to 40 up.
    fn shell_spawn(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let r0 = &mut od.script.registers[0];
        *r0 = r0.wrapping_sub(1);
        if 0 < *r0 as i32 {
            return;
        }
        od.script.registers[0] = (h.crt.rand() % 11 + 10) as u32;
        let Some(hf) = od.hue.as_mut() else { return };
        let Some(slot) = hf.take(&t.frame) else { return };
        let mut p = self.start_sdk_part(h, 1, f32::from_bits(0x3e4c_cccd), 0, None);
        p.offset = hf.place;
        p.turn[1] = hf.facing;
        let x = self.reel_random(h, 30.0);
        let y = self.reel_random(h, 10.0) - 30.0;
        let z = self.reel_random(h, 30.0);
        p.origin = [x, y, z, 1.0];
        hf.put(slot, &mut t.frame, p);
    }

    /// The light over the body (0xe24, additive: its specular slot of mode 4), scrolling back along its texture.
    fn shell_light(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(hf) = t.overdrive.as_mut().and_then(|od| od.hue.as_mut()) else { return TaskEnd::Free };
        let alpha = if hf.in_left < 1 {
            hf.out_left -= 1;
            hf.out_left * 0x50 / hf.out_total
        } else {
            hf.in_left -= 1;
            (hf.in_total - hf.in_left) * 0x50 / hf.in_total
        };
        hf.scroll -= LIGHT_SCROLL;
        if hf.scroll < 0.0 {
            hf.scroll += 1.0;
        }
        let (scroll, out) = (hf.scroll, hf.out_left < 1);
        let alpha = alpha as f32 * 0.007_812_5;
        let tiny = f32::from_bits(0x37fb_a882);
        self.body_in_light(
            t,
            h,
            LIGHT_TEXTURE,
            super::SpecularParameters::still(
                rot_y(&IDENTITY, std::f32::consts::FRAC_PI_2),
                [alpha, 1.0, 1.0, alpha],
                [scroll, 0.0, tiny, tiny],
            ),
        );
        if out { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 0xe24: the attacker's body drawn once more in the light of the file's texture `texture` (kind 2).
    pub(super) fn body_in_light(
        &mut self,
        t: &Toolkit,
        h: &Host,
        texture: u32,
        parameters: super::SpecularParameters,
    ) {
        let words = relocate::oef2_get(&self.space, self.layout.oef2, 2, texture);
        let handle = t.frame.targets.attacker_handle;
        if let Some(body) = h.api.as_deref().and_then(|api| api.body_key(handle)) {
            self.render.push(super::RenderCall::Specular(Box::new(super::SpecularDraw {
                last: false,
                body,
                mode: 4,
                texture: super::vfx::Texture::from_words(self.space.u32(words), self.space.u32(words + 4)),
                parameters,
            })));
        }
    }

    /// The body's colours (0x570): its saturation and value down over 80 frames.
    fn shell_hue(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(hf) = t.overdrive.as_mut().and_then(|od| od.hue.as_mut()) else { return TaskEnd::Free };
        if 0 < hf.hue_left {
            hf.hue_left -= 1;
        }
        let n = hf.hue_left - PALE;
        if let Some(api) = h.api.as_deref_mut() {
            api.hsv_set(handle, 0, n * 0x30 / PALE, n * 0x10 / PALE, 0);
        }
        if hf.hue_left < 1 { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// The centre the body goes from: it swells once (100025d0: to 20–40 in 20–40 frames), then grows by 0.35 a frame to
    /// 190. The place handed on is the last frame's (it is found after).
    fn shell_going(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let handle = t.frame.targets.attacker_handle;
        let Some(mut s) = t.overdrive.as_ref().and_then(|od| od.shell) else { return TaskEnd::Free };
        if !s.runs {
            return TaskEnd::Free;
        }
        if s.growing {
            s.size = (s.size + GROWS).min(FULL);
        } else {
            s.left -= 1;
            if s.left == 0 {
                s.most = self.reel_unit(h, 20.0) + 20.0;
                s.growing = true;
                s.frames = h.crt.rand() % 0x15 + 0x14;
                s.left = s.frames;
            }
            let left = s.left as f32 / s.frames as f32;
            let gone = 1.0 - left;
            s.size = gone * left * 2.0 * s.most + gone * gone * 0.0 + left * left * 0.0;
        }
        if let Some(api) = h.api.as_deref_mut() {
            let [x, y, z] = s.centre;
            api.set_bone_param(handle, "sphere0", [x, y, z, s.size]);
            for k in 1..6 {
                api.set_bone_param(handle, &format!("sphere{k}"), [0.0; 4]);
            }
            // 10001640: the centre through each model part's matrix, the last one's kept.
            match api.last_part_matrix(handle) {
                Some(m) => {
                    let [x, y, z, _] = apply4(&m, CENTRE);
                    s.centre = [x, y, z];
                }
                None => log::error!("GAP: effect 353: the body has no part to go from"),
            }
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.shell = Some(s);
        }
        TaskEnd::Keep
    }
}

impl LightRamps {
    /// 100052e0: the lights' directions and colours as they were.
    pub(super) fn put_back(&self, api: &mut dyn super::sdk::EffectApi) {
        for (i, d) in self.dirs_kept.iter().enumerate() {
            api.set_light_dir(i as i32, *d);
        }
        for (i, c) in self.colours_kept.iter().enumerate() {
            api.set_light_colour3(i as i32, *c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads_and_its_timelines_functions_are_known() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0353.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = Effect::load(353, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        let mut pc = 0x1000_9088;
        let mut steps = 0;
        // (Each opcode's size: 13, 35, 12 bytes; 7, 9, 10, 34 and 19, 8; 0 and 44, 4.)
        loop {
            let op = e.space.u16(pc);
            match op {
                7 | 9 => {
                    let f = e.space.u32(pc + 4);
                    assert!(f == 0 || ShellStep::of(f).is_some(), "{f:#x}");
                    steps += u32::from(f != 0);
                    pc += 8;
                }
                10 | 34 | 19 => pc += 8,
                13 | 35 => pc += 12,
                0 | 44 => pc += 4,
                12 => break,
                _ => panic!("opcode {op} at {pc:#x}"),
            }
        }
        assert_eq!(steps, 9);
    }
}
