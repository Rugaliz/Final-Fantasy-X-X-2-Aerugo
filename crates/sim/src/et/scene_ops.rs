//! Two ET opcodes on the scene: a8 (808cf0 opu_ffxlight), its lights from the effect's objects, and fe (8148c0 opu_dvd),
//! a character body of the effect's own.

use super::Machine;
use super::ops::no_get;
use crate::ppp::Space;
use crate::ppp::rcef::vu0_normalize;
use crate::ppp::sdk::EffectApi;

fn read(m: &Space, at: u32) -> [f32; 4] {
    std::array::from_fn(|k| m.f32(at + 4 * k as u32))
}

fn write(m: &mut Space, at: u32, v: [f32; 4]) {
    for (k, x) in v.into_iter().enumerate() {
        m.set_f32(at + 4 * k as u32, x);
    }
}

/// `from` on its way to `to` by an object's share (its +0x4c of 256).
fn toward(from: [f32; 4], to: [f32; 4], share: f32) -> [f32; 4] {
    std::array::from_fn(|k| ((to[k] - from[k]) * share) * 0.003_906_25 + from[k])
}

/// a8: 0 the three lights' directions and colours and the ambient kept in a block of the effect's (+0xbc); 1 put back, the
/// block freed; 2 each light on its way from what is kept to an object's (its direction the way to this object from there, its
/// colour the object's +0x30 by its w / 32768; the fourth the ambient); 3 the focus off, 4 back.
pub(super) fn lights(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    obj: u32,
    pc: u32,
    word: u16,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
) -> Option<u32> {
    let heap = m.u32(ctx + 0x3a8);
    let Some(a) = api.as_deref_mut() else { return Some(pc + 2) };
    let block = m.u32(obj + 0xbc);
    // (Each light 0x20: its direction and its colour; the ambient's has no direction.)
    let set = |a: &mut dyn EffectApi, m: &Space, from: u32| {
        for i in 0..3u32 {
            a.set_light_dir(i as i32, read(m, from + i * 0x20));
            a.set_light_colour3(i as i32, read(m, from + i * 0x20 + 0x10));
        }
        a.set_light_colour3(3, read(m, from + 0x70));
    };
    Some(match word & 0xf000 {
        0 => {
            let block = super::ops::op_malloc(m, heap, 0x80);
            m.set_u32(obj + 0xbc, block);
            for i in 0..4u32 {
                if i < 3 {
                    write(m, block + i * 0x20, a.light_dir(i as i32));
                }
                write(m, block + i * 0x20 + 0x10, a.light_colour(i as i32));
            }
            pc + 2
        }
        0x1000 => {
            set(a, m, block);
            super::ops::op_free(m, heap, block);
            m.set_u32(obj + 0xbc, 0);
            pc + 2
        }
        0x2000 => {
            if block != 0 {
                let head = ctx + 0x300;
                for i in 0..4u32 {
                    let id = m.u16(pc + 2 + 2 * i);
                    if id == 0 {
                        log::error!(
                            "ET opcode a8 2 without a light's object: the original writes over its script"
                        );
                        continue;
                    }
                    let from = no_get(machine, m, head, obj, id);
                    let (here, there) = (read(m, obj + 0x90), read(m, from + 0x90));
                    let way = vu0_normalize(std::array::from_fn(|k| here[k] - there[k]));
                    let c = read(m, from + 0x30);
                    let colour = c.map(|v| (v * c[3]) * 3.051_757_8e-5);
                    let share = m.f32(from + 0x4c);
                    let kept = block + i * 0x20;
                    let mut dir = toward(read(m, kept), way, share);
                    dir[3] = 1.0;
                    write(m, ctx + i * 0x20, dir);
                    let mut colour = toward(read(m, kept + 0x10), colour, share).map(|v| v.clamp(0.0, 1.0));
                    colour[3] = 1.0;
                    write(m, ctx + i * 0x20 + 0x10, colour);
                }
                set(a, m, ctx);
            }
            pc + 10
        }
        0x3000 => {
            let was = a.switch_focus(false);
            machine.focus_before.get_or_insert(was);
            pc + 2
        }
        0x4000 => {
            if let Some(was) = machine.focus_before.take() {
                a.switch_focus(was);
            }
            pc + 2
        }
        _ => pc,
    })
}

/// fe: the reads are at once here; the body is made unseen, with its place in the bodies' table.
pub(super) fn own_body(
    machine: &mut Machine,
    m: &mut Space,
    pc: u32,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
) -> Option<u32> {
    let number = m.u16(pc + 4);
    Some(match m.u16(pc + 2) {
        0 | 1 => pc + 6,
        2 | 3 => pc + 8,
        4 => {
            if let Some(a) = api.as_deref_mut() {
                let body = a.effect_body(number);
                let file = a.model_effect_data(number).map_or(0, |d| machine.chr_file(number, &d));
                machine.monster_init(body, u32::from(number), file);
                a.hide_effect(body, true);
                machine.own_bodies.push((number, body));
            }
            pc + 6
        }
        5 => {
            if let Some(k) = machine.own_bodies.iter().position(|b| b.0 == number) {
                let (_, body) = machine.own_bodies.remove(k);
                machine.body_dispose(body);
                if let Some(a) = api.as_deref_mut() {
                    a.free_effect_body(body);
                }
            }
            pc + 8
        }
        _ => pc,
    })
}
