//! The map effects' programs the battles' sea moves: pppDrawMdlPSim (a particle-simulated model: the ropes).

use super::super::particle_model::{Force, ParticleModel, Wind};
use super::super::{Program, Run};
use super::{ModelArgs, at, blend_state, emit_model_as, image_record, packed_colour, set, works3};

/// 73d7c0: the length of the object matrix's first row, every step rounded.
fn first_row_length(r: &Run, o: u32) -> f32 {
    let square = |k: u32| {
        let v = f64::from(r.m.f32(o + 0x10 + 4 * k));
        (v * v) as f32
    };
    let xy = (f64::from(square(0)) + f64::from(square(1))) as f32;
    let sum = (f64::from(square(2)) + f64::from(xy)) as f32;
    f64::from(sum.abs()).sqrt() as f32
}

/// 73d4d0: the simulated model made from model key +4 at the object's scale: nailed at up to four (key +0x22)
/// of the group's vertex sets (the i16 at key +0x7a..), with key +0x23's damping (+0x24), +0x28's gravity and
/// +0x40's wind (+0x50 its direction, +0x60 its gusts, +0x70 their length).
fn simulated_model_setup(r: &mut Run, o: u32, key: u32, work: u32, model: u32) -> bool {
    let mut sim = ParticleModel::new(r.m, model, first_row_length(r, o));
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
    (name == "pppDrawMdlPSim").then(|| Program {
        name,
        second: Some(draw_simulated_model),
        init: Some(simulated_model_init),
        restart: Some(simulated_model_restart),
        free: Some(simulated_model_free),
        ..Program::default()
    })
}
