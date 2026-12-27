//! The thread programs (the engine's "KeTh" family): lightning: paths that grow from an object toward a
//! chain of target points with a random wander, may branch, and are drawn as ribbons.
//!
//! - pppKeThRes*: a pool of threads in the program's work (how many, and the points of each).
//! - pppKeThTp: a target point, at its object's place, with the next target of its chain.
//! - pppKeThSft: rates that shift a thread emitter's values every frame.
//! - pppKeTh: the emitter: its values, its threads, their step and their draw.
//! - pppKeThHitBorn: an object where a thread has reached its end.

use super::{at, child, key_target, vec4, works, works3};
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, normalize, rot_x, rot_y, rot_z};
use crate::ppp::{
    Program, RenderCall, Run, SCRATCH_VECTOR, ThreadList, ThreadPoint, ThreadStyle, ThreadsDraw,
};

/// A pool's layout: how many threads it has, the points of each, the size of one, the first free one, and
/// where they start.
mod pool {
    pub const THREADS: u32 = 0;
    pub const POINTS: u32 = 1;
    pub const SIZE: u32 = 2;
    pub const FREE: u32 = 4;
    pub const FIRST: u32 = 0x10;
}

/// A thread's layout.
mod thread {
    /// The next thread of the emitter, and the address of the link that names this one.
    pub const NEXT: u32 = 0;
    pub const LINK: u32 = 4;
    /// The same two for the branches that leave one point.
    pub const BRANCH_NEXT: u32 = 8;
    pub const BRANCH_LINK: u32 = 0xc;
    pub const TARGET: u32 = 0x14;
    /// Its length in points (with a fraction), and the points already taken off its start.
    pub const LENGTH: u32 = 0x18;
    pub const SHED: u32 = 0x1c;
    /// How deep its branching is.
    pub const DEPTH: u32 = 0x1e;
    /// The points its colours and width have stepped past.
    pub const STEPPED: u32 = 0x30;
    /// The ring of points: its first, its last, its size, and the two runs' counts.
    pub const FIRST: u32 = 0x34;
    pub const LAST: u32 = 0x36;
    pub const RING: u32 = 0x37;
    pub const RUN: u32 = 0x38;
    pub const WRAPPED_RUN: u32 = 0x3c;
    pub const FLAGS: u32 = 0x3e;
    pub const POINTS: u32 = 0x40;
}

/// A thread's flags.
mod flag {
    /// Its length is held.
    pub const HELD: u32 = 2;
    /// It reached its full span and now moves on, losing a point for each it gains.
    pub const FULL: u32 = 4;
    /// Its start was cut off: it ends, or runs out when it may.
    pub const CUT: u32 = 8;
    pub const OVER: u32 = 0x10;
    pub const RUNNING_OUT: u32 = 0x20;
    pub const ARRIVED: u32 = 0x40;
    /// It runs out once it arrives or is full.
    pub const RUNS_OUT: u32 = 0x80;
    /// It starts at the emitter (not a branch).
    pub const ROOT: u32 = 0x100;
    pub const FOLLOWS_OBJECT: u32 = 0x200;
    pub const UNIT_HEADING: u32 = 0x400;
    pub const REACHED_END: u32 = 0x800;
    pub const DRAWN_BACKWARDS: u32 = 0x1000;
    pub const NEAR_TARGET: u32 = 0x2000;
}

/// A point of a thread (0x30 bytes): its place (w 1), the branches that leave it, its roughness (how much
/// thinner the ribbon is there), its heading.
mod point {
    pub const SIZE: u32 = 0x30;
    pub const W: u32 = 0xc;
    pub const BRANCHES: u32 = 0x18;
    pub const ROUGHNESS: u32 = 0x1c;
    pub const HEADING: u32 = 0x20;
}

/// A target's layout after its place: the mark that its thread leaves it outward, its reach, its extra pull,
/// its core, the next target.
mod target {
    pub const LEAVES: u32 = 0xc;
    pub const REACH: u32 = 0x10;
    pub const PULL: u32 = 0x14;
    pub const CORE: u32 = 0x18;
    pub const NEXT: u32 = 0x1c;
}

/// The emitter's layout (pppKeTh's first work).
mod emitter {
    pub const THREADS: u32 = 0;
    pub const FLAGS: u32 = 4;
    /// The centre's and the edges' colours, then the bytes they step by at each point.
    pub const CENTRE: u32 = 0x10;
    pub const EDGE: u32 = 0x14;
    pub const CENTRE_STEP: u32 = 0x20;
    pub const EDGE_STEP: u32 = 0x24;
    pub const WIDTH: u32 = 0x1c;
    pub const WIDTH_STEP: u32 = 0x2c;
    pub const SEGMENT: u32 = 0x30;
    /// How much of a new heading a point takes (the rest is its last one).
    pub const FOLLOW: u32 = 0x34;
    pub const WANDER: u32 = 0x38;
    pub const PULL: u32 = 0x3c;
    /// The inner edge's place across the ribbon.
    pub const INNER: u32 = 0x40;
    /// The points a thread grows by each frame.
    pub const GROWTH: u32 = 0x44;
    /// How much the roughness thins the ribbon, and how fast it walks.
    pub const THINNING: u32 = 0x48;
    pub const ROUGHENING: u32 = 0x4c;
    pub const BRANCH_DEPTH: u32 = 0x50;
    pub const BRANCH_MASK: u32 = 0x51;
    /// The points of a full thread.
    pub const SPAN: u32 = 0x52;
    pub const POOL: u32 = 0x60;
    pub const TARGET: u32 = 0x64;
    pub const REACH: u32 = 0x68;
    pub const SPEED: u32 = 0x6c;
    /// The sixteen i16 behind the four colours.
    pub const COLOURS: u32 = 0x70;
}

/// The emitter's own flags.
mod emitter_flag {
    /// Every root thread runs out from the next step on.
    pub const RUN_OUT: u8 = 2;
    pub const THREADS_RUN_OUT: u8 = 4;
    pub const UNIT_HEADING: u8 = 8;
    pub const FOLLOWS_OBJECT: u8 = 0x10;
    pub const DRAWN_BACKWARDS: u8 = 0x20;
}

/// The engine's own pi and radians per degree (a wander key's degrees are taken times both).
#[allow(clippy::approx_constant)]
const ENGINE_PI: f64 = 3.141_592_654;
const ENGINE_RADIANS: f64 = 0.017_453_292_522_222_223;

fn d(x: f32) -> f64 {
    f64::from(x)
}

fn copy_xyz(r: &mut Run, dst: u32, v: [f32; 4]) {
    for (i, x) in v.into_iter().take(3).enumerate() {
        r.m.set_f32(dst + 4 * i as u32, x);
    }
}

fn add_i16(r: &mut Run, dst: u32, src: u32) {
    let v = r.m.u16(dst).wrapping_add(r.m.u16(src));
    r.m.set_u16(dst, v);
}

fn add_f32(r: &mut Run, dst: u32, src: u32) {
    let v = r.m.f32(src) + r.m.f32(dst);
    r.m.set_f32(dst, v);
}

fn or_flags(r: &mut Run, t: u32, flags: u32) {
    let v = r.m.u16(t + thread::FLAGS) | flags as u16;
    r.m.set_u16(t + thread::FLAGS, v);
}

/// PppKeThRes*'s pool: `threads` threads of `points` points, all free.
fn pool_init(r: &mut Run, o: u32, rf: u32, threads: u8, points: u8) {
    let (wa, _) = works(r, rf);
    pool_lay(r, at(o, wa), threads, points);
}

fn pool_lay(r: &mut Run, p: u32, threads: u8, points: u8) {
    let size = u16::from(points.wrapping_sub(1)) * 0x30 + 0x80;
    r.m.set_u8(p + pool::THREADS, threads);
    r.m.set_u8(p + pool::POINTS, points);
    r.m.set_u16(p + pool::SIZE, size);
    let mut t = p + pool::FIRST;
    r.m.set_u32(p + pool::FREE, t);
    for _ in 1..threads {
        let next = t + u32::from(size);
        r.m.set_u32(t, next);
        t = next;
    }
    r.m.set_u32(t, 0);
}

/// A free thread of the pool, taken (0: none).
fn pool_take(r: &mut Run, p: u32) -> u32 {
    let t = r.m.u32(p + pool::FREE);
    if t != 0 {
        let next = r.m.u32(t + thread::NEXT);
        r.m.set_u32(p + pool::FREE, next);
    }
    t
}

/// A new thread (its points' ring `ring` long): no length, one point.
fn thread_init(r: &mut Run, t: u32, ring: u8) {
    for at in [
        thread::NEXT,
        thread::LINK,
        thread::BRANCH_NEXT,
        thread::BRANCH_LINK,
        thread::TARGET,
        thread::POINTS + point::BRANCHES,
    ] {
        r.m.set_u32(t + at, 0);
    }
    r.m.set_f32(t + thread::LENGTH, 0.0);
    for at in [thread::SHED, thread::FIRST, thread::RUN, thread::WRAPPED_RUN, thread::FLAGS] {
        r.m.set_u16(t + at, 0);
    }
    r.m.set_u8(t + thread::DEPTH, 0);
    r.m.set_u8(t + thread::LAST, 0);
    r.m.set_u8(t + thread::RING, ring);
    r.m.set_f32(t + thread::POINTS + point::W, 1.0);
}

/// The emitter's first thread (KeThCp_AddBp): from the object's place, along the heading.
fn add_root(r: &mut Run, w: u32, p: u32, place: [f32; 4], heading: [f32; 4]) {
    let t = pool_take(r, p);
    if t == 0 {
        return;
    }
    let ring = r.m.u8(p + pool::POINTS);
    thread_init(r, t, ring);
    r.m.set_f32(t + thread::POINTS + point::ROUGHNESS, 0.0);
    r.m.set_f32(t + thread::STEPPED, 0.0);
    let own = r.m.u8(w + emitter::FLAGS);
    let mut flags = flag::ROOT;
    for (bit, gives) in [
        (emitter_flag::THREADS_RUN_OUT, flag::RUNS_OUT),
        (emitter_flag::FOLLOWS_OBJECT, flag::FOLLOWS_OBJECT),
        (emitter_flag::UNIT_HEADING, flag::UNIT_HEADING),
        (emitter_flag::DRAWN_BACKWARDS, flag::DRAWN_BACKWARDS),
    ] {
        if own & bit != 0 {
            flags |= gives;
        }
    }
    or_flags(r, t, flags);
    copy_xyz(r, t + thread::POINTS, place);
    copy_xyz(r, t + thread::POINTS + point::HEADING, heading);
    link(r, w + emitter::THREADS, t, thread::NEXT, thread::LINK);
}

/// `t` put first in the list whose head link is at `head` (its next and back links at the two offsets).
fn link(r: &mut Run, head: u32, t: u32, next_at: u32, link_at: u32) {
    let next = r.m.u32(head);
    if next != 0 {
        r.m.set_u32(next + link_at, t + next_at);
    }
    r.m.set_u32(t + next_at, next);
    r.m.set_u32(t + link_at, head);
    r.m.set_u32(head, t);
}

/// The branches that leave a point cut from it: each takes `flags` and has no place in the point's list.
fn cut_branches(r: &mut Run, point_at: u32, flags: u32) {
    let mut b = r.m.u32(point_at + point::BRANCHES);
    while b != 0 {
        or_flags(r, b, flags);
        r.m.set_u32(b + thread::BRANCH_LINK, 0);
        b = r.m.u32(b + thread::BRANCH_NEXT);
    }
}

/// A thread's end (KeThBP_Quit): the branches of all its points cut, itself out of its point's branches.
fn thread_quit(r: &mut Run, t: u32) {
    let flags = u32::from(r.m.u16(t + thread::FLAGS)) & flag::RUNNING_OUT | flag::CUT;
    let first = u32::from(r.m.u16(t + thread::FIRST));
    for i in 0..u32::from(r.m.u16(t + thread::WRAPPED_RUN)) {
        cut_branches(r, t + thread::POINTS + i * point::SIZE, flags);
    }
    for i in 0..u32::from(r.m.u16(t + thread::RUN)) {
        cut_branches(r, t + thread::POINTS + (first + i) * point::SIZE, flags);
    }
    let (next, back) = (r.m.u32(t + thread::BRANCH_NEXT), r.m.u32(t + thread::BRANCH_LINK));
    if back != 0 {
        if next != 0 {
            r.m.set_u32(next + thread::BRANCH_LINK, back);
        }
        r.m.set_u32(back, next);
    }
}

/// A target as a thread reads it.
#[derive(Clone, Copy)]
struct Target {
    at: u32,
    place: [f32; 4],
    leaves: f32,
    reach: f32,
    pull: f32,
    core: f32,
}

impl Target {
    fn read(r: &Run, at: u32) -> Target {
        Target {
            at,
            place: vec4(r, at),
            leaves: r.m.f32(at + target::LEAVES),
            reach: r.m.f32(at + target::REACH),
            pull: r.m.f32(at + target::PULL),
            core: r.m.f32(at + target::CORE),
        }
    }

    /// The thread is done with it: it came inside the core, or (a target left outward) went out of it.
    fn passed(&self, distance: f32) -> bool {
        if self.leaves == 0.0 { distance < self.core } else { self.core < distance }
    }

    /// How much of the way to it a heading takes at `distance`: the emitter's pull, and more inside its reach.
    fn pull_at(&self, distance: f32, base: f32) -> f32 {
        if self.reach > distance {
            ((d(self.pull) - (d(distance) - d(self.core)) * d(self.pull) / (d(self.reach) - d(self.core)))
                + d(base)) as f32
        } else {
            base
        }
    }
}

/// What steers the threads: the emitter's values for one frame.
struct Steering {
    follow: f32,
    wander: f32,
    pull: f32,
    roughening: f32,
}

/// A thread's growing end.
struct Tip {
    place: [f32; 4],
    heading: [f32; 4],
    unit: bool,
}

impl Tip {
    /// The way to the target and its distance.
    fn toward(&self, target: &Target) -> ([f32; 4], f32) {
        let way: [f32; 4] = std::array::from_fn(|i| target.place[i] - self.place[i]);
        let squared = d(way[0]) * d(way[0]) + d(way[1]) * d(way[1]) + d(way[2]) * d(way[2]);
        (way, squared.sqrt() as f32)
    }

    fn unit_if_asked(&mut self) {
        if self.unit {
            self.heading = normalize(self.heading);
        }
    }

    /// The heading pulled along `way` by `pull`.
    fn pulled(&mut self, way: [f32; 4], pull: f32) {
        let way = normalize(way);
        let rest = (1.0 - d(pull)) as f32;
        for (h, w) in self.heading.iter_mut().zip(way).take(3) {
            *h = (d(rest) * d(*h) + d(w) * d(pull)) as f32;
        }
        self.unit_if_asked();
    }

    /// The heading turned at random about a random axis; gives the random number drawn.
    fn wandered(&mut self, r: &mut Run, wander: f32) -> i32 {
        let drawn = r.vu_int();
        let angle = (d((drawn % 1001 - 500) as f32) * d(wander) / 500.0) as f32;
        let turn: Mat = match drawn % 3 {
            0 => rot_x(&IDENTITY, angle),
            1 => rot_y(&IDENTITY, angle),
            _ => rot_z(&IDENTITY, angle),
        };
        self.heading = apply4(&turn, self.heading);
        drawn
    }

    /// The heading blended with a point's last one.
    fn blended(&mut self, last: [f32; 4], follow: f32) {
        let rest = (1.0 - d(follow)) as f32;
        for (h, l) in self.heading.iter_mut().zip(last).take(3) {
            *h = (d(follow) * d(*h) + d(l) * d(rest)) as f32;
        }
        self.unit_if_asked();
    }
}

/// The roughness after one step of its random walk from `last` (0 to 1).
fn roughened(drawn: i32, roughening: f32, last: f32) -> f32 {
    let step = ((d(drawn as f32) * 3.051_757_812_5e-5 * 2.0 - 1.0) * d(roughening)) as f32;
    let v = step + last;
    v.clamp(0.0, 1.0)
}

/// The end of a thread that came to its last target: its length is what it has, and the branches of the
/// points past that (`left` of them, from the one after `index`) are cut.
fn cut_rest(r: &mut Run, t: u32, mut index: u32, ring: u32, left: i32, flags: u32) {
    for _ in 0..left {
        index += 1;
        if index == ring {
            index = 0;
        }
        cut_branches(r, t + thread::POINTS + index * point::SIZE, flags);
    }
}

/// One frame of a thread (KeThBP_Update): how far it grows (and what it sheds at its start), then every point
/// from its start again — pulled toward its targets, turned at random, blended with where it headed — and the
/// new ones, which may branch.
fn thread_step(r: &mut Run, values: u32, p: u32, root_target: u32, t: u32) {
    let mut flags = u32::from(r.m.u16(t + thread::FLAGS));
    let unit = flags & flag::UNIT_HEADING != 0;
    if flags & flag::REACHED_END != 0 {
        flags = flags & !flag::REACHED_END | flag::ARRIVED;
    }
    if flags & flag::CUT != 0 {
        if flags & flag::RUNNING_OUT == 0 {
            r.m.set_u16(t + thread::FLAGS, (flags | flag::OVER) as u16);
            return;
        }
        flags = flags & !flag::CUT | flag::ROOT;
    }

    // How far it grows.
    let mut length = r.m.f32(t + thread::LENGTH);
    let mut shed_total = i32::from(r.m.u16(t + thread::SHED));
    let length_before = length as i32;
    let ring = u32::from(r.m.u8(t + thread::RING));
    let branch_mask = i32::from(r.m.u8(values + emitter::BRANCH_MASK));
    let depth_limit = r.m.u8(values + emitter::BRANCH_DEPTH);
    let mut may_branch = branch_mask != 0xff && r.m.u8(t + thread::DEPTH) < depth_limit;
    let grown = d(r.m.f32(values + emitter::GROWTH)) + d(length);
    let mut gained = grown as i32 - length_before;
    let fraction = ((grown - f64::from(length_before as f32)) - f64::from(gained as f32)) as f32;
    if (0.999_999..=1.0).contains(&d(fraction)) {
        gained += 1;
    }
    let mut shed = gained;
    if flags & flag::HELD != 0 {
        gained = 0;
    } else {
        length = grown as f32;
        if flags & flag::FULL == 0 {
            let span = i32::from(r.m.u8(values + emitter::SPAN));
            let reached = length as i32;
            if span <= reached {
                if flags & flag::RUNS_OUT != 0 {
                    flags |= flag::RUNNING_OUT;
                }
                shed = reached - span;
                if flags & flag::RUNNING_OUT == 0 {
                    length = span as f32;
                    gained -= shed;
                } else {
                    flags = flags & !flag::FOLLOWS_OBJECT | flag::FULL;
                }
            }
        }
    }
    let running_out = flags & flag::RUNNING_OUT;
    let target_at = if running_out == 0 {
        shed = 0;
        if flags & flag::ROOT != 0 {
            r.m.set_u32(t + thread::TARGET, root_target);
            root_target
        } else {
            r.m.u32(t + thread::TARGET)
        }
    } else {
        shed_total += shed;
        let target_at = r.m.u32(t + thread::TARGET);
        if target_at == 0 || length_before <= shed_total {
            or_flags(r, t, flag::OVER);
            return;
        }
        target_at
    };

    // The points shed at its start.
    let mut index = u32::from(r.m.u16(t + thread::FIRST));
    for _ in 0..shed {
        cut_branches(r, t + thread::POINTS + index * point::SIZE, running_out | flag::CUT);
        index += 1;
        if index == ring {
            index = 0;
        }
    }
    r.m.set_u16(t + thread::FIRST, index as u16);
    let stepped = shed as f32 + r.m.f32(t + thread::STEPPED);
    r.m.set_f32(t + thread::STEPPED, stepped);

    let segment = r.m.f32(values + emitter::SEGMENT);
    let steering = Steering {
        follow: r.m.f32(values + emitter::FOLLOW),
        wander: r.m.f32(values + emitter::WANDER),
        pull: r.m.f32(values + emitter::PULL),
        roughening: r.m.f32(values + emitter::ROUGHENING),
    };
    let mut target = Target::read(r, target_at);
    let mut last_at = t + thread::POINTS + index * point::SIZE;
    let mut heading = vec4(r, last_at + point::HEADING);
    heading[3] = 0.0;
    let mut tip = Tip { place: vec4(r, last_at), heading, unit };
    let kept = length_before - shed_total;
    let count = gained + kept;
    if flags & flag::ROOT != 0 && running_out == 0 {
        let first_heading = heading;
        let (way, distance) = tip.toward(&target);
        tip.pulled(way, target.pull_at(distance, steering.pull));
        tip.wandered(r, steering.wander);
        tip.blended(first_heading, steering.follow);
    }

    let mut walked = 0;
    loop {
        let (way, distance) = tip.toward(&target);
        if target.passed(distance) {
            let next = r.m.u32(target.at + target::NEXT);
            if next == 0 {
                length = (shed_total + walked) as f32;
                r.m.set_u8(t + thread::LAST, index as u8);
                flags |= flag::REACHED_END;
                cut_rest(r, t, index, ring, kept - walked, flags & flag::RUNNING_OUT | flag::CUT);
                if flags & flag::RUNS_OUT != 0 {
                    flags |= flag::RUNNING_OUT;
                }
                break;
            }
            target = Target::read(r, next);
            if walked == 0 {
                r.m.set_u32(t + thread::TARGET, next);
            }
        }
        walked += 1;
        if count < walked {
            r.m.set_u8(t + thread::LAST, index as u8);
            break;
        }
        index += 1;
        if index == ring {
            index = 0;
        }
        let here = t + thread::POINTS + index * point::SIZE;
        let (left_place, left_heading) = (tip.place, tip.heading);
        for (x, h) in tip.place.iter_mut().zip(tip.heading) {
            *x += segment * h;
        }
        copy_xyz(r, here, tip.place);
        if target.reach > distance {
            flags |= flag::NEAR_TARGET;
        } else {
            flags &= !flag::NEAR_TARGET;
        }
        tip.pulled(way, target.pull_at(distance, steering.pull));
        let drawn = tip.wandered(r, steering.wander);
        let last_roughness = r.m.f32(last_at + point::ROUGHNESS);
        if walked <= kept {
            let own_heading = vec4(r, here + point::HEADING);
            tip.blended(own_heading, steering.follow);
            let walked_to = roughened(drawn, steering.roughening, last_roughness);
            let own = r.m.f32(here + point::ROUGHNESS);
            let own = ((d(walked_to) - d(own)) * d(steering.follow) + d(own)) as f32;
            r.m.set_f32(here + point::ROUGHNESS, own);
            let mut b = r.m.u32(here + point::BRANCHES);
            while b != 0 {
                let start = t_point(r, b);
                copy_xyz(r, start, left_place);
                copy_xyz(r, start + point::HEADING, left_heading);
                r.m.set_f32(start + point::ROUGHNESS, own);
                r.m.set_u32(b + thread::TARGET, target.at);
                b = r.m.u32(b + thread::BRANCH_NEXT);
            }
        } else {
            r.m.set_u32(here + point::BRANCHES, 0);
            r.m.set_f32(here + point::W, 1.0);
            let rough = roughened(drawn, steering.roughening, last_roughness);
            r.m.set_f32(here + point::ROUGHNESS, rough);
            if may_branch && drawn & branch_mask == 0 {
                let b = pool_take(r, p);
                if b == 0 {
                    may_branch = false;
                } else {
                    let depth = r.m.u8(t + thread::DEPTH).wrapping_add(1);
                    r.m.set_u8(t + thread::DEPTH, depth);
                    let points = r.m.u8(p + pool::POINTS);
                    thread_init(r, b, points);
                    let inherited =
                        u32::from(r.m.u16(t + thread::FLAGS)) & (flag::DRAWN_BACKWARDS | flag::UNIT_HEADING);
                    or_flags(r, b, inherited);
                    r.m.set_u32(b + thread::TARGET, target.at);
                    r.m.set_u8(b + thread::DEPTH, depth);
                    let stepped = ((d(r.m.f32(t + thread::STEPPED)) + f64::from(length_before as f32))
                        + f64::from(walked as f32))
                        - f64::from(kept as f32);
                    r.m.set_f32(b + thread::STEPPED, stepped as f32);
                    copy_xyz(r, b + thread::POINTS, left_place);
                    copy_xyz(r, b + thread::POINTS + point::HEADING, left_heading);
                    r.m.set_f32(b + thread::POINTS + point::ROUGHNESS, last_roughness);
                    link(r, t + thread::NEXT, b, thread::NEXT, thread::LINK);
                    link(r, here + point::BRANCHES, b, thread::BRANCH_NEXT, thread::BRANCH_LINK);
                }
                may_branch = may_branch && r.m.u8(t + thread::DEPTH) < depth_limit;
            }
        }
        copy_xyz(r, here + point::HEADING, tip.heading);
        last_at = here;
    }

    // The ring's two runs.
    let (first, last) = (r.m.u16(t + thread::FIRST), u16::from(r.m.u8(t + thread::LAST)));
    let (run, wrapped) = match first.cmp(&last) {
        std::cmp::Ordering::Less => (last - first + 1, 0),
        std::cmp::Ordering::Greater => ((ring as u16).wrapping_sub(first), last + 1),
        std::cmp::Ordering::Equal => (0, 0),
    };
    r.m.set_u16(t + thread::RUN, run);
    r.m.set_u16(t + thread::WRAPPED_RUN, wrapped);
    r.m.set_f32(t + thread::LENGTH, length);
    r.m.set_u16(t + thread::SHED, shed_total as u16);
    r.m.set_u16(t + thread::FLAGS, flags as u16);
}

/// The address of a thread's first point.
fn t_point(r: &Run, t: u32) -> u32 {
    t + thread::POINTS + u32::from(r.m.u16(t + thread::FIRST)) * point::SIZE
}

/// An emitter whose parts are not all in one place: its threads and flags, its values (0x10 before them: they are named by
/// their places in pppKeTh's work), its pool, its target.
#[derive(Debug, Clone, Copy)]
pub struct Cast {
    pub threads: u32,
    pub values: u32,
    pub pool: u32,
    pub target: u32,
}

/// 764bb0: a pool of `threads` threads of `points` points, all free.
pub fn pool_make(r: &mut Run, pool: u32, threads: u8, points: u8) {
    pool_lay(r, pool, threads, points);
}

/// 764800: an emitter with no thread out yet and no flags.
pub fn emitter_init(r: &mut Run, c: Cast) {
    r.m.set_u32(c.threads + emitter::THREADS, 0);
    r.m.set_u8(c.threads + emitter::FLAGS, 0);
}

/// 764bb0 and 764800: `threads` threads of `points` points for it, none sent out yet, no flags.
pub fn cast_init(r: &mut Run, c: Cast, threads: u8, points: u8) {
    pool_lay(r, c.pool, threads, points);
    emitter_init(r, c);
}

/// Its thread sent out (7644d0).
pub fn cast_add(r: &mut Run, c: Cast, place: [f32; 4], heading: [f32; 4]) {
    add_root(r, c.threads, c.pool, place, heading);
}

/// The place of the first thread's point `n`, or of its last one (and true) when it is not that long yet.
pub fn point_along(r: &Run, c: Cast, n: i32) -> Option<([f32; 3], bool)> {
    let t = r.m.u32(c.threads + emitter::THREADS);
    if t == 0 {
        return None;
    }
    let length = r.m.f32(t + thread::LENGTH) as i32;
    let at = t + thread::POINTS + n.min(length) as u32 * point::SIZE;
    Some((std::array::from_fn(|k| r.m.f32(at + 4 * k as u32)), length <= n))
}

/// The place of its first thread's last point, once that thread has reached its end.
pub fn first_arrived(r: &Run, c: Cast) -> Option<[f32; 3]> {
    first_tip(r, c, flag::REACHED_END)
}

/// The place of its first thread's last point, once that thread is near its target.
pub fn first_near(r: &Run, c: Cast) -> Option<[f32; 3]> {
    first_tip(r, c, flag::NEAR_TARGET)
}

fn first_tip(r: &Run, c: Cast, mark: u32) -> Option<[f32; 3]> {
    let t = r.m.u32(c.threads + emitter::THREADS);
    // (None is out before the emitter's first run.)
    if t == 0 || u32::from(r.m.u16(t + thread::FLAGS)) & mark == 0 {
        return None;
    }
    let last = t + thread::POINTS + u32::from(r.m.u8(t + thread::LAST)) * point::SIZE;
    Some(std::array::from_fn(|k| r.m.f32(last + 4 * k as u32)))
}

/// 7645e0 (InitVFXPath3RenderData): its threads drawn, as `object`; `stepped`: they stepped this frame.
pub fn cast_draw(r: &mut Run, c: Cast, object: u32, colour: [f32; 4], clip: Mat, stepped: bool) {
    let draw = threads_draw(r, c, stepped);
    let draw = ThreadsDraw {
        object,
        ref_index: 0,
        create: super::blend_state(0x48),
        scale: [1.0, f32::from_bits(0x3f8a_aaab)],
        colour,
        clip,
        ..draw
    };
    r.render.push(RenderCall::Threads(Box::new(draw)));
}

/// One frame of an emitter's threads: those that follow the object start at its place and heading, each
/// steps, and those that are over go back to the pool.
pub fn threads_step(r: &mut Run, c: Cast, place: [f32; 4], heading: [f32; 4]) {
    let Cast { threads: w, values, pool: p, target: root_target } = c;
    let own = r.m.u8(w + emitter::FLAGS);
    let mut asked = 0;
    if own & emitter_flag::RUN_OUT != 0 {
        asked = flag::RUNNING_OUT;
        r.m.set_u8(w + emitter::FLAGS, own & !emitter_flag::RUN_OUT);
    }
    let mut t = r.m.u32(w + emitter::THREADS);
    while t != 0 {
        let flags = u32::from(r.m.u16(t + thread::FLAGS));
        if flags & flag::FOLLOWS_OBJECT != 0 {
            let start = t_point(r, t);
            copy_xyz(r, start, place);
            copy_xyz(r, start + point::HEADING, heading);
        }
        if flags & flag::ROOT != 0 {
            or_flags(r, t, asked);
        }
        thread_step(r, values, p, root_target, t);
        let next = r.m.u32(t + thread::NEXT);
        if u32::from(r.m.u16(t + thread::FLAGS)) & flag::OVER != 0 {
            let back = r.m.u32(t + thread::LINK);
            if next != 0 {
                r.m.set_u32(next + thread::LINK, back);
            }
            r.m.set_u32(back, next);
            thread_quit(r, t);
            let free = r.m.u32(p + pool::FREE);
            r.m.set_u32(t, free);
            r.m.set_u32(p + pool::FREE, t);
        }
        t = next;
    }
}

/// PppKeThTp: a target. On the key's time its reach, core and pull, and the next target (work key +0x14 of
/// the first object of slot key +0x10); every frame its object's place.
fn target_point(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _) = works(r, rf);
    let w = at(o, wa);
    if r.m.u32(o + 0xc) == r.m.u32(key) {
        for (dst, src) in [(target::REACH, 8), (target::CORE, 4), (target::PULL, 0xc)] {
            let v = r.m.u32(key + src);
            r.m.set_u32(w + dst, v);
        }
        let next = key_target(r, r.m.u32(key + 0x10), r.m.u32(key + 0x14));
        r.m.set_u32(w + target::NEXT, if next == SCRATCH_VECTOR { 0 } else { next });
    }
    if !r.paused {
        let place = vec4(r, o + 0x40);
        copy_xyz(r, w, place);
    }
}

fn target_point_init(r: &mut Run, o: u32, rf: u32) {
    target_init(r, o, rf, 0.0);
}

/// PppKeThTp2's: a target left outward.
fn target_point_outward_init(r: &mut Run, o: u32, rf: u32) {
    target_init(r, o, rf, 1.0);
}

fn target_init(r: &mut Run, o: u32, rf: u32, leaves: f32) {
    let (wa, _) = works(r, rf);
    r.m.set_u32(at(o, wa) + target::NEXT, 0);
    r.m.set_f32(at(o, wa) + target::LEAVES, leaves);
}

/// PppKeThSft: rates (the first work: sixteen i16 for the colours, then the width's, the follow's, the speed's
/// and the pull's) that take the key's on its time and are added to an emitter (the second work) every frame;
/// the key's time also sets the emitter's branch depth.
fn shift(r: &mut Run, o: u32, key: u32, rf: u32) {
    if r.paused {
        return;
    }
    let (wa, wb) = works(r, rf);
    let (a, w) = (at(o, wa), at(o, wb));
    if r.m.u32(o + 0xc) == r.m.u32(key) {
        let depth = r.m.u8(key + 0x38);
        r.m.set_u8(w + emitter::BRANCH_DEPTH, depth);
        for i in 0..4 {
            add_f32(r, a + 0x20 + 4 * i, key + 0x28 + 4 * i);
        }
        for i in 0..16 {
            add_i16(r, a + 2 * i, key + 8 + 2 * i);
        }
        if r.m.u32(o + 0xc) == 0 {
            return;
        }
    }
    for (dst, rate) in
        [(emitter::SPEED, 0x28), (emitter::WIDTH, 0x20), (emitter::FOLLOW, 0x24), (emitter::PULL, 0x2c)]
    {
        add_f32(r, w + dst, a + rate);
    }
    for i in 0..16 {
        add_i16(r, w + emitter::COLOURS + 2 * i, a + 2 * i);
    }
}

fn shift_init(r: &mut Run, o: u32, rf: u32) {
    let (wa, _) = works(r, rf);
    super::set(r, at(o, wa), &[0; 12]);
}

/// PppKeThHitBorn (759d80): each frame an object of slot key +4 for every thread of the emitter (the first work) that has reached
/// its end, there (work key +8); without its switch (key byte +0xc, kept in the second work) only where the end is not the
/// target, and never in magic 0xcb (Meteor).
fn hit_born(r: &mut Run, o: u32, key: u32, rf: u32) {
    const EVERY: u8 = 2;
    let (wa, wb) = works(r, rf);
    let kept = at(o, wb);
    if r.m.u32(o + 0xc) == r.m.u32(key) {
        let flags = r.m.u8(kept) & !EVERY | if r.m.u8(key + 0xc) != 0 { EVERY } else { 0 };
        r.m.set_u8(kept, flags);
    }
    let slot = r.m.u32(key + 4);
    if r.paused || slot == u32::MAX {
        return;
    }
    let every = r.m.u8(kept) & EVERY != 0;
    let mut t = r.m.u32(at(o, wa) + emitter::THREADS);
    while t != 0 {
        let flags = u32::from(r.m.u16(t + thread::FLAGS));
        if flags & flag::REACHED_END != 0 && (every || flags & flag::ARRIVED == 0) {
            if !every && r.magic == 0xcb {
                return;
            }
            let child = child(r, o, slot);
            if child == 0 {
                return;
            }
            let end = u32::from(r.m.u8(t + thread::LAST));
            let place = vec4(r, t + thread::POINTS + end * point::SIZE);
            copy_xyz(r, at(child, r.m.u32(key + 8)), place);
        }
        t = r.m.u32(t + thread::NEXT);
    }
}

fn hit_born_init(r: &mut Run, o: u32, rf: u32) {
    let (_, wb) = works(r, rf);
    r.m.set_u8(at(o, wb), 0);
}

/// PppKeTh: the emitter. On its first key it takes its targets (work key +8 of the first object of slot key
/// +4), its pool (the second work) and its flags, and sends out its first thread from the object's place along
/// the third work's vector turned by the object; every key changes its values; every frame its threads step.
fn emit(r: &mut Run, o: u32, key: u32, rf: u32) {
    if r.paused {
        return;
    }
    let (wa, wb, wc) = works3(r, rf);
    let w = at(o, wa);
    let mut turn = super::get_mat(r, o + 0x10);
    turn[12..16].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
    let heading = normalize(apply4(&turn, vec4(r, at(o, wc))));
    let place = vec4(r, o + 0x40);
    if r.m.u32(o + 0xc) == r.m.u32(key) {
        if r.m.u32(key) == 0 {
            let to = key_target(r, r.m.u32(key + 4), r.m.u32(key + 8));
            if r.m.u32(w + emitter::TARGET) == SCRATCH_VECTOR {
                return;
            }
            let p = at(o, wb);
            r.m.set_u32(w + emitter::TARGET, to);
            r.m.set_u32(w + emitter::POOL, p);
            let mut flags = r.m.u8(w + emitter::FLAGS);
            if r.m.u8(key + 0x5a) == 0 {
                flags |= emitter_flag::UNIT_HEADING;
            }
            for (from, gives) in [
                (0x59, emitter_flag::THREADS_RUN_OUT),
                (0x5c, emitter_flag::FOLLOWS_OBJECT),
                (0x5b, emitter_flag::DRAWN_BACKWARDS),
            ] {
                if r.m.u8(key + from) != 0 {
                    flags |= gives;
                }
            }
            r.m.set_u8(w + emitter::FLAGS, flags);
            add_root(r, w, p, place, heading);
        }
        emitter_key(r, w, key);
    }
    let segment = (d(r.m.f32(w + emitter::REACH)) / f64::from(r.m.u8(w + emitter::SPAN))) as f32;
    r.m.set_f32(w + emitter::SEGMENT, segment);
    let growth = (d(r.m.f32(w + emitter::SPEED)) / d(segment)) as f32;
    r.m.set_f32(w + emitter::GROWTH, growth);
    for (colour, from) in
        [(emitter::CENTRE, 0), (emitter::EDGE, 8), (emitter::CENTRE_STEP, 0x10), (emitter::EDGE_STEP, 0x18)]
    {
        for i in 0..4 {
            let v = r.m.u16(w + emitter::COLOURS + from + 2 * i) as i16 >> 7;
            r.m.set_u8(w + colour + i, v as u8);
        }
    }
    threads_step(r, own_cast(r, w), place, heading);
}

/// The emitter with everything in its own work.
fn own_cast(r: &Run, w: u32) -> Cast {
    Cast { threads: w, values: w, pool: r.m.u32(w + emitter::POOL), target: r.m.u32(w + emitter::TARGET) }
}

/// The values the emitter takes from a key.
fn emitter_key(r: &mut Run, w: u32, key: u32) {
    for i in 0..16 {
        add_i16(r, w + emitter::COLOURS + 2 * i, key + 0x10 + 2 * i);
    }
    let points = r.m.u8(r.m.u32(w + emitter::POOL) + pool::POINTS);
    r.m.set_u8(w + emitter::SPAN, points.wrapping_sub(1));
    for (dst, src) in [
        (emitter::REACH, 0x30),
        (emitter::INNER, 0x3c),
        (emitter::THINNING, 0x40),
        (emitter::ROUGHENING, 0x44),
    ] {
        let v = r.m.u32(key + src);
        r.m.set_u32(w + dst, v);
    }
    for (dst, src) in
        [(emitter::SPEED, 0x4c), (emitter::WIDTH, 0x34), (emitter::FOLLOW, 0x48), (emitter::PULL, 0x50)]
    {
        add_f32(r, w + dst, key + src);
    }
    let wander = f64::from(r.m.u16(key + 0x54)) * ENGINE_PI * ENGINE_RADIANS;
    r.m.set_f32(w + emitter::WANDER, wander as f32);
    let (depth, mask) = (r.m.u8(key + 0x56), r.m.u8(key + 0x57));
    r.m.set_u8(w + emitter::BRANCH_DEPTH, depth);
    r.m.set_u8(w + emitter::BRANCH_MASK, mask);
    let width = d(r.m.f32(w + emitter::WIDTH));
    let span = f64::from(r.m.u8(w + emitter::SPAN));
    let step = -((width - d(r.m.f32(key + 0x38)) * width) / span);
    r.m.set_f32(w + emitter::WIDTH_STEP, step as f32);
}

/// The emitter's draw: its threads of at least three points.
fn emit_draw(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (wa, _) = works(r, rf);
    let w = at(o, wa);
    let create = match r.m.u8(key + 0x58) {
        0 => super::blend_state(0x48),
        1 => super::blend_state(0x42),
        _ => super::blend_state(0xa8),
    };
    let stepped = !r.paused && r.m.u32(w + emitter::TARGET) != SCRATCH_VECTOR;
    let draw = ThreadsDraw { object: o, create, ..threads_draw(r, own_cast(r, w), stepped) };
    r.render.push(RenderCall::Threads(Box::new(draw)));
}

/// An emitter's threads as the part draws them.
fn threads_draw(r: &Run, c: Cast, stepped: bool) -> ThreadsDraw {
    let w = c.values;
    let mut lists = Vec::new();
    let mut t = r.m.u32(c.threads + emitter::THREADS);
    while t != 0 {
        lists.extend(drawn_thread(r, t));
        t = r.m.u32(t + thread::NEXT);
    }
    let bytes = |at: u32| -> [u8; 4] { std::array::from_fn(|i| r.m.u8(w + at + i as u32)) };
    let signed = |at: u32| bytes(at).map(|b| b as i8);
    let style = ThreadStyle {
        centre: bytes(emitter::CENTRE),
        edge: bytes(emitter::EDGE),
        centre_step: signed(emitter::CENTRE_STEP),
        edge_step: signed(emitter::EDGE_STEP),
        width: r.m.f32(w + emitter::WIDTH),
        width_step: r.m.f32(w + emitter::WIDTH_STEP),
        inner: r.m.f32(w + emitter::INNER),
        thinning: r.m.f32(w + emitter::THINNING),
    };
    // A new entry holds as many threads as the pool (as there are, when the step did not run).
    let threads = lists.len() as u32;
    let held = if stepped { threads.max(u32::from(r.m.u8(c.pool + pool::THREADS))) } else { threads };
    ThreadsDraw {
        object: 0,
        ref_index: r.ref_index,
        create: 0,
        held,
        clip: mul(&r.screen, &r.view),
        scale: [r.part_scale[0], (d(r.part_scale[1]) * 1.083_333_373_069_763_2) as f32],
        colour: r.part_colour.map(|c| (f64::from(c) * 0.000_244_140_625) as f32),
        style,
        threads: lists,
    }
}

/// A thread's points in the order they are drawn (its two runs); none with fewer than three.
fn drawn_thread(r: &Run, t: u32) -> Option<ThreadList> {
    let first = u32::from(r.m.u16(t + thread::FIRST));
    let run = u32::from(r.m.u16(t + thread::RUN));
    let wrapped = u32::from(r.m.u16(t + thread::WRAPPED_RUN));
    if run + wrapped < 3 {
        return None;
    }
    let read = |i: u32| {
        let at = t + thread::POINTS + i * point::SIZE;
        ThreadPoint { place: vec4(r, at), roughness: r.m.f32(at + point::ROUGHNESS) }
    };
    let ahead: Vec<ThreadPoint> = (first..first + run).map(read).collect();
    let around: Vec<ThreadPoint> = (0..wrapped).map(read).collect();
    let backwards = u32::from(r.m.u16(t + thread::FLAGS)) & flag::DRAWN_BACKWARDS != 0;
    let turned = |mut v: Vec<ThreadPoint>| {
        v.reverse();
        v
    };
    let runs = if backwards { [turned(around), turned(ahead)] } else { [ahead, around] };
    let stepped = (!backwards).then(|| r.m.f32(t + thread::STEPPED));
    Some(ThreadList { runs, stepped })
}

fn emit_init(r: &mut Run, o: u32, rf: u32) {
    let (wa, _) = works(r, rf);
    let w = at(o, wa);
    r.m.set_u32(w + emitter::THREADS, 0);
    r.m.set_u8(w + emitter::FLAGS, 0);
    emit_restart(r, o, rf);
}

/// The values the keys add to start from 0 again (the threads go on).
fn emit_restart(r: &mut Run, o: u32, rf: u32) {
    let (wa, _) = works(r, rf);
    let w = at(o, wa);
    super::set(r, w + emitter::COLOURS, &[0; 8]);
    for v in [emitter::SPEED, emitter::WIDTH, emitter::FOLLOW, emitter::PULL] {
        r.m.set_f32(w + v, 0.0);
    }
}

/// The pool programs: their name's points and threads (pppKeThRes alone is one thread of three points).
macro_rules! pools {
    ($name:expr; $($text:literal => $points:literal x $threads:literal),* $(,)?) => {
        match $name {
            $($text => {
                fn init(r: &mut Run, o: u32, rf: u32) {
                    pool_init(r, o, rf, $threads, $points);
                }
                Some(init as crate::ppp::SetupFn)
            })*
            _ => None,
        }
    };
}

/// The programs of this file by name.
pub(super) fn by_name(name: &'static str) -> Option<Program> {
    let pool = pools!(name;
        "pppKeThRes" => 3 x 1, "pppKeThRes8" => 8 x 1, "pppKeThRes8x4" => 8 x 4, "pppKeThRes8x128" => 8 x 128,
        "pppKeThRes16" => 16 x 1, "pppKeThRes16x4" => 16 x 4, "pppKeThRes16x8" => 16 x 8,
        "pppKeThRes16x16" => 16 x 16, "pppKeThRes16x24" => 16 x 24, "pppKeThRes16x64" => 16 x 64,
        "pppKeThRes24" => 24 x 1, "pppKeThRes24x4" => 24 x 4, "pppKeThRes24x8" => 24 x 8,
        "pppKeThRes24x16" => 24 x 16, "pppKeThRes32" => 32 x 1, "pppKeThRes32x4" => 32 x 4,
        "pppKeThRes32x8" => 32 x 8, "pppKeThRes32x16" => 32 x 16, "pppKeThRes32x24" => 32 x 24,
        "pppKeThRes32x32" => 32 x 32, "pppKeThRes40" => 40 x 1, "pppKeThRes40x4" => 40 x 4,
        "pppKeThRes40x8" => 40 x 8, "pppKeThRes40x16" => 40 x 16, "pppKeThRes48" => 48 x 1,
        "pppKeThRes48x4" => 48 x 4, "pppKeThRes48x8" => 48 x 8, "pppKeThRes48x16" => 48 x 16,
        "pppKeThRes64" => 64 x 1, "pppKeThRes64x4" => 64 x 4, "pppKeThRes64x8" => 64 x 8,
        "pppKeThRes64x16" => 64 x 16, "pppKeThRes128" => 128 x 1, "pppKeThRes128x4" => 128 x 4,
        "pppKeThRes128x8" => 128 x 8, "pppKeThRes255" => 255 x 1, "pppKeThRes255x4" => 255 x 4,
    );
    if pool.is_some() {
        return Some(Program { name, init: pool, ..Program::default() });
    }
    Some(match name {
        "pppKeThTp" => {
            Program { name, update: Some(target_point), init: Some(target_point_init), ..Program::default() }
        }
        "pppKeThTp2" => Program {
            name,
            update: Some(target_point),
            init: Some(target_point_outward_init),
            ..Program::default()
        },
        "pppKeThSft" => Program {
            name,
            update: Some(shift),
            init: Some(shift_init),
            restart: Some(shift_init),
            ..Program::default()
        },
        "pppKeThHitBorn" => {
            Program { name, update: Some(hit_born), init: Some(hit_born_init), ..Program::default() }
        }
        "pppKeTh" => Program {
            name,
            update: Some(emit),
            second: Some(emit_draw),
            init: Some(emit_init),
            restart: Some(emit_restart),
            ..Program::default()
        },
        _ => return None,
    })
}
