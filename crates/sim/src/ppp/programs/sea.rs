//! The map effects' programs the battles' sea code moves: pppDrawMdlInf (a model's tiles around the camera: the
//! PS2's sea) and pppDrawMdlPSim (a particle-simulated model: the ropes). Trace: re/spec/sea.md.

use super::super::particle_model::{Force, ParticleModel, Wind};
use super::super::{Program, Run};
use super::{
    ModelArgs, at, blend_state, emit_model_as, emit_model_placed, get_mat, image_record, packed_colour,
    put_mat, set, works3,
};
use crate::chr::elements::{IDENTITY, Mat, mul};
use crate::field::ship_spray::turned;

/// The maps whose sea is the remaster's own (slik00, slik02, swin00): the tiles are not drawn there.
const REMASTERED_SEAS: [u32; 3] = [0x1432, 0x6e1, 0x24de];
/// The event swin0200, which draws none of them either.
const UNSEEN_EVENT: u32 = 0x5e;

/// The tiles' third work.
mod tiles {
    /// The tile's matrix, the sea's place, its turn, and its flow (with FLOWS) of u and v a frame.
    pub const PLACE: u32 = 0x40;
    pub const TURN: u32 = 0x50;
    pub const FLOW: u32 = 0x60;
    /// The two waves' phases.
    pub const WAVE: u32 = 0x70;
    pub const SWELL: u32 = 0x80;
    /// The model's least and greatest corner, its size along x and z.
    pub const LEAST: u32 = 0x90;
    pub const GREATEST: u32 = 0xa0;
    pub const SIZE: u32 = 0xb0;
    /// The scroll: u, its speed and change, then v's.
    pub const SCROLL: u32 = 0xb8;
    /// The model's vertices at rest, and two tables of a share of the way across a vertex.
    pub const REST: u32 = 0xd0;
    pub const ACROSS: u32 = 0xd4;
    pub const UNSET: u32 = 0xd8;
    /// The key the set-up was made with.
    pub const KEY: u32 = 0xdc;
    /// The texture animation's wait, its frame and its frame count; which waves there are (1, 2; 4: none now).
    pub const FRAME_WAIT: u32 = 0xe0;
    pub const FRAME: u32 = 0xe1;
    pub const WAVES: u32 = 0xe3;
    /// The flow is given from outside; the tile's matrix is.
    pub const FLOWS: u32 = 0xe4;
    pub const PLACED: u32 = 0xe5;
}

/// __ftol2.
fn whole(v: f64) -> i32 {
    v.trunc() as i32
}

/// KeThCp_Update (73c8e0): the tiles' work made from the model: its matrix, place, turn and flow at rest, the
/// model's extent, and for waves (key +0x20.. or +0x50..) the vertices at rest and where they lie across it.
fn tiles_setup(r: &mut Run, key: u32, w: u32, model: u32) -> bool {
    put_mat(r, w, &IDENTITY);
    for row in [tiles::PLACE, tiles::TURN, tiles::FLOW] {
        set(r, w + row, &[0, 0, 0, 1.0f32.to_bits()]);
    }
    for phases in [tiles::WAVE, tiles::SWELL] {
        set(r, w + phases, &[0; 3]);
    }
    let count = r.m.u16(model + 0x12) as i16;
    let vertices = model.wrapping_add(r.m.u32(model + 8));
    let part = |r: &Run, i: u32, k: u32| r.m.u16(vertices + 6 * i + 2 * k) as i16;
    if count > 0 {
        let (mut least_x, height, mut least_z) = (part(r, 0, 0), part(r, 0, 1), part(r, 0, 2));
        let (mut greatest_x, mut greatest_z) = (least_x, least_z);
        for i in 1..count as u32 {
            // (A vertex that moves x's bound leaves z's.)
            let (x, z) = (part(r, i, 0), part(r, i, 2));
            if x < least_x {
                least_x = x;
            } else if z < least_z {
                least_z = z;
            }
            if greatest_x < x {
                greatest_x = x;
            } else if greatest_z < z {
                greatest_z = z;
            }
        }
        for (at, x, z) in [(tiles::LEAST, least_x, least_z), (tiles::GREATEST, greatest_x, greatest_z)] {
            for (k, v) in [x, height, z].into_iter().enumerate() {
                r.m.set_f32(w + at + 4 * k as u32, f32::from(v));
            }
        }
        r.m.set_f32(w + tiles::SIZE, f32::from(greatest_x) - f32::from(least_x));
        r.m.set_f32(w + tiles::SIZE + 4, f32::from(greatest_z) - f32::from(least_z));
    }
    set(r, w + tiles::SCROLL, &[0; 6]);
    r.m.set_u32(w + tiles::REST, 0);
    r.m.set_u32(w + tiles::KEY, key);
    r.m.set_u8(w + tiles::FRAME_WAIT, r.m.u8(key + 0x81));
    // (With the map's texture animation object its frame count goes here twice; see `draw_tiles`.)
    r.m.set_u16(w + tiles::FRAME, 0);
    let any = |r: &Run, at: u32| (0..3).any(|k| r.m.f32(key + at + 4 * k) != 0.0);
    let waves = u8::from(any(r, 0x20)) | u8::from(any(r, 0x50)) << 1;
    r.m.set_u8(w + tiles::WAVES, waves);
    r.m.set_u16(w + tiles::FLOWS, 0);
    if waves == 0 || count <= 0 {
        return true;
    }
    let count = count as u32;
    for (table, size) in [(tiles::REST, 6), (tiles::ACROSS, 2), (tiles::UNSET, 2)] {
        let block = r.env.alloc(r.m, count * size);
        r.m.set_u32(w + table, block);
        if block == 0 {
            return false;
        }
        if table == tiles::REST {
            for k in 0..3 * count {
                r.m.set_u16(block + 2 * k, r.m.u16(vertices + 2 * k));
            }
        }
    }
    let across = r.m.u32(w + tiles::ACROSS);
    for i in 0..count {
        // (The share along x goes to the same table and is written over by z's: the other is never filled.)
        for (k, n) in [(0, 0), (2, 1)] {
            let from = f64::from(part(r, i, k)) - f64::from(r.m.f32(w + tiles::LEAST + 4 * k));
            let share = whole(from * 65536.0 / f64::from(r.m.f32(w + tiles::SIZE + 4 * n)));
            r.m.set_u16(across + 2 * i, share as u16);
        }
    }
    true
}

/// One of the tiles' two waves: every vertex its place at rest plus, by axis, the sine of (phase + `across`) times
/// key `at` + 0x20 (in the engine's angles) times key `at`; then the phases on by 256 times key `at` + 0x10.
fn tiles_wave(r: &mut Run, key: u32, w: u32, model: u32, (at, phases): (u32, u32), across: &[u32]) {
    let vertices = model.wrapping_add(r.m.u32(model + 8));
    let rest = r.m.u32(w + tiles::REST);
    let sine = crate::traced_tables::sine();
    let three = |r: &Run, from: u32| -> [f32; 3] { std::array::from_fn(|k| r.m.f32(from + 4 * k as u32)) };
    let phase = three(r, w + phases).map(|v| whole(f64::from(v)));
    let pace = three(r, key + at + 0x20).map(|v| whole(f64::from(v)));
    let height = three(r, key + at);
    for (i, &lies) in across.iter().enumerate() {
        for k in 0..3 {
            let angle = phase[k].wrapping_add(lies as i32).wrapping_mul(pace[k]) >> 4 & 0xfff;
            let up = whole(f64::from(sine[angle as usize]) * f64::from(height[k])) as u16;
            let o = 6 * i as u32 + 2 * k as u32;
            r.m.set_u16(vertices + o, up.wrapping_add(r.m.u16(rest + o)));
        }
    }
    for k in 0..3 {
        let on = f64::from(r.m.f32(key + at + 0x10 + 4 * k)) * 256.0;
        r.m.set_f32(w + phases + 4 * k, (on + f64::from(r.m.f32(w + phases + 4 * k))) as f32);
    }
}

/// 73ceb0 / 73d7c0: a vector's length, its squares and sums rounded.
fn rounded_length(v: [f32; 3]) -> f32 {
    let square = |x: f32| (f64::from(x) * f64::from(x)) as f32;
    let xy = (f64::from(square(v[0])) + f64::from(square(v[1]))) as f32;
    let sum = (f64::from(square(v[2])) + f64::from(xy)) as f32;
    f64::from(sum.abs()).sqrt() as f32
}

/// PppDrawMdlInf (73b9b0): the tiles of model key +4 within key +0x8c of the sea's place (+0x90: carried along with
/// the camera by whole tiles; +0x89: the middle one too), moved, turned, scrolled (key +8..) and waved
/// (key +0x20.., +0x50..). The remaster keeps one render entry for the object: each tile updates it and lists it
/// again, so as many draws as there are tiles all show the last.
fn draw_tiles(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (colour_work, _, work) = works3(r, rf);
    let w = at(o, work);
    if REMASTERED_SEAS.contains(&r.map_id) {
        for row in [tiles::PLACE, tiles::TURN] {
            set(r, w + row, &[0, 0, 0, 1.0f32.to_bits()]);
        }
        return;
    }
    let n = r.m.u32(key + 4);
    if n == 0xffff || r.scene.event == UNSEEN_EVENT {
        return;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    if model == 0 || r.m.u32(w + tiles::KEY) == 0 && !tiles_setup(r, key, w, model) {
        return;
    }
    if !r.paused {
        tiles_step(r, o, key, w, model);
    }
    let own = get_mat(r, o + 0x10);
    let row = |k: usize| [own[k], own[k + 1], own[k + 2]];
    let size = |k: u32, along: [f32; 3]| {
        (f64::from(r.m.f32(w + tiles::SIZE + 4 * k)) * f64::from(rounded_length(along))) as f32
    };
    let (wide, long) = (size(0, row(0)), size(1, row(8)));
    let mut middle = [0.0f32; 3];
    if r.m.u8(key + 0x90) != 0 {
        let eye = crate::ppp::driver::rigid_inverse(&r.world);
        let by_tiles = |v: f32, tile: f32| (f64::from(v) - f64::from(v) % f64::from(tile)) as f32;
        middle = [by_tiles(eye[12], wide), eye[13], by_tiles(eye[14], long)];
    }
    let colour = packed_colour(r, at(o, colour_work));
    if colour[3] == 0 {
        return;
    }
    let switch = |r: &Run, at: u32| r.m.u8(key + at) != 0;
    let mut flags = if switch(r, 0x84) { 0x14 } else { 4 };
    let facing = switch(r, 0x85);
    if facing {
        flags &= !0x10;
    }
    for (at, flag) in [(0x86, 0x200), (0x87, 8)] {
        if switch(r, at) {
            flags |= flag;
        }
    }
    if !switch(r, 0x88) {
        flags |= 0x20;
    }
    let blend = match r.m.u8(key + 0x82) {
        0xff => r.m.u8(model + 0x16),
        b => b,
    };
    let far = r.m.f32(key + 0x8c);
    let reach = |tile: f32| whole(f64::from(far) / f64::from(tile) + 1.0);
    let (across, along) = (reach(wide), reach(long));
    let place: [f32; 3] = std::array::from_fn(|k| r.m.f32(w + tiles::PLACE + 4 * k as u32));
    let turn: [f32; 3] = std::array::from_fn(|k| {
        (f64::from(r.m.f32(w + tiles::TURN + 4 * k as u32)) * 651.898_620_605_468_8) as f32
    });
    let given = (r.m.u8(w + tiles::PLACED) != 0).then(|| get_mat(r, w));
    let (mut tiles_seen, mut create, mut last) = (0, None, IDENTITY);
    for i in -along..=along {
        let z = (f64::from(i as f32) * f64::from(long)) as f32;
        for j in -across..=across {
            let x = (f64::from(j as f32) * f64::from(wide)) as f32;
            if far < rounded_length([x, 0.0, z]) || i == 0 && j == 0 && !switch(r, 0x89) {
                continue;
            }
            if facing {
                // (Only the nine about the middle.)
                let near = i.abs() <= 1 && j.abs() <= 1;
                flags = if near { flags | 0x2000 } else { flags & !0x2000 };
            }
            let d = f64::from;
            let mut to = IDENTITY;
            let tile: Mat = if let Some(given) = given {
                to[12] = (d(x) + d(middle[0])) as f32;
                to[14] = (d(z) + d(middle[2])) as f32;
                mul(&given, &to)
            } else {
                to[12] = (d(place[0]) + d(middle[0]) + d(x)) as f32;
                to[13] = place[1];
                to[14] = (d(place[2]) + d(middle[2]) + d(z)) as f32;
                let tile = turned(&to, turn, [0.0; 3]);
                put_mat(r, w, &tile);
                tile
            };
            last = mul(&r.world, &mul(&tile, &own));
            create.get_or_insert(blend_state(blend) | if flags & 8 != 0 { 0x40 } else { 0 });
            tiles_seen += 1;
        }
    }
    let scrolled = |v: f32| whole(f64::from(v) * 65536.0) as u32;
    let offsets = (scrolled(r.m.f32(w + tiles::SCROLL)), scrolled(r.m.f32(w + tiles::SCROLL + 0xc)));
    for _ in 0..tiles_seen {
        let args = ModelArgs {
            model_no: n,
            flags,
            blend,
            texture_word: 0,
            offsets,
            colour,
            work: 0,
            create: create.unwrap_or_default(),
            finish: false,
            fade: None,
        };
        emit_model_placed(r, o, args, true, last);
    }
}

/// The tiles' frame, unless paused: the scroll, the waves, the map's texture animation.
fn tiles_step(r: &mut Run, o: u32, key: u32, w: u32, model: u32) {
    let scroll = |k: u32| w + tiles::SCROLL + 4 * k;
    let f = |r: &Run, at: u32| f64::from(r.m.f32(at));
    if r.m.u8(w + tiles::FLOWS) == 0 {
        if r.m.u32(key) == r.m.u32(o + 0xc) {
            for k in 0..6 {
                let v = (f(r, key + 8 + 4 * k) + f(r, scroll(k))) as f32;
                r.m.set_f32(scroll(k), v);
            }
        }
        for k in [0, 3] {
            let speed = (f(r, scroll(k + 2)) + f(r, scroll(k + 1))) as f32;
            r.m.set_f32(scroll(k + 1), speed);
            let v = (f64::from(speed) + f(r, scroll(k))) as f32;
            r.m.set_f32(scroll(k), v);
        }
    } else {
        for (k, flow) in [(0, tiles::FLOW), (3, tiles::FLOW + 4)] {
            let v = (f(r, w + flow) + f(r, scroll(k))) as f32;
            r.m.set_f32(scroll(k), v);
        }
    }
    for k in [0, 3] {
        let v = (f(r, scroll(k)) % 32768.0) as f32;
        r.m.set_f32(scroll(k), v);
    }
    let waves = r.m.u8(w + tiles::WAVES);
    let count = (r.m.u16(model + 0x12) as i16).max(0) as u32;
    if waves & 4 != 0 {
        rest_tiles(r, w, model);
    } else if waves != 0 {
        let (across, unset) = (r.m.u32(w + tiles::ACROSS), r.m.u32(w + tiles::UNSET));
        let lies = |r: &Run, i: u32| u32::from(r.m.u16(across + 2 * i));
        if waves & 1 != 0 {
            let both: Vec<u32> = (0..count).map(|i| u32::from(r.m.u16(unset + 2 * i)) + lies(r, i)).collect();
            tiles_wave(r, key, w, model, (0x20, tiles::WAVE), &both);
        }
        if waves & 2 != 0 {
            let across: Vec<u32> = (0..count).map(|i| lies(r, i)).collect();
            tiles_wave(r, key, w, model, (0x50, tiles::SWELL), &across);
        }
    }
    if r.m.u8(key + 0x81) != 0 {
        let wait = r.m.u8(w + tiles::FRAME_WAIT).wrapping_add(1);
        r.m.set_u8(w + tiles::FRAME_WAIT, wait);
        if r.m.u8(key + 0x81) <= wait {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                log::error!(
                    "GAP: map {:#x}'s sea tiles step the map's texture animation {} (the map's texture transfer \
                     objects 0x20006 are not ported)",
                    r.map_id,
                    r.m.u8(key + 0x80)
                );
            });
        }
    }
}

/// The model's vertices back where they lie at rest.
fn rest_tiles(r: &mut Run, w: u32, model: u32) {
    let vertices = model.wrapping_add(r.m.u32(model + 8));
    let rest = r.m.u32(w + tiles::REST);
    for k in 0..3 * (r.m.u16(model + 0x12) as i16).max(0) as u32 {
        r.m.set_u16(vertices + 2 * k, r.m.u16(rest + 2 * k));
    }
}

fn tiles_init(r: &mut Run, o: u32, rf: u32) {
    let (_, _, work) = works3(r, rf);
    set(r, at(o, work) + tiles::REST, &[0; 4]);
}

fn tiles_restart(r: &mut Run, o: u32, rf: u32) {
    let (_, _, work) = works3(r, rf);
    for k in [1, 2, 4, 5] {
        r.m.set_u32(at(o, work) + tiles::SCROLL + 4 * k, 0);
    }
}

/// 73b830: the model's vertices back at rest, the tables given back.
fn tiles_free(r: &mut Run, o: u32, rf: u32) {
    let (_, _, work) = works3(r, rf);
    let w = at(o, work);
    if r.m.u32(w + tiles::REST) != 0 {
        let n = r.m.u32(r.m.u32(w + tiles::KEY) + 4);
        let model = r.m.u32(image_record(r, n) + 0x1c);
        rest_tiles(r, w, model);
    }
    for table in [tiles::REST, tiles::ACROSS, tiles::UNSET] {
        let block = r.m.u32(w + table);
        if block != 0 {
            r.env.free(r.m, block);
        }
        r.m.set_u32(w + table, 0);
    }
}

/// 73d4d0: the simulated model made from model key +4 at the object's scale: nailed at up to four (key +0x22)
/// of the group's vertex sets (the i16 at key +0x7a..), with key +0x23's damping (+0x24), +0x28's gravity and
/// +0x40's wind (+0x50 its direction, +0x60 its gusts, +0x70 their length).
fn simulated_model_setup(r: &mut Run, o: u32, key: u32, work: u32, model: u32) -> bool {
    let first_row = std::array::from_fn(|k| r.m.f32(o + 0x10 + 4 * k as u32));
    let mut sim = ParticleModel::new(r.m, model, rounded_length(first_row));
    let nails = u32::from(r.m.u8(key + 0x22)).min(4);
    sim.wait_for(nails);
    for k in 0..nails {
        let number = r.m.u16(key + 0x7a + 2 * k) as i16 as i32 as u32;
        let vertex_set = r.env.lists[2].wrapping_add(number.wrapping_mul(8));
        let count = (r.m.u16(vertex_set + 2) as i16).max(0) as u32;
        // (The numbers go through a block of the pool, given back at once.)
        let block = r.env.alloc(r.m, count << 2);
        if block == 0 {
            return false;
        }
        let list = r.m.u32(vertex_set + 4);
        let particles: Vec<u32> = (0..count).map(|i| u32::from(r.m.u16(list + 2 * i))).collect();
        sim.nail(k as usize, &particles);
        r.env.free(r.m, block);
    }
    let vector = |r: &Run, at: u32| std::array::from_fn(|k| r.m.f32(at + 4 * k as u32));
    if r.m.u8(key + 0x23) != 0 {
        sim.add(Force::Damp(r.m.f32(key + 0x24)));
    }
    if r.m.u8(key + 0x28) != 0 {
        // (RcbgPSimAddGravity 91f7c0 takes no notice of the key's: always this one.)
        sim.add(Force::Gravity([0.0, 1.0, -0.1]));
    }
    if r.m.u8(key + 0x40) != 0 {
        sim.add(Force::Wind(Wind::new(vector(r, key + 0x50), vector(r, key + 0x60), r.m.f32(key + 0x70))));
    }
    let switch = |at: u32| r.m.u8(key + at) != 0;
    let mut flags = if switch(0x74) { 0x14 } else { 4 };
    if switch(0x75) {
        flags = flags & !0x10 | 0x2000;
    }
    for (at, flag) in [(0x76, 0x200), (0x77, 8)] {
        if switch(at) {
            flags |= flag;
        }
    }
    if !switch(0x78) {
        flags |= 0x20;
    }
    sim.flags = flags;
    let handle = r.env.particle_models.keys().next_back().map_or(1, |h| h + 1);
    r.env.particle_models.insert(handle, sim);
    set(r, work, &[handle, 0, 0, 0, 0, 0, 0, key]);
    true
}

/// PppDrawMdlPSim (73d070): a particle-simulated model with scrolling texture coordinates (u, its speed and
/// change at the third work's +4, v's at +0x10). Its simulation goes on with every draw, paused or not.
fn draw_simulated_model(r: &mut Run, o: u32, key: u32, rf: u32) {
    let (colour_work, _, work) = works3(r, rf);
    let work = at(o, work);
    let n = r.m.u32(key + 4);
    if n == 0xffff {
        return;
    }
    let model = r.m.u32(image_record(r, n) + 0x1c);
    if model == 0 {
        return;
    }
    if r.m.u32(work + 0x1c) == 0 && !simulated_model_setup(r, o, key, work, model) {
        return;
    }
    if !r.paused {
        if r.m.u32(key) == r.m.u32(o + 0xc) {
            for k in 0..6 {
                let v = r.m.f32(key + 8 + 4 * k) + r.m.f32(work + 4 + 4 * k);
                r.m.set_f32(work + 4 + 4 * k, v);
            }
        }
        for place in [4, 0x10] {
            let speed = r.m.f32(work + place + 8) + r.m.f32(work + place + 4);
            r.m.set_f32(work + place + 4, speed);
            let v = speed + r.m.f32(work + place);
            r.m.set_f32(work + place, (f64::from(v) % 32768.0) as f32);
        }
    }
    let colour = packed_colour(r, at(o, colour_work));
    if colour[3] == 0 {
        return;
    }
    let blend = match r.m.u8(key + 0x20) {
        0xff => r.m.u8(model + 0x16),
        b => b,
    };
    let handle = r.m.u32(work);
    let Some(sim) = r.env.particle_models.get_mut(&handle) else { return };
    sim.update(r.m, r.crt);
    let flags = sim.flags;
    let mut create = blend_state(blend);
    if flags & 8 != 0 {
        create |= 0x40;
    }
    let scrolled = |v: f32| (f64::from(v) * 65536.0).trunc() as i32 as u32;
    let args = ModelArgs {
        model_no: n,
        flags,
        blend,
        texture_word: 0,
        offsets: (scrolled(r.m.f32(work + 4)), scrolled(r.m.f32(work + 0x10))),
        colour,
        work: 0,
        create,
        finish: false,
        fade: None,
    };
    // (Made and updated as the plain entry, 711180 / 6458a0, whatever its flags.)
    emit_model_as(r, o, args, false);
}

fn simulated_model_init(r: &mut Run, o: u32, rf: u32) {
    let (_, _, work) = works3(r, rf);
    for word in [0, 0x1c] {
        r.m.set_u32(at(o, work) + word, 0);
    }
}

fn simulated_model_restart(r: &mut Run, o: u32, rf: u32) {
    let (_, _, work) = works3(r, rf);
    for word in [8, 0xc, 0x14, 0x18] {
        r.m.set_u32(at(o, work) + word, 0);
    }
}

fn simulated_model_free(r: &mut Run, o: u32, rf: u32) {
    let (_, _, work) = works3(r, rf);
    let handle = r.m.u32(at(o, work));
    if handle != 0 {
        r.env.particle_models.remove(&handle);
        r.m.set_u32(at(o, work), 0);
    }
}

pub(super) fn by_name(name: &'static str) -> Option<Program> {
    Some(match name {
        "pppDrawMdlInf" => Program {
            name,
            second: Some(draw_tiles),
            init: Some(tiles_init),
            restart: Some(tiles_restart),
            free: Some(tiles_free),
            ..Program::default()
        },
        "pppDrawMdlPSim" => Program {
            name,
            second: Some(draw_simulated_model),
            init: Some(simulated_model_init),
            restart: Some(simulated_model_restart),
            free: Some(simulated_model_free),
            ..Program::default()
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::{Env, Region, RenderCall, Scene, Space, VuRand};
    use super::*;

    const BASE: u32 = 0x1000;
    const OBJECT: u32 = BASE;
    const KEY: u32 = BASE + 0x400;
    const MODEL: u32 = BASE + 0x600;
    const RECORD: u32 = BASE + 0x700;
    const REFERENCE: u32 = BASE + 0x740;
    const POOL: u32 = 0x1_0000;

    /// Five frames against pppDrawMdlInf run offline (re/tools/emu/sea_tiles.py): the tiles drawn, the last one's
    /// flags, colour, scroll and matrix, and the model's vertices, hashed frame on frame.
    #[test]
    fn tiles_match_the_original() {
        let own = [0.9, 0.0, 0.1, 0.0, 0.0, 1.1, 0.0, 0.0, -0.1, 0.0, 0.95, 0.0, 12.5, -3.0, 7.25, 1.0];
        let world = [0.8, 0.0, -0.6, 0.0, 0.0, 1.0, 0.0, 0.0, 0.6, 0.0, 0.8, 0.0, 900.0, 20.0, -350.5, 1.0];
        let mut m = Space::default();
        m.regions.push(Region { base: BASE, bytes: vec![0; 0x800] });
        m.regions.push(Region { base: POOL, bytes: vec![0; 0x1000] });
        m.set_u32(OBJECT + 0xc, 0x1000);
        for (k, v) in own.into_iter().enumerate() {
            m.set_f32(OBJECT + 0x10 + 4 * k as u32, v);
        }
        for (k, v) in [0x3000u16, 0x2000, 0x1000, 0x4000].into_iter().enumerate() {
            m.set_u16(OBJECT + 0xa0 + 2 * k as u32, v);
        }
        m.set_u32(KEY, 0x1000);
        for (at, v) in [
            (0x8, 3.5f32),
            (0xc, 0.25),
            (0x10, 0.5),
            (0x14, 100.0),
            (0x18, -2.0),
            (0x1c, 0.125),
            (0x20, 12.0),
            (0x24, 30.5),
            (0x28, 8.0),
            (0x30, 1.5),
            (0x34, 2.5),
            (0x38, 0.75),
            (0x40, 2.0),
            (0x44, 3.0),
            (0x48, 1.0),
            (0x8c, 1200.0),
        ] {
            m.set_f32(KEY + at, v);
        }
        for (k, v) in [0x44u8, 0, 1, 1, 0, 1, 0, 1].into_iter().enumerate() {
            m.set_u8(KEY + 0x82 + k as u32, v);
        }
        m.set_u8(KEY + 0x90, 1);
        m.set_u32(MODEL + 8, 0x20);
        m.set_u16(MODEL + 0x12, 9);
        for i in 0..9i16 {
            let (x, z) = (i % 3, i / 3);
            for (k, v) in [-300 + 290 * x + 7 * z, 4 * x - z, 200 * z - 190 + 3 * x].into_iter().enumerate() {
                m.set_u16(MODEL + 0x20 + 6 * i as u32 + 2 * k as u32, v as u16);
            }
        }
        m.set_u32(RECORD + 0x1c, MODEL);
        m.set_u32(REFERENCE + 0xc, REFERENCE + 0x10);
        for (k, v) in [0, 0x10, 0x20].into_iter().enumerate() {
            m.set_u32(REFERENCE + 0x10 + 4 * k as u32, v);
        }
        let mut env = Env::new(&mut m, 0, [RECORD, 0, 0], POOL, 0x1000);
        let (mut vu, mut crt) = (VuRand::default(), crate::field::face::CrtRand::default());
        let work = OBJECT + 0xa0 + 0x20;
        let want = [
            0x906e6e5eb9cd92f1,
            0x579445b62952e312,
            0x949af48ab420142d,
            0x4e747f012103b723,
            0xee7097935798e4c9,
        ];
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for (frame, want) in want.into_iter().enumerate() {
            let mut r = Run {
                m: &mut m,
                env: &mut env,
                table_va: 0,
                table: &[],
                paused: false,
                vu: &mut vu,
                crt: &mut crt,
                objects: 0,
                slots: 0,
                part_scale: [1.0; 4],
                part_colour: [0x1000, 0x1000, 0x800, 0x1000],
                part_word: 0,
                view: world,
                camera: world,
                frame: IDENTITY,
                world,
                screen: IDENTITY,
                camera_pos: [0.0; 4],
                ref_index: 6,
                part_draining: false,
                map_id: 0x1883,
                vertex_ap_slow: false,
                vertex_lc_extend: false,
                draw_hook: None,
                magic: u32::MAX,
                scene: Scene::default(),
                render: Vec::new(),
            };
            let mut give = |at: u32, v: &[f32]| {
                for (k, v) in v.iter().enumerate() {
                    r.m.set_f32(work + at + 4 * k as u32, *v);
                }
            };
            if frame == 2 {
                give(tiles::PLACE, &[4.0, -6.5, 9.0]);
                give(tiles::TURN, &[0.02, 0.3, -0.1]);
                give(tiles::FLOW, &[1.5, 6.0]);
                r.m.set_u8(work + tiles::FLOWS, 1);
            }
            if frame == 4 {
                r.m.set_u8(work + tiles::PLACED, 1);
            }
            draw_tiles(&mut r, OBJECT, KEY, REFERENCE);
            let drawn = std::mem::take(&mut r.render);
            let Some(RenderCall::Model(last)) = drawn.last() else { panic!("no tile") };
            let head = [drawn.len() as u32, last.flags, u32::from_le_bytes(last.colour)];
            let matrix = last.matrix.map(|v| if v == 0.0 { 0 } else { v.to_bits() });
            let vertices = (0..27).map(|k| u32::from(r.m.u16(MODEL + 0x20 + 2 * k)));
            let offsets = [last.offsets.0, last.offsets.1];
            for v in head.into_iter().chain(offsets).chain(matrix).chain(vertices) {
                hash = (hash ^ u64::from(v)).wrapping_mul(0x100_0000_01b3);
            }
            assert_eq!(hash, want, "frame {frame}: {} tiles, {last:?}", drawn.len());
        }
    }
}
