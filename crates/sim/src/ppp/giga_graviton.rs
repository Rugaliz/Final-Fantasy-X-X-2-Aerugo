//! Giga-Graviton (0473): Sin's body, when its time is up. Its two motions, one part before it, the scene dim and the
//! lights turned to one, two sheens over the body that well up and fade by chance, a flash, the picture to white and,
//! in the white, everyone's hits. Decompile: work/decomp/magic0473.

use super::battle_magic::{Job, Toolkit};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::overdrives::{Fade, OverdriveState, turned};
use super::relocate;
use super::sdk::{Task, TaskEnd};
use super::timeline::Script;
use crate::chr::elements::{IDENTITY, Mat, rot_y, rot_z};

/// Its tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GravitonJob {
    /// 10001740 (kind 1): the timeline and the motions; at their end the lights as they were.
    Timeline,
    /// 10001800 (kind 0): the sheens over the body.
    Sheen,
    /// 100017c0 (kind 2): the parts, the end.
    Parts,
}

/// Its timeline's functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GravitonStep {
    /// 10001cd0.
    Begin,
    /// 10002010.
    Flash,
    /// 100020c0.
    White,
    /// 100020e0.
    Hits,
}

impl GravitonStep {
    pub fn of(function: u32) -> Option<GravitonStep> {
        Some(match function {
            0x1000_1cd0 => GravitonStep::Begin,
            0x1000_2010 => GravitonStep::Flash,
            0x1000_20c0 => GravitonStep::White,
            0x1000_20e0 => GravitonStep::Hits,
            _ => return None,
        })
    }
}

/// A sheen: the frames left of its swell and in all, twice its colour's peak (it climbs to it and comes back), its peak;
/// how far its texture has run.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Sheen {
    left: i32,
    frames: i32,
    twice: [i32; 4],
    peak: [i32; 4],
    scroll: f32,
}

/// What it keeps: the two sheens, the frames until they go and the ones left of that; whether the timeline is over, the
/// frames to the end after the parts'.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Graviton {
    sheens: [Sheen; 2],
    stays: i32,
    goes: i32,
    ended: bool,
    closing: Option<i32>,
}

/// The motions' list; the part's size and how far before the body it is.
const MOTIONS: u32 = 0x1000_8688;
const PART_SIZE: f32 = 0.15;
const BEFORE: f32 = -50.0;
/// The frames the scene takes to go dim, and the lights to turn; the light that stays: its pitch, its colour.
const DIMS: i32 = 0x3c;
const AMBIENT_GOES: i32 = 0x1e;
const LIGHTS_TURN: i32 = 100;
const PITCH: f32 = f32::from_bits(0x4011_361e);
const STAYS: f32 = 1.3;
/// The flash's frames, the white's.
const FLASHES: i32 = 0x14;
const WHITE: i16 = 100;
/// The sheens' frames, the ones they go over; each one's texture (kind 2), scroll a frame and least colour.
const SHEEN_FRAMES: i32 = 200;
const SHEEN_GOES: i32 = 0x3c;
const SHEENS: [(u32, f32, [i32; 3]); 2] = [(2, 0.0035, [0x20, 0x20, 0x20]), (10, 0.0075, [0x50, 0x50, 0x80])];
/// The frames the end waits once the parts are done.
const CLOSES: i32 = 3;

impl Sheen {
    /// A frame of its swell; a new one by chance once it is over (`first` is the one that is always partly green).
    fn step(&mut self, first: bool, rand: &mut impl FnMut() -> i32) -> [i32; 4] {
        self.left -= 1;
        if self.left < 0 {
            self.frames = rand() % 0x15 + 0x14;
            self.left = self.frames;
            let colour = if first { [rand() % 0x21, 0x20, 0] } else { [0, 0, rand() % 0x31] };
            self.peak = [colour[0], colour[1], colour[2], rand() % 0x65 + 0x1c];
            self.twice = self.peak.map(|v| v * 2);
        }
        std::array::from_fn(|k| {
            let v = (self.frames - self.left) * self.twice[k] / self.frames;
            if self.peak[k] < v { self.peak[k] * 2 - v } else { v }
        })
    }

    /// Its texture run on, back along it.
    fn run(&mut self, by: f32) -> f32 {
        self.scroll -= by;
        if self.scroll < 0.0 {
            self.scroll += 1.0;
        }
        self.scroll
    }
}

impl Effect {
    /// 10002100 (the toolkit's start before it).
    pub(super) fn graviton_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        if let Some(api) = h.api.as_deref_mut() {
            api.display_set(4);
        }
        od.graviton = Some(Graviton {
            sheens: Default::default(),
            stays: SHEEN_FRAMES,
            goes: SHEEN_GOES,
            ended: false,
            closing: None,
        });
        od.lights = self.temple_lights_init(h).map(Box::new);
        od.motions = motions(t, MOTIONS);
        od.motions.done = true;
        od.script = Script { pc: od.layout.script, ..Script::default() };
        t.frame.tasks.add(1, Job::Graviton(GravitonJob::Timeline));
        t.frame.tasks.add(1, Job::LightRamps);
        t.frame.tasks.add(2, Job::Graviton(GravitonJob::Parts));
    }

    pub(super) fn graviton_job(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        task: &mut Task<Job>,
        job: GravitonJob,
    ) -> TaskEnd {
        let _ = task;
        match job {
            GravitonJob::Timeline => self.graviton_timeline(t, h),
            GravitonJob::Sheen => self.graviton_sheen(t, h),
            GravitonJob::Parts => self.graviton_parts(t, h),
        }
    }

    fn graviton_timeline(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let ended = self.step_overdrive_script(t, &mut od, h);
        let moved = self.step_motions(t, &mut od, h);
        let over = ended && moved;
        if over {
            if let Some(g) = od.graviton.as_mut() {
                g.ended = true;
            }
            // 0x354 on the attacker, then 10004230: the lights as they were, their task over.
            let lights = od.lights.take();
            if let Some(api) = h.api.as_deref_mut() {
                if !t.frame.targets.actor {
                    api.end_motion(t.frame.targets.attacker, 0);
                }
                if let Some(l) = lights {
                    l.put_back(api);
                }
            }
        }
        t.overdrive = Some(od);
        if over { TaskEnd::Free } else { TaskEnd::Keep }
    }

    fn graviton_parts(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let id = t.id;
        let closing =
            t.overdrive.as_mut().and_then(|od| od.graviton.as_mut()).and_then(|g| g.closing.as_mut());
        if let Some(left) = closing {
            // 100013b0.
            if *left < 1
                && let Some(api) = h.api.as_deref_mut()
            {
                api.effect_done(id);
            }
            *left -= 1;
            return TaskEnd::Keep;
        }
        let none = self.toolkit_parts(t, h);
        if let Some(g) = t.overdrive.as_mut().and_then(|od| od.graviton.as_mut())
            && none
            && g.ended
        {
            g.closing = Some(CLOSES);
        }
        TaskEnd::Keep
    }

    pub(super) fn graviton_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: GravitonStep,
    ) {
        match step {
            GravitonStep::Begin => {
                let handle = t.frame.targets.attacker_handle;
                let mut p = self.start_sdk_part(h, 0, PART_SIZE, 0, None);
                if let Some(api) = h.api.as_deref() {
                    let [x, y, z] = api.chr_position(handle);
                    p.offset = [x, y, z, 1.0];
                    p.turn[1] = turned(api.chr_facing(handle));
                }
                p.origin[2] = BEFORE;
                t.frame.parts.push(p);
                let k = t.frame.parts.len() - 1;
                t.frame.list_part(k);
                if let Some(l) = od.lights.as_mut() {
                    l.colours[3].set([0.0, 0.0, 0.0, 1.0], AMBIENT_GOES);
                    l.turns[2].set([PITCH, 0.0, 0.0, 1.0], LIGHTS_TURN);
                    for k in 0..2 {
                        l.colours[k].set([0.0, 0.0, 0.0, 1.0], LIGHTS_TURN);
                    }
                    l.colours[2].set([STAYS, STAYS, STAYS, 1.0], LIGHTS_TURN);
                }
                self.add_light(t, 1.0, 0.5, DIMS, 0);
                t.frame.tasks.add(0, Job::Graviton(GravitonJob::Sheen));
            }
            GravitonStep::Flash => {
                od.fades.push(Fade {
                    from: [0xff, 0xff, 0xff, 0x80],
                    to: [0xff, 0xff, 0xff, 0],
                    delay: 0,
                    left: FLASHES,
                    frames: FLASHES,
                    hold: 0,
                    blend: 0x48,
                });
                t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
            }
            GravitonStep::White => {
                // 0x9fc.
                if let Some(api) = h.api.as_deref_mut() {
                    api.screen_fade(WHITE, false, true);
                }
            }
            GravitonStep::Hits => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_damage_all(t.frame.targets.attacker, -5, 0);
                }
                while let Some(&k) = t.frame.order.first() {
                    self.free_sdk_part(&mut t.frame, h, k);
                }
            }
        }
    }

    /// 10001800: the two sheens over the body (100013e0: two specular slots, additive), running back along their textures.
    fn graviton_sheen(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut g) = t.overdrive.as_ref().and_then(|od| od.graviton) else { return TaskEnd::Free };
        if g.stays < 1 {
            if g.goes < 1 {
                return TaskEnd::Free;
            }
            g.goes -= 1;
        } else {
            g.stays -= 1;
        }
        let quarter = -std::f32::consts::FRAC_PI_2;
        let turns: [Mat; 2] =
            [rot_y(&rot_z(&IDENTITY, std::f32::consts::PI), quarter), rot_y(&IDENTITY, quarter)];
        let handle = t.frame.targets.attacker_handle;
        let body = h.api.as_deref().and_then(|api| api.body_key(handle));
        let tiny = f32::from_bits(0x37fb_a882);
        for (k, (texture, by, least)) in SHEENS.into_iter().enumerate() {
            let scroll = g.sheens[k].run(by);
            let c = g.sheens[k].step(k == 0, &mut || h.crt.rand());
            let [red, green, blue] = std::array::from_fn(|i| (c[i] + least[i]) as f32 * 0.003_906_25);
            let alpha = (g.goes * c[3] / SHEEN_GOES) as f32 * 0.007_812_5;
            let words = relocate::oef2_get(&self.space, self.layout.oef2, 2, texture);
            let Some(body) = body else { continue };
            self.render.push(super::RenderCall::Specular(Box::new(super::SpecularDraw {
                last: false,
                body,
                mode: 3,
                texture: super::vfx::Texture::from_words(self.space.u32(words), self.space.u32(words + 4)),
                parameters: super::SpecularParameters::still(
                    turns[k],
                    [red, green, blue, alpha],
                    [scroll, 0.0, tiny, tiny],
                ),
            })));
        }
        if let Some(od) = t.overdrive.as_mut() {
            od.graviton = Some(g);
        }
        TaskEnd::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads_and_its_timelines_functions_are_known() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0473.dll")).unwrap();
        let e = Effect::load(473, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for at in [0x1000_8078, 0x1000_8090, 0x1000_80ac, 0x1000_80b8] {
            assert!(GravitonStep::of(e.space.u32(at)).is_some(), "{at:#x}");
        }
    }

    #[test]
    fn a_sheen_wells_up_and_goes_back() {
        let mut rolls = [0, 0x20, 0x64].into_iter();
        let mut s = Sheen::default();
        let mut rand = || rolls.next().unwrap();
        let c: Vec<_> = (0..=20).map(|_| s.step(true, &mut rand)).collect();
        assert_eq!((c[0], c[10], c[20]), ([0; 4], [0x20, 0x20, 0, 0x80], [0; 4]));
    }
}
