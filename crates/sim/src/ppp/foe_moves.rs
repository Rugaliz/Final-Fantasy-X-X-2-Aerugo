//! Foes' moves on the toolkit's frame made of their parts and motions alone: magic_0274 Stone Gaze and Cold Stare, 0276
//! Sonic Tail and Space Time Vorpal, 0314 Convergence and Mana Breath, 0365 Pharaoh's Curse, Calamity and Curse, 0469 and
//! 0551 Gravija, 0470, 0554 and 0590 Negation, 0472 (a body goes into its shell). Decompiles: work/decomp/magicNNNN.

use super::battle_magic::{Callback, Job, Toolkit, element_point};
use super::driver::{Effect, Host};
use super::geneaux::motions;
use super::monster_moves::{half_turned, toward};
use super::overdrives::{Fade, OverdriveState, turned};
use super::sdk::{Frame, TaskEnd};
use super::{RenderCall, StripsDraw};

/// The great light of 0469, 0551, 0470, 0554 and 0590 (part record 0): its size, how far over the attacker it stands, its
/// origin (x and z), its turn beside the attacker's; the other part's (record 1) size and the attacker's element it is at;
/// the sounds of both; the attacker's motions.
struct GreatLight {
    size: u32,
    over: f32,
    origin: [f32; 2],
    across: bool,
    own_size: u32,
    element: u32,
    own_sounds: u32,
    motions: Option<u32>,
}

impl GreatLight {
    const SOUNDS: u32 = 0x1000_5068;
    const DELAY: i32 = 0x46;
    const HITS_AT: i32 = 0x82;

    fn of(magic: u32) -> GreatLight {
        let gravija = |x: f32| GreatLight {
            size: 0x1000_42b4,
            over: 200.0,
            origin: [x, 200.0],
            across: false,
            own_size: 0x1000_42b8,
            element: 0x99,
            own_sounds: 0x1000_55f8,
            motions: Some(0x1000_5610),
        };
        let negation = |z: f32| GreatLight {
            size: 0x1000_428c,
            over: 150.0,
            origin: [-400.0, z],
            across: true,
            own_size: 0x1000_4294,
            element: 0x99,
            own_sounds: 0x1000_5580,
            motions: None,
        };
        match magic {
            469 => gravija(400.0),
            551 => gravija(-400.0),
            470 => negation(200.0),
            554 => negation(-200.0),
            // 0590.
            _ => GreatLight {
                over: -30.0,
                origin: [0.0, 120.0],
                own_size: 0x1000_4290,
                element: 0x97,
                ..negation(0.0)
            },
        }
    }
}

/// An angle and a quarter turn, within ±π.
fn quarter_turned(a: f32) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let v = a + FRAC_PI_2;
    if v > PI {
        v - TAU
    } else if v < -PI {
        v + TAU
    } else {
        v
    }
}

/// 0314's six motes' places in the attacker's element 0xb, four floats each, and their size.
const MOTE_PLACES: u32 = 0x1000_56a8;
const MOTE_SIZE: u32 = 0x1000_42e4;
const MOTES: u32 = 6;

/// 0276's haze over the picture: the frames before it, its first colours, and the lines of it.
const HAZE_WAITS: i32 = 0x16;
const HAZE_COMES: i32 = 0x18;
const HAZE_STAYS: i32 = 0x20;
const HAZE_LINES: usize = 0x40;
const HAZE_SHIFT: i32 = 0xc;

/// 0276's haze: it comes, changes colour twice and goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Haze {
    wait: i32,
    left: i32,
    phase: i32,
    pub(super) over: bool,
}

impl Haze {
    fn new() -> Haze {
        Haze { wait: HAZE_WAITS, left: HAZE_COMES, phase: 0, over: false }
    }

    /// 10003330: the frame's colour (red, green, blue, strength), if it is seen.
    fn step(&mut self) -> Option<[u8; 4]> {
        if self.wait > 0 {
            self.wait -= 1;
            return None;
        }
        if self.phase > 2 {
            self.over = true;
            return None;
        }
        self.left -= 1;
        let n = self.left;
        let [red, green, strength] = match self.phase {
            0 => [0x80, (n + 0x18) * 0x40 / 0x18, (0x18 - n) * 0x40 / 0x18],
            1 => [(n * 0x30 + 0xa00) / 0x20, (0x8c0 - n * 6) / 0x20, 0x40],
            _ => [(0x1000 - n * 0x30) / 0x20, (0x1000 - n * 0x3a) / 0x20, n * 0x40 / 0x20],
        };
        if n <= 0 {
            self.phase += 1;
            if self.phase < 3 {
                self.left = HAZE_STAYS;
            }
        }
        (!self.over).then_some([red as u8, green as u8, 0x80, strength as u8])
    }
}

impl Effect {
    /// The set-ups: 0274 10003400, 0276 10002e20, 0314 10001340, 0365 10002c10, 0469 / 0551 10001340, 0470 / 0554 / 0590
    /// 10001370, 0472 100031d0.
    pub(super) fn foe_move_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        match self.magic {
            274 => self.stone_gaze_set_up(t, od, h),
            276 => self.sonic_tail_set_up(t, od, h),
            314 => self.convergence_set_up(t, od, h),
            365 => self.curse_set_up(t, od, h),
            472 => self.shell_enter_set_up(t, od, h),
            _ => self.great_light_set_up(t, od, h),
        }
        t.frame.tasks.add(0, Job::PlainEnd);
    }

    /// A part of record `record` standing at the attacker, `over` it, turned as it is.
    fn at_attacker(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        (record, size, delay): (u32, u32, i32),
        over: f32,
    ) -> usize {
        let handle = t.frame.targets.attacker_handle;
        let i = self.file_part(&mut t.frame, h, record, size, delay, None);
        if let Some(api) = h.api.as_deref() {
            let at = api.chr_position(handle);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], at[1] + over, at[2], 1.0];
            p.turn[1] = turned(api.chr_facing(handle));
        }
        i
    }

    fn part_sounds(&mut self, t: &mut Toolkit, i: usize, events: u32) {
        let sounds = self.file_sounds(&mut t.frame, events);
        t.frame.parts[i].sounds = Some(sounds);
    }

    /// The great light: over the attacker 0x46 frames on, every hit on its frame 0x82; the other part goes with an element.
    fn great_light_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let file = GreatLight::of(self.magic);
        let i = self.at_attacker(t, h, (0, file.size, GreatLight::DELAY), file.over);
        let p = &mut t.frame.parts[i];
        p.callback_frame = GreatLight::HITS_AT;
        p.at_frame = Some(Callback::AllHits);
        if file.across {
            p.turn[1] = quarter_turned(p.turn[1]);
        }
        (p.origin[0], p.origin[2]) = (file.origin[0], file.origin[1]);
        self.part_sounds(t, i, GreatLight::SOUNDS);
        let i = self.at_attacker(t, h, (1, file.own_size, 0), 0.0);
        t.frame.parts[i].offset = [0.0, 0.0, 0.0, 1.0];
        t.frame.parts[i].each_frame = Some(Callback::AtElement(file.element));
        self.part_sounds(t, i, file.own_sounds);
        match file.motions {
            Some(list) => od.motions = motions(t, list),
            None => {
                od.motions.done = true;
                if let Some(api) = h.api.as_deref_mut() {
                    api.display_set(4);
                }
            }
        }
    }

    /// The gaze, from the attacker's element 0xe where it is when it opens; the first target's part with every hit 0x26
    /// frames on, facing the attacker's way; the picture white for a moment.
    fn stone_gaze_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let i = self.at_attacker(t, h, (1, 0x1000_52dc, 0x16), 0.0);
        t.frame.parts[i].each_frame = Some(Callback::GazeOpens);
        self.part_sounds(t, i, 0x1000_60fc);
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_52dc, 0x26, Some((0, Callback::AllHits)));
        if let Some(api) = h.api.as_deref() {
            let target = t.frame.targets.handle(0);
            let at = api.chr_position(target);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], api.chr_point(target, 6)[1], at[2], 1.0];
            p.turn[1] = half_turned(turned(api.chr_facing(t.frame.targets.attacker_handle)));
        }
        self.part_sounds(t, i, 0x1000_6708);
        od.fades.push(Fade {
            from: [0x80; 4],
            to: [0x80, 0x80, 0x80, 0],
            delay: 0x16,
            left: 0x10,
            frames: 0x10,
            hold: 0,
            blend: 0x48,
        });
        t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
        od.motions = motions(t, 0x1000_60dc);
    }

    /// The tail's part with the attacker's element 0x77; every target's with the hits, turned to the attacker; the haze.
    fn sonic_tail_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let i = self.at_attacker(t, h, (1, 0x1000_4258, 0x16), 0.0);
        t.frame.parts[i].each_frame = Some(Callback::AtElement(0x77));
        self.part_sounds(t, i, 0x1000_50fc);
        let here = t.frame.parts[i].offset;
        for k in 0..t.frame.targets.slots.len() {
            let i = self.file_part(&mut t.frame, h, 0, 0x1000_4254, 0x2e, Some((0, Callback::AllHits)));
            let Some(api) = h.api.as_deref() else { return };
            let target = t.frame.targets.handle(k as i32);
            let at = api.chr_position(target);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], api.chr_point(target, 6)[1], at[2], 1.0];
            p.turn[1] = toward(here[0] - at[0], here[2] - at[2]);
        }
        od.motions = motions(t, 0x1000_50dc);
        od.haze = Some(Haze::new());
        t.frame.tasks.add(0, Job::Haze);
    }

    /// The breath's part 7 under the attacker's middle, 70 before it; the first target's 13 over its ground with every hit
    /// 0x42 frames on, turned to it; six motes about the attacker's head.
    fn convergence_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let attacker = t.frame.targets.attacker_handle;
        let i = self.at_attacker(t, h, (1, 0x1000_42ec, 0), 0.0);
        let p = &mut t.frame.parts[i];
        let turn = p.turn[1];
        p.offset[1] = h.api.as_deref().map_or(0.0, |a| a.chr_point(attacker, 6)[1]) + 7.0;
        p.origin[2] = -70.0;
        self.part_sounds(t, i, 0x1000_5078);
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_42e8, 0x42, Some((0, Callback::AllHits)));
        if let Some(api) = h.api.as_deref() {
            let target = t.frame.targets.handle(0);
            let at = api.chr_position(target);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], api.chr_ground(target) - 13.0, at[2], 1.0];
            p.turn[1] = half_turned(turn);
        }
        for n in 0..MOTES {
            let i = self.file_part(&mut t.frame, h, 2, MOTE_SIZE, 0, None);
            let p = &mut t.frame.parts[i];
            p.value = n;
            p.turn[1] = turn;
            p.each_frame = Some(Callback::ConvergenceMote);
        }
        od.motions = motions(t, 0x1000_5024);
    }

    /// One part 3 over the first target's middle, turned as it is, with every hit on its frame 0x28.
    fn curse_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.motions.done = true;
        let i = self.file_part(&mut t.frame, h, 0, 0x1000_4288, 0, Some((0x28, Callback::AllHits)));
        if let Some(api) = h.api.as_deref() {
            let target = t.frame.targets.handle(0);
            let at = api.chr_position(target);
            let p = &mut t.frame.parts[i];
            p.offset = [at[0], api.chr_point(target, 6)[1] - 3.0, at[2], 1.0];
            p.turn[1] = turned(api.chr_facing(target));
        }
        self.part_sounds(t, i, 0x1000_50dc);
    }

    /// Two parts half a unit over the attacker's place, 100 and 75 frames on, with its motion and the sounds that follow it.
    fn shell_enter_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        self.at_attacker(t, h, (0, 0x1000_41ec, 100), -0.5);
        self.at_attacker(t, h, (1, 0x1000_41ec, 0x4b), -0.5);
        let sounds = self.file_sounds(&mut t.frame, 0x1000_50ec);
        t.frame.tasks.add(0, Job::FollowSounds(sounds));
        if let Some(api) = h.api.as_deref_mut() {
            api.set_scripts_byte(t.frame.targets.attacker, 0);
        }
        od.motions = motions(t, 0x1000_50dc);
    }

    /// A part's place on an element of the attacker, from the point `at` in the element's own frame.
    pub(super) fn part_on_element(
        &self,
        f: &mut Frame<Job, Callback>,
        h: &Host,
        i: usize,
        element: u32,
        at: [f32; 4],
    ) {
        match h.api.as_deref().and_then(|a| element_point(a, f.targets.attacker_handle, element, at)) {
            Some(at) => f.parts[i].offset = at,
            None => log::error!(
                "GAP: effect {}: the attacker's element {element:#x} has no place yet",
                self.magic
            ),
        }
    }

    /// 0314's 10001740: a mote at its own place about the attacker's head.
    pub(super) fn convergence_mote(&self, f: &mut Frame<Job, Callback>, h: &Host, i: usize) {
        let from = MOTE_PLACES + f.parts[i].value * 0x10;
        let at = std::array::from_fn(|k| self.space.f32(from + 4 * k as u32));
        self.part_on_element(f, h, i, 0xb, at);
    }

    /// 0276's 10003330: a frame of the haze.
    pub(super) fn haze_step(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        if let Some(colour) = t.overdrive.as_mut().and_then(|od| od.haze.as_mut()).and_then(Haze::step) {
            let strips = StripsDraw::new(h.crt, HAZE_LINES, HAZE_SHIFT, colour);
            self.render.push(RenderCall::Strips(Box::new(strips)));
        }
        TaskEnd::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_haze_comes_changes_and_goes() {
        let mut haze = Haze::new();
        let mut seen = Vec::new();
        let mut frames = 0;
        while !haze.over {
            seen.extend(haze.step());
            frames += 1;
        }
        assert_eq!((frames, seen.len()), (22 + 24 + 32 + 32 + 1, 24 + 32 + 32));
        assert_eq!(seen[0], [0x80, 125, 0x80, 2]);
        assert_eq!(seen[23], [0x80, 0x40, 0x80, 0x40]);
        assert_eq!(seen[55], [0x50, 0x46, 0x80, 0x40]);
        assert_eq!(seen[87], [0x80, 0x80, 0x80, 0]);
    }

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, records, sizes) in [
            (274, 2, vec![(0x1000_52dc, 0.2)]),
            (276, 2, vec![(0x1000_4254, 0.1), (0x1000_4258, 0.15)]),
            (314, 3, vec![(0x1000_42e4, 0.1), (0x1000_42e8, 0.15), (0x1000_42ec, 0.17)]),
            (365, 1, vec![(0x1000_4288, 0.07)]),
            (469, 2, vec![(0x1000_42b4, 1.5), (0x1000_42b8, 2.0)]),
            (551, 2, vec![(0x1000_42b4, 1.5), (0x1000_42b8, 2.0)]),
            (470, 2, vec![(0x1000_428c, 1.2), (0x1000_4294, 2.0)]),
            (554, 2, vec![(0x1000_428c, 1.2), (0x1000_4294, 2.0)]),
            (590, 2, vec![(0x1000_428c, 0.2), (0x1000_4290, 0.8)]),
            (472, 2, vec![(0x1000_41ec, 0.6)]),
        ] {
            let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let e = Effect::load(magic, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            for n in 0..records {
                assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + n * 4), 0, "{magic}: record {n}");
            }
            for (at, size) in sizes {
                assert_eq!(e.space.f32(at), size, "{magic}: {at:#x}");
            }
        }
    }
}
