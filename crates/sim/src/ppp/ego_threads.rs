//! EgoThTgt and EgoThCst, the toolkit's two classes that send out threads (the thread programs' emitter with its parts apart): what
//! they go to, and what sends them.
//!
//! (The addresses are 0649's.)

use super::RenderCall;
use super::ego::{Class, Ctx, mat, node};
use super::programs::threads::{self, Cast};
use crate::chr::elements::mul;

/// An EgoThCst's: its colour, the emitter's threads and flags; its values, the node it leaves from, the matrix it leaves by, its
/// target, its pool, whether a thread is still to be sent.
mod cast {
    pub const COLOUR: u32 = 0x1c;
    pub const THREADS: u32 = 0x30;
    pub const FLAGS: u32 = 0x34;
    pub const VALUES: u32 = 0x40;
    pub const FROM: u32 = 0x44;
    pub const BY: u32 = 0x48;
    pub const TARGET: u32 = 0x4c;
    pub const POOL: u32 = 0x50;
    pub const SENDS: u32 = 0x54;
}

/// An EgoThTgt's beside its place (a target as the threads read it): its reach, pull, core and the next one; the node it is at,
/// the next target's node.
mod aim {
    pub const REACH: u32 = 0x2c;
    pub const PULL: u32 = 0x30;
    pub const CORE: u32 = 0x34;
    pub const NEXT: u32 = 0x38;
    pub const AT: u32 = 0x3c;
    pub const NEXT_NODE: u32 = 0x40;
}

/// An emitter's flags: a thread's heading a unit, its start where the node is.
pub const AS_IT_GOES: u8 = 0x18;

/// A target's construction, at the node `at`: its reach, pull and core.
pub fn aim_init(c: &mut Ctx, n: u32, at: u32, values: [f32; 3]) {
    let root = c.eg.layout.file.roots[0];
    c.node_init(n, Class::ThTgt, root);
    c.set_u32(n + aim::AT, at);
    c.set_u32(n + aim::NEXT_NODE, 0);
    for (at, v) in [aim::REACH, aim::PULL, aim::CORE].into_iter().zip(values) {
        c.set_f32(n + at, v);
    }
}

/// The target after it.
pub fn aim_next(c: &mut Ctx, n: u32, next: u32) {
    c.set_u32(n + aim::NEXT_NODE, next);
}

/// It is at another node from now on.
pub fn aim_moves(c: &mut Ctx, n: u32, at: u32) {
    c.set_u32(n + aim::AT, at);
}

/// An EgoThCst's threads go to another target from now on.
pub fn cast_aims(c: &mut Ctx, n: u32, target: u32) {
    c.set_u32(n + cast::TARGET, target);
}

/// What an EgoThCst has: the node its threads leave from, the matrix they leave by, their target, the pool's place, their values.
pub struct CastNodes {
    pub from: u32,
    pub by: u32,
    pub target: u32,
    pub pool: u32,
    pub values: u32,
}

/// An EgoThCst's construction (100064b0), its pool (so many threads of so many points) made; a thread is to be sent.
pub fn cast_init(c: &mut Ctx, n: u32, nodes: CastNodes, [threads, points]: [u8; 2], flags: u8) {
    let root = c.eg.layout.file.roots[1];
    c.node_init(n, Class::ThCst, root);
    for (at, v) in [
        (cast::TARGET, nodes.target),
        (cast::FROM, nodes.from),
        (cast::BY, nodes.by),
        (cast::POOL, nodes.pool),
        (cast::VALUES, nodes.values),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_vec(n + cast::COLOUR, [1.0; 4]);
    let emitter = emitter(c, n);
    c.threads_with(|r| threads::cast_init(r, emitter, threads, points));
    c.set_u8(n + cast::FLAGS, flags);
    c.set_u8(n + cast::SENDS, 1);
}

/// Threads that several emitters take from (0xa90): so many, of so many points.
pub fn pool_init(c: &mut Ctx, pool: u32, [threads, points]: [u8; 2]) {
    c.threads_with(|r| threads::pool_make(r, pool, threads, points));
}

/// An EgoThCst of 0173's (10005f70), whose threads leave the way angles say: the node they leave from, the angles, their target,
/// the pool (made before), their values. One is to be sent.
pub fn angled_cast_init(c: &mut Ctx, n: u32, [from, angles, target, pool, values]: [u32; 5], flags: u8) {
    let root = c.eg.layout.file.roots[0];
    c.node_init(n, Class::ThCst, root);
    for (at, v) in [
        (cast::TARGET, target),
        (cast::FROM, from),
        (cast::BY, angles),
        (cast::POOL, pool),
        (cast::VALUES, values),
    ] {
        c.set_u32(n + at, v);
    }
    c.set_vec(n + cast::COLOUR, [1.0; 4]);
    let emitter = emitter(c, n);
    c.threads_with(|r| threads::emitter_init(r, emitter));
    c.set_u8(n + cast::FLAGS, flags);
    c.set_u8(n + cast::SENDS, 1);
}

/// Whether an EgoThCst sends a thread out as it runs next.
pub fn cast_sends(c: &mut Ctx, n: u32, sends: bool) {
    c.set_u8(n + cast::SENDS, u8::from(sends));
}

/// Where the first of its threads is `along` it, and whether that is its end or past it (10008060 in 0155); none is out: none.
pub fn cast_point(c: &mut Ctx, n: u32, along: f32) -> Option<([f32; 3], bool)> {
    let emitter = emitter(c, n);
    let step = c.f32(c.u32(n + cast::VALUES) + 0x20);
    c.threads_with(|r| threads::point_along(r, emitter, (along / step) as i32))
}

/// Its end (10007e50 in 0387): out of the tree, what the renderer keeps for it let go.
pub fn cast_end(c: &mut Ctx, n: u32) {
    c.unlink(n);
    c.e.render.push(RenderCall::Destroy { object: n, ref_index: 0 });
}

/// The strength (the colour's last) of its threads.
pub fn cast_strength(n: u32) -> u32 {
    n + cast::COLOUR + 0xc
}

/// Where its first thread's tip is, once it has come to the end of its targets.
pub fn cast_arrived(c: &mut Ctx, n: u32) -> Option<[f32; 3]> {
    let emitter = emitter(c, n);
    c.threads_with(|r| threads::first_arrived(r, emitter))
}

/// Where its first thread's tip is, once it is near its target.
pub fn cast_near(c: &mut Ctx, n: u32) -> Option<[f32; 3]> {
    let emitter = emitter(c, n);
    c.threads_with(|r| threads::first_near(r, emitter))
}

/// Its threads go by other values from now on.
pub fn cast_takes(c: &mut Ctx, n: u32, values: u32) {
    c.set_u32(n + cast::VALUES, values);
}

fn emitter(c: &Ctx, n: u32) -> Cast {
    Cast {
        threads: n + cast::THREADS,
        // (The threads' module counts the values from 0x10 before the first of them.)
        values: c.u32(n + cast::VALUES) - 0x10,
        pool: c.u32(n + cast::POOL),
        target: c.u32(n + cast::TARGET) + node::VALUE,
    }
}

/// EgoThTgt's run (10006830), its children run: where its node is, and the next target.
pub fn aim_run(c: &mut Ctx, n: u32, frame: u8) {
    let (at, next) = (c.u32(n + aim::AT), c.u32(n + aim::NEXT_NODE));
    c.run_node(at, frame);
    if next != 0 {
        c.run_node(next, frame);
    }
    c.set_u32(n + aim::NEXT, if next == 0 { 0 } else { next + node::VALUE });
    for k in (0..12).step_by(4) {
        let v = c.u32(at + node::VALUE + k);
        c.set_u32(n + node::VALUE + k, v);
    }
}

/// EgoThCst's run (10006540), its children run: a thread sent out if one is to be; its threads step (not while the frames are
/// held) and are drawn.
pub fn cast_run(c: &mut Ctx, n: u32, frame: u8) {
    let by = c.u32(n + cast::BY);
    let heading = if matches!(c.class(by), Some(Class::ChrAng | Class::IVec)) {
        // (10006000 in 0173: its three nodes run first.)
        for at in [cast::FROM, cast::BY, cast::TARGET] {
            let node = c.u32(n + at);
            c.run_node(node, frame);
        }
        let angles = std::array::from_fn(|k| c.u32(by + node::VALUE + 4 * k as u32));
        let turned = super::ego::turn(0, angles).unwrap_or(crate::chr::elements::IDENTITY);
        crate::chr::elements::apply4(&turned, [0.0, 0.0, -1.0, 1.0])
    } else {
        let by = c.vec(by + mat::WORLD + 0x20);
        let heading = super::rcef::vu0_normalize(by.map(|v| v * -1.0));
        [heading[0], heading[1], heading[2], 1.0]
    };
    let from = c.vec(c.u32(n + cast::FROM) + node::VALUE);
    let emitter = emitter(c, n);
    let sends = c.u8(n + cast::SENDS);
    let colour = c.vec(n + cast::COLOUR);
    c.set_u8(n + cast::SENDS, sends & !1);
    let held = c.held();
    let f = c.eg.layout.file;
    let clip = mul(&c.mat(f.screen), &c.mat(f.view_copy));
    c.threads_with(|r| {
        if sends & 1 != 0 {
            threads::cast_add(r, emitter, from, heading);
        }
        if !held {
            threads::threads_step(r, emitter, from, heading);
        }
        threads::cast_draw(r, emitter, n, colour, clip, !held);
    });
}
