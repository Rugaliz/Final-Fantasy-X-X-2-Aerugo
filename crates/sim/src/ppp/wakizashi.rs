//! Yojimbo's Wakizashi (0432): his sword is drawn with a gleam, a cut leaves its trail in the air, and a shock runs over
//! the ground from him to every target, where it bursts and strikes. Decompile: work/decomp/magic0432.

use super::RenderCall;
use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::{OverdriveState, turned};
use super::sdk::TaskEnd;
use super::timeline::Script;
use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
use crate::et::trail::TrailDraw;

/// Its tasks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakizashiJob {
    /// 10001310 (kind 1): the timeline, his motions.
    Timeline,
    /// 10001de0 (kind 0): the cut's trail.
    Trail,
    /// 100047c0 (kind 0): the shock on its way to a target.
    Shock(usize),
    /// 10001350 (kind 2): the parts, the end.
    Parts,
}

/// Its timeline's functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakizashiStep {
    /// 10001da0.
    Draws,
    /// 10001ec0.
    Cuts,
    /// 10002110.
    Shocks,
}

impl WakizashiStep {
    pub fn of(function: u32) -> Option<WakizashiStep> {
        Some(match function {
            0x1000_1da0 => WakizashiStep::Draws,
            0x1000_1ec0 => WakizashiStep::Cuts,
            0x1000_2110 => WakizashiStep::Shocks,
            _ => return None,
        })
    }
}

/// How many of the last places of the sword's two ends its trail goes through, and in how many steps from one to the next.
const PLACES: usize = 9;
const STEPS: usize = 16;

/// A cut's trail: the sword's ends, the newest first, how strong its outer edge still is, the colours of its inner edge,
/// which is never seen, and of its outer one, and its render entry.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct CutTrail {
    ends: Vec<[[f32; 3]; 2]>,
    strength: u8,
    edges: [[f32; 3]; 2],
    entry: u32,
}

/// A shock on its way.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shock {
    at: [f32; 3],
    to: [f32; 3],
    way: [f32; 3],
    yaw: f32,
    /// It has not moved yet.
    starts: bool,
}

/// What it keeps: where he stands and how he is turned, the trail, the shocks, whether the timeline is over.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Wakizashi {
    ground: [f32; 3],
    facing: f32,
    trail: CutTrail,
    shocks: Vec<Shock>,
    ended: bool,
}

const SCRIPT: u32 = 0x1000_95a0;
/// A struck target's sounds.
const SOUNDS: u32 = 0x1000_960c;
/// The gleam's element on him, and how far before it.
const HILT: u32 = 0xe2;
const BEFORE_HILT: i32 = -30;
/// The sword's ends (his option points): the trail's inner edge and its outer one; their colours.
const SWORDS_ENDS: [u32; 2] = [0xb, 0xc];
const EDGES: [[f32; 3]; 2] =
    [[0.0, 128.0 / 255.0, 128.0 / 255.0], [96.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0]];
const TRAIL_STRENGTH: u8 = 0x80;
const TRAIL_FADES: u8 = 2;
/// The trail's render entry.
const TRAIL_ENTRY: u32 = 0x1034_eb90;
/// The part of the cut: how it lies, how far above the ground.
const CUT_PITCH: f32 = f32::from_bits(0xbe32_b8c3);
const CUT_TURN: f32 = f32::from_bits(0x405d_2b0b);
const CUT_ROLL: f32 = f32::from_bits(0xbf20_d97c);
const CUT_HEIGHT: f32 = 22.0;
/// How far a shock goes in a frame.
const SPEED: f32 = 20.0;
/// The option point the burst sits at on a target off the ground, and the monsters that are taken for such (10009628).
const MIDDLE: u32 = 6;
const TALL: [u32; 7] = [0x1088, 0x1089, 0x108c, 0x1083, 0x108a, 0x1081, 0x1071];
const PI: f32 = std::f32::consts::PI;

fn wrapped(v: f32) -> f32 {
    if v <= PI { if v < -PI { v + std::f32::consts::TAU } else { v } } else { v - std::f32::consts::TAU }
}

/// A curve through places (10004b00, 10004ef0): where each place lies along it, from 0 to 1 by the ways between them, and
/// each axis's bends there.
struct Curve<'a> {
    places: &'a [[f32; 3]],
    along: Vec<f32>,
    bends: [Vec<f32>; 3],
}

impl<'a> Curve<'a> {
    /// None for places all the same (it has no length).
    fn through(places: &'a [[f32; 3]]) -> Option<Curve<'a>> {
        let n = places.len();
        let mut along = vec![0.0f32; n];
        for i in 1..n {
            let (a, b) = (places[i - 1], places[i]);
            let [x, y, z] = [0, 1, 2].map(|k| (b[k] - a[k]) * (b[k] - a[k]));
            along[i] = f64::from(y + x + z).sqrt() as f32 + along[i - 1];
        }
        let whole = *along.last()?;
        if n < 3 || whole == 0.0 {
            return None;
        }
        along[1..].iter_mut().for_each(|v| *v /= whole);
        let bends = [0, 1, 2].map(|k| bends(&along, &places.iter().map(|p| p[k]).collect::<Vec<f32>>()));
        Some(Curve { places, along, bends })
    }

    /// 10004cc0: the place at `s` of it.
    fn at(&self, s: f32) -> [f32; 3] {
        let (mut low, mut high) = (0, self.places.len() - 1);
        while low < high {
            let middle = (high + low) / 2;
            if self.along[middle] < s { low = middle + 1 } else { high = middle }
        }
        let i = low.saturating_sub(1);
        let (gone, wide) = (s - self.along[i], self.along[i + 1] - self.along[i]);
        [0, 1, 2].map(|k| {
            let (a, b) = (self.places[i][k], self.places[i + 1][k]);
            let (from, to) = (self.bends[k][i], self.bends[k][i + 1]);
            (((b - a) / wide - (from * 2.0 + to) * wide) + (((to - from) * gone) / wide + from * 3.0) * gone)
                * gone
                + a
        })
    }
}

/// An axis's bends: a natural cubic's, both ends straight.
fn bends(t: &[f32], y: &[f32]) -> Vec<f32> {
    let n = t.len();
    let (mut out, mut h, mut d) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n + 1]);
    for i in 0..n - 1 {
        h[i] = t[i + 1] - t[i];
        d[i + 1] = (y[i + 1] - y[i]) / h[i];
    }
    out[1] = d[2] - d[1];
    d[1] = (t[2] - t[0]) * 2.0;
    for i in 1..n - 2 {
        let share = h[i] / d[i];
        out[i + 1] = (d[i + 2] - d[i + 1]) - out[i] * share;
        d[i + 1] = (t[i + 2] - t[i]) * 2.0 - h[i] * share;
    }
    out[n - 2] -= h[n - 2] * out[n - 1];
    for i in (1..=n - 2).rev() {
        out[i] = (out[i] - h[i] * out[i + 1]) / d[i];
    }
    out
}

impl CutTrail {
    pub(super) fn new(entry: u32, edges: [[f32; 3]; 2]) -> CutTrail {
        CutTrail { ends: Vec::new(), strength: TRAIL_STRENGTH, edges, entry }
    }

    /// A frame weaker; false when it is gone.
    pub(super) fn fade(&mut self) -> bool {
        if self.strength < TRAIL_FADES {
            return false;
        }
        self.strength -= TRAIL_FADES;
        true
    }

    /// 100014d0: the sword's ends now, and the trail as it is drawn: from three places on, pieces along the curves through
    /// each end's places, the outer edge fading from the newest to the oldest.
    pub(super) fn step(&mut self, ends: [[f32; 3]; 2]) -> Option<TrailDraw> {
        self.ends.insert(0, ends);
        self.ends.truncate(PLACES);
        let edges = [0, 1].map(|k| self.ends.iter().map(|e| e[k]).collect::<Vec<[f32; 3]>>());
        let (inner, outer) = (Curve::through(&edges[0])?, Curve::through(&edges[1])?);
        let whole = self.ends.len() * STEPS;
        let pieces = whole - STEPS;
        let mut before = [inner.at(0.0), outer.at(0.0)];
        let mut pairs = Vec::with_capacity(pieces * 2);
        let [[r, g, b], outside] = self.edges;
        for i in 0..pieces {
            let strength = usize::from(self.strength) * (pieces - i) / pieces;
            let colour = [outside[0], outside[1], outside[2], strength as f32 / 128.0];
            let s = (i + 1) as f32 / whole as f32;
            let now = [inner.at(s), outer.at(s)];
            // (A piece is of one colour, so each has its own ends.)
            pairs.extend([(before, colour), (now, colour)]);
            before = now;
        }
        Some(TrailDraw { object: self.entry, pairs, inner: [r, g, b, 0.0], across: true, blend: 2 })
    }
}

impl Shock {
    /// 10004590: from `at` to `target` and four frames further.
    fn new(at: [f32; 3], target: [f32; 3]) -> Shock {
        let [x, y, z] = [0, 1, 2].map(|k| target[k] - at[k]);
        let flat = f64::from(z * z + x * x).sqrt();
        let pitch = f64::from(y).atan2(flat) as f32;
        let yaw = turned(f64::from(z).atan2(f64::from(x)) as f32);
        let way = apply4(&rot_y(&rot_x(&IDENTITY, pitch), yaw), [0.0, 0.0, -SPEED, 0.0]);
        let way = [way[0], way[1], way[2]];
        Shock { at, to: [0, 1, 2].map(|k| way[k] * 4.0 + target[k]), way, yaw, starts: true }
    }

    /// A frame of its way; false when it is there.
    fn step(&mut self) -> bool {
        let next = if self.starts { self.at } else { [0, 1, 2].map(|k| self.at[k] + self.way[k]) };
        let [x, y, z] = [0, 1, 2].map(|k| next[k] - self.to[k]);
        if f64::from(y * y + x * x + z * z).sqrt() as f32 <= SPEED {
            return false;
        }
        if !std::mem::take(&mut self.starts) {
            self.at = next;
        }
        true
    }
}

impl Effect {
    /// 10002560.
    pub(super) fn wakizashi_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions.done = true;
        let handle = t.frame.targets.attacker_handle;
        let mut w = Wakizashi::default();
        if let Some(api) = h.api.as_deref_mut() {
            w.ground = api.chr_position(handle);
            w.facing = turned(api.chr_facing(handle));
            api.display_set(4);
        }
        od.wakizashi = Some(Box::new(w));
        od.script = Script { pc: SCRIPT, ..Script::default() };
        t.frame.tasks.add(1, Job::Wakizashi(WakizashiJob::Timeline));
        t.frame.tasks.add(2, Job::Wakizashi(WakizashiJob::Parts));
    }

    pub(super) fn wakizashi_job(&mut self, t: &mut Toolkit, h: &mut Host, job: WakizashiJob) -> TaskEnd {
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        // (The timeline's functions take the state themselves.)
        let over = job == WakizashiJob::Timeline && {
            let ended = self.step_overdrive_script(t, &mut od, h);
            self.step_motions(t, &mut od, h) && ended
        };
        let Some(mut w) = od.wakizashi.take() else { return TaskEnd::Free };
        let mut end = TaskEnd::Keep;
        match job {
            WakizashiJob::Timeline => {
                if over {
                    w.ended = true;
                    end = TaskEnd::Free;
                }
            }
            WakizashiJob::Trail => end = self.wakizashi_trail(t, h, &mut w.trail),
            WakizashiJob::Shock(n) => match w.shocks.get_mut(n).and_then(|s| s.step().then_some(*s)) {
                Some(Shock { at: [x, y, z], yaw, .. }) => {
                    // 10002010: what it stirs up on its way.
                    let scale = (self.reel_unit(h, 1.0) + 0.5) * 0.02;
                    let i = self.kozuka_part(t, h, (4, scale, 0));
                    t.frame.parts[i].offset = [x, y - 1.0, z, 1.0];
                    t.frame.parts[i].turn[1] = yaw;
                }
                None => end = TaskEnd::Free,
            },
            WakizashiJob::Parts => {
                let mut frame = std::mem::take(&mut t.frame);
                let none = self.update_sdk_parts(&mut frame, h, Effect::toolkit_callback);
                t.frame = frame;
                if none
                    && w.ended
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.effect_done(t.id);
                }
            }
        }
        od.wakizashi = Some(w);
        t.overdrive = Some(od);
        end
    }

    fn wakizashi_trail(&mut self, t: &Toolkit, h: &Host, trail: &mut CutTrail) -> TaskEnd {
        let Some(api) = h.api.as_deref() else { return TaskEnd::Keep };
        let him = t.frame.targets.attacker_handle;
        let ends = SWORDS_ENDS.map(|point| {
            let [x, y, z, _] = api.chr_point(him, point);
            [x, y, z]
        });
        if !trail.fade() {
            self.render.push(RenderCall::Release { object: TRAIL_ENTRY });
            return TaskEnd::Free;
        }
        self.render.extend(trail.step(ends).map(|d| RenderCall::Trail(Box::new(d))));
        TaskEnd::Keep
    }

    pub(super) fn wakizashi_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: WakizashiStep,
    ) {
        let Some(mut w) = od.wakizashi.take() else { return };
        match step {
            WakizashiStep::Draws => {
                let i = self.kozuka_part(t, h, (0, 0.01, 0));
                let part = &mut t.frame.parts[i];
                part.turn[1] = w.facing;
                part.each_frame = Some(Callback::ElementAhead { element: HILT, ahead: BEFORE_HILT });
            }
            WakizashiStep::Cuts => {
                let i = self.kozuka_part(t, h, (3, 0.025, 4));
                let part = &mut t.frame.parts[i];
                let [x, y, z] = w.ground;
                part.offset = [x, y - CUT_HEIGHT, z, 1.0];
                part.turn = [CUT_PITCH, wrapped(w.facing + CUT_TURN), CUT_ROLL];
                (part.origin[0], part.origin[2]) = (5.0, 5.0);
                w.trail = CutTrail::new(TRAIL_ENTRY, EDGES);
                t.frame.tasks.add(0, Job::Wakizashi(WakizashiJob::Trail));
            }
            WakizashiStep::Shocks => self.wakizashi_shocks(t, h, &mut w),
        }
        od.wakizashi = Some(w);
    }

    /// 10002110: to each target a shock over the ground he stands on, and the burst for when it is there.
    fn wakizashi_shocks(&mut self, t: &mut Toolkit, h: &mut Host, w: &mut Wakizashi) {
        let him = t.frame.targets.attacker_handle;
        let Some(api) = h.api.as_deref() else { return };
        let ([x, _, z], ground) = (api.chr_position(him), api.chr_ground(him));
        for n in 0..t.frame.targets.slots.len() {
            let (slot, body) = (t.frame.targets.slots[n], t.frame.targets.handle(n as i32));
            let Some(api) = h.api.as_deref() else { return };
            let stands = api.chr_position(body);
            let shock = Shock::new([x, ground, z], [stands[0], ground, stands[2]]);
            let [dx, dz] = [x - stands[0], z - stands[2]];
            let far = f64::from(dx * dx + dz * dz).sqrt() as f32 + 10.0;
            // 10002d60.
            let high = TALL.contains(&api.chr_id(slot)) || api.height_mode(slot) != 0;
            let (record, height) =
                if high { (1, api.chr_point(body, MIDDLE)[1].min(ground - 1.0)) } else { (2, ground - 1.0) };
            w.shocks.push(shock);
            t.frame.tasks.add(0, Job::Wakizashi(WakizashiJob::Shock(w.shocks.len() - 1)));
            let scale = (self.reel_random(h, 0.3) + 1.0) * 0.036;
            let i = self.kozuka_part(t, h, (record, scale, (far / SPEED) as i32));
            let sounds = self.file_sounds(&mut t.frame, SOUNDS);
            let part = &mut t.frame.parts[i];
            part.at_frame = Some(Callback::TargetHits);
            part.each_frame = Some(Callback::PadShakeEntry { table: 2, entry: 1 });
            part.value = u32::from(slot);
            part.offset = [stands[0], height, stands[2], 1.0];
            part.turn[1] = wrapped(shock.yaw + PI);
            part.sounds = Some(sounds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_loads_and_its_timelines_functions_are_known() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0432.dll")).unwrap();
        let e = Effect::load(432, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for at in [0x1000_95c0, 0x1000_95d8, 0x1000_95e4] {
            assert!(WakizashiStep::of(e.space.u32(at)).is_some(), "{at:#x}");
        }
        assert_eq!(TALL.map(|id| id), std::array::from_fn(|k| e.space.u32(0x1000_9628 + 4 * k as u32)));
        assert_eq!(e.space.u32(0x1000_9628 + 4 * TALL.len() as u32), u32::MAX);
    }

    /// The curve goes through its places, and a straight run of them stays straight.
    #[test]
    fn a_curve_goes_through_its_places() {
        let places = [[0.0, 0.0, 0.0], [3.0, 4.0, 0.0], [6.0, 8.0, 2.0], [6.0, 12.0, 9.0]];
        let c = Curve::through(&places).unwrap();
        for (p, &s) in places.iter().zip(&c.along) {
            let at = c.at(s);
            assert!((0..3).all(|k| (at[k] - p[k]).abs() < 1e-4), "{at:?} {p:?}");
        }
        let line = [[0.0; 3], [1.0, 0.0, 0.0], [3.0, 0.0, 0.0]];
        let at = Curve::through(&line).unwrap().at(0.5);
        assert!((at[0] - 1.5).abs() < 1e-5 && at[1] == 0.0);
        assert!(Curve::through(&[[1.0; 3]; 5]).is_none() && Curve::through(&line[..2]).is_none());
    }

    #[test]
    fn a_shock_goes_past_its_target() {
        let mut s = Shock::new([0.0, 5.0, 0.0], [0.0, 5.0, 100.0]);
        assert!((s.to[2] - 180.0).abs() < 1e-3 && s.to[0].abs() < 1e-3);
        let mut frames = 0;
        while s.step() {
            frames += 1;
        }
        // (The first stands where it starts; it is there a frame's way before the end.)
        assert_eq!((frames, s.at[2].round()), (8, 140.0));
    }

    #[test]
    fn the_trail_needs_three_places_and_fades_to_its_end() {
        let mut trail = CutTrail::new(TRAIL_ENTRY, EDGES);
        assert!(trail.fade());
        let end = |k: f32| [[k, 0.0, 0.0], [k, -10.0, 0.0]];
        assert!(trail.step(end(0.0)).is_none() && trail.step(end(1.0)).is_none());
        let d = trail.step(end(3.0)).unwrap();
        assert_eq!(d.pairs.len(), 64);
        let strength = |i: usize| d.pairs[i].1[3];
        assert!(strength(0) == 126.0 / 128.0 && strength(63) < 0.05 && strength(0) == strength(1));
        // The newest place first.
        assert_eq!(d.pairs[0].0[0][0], 3.0);
    }
}
