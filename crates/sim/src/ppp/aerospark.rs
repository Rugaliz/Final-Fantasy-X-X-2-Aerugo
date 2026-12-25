//! Aerospark (0071), Ixion's: his horn gathers light while the scene goes dim; he throws it, and from half way to the target
//! two rows of four lights run round either side of a ring to meet in it. Decompile: work/magic/ego/own_71.c.

use super::ego::{Class, Ctx, mat, node};
use super::ego_events::{random, scatter, scatter_more};
use super::ego_files::{FRAME_TIME, random_unit};
use super::ego_walk::{HANDLE, colours_to};
use super::ixion_summon::{spark, sparks, sparks_drawn};
use super::rcef::vu0_normalize;
use super::ultima::{flash, flash_init};
use super::{relocate, sdk};

/// What happens, and the lights on their ring: tasks that are their own data.
pub const TASK: u32 = 0x102f_dec0;
pub const JOB: u32 = 0x1000_84c0;
const LIGHTS_TASK: u32 = 0x102f_f380;
pub const LIGHTS_JOB: u32 = 0x1000_76e0;
const STATE: u32 = 0x18;
const OVER: u32 = 10000;

/// The scene's: its frames, those of its state.
const FRAMES: u32 = 0x28;
const SINCE: u32 = 0x2c;
/// The lights': how far the first was when the last pair came, the room between two, their frames, the pairs yet to come.
const LAST: u32 = 0x28;
const ROOM: u32 = 0x2c;
const COUNTS: [u32; 2] = [0x30, 0x34];
const PAIRS: u32 = 0x38;

const AEON: u32 = 0x102f_e040;
const TARGET: u32 = 0x102f_e0d8;
const COLOURS: u32 = 0x102f_e180;
const FLASH: u32 = 0x102f_e4c0;
/// The horn's tip: the matrix on its element, its place and size in there, the sound that follows it; where that is in the
/// world.
const HORN: u32 = 0x1030_1460;
const HORN_NODES: [u32; 2] = [0x102f_db20, 0x102f_db4c];
const HORN_SOUND: u32 = 0x102f_e440;
const TIP: u32 = 0x102f_dae0;
const HORN_ELEMENT: u32 = 0x72;
/// A light: its place, size, matrix and part. What gathers at the horn has the tip for its place.
const GATHERS: [u32; 4] = [TIP, 0x102f_db78, 0x102f_e520, 0x1007_ccb0];
const THROWN: [u32; 4] = [0x102f_dba4, 0x102f_dbd0, 0x102f_e66c, 0x1007_cdb0];
const HITS: [u32; 4] = [0x102f_dbfc, 0x102f_dc28, 0x102f_f218, 0x1007_d6b0];
const HITS_SOUND: u32 = 0x102f_e478;
/// The sparks he throws up, and the element they fly from.
const SPARKS: u32 = 0x102f_f3c0;
const SPARKS_FROM: u32 = 0x122;
/// The point of the target the lights meet in.
const MEETS: u32 = 0x11;
/// His motions: he raises the horn, throws, stands, comes back.
const MOTIONS: [u32; 4] = [0x58, 0x59, 0x5a, 0x5b];

/// The ring between the horn and the target (EgoCirLine): its middle, and the two half axes.
const RING: u32 = 0x102f_e3e0;
mod ring {
    pub const ALONG: u32 = 0x2c;
    pub const ACROSS: u32 = 0x3c;
}

/// Where a light is on its ring (EgoCirPos): the ring, how far round (1 half of it), how far it goes a frame, by what
/// that changes.
mod place {
    pub const RING: u32 = 0x2c;
    pub const ROUND: u32 = 0x30;
    pub const GOES: u32 = 0x34;
    pub const CHANGES: u32 = 0x38;
    pub const SIZE: u32 = 0x3c;
}

/// One side's lights: the places on the ring, their sizes, the angles they share, their matrices and parts (the first of
/// each, then three that follow), which way round they go, how they are mirrored.
struct Side {
    places: u32,
    sizes: [u32; 2],
    angles: u32,
    matrices: u32,
    parts: u32,
    goes: u32,
    mirrors: f32,
}
const SIDES: [Side; 2] = [
    Side {
        places: 0x102f_d8e0,
        sizes: [0x102f_dc54, 0x102f_dc80],
        angles: 0x102f_ddc0,
        matrices: 0x102f_e7b8,
        parts: 0x1007_ceb0,
        goes: 0x3d85_1eb8,
        mirrors: 1.0,
    },
    Side {
        places: 0x102f_d9d0,
        sizes: [0x102f_dd04, 0x102f_dd30],
        angles: 0x102f_ddec,
        matrices: 0x102f_ece8,
        parts: 0x1007_d2b0,
        goes: 0xbd85_1eb8,
        mirrors: -1.0,
    },
];
const LIGHTS: u32 = 8;
/// The lights' size; the records of the three that follow (1000ccd8).
const LIGHT: f32 = 0.12;
const FOLLOWERS: u32 = 0x1000_ccd8;

/// This file's EgoAncBld beside what 0388's has: where they come from, the two shapes, its age, those drawn last frame, the
/// frames to the next throw.
mod burst {
    pub const FROM: u32 = 0x38;
    pub const SHAPES: u32 = 0x48;
    pub const AGE: u32 = 0x50;
    pub const DRAWN: u32 = 0x54;
    pub const WAIT: u32 = 0x58;
    pub const SPARKS: u32 = 0x5c;
    pub const LASTS: f32 = 0.15;
}

/// The two jobs; false: `job` is neither.
pub fn job(c: &mut Ctx, job: u32, task: u32, d: u32) -> bool {
    match job {
        JOB => {
            while scene_step(c, task, d) {}
            count(c, d, [FRAMES, SINCE]);
        }
        LIGHTS_JOB => {
            while lights_step(c, task, d) {}
            count(c, d, COUNTS);
        }
        _ => return false,
    }
    true
}

fn count(c: &mut Ctx, d: u32, frames: [u32; 2]) {
    for at in frames {
        let n = c.u32(d + at).wrapping_add(1);
        c.set_u32(d + at, n);
    }
}

fn vibrates(c: &mut Ctx, n: u32) {
    let table = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 5, 0);
    let bytes = sdk::vibration_bytes(&c.e.space, table, n);
    if let Some(api) = c.h.api.as_deref_mut() {
        api.vibration(7, n, bytes);
    }
}

/// His next motion once the last is over; whether it was.
fn moves_on(c: &mut Ctx, motion: Option<u32>) -> bool {
    let him = c.u32(c.eg.layout.file.attacker) as u8;
    let Some(api) = c.h.api.as_deref_mut() else { return true };
    let over = api.motion_check(him) != 0;
    if over && let Some(motion) = motion {
        api.effect_motion(him, motion);
    }
    over
}

/// A light at a place there is already: its size, its matrix (`order` its turns'), its part.
fn light(
    c: &mut Ctx,
    [place, size, matrix, part]: [u32; 4],
    big: [f32; 4],
    angles: u32,
    order: u8,
    record: u32,
) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.vec_init(size, Class::Vec, root, big);
    c.std_mat_init(matrix, root, f.parts_mat, place, angles, size);
    c.set_u8(matrix + mat::ORDER, order);
    c.part_in(part, matrix, record);
}

/// What happens (100084c0): one state; whether the next one runs in the same frame.
fn scene_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let since = c.u32(d + SINCE) as i32;
    let goes = |c: &mut Ctx, state: u32| c.set_u32(d + STATE, state);
    match c.u32(d + STATE) {
        0 | 10 => {
            gathers(c);
            c.set_u32(d + SINCE, 0);
            goes(c, 11);
        }
        11 if 0x27 < since => {
            let him = c.u32(c.eg.layout.file.attacker) as u8;
            if let Some(api) = c.h.api.as_deref_mut() {
                api.effect_motion(him, MOTIONS[0]);
            }
            c.set_u32(d + SINCE, 0);
            goes(c, 0x14);
            return true;
        }
        0x14 if 0x14 <= since => {
            throws(c);
            goes(c, 0x15);
            return true;
        }
        0x15 if moves_on(c, Some(MOTIONS[1])) => {
            sparks_init(c);
            goes(c, 0x3c);
        }
        0x3c if moves_on(c, Some(MOTIONS[2])) => goes(c, 0x3d),
        0x3d if moves_on(c, Some(MOTIONS[3])) => goes(c, OVER),
        OVER if moves_on(c, None) => {
            c.unlink(AEON);
            c.chr_end(AEON);
            c.item_remove(task);
        }
        _ => {}
    }
    false
}

/// The start: both characters, the scene going dim, the light at the tip of his horn.
fn gathers(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    vibrates(c, 0);
    let (him, target) = (c.u32(f.attacker), u32::from(c.u8(f.targets)));
    c.chr_init(AEON, root, him, 0);
    c.chr_init(TARGET, root, target, 0);
    flash_init(c, FLASH);
    c.colour_init(COLOURS, f.roots[1]);
    colours_to(c, COLOURS, 0.5);
    c.colour_ramp(COLOURS, 0.03);
    c.vec_init(HORN_NODES[0], Class::Vec, root, [500.0, 5000.0, 0.0, 1.0]);
    c.vec_init(HORN_NODES[1], Class::Vec, root, [1.0, 1.0, 1.0, 0.2]);
    let body = c.u32(AEON + HANDLE);
    let nodes = [HORN_NODES[0], f.parts_angles, HORN_NODES[1]];
    c.bone_mat_init(HORN, root, nodes, body, HORN_ELEMENT);
    c.se_init(HORN_SOUND, root, HORN, f.parts_place, f.oef2, 0);
    c.sound_starts(HORN_SOUND);
    c.node_init(TIP, Class::RtPos2, root);
    c.set_vec(TIP + 0x2c, [0.0, 0.0, 0.0, 1.0]);
    c.set_u32(TIP + 0x3c, HORN);
    light(c, GATHERS, [1.0, 1.0, 1.0, 0.9], f.parts_angles, 1, 6);
}

/// He throws it: the ring from his horn to the target, a flash, the light left behind; the scene comes back.
fn throws(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    let body = c.u32(TARGET + HANDLE);
    let to = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(body, MEETS));
    c.task_add(LIGHTS_TASK, LIGHTS_JOB, LIGHTS_TASK);
    c.node_init(RING, Class::CirLine, root);
    let tip = c.vec(TIP + node::VALUE);
    let half = [0, 1, 2].map(|k| (tip[k] - to[k]) * 0.5);
    let far = f64::from(half[0] * half[0] + half[2] * half[2]).sqrt() as f32;
    let wide = (60.0 + half[1]).max(20.0);
    let wide = if far == 0.0 { far } else { wide / far };
    for k in 0..3 {
        let at = 4 * k as u32;
        c.set_f32(RING + node::VALUE + at, half[k] + to[k]);
        c.set_f32(RING + ring::ALONG + at, half[k]);
        c.set_f32(RING + ring::ACROSS + at, [-half[2] * wide, wide * 0.0, half[0] * wide][k]);
    }
    c.set_u32(LIGHTS_TASK + STATE, 0);
    c.set_u32(LIGHTS_TASK + COUNTS[0], 0);

    let (from, goes) = ([96.0, 96.0, 200.0, 64.0], [96.0, 96.0, 200.0, 0.0]);
    c.set_vec(FLASH + flash::NOW, from);
    c.set_vec(FLASH + flash::TO, goes);
    c.set_vec(FLASH + flash::WAY, std::array::from_fn(|k| goes[k] - from[k]));
    let ends = c.u16(FLASH + flash::ENDS) | 1;
    c.set_u16(FLASH + flash::ENDS, ends);
    c.set_u32(FLASH + flash::COUNT, 1);
    c.set_f32(FLASH + flash::STEP, 0.1);
    c.set_f32(FLASH + flash::ALONG, 0.0);

    c.vec_init(THROWN[0], Class::Vec, root, [tip[0], tip[1], tip[2], 1.0]);
    light(c, THROWN, [1.0, 1.0, 1.0, 0.1], f.parts_angles, 1, 0);
    colours_to(c, COLOURS, 1.0);
    c.colour_ramp_end(COLOURS, 0.02, 1.0);
}

/// The lights on the ring (100076e0): one state; whether the next one runs in the same frame.
fn lights_step(c: &mut Ctx, task: u32, d: u32) -> bool {
    let round = SIDES[0].places + place::ROUND;
    match c.u32(d + STATE) {
        0 => {
            for side in &SIDES {
                first_light(c, side);
            }
            c.set_f32(d + ROOM, 1.0);
            c.set_u32(d + PAIRS, 0);
            c.set_u32(d + STATE, 10);
            return true;
        }
        10 => {
            let (far, room) = (c.f32(round), c.f32(d + ROOM));
            if room * 0.05 <= far - c.f32(d + LAST) {
                let (pair, room) = (c.u32(d + PAIRS), room * 0.9);
                c.set_f32(d + ROOM, room);
                c.set_f32(d + LAST, far);
                for side in &SIDES {
                    next_light(c, side, pair, room);
                }
                c.set_u32(d + PAIRS, pair + 1);
                if 2 < pair + 1 {
                    c.set_u32(d + STATE, 11);
                }
            }
        }
        11 if c.f32(SIDES[0].places + place::GOES) <= 0.005 => {
            // All of them faster and faster from now on.
            for side in &SIDES {
                for k in 0..LIGHTS / 2 {
                    c.set_u32(side.places + k * place::SIZE + place::CHANGES, 0x3f95_c28f);
                }
            }
            c.set_u32(d + STATE, 0x32);
            return true;
        }
        0x32 if 1.0 <= c.f32(round) => {
            meet(c);
            c.set_u32(d + STATE, OVER);
        }
        OVER => c.item_remove(task),
        _ => {}
    }
    false
}

fn light_places(c: &mut Ctx, at: u32, goes: u32, changes: u32) {
    c.node_init(at, Class::CirPos, c.eg.layout.file.roots[0]);
    c.set_u32(at + place::RING, RING);
    c.set_f32(at + place::ROUND, 0.0);
    c.set_u32(at + place::GOES, goes);
    c.set_u32(at + place::CHANGES, changes);
}

/// A side's first light, turned as he faces and leaning a sixteenth of a turn to its own side.
fn first_light(c: &mut Ctx, side: &Side) {
    let root = c.eg.layout.file.roots[0];
    c.node_init(side.angles, Class::IVec, root);
    let angles = side.angles + node::VALUE;
    c.facing_angles(AEON, angles);
    c.set_u32(angles + 8, if side.mirrors < 0.0 { 0xffff_f000 } else { 0x1000 });
    light_places(c, side.places, side.goes, 0x3f4c_cccd);
    let nodes = [side.places, side.sizes[0], side.matrices, side.parts];
    light(c, nodes, [side.mirrors, 1.0, 1.0, LIGHT], side.angles, 0, 1);
}

/// One that follows, smaller, from the ring's start, at the pace the first has slowed to.
fn next_light(c: &mut Ctx, side: &Side, k: u32, room: f32) {
    let at = side.places + (k + 1) * place::SIZE;
    let (goes, changes) = (c.u32(side.places + place::GOES), c.u32(side.places + place::CHANGES));
    light_places(c, at, goes, changes);
    let nodes = [at, side.sizes[1] + 0x2c * k, side.matrices + 0x14c * (k + 1), side.parts + 0x100 * (k + 1)];
    let record = c.u32(FOLLOWERS + 4 * k);
    light(c, nodes, [side.mirrors, 1.0, 1.0, room * LIGHT], side.angles, 0, record);
}

/// They meet in the target: the hits, a burst a little before it, the lights gone.
fn meet(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let root = f.roots[0];
    c.all_hits_land();
    let body = c.u32(TARGET + HANDLE);
    let at = c.h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(body, MEETS));
    let out = vu0_normalize(c.vec(RING + ring::ALONG));
    let at = [0, 1, 2].map(|k| at[k] + out[k] * 5.0);
    c.vec_init(HITS[0], Class::Vec, root, [at[0], at[1], at[2], 1.0]);
    light(c, HITS, [1.0, 1.0, 1.0, 0.1], f.parts_angles, 1, 2);
    c.se_init(HITS_SOUND, root, HITS[2], f.parts_place, f.oef2, 1);
    c.sound_starts(HITS_SOUND);
    vibrates(c, 1);
    for k in 0..LIGHTS {
        c.part_free(SIDES[0].parts + 0x100 * k);
    }
}

/// EgoCirPos's run (10003f00), its children run: the ring first, then a step on along it.
pub fn place_run(c: &mut Ctx, n: u32, frame: u8) {
    let of = c.u32(n + place::RING);
    c.run_node(of, frame);
    let (round, goes) = (c.f32(n + place::ROUND) + c.f32(n + place::GOES), c.f32(n + place::GOES));
    c.set_f32(n + place::GOES, c.f32(n + place::CHANGES) * goes);
    let round = if 1.0 <= round * round { 1.0 } else { round };
    c.set_f32(n + place::ROUND, round);
    let angle = (round * 32768.0) as i32;
    let sine = crate::traced_tables::sine();
    let cos = sine[(angle.wrapping_add(0x4000) >> 4 & 0xfff) as usize];
    let sin = sine[(angle >> 4 & 0xfff) as usize];
    let (middle, along, across) =
        (c.vec(of + node::VALUE), c.vec(of + ring::ALONG), c.vec(of + ring::ACROSS));
    let v = [0, 1, 2].map(|k| across[k] * sin + along[k] * cos + middle[k]);
    c.set_vec(n + node::VALUE, [v[0], v[1], v[2], 1.0]);
}

/// 10007530: the sparks' ring, from the element they fly from.
fn sparks_init(c: &mut Ctx) {
    let body = c.u32(AEON + HANDLE);
    let Some(from) = c.h.api.as_deref().and_then(|a| a.element_place(body, SPARKS_FROM)) else {
        return c.gap("0x3b4: Ixion's body has no matrices yet");
    };
    let n = SPARKS;
    c.node_init(n, Class::AncBld, c.eg.layout.file.roots[1]);
    c.set_u32(n + scatter::FIRST, n + burst::SPARKS);
    c.set_u16(n + scatter::HOLDS, 0x80);
    c.set_u16(n + scatter::SIZE, 0x40);
    for at in [scatter::NEXT, scatter::LIVE, scatter::OLDEST] {
        c.set_u16(n + at, 0);
    }
    c.set_vec(n + burst::FROM, [from[0], from[1], from[2], 1.0]);
    c.set_f32(n + burst::AGE, 0.0);
    c.set_u32(n + burst::WAIT, 0);
    let shape = relocate::oef2_get(&c.e.space, c.eg.layout.file.oef2, 9, 0);
    for k in 0..2 {
        c.set_u32(n + burst::SHAPES + 4 * k, shape);
    }
}

/// EgoAncBld's run in this file (10001430), its children run: for a moment 16 to 47 more sparks every one to four frames, thrown out
/// all ways over the ground; all of them drawn. It goes once a frame drew none.
pub fn sparks_run(c: &mut Ctx, n: u32) {
    let age = c.f32(n + burst::AGE);
    if age < burst::LASTS {
        let wait = c.u32(n + burst::WAIT);
        c.set_u32(n + burst::WAIT, wait.wrapping_sub(1));
        if wait == 0 {
            sparks_fly(c, n);
        }
    } else if c.u32(n + burst::DRAWN) == 0 {
        c.unlink(n);
        for p in sparks(c, n) {
            c.e.render.push(super::RenderCall::Destroy { object: p + spark::FRAME, ref_index: 0 });
        }
        return;
    }
    let list = sparks(c, n);
    let drawn = sparks_drawn(c, list, n + burst::SHAPES);
    c.set_u32(n + burst::DRAWN, drawn);
    c.set_f32(n + burst::AGE, age + FRAME_TIME);
}

fn sparks_fly(c: &mut Ctx, n: u32) {
    let r = random(c);
    c.set_u32(n + burst::WAIT, (r & 3) + 1);
    let made = scatter_more(c, n, (r >> 2 & 0x1f) as u16 + 0x10);
    let from = c.vec(n + burst::FROM);
    for (first, count) in made {
        for i in 0..u32::from(count) {
            let p = first + 0x40 * i;
            c.set_u32(p + spark::FRAME, 0);
            let k = random_unit(c) - 0.99;
            let r = random(c) as u16;
            // One in four is a small one, upright.
            let small = r & 3 == 0;
            c.set_u16(p + spark::TIME, r);
            c.set_u32(p + spark::SHAPE, u32::from(small));
            c.set_u32(p + spark::COLOUR, if small { 0x8080_8080 } else { 0x4080_8080 });
            c.set_u32(p + spark::ANGLE, if small { 0 } else { u32::from(r) });
            let size = if small { k * 0.1 + 0.05 } else { k * 0.75 + 0.15 };
            c.set_u8(p + spark::LIVES, 1);
            c.set_f32(p + spark::OUT, 0.0);
            c.set_f32(p + spark::SIZE, size * 0.2 * 0.6 + f32::from_bits(0x3df5_c290));
            let aside = 2.0 - (random_unit(c) - 0.99) * 4.0;
            c.set_f32(p + spark::WAY, aside);
            let up = (random_unit(c) - 0.99) * -0.1;
            c.set_f32(p + spark::WAY + 4, up);
            let ahead = 2.0 - (random_unit(c) - 0.99) * 4.0;
            c.set_f32(p + spark::WAY + 8, ahead);
            c.set_vec(p, [from[0], from[1] - 2.0, from[2], from[3]]);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0071.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
        let e = super::super::driver::Effect::load(71, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        // The followers' records are of the file's own list.
        assert!((0..3).all(|k| e.space.u32(super::FOLLOWERS + 4 * k) < 0x10));
    }
}
