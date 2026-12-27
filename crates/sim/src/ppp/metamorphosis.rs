//! 0350 Metamorphosis, out of the second of Yunalesca's shapes: the party out of sight, the lights turned and coloured, a light
//! running up her body, sparks from five of its joints, the light of her eyes; then all as it was. A sister of 0353
//! ([`super::shell_end`]).
//!
//! Decompile: work/decomp/magic0350.

use super::SpecularParameters;
use super::battle_magic::{Job, Toolkit, element_point};
use super::driver::{Effect, Host};
use super::overdrives::{HueFade, OverdriveState, Shake, turned};
use super::sdk::{EffectSound, TaskEnd};
use super::timeline::{Script, SpritePool};
use crate::chr::elements::IDENTITY;

/// Its tasks: the timeline with the motions (kind 1), the light over the body (0), the parts and the end (2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaJob {
    Timeline,
    Light,
    Parts,
}

/// Its timeline's functions: 10005db0, 10006280, 10006300, 10006320 (each frame), 10006780, 10006830.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaStep {
    Dark,
    Light,
    SparksBegin,
    Sparks,
    Eyes,
    LightsBack,
}

impl MetaStep {
    pub fn of(f: u32) -> Option<MetaStep> {
        Some(match f {
            0x1000_5db0 => MetaStep::Dark,
            0x1000_6280 => MetaStep::Light,
            0x1000_6300 => MetaStep::SparksBegin,
            0x1000_6320 => MetaStep::Sparks,
            0x1000_6780 => MetaStep::Eyes,
            0x1000_6830 => MetaStep::LightsBack,
            _ => return None,
        })
    }
}

const SCRIPT: u32 = 0x1000_9830;
/// The file's sound that is streamed.
const STREAM: u32 = 2;
/// The battle's list of the party.
const PARTY: u32 = 9;
/// The particle records: the ground under her, her eyes; their sizes; the elements the eyes are.
const GROUND: (u32, f32) = (1, 0.23);
const EYE: (u32, f32) = (5, 0.19);
const EYES: [u32; 2] = [0x17, 0x1a];
/// The light over the body: its texture, the frames it comes and goes in.
const LIGHT_TEXTURE: u32 = 6;
const LIGHT_IN: i32 = 0x1e;
const LIGHT_OUT: i32 = 0xde;
const LIGHT_STRENGTH: i32 = 0x50;
const LIGHTS_BACK: i32 = 0x1e;
/// The sparks: the elements they come from, the frames, at most so many a frame from each; their shapes of the group's.
const SPARK_ELEMENTS: u32 = 0x1000_9174;
const SPARK_PLACES: u32 = 5;
const SPARKS: i32 = 0x64;
const SPARKS_EACH: i32 = 4;
const SPARK_SHAPES: [u32; 2] = [3, 2];
const SPRITES: usize = 0x800;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Metamorphosis {
    sparks: i32,
    over: bool,
}

/// 10005830's light: along the body by `scroll`, as strong as `strength` of 128.
pub(super) fn running_light(scroll: f32, strength: i32) -> SpecularParameters {
    let alpha = strength as f32 * 0.007_812_5;
    SpecularParameters::still(IDENTITY, [0.0, 1.0, 1.0, alpha], [0.0, scroll, 0.0, 0.0])
}

impl HueFade {
    /// The light's texture 0.015 further along, around from 0 to 1.
    pub(super) fn scroll_down(&mut self) -> f32 {
        self.scroll -= 0.015;
        if self.scroll < 0.0 {
            self.scroll += 1.0;
        }
        self.scroll
    }
}

impl Effect {
    /// 10006b80.
    pub(super) fn metamorphosis_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        self.metamorphosis_begin(t, od, h, STREAM, SCRIPT);
        od.metamorphosis = Some(Metamorphosis::default());
        od.sprites = Some(SpritePool::with_size(SPRITES));
        t.frame.tasks.add(1, Job::SpriteParams);
        t.frame.tasks.add(1, Job::Metamorphosis(MetaJob::Timeline));
        t.frame.tasks.add(1, Job::LightRamps);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::Metamorphosis(MetaJob::Parts));
    }

    /// 10005a50 and 10005be0 (0348: 10006600, 10006790): the party out of sight, where the attacker is, the timeline at its
    /// start; the file's sound `stream` streamed.
    pub(super) fn metamorphosis_begin(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        stream: u32,
        script: u32,
    ) {
        od.ended = false;
        let body = t.frame.targets.attacker_handle;
        let mut hf = HueFade::default();
        let stream = super::relocate::oef2_get(&self.space, self.layout.oef2, 6, stream);
        let stream = EffectSound::of(&self.space, stream);
        if let Some(api) = h.api.as_deref_mut() {
            api.sound_stream(stream, 0);
            for slot in api.battle_list(PARTY) {
                api.set_visible(slot, 2, 0);
            }
            hf.facing = turned(api.chr_facing(body));
            let at = api.chr_position(body);
            hf.place = [at[0], api.chr_ground(body), at[2], 1.0];
            // (Between the two a copy of the body's PS2 models is taken, which nothing reads.)
            for base in [(0x3c00, 12000), (-1, -1)] {
                api.set_texture_base(body, false, -1, base.0);
                api.set_texture_base(body, true, -1, base.1);
            }
            api.display_set(4);
        }
        od.hue = Some(Box::new(hf));
        od.lights = self.temple_lights_init(h).map(Box::new);
        od.motions.done = true;
        od.script = Script { pc: script, ..Script::default() };
    }

    /// The timeline and the motions a frame further; both over (true), the lights as they were and the party in sight
    /// again (10005b70; 0348: 10006720).
    pub(super) fn metamorphosis_run(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
    ) -> bool {
        let told = self.step_overdrive_script(t, od, h);
        let moved = self.step_motions(t, od, h);
        let over = told && moved;
        if over && let Some(api) = h.api.as_deref_mut() {
            if let Some(lights) = od.lights.take() {
                lights.put_back(api);
            }
            for slot in api.battle_list(PARTY) {
                api.set_visible(slot, 2, 1);
            }
        }
        over
    }

    pub(super) fn metamorphosis_job(&mut self, t: &mut Toolkit, h: &mut Host, job: MetaJob) -> TaskEnd {
        match job {
            MetaJob::Timeline => self.metamorphosis_timeline(t, h),
            MetaJob::Light => self.metamorphosis_light(t, h),
            MetaJob::Parts => {
                let none = self.toolkit_parts(t, h);
                let over = t.overdrive.as_ref().and_then(|od| od.metamorphosis).is_some_and(|m| m.over);
                if none
                    && over
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.effect_done(t.id);
                }
                TaskEnd::Keep
            }
        }
    }

    /// 100059a0: the timeline and the motions; both over, the sprites go too.
    fn metamorphosis_timeline(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let over = self.metamorphosis_run(t, &mut od, h);
        if over {
            if let Some(m) = od.metamorphosis.as_mut() {
                m.over = true;
            }
            if let Some(pool) = od.sprites.as_ref() {
                self.release_sprite_pool(pool);
            }
        }
        t.overdrive = Some(od);
        if over { TaskEnd::Free } else { TaskEnd::Keep }
    }

    /// 10005c60: a light that runs up the body.
    fn metamorphosis_light(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(hf) = t.overdrive.as_mut().and_then(|od| od.hue.as_mut()) else { return TaskEnd::Free };
        if hf.out_left < 1 {
            return TaskEnd::Free;
        }
        let strength = if hf.in_left < 1 {
            hf.out_left -= 1;
            hf.out_left * LIGHT_STRENGTH / hf.out_total
        } else {
            hf.in_left -= 1;
            (hf.in_total - hf.in_left) * LIGHT_STRENGTH / hf.in_total
        };
        let scroll = hf.scroll_down();
        self.body_in_light(t, h, LIGHT_TEXTURE, running_light(scroll, strength));
        TaskEnd::Keep
    }

    pub(super) fn metamorphosis_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: MetaStep,
    ) {
        let Some(hf) = od.hue.as_mut() else { return };
        match step {
            MetaStep::Dark => {
                let mut p = self.start_sdk_part(h, GROUND.0, GROUND.1, 0, None);
                p.offset = [hf.place[0], hf.place[1] - 0.5, hf.place[2], hf.place[3]];
                p.turn[1] = hf.facing;
                t.frame.parts.push(p);
                t.frame.list_part(t.frame.parts.len() - 1);
                self.add_light(t, 1.0, 0.5, 0x1e, 0);
                for (y, step, delay, frames) in [
                    ([0.0, 5.0, 0.5], f32::from_bits(0x3bda_740e), 0, 0x96),
                    ([0.5, 5.0, 0.0], 0.01, 0x96, 100),
                    ([4.0, 1.0, 0.0], 0.025, 0x160, 0x28),
                ] {
                    od.shakes.push(Shake { x: [0.0, 0.2, 0.0], y, t: 0.0, step, delay, frames, flags: 3 });
                    t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
                }
                if let Some(l) = od.lights.as_mut() {
                    let turn = [f32::from_bits(0x401c_61ab), f32::from_bits(0xc044_980a), 0.0, 1.0];
                    l.turns[2].set(turn, 0x3c);
                    l.colours[0].set([0.0, 0.0, 0.0, 1.0], 0x78);
                    l.colours[1].set([0.0, 0.0, 0.0, 1.0], 0x78);
                    l.colours[2].set([0.8, f32::from_bits(0x3f55_d5d6), 1.0, 1.0], 0x78);
                    let around = l.colours_kept[3].map(|v| v * 0.5);
                    l.colours[3].set([around[0], around[1], around[2], 1.0], 0x78);
                }
            }
            MetaStep::Light => {
                hf.scroll = 0.0;
                (hf.in_left, hf.in_total) = (LIGHT_IN, LIGHT_IN);
                (hf.out_left, hf.out_total) = (LIGHT_OUT, LIGHT_OUT);
                t.frame.tasks.add(0, Job::Metamorphosis(MetaJob::Light));
            }
            MetaStep::SparksBegin => {
                if let Some(m) = od.metamorphosis.as_mut() {
                    m.sparks = SPARKS;
                }
            }
            MetaStep::Sparks => self.metamorphosis_sparks(t, od, h),
            MetaStep::Eyes => {
                let facing = hf.facing;
                for element in EYES {
                    let mut p = self.start_sdk_part(h, EYE.0, EYE.1, 0, None);
                    p.turn[1] = facing;
                    t.frame.parts.push(p);
                    let i = t.frame.parts.len() - 1;
                    t.frame.list_part(i);
                    self.part_on_element(&mut t.frame, h, i, element, [0.0, 0.0, 0.0, 1.0]);
                }
            }
            MetaStep::LightsBack => {
                if let Some(l) = od.lights.as_mut() {
                    l.back_over(LIGHTS_BACK);
                }
                self.add_light(t, 0.5, 1.0, LIGHTS_BACK, 0);
            }
        }
    }

    /// 10006320: sparks that rise from five joints, fewer and paler as it goes on; each in two shapes, the second changing colour.
    fn metamorphosis_sparks(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let Some(m) = od.metamorphosis.as_mut() else { return };
        if m.sparks < 1 {
            return;
        }
        m.sparks -= 1;
        let left = m.sparks;
        let there = (left * 0x80 / SPARKS) as u8;
        let shapes = self.space.u32(self.group + 0x18);
        for k in 0..SPARK_PLACES {
            let element = self.space.u32(SPARK_ELEMENTS + 4 * k);
            let from = h.api.as_deref().and_then(|a| {
                element_point(a, t.frame.targets.attacker_handle, element, [0.0, 0.0, 0.0, 1.0])
            });
            let Some(from) = from else {
                log::error!("GAP: effect {}: element {element:#x} has no place yet", self.magic);
                return;
            };
            for _ in 0..left * SPARKS_EACH / SPARKS {
                for (n, shape) in SPARK_SHAPES.into_iter().enumerate() {
                    let Some((pool, i)) = od.sprites.as_mut().and_then(|p| p.take().map(|i| (p, i))) else {
                        return;
                    };
                    let place = [0, 1, 2].map(|c| from[c] + self.reel_random(h, 2.0));
                    let velocity =
                        [self.reel_random(h, 0.2), -(self.reel_unit(h, 1.0) + 0.2), self.reel_random(h, 0.2)];
                    let angle = self.reel_random(h, std::f32::consts::PI);
                    let scale = (self.reel_random(h, 0.7) + 0.8) * 0.1;
                    let s = &mut pool.sprites[i];
                    s.shape = self.space.u32(shapes + 4 * shape);
                    s.animating = true;
                    s.frame = -1;
                    s.frame_time = 0x200;
                    s.position = [place[0], place[1], place[2], 1.0];
                    s.velocity = velocity;
                    s.acceleration = velocity.map(|v| v * -0.001);
                    s.damping = 1.0;
                    s.angle = angle;
                    s.scale = scale;
                    s.life = 0x20;
                    if n == 0 {
                        s.fade_frames = 0;
                        s.colour_to[3] = there;
                    } else {
                        s.fade_frames = 0x20;
                        s.colour_from = [0x80, 0x60, 0x80, there];
                        s.colour_to = [0x80, 0x60, 0x80, 0];
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads_and_its_timeline_is_known() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0350.dll")).unwrap();
        let e = Effect::load(350, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for (record, _) in [GROUND, EYE] {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + record * 4), 0, "record {record}");
        }
        let shapes = e.space.u32(e.group + 0x18);
        assert!(SPARK_SHAPES.iter().all(|s| e.space.u32(shapes + 4 * s) != 0));
        // Its functions (opcode 7 the call, 9 each frame's).
        let steps = [7, 10, 13, 15, 28, 31].map(|n| MetaStep::of(e.space.u32(SCRIPT + 4 * n)));
        use MetaStep::{Dark, Eyes, Light, LightsBack, Sparks, SparksBegin};
        assert_eq!(steps, [Dark, Light, SparksBegin, Sparks, Eyes, LightsBack].map(Some));
        assert_eq!([0, 4].map(|k| e.space.u32(SPARK_ELEMENTS + k)), [0x57, 0x67]);
    }
}
