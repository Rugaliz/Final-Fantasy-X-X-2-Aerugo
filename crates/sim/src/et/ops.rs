//! The ET opcodes (table c48ec8 by the word's low byte). Each takes the context frame and the pc and gives the
//! next pc; None stops the thread (an opcode not ported, loud).

use super::{Final, Hooks, Machine, PartMatrices, frame, header, object};
use crate::chr::elements::{IDENTITY, Mat, mul};
use crate::ppp::Space;
use crate::ppp::sdk::{EffectApi, EffectSound};
use crate::ppp::vfx::Flash;

/// The s16 operand at `pc + at`.
fn s16(m: &Space, pc: u32, at: u32) -> i32 {
    i32::from(m.u16(pc + at) as i16)
}

/// pc + a signed offset.
fn rel(pc: u32, d: i32) -> u32 {
    pc.wrapping_add(d as u32)
}

pub fn run(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    pc: u32,
    op: u8,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
    hooks: &mut dyn Hooks,
) -> Option<u32> {
    let _ = &api;
    let word = m.u16(ctx + frame::WORD);
    let obj = m.u32(ctx + frame::OBJECT);
    let thread = u32::from(m.u16(ctx + frame::THREAD));
    Some(match op {
        // opu_end: thread 0 ends its object; the others stop.
        0x00 => {
            if thread == 0 {
                for k in 0..4 {
                    m.set_u32(obj + k * 4, 0);
                }
                let bind = usize::from(m.u16(obj + object::BIND));
                if machine.bind_owners.get(bind) == Some(&obj)
                    && machine.binds.get(bind).is_some_and(|b| b.id & 0xf000_0000 == 0x4000_0000)
                {
                    m.set_u8(ctx + frame::YIELD, 0x78);
                    return Some(pc);
                }
                let index = m.u16(ctx + frame::OBJECT_INDEX);
                prog_off(m, hooks, ctx + frame::HEADER, index);
                draw_off(m, ctx + frame::HEADER, index);
                // (yonExtMapDeleteId 807830 after them: an empty function in the remaster.)
                let p = m.u16(ctx + frame::POSITION);
                m.set_u16(ctx + frame::POSITION, p.wrapping_sub(1));
            }
            m.set_u8(ctx + frame::YIELD, 1);
            return None;
        }
        // opus_end_all_sub: every thread of the object off; the instance's lists end (7fe6c0).
        0x01 => {
            for k in 0..4 {
                m.set_u32(obj + k * 4, 0);
            }
            m.set_u8(ctx + frame::YIELD, 1);
            m.set_u16(ctx + frame::OBJECT_INDEX, 0);
            m.set_u16(ctx + frame::POSITION, 0);
            let bind = m.u16(obj + object::BIND);
            machine.end_lists(m, i32::from(bind), api);
            return None;
        }
        // 02: jump.
        0x02 => rel(pc, s16(m, pc, 2)),
        // 03: the thread's loop mark (pc + 4), then jump.
        0x03 => {
            m.set_u32(obj + object::MARKS + thread * 4, pc + 4);
            rel(pc, s16(m, pc, 2))
        }
        // 04: back to the loop mark.
        0x04 => m.u32(obj + object::MARKS + thread * 4),
        // 05: the instance's flag word (header +4): set, clear, jump or wait by them.
        0x05 => {
            let mut v = u32::from(m.u16(pc + 2));
            if word & 0x8000 != 0 {
                v <<= 16;
            }
            let at = ctx + frame::HEADER + 4;
            let flags = m.u32(at);
            match (word >> 12) & 7 {
                0 => {
                    m.set_u32(at, flags | v);
                    pc + 4
                }
                1 => {
                    m.set_u32(at, flags & !v);
                    pc + 4
                }
                2 => {
                    if flags & v != 0 {
                        rel(pc, s16(m, pc, 4))
                    } else {
                        pc + 6
                    }
                }
                3 => {
                    if flags & v == 0 {
                        rel(pc, s16(m, pc, 4))
                    } else {
                        pc + 6
                    }
                }
                4 => {
                    if flags & v != 0 {
                        m.set_u8(ctx + frame::YIELD, 1);
                        pc
                    } else {
                        pc + 4
                    }
                }
                5 => {
                    if flags & v == 0 {
                        m.set_u8(ctx + frame::YIELD, 1);
                        pc
                    } else {
                        pc + 4
                    }
                }
                k => {
                    log::error!("GAP: ET opcode 05 mode {k} is not ported");
                    return None;
                }
            }
        }
        // 09: wait (word >> 9 frames).
        0x09 => {
            m.set_u8(ctx + frame::YIELD, (word >> 9) as u8);
            pc + 2
        }
        // 1f: a counter's loop (+0xb4 + word >> 12): down one; on to pc + 4 at 0, else jump.
        0x1f => {
            let at = obj + object::COUNTERS + u32::from(word >> 12);
            let c = m.u8(at).wrapping_sub(1);
            m.set_u8(at, c);
            if c == 0 { pc + 4 } else { rel(pc, s16(m, pc, 2)) }
        }
        // 1d: wait for object u16 to end (opus_no_get gives object 0), then opu_end.
        0x1d => {
            let head = ctx + frame::HEADER;
            let t = no_get(machine, m, head, obj, m.u16(pc + 2));
            if t == m.u32(head + header::OBJECTS) {
                return run(machine, m, ctx, pc, 0, api, hooks);
            }
            m.set_u8(ctx + frame::YIELD, 1);
            pc
        }
        // 1e: a counter (+0xb4 + word >> 12) set: 0 the operand; 0x200 the hits of the bind's command on the body
        // (MsGetDamageInfo; none jumps by the operand); 0x400 a random index below s16 + the operand; 0x600 a float
        // field's whole part; 0x800 the operand × the body's size / 18, within s16 and at least 1.
        0x1e => {
            let at = obj + object::COUNTERS + u32::from(word >> 12);
            let v = m.u16(pc + 2);
            match word & 0xe00 {
                0 => {
                    m.set_u8(at, v as u8);
                    pc + 4
                }
                0x200 => {
                    let id = machine.binds[usize::from(m.u16(obj + object::BIND))].id as u8;
                    let target = m.u8(obj + object::TARGET);
                    let n = api.as_deref().map_or(0, |a| a.damage_info(id, target)[0]);
                    m.set_u8(at, n as u8);
                    if n as i16 == 0 { rel(pc, i32::from(v as i16)) } else { pc + 4 }
                }
                0x400 => {
                    let r = en_index(hooks.vu(), s16(m, pc, 4));
                    m.set_u8(at, (r as u8).wrapping_add(v as u8));
                    pc + 6
                }
                0x600 => {
                    let f = m.f32(rel(obj, i32::from(v as i16)));
                    m.set_u8(at, ftol(f) as u8);
                    pc + 4
                }
                0x800 => {
                    let slot = m.u8(obj + object::TARGET);
                    let size = if m.u8(ctx + frame::IN_BATTLE) != 0 {
                        let (h, w) =
                            api.as_deref().map_or((0.0, 0.0), |a| (a.chr_height(slot), a.chr_width(slot)));
                        f64::from(if h < w { w } else { h } / 18.0)
                    } else {
                        log::error!(
                            "GAP: ET opcode 1e 0x800: a field body's size (MsGetChrHeight, 82ad70) is not ported"
                        );
                        0.0
                    };
                    let n = ftol((size * f64::from(v as i16)) as f32) as u16 as i16;
                    let max = m.u16(pc + 4) as i16;
                    let n = if n > max { max } else { n };
                    m.set_u8(at, if n < 1 { 1 } else { n as u8 });
                    pc + 6
                }
                _ => pc,
            }
        }
        // 22: the bind's command lands its next hit on its first target (0) or the object's body (1; bit 11: the
        // flag 2), or 79aff0 on the body (2).
        0x22 => {
            let bind = machine.binds[usize::from(m.u16(obj + object::BIND))];
            let target = match word & 0xf000 {
                0 => bind.targets[0],
                0x1000 => m.u8(obj + object::TARGET),
                0x2000 => {
                    log::error!("GAP: ET opcode 22 2 (79aff0 on the body) is not ported");
                    return Some(pc + 2);
                }
                _ => return Some(pc),
            };
            if let Some(a) = api.as_deref_mut() {
                let left =
                    a.set_damage_all(bind.id as u8, i32::from(target), (u32::from(word) & 0x800) >> 10);
                if machine.trace {
                    eprintln!("ET hit: bind {:#x} on {target:#x} ({} targets): {left}", bind.id, bind.count);
                }
            }
            pc + 2
        }
        // 23: the object's +0xc2.
        0x23 => {
            let v = m.u16(pc + 2);
            m.set_u16(obj + 0xc2, v);
            pc + 4
        }
        // 26: a thread (word >> 12 & 3; 0 the first free of 1..3, none goes on) at pc + s16, its ran bit from bit
        // 15, no wait.
        0x26 => {
            let mut t = u32::from(word >> 12) & 3;
            if t == 0 {
                match (1..4).find(|&k| m.u32(obj + k * 4) == 0) {
                    Some(k) => t = k,
                    None => return Some(pc + 4),
                }
            }
            m.set_u32(obj + t * 4, rel(pc, s16(m, pc, 2)));
            let ran = m.u8(obj + object::RAN) | (u8::from(word & 0x8000 != 0) << t) & 0xf;
            m.set_u8(obj + object::RAN, ran);
            m.set_u8(obj + object::WAITS + t, 0);
            pc + 4
        }
        // 2a: threads off (word >> 12: 0 all but thread 0, else that one) and their ran bits.
        0x2a => {
            let t = u32::from(word >> 12) & 0xf;
            if t == 0 {
                let ran = m.u8(obj + object::RAN) & 1;
                m.set_u8(obj + object::RAN, ran);
                for k in 1..4 {
                    m.set_u32(obj + k * 4, 0);
                }
            } else {
                m.set_u32(obj + t * 4, 0);
                let ran = m.u8(obj + object::RAN) & !(1u8 << t) & 0xf;
                m.set_u8(obj + object::RAN, ran);
            }
            pc + 2
        }
        // 2e / 2f: an object's flags (+0xb0; 2e another's by u16, then the value): or, and-not, jump if set /
        // clear, wait while set / clear, or (6) set when the object's random index + 1 is the bind's count.
        0x2e | 0x2f => {
            let (target, v, len) = if op == 0x2e {
                (no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2)), m.u16(pc + 4), 2)
            } else {
                (obj, m.u16(pc + 2), 0)
            };
            let flags = m.u16(target + 0xb0);
            match (word >> 12) & 7 {
                0 => {
                    m.set_u16(target + 0xb0, flags | v);
                    pc + 4 + len
                }
                1 => {
                    m.set_u16(target + 0xb0, flags & !v);
                    pc + 4 + len
                }
                2 => {
                    if flags & v != 0 {
                        rel(pc, s16(m, pc, 4 + len))
                    } else {
                        pc + 6 + len
                    }
                }
                3 => {
                    if flags & v == 0 {
                        rel(pc, s16(m, pc, 4 + len))
                    } else {
                        pc + 6 + len
                    }
                }
                4 => {
                    if flags & v != 0 {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    }
                    pc + 4 + len
                }
                5 => {
                    if flags & v == 0 {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    }
                    pc + 4 + len
                }
                6 => {
                    let count = machine.binds[usize::from(m.u16(target + object::BIND))].count;
                    if u32::from(count) == (irandom_p(machine, m, target) & 0xff) + 1 {
                        m.set_u16(target + 0xb0, flags | v);
                    }
                    pc + 4 + len
                }
                _ => pc,
            }
        }
        // 35: wait for the body's motion end (the record's +0x3f4).
        0x35 => {
            if word & 0xf000 != 0 {
                return Some(pc);
            }
            if api.as_deref().map_or(0, |a| a.motion_done(m.u8(obj + object::TARGET))) == 0 {
                m.set_u8(ctx + frame::YIELD, 1);
                return Some(pc);
            }
            pc + 2
        }
        // 3a: the object a list drawer (kind 8: +0xa8 the list after the count), drawn.
        0x3a => {
            let n = s16(m, pc, 2);
            m.set_u32(obj + 0xa8, pc + 4);
            m.set_u8(obj + 0xbb, 8);
            draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
            rel(pc + 6, n * 2)
        }
        // 3c: the object an OEF2 kind-4 shape (kind 2: +0xe0), +0xc0 0x480080, +0xa8 / +0xa9 the word's bits 13
        // and 9 (three each), drawn.
        0x3c => {
            let file = m.u32(ctx + frame::HEADER + header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
            let shape = oef2_get(m, file, 4, u32::from(m.u16(pc + 2)));
            m.set_u8(obj + 0xbb, 2);
            m.set_u32(obj + 0xe0, shape);
            m.set_u32(obj + 0xc0, 0x48_0080);
            m.set_u8(obj + 0xa8, ((word as i16) >> 13) as u8 & 7);
            m.set_u8(obj + 0xa9, ((word as i16) >> 9) as u8 & 7);
            draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
            pc + 4
        }
        // 3d: 1 jump while the frame's +0x212 is set; 2 the object's scaled place as the engine's mark (DAT
        // c48cc0); 3 nothing; 4 the header's +0xb8.
        0x3d => match m.u16(pc + 2) {
            1 => {
                if m.u16(ctx + 0x212) != 0 {
                    rel(pc, s16(m, pc, 4))
                } else {
                    pc + 6
                }
            }
            2 => {
                for k in 0..3 {
                    machine.mark[k] = m.f32(obj + 0x90 + k as u32 * 4);
                }
                pc + 4
            }
            3 => pc + 6,
            4 => {
                let v = m.u16(pc + 4);
                m.set_u16(ctx + frame::HEADER + 0xb8, v);
                pc + 6
            }
            _ => pc,
        },
        // 3e: the bind's flag word (+0xc): or, and-not, jump if set / clear, wait while set / clear.
        0x3e => {
            let b = usize::from(m.u16(obj + object::BIND));
            let v = (s16(m, pc, 4) << 16) as u32 | s16(m, pc, 2) as u32;
            let flags = machine.binds[b].word_c;
            match (word >> 12) & 7 {
                0 => {
                    machine.binds[b].word_c = flags | v;
                    pc + 6
                }
                1 => {
                    machine.binds[b].word_c = flags & !v;
                    pc + 6
                }
                2 => {
                    if flags & v != 0 {
                        rel(pc, s16(m, pc, 6))
                    } else {
                        pc + 8
                    }
                }
                3 => {
                    if flags & v == 0 {
                        rel(pc, s16(m, pc, 6))
                    } else {
                        pc + 8
                    }
                }
                4 => {
                    if flags & v != 0 {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    }
                    pc + 6
                }
                5 => {
                    if flags & v == 0 {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    }
                    pc + 6
                }
                _ => pc,
            }
        }
        // 4f: the object's motion flags (+0xb2): bit 0 with the battle's switch (788b20), bits 1 and 2.
        0x4f => {
            let f = m.u8(obj + object::MOTION_FLAGS);
            let f = match word & 0xf000 {
                0 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.set_hold_switch(true);
                    }
                    f | 1
                }
                0x1000 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.set_hold_switch(false);
                    }
                    f & !1
                }
                0x2000 => f | 2,
                0x3000 => f & !2,
                0x4000 => f | 4,
                0x5000 => f & !4,
                _ => f,
            };
            m.set_u8(obj + object::MOTION_FLAGS, f);
            pc + 2
        }
        // 51: the object's +0xc4 (bit 12) or +0xc6.
        0x51 => {
            let v = m.u16(pc + 2);
            m.set_u16(obj + if word & 0x1000 != 0 { 0xc4 } else { 0xc6 }, v);
            pc + 4
        }
        // 4a (81b9b0): a chain of sprites: a trail (0: the shape, its length) or drool (1: the tip's object and the
        // ground too).
        0x4a => {
            let file = m.u32(ctx + frame::HEADER + header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
            let shape = oef2_get(m, file, 4, u32::from(m.u16(pc + 2)));
            let drool = word & 0x1000 != 0;
            draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
            let heap = m.u32(ctx + frame::HEADER + 0xa8);
            super::chain::make(m, heap, obj, shape, m.u16(pc + 4), drool);
            match word & 0xf000 {
                0 => pc + 6,
                0x1000 => {
                    let v = m.u32(pc + 6);
                    m.set_u32(obj + 0xa8, v);
                    pc + 10
                }
                _ => pc,
            }
        }
        // 53 (8171a0): the object's place another point of a chain's (its own: the last; a drool takes its own chain).
        0x53 => {
            let t = no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2));
            if m.u16(ctx + 0x212) == 0 {
                let place = std::array::from_fn(|k| m.f32(obj + 0x90 + 4 * k as u32));
                match m.u8(t + 0xbb) {
                    super::chain::TRAIL => {
                        let owner =
                            (obj.wrapping_sub(m.u32(ctx + frame::HEADER + header::OBJECTS)) >> 8) as u16;
                        let owner = if t == obj { 0 } else { owner };
                        super::chain::add_point(m, m.u32(t + 0xbc), place, t == obj, owner);
                    }
                    super::chain::DROOL => super::chain::add_point(m, m.u32(obj + 0xbc), place, false, 0),
                    _ => {}
                }
            }
            pc + 4
        }
        // 55: 0 an object from another file's script (7fd7f0 on DAT 0119fe90); 1 / 2 the flags of the objects bound
        // to id −2 (0 / 0x4000, MsStatusEffectClear).
        0x55 => match word & 0xf000 {
            0 => {
                // 7fd7f0(DAT 0119fe90, s16, s16, −2): an instance-0 object of the battle's ET file.
                let (file, n, t) = (machine.battle_file, s16(m, pc, 2) as u32, s16(m, pc, 4) as u32);
                if machine.inside_eternal {
                    machine.unit_from_file_in(m, file, n, t, u32::MAX - 1, api.as_deref_mut());
                } else {
                    machine.unit_from_file(file, n, t, u32::MAX - 1, api.as_deref_mut());
                }
                pc + 6
            }
            // 1 / 2: the flags of the object bound to −2 (made in instance 0 by 55 0).
            0x1000 => {
                bind_flags_eternal(machine, m, u32::MAX - 1, 0);
                pc + 4
            }
            0x2000 => {
                bind_flags_eternal(machine, m, u32::MAX - 1, 0x4000);
                pc + 2
            }
            _ => pc,
        },
        // 57: nothing.
        0x57 => pc + 2,
        // opu_signal (5c): the engine's event bit set (0) or waited for (1).
        0x5c => {
            let bit = m.u16(pc + 2) as u8;
            match word & 0xf000 {
                0 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.set_event_bit(bit);
                    }
                    pc + 4
                }
                0x1000 => {
                    if api.as_deref().is_some_and(|a| a.event_bit(bit)) {
                        pc + 4
                    } else {
                        m.set_u8(ctx + frame::YIELD, 1);
                        pc
                    }
                }
                _ => pc,
            }
        }
        // opu_length (63): the distance to object u16 (scaled places) × 16 into the field at u16.
        0x63 => {
            if word & 0xf000 != 0 {
                return Some(pc);
            }
            let t = no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2));
            let d = |k: u32| f64::from(m.f32(t + 0x90 + k * 4) - m.f32(obj + 0x90 + k * 4));
            let (dx, dy, dz) = (d(0), d(1), d(2));
            let len = (dx * dx + dy * dy + dz * dz).sqrt() as f32;
            let at = obj + u32::from(m.u16(pc + 4));
            m.set_f32(at, (f64::from(len) * 16.0) as f32);
            pc + 6
        }
        // 68: the object's parent (+0xb8), bit 7 of +0x19 clear (0) or set (1).
        0x68 => {
            let v = m.u16(pc + 2);
            let f = m.u8(obj + 0x19);
            match word & 0xf000 {
                0 => {
                    m.set_u8(obj + 0x19, f & 0x7f);
                    m.set_u16(obj + 0xb8, v);
                }
                0x1000 => {
                    m.set_u8(obj + 0x19, f | 0x80);
                    m.set_u16(obj + 0xb8, v);
                }
                _ => {}
            }
            pc + 4
        }
        // opu_vibration (6c): the pad stream 7 stopped and started from OEF2 kind-5 entry s16 at s16.
        0x6c => {
            if word & 0xf000 != 0 {
                return Some(pc);
            }
            let file = m.u32(ctx + frame::HEADER + header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
            let table = oef2_get(m, file, 5, s16(m, pc, 2) as u32);
            let n = s16(m, pc, 4) as u32;
            let bytes = crate::ppp::sdk::vibration_bytes(m, table, n);
            if let Some(a) = api.as_deref_mut() {
                a.vibration_stop(7);
                a.vibration(7, n, bytes);
            }
            pc + 6
        }
        // 6d: the body's ET status (DAT 012a22d4 +3 bit 0) set / cleared.
        0x6d => {
            let h = machine.chr(m.u8(obj + object::TARGET), api);
            let i = machine.status.find(h);
            match (usize::try_from(i), word & 0xf000) {
                (Ok(i), 0) => {
                    let v = machine.status.u8(i, 0x17) | 1;
                    machine.status.set_u8(i, 0x17, v);
                }
                (Ok(i), 0x1000) => {
                    let v = machine.status.u8(i, 0x17) & 0xfe;
                    machine.status.set_u8(i, 0x17, v);
                }
                (Err(_), 0 | 0x1000) => {
                    log::error!("ET: opcode 6d on a body with no status entry writes before the table")
                }
                _ => return Some(pc),
            }
            pc + 4
        }
        // 73: accelerations that stop the velocities in u16 frames (bits 12..15 the four; 0x200 the second set).
        0x73 => {
            let f = f32::from(m.u16(pc + 2));
            let (vel, acc) = match word & 0xe00 {
                0 => (0x50, 0x70),
                0x200 => (0x60, 0x80),
                _ => return Some(pc + 4),
            };
            for k in 0..4 {
                if word & (0x1000 << k) != 0 {
                    let v = m.f32(obj + vel + k * 4);
                    m.set_f32(obj + acc + k * 4, -(v / f));
                }
            }
            pc + 4
        }
        // 7d: the instance's object count (header +0x34) to u16, the objects past the old count cleared.
        0x7d => {
            let head = ctx + frame::HEADER;
            let n = m.u16(pc + 2);
            let old = m.u16(head + header::COUNT);
            let objects = m.u32(head + header::OBJECTS);
            let mut k = old;
            while (k as i16) < (n as i16) {
                for w in 0..4 {
                    m.set_u32(objects + u32::from(k) * 0x100 + w * 4, 0);
                }
                k = k.wrapping_add(1);
            }
            m.set_u16(head + header::COUNT, n);
            pc + 4
        }
        // 7e: the object's +0x1a from the bind owner's (& 0x7ff0) + s16.
        0x7e => {
            let owner = machine.bind_owners[usize::from(m.u16(obj + object::BIND))];
            let v = (m.u16(owner + 0x1a) & 0x7ff0).wrapping_add(m.u16(pc + 2));
            m.set_u16(obj + 0x1a, v);
            pc + 4
        }
        // 7f: the bind's effect done (btl_on_event_done, once, battle ids); 0 also frees the binds of its id and
        // ends the object.
        0x7f => {
            let b = usize::from(m.u16(obj + object::BIND));
            let id = machine.binds[b].id;
            if (id as i32) >= 0 && machine.binds[b].byte_1d == 0 && id & 0xf000_0000 == 0 {
                machine.binds[b].byte_1d = 1;
                if let Some(a) = api.as_deref_mut() {
                    a.effect_done(id);
                }
            }
            if word & 0xf000 == 0 {
                machine.free_binds(id);
                return run(machine, m, ctx, pc, 0, api, hooks);
            }
            pc + 4
        }
        // 21 (8170c0): the object's memory freed (0), or the instance's memory laid out (1): an op heap of
        // s16 × 0x100 bytes at header +0xc (+0xa8 its end), then the particle pool of s16 × 0x100 (+0xa0 / +0xa4),
        // the draw packets after it (+0x54 / +0x58), +0xb0 s16 << 8, +0x28 / +0x2c 0x1f00000; the overlay's
        // environment hook (+0x60).
        0x21 => match word & 0xf000 {
            0 => {
                let p = m.u32(obj + 0xbc);
                if p != 0 {
                    let heap = m.u32(ctx + frame::HEADER + 0xa8);
                    op_free(m, heap, p);
                    m.set_u32(obj + 0xbc, 0);
                }
                pc + 2
            }
            0x1000 => {
                let head = ctx + frame::HEADER;
                let a = (s16(m, pc, 2) * 0x100) as u32;
                let b = (s16(m, pc, 4) * 0x100) as u32;
                let c = (s16(m, pc, 6) << 8) as u32;
                let base = m.u32(head + 0xc);
                let end = op_heap(m, base, a);
                m.set_u32(head + 0xa8, end);
                let pool = base.wrapping_add(a);
                m.set_u32(head + 0xa0, pool);
                m.set_u32(head + 0xac, a);
                m.set_u32(head + 0xa4, b);
                m.set_u32(head + 0x54, pool.wrapping_add(b));
                m.set_u32(head + 0x58, pool.wrapping_add(b));
                m.set_u32(head + 0xb0, c);
                m.set_u32(head + 0x28, 0x1f0_0000);
                m.set_u32(head + 0x2c, 0x1f0_0000);
                hooks.init_env(m, head);
                pc + 8
            }
            _ => pc,
        },
        // opu_tc_load (27): the file's textures and palettes: 0 / 4 cued (u16, or u16 .. s16), 3 wait for the cue,
        // 5 loaded at once, 6 the overlay pages cleared; 1 / 2 the monster texture swaps. Bit 11 the mask 8, else
        // 0x80000000.
        0x27 => {
            let file = m.u32(ctx + frame::HEADER + header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
            let mask = if word & 0x800 != 0 { 8 } else { 0x8000_0000 };
            let first = m.u16(pc + 2);
            match word & 0xf000 {
                0 => {
                    tex_cue(machine, m, file, first, first as i16, mask);
                    pc + 4
                }
                0x4000 => {
                    tex_cue(machine, m, file, first, m.u16(pc + 4) as i16, mask);
                    pc + 6
                }
                0x3000 => {
                    if machine.tex_busy(mask) {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    }
                    pc + 2
                }
                0x5000 => {
                    log::trace!(
                        "ET: texture and palette {first} loaded at once (op_oef2_texture_load): the renderer's"
                    );
                    pc + 4
                }
                0x6000 => {
                    log::trace!(
                        "ET: the overlay texture pages of mask {mask:#x} cleared (7e4e40): the renderer's"
                    );
                    pc + 2
                }
                0x1000 => {
                    // One of two texture places taken for a body's own ET data.
                    if let Some(k) = machine.monster_files.iter().position(|&f| f == file) {
                        if machine.monster_places[k] == 0 {
                            let taken = machine.monster_places.iter().fold(0, |a, b| a | b);
                            let first = [15u8, 1, 3, 7].get(usize::from(first)).copied().unwrap_or(0);
                            match [first, first << 1].into_iter().find(|b| taken & b == 0) {
                                Some(b) => machine.monster_places[k] = b,
                                None => log::error!("ET: no texture place left for a body's own textures"),
                            }
                        }
                    } else {
                        log::error!("ET: texture place asked for by no body's data (debug_exit_trace)");
                    }
                    pc + 4
                }
                0x2000 => {
                    // Its texture and palette moved there (their records only: the remaster finds a body's
                    // textures by the pages its shapes name).
                    if let Some(k) = machine.monster_files.iter().position(|&f| f == file) {
                        let place = machine.monster_places[k];
                        if place & 0x80 == 0 && place != 0 {
                            let i = if place & 1 != 0 { 0 } else { 2u32 };
                            let t = oef2_at(m, file, 2, u32::from(first));
                            let c = oef2_at(m, file, 3, u32::from(first));
                            if t != 0 && m.u8(t + 0x1f) == 0 {
                                let page = (i + 0xfd) * 0x40;
                                let v = m.u32(t);
                                m.set_u32(t, v & 0xffff_c000 | ((page & 0x3fff) + (v & 0xfc)));
                                m.set_u8(t + 0x1f, 1);
                                if c != 0 {
                                    let v = m.u16(c);
                                    m.set_u16(c, ((i * 8 + 0x3fc0) & 0x3fff) as u16 + (v & 0x3c));
                                    m.set_u8(c + 0xf, 1);
                                }
                            }
                        }
                    }
                    pc + 4
                }
                _ => pc,
            }
        }
        // ff (801d00): the object's matrix (+0xc0): a scale (1, or s16 / 256 each), turned by its angles (+0x30, 4096
        // a turn) in the order word >> 12 & 7 (also +0x19), moved by its scaled place, then under the view (bit 11
        // clear) or alone; bit 9 the root global matrix and the 3 × 3 product.
        0xff => {
            let mut local = IDENTITY;
            let next = if word & 0x400 == 0 {
                pc + 2
            } else {
                local[0] = s16(m, pc, 2) as f32 * 0.003_906_25;
                local[5] = s16(m, pc, 4) as f32 * 0.003_906_25;
                local[10] = s16(m, pc, 6) as f32 * 0.003_906_25;
                pc + 8
            };
            let order = u32::from(word >> 12) & 7;
            m.set_u8(obj + 0x19, order as u8);
            let angle = |k: u32| m.f32(obj + 0x30 + k * 4);
            let (x, y, z) = (angle(0), angle(1), angle(2));
            let steps: &[(u8, f32)] = match order {
                0 => &[(b'z', z), (b'y', y), (b'x', x)],
                1 => &[(b'z', z), (b'x', x), (b'y', y)],
                2 => &[(b'y', y), (b'z', z), (b'x', x)],
                3 => &[(b'y', y), (b'x', x), (b'z', z)],
                4 => &[(b'x', x), (b'z', z), (b'y', y)],
                5 => &[(b'x', x), (b'y', y), (b'z', z)],
                _ => &[],
            };
            for &(axis, a) in steps {
                local = turn(&local, axis, a);
            }
            if order < 6 {
                for k in 0..3 {
                    local[12 + k] += m.f32(obj + 0x90 + k as u32 * 4);
                }
            }
            let mut view = IDENTITY;
            for (k, v) in view.iter_mut().enumerate() {
                *v = m.f32(ctx + frame::VIEW + k as u32 * 4);
            }
            let out = match (word & 0x800 != 0, word & 0x200 != 0) {
                (false, false) => mul(&view, &local),
                (true, false) => local,
                (false, true) => {
                    // Only the translation through the view (7e79a0).
                    let t = point_through(&view, [local[12], local[13], local[14]]);
                    local[12..16].copy_from_slice(&t);
                    local
                }
                (true, true) => {
                    // op_mul_m33 under the view, the translation kept; it also into +0xf0.
                    for k in 0..4u32 {
                        m.set_f32(obj + 0xf0 + k * 4, local[12 + k as usize]);
                    }
                    mul_m33(&view, &local)
                }
            };
            for (k, v) in out.iter().enumerate() {
                m.set_f32(obj + 0xc0 + k as u32 * 4, *v);
            }
            next
        }
        // opu_se (2b): the file's sounds (OEF2 kind 6; the mask 0x10000 << the file slot, or 8 with bit 11): 0 on,
        // 1 the banks cued, 2 freed, 3 wait for the loading, 4 one at the object's place, 5 moved there, 6 a stream,
        // 7 / 8 the body's footsteps on / off, 9 / a every body's, b a fade, c the music faded out.
        0x2b => {
            let slot_f = u32::from(m.u8(obj + object::FILE));
            let file = m.u32(ctx + frame::HEADER + header::FILES + slot_f * 4);
            let mask = if word & 0x800 == 0 { 0x10000u32.wrapping_shl(slot_f) } else { 8 };
            let rec = |m: &Space| EffectSound::of(m, oef2_get(m, file, 6, u32::from(m.u16(pc + 2))));
            let place = [m.f32(obj + 0x90), m.f32(obj + 0x94), m.f32(obj + 0x98), m.f32(obj + 0x9c)];
            let Some(a) = api.as_deref_mut() else {
                log::error!("GAP: ET opcode 2b outside the battle (the field's sounds) is not ported");
                return Some(pc + 2);
            };
            match word & 0xf000 {
                0 => {
                    a.sound_on(rec(m), 0x40, 0x100);
                    pc + 4
                }
                0x1000 => {
                    log::trace!("ET: opu_texture_load(file, 0, 1000, {mask:#x}): the sound banks cued");
                    a.sounds_cue(&EffectSound::sequences(m, file, 0, 1000), mask);
                    pc + 2
                }
                0x2000 => {
                    a.sounds_free(mask);
                    pc + 2
                }
                0x3000 => {
                    if a.sounds_loading() {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    }
                    pc + 2
                }
                0x4000 => {
                    a.sound_play(rec(m), place, 0x100);
                    pc + 6
                }
                0x5000 => {
                    a.sound_move(rec(m), place, 0x100);
                    pc + 6
                }
                0x6000 => {
                    a.sound_stream(rec(m), s16(m, pc, 4));
                    pc + 6
                }
                0x7000 | 0x8000 => {
                    a.set_footsteps(m.u8(obj + object::TARGET), u8::from(word & 0xf000 == 0x7000));
                    pc + 2
                }
                0x9000 | 0xa000 => {
                    for slot in 0..0x20u8 {
                        if a.chr_handle(slot) != 0 {
                            a.set_footsteps(slot, u8::from(word & 0xf000 == 0x9000));
                        }
                    }
                    pc + 2
                }
                0xb000 => {
                    a.sound_fade(rec(m), s16(m, pc, 4));
                    pc + 6
                }
                0xc000 => {
                    a.music_fade(s16(m, pc, 2));
                    pc + 4
                }
                _ => pc,
            }
        }
        // MsGetChrPos (5f): the object's place (+0x40, × 16; +0x90 its sixteenth) from its body: 0 its place, 1 its
        // root bone's x / z at its place's height less half its height (battle, not raised), 2 / 5 the centre of
        // the bind's targets (5: those chosen), 3 its battle place, 4 its place, raised by half its height when
        // raised (not slot 0), 6 / 7 its option point 0x10 / 0x11, 8 the centre of the battle's list 0x10.
        0x5f => {
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let battle = m.u8(ctx + frame::IN_BATTLE) != 0;
            let place = |a: &Option<&mut (dyn EffectApi + '_)>, h: u32| -> [f32; 4] {
                match (a, h) {
                    (Some(a), h) if h != 0 => {
                        let p = a.chr_position(h);
                        [p[0], p[1], p[2], 0.0]
                    }
                    _ => [0.0; 4],
                }
            };
            let height = |a: &Option<&mut (dyn EffectApi + '_)>| -> f32 {
                if !battle {
                    log::error!("GAP: ET a field body's height (MsGetChrHeight) is not ported");
                    return 0.0;
                }
                a.as_deref().map_or(0.0, |a| a.chr_height(slot))
            };
            let raised = |a: &Option<&mut (dyn EffectApi + '_)>| {
                battle && a.as_deref().is_some_and(|a| a.height_mode(slot) != 0 || a.formation_special())
            };
            let centre = |a: &Option<&mut (dyn EffectApi + '_)>, slots: &[u8]| -> [f32; 4] {
                let (mut x, mut y, mut z, mut n) = (0.0f32, 0.0f32, 0.0f32, 0);
                for &t in slots {
                    let p = place(a, machine.chr(t, a));
                    n += 1;
                    x += p[0];
                    y += p[1];
                    z += p[2];
                }
                let f = n as f32;
                [x / f, y / f, z / f, 0.0]
            };
            let mut p = [0.0f32; 4];
            let mut scale = true;
            match word & 0xf000 {
                0 => p = place(api, handle),
                0x1000 => {
                    let h = height(api);
                    p = place(api, handle);
                    if battle && !raised(api) {
                        p[1] -= (f64::from(h) * 0.5) as f32;
                    }
                    let bone = api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, 3));
                    p[0] = bone[0];
                    p[2] = bone[2];
                    for k in 0..3 {
                        m.set_f32(obj + 0x40 + k * 4, p[k as usize] * 16.0);
                    }
                    scale = false;
                }
                0x2000 | 0x5000 => {
                    let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
                    let chosen = word & 0xf000 == 0x5000;
                    let slots: Vec<u8> = b.targets[..usize::from(b.count).min(8)]
                        .iter()
                        .copied()
                        .filter(|&t| !chosen || api.as_deref().is_some_and(|a| a.chosen(t)))
                        .collect();
                    p = centre(api, &slots);
                }
                0x3000 => p = api.as_deref().map_or([0.0; 4], |a| a.home_place(slot)),
                0x4000 => {
                    p = place(api, handle);
                    let h = height(api);
                    // 800b40 is handed the slot where the battle flag goes: slot 0 is never raised.
                    if slot != 0
                        && api.as_deref().is_some_and(|a| a.height_mode(slot) != 0 || a.formation_special())
                    {
                        p[1] += (f64::from(h) * 0.5) as f32;
                    }
                }
                0x6000 | 0x7000 => {
                    let point = if word & 0x1000 != 0 { 0x11 } else { 0x10 };
                    p = api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, point));
                }
                0x8000 => {
                    let list = api.as_deref().map_or(Vec::new(), |a| a.battle_list(0x10));
                    p = centre(api, &list);
                }
                _ => scale = false,
            }
            if scale {
                for k in 0..3 {
                    m.set_f32(obj + 0x40 + k * 4, p[k as usize] * 16.0);
                }
            }
            for k in 0..3 {
                let v = m.f32(obj + 0x40 + k * 4);
                m.set_f32(obj + 0x90 + k * 4, v * 0.0625);
            }
            pc + 2
        }
        // 0a..0f (818410) / d6..db (819fd0) / e0 (818a30): a vector field of the object (+0x30, +0x40, .., +0x80 by
        // the opcode; e0 by the word's bits 9..11) set or added from s16 operands × the table's scale / 4096, one per
        // bit 12..15 set; bit 9 (not e0) goes on into the object's kind.
        0x0a..=0x0f | 0xd6..=0xdb | 0xe0 => {
            let (index, add, table) = match op {
                0x0a..=0x0f => (u32::from(op - 0x0a), false, &SET_SCALES),
                0xe0 => ((u32::from(word) >> 9) & 7, false, &E0_SCALES),
                _ => (u32::from(op - 0xd6), true, &SET_SCALES),
            };
            let field = obj + u32::from(VECTOR_FIELDS[index as usize]);
            let scale = table[index as usize];
            let mut vals: [f32; 4] = std::array::from_fn(|k| {
                (scale[k].wrapping_mul(s16(m, pc, 2 + 2 * k as u32)) as f32) * 0.000_244_140_62
            });
            let mut at = pc + 2;
            for k in 0..4u32 {
                if word & (0x1000 << k) != 0 {
                    let v = if add { m.f32(field + k * 4) + vals[0] } else { vals[0] };
                    m.set_f32(field + k * 4, v);
                    vals.rotate_left(1);
                    at += 2;
                }
            }
            if op != 0xe0 && word & 0x200 != 0 {
                return kind_step(machine, m, ctx, obj, at);
            }
            at
        }
        // 12..17 (81a4a0): a vector field added to by random amounts: four vector-unit draws in (−1, 1) × s16 × the
        // scale / 4096, one per bit 12..15 (bit 11: the first draw's amount on every axis set); bit 9 goes on into
        // the object's kind.
        0x12..=0x17 => {
            let index = usize::from(op - 0x12);
            let field = obj + u32::from(VECTOR_FIELDS[index]);
            let scale = SET_SCALES[index];
            let vu = hooks.vu();
            let mut l = if vu.on {
                let s = vu.seed;
                f32::from_bits(((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1)
            } else {
                1.0
            };
            vu.on = true;
            let mut draws = [0f32; 4];
            for (k, d) in draws.iter_mut().enumerate() {
                *d = l * 2.0 - 3.0;
                let next = (f64::from(l) - VU_STEP) as f32;
                if k < 3 {
                    let s = next.to_bits();
                    l = f32::from_bits(((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1);
                } else {
                    vu.seed = next.to_bits();
                }
            }
            let amounts: [f32; 4] = std::array::from_fn(|k| {
                let a = i32::from(scale[k] as i16).wrapping_mul(s16(m, pc, 2 + 2 * k as u32));
                (f64::from(draws[k]) * f64::from(a as f32) * 0.000_244_140_62) as f32
            });
            let base: [f32; 4] = std::array::from_fn(|k| m.f32(field + k as u32 * 4));
            let mut queue = amounts;
            let mut at = pc + 2;
            let mut adds = [0f32; 4];
            if word & 0x1000 != 0 {
                adds[0] = queue[0];
                queue.rotate_left(1);
                at = pc + 4;
            }
            for (k, bit) in [(1, 0x2000), (2, 0x4000)] {
                if word & bit != 0 {
                    adds[k] = queue[0];
                    queue.rotate_left(1);
                    at += 2;
                }
            }
            if word & 0x8000 != 0 {
                adds[3] = queue[0];
                at += 2;
            }
            if word & 0x800 == 0 {
                for k in 0..4 {
                    m.set_f32(field + k as u32 * 4, base[k] + adds[k]);
                }
            } else {
                log::error!("GAP: ET opcode {op:#x} with bit 11 (one draw on every axis) is not ported");
            }
            if word & 0x200 != 0 {
                return kind_step(machine, m, ctx, obj, at);
            }
            at
        }
        // opu_r_en (72): angles from the body's facing (its turn, 2048 / π, as 0x400 − that, 4096 a turn): 0 the
        // object's turn (0, a, 0), 1 its +0x48, 2 its +0x34, 3 the caster turned to the body (795eb0), 4 the angle
        // (and bit 11 the distance) to the centre of the bind's targets into the fields at u8 / u8, 5 the angle
        // into the field at u16, 6 the record's battle facing likewise.
        0x72 => {
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            if handle != 0
                && let Some(a) = api.as_deref()
            {
                m.set_f32(ctx, ch_get_rot(a.chr_facing(handle)));
            }
            let angle = |f: f32| -> f32 {
                let v = (f64::from(f) * 2048.0 / 3.141_592_025_756_836) as f32;
                ((0x400 - ftol(v)) & 0xfff) as f32
            };
            let r = angle(m.f32(ctx));
            match word & 0xf000 {
                0 => {
                    m.set_f32(obj + 0x30, 0.0);
                    m.set_f32(obj + 0x34, r);
                    m.set_f32(obj + 0x38, 0.0);
                    pc + 2
                }
                0x1000 => {
                    m.set_f32(obj + 0x48, r);
                    pc + 2
                }
                0x2000 => {
                    m.set_f32(obj + 0x34, r);
                    pc + 2
                }
                0x3000 => {
                    let caster = machine.binds[usize::from(m.u16(obj + object::BIND))].caster;
                    if let Some(a) = api.as_deref_mut() {
                        a.turn(caster, 2, 0, slot, 0, 0);
                    }
                    pc + 2
                }
                0x4000 => {
                    let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
                    let mut c = [0f32; 3];
                    let n = usize::from(b.count).min(8);
                    for &t in &b.targets[..n] {
                        let h = machine.chr(t, api);
                        let p = match api.as_deref() {
                            Some(a) if h != 0 => a.chr_position(h),
                            _ => [0.0; 3],
                        };
                        for k in 0..3 {
                            c[k] += p[k];
                        }
                    }
                    let f = n as f32;
                    let (cx, cz) = (c[0] / f, c[2] / f);
                    let (d, len) = deg_get(m.f32(obj + 0x90), m.f32(obj + 0x98), cx, cz);
                    m.set_f32(obj + u32::from(m.u8(pc + 2)), d);
                    if word & 0x800 != 0 {
                        m.set_f32(obj + u32::from(m.u8(pc + 3)), len);
                    }
                    pc + 4
                }
                0x5000 => {
                    m.set_f32(obj + u32::from(m.u16(pc + 2)), r);
                    pc + 4
                }
                0x6000 => {
                    let f = api.as_deref().map_or(0.0, |a| a.battle_facing(slot));
                    m.set_f32(obj + u32::from(m.u16(pc + 2)), angle(f));
                    pc + 4
                }
                _ => pc,
            }
        }
        // ope_anmm (8f): 0 the object a ring of u16 after-image entries (kind 9: the op heap's block at +0xbc and
        // +0xa8, 0x50 each after a 0x20 head of its count, next, +0xc4, +0xc6, +0xc8), drawn; 1 / 2 (this object
        // or object u16) a new entry: its script at pc + s16, the object's index, its velocities and the place (bit
        // 15: the scaled place × 16).
        0x8f => {
            let head = ctx + frame::HEADER;
            match word & 0x7000 {
                0 => {
                    m.set_u8(obj + 0xbb, 9);
                    let n = m.u16(pc + 2);
                    let heap = m.u32(head + 0xa8);
                    let rec = op_malloc(m, heap, u32::from(n) * 0x50 + 0x70);
                    m.set_u32(obj + 0xbc, rec);
                    m.set_u16(rec, n);
                    m.set_u16(rec + 2, 0);
                    let (a, b, c) = (m.u16(obj + 0xc4), m.u16(obj + 0xc6), m.u32(obj + 0xc8));
                    m.set_u16(rec + 4, a);
                    m.set_u16(rec + 6, b);
                    m.set_u32(rec + 8, c);
                    m.set_u32(obj + 0xa8, rec);
                    for k in 0..u32::from(n) {
                        m.set_u32(rec + 0x20 + k * 0x50, 0);
                    }
                    draw_on(m, head, m.u16(ctx + frame::OBJECT_INDEX));
                    pc + 4
                }
                0x1000 | 0x2000 => {
                    let (target, len) = if word & 0x7000 == 0x1000 {
                        (obj, 4)
                    } else {
                        (no_get(machine, m, head, obj, m.u16(pc + 4)), 6)
                    };
                    if m.u16(ctx + 0x212) != 0 {
                        return Some(pc + len);
                    }
                    if m.u8(target + 0xbb) != 9 {
                        log::error!("ET: anmm should never be NULL in original PS2 version.");
                        return Some(pc + len);
                    }
                    let rec = m.u32(target + 0xa8);
                    let n = m.u16(rec);
                    let next = m.u16(rec + 2);
                    let i = u32::from(next % n);
                    m.set_u16(rec + 2, next.wrapping_add(1));
                    let e = rec + 0x20 + i * 0x50;
                    m.set_u32(e, rel(pc, s16(m, pc, 2)));
                    m.set_u32(e + 4, 0);
                    m.set_u32(e + 8, 0);
                    m.set_u32(e + 0xc, 0);
                    m.set_u8(e + 9, 1);
                    for k in 0..4 {
                        m.set_u32(e + 0x4c + k * 4, 0);
                    }
                    let index = (obj.wrapping_sub(m.u32(head + header::OBJECTS)) as i32 / 0x100) as u16;
                    m.set_u16(e + 0x4c, index);
                    for k in 0..4 {
                        let v = m.u32(obj + 0x60 + k * 4);
                        m.set_u32(e + 0x20 + k * 4, v);
                        let v = m.u32(obj + 0x80 + k * 4);
                        m.set_u32(e + 0x30 + k * 4, v);
                    }
                    if word & 0x8000 == 0 {
                        for k in 0..4 {
                            let v = m.u32(obj + 0x40 + k * 4);
                            m.set_u32(e + 0x10 + k * 4, v);
                        }
                    } else {
                        for k in 0..3 {
                            let v = m.f32(obj + 0x90 + k * 4);
                            m.set_f32(e + 0x10 + k * 4, v * 16.0);
                        }
                    }
                    m.set_u32(e + 0x3c, 0);
                    pc + len
                }
                _ => pc,
            }
        }
        // opu_jump_etc (a1): jumps by the battle: 0 a random index of 0x100 below s16 (else jump s16), 1 / 2 the
        // effect number is s16, 3 / 4 the body's record +0x41e (or out) / +0x41f, 5 DAT 018ded30 / 6 the battle's
        // label against the u32 (bit 11 not), 7 / 8 the body's ET status, 9 the body away from its place (bit 11
        // not), a the debug switch's, b the body's step under 0.4 / within 0.4..1.2 / at 1.2 or more, c its point 1
        // at or over the water, d the part mask (bit 11 not), e the body is the caster, f the debug switch off.
        0xa1 => {
            let slot = m.u8(obj + object::TARGET);
            let battle = m.u8(ctx + frame::IN_BATTLE) != 0;
            let rec = |at: usize| api.as_deref().map_or(0, |a| a.record_u8(slot, at));
            let jump = |m: &Space, at: u32| rel(pc, s16(m, pc, at));
            match word & 0xf000 {
                0 => {
                    let r = en_index(hooks.vu(), 0x100);
                    if s16(m, pc, 2) <= r { pc + 6 } else { jump(m, 4) }
                }
                0x1000 | 0x2000 => {
                    let v = api.as_deref().map_or(0, |a| a.effect_number()) as i32;
                    if v == s16(m, pc, 2) { jump(m, 4) } else { pc + 6 }
                }
                0x3000 => {
                    if battle && (rec(0x41e) != 0 || rec(0xdce) != 0) {
                        jump(m, 2)
                    } else {
                        pc + 4
                    }
                }
                0x4000 => {
                    if battle && rec(0x41f) != 0 {
                        jump(m, 2)
                    } else {
                        pc + 4
                    }
                }
                0x5000 | 0x6000 => {
                    let v = if word & 0xf000 == 0x5000 {
                        api.as_deref().map_or(0, |a| a.map_package_number())
                    } else if battle {
                        api.as_deref().map_or(0, |a| a.battle_label())
                    } else {
                        0
                    };
                    let x = m.u32(pc + 2);
                    let same = v == x;
                    if same == (word & 0x800 != 0) { pc + 8 } else { jump(m, 6) }
                }
                0x7000 | 0x8000 => {
                    let h = machine.chr(slot, api);
                    let id = match usize::try_from(machine.status.find(h)) {
                        Ok(i) => machine.status.id(i) as i32,
                        Err(_) => {
                            log::error!(
                                "ET: opcode a1 {:x} on a body with no status entry reads before the table",
                                word >> 12
                            );
                            0
                        }
                    };
                    if (id == s16(m, pc, 2)) == (word & 0xf000 == 0x7000) { jump(m, 4) } else { pc + 6 }
                }
                0x9000 => {
                    let away = rec(0x508) != 0;
                    if away == (word & 0x800 != 0) { jump(m, 2) } else { pc + 4 }
                }
                0xa000 => pc + 2,
                0xb000 => {
                    // 834000: the body's step (its previous place less its place); its length plus the vector
                    // unit's vf00.x (0).
                    let h = machine.chr(slot, api);
                    let step = api.as_deref().map_or([0.0; 3], |a| a.chr_step(h));
                    let (y2, z2) = (step[1] * step[1], step[2] * step[2]);
                    let sq = (f64::from(z2) + f64::from(y2) + f64::from(step[0]) * f64::from(step[0])) as f32;
                    let len = (f64::from(sq).sqrt() as f32) + 0.0;
                    m.set_f32(ctx + 0x10, len);
                    match word & 0xf00 {
                        0 => {
                            if len < 0.4 {
                                jump(m, 2)
                            } else {
                                pc + 4
                            }
                        }
                        0x200 => {
                            if (0.4..1.2).contains(&len) {
                                jump(m, 2)
                            } else {
                                pc + 4
                            }
                        }
                        0x400 => {
                            if len >= 1.2 {
                                jump(m, 2)
                            } else {
                                pc + 4
                            }
                        }
                        _ => pc,
                    }
                }
                0xc000 => {
                    let h = machine.chr(slot, api);
                    let (water, y) =
                        api.as_deref().map_or((0.0, 0.0), |a| (a.water_height(), a.chr_point(h, 1)[1]));
                    if water <= y { jump(m, 2) } else { pc + 4 }
                }
                0xd000 => {
                    let masked = m.u8(obj + 0xb3) & machine.part_masks[usize::from(slot)] != 0;
                    if masked == (word & 0x800 == 0) { jump(m, 2) } else { pc + 4 }
                }
                0xe000 => {
                    let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
                    if b.caster == slot { jump(m, 2) } else { pc + 4 }
                }
                0xf000 => {
                    if machine.debug == (word & 0x800 == 0) {
                        jump(m, 2)
                    } else {
                        pc + 4
                    }
                }
                _ => pc,
            }
        }
        // opu_jump_etc2 (a2): 0 the body raised (bit 11 not), 1 the bind's next hit on the body is result 1, 2 the
        // body is a party slot (under 8), 3 / 4 / 6 the bodies' ET status, 5 the memory free.
        0xa2 => {
            let slot = m.u8(obj + object::TARGET);
            let jump = |m: &Space| rel(pc, s16(m, pc, 2));
            match word & 0xf000 {
                0 => {
                    let raised = api.as_deref().is_some_and(|a| a.height_mode(slot) != 0);
                    if raised == (word & 0x800 == 0) { jump(m) } else { pc + 4 }
                }
                0x1000 => {
                    let id = machine.binds[usize::from(m.u16(obj + object::BIND))].id as u8;
                    let (code, left) = api.as_deref().map_or((0, 0), |a| a.damage_result(id, slot));
                    m.set_u32(ctx, left);
                    if code == 1 { jump(m) } else { pc + 4 }
                }
                0x2000 => {
                    if slot < 8 {
                        jump(m)
                    } else {
                        pc + 4
                    }
                }
                0x3000 => {
                    let h = machine.chr(slot, api);
                    let (attached, mode) =
                        api.as_deref().map_or((0, 0), |a| (a.chr_u8(h, 0x180), a.chr_u8(h, 0x185)));
                    if attached == 0
                        && let Ok(i) = usize::try_from(machine.status.find(h))
                    {
                        let stored = machine.status.u8(i, 0x16);
                        if mode != stored {
                            return Some(match mode {
                                2 => {
                                    machine.status.set_u8(i, 0x16, 2);
                                    if stored == 0 { rel(pc, s16(m, pc, 2)) } else { pc }
                                }
                                0 => {
                                    machine.status.set_u8(i, 0x16, 0);
                                    if stored == 2 { rel(pc, s16(m, pc, 4)) } else { pc }
                                }
                                _ => {
                                    machine.status.set_u8(i, 0x16, 0);
                                    pc + 6
                                }
                            });
                        }
                    }
                    pc + 6
                }
                0x4000 => {
                    let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
                    let hit = b.targets[..usize::from(b.count).min(8)].iter().any(|&t| {
                        let h = machine.chr(t, api);
                        usize::try_from(machine.status.find(h))
                            .is_ok_and(|i| matches!(machine.status.id(i), 0x10b2..=0x10b4 | 0x1121..=0x1123))
                    });
                    if hit { jump(m) } else { pc + 4 }
                }
                0x6000 => {
                    let h = machine.chr(slot, api);
                    let stone = usize::try_from(machine.status.find(h))
                        .is_ok_and(|i| machine.status.u8(i, 0x17) & 1 != 0);
                    if stone { jump(m) } else { pc + 4 }
                }
                0x5000 => {
                    log::error!(
                        "GAP: ET opcode a2 5: the heaps' largest free blocks (83bff0) are not modelled: taken as ample"
                    );
                    pc + 4
                }
                _ => pc,
            }
        }
        // opu_v_en_bone (98 / 99): the object's place (+0x40, its sixteenth at +0x90) from the body's bones,
        // elements and option points by word >> 12 (99: the vertex forms). The battle's bodies keep no element or
        // bone matrices yet: those modes are loud gaps that keep the operands and the random draws.
        0x98 | 0x99 => {
            let vertex = word & 1 != 0;
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let operand = m.u16(pc + 2);
            let bone_gap = |what: &str| {
                log::error!(
                    "GAP: ET opcode {op:#x} {:x}: {what} of the battle's bodies are not computed",
                    word >> 12
                )
            };
            let set_place = |m: &mut Space, p: [f32; 3]| {
                for k in 0..3 {
                    m.set_f32(obj + 0x40 + k * 4, p[k as usize] * 16.0);
                }
            };
            let point = |a: &Option<&mut (dyn EffectApi + '_)>, n: u32| -> Option<[f32; 3]> {
                let a = a.as_deref()?;
                if n & 0x8000 != 0 {
                    let p = a.chr_point(handle, n & 0x7fff);
                    Some([p[0], p[1], p[2]])
                } else {
                    a.element_place(handle, n)
                }
            };
            let next = match word >> 12 {
                0 | 10 => {
                    let n = if word >> 12 == 10 {
                        (ftol(m.f32(rel(obj, i32::from(operand as i16)))) & 0xffff) as u32
                    } else {
                        u32::from(operand)
                    };
                    if vertex || word >> 12 == 10 {
                        match point(api, n) {
                            Some(p) => set_place(m, p),
                            None => bone_gap("the element places"),
                        }
                    } else {
                        // The element's base matrix into the frame; the place its translation × 0.016.
                        match api.as_deref().and_then(|a| a.element_base(handle, n)) {
                            Some(b) => {
                                put_mat(m, ctx, &b);
                                xyz_scale(m, obj + 0x40, ctx + 0x30, 0.016);
                            }
                            None => bone_gap("the element base matrices (Ch_ElemGetBaseMatrix)"),
                        }
                    }
                    pc + 4
                }
                2 => {
                    if vertex {
                        let p = api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, u32::from(operand)));
                        set_place(m, [p[0], p[1], p[2]]);
                    }
                    pc + 4
                }
                1 | 4 | 5 => {
                    // The bone (4: its number the object's float at +0x30 + 4·operand) and a point on it (1 / 4:
                    // the object's +0x30, 5: the next three s16) scaled by 10 / the body's size; the place the
                    // point through the frame's matrix (vertex: the root's times the bone's) × 0.016 (vertex: 16).
                    let sub = word >> 12;
                    let bone = if sub == 4 {
                        (ftol(m.f32(obj + 0x30 + u32::from(operand) * 4)) & 0xffff) as u32
                    } else {
                        u32::from(operand)
                    };
                    let a = api.as_deref();
                    let scale = a.map_or(1.0, |a| a.data_scale(handle));
                    let k = (10.0 / f64::from(scale)) as f32;
                    let ok = a.is_some_and(|a| a.chr_root(handle).is_some());
                    if !ok {
                        bone_gap("the bone matrices (no body, or none batched yet)");
                    } else {
                        let a = a.unwrap();
                        let v = if sub == 5 {
                            for i in 0..3 {
                                m.set_f32(ctx + 0xc0 + i * 4, s16(m, pc, 4 + i * 2) as f32);
                            }
                            xyz_scale(m, ctx + 0xc0, ctx + 0xc0, k);
                            ctx + 0xc0
                        } else {
                            ctx + 0x80
                        };
                        if vertex {
                            put_mat(m, ctx, &root_matrix(machine, m, ctx, a, handle));
                        }
                        bone_matrix(m, ctx + 0x40, a, handle, bone);
                        if vertex {
                            let r = mul(&get_mat(m, ctx), &get_mat(m, ctx + 0x40));
                            put_mat(m, ctx, &r);
                        }
                        if sub != 5 {
                            xyz_scale(m, ctx + 0x80, obj + 0x30, k);
                        }
                        apply_point(m, ctx + 0x40, ctx, v);
                        xyz_scale(m, obj + 0x40, ctx + 0x40, if vertex { 16.0 } else { 0.016 });
                    }
                    if sub == 5 { pc + 10 } else { pc + 4 }
                }
                8 => {
                    // A bone with a point turning about it (+0x40 the distance, +0x44 the height, +0x48 the turn),
                    // its axes in one of six orders; only the place's sixteenth is set.
                    let f = m.u8(obj + object::MOTION_FLAGS) | 4;
                    m.set_u8(obj + object::MOTION_FLAGS, f);
                    let Some(a) = api.as_deref().filter(|a| a.chr_root(handle).is_some()) else {
                        bone_gap("the bone matrices (no body, or none batched yet)");
                        return Some(pc + 6);
                    };
                    let turn = f64::from(ftol(m.f32(obj + 0x48)) & 0xfff) * std::f64::consts::TAU / 4096.0;
                    let (sin, cos) = (f64::from(turn.sin() as f32), f64::from(turn.cos() as f32));
                    let (far, high) = (f64::from(m.f32(obj + 0x40)), f64::from(m.f32(obj + 0x44)));
                    let at = [
                        (sin * far * 0.0625 / 0.001_000_000_047_497_451_3) as f32,
                        (high * 0.0625 / 0.001_000_000_047_497_451_3) as f32,
                        (cos * far * 0.0625 / 0.001_000_000_047_497_451_3) as f32,
                    ];
                    let orders = [
                        [0, 1, 2],
                        [1, 0, 2],
                        [1, 2, 0],
                        [0, 2, 1],
                        [2, 1, 0],
                        [2, 0, 1],
                        [1, 0, 0],
                        [2, 0, 0],
                    ];
                    let Some(order) = orders.get(usize::from(m.u16(pc + 4))) else {
                        log::error!("GAP: ET opcode {op:#x} 8: axis order {} past the table", m.u16(pc + 4));
                        return Some(pc + 6);
                    };
                    for (k, v) in order.iter().zip(at) {
                        m.set_f32(ctx + 0xc0 + k * 4, v);
                    }
                    let k = (10.0 / f64::from(a.data_scale(handle))) as f32;
                    put_mat(m, ctx, &root_matrix(machine, m, ctx, a, handle));
                    bone_matrix(m, ctx + 0x40, a, handle, u32::from(operand));
                    let r = mul(&get_mat(m, ctx), &get_mat(m, ctx + 0x40));
                    put_mat(m, ctx, &r);
                    xyz_scale(m, ctx + 0xc0, ctx + 0xc0, k);
                    apply_point(m, obj + 0x90, ctx, ctx + 0xc0);
                    return Some(pc + 6);
                }
                9 => {
                    // Between two bones of the slot's weapon, the object's float at the operand / 256 of the way.
                    let a = api.as_deref();
                    let weapon = a.map_or(0, |a| a.weapon_handle(slot, 0));
                    if weapon != 0 {
                        match a.filter(|a| a.chr_root(weapon).is_some()) {
                            Some(a) => {
                                let t = m.f32(rel(obj, i32::from(operand as i16))) * 0.003_906_25;
                                let root = root_matrix(machine, m, ctx, a, weapon);
                                put_mat(m, ctx, &root);
                                bone_matrix(m, ctx + 0x40, a, weapon, s16(m, pc, 4) as u32);
                                bone_matrix(m, ctx + 0x80, a, weapon, s16(m, pc, 6) as u32);
                                apply_point(m, ctx + 0xc0, ctx, ctx + 0x70);
                                apply_point(m, ctx + 0xd0, ctx, ctx + 0xb0);
                                for k in 0..4 {
                                    let (p, q) = (m.f32(ctx + 0xc0 + k * 4), m.f32(ctx + 0xd0 + k * 4));
                                    m.set_f32(obj + 0x40 + k * 4, (p + t * (q - p)) * 16.0);
                                }
                            }
                            None => bone_gap("the bone matrices (no body, or none batched yet)"),
                        }
                    }
                    pc + 8
                }
                3 => {
                    // A random element past the first four (opus_en_index), at most the last; vertex: its bone's
                    // translation through the root matrix as the place × 16.
                    let n = api.as_deref().map_or(0, |a| a.element_count(handle)) as i32 - 1;
                    let mut e = if n >= 4 { (en_index(hooks.vu(), n - 4) + 4) & 0xffff } else { n & 0xffff };
                    if e > n {
                        e = n & 0xffff;
                    }
                    if vertex {
                        match api.as_deref().filter(|a| a.chr_root(handle).is_some()) {
                            Some(a) => {
                                put_mat(m, ctx, &root_matrix(machine, m, ctx, a, handle));
                                bone_matrix(m, ctx + 0x40, a, handle, e as u32);
                                apply_point(m, ctx, ctx, ctx + 0x70);
                                xyz_scale(m, obj + 0x40, ctx, 16.0);
                            }
                            None => bone_gap("the bone matrices (no body, or none batched yet)"),
                        }
                    }
                    pc + 2
                }
                6 => {
                    // A random element between the operand and s16(pc+4) (at most the last; magic 0x12e on model
                    // 0x1153 draws again past 0x4b for some); vertex: its place × 16.
                    let a = api.as_deref();
                    let last = a.map_or(0, |a| a.element_count(handle)) as i32 - 1;
                    let hi = last.min(s16(m, pc, 4));
                    let lo = i32::from(operand as i16);
                    let r = en_index(hooks.vu(), hi - lo);
                    let mut e = (r + lo) & 0xffff;
                    let first = (r + lo) as u16;
                    if machine.magic == 0x12e
                        && a.is_some_and(|a| a.chr_model(handle) == 0x1153)
                        && ((3 < first && first < 0x15) || first.wrapping_sub(0x1a) < 0x2f)
                    {
                        e = (en_index(hooks.vu(), hi - 0x4b) + 0x4b) & 0xffff;
                    }
                    if last < e {
                        e = last & 0xffff;
                    }
                    if vertex {
                        match a.and_then(|a| a.element_place(handle, e as u32)) {
                            Some(p) => set_place(m, p),
                            None => bone_gap("the element places"),
                        }
                    }
                    pc + 6
                }
                7 => {
                    let list = rel(pc, i32::from(operand as i16));
                    let n = m.u16(list) as i16;
                    let mut k = en_index(hooks.vu(), i32::from(n)) as i16;
                    if n <= k {
                        k = n - 1;
                    }
                    if vertex {
                        let e = u32::from(m.u16(list + 2 + (k as i32 as u32) * 2));
                        match api.as_deref().and_then(|a| a.element_place(handle, e)) {
                            Some(p) => set_place(m, p),
                            None => bone_gap("the element places"),
                        }
                    }
                    pc + 4
                }
                _ => {
                    log::error!(
                        "GAP: ET opcode {op:#x} {:x}: the record's place (796ea0) is not ported",
                        word >> 12
                    );
                    let v = m.f32(obj + 0x44);
                    m.set_f32(obj + 0x44, v - 256.0);
                    pc
                }
            };
            for k in 0..3 {
                let v = m.f32(obj + 0x40 + k * 4);
                m.set_f32(obj + 0x90 + k * 4, v * 0.0625);
            }
            next
        }
        // MsSetBindEffectAll (52): the header's +0x3a count up (1, to 0xfa) / down (2) / over 9 (3, jump); 0xc the
        // object's +0xb3 0x7f; 0x13 / 0x14 the overlay's flags (DAT 011a006e); the rest the bodies' bind effects.
        0x52 => {
            let at = ctx + frame::HEADER + 0x3a;
            match m.u16(pc + 2) {
                1 => {
                    let v = m.u8(at).wrapping_add(1);
                    m.set_u8(at, if v > 0xf9 { 0xfa } else { v });
                    pc + 4
                }
                2 => {
                    let v = m.u8(at);
                    if v != 0 {
                        m.set_u8(at, v - 1);
                    }
                    pc + 4
                }
                3 => {
                    if m.u8(at) > 9 {
                        rel(pc, s16(m, pc, 4))
                    } else {
                        pc + 6
                    }
                }
                0xc => {
                    m.set_u8(obj + 0xb3, 0x7f);
                    pc + 4
                }
                0x13 | 0x14 => {
                    let bit = if m.u16(pc + 2) == 0x13 { 1 } else { 2 };
                    if machine.overlay_flags & bit != 0 { rel(pc, s16(m, pc, 4)) } else { pc + 6 }
                }
                4 => {
                    // ctx = (0, the turn's y, 0, 0); 7fca80 does nothing.
                    let y = m.u32(obj + 0x34);
                    for k in 0..4 {
                        m.set_u32(ctx + k * 4, 0);
                    }
                    m.set_u32(ctx + 4, y);
                    pc + 4
                }
                5 => {
                    let h = machine.chr(m.u8(obj + object::TARGET), api);
                    let v = m.u16(pc + 4);
                    if machine.inside_eternal {
                        machine.status_bind_flags_in(m, h, v, false);
                    } else {
                        machine.status_bind_flags(h, v, false);
                    }
                    pc + 6
                }
                k @ 6..=0xb => {
                    let h = machine.chr(m.u8(obj + object::TARGET), api);
                    match k {
                        6 => {
                            machine.status_mask(h, 4, 1, false);
                        }
                        7 => {
                            machine.status_mask(h, 4, 1, true);
                        }
                        8 => {
                            if machine.inside_eternal {
                                machine.bind_effects_off_of(h, Some((m, hooks)));
                            } else {
                                machine.bind_effects_off_of(h, None);
                            }
                        }
                        9 => {
                            if machine.inside_eternal {
                                machine.bind_effects_on_in(h, Some(m));
                            } else {
                                machine.bind_effects_on(h);
                            }
                        }
                        0xa => {
                            machine.status_keep(h, true);
                        }
                        _ => {
                            machine.status_keep(h, false);
                        }
                    }
                    pc + 4
                }
                0xd => {
                    let i = machine.weapon_index(m.u8(obj + object::TARGET));
                    let (loaded, glow) = match i {
                        Some(i) => (machine.weapon_files[i] != 0, machine.weapon_glow[i]),
                        // (The places before the two tables.)
                        None => (machine.weapon_slots != [0; 4], machine.weapon_counters[3] as i8),
                    };
                    if loaded && glow > 0x20 { rel(pc, s16(m, pc, 4)) } else { pc + 6 }
                }
                k @ 0xe..=0x12 => {
                    let bit: u16 = match k {
                        0xe => 0x100,
                        0xf => 0x200,
                        0x10 => 0x2000,
                        0x11 => 0x1000,
                        _ => 0x800,
                    };
                    let h = machine.chr(m.u8(obj + object::TARGET), api);
                    let attached = api.as_deref().map_or(0, |a| a.chr_u8(h, 0x180));
                    let i = machine.status.find(h);
                    match usize::try_from(i) {
                        Ok(i) if attached == 0 => {
                            if (bit | 0x4020) & (machine.status.flags(i) | machine.overlay_mode) != 0 {
                                rel(pc, s16(m, pc, 4))
                            } else {
                                pc + 6
                            }
                        }
                        _ => rel(pc, s16(m, pc, 4)),
                    }
                }
                _ => pc,
            }
        }
        // ope_anm (24 / 25): the object an OEF2 kind-4 shape (kind 1, +0xe0; +0xe4 its frames at +0x10, +0xe8 its
        // first frame, +0xec 0x0200ffff, +0xf0 0x200, +0xf2 0x100), +0xc0 0x480080, +0xa8 / +0xa9 the word's
        // bits 13 / 9, +0xaa the opcode's low bit, drawn.
        0x24 | 0x25 => {
            let file = m.u32(ctx + frame::HEADER + header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
            let shape = oef2_get(m, file, 4, u32::from(m.u16(pc + 2)));
            m.set_u8(obj + 0xbb, 1);
            m.set_u32(obj + 0xe0, shape);
            m.set_u32(obj + 0xc0, 0x48_0080);
            m.set_u32(obj + 0xc4, 0);
            m.set_u32(obj + 0xf2, 0x100);
            m.set_u8(obj + 0xa8, ((word as i16) >> 13) as u8 & 7);
            m.set_u8(obj + 0xa9, ((word as i16) >> 9) as u8 & 7);
            m.set_u8(obj + 0xaa, op - 0x24);
            draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
            m.set_u32(obj + 0xe4, shape + 0x10);
            m.set_u32(obj + 0xe8, rel(shape, s16(m, shape, 0x10)));
            m.set_u16(obj + 0xf0, 0x200);
            m.set_u32(obj + 0xec, 0x0200_ffff);
            pc + 4
        }
        // 29 (8088c0): 0 a texture loaded at once; 1 / 2 the bodies' shadow switch (7ff090); 4 a body's texture
        // from OEF2 kind 9; 5 its texture animation off.
        0x29 => match word & 0xf000 {
            0 => {
                log::trace!(
                    "ET: texture {} loaded at once (op_oef2_texture_load): the renderer's",
                    m.u16(pc + 2)
                );
                pc + 4
            }
            0x1000 | 0x2000 => {
                let on = word & 0xf000 == 0x1000;
                machine.shadow_switch_set(on);
                pc + 2
            }
            0x4000 => {
                // (The PS2 texture itself, kind 9 of the file, is copied over the body's: the remaster's own picture
                // of it, for the eight aeons Yu Yevon takes.)
                if let (0x276..=0x27d, Some(api)) = (machine.magic, api.as_deref_mut()) {
                    let h = machine.chr(m.u8(obj + object::TARGET), &Some(&mut *api));
                    // The two younger sisters' own pages in the last file.
                    let page = match (machine.magic, api.chr_model(h)) {
                        (0x27d, 0x10b3) => 2,
                        (0x27d, 0x10b4) => 3,
                        _ => 1,
                    };
                    api.replace_texture(h, machine.magic, page);
                }
                pc + 6
            }
            0x5000 => {
                let h = machine.chr(m.u8(obj + object::TARGET), api);
                if let Some(api) = api.as_deref_mut() {
                    api.texture_animation(h, false);
                }
                pc + 2
            }
            _ => pc,
        },
        // 36 (819c90): the scaled place between two objects by a field / 4096 (0: field +0x30 + 4·s16, objects u16,
        // u16; 1: objects u16, u16, the field at u8 and a height at u8 / 16).
        0x36 => {
            let head = ctx + frame::HEADER;
            let (a, b, t, up) = match word & 0xf000 {
                0 => {
                    let a = no_get(machine, m, head, obj, m.u16(pc + 4));
                    let b = no_get(machine, m, head, obj, m.u16(pc + 6));
                    (a, b, m.f32(rel(obj + 0x30, s16(m, pc, 2) * 4)), 0.0f32)
                }
                0x1000 => {
                    let a = no_get(machine, m, head, obj, m.u16(pc + 2));
                    let b = no_get(machine, m, head, obj, m.u16(pc + 4));
                    let t = m.f32(obj + u32::from(m.u8(pc + 6)));
                    let h = m.u8(pc + 7);
                    (a, b, t, if h == 0 { 0.0 } else { m.f32(obj + u32::from(h)) * 0.0625 })
                }
                _ => return Some(pc),
            };
            let k = f64::from(0.000_244_140_62f32) * f64::from(t);
            let from: [f32; 3] = std::array::from_fn(|i| m.f32(a + 0x90 + i as u32 * 4));
            let to: [f32; 3] = std::array::from_fn(|i| m.f32(b + 0x90 + i as u32 * 4));
            let d: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
            m.set_f32(obj + 0x90, (k * f64::from(d[0]) + f64::from(from[0])) as f32);
            m.set_f32(obj + 0x98, (k * f64::from(d[2]) + f64::from(from[2])) as f32);
            m.set_f32(obj + 0x94, (f64::from(up) + f64::from(from[1]) + k * f64::from(d[1])) as f32);
            pc + 8
        }
        // 37 (81afa0): fields cleared: 0 the turn and place, 1 the place's xyz, 2 the turn's xyz (each then the
        // kind's step), 4 the velocities and accelerations, 5 / 6 the second / first velocity and acceleration xyz.
        0x37 => {
            let zero = |m: &mut Space, at: &[u32]| {
                for &a in at {
                    m.set_u32(obj + a, 0);
                }
            };
            let step = match word & 0xf000 {
                0 => {
                    zero(m, &[0x30, 0x34, 0x38, 0x3c, 0x40, 0x44, 0x48, 0x4c]);
                    true
                }
                0x1000 => {
                    zero(m, &[0x40, 0x44, 0x48]);
                    true
                }
                0x2000 => {
                    zero(m, &[0x30, 0x34, 0x38]);
                    true
                }
                0x4000 => {
                    for k in 0..16 {
                        m.set_u32(obj + 0x50 + k * 4, 0);
                    }
                    false
                }
                0x5000 => {
                    zero(m, &[0x60, 0x64, 0x68, 0x80, 0x84, 0x88]);
                    false
                }
                0x6000 => {
                    zero(m, &[0x50, 0x54, 0x58, 0x70, 0x74, 0x78]);
                    false
                }
                _ => false,
            };
            if step {
                kind_step(machine, m, ctx, obj, pc);
            }
            pc + 2
        }
        // opu_motion_etc (41): 0 the body's motion speed (+0x750); 1 / 2 its effect motion ended (MsEffectEndMotion
        // 0, or by the table c48e28[u16]).
        0x41 => {
            let slot = m.u8(obj + object::TARGET);
            match word & 0xf000 {
                0 => {
                    let h = machine.chr(slot, api);
                    if let Some(a) = api.as_deref_mut() {
                        a.set_chr_motion_speed(h, m.u16(pc + 2));
                    }
                    pc + 4
                }
                0x1000 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.end_motion(slot, 0);
                    }
                    pc + 2
                }
                0x2000 => {
                    let how = END_MOTIONS.get(usize::from(m.u16(pc + 2))).copied().unwrap_or_else(|| {
                        log::error!("ET: opcode 41 2 reads past the end-motion table (c48e28)");
                        0
                    });
                    if let Some(a) = api.as_deref_mut() {
                        a.end_motion(slot, how);
                    }
                    pc + 4
                }
                _ => pc,
            }
        }
        // opu_mdmap (54): the map model drawn by the effect (908420 / a69300): the renderer's.
        0x54 => match word & 0xf000 {
            0 | 0x1000 => {
                log::trace!("ET: the map model draw (opu_mdmap) is the renderer's");
                pc + 2
            }
            _ => pc,
        },
        // opu_damage_motion (56): the damage motion 5 (0) / 6 (1) of the bind's first target, or (bit 11) the body.
        0x56 => {
            let motion = match word & 0xf000 {
                0 => 5,
                0x1000 => 6,
                _ => {
                    log::error!(
                        "ET: opcode 56 {:x}: the original passes the context's address as the motion",
                        word >> 12
                    );
                    ctx as i32
                }
            };
            let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
            let t = if word & 0x800 == 0 { b.targets[0] } else { m.u8(obj + object::TARGET) };
            if let Some(a) = api.as_deref_mut() {
                a.damage_motion(t, motion, 1);
            }
            pc + 2
        }
        // 5a (81b4d0): the object's kind (u8) and its two objects (+0xa0 / +0xa2); kinds 8 / 9 take their place from
        // the scaled place × 16, kind 11 its start (+0xa4, +0x44, +0x48) from the scaled place.
        0x5a => {
            let kind = m.u8(pc + 2);
            m.set_u8(obj + object::KIND, kind);
            let (a, b) = (m.u16(pc + 4), m.u16(pc + 6));
            m.set_u16(obj + 0xa0, a);
            m.set_u16(obj + 0xa2, b);
            if kind == 8 || kind == 9 {
                for k in 0..3 {
                    let v = m.f32(obj + 0x90 + k * 4);
                    m.set_f32(obj + 0x40 + k * 4, v * 16.0);
                }
            } else if kind == 0xb {
                let (x, y, z) = (m.u32(obj + 0x90), m.u32(obj + 0x94), m.u32(obj + 0x98));
                m.set_u32(obj + 0xa4, x);
                m.set_u32(obj + 0x44, y);
                m.set_u32(obj + 0x48, z);
            }
            pc + 8
        }
        // opu_rgba_en (38): the body's colours: 0 its colour (or with bit 11 / header +0xc0 1 its status colour)
        // from the place field × 255, 1 / 2 / 5 its brightness by s16 / a field / 128 (within 0..1.99), 3 the
        // status colour, 4 the object's colour (+0xc8) from the body's shade, 6 the background's. The bodies' colour
        // state is the renderer's and the status table is not ported: loud, the operands kept.
        0x38 => match word & 0xf000 {
            // 3 the status colour (+0x18), 0 (instance 0 without bit 11) the status shade (+0x10): the object's
            // colour cut to 0..255, whole, packed; then the body's shade effect from both (80aa00).
            0x3000 | 0
                if word & 0xf000 == 0x3000 || (word & 0x800 == 0 && m.u16(ctx + frame::HEADER) != 1) =>
            {
                let handle = machine.chr(m.u8(obj + object::TARGET), api);
                let rgba = colour_bytes(m, obj + 0x40);
                match usize::try_from(machine.status.find(handle)) {
                    Ok(i) => {
                        let at = if word & 0xf000 == 0x3000 { 0x18 } else { 0x10 };
                        machine.status.set_u32(i, at, u32::from_le_bytes(rgba));
                        let (c, c2) = (machine.status.u32(i, 0x10), machine.status.u32(i, 0x18));
                        let shade: [f32; 3] = std::array::from_fn(|k| {
                            ((((c >> (8 * k)) & 0xff) * ((c2 >> (8 * k)) & 0xff)) as f32) * 6.103_515_6e-5
                        });
                        if let Some(a) = api.as_deref_mut() {
                            a.set_shade_effect(handle, shade);
                        }
                    }
                    Err(_) => log::error!(
                        "GAP: ET opcode 38: a body with no status entry (the original writes entry −1)"
                    ),
                }
                pc + 2
            }
            // 0 of an effect instance or with bit 11: the body's colour (opus_chara_rgba_set: the packed colour's bytes
            // / 128) unless magic 0x143.
            0 => {
                let handle = machine.chr(m.u8(obj + object::TARGET), api);
                let rgba = colour_bytes(m, obj + 0x40);
                if let Some(a) = api.as_deref_mut()
                    && a.magic_id() != 0x143
                {
                    a.set_chr_rgba(handle, rgba.map(|b| f32::from(b) * 0.0078125));
                }
                pc + 2
            }
            // 4: the object's colour (+0xc8) from the body's drawn shade × 256 and part 0's alpha, packed.
            0x4000 => {
                let handle = machine.chr(m.u8(obj + object::TARGET), api);
                match api.as_deref().and_then(|a| a.drawn_shade(handle)) {
                    Some((rgb, alpha)) => {
                        for (k, v) in rgb.iter().enumerate() {
                            m.set_f32(ctx + 4 * k as u32, v * 256.0);
                        }
                        m.set_f32(ctx + 0xc, alpha);
                        let c = colour_bytes(m, ctx);
                        m.set_u32(obj + 0xc8, u32::from_le_bytes(c));
                    }
                    None => log::error!(
                        "GAP: ET opcode 38 4: the body's part 0 alpha (its model's part table) was never set"
                    ),
                }
                pc + 2
            }
            0x6000 => pc + 2,
            // 1 / 2 / 5: a part's alpha (82ae30): part s16(pc+2) (5: the object's float there), alpha s16(pc+4) (2 /
            // 5: the object's float there) / 128, cut to 0..1.99.
            0x1000 | 0x2000 | 0x5000 => {
                let sub = word & 0xf000;
                let part = if sub == 0x5000 { ftol(m.f32(rel(obj, s16(m, pc, 2)))) } else { s16(m, pc, 2) };
                let v = if sub == 0x1000 { s16(m, pc, 4) as f32 } else { m.f32(rel(obj, s16(m, pc, 4))) };
                let v = v * 0.0078125;
                let v = if v < 0.0 { 0.0 } else { v };
                let v = if 1.99 < v { 1.99 } else { v };
                let handle = machine.chr(m.u8(obj + object::TARGET), api);
                if let Some(a) = api.as_deref_mut()
                    && !a.set_part_alpha(handle, part, v)
                {
                    log::error!("ET: Ch_ModelSetAlpha part {part} over the model's parts (VIRTUOS ERROR)");
                }
                pc + 6
            }
            _ => pc,
        },
        // 5d (80af70): 0 one object per bind target (list word >> 12 & 3, thread 0 at pc + s16), each on its target,
        // ids from the header's counter rounded up to 0x10 (+0x10 after); 4 one object (as 32) with id s16 + this +0x1a.
        0x5d => match word & 0xc000 {
            0 => {
                let head = ctx + frame::HEADER;
                let mut base = m.u16(head + 2).wrapping_add(0x10) & 0xfff0;
                if base > 0xff7f {
                    base = 0x8000;
                }
                let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
                for k in 0..u32::from(b.count) {
                    let new = if m.u16(ctx + 0x212) == 0 {
                        let list = u32::from(word >> 12) & 3;
                        let index = new_object(m, head, list);
                        if index < 0 {
                            log::error!("ET: no free object for opcode 5d (801700 gives −1)");
                        }
                        let new = (index as i32 as u32)
                            .wrapping_mul(0x100)
                            .wrapping_add(m.u32(head + header::OBJECTS));
                        clear_object(m, new);
                        copy_object(m, head, new, obj);
                        let count = m.u16(head + 2);
                        m.set_u16(new + 0x1a, count);
                        let next = count.wrapping_add(1);
                        m.set_u16(head + 2, if next > 0xffef { 0x8000 } else { next });
                        m.set_u32(new + object::THREADS, rel(pc, s16(m, pc, 2)));
                        new
                    } else {
                        ctx
                    };
                    m.set_u32(ctx, new);
                    let t = b.targets.get(k as usize).copied().unwrap_or_else(|| {
                        log::error!("ET: opcode 5d: target {k} past the bind's eight");
                        0
                    });
                    m.set_u8(new + object::TARGET, t);
                    m.set_u16(new + 0x1a, (k as u16).wrapping_add(base));
                }
                m.set_u16(head + 2, base.wrapping_add(0x10));
                pc + 4
            }
            0x4000 => {
                run(machine, m, ctx, pc, 0x32, api, hooks);
                let new = m.u32(ctx);
                let v = m.u16(pc + 4).wrapping_add(m.u16(obj + 0x1a));
                m.set_u16(new + 0x1a, v);
                pc + 6
            }
            _ => pc,
        },
        // opu_ran_wait (b0): a wait of a random below s16 (0), u8 × the object's random index (1), a field's whole
        // part (2); wait until the body of chr number s16 has an ET status (3), object u16 ends (8), DAT 011a006b (9).
        0xb0 => match word & 0xf000 {
            0 => {
                let r = en_index(hooks.vu(), s16(m, pc, 2));
                m.set_u8(ctx + frame::YIELD, r as u8);
                pc + 4
            }
            0x1000 => {
                let r = irandom_p(machine, m, obj);
                m.set_u8(ctx + frame::YIELD, m.u8(pc + 2).wrapping_mul(r as u8));
                pc + 4
            }
            0x2000 => {
                let v = ftol(m.f32(rel(obj, s16(m, pc, 2))));
                m.set_u8(ctx + frame::YIELD, v as u8);
                pc + 4
            }
            0x3000 => {
                if machine.status_by_id(s16(m, pc, 2) as u32) < 0 {
                    m.set_u8(ctx + frame::YIELD, 1);
                    return Some(pc);
                }
                pc + 4
            }
            0x8000 => {
                let head = ctx + frame::HEADER;
                if no_get(machine, m, head, obj, m.u16(pc + 2)) == m.u32(head + header::OBJECTS) {
                    pc + 4
                } else {
                    m.set_u8(ctx + frame::YIELD, 1);
                    pc
                }
            }
            0x9000 => {
                if machine.flag_6b != 0 {
                    pc + 2
                } else {
                    m.set_u8(ctx + frame::YIELD, 1);
                    pc
                }
            }
            _ => pc,
        },
        // opu_en_etc (c9): 0 the body's cloth wind from the object's turn (Ch_WindSet / 824c90: one VU draw ×
        // 10 on its strength), 1 the wind off.
        0xc9 => match m.u16(pc + 2) {
            0 => {
                let turn = (ftol(m.f32(obj + 0x34)).wrapping_add(0x400) & 0xfff) as f32;
                let pitch = m.f32(obj + 0x38);
                let r = op_random(hooks.vu(), 10.0);
                let wind = [
                    (f64::from(turn * 0.000_244_140_62) * 360.0 - 90.0) as f32,
                    r + pitch,
                    m.f32(obj + 0x30) * 0.003_906_25,
                ];
                let handle = machine.chr(m.u8(obj + object::TARGET), api);
                if let Some(a) = api.as_deref_mut() {
                    a.set_cloth_wind(handle, Some(wind));
                }
                pc + 4
            }
            1 => {
                let handle = machine.chr(m.u8(obj + object::TARGET), api);
                if let Some(a) = api.as_deref_mut() {
                    a.set_cloth_wind(handle, None);
                }
                pc + 4
            }
            _ => pc,
        },
        // opu_r_u (ca): the angle (bit 11: + 2048) from object u16 to this one into the field at u8, and (1) the
        // distance × 16 into the field at u8.
        0xca => {
            let t = no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2));
            let (a, len) = deg_get(m.f32(obj + 0x90), m.f32(obj + 0x98), m.f32(t + 0x90), m.f32(t + 0x98));
            m.set_f32(ctx, len);
            let a = if word & 0x800 != 0 { (f64::from(a) + 2048.0) as f32 } else { a };
            match word & 0xf000 {
                0 => {
                    m.set_f32(obj + u32::from(m.u8(pc + 4)), a);
                    pc + 6
                }
                0x1000 => {
                    m.set_f32(obj + u32::from(m.u8(pc + 4)), a);
                    m.set_f32(obj + u32::from(m.u8(pc + 5)), (f64::from(len) * 16.0) as f32);
                    pc + 6
                }
                _ => pc,
            }
        }
        // opu_bind2 (d4): a jump by the body's effect index (83d7e0) through the table at pc + s16.
        0xd4 => {
            if word & 0xf000 != 0 {
                return Some(pc);
            }
            let h = machine.chr(m.u8(obj + object::TARGET), api);
            let i = api.as_deref().map_or(0, |a| a.chr_effect_index(h));
            if i > 9 {
                log::error!("ET: opcode d4: effect index {i} over 9 (the original stops: debug_exit_trace)");
            }
            let table = rel(pc, s16(m, pc, 2));
            let at = table + i * 2;
            rel(at, i32::from(m.u16(at) as i16))
        }
        // d5 (814790): (1) the object a drawn list (kind 0xb: +0xa8 u16, +0xac the list at pc + s16).
        0xd5 => {
            if word & 0xf000 == 0x1000 {
                let v = m.u16(pc + 2);
                m.set_u16(obj + 0xa8, v);
                m.set_u32(obj + 0xac, rel(pc, s16(m, pc, 4)));
                m.set_u8(obj + 0xbb, 0xb);
                draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
            }
            pc + 6
        }
        // opu_fin_type (f2): 0 the angle from object u16 (places +0x40, +0x48) into +0x48 (its distance into +0x40);
        // 1 kind 0 with the place from the scaled place × 16; both let the place step on (+0xb2 bit 2 off).
        0xf2 => {
            let next = match word & 0xf000 {
                0 => {
                    let t = no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2));
                    let (a, len) =
                        deg_get(m.f32(obj + 0x40), m.f32(obj + 0x48), m.f32(t + 0x40), m.f32(t + 0x48));
                    m.set_f32(obj + 0x40, len);
                    m.set_f32(obj + 0x48, a);
                    pc + 4
                }
                0x1000 => {
                    m.set_u8(obj + object::KIND, 0);
                    for k in 0..3 {
                        let v = m.f32(obj + 0x90 + k * 4);
                        m.set_f32(obj + 0x40 + k * 4, v * 16.0);
                    }
                    pc + 4
                }
                _ => pc,
            };
            let f = m.u8(obj + object::MOTION_FLAGS) & 0xfb;
            m.set_u8(obj + object::MOTION_FLAGS, f);
            next
        }
        // opu_ground (8e): jump by the body's ground against the scaled place's height (0: unless under it; 1:
        // unless over it).
        0x8e => {
            let h = machine.chr(m.u8(obj + object::TARGET), api);
            let g = if h != 0 { api.as_deref().map_or(0.0, |a| a.chr_ground(h)) } else { 0.0 };
            let y = m.f32(obj + 0x94);
            match word & 0xf000 {
                0 => {
                    if g < y {
                        pc + 4
                    } else {
                        rel(pc, s16(m, pc, 2))
                    }
                }
                0x1000 => {
                    if g > y || g.is_nan() || y.is_nan() {
                        pc + 4
                    } else {
                        rel(pc, s16(m, pc, 2))
                    }
                }
                _ => pc,
            }
        }
        // 96 (807f90): 0 the object a draw of kind 7 (+0xa8 0), drawn; 1 nothing (80f7e0).
        0x96 => match word & 0xf000 {
            0 => {
                m.set_u8(obj + 0xbb, 7);
                m.set_u16(obj + 0xa8, 0);
                draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
                pc + 2
            }
            0x1000 => pc + 2,
            _ => pc,
        },
        // 83 (80b460): a new object (as 32) with its turn and place from the eight s16 at pc + s16.
        0x83 => {
            if word & 0xf00 != 0 {
                return Some(pc);
            }
            run(machine, m, ctx, pc, 0x32, api, hooks);
            let new = m.u32(ctx);
            let t = rel(pc, s16(m, pc, 4));
            for k in 0..8 {
                m.set_f32(new + 0x30 + k * 4, f32::from(m.u16(t + k * 2) as i16));
            }
            pc + 6
        }
        // 88 (816610): a byte (0), u16 (1) or u32 (2) of the object at +0xa8 + s16.
        0x88 => {
            let at = rel(obj + 0xa8, s16(m, pc, 2));
            match word >> 12 {
                0 => {
                    let v = m.u16(pc + 4) as u8;
                    m.set_u8(at, v);
                    pc + 6
                }
                1 => {
                    let v = m.u16(pc + 4);
                    m.set_u16(at, v);
                    pc + 6
                }
                2 => {
                    let v = m.u32(pc + 4);
                    m.set_u32(at, v);
                    pc + 8
                }
                _ => pc,
            }
        }
        // 92 (8187b0): the scaled place between objects u16 and u16 by +0x40 / 256.
        0x92 => {
            let head = ctx + frame::HEADER;
            let a = no_get(machine, m, head, obj, m.u16(pc + 2));
            let b = no_get(machine, m, head, obj, m.u16(pc + 4));
            let t = f64::from(m.f32(obj + 0x40)) * 0.003_906_25;
            for k in 0..3 {
                let from = m.f32(a + 0x90 + k * 4);
                let d = m.f32(b + 0x90 + k * 4) - from;
                m.set_f32(obj + 0x90 + k * 4, (t * f64::from(d) + f64::from(from)) as f32);
            }
            pc + 6
        }
        // 61 (819940): vector components copied from object u16 (the vector at +0x30 + 16·(u16 & 7), bits 12..15),
        // and with bit 4 its scaled place's x / y / z by bits 12..14.
        0x61 => {
            let t = no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 4));
            let w = m.u16(pc + 2);
            let at = 0x30 + u32::from(w & 7) * 0x10;
            for k in 0..4 {
                if w & (0x1000 << k) != 0 {
                    let v = m.u32(t + at + k * 4);
                    m.set_u32(obj + at + k * 4, v);
                }
            }
            if w & 0x10 != 0 {
                for k in 0..3 {
                    if w & (0x1000 << k) != 0 {
                        let v = m.u32(t + 0x90 + k * 4);
                        m.set_u32(obj + 0x90 + k * 4, v);
                    }
                }
            }
            pc + 6
        }
        // opu_gw_etc (af): the field at u8: 0 the bind's target count, 1 plus a VU draw × s16 / 256, 2 the hits of
        // the bind's command on the body, 3 a random entry of the s16 table at pc + s16, 4 clamped to s16..s16.
        0xaf => {
            let f = obj + u32::from(m.u8(pc + 2));
            let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
            match word & 0xf000 {
                0 => {
                    m.set_f32(f, f32::from(b.count));
                    pc + 4
                }
                0x1000 => {
                    let r = op_random(hooks.vu(), s16(m, pc, 4) as f32 * 0.003_906_25);
                    let v = m.f32(f) + r;
                    m.set_f32(f, v);
                    pc + 6
                }
                0x2000 => {
                    let n = api
                        .as_deref()
                        .map_or(0, |a| a.damage_info(b.id as u8, m.u8(obj + object::TARGET))[0]);
                    m.set_f32(f, n as f32);
                    pc + 4
                }
                0x3000 => {
                    let table = rel(pc, s16(m, pc, 4));
                    let n = m.u16(table) as i16;
                    let mut k = en_index(hooks.vu(), i32::from(n)) as i16;
                    if n <= k {
                        k = n - 1;
                    }
                    let v = m.u16(table + 2 + (k as i32 as u32) * 2) as i16;
                    m.set_f32(f, f32::from(v));
                    pc + 6
                }
                0x4000 => {
                    let lo = f32::from(m.u16(pc + 4) as i16);
                    let hi = f32::from(m.u16(pc + 6) as i16);
                    let v = m.f32(f);
                    let v = if v < lo { lo } else { v };
                    m.set_f32(f, if v <= hi { v } else { hi });
                    pc + 8
                }
                _ => pc,
            }
        }
        // opu_v_en_move (48): the body moved by the effect: 0 to the scaled place, 2 facing the turn's y (as an
        // angle), 3 / 4 its move flag on / off (bit 11: the caster's), 5 back to its battle place and facing, 6 / 7
        // the caster's timed move to the first target / itself (frames s16 or, bit 11, a field; short s16 / 16), 8 /
        // 9 the caster's turn to the first target, a the body's x / z (MsSetChrPos), b the bind's move reset.
        0x48 => {
            let slot = m.u8(obj + object::TARGET);
            let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
            let frames = |m: &Space| {
                if word & 0x800 != 0 { ftol(m.f32(rel(obj, s16(m, pc, 2)))) } else { s16(m, pc, 2) }
            };
            let Some(a) = api.as_deref_mut().filter(|a| a.in_battle()) else {
                log::error!(
                    "GAP: ET opcode 48 outside the battle (the field bodies, Ch_SetPos3 / 82b1b0) is not ported"
                );
                return Some(pc + 2);
            };
            match word & 0xf000 {
                0 => {
                    let p = [m.f32(obj + 0x90), m.f32(obj + 0x94), m.f32(obj + 0x98), m.f32(obj + 0x9c)];
                    a.set_place(slot, p);
                    pc + 2
                }
                0x2000 => {
                    let y = m.f32(obj + 0x34);
                    // MsSetChrDirF (81b230): the engine's π (the double at b582f0) / 2048.
                    let f = (f64::from(((0x400 - ftol(y)) & 0xfff) as f32)
                        * 3.141_592_025_756_836
                        * 0.000_488_281_25) as f32;
                    a.face(slot, f);
                    pc + 2
                }
                0x3000 | 0x4000 => {
                    let s = if word & 0x800 == 0 { slot } else { b.caster };
                    a.set_move_flag(s, u8::from(word & 0xf000 == 0x3000));
                    pc + 2
                }
                0x5000 => {
                    let p = a.home_place(slot);
                    m.set_f32(ctx, p[0]);
                    a.set_place(slot, p);
                    let f = a.battle_facing(slot);
                    a.face(slot, f);
                    pc + 2
                }
                0x6000 | 0x7000 => {
                    let n = frames(m);
                    let short = s16(m, pc, 4) as f32 * 0.0625;
                    let (kind, other) =
                        if word & 0xf000 == 0x6000 { (2, b.targets[0]) } else { (1, b.caster) };
                    a.timed_move(b.caster, kind, other, 0.0, n, 0, 0, short, 1.0, 0.0, 0.0);
                    pc + 6
                }
                0x8000 | 0x9000 => {
                    let n = frames(m);
                    let mode = if word & 0xf000 == 0x8000 { 2 } else { 1 };
                    a.turn(b.caster, mode, 0, b.targets[0], 0, n);
                    pc + 4
                }
                0xa000 => {
                    // 7961d0: the body to the object's x / z (+0x90 / +0x98; MsSetChrPos).
                    a.set_place_xz(slot, m.f32(obj + 0x90), m.f32(obj + 0x98));
                    pc + 2
                }
                0xb000 => {
                    a.move_reset(b.id as u8);
                    pc + 2
                }
                _ => pc,
            }
        }
        // opu_v_etc (8c): 0 / 6 the battle's centre (its height / its place), 1 a turn field from u16 × the body's
        // height / 16, 2 the kind's step, 3 a turned offset added to fields, 4 the body's battle height, 5 the
        // velocity back to the trail's last point × 16, 7 the water's height, 8 jump unless the first target is
        // nearer than s16 / 16.
        0x8c => {
            let slot = m.u8(obj + object::TARGET);
            match word & 0xf000 {
                0 => {
                    let c = api.as_deref().map_or([0.0; 4], |a| a.battle_centre());
                    m.set_f32(obj + 0x44, c[1] * 16.0);
                    m.set_f32(obj + 0x94, c[1]);
                    pc + 2
                }
                0x1000 => {
                    let h = if m.u8(ctx + frame::IN_BATTLE) != 0 {
                        api.as_deref().map_or(0.0, |a| a.chr_height(slot))
                    } else {
                        log::error!("GAP: ET opcode 8c 1: a field body's height is not ported");
                        0.0
                    };
                    let at = rel(obj + 0x30, s16(m, pc, 2) * 4);
                    m.set_f32(at, (f64::from(m.u16(pc + 4)) * f64::from(h) * 0.0625) as f32);
                    pc + 6
                }
                0x2000 => {
                    kind_step(machine, m, ctx, obj, pc);
                    pc + 2
                }
                0x3000 => {
                    let field = |m: &Space, at: u32| rel(obj, i32::from(m.u8(pc + at) as i8));
                    let turn_v = [m.f32(field(m, 10)), m.f32(field(m, 11)), m.f32(field(m, 12))];
                    let mut mat = IDENTITY;
                    let order = s16(m, pc, 2);
                    let steps: &[(u8, usize)] = match order {
                        0 => &[(b'z', 2), (b'y', 1), (b'x', 0)],
                        1 => &[(b'z', 2), (b'x', 0), (b'y', 1)],
                        2 => &[(b'y', 1), (b'z', 2), (b'x', 0)],
                        3 => &[(b'y', 1), (b'x', 0), (b'z', 2)],
                        4 => &[(b'x', 0), (b'z', 2), (b'y', 1)],
                        5 => &[(b'x', 0), (b'y', 1), (b'z', 2)],
                        _ => &[],
                    };
                    for &(axis, k) in steps {
                        mat = turn(&mat, axis, turn_v[k]);
                    }
                    let v = [s16(m, pc, 4) as f32, s16(m, pc, 6) as f32, s16(m, pc, 8) as f32];
                    for r in 0..3 {
                        let p = (f64::from(v[2]) * f64::from(mat[8 + r])
                            + f64::from(v[1]) * f64::from(mat[4 + r])
                            + f64::from(v[0]) * f64::from(mat[r])) as f32;
                        let o = p + mat[12 + r];
                        let at = field(m, 13 + r as u32);
                        let cur = m.f32(at);
                        m.set_f32(at, o + cur);
                    }
                    for k in 0..3 {
                        let v = m.f32(obj + 0x40 + k * 4);
                        m.set_f32(obj + 0x90 + k * 4, v * 0.0625);
                    }
                    pc + 16
                }
                0x4000 => {
                    let h = api.as_deref().map_or(0.0, |a| a.home_height(slot));
                    m.set_f32(obj + 0x44, h * 16.0);
                    m.set_f32(obj + 0x94, h);
                    pc + 2
                }
                0x5000 => {
                    let rec = m.u32(obj + 0xbc);
                    let count = u32::from(m.u16(rec + 4));
                    let next = u32::from(m.u16(rec + 6));
                    let p = rec + ((next.wrapping_sub(1) as i32 % count as i32 + 1) as u32) * 0x10;
                    for k in 0..3 {
                        let d = m.f32(obj + 0x90 + k * 4) - m.f32(p + k * 4);
                        m.set_f32(obj + 0x60 + k * 4, 16.0 * d);
                    }
                    pc + 4
                }
                0x6000 => {
                    let c = api.as_deref().map_or([0.0; 4], |a| a.battle_centre());
                    for (k, &v) in c.iter().enumerate().take(3) {
                        m.set_f32(obj + 0x90 + k as u32 * 4, v);
                        m.set_f32(obj + 0x40 + k as u32 * 4, v * 16.0);
                    }
                    pc + 2
                }
                0x7000 => {
                    let w = api.as_deref().map_or(0.0, |a| a.water_height());
                    m.set_f32(obj + 0x94, w);
                    m.set_f32(obj + 0x44, w * 16.0);
                    pc + 2
                }
                0x8000 => {
                    let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
                    let h = machine.chr(b.targets[0], api);
                    let p = match api.as_deref() {
                        Some(a) if h != 0 => a.chr_position(h),
                        _ => [0.0; 3],
                    };
                    let d = |k: usize| f64::from(p[k] - m.f32(obj + 0x90 + k as u32 * 4));
                    let len = (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt() as f32;
                    let r = s16(m, pc, 2) as f32 * 0.0625;
                    if r <= len { rel(pc, s16(m, pc, 4)) } else { pc + 6 }
                }
                _ => pc,
            }
        }
        // opu_unit_etc (80): 0 jump by object u16 (another that runs, or object 0 with id 0 for u16 0) else on;
        // 1 this object moved from the run list to the draw list (prog_off, then into list 1; the thread goes on
        // from there next frame); 2 this object's index into object u16's field s16; 3 a thread (u16 & 3) of the
        // object a field names set to pc + s16 (keeping its bit 31), its wait 1; 4 the instance's third list run
        // once as a frame final (op_func_final_set of hook +0x74 in list 0 / 0x20 / 0x40 / 0x60); 5 the overlay's
        // packet reset (op_wot_triger, DAT 011a0067).
        0x80 => {
            let head = ctx + frame::HEADER;
            match word & 0xf000 {
                0 => {
                    let id = m.u16(pc + 2);
                    let t = no_get(machine, m, head, obj, id);
                    let jump = if t == m.u32(head + header::OBJECTS) {
                        id == 0 && obj != t && m.u16(t + 0x1a) == 0
                    } else {
                        obj != t
                    };
                    if jump { rel(pc, s16(m, pc, 4)) } else { pc + 6 }
                }
                0x1000 => {
                    let objects = m.u32(head + header::OBJECTS);
                    let me = (obj.wrapping_sub(objects) >> 8) as u16;
                    let list = m.u32(head + header::RUN_LIST);
                    let listed = (0..0x200u32)
                        .map(|k| m.u16(list + k * 2) as i16)
                        .take_while(|&i| i >= 0)
                        .any(|i| i as u16 == me);
                    if listed {
                        prog_off(m, hooks, head, me);
                        add_to_list(m, head, me, 1);
                        // (yonExtMapDeleteId 807830 after them: an empty function in the remaster.)
                        let p = m.u16(ctx + frame::POSITION);
                        m.set_u16(ctx + frame::POSITION, p.wrapping_sub(1));
                        m.set_u16(ctx + frame::THREAD, 0);
                        m.set_u8(ctx + frame::YIELD, 1);
                    }
                    pc + 2
                }
                0x2000 => {
                    let t = no_get(machine, m, head, obj, m.u16(pc + 2));
                    let index = m.u16(ctx + frame::OBJECT_INDEX);
                    m.set_u16(rel(t, s16(m, pc, 4)), index);
                    pc + 6
                }
                0x3000 => {
                    let index = m.u16(rel(obj, s16(m, pc, 2))) as i16;
                    if index != 0 {
                        let t = u32::from(m.u16(pc + 4) & 3);
                        let o = (index as i32 as u32)
                            .wrapping_mul(0x100)
                            .wrapping_add(m.u32(head + header::OBJECTS));
                        let keep = m.u32(o + t * 4) & 0x8000_0000;
                        m.set_u32(o + t * 4, keep.wrapping_add(rel(pc, s16(m, pc, 6))));
                        m.set_u8(o + object::WAITS + t, 1);
                    }
                    pc + 8
                }
                0x4000 => {
                    let list = match s16(m, pc, 2) {
                        0 => Some(0),
                        1 => Some(0x20),
                        2 => Some(0x40),
                        3 => Some(0x60),
                        _ => None,
                    };
                    if let Some(list) = list {
                        let slot = m.u16(head + header::SLOT);
                        machine.final_set(list, slot);
                    }
                    pc + 4
                }
                0x5000 => {
                    machine.packet_reset = word & 0x800 != 0;
                    pc + 2
                }
                _ => pc,
            }
        }
        // 32 (80ae30): a new object (in list word >> 12 & 3) from this one, its thread 0 at pc + s16; the frame's
        // first word keeps it (the next opcodes' "last object").
        0x32 => {
            if m.u16(ctx + 0x212) != 0 {
                m.set_u32(ctx, ctx);
                return Some(pc + 4);
            }
            let list = u32::from(word >> 12) & 3;
            let head = ctx + frame::HEADER;
            let index = new_object(m, head, list);
            if index < 0 {
                log::error!(
                    "ET: no free object for opcode 32 (801700 gives −1; the original writes before the objects)"
                );
            }
            let new = (index as i32 as u32).wrapping_mul(0x100).wrapping_add(m.u32(head + header::OBJECTS));
            clear_object(m, new);
            copy_object(m, head, new, obj);
            let count = m.u16(head + 2);
            m.set_u16(new + 0x1a, count);
            let next = count.wrapping_add(1);
            m.set_u16(head + 2, if next > 0xffef { 0x8000 } else { next });
            m.set_u32(new + object::THREADS, rel(pc, s16(m, pc, 2)));
            m.set_u32(ctx, new);
            pc + 4
        }
        // 33: the object's +0x1a.
        0x33 => {
            let v = m.u16(pc + 2);
            m.set_u16(obj + 0x1a, v);
            pc + 4
        }
        // opu_v_2d (71): with the word's top nibble 0, object u16's place (+0x90) through its parent's matrix and
        // the screen (+0x2c0) to the screen (op_rtp_w1 into registers 0–3); this object's +0x90 / +0x94 the screen
        // x / y off its centre (0x8000, sixteenths) times its +0x40 / 256.
        0x71 => {
            if word & 0xf000 != 0 {
                return Some(pc);
            }
            let head = ctx + frame::HEADER;
            let t = no_get(machine, m, head, obj, m.u16(pc + 2));
            let mut local = IDENTITY;
            for k in 0..3u32 {
                local[12 + k as usize] = m.f32(t + 0x90 + k * 4);
            }
            let parent = get_mat(m, parent_matrix(machine, m, ctx, t));
            let local = mul(&parent, &local);
            put_mat(m, ctx + 0x80, &local);
            let screen = mul(&get_mat(m, ctx + frame::VIEW2), &local);
            put_mat(m, ctx + 0xc0, &screen);
            let out = rtp_w1(&screen, [0.0; 4]);
            for (k, v) in out.iter().enumerate() {
                m.set_u32(ctx + 4 * k as u32, *v as u32);
            }
            let scale = m.f32(obj + 0x40);
            let x = (((out[0] - 0x8000) >> 4) as f32 * scale) as f64 * 0.00390625;
            let y = (((out[1] - 0x8000) >> 4) as f32 * scale) as f64 * 0.00390625;
            m.set_f32(obj + 0x90, x as f32);
            m.set_f32(obj + 0x94, y as f32);
            pc + 4
        }
        // 6b (81c160): 0 the object's +0xc0 bit 15; 1 +0xf2 / +0xf4 the floats at its own offsets byte 2 / byte 3
        // (each when not 0), whole; 2 +0xc6 the s16, or with 0x200 its body's width / 6 (800cd0: in battle
        // MsVectorLen, in the field 82ad70, the body table's (DAT 12a8100) model block +0x1c), whole; 3 +0xc4
        // the u16.
        0x6b => match word & 0xf000 {
            0 => {
                let v = m.u16(obj + 0xc0) | 0x8000;
                m.set_u16(obj + 0xc0, v);
                pc + 2
            }
            0x1000 => {
                let (b2, b3) = (u32::from(m.u8(pc + 2)), u32::from(m.u8(pc + 3)));
                if b2 != 0 {
                    let v = ftol(m.f32(obj + b2));
                    m.set_u16(obj + 0xf2, v as u16);
                }
                if b3 != 0 {
                    let v = ftol(m.f32(obj + b3));
                    m.set_u16(obj + 0xf4, v as u16);
                }
                pc + 6
            }
            0x2000 => {
                let mut v = m.u16(pc + 2);
                if word & 0x200 != 0 {
                    let slot = m.u8(obj + object::TARGET);
                    if m.u8(ctx + frame::IN_BATTLE) == 0 {
                        let handle = machine.chr(slot, api);
                        if let Some(a) = api.as_deref() {
                            v = ftol((f64::from(a.radius_base(handle)) / 6.0) as f32) as u16;
                        }
                    } else if let Some(a) = api.as_deref() {
                        v = ftol((f64::from(a.reach(slot)) / 6.0) as f32) as u16;
                    }
                }
                m.set_u16(obj + 0xc6, v);
                pc + 4
            }
            0x3000 => {
                let v = m.u16(pc + 2);
                m.set_u16(obj + 0xc4, v);
                pc + 4
            }
            _ => pc,
        },
        // opu_local_etc (67): the way from object u16 to object u16 (their +0x90, w 1) into registers 0–3; a look
        // matrix along it (op_vector_m) at this object's place (or, with 0x400, at none) into the context's +0x40;
        // then the object's matrix (+0xc0) that one, or with 0x8000 the view times it (0x200: FFXVu0CameraMatrix,
        // not ported).
        0x67 => {
            let head = ctx + frame::HEADER;
            let a = no_get(machine, m, head, obj, m.u16(pc + 2));
            let b = no_get(machine, m, head, obj, m.u16(pc + 4));
            let mut way = [0.0f32; 4];
            for k in 0..4u32 {
                way[k as usize] = m.f32(b + 0x90 + k * 4) - m.f32(a + 0x90 + k * 4);
                m.set_f32(ctx + k * 4, way[k as usize]);
            }
            m.set_f32(ctx + 0xc, 1.0);
            way[3] = 1.0;
            let place = if word & 0x400 == 0 {
                [m.f32(obj + 0x90), m.f32(obj + 0x94), m.f32(obj + 0x98)]
            } else {
                for k in 4..8u32 {
                    m.set_f32(ctx + k * 4, 0.0);
                }
                [0.0; 3]
            };
            let mut look = vector_m(place, way);
            if word & 0x400 == 0 {
                look[12..15].copy_from_slice(&place);
                look[15] = 1.0;
            }
            put_mat(m, ctx + 0x40, &look);
            if word & 0x8000 != 0 {
                let r = mul(&get_mat(m, ctx + frame::VIEW), &look);
                put_mat(m, obj + 0xc0, &r);
            } else if word & 0x200 != 0 {
                log::error!("GAP: ET opcode 67 0x200 (FFXVu0CameraMatrix) is not ported");
            } else {
                put_mat(m, obj + 0xc0, &look);
            }
            pc + 6
        }
        // 81 (819af0): the object's floats +0x30..+0x4c (u16 bits 0–7) times a factor of its body: 0 its larger of
        // height and width / 18 (800c10), 2 its y scale (795720 into registers 0–2; 1 outside a battle), 4 its
        // width / 6 (800cd0); with 0x1000 only +0x40..+0x48 (bits 4–6), times 16. (Field bodies' sizes are not
        // ported.)
        0x81 => {
            let bits = m.u16(pc + 2);
            let slot = m.u8(obj + object::TARGET);
            let in_battle = m.u8(ctx + frame::IN_BATTLE) != 0;
            let Some(a) = api.as_deref() else {
                log::error!("GAP: ET opcode 81 outside the battle (the field bodies' sizes) is not ported");
                return Some(pc + 4);
            };
            let k = match word & 0xe000 {
                0 | 0x4000 if !in_battle => {
                    log::error!(
                        "GAP: ET opcode 81: a field body's size (MsGetChrHeight, 82ad70) is not ported"
                    );
                    return Some(pc + 4);
                }
                0 => {
                    let (h, w) = (a.chr_height(slot), a.reach(slot));
                    if h < w { (f64::from(w) / 18.0) as f32 } else { (f64::from(h) / 18.0) as f32 }
                }
                0x2000 if !in_battle => 1.0,
                0x2000 => {
                    if slot <= 0x1e {
                        let handle = machine.chr(slot, api);
                        let sc = api.as_deref().map_or([0.0; 3], |a| a.chr_scale(handle, slot, true));
                        for (k, v) in sc.iter().enumerate() {
                            m.set_f32(ctx + 4 * k as u32, *v);
                        }
                    }
                    m.f32(ctx + 4).abs()
                }
                0x4000 => (f64::from(a.reach(slot)) / 6.0) as f32,
                k => {
                    log::error!(
                        "GAP: ET opcode 81 mode {k:#x} (the original multiplies by its pc) is not one it has"
                    );
                    return Some(pc + 4);
                }
            };
            let d = f64::from;
            if word & 0x1000 == 0 {
                for bit in 0..8u32 {
                    if bits >> bit & 1 != 0 {
                        let at = obj + 0x30 + bit * 4;
                        m.set_f32(at, (d(m.f32(at)) * d(k)) as f32);
                    }
                }
            } else {
                let k16 = (d(k) * 16.0) as f32;
                for bit in 4..7u32 {
                    if bits >> bit & 1 != 0 {
                        let at = obj + 0x30 + bit * 4;
                        m.set_f32(at, m.f32(at) * k16);
                    }
                }
            }
            pc + 4
        }
        // ope_weapon_shadow (85): 2 the body's after-image (op_et_weapon_afterimage; its id at +0xa8; instance 0
        // counts it at its header +0x38), 3 that after-image ends (MsResetAfterImage), 6 / 7 shadow part 2 of the
        // body 2 / 0 (7962b0), 4 / 5 the slot lets its weapon / armour piece go (MsDetachWeapon). The weapon
        // trail's buffers (0, 1: op_2point_shadow) are the renderer's.
        0x85 => {
            let slot = m.u8(obj + object::TARGET);
            match word >> 12 {
                2 => {
                    let handle = machine.chr(slot, api);
                    let id = machine.weapon_afterimage(handle);
                    m.set_u32(obj + 0xa8, id);
                    let head = ctx + frame::HEADER;
                    if m.u32(head + header::SELF) == machine.instances[0] {
                        let v = m.u16(head + 0x38).wrapping_add(1);
                        m.set_u16(head + 0x38, v);
                    }
                    pc + 0x12
                }
                3 => {
                    let id = m.u32(obj + 0xa8);
                    machine.after_image_off(id);
                    pc + 2
                }
                6 | 7 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.shadow_part(slot, if word >> 12 == 6 { 2 } else { 0 });
                    }
                    pc + 2
                }
                0 => {
                    // A trail between two bones: its drawer, its length in frames (+0x44) and bones, its buffer.
                    let kind = m.u8(pc + 2);
                    m.set_u8(obj + 0xbb, kind);
                    let length = match ftol(m.f32(obj + 0x44)) as u16 {
                        0 => 8,
                        n => n,
                    };
                    let (a, b) = (m.u16(pc + 4), m.u16(pc + 6));
                    m.set_u16(obj + 0xd0, length);
                    m.set_u16(obj + 0xd2, a);
                    m.set_u16(obj + 0xd4, b);
                    let heap = m.u32(ctx + frame::HEADER + 0xa8);
                    let rec = op_malloc(m, heap, u32::from(length) * 0x200 + 0x120);
                    m.set_u32(obj + 0xbc, rec);
                    super::trail::start(m, rec, length);
                    draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
                    pc + 8
                }
                1 => {
                    if m.u16(ctx + 0x212) == 0 {
                        let a = api.as_deref();
                        let body = if slot < 0x14 {
                            a.map_or(0, |a| a.weapon_handle(slot, 0))
                        } else {
                            machine.chr(slot, api)
                        };
                        if body != 0 {
                            match a.filter(|a| a.chr_root(body).is_some()) {
                                Some(a) => {
                                    let root = a.chr_root(body).unwrap_or(IDENTITY);
                                    put_mat(m, ctx, &root);
                                    let bones = [m.u16(obj + 0xd2), m.u16(obj + 0xd4)];
                                    let ends = bones.map(|bone| {
                                        bone_matrix(m, ctx + 0x40, a, body, u32::from(bone));
                                        let r = mul(&root, &get_mat(m, ctx + 0x40));
                                        [r[12], r[13], r[14]]
                                    });
                                    let scratch = super::FRAMES + machine.depth * super::FRAME;
                                    super::trail::step(m, m.u32(obj + 0xbc), ends, scratch);
                                }
                                None => log::error!(
                                    "GAP: ET opcode 85 1: a trail's body (slot {slot:#x}) has no bones yet"
                                ),
                            }
                        }
                    }
                    pc + 2
                }
                4 | 5 => {
                    // MsDetachWeapon(the slot, the weapon / the armour piece), for slots up to 7.
                    if slot <= 7
                        && let Some(a) = api.as_deref_mut()
                    {
                        a.detach_weapon(slot, usize::from(word >> 12 == 5));
                    }
                    pc + 2
                }
                _ => pc,
            }
        }
        // opu_spl (86): 0 a path through u16 objects (their places +0x40, or with s16 +0x90; listed at pc + s16): an
        // op heap block at +0xbc of its count, the points (+8) and the chord-length knots with three natural cubic
        // spline tables (+0xc; 7ea2d0), +7 whether it was the places; 1 the place (+0x40 × 1 or 16, its sixteenth
        // +0x90) at +0x4c / 256 along the path of object u16 (0 this one); 2 the same and the matrix (+0xc0) the
        // view times the look from there toward the place +0x6c (else 1e-6) further on; 3 +0xba 10 and the u16s
        // at +0xa0, +0xa2.
        0x86 => {
            let head = ctx + frame::HEADER;
            match word & 0xf000 {
                0 => {
                    let n = m.u16(pc + 2) as i16;
                    let heap = m.u32(head + 0xa8);
                    let old = m.u32(obj + 0xbc);
                    op_free(m, heap, old);
                    let count = i32::from(n);
                    let rec = op_malloc(m, heap, (count * 0x20 + 0x10) as u32);
                    m.set_u32(obj + 0xbc, rec);
                    m.set_u16(rec, n as u16);
                    let points = rec + 0x10;
                    let coeffs = points.wrapping_add((count * 0x10) as u32);
                    m.set_u32(rec + 0xc, coeffs);
                    m.set_u32(rec + 8, points);
                    let list = pc.wrapping_add(m.u16(pc + 4) as i16 as u32);
                    let scaled = m.u16(pc + 6) != 0;
                    for k in 0..count.max(0) as u32 {
                        let o = no_get(machine, m, head, obj, m.u16(list + 2 * k));
                        let from = if scaled { o + 0x90 } else { o + 0x40 };
                        for i in 0..3 {
                            let v = m.u32(from + 4 * i);
                            m.set_u32(points + k * 0x10 + 4 * i, v);
                        }
                    }
                    spline_tables(m, coeffs, points, count);
                    m.set_u8(rec + 7, u8::from(!scaled));
                    pc + 8
                }
                k @ (0x1000 | 0x2000) => {
                    let id = m.u16(pc + 2);
                    let owner = if id == 0 { obj } else { no_get(machine, m, head, obj, id) };
                    let rec = m.u32(owner + 0xbc);
                    let (n, points, coeffs) =
                        (i32::from(m.u16(rec) as i16), m.u32(rec + 8), m.u32(rec + 0xc));
                    let at = m.f32(obj + 0x4c);
                    let out = spline_point(m, (f64::from(at) * 0.00390625) as f32, points, coeffs, n);
                    for (i, v) in out.into_iter().enumerate() {
                        m.set_f32(ctx + 4 * i as u32, v);
                    }
                    let sixteen = m.u16(pc + 4) != 0;
                    if k == 0x1000 {
                        xyz_scale(m, obj + 0x40, ctx, if sixteen { 16.0 } else { 1.0 });
                        xyz_scale(m, obj + 0x90, obj + 0x40, 0.0625);
                        return Some(pc + 6);
                    }
                    let ahead = m.f32(obj + 0x6c);
                    let further = if ahead == 0.0 { at + 1e-6 } else { ahead + at };
                    let next = spline_point(m, (f64::from(further) * 0.00390625) as f32, points, coeffs, n);
                    for (i, v) in next.into_iter().enumerate() {
                        m.set_f32(ctx + 0x10 + 4 * i as u32, v);
                    }
                    if sixteen {
                        xyz_scale(m, obj + 0x40, ctx, 16.0);
                        xyz_scale(m, ctx + 0x10, ctx + 0x10, 16.0);
                    } else {
                        xyz_scale(m, obj + 0x40, ctx, 1.0);
                    }
                    xyz_scale(m, obj + 0x90, obj + 0x40, 0.0625);
                    xyz_scale(m, ctx + 0x10, ctx + 0x10, 0.0625);
                    let from = vec4(m, obj + 0x90);
                    let to = vec4(m, ctx + 0x10);
                    let look = two_point_m(from, to);
                    put_mat(m, ctx + 0x40, &look);
                    let r = mul(&get_mat(m, ctx + frame::VIEW), &look);
                    put_mat(m, obj + 0xc0, &r);
                    pc + 6
                }
                0x3000 => {
                    m.set_u8(obj + 0xba, 10);
                    let (a, b) = (m.u16(pc + 2), m.u16(pc + 4));
                    m.set_u16(obj + 0xa0, a);
                    m.set_u16(obj + 0xa2, b);
                    pc + 6
                }
                _ => pc,
            }
        }
        // opu_vran_etc (ac): 0 a random turn (three draws of 4096, op_random) about the object's +0x40 into the
        // context's matrix, the object's +0x30 + 4 · (u16 & 0xf) along its z the place (+0x40, its sixteenth +0x90);
        // 1 the place +0x40 moved by a draw within +0x30..+0x38 into registers 0–2 (its sixteenth +0x90).
        0xac => match word & 0xf000 {
            0 => {
                let angles = [
                    op_random(hooks.vu(), 4096.0),
                    op_random(hooks.vu(), 4096.0),
                    op_random(hooks.vu(), 4096.0),
                ];
                for (k, a) in angles.iter().enumerate() {
                    m.set_f32(ctx + 0x80 + 4 * k as u32, *a);
                }
                let t = [m.f32(obj + 0x40), m.f32(obj + 0x44), m.f32(obj + 0x48)];
                let r = rt_m(&IDENTITY, angles, t);
                put_mat(m, ctx, &r);
                let pick = u32::from(m.u16(pc + 2) & 0xf);
                for k in 0..4u32 {
                    m.set_f32(ctx + 0x90 + k * 4, 0.0);
                }
                let z = m.f32(obj + 0x30 + pick * 4);
                m.set_f32(ctx + 0x98, z);
                apply_point(m, obj + 0x40, ctx, ctx + 0x90);
                xyz_scale(m, obj + 0x90, obj + 0x40, 0.0625);
                pc + 4
            }
            0x1000 => {
                for k in 0..3u32 {
                    let r = op_random(hooks.vu(), m.f32(obj + 0x30 + k * 4));
                    let v = m.f32(obj + 0x40 + k * 4) + r;
                    m.set_f32(ctx + k * 4, v);
                }
                xyz_scale(m, obj + 0x90, ctx, 0.0625);
                pc + 2
            }
            // 2: the place +0x40 moved by three draws, each within the words at pc + 2.. and at least their share
            // (pc + 8.., / 256), turned about y by the object's float at the word pc + 0xe (op_cir_y2).
            0x2000 => {
                let mut v = [0.0f32; 3];
                for (k, x) in v.iter_mut().enumerate() {
                    let k = 2 * k as u32;
                    let per = f32::from(s16(m, pc, 8 + k) as i16) * 0.00390625;
                    *x = super::encount::random_per(hooks.vu(), f32::from(s16(m, pc, 2 + k) as i16), per);
                }
                let angle = m.f32(obj.wrapping_add(u32::from(m.u16(pc + 0xe))));
                let r = point_through(&turn(&IDENTITY, b'y', angle), v);
                for (k, x) in r.iter().enumerate() {
                    m.set_f32(ctx + 4 * k as u32, *x);
                }
                for k in 0..3u32 {
                    let p = m.f32(ctx + k * 4) + m.f32(obj + 0x40 + k * 4);
                    m.set_f32(obj + 0x40 + k * 4, p);
                }
                xyz_scale(m, obj + 0x90, obj + 0x40, 0.0625);
                pc + 0x10
            }
            _ => pc,
        },
        // opu_en_on (97): the bodies' showing: 0 / 1 (and c / d) in a battle the target's shown part 2 on / off
        // (MsSetMonVisible; not for magic 0x290), c / d also part 1 (MsSetChrVisibleAppear; not for magic 0x77), the
        // remaster's rule for battle 0x01050032 with magics 0x94 / 0x253 (a body of id 2 hidden, DAT c64cdc); outside
        // a battle the body's effect hide; 2 / 3 the bind caster's effect hide off / on; 6 / 7 the body's +0x194
        // bit 13 off / on (82eb60); 9 / a the target shown / hidden; b every other body not among the bind's targets
        // hidden; 4 / 5 every body shown / hidden (in a battle 796680, else the effect hide); 8 the body's hold
        // bit.
        0x97 => {
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let bind = machine.binds[usize::from(m.u16(obj + object::BIND))];
            let in_battle = m.u8(ctx + frame::IN_BATTLE) != 0;
            let Some(a) = api.as_deref_mut() else {
                log::error!(
                    "GAP: ET opcode 97 outside the battle (the field bodies' effect hide) is not ported"
                );
                return Some(pc + 2);
            };
            match word & 0xf000 {
                k @ (0 | 0x1000 | 0xc000 | 0xd000) => {
                    let off = word >> 12 & 1 != 0;
                    if !(in_battle && slot < 0x20) {
                        a.hide_effect(handle, off);
                        return Some(pc + 2);
                    }
                    let magic = a.magic_id();
                    if magic != 0x290 {
                        a.set_visible(slot, 2, u8::from(!off));
                    }
                    if matches!(k, 0xc000 | 0xd000) && magic != 0x77 {
                        a.set_visible(slot, 1, u8::from(!off));
                    }
                    if a.battle_label() == 0x0105_0032
                        && matches!(magic, 0x94 | 0x253)
                        && k == 0
                        && a.chr_id(slot) == 2
                    {
                        log::trace!("ET: opcode 97's remaster rule hides slot {slot:#x} (DAT c64cdc)");
                        a.set_visible(slot, 2, 0);
                    }
                    pc + 2
                }
                k @ (0x2000 | 0x3000) => {
                    let caster = machine.chr(bind.caster, api);
                    if let Some(a) = api.as_deref_mut() {
                        a.hide_effect(caster, k == 0x3000);
                    }
                    pc + 2
                }
                k @ (0x6000 | 0x7000) => {
                    a.chr_bit13(handle, k == 0x7000);
                    pc + 2
                }
                0x9000 => {
                    a.set_visible(slot, 2, 1);
                    pc + 2
                }
                0xa000 => {
                    a.set_visible(slot, 2, 0);
                    pc + 2
                }
                0xb000 => {
                    let mut keep = [0u8; 0x20];
                    for &t in bind.targets.iter().take(usize::from(bind.count)) {
                        keep[usize::from(t) & 0x1f] = 1;
                    }
                    for k in 0..0x20u32 {
                        m.set_u8(ctx + k, keep[k as usize]);
                    }
                    for s in 0..0x20u8 {
                        let has = machine.chr(s, api) != 0;
                        if has
                            && keep[usize::from(s)] == 0
                            && s != slot
                            && let Some(a) = api.as_deref_mut()
                        {
                            a.set_visible(s, 2, 0);
                        }
                    }
                    pc + 2
                }
                k @ (0x4000 | 0x5000) => {
                    let on = k == 0x4000;
                    if in_battle {
                        // 796680: every party slot (0–0x11) and monster slot (0x14–0x1b) shown or hidden (part 2).
                        for s in (0..0x12u8).chain(0x14..0x1c) {
                            a.set_visible(s, 2, u8::from(on));
                        }
                    } else {
                        // Every body's effect hide (by the word's bit 12).
                        for s in 0..0x20u8 {
                            let h = machine.chr(s, api);
                            if h != 0
                                && let Some(a) = api.as_deref_mut()
                            {
                                a.hide_effect(h, !on);
                            }
                        }
                    }
                    pc + 2
                }
                // 8: the body's hold bit (82b2c0 → 82ba30) by an s16 below 2 (the old bit into the float at the
                // object's byte 4 when not 0), else by that float.
                0x8000 => {
                    let k = s16(m, pc, 2);
                    let at = u32::from(m.u8(pc + 4));
                    if a.battle_label() == 0x0237_0000 {
                        log::error!(
                            "GAP: ET opcode 97 8: 82b2c0's rule for battle 0x02370000 (+0xfaf4 0x21e8) is not ported"
                        );
                    }
                    if k < 2 {
                        let old = a.chr_hold(handle, k != 0);
                        if at != 0 {
                            m.set_f32(obj + at, f32::from(u8::from(old)));
                        }
                    } else {
                        let v = ftol(m.f32(obj + at));
                        a.chr_hold(handle, v != 0);
                    }
                    pc + 6
                }
                _ => pc,
            }
        }
        // opu_motion (3f): the locked body's motions.
        // opf_rel (40): the object's colour (+0xc8, bytes) from four floats by the word's top nibble: 0 / 4 object
        // u16's +0x40 / +0x30 vector, 1 its +0x40 scaled by its w, 2 four s16 (also into registers 0–3), 3 its own +0x30, 5 its own r g b with
        // the s16 as alpha (also into registers 0–3); each cut to 255 (NaN to 255) and to at least 0, whole.
        0x40 => {
            let head = ctx + frame::HEADER;
            let vec_at = |m: &Space, at: u32| [m.f32(at), m.f32(at + 4), m.f32(at + 8), m.f32(at + 12)];
            let (c, next) = match word >> 12 {
                0 => (vec_at(m, no_get(machine, m, head, obj, m.u16(pc + 2)) + 0x40), pc + 4),
                4 => (vec_at(m, no_get(machine, m, head, obj, m.u16(pc + 2)) + 0x30), pc + 4),
                2 => {
                    let regs: [i32; 4] = std::array::from_fn(|k| s16(m, pc, 2 + 2 * k as u32));
                    for (k, v) in regs.iter().enumerate() {
                        m.set_u32(ctx + 4 * k as u32, *v as u32);
                    }
                    (regs.map(|v| v as f32), pc + 10)
                }
                // 1: object u16's +0x40 x / y / z times its w / 128, alpha 128 (register 3 set to 128 on the way:
                // DAT c8b500, the register offset, is 0 outside the VU code).
                1 => {
                    let t = no_get(machine, m, head, obj, m.u16(pc + 2));
                    let v = vec_at(m, t + 0x40);
                    let f = |k: usize| ((f64::from(v[3]) * f64::from(v[k])) * 0.0078125) as f32;
                    m.set_f32(ctx + 0xc, 128.0);
                    ([f(0), f(1), f(2), 128.0], pc + 4)
                }
                3 => (vec_at(m, obj + 0x30), pc + 2),
                5 => {
                    let regs = [
                        i32::from(m.u8(obj + 0xc8)),
                        i32::from(m.u8(obj + 0xc9)),
                        i32::from(m.u8(obj + 0xca)),
                        s16(m, pc, 2),
                    ];
                    for (k, v) in regs.iter().enumerate() {
                        m.set_u32(ctx + 4 * k as u32, *v as u32);
                    }
                    (regs.map(|v| v as f32), pc + 4)
                }
                k => {
                    log::error!(
                        "GAP: ET opcode 40 mode {k} (opf_rel: 1 the register DAT c8b500 names) is not ported"
                    );
                    return Some(pc + 4);
                }
            };
            let bytes: [u8; 4] = c.map(|v| {
                let v = if v < 255.0 { v } else { 255.0 };
                let v = if 0.0 < v { v } else { 0.0 };
                ftol(v) as u8
            });
            m.set_u32(obj + 0xc8, u32::from_le_bytes(bytes));
            next
        }
        0x3f => {
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let battle = api.as_deref().is_some_and(|a| a.in_battle());
            match word & 0xf000 {
                0x0000 | 0x1000 => {
                    let (motion, len) = if word & 0xf000 == 0 {
                        (u32::from(m.u16(pc + 4)), 6)
                    } else {
                        (u32::from(m.u16(pc + 2)), 4)
                    };
                    if let Some(api) = api.as_deref_mut().filter(|_| battle) {
                        if slot < 0x20 {
                            api.effect_motion(slot, motion);
                        } else if handle != 0 {
                            api.own_body_motion(handle, motion);
                        }
                    }
                    pc + len
                }
                0x2000 => {
                    let idle = match api.as_deref_mut() {
                        Some(api) if battle && slot < 0x20 => api.wait_motion_check(slot) != 0,
                        Some(api) => api.wait_motion(handle) == 0,
                        None => {
                            log::error!(
                                "GAP: ET opcode 3f 2: a field body's wait motion (Ch_GetWaitMotion) is not ported"
                            );
                            true
                        }
                    };
                    if idle {
                        pc + 2
                    } else {
                        m.set_u8(ctx + frame::YIELD, 1);
                        pc
                    }
                }
                0x3000 => {
                    let at = rel(obj, s16(m, pc, 4));
                    let motion = u32::from(m.u16(pc + 2));
                    let v = match api.as_deref_mut().filter(|_| battle) {
                        None => {
                            m.set_u32(at, 0);
                            return Some(pc + 6);
                        }
                        Some(api) if slot < 0x20 => api.effect_motion(slot, motion) as f32,
                        Some(_) if handle == 0 => motion as f32,
                        Some(api) => api.own_body_motion(handle, motion) as f32,
                    };
                    m.set_f32(at, v);
                    pc + 6
                }
                0x4000 => {
                    // Outside the battle: the body's motion stopped and this one set.
                    if !battle && handle != 0 {
                        match api.as_deref_mut() {
                            Some(api) => {
                                api.chr_motion_stop(handle);
                                api.chr_set_motion(handle, m.u32(pc + 2));
                            }
                            None => log::error!(
                                "GAP: ET opcode 3f 4: a field body's motion (chr_set_motion) with no engine"
                            ),
                        }
                    }
                    pc + 6
                }
                0x5000 => {
                    if let Some(api) = api.as_deref_mut() {
                        log::trace!(
                            "ET: body {handle:#x}'s next blend off (Ch_MotionSetNextHokan) has no blend to set"
                        );
                        api.cloth_reset(handle);
                    }
                    pc + 2
                }
                _ => pc,
            }
        }
        // opu_en_lock (64): the object's body (+0x18).
        0x64 => {
            let bind = machine.binds[usize::from(m.u16(obj + object::BIND))];
            match word >> 12 {
                0 => {
                    let t = if bind.targets[0] == 0xff { bind.caster } else { bind.targets[0] };
                    m.set_u8(obj + object::TARGET, t);
                    pc + 2
                }
                1 => {
                    if m.u8(ctx + frame::IN_BATTLE) != 0 {
                        let v = m.u8(pc + 2);
                        m.set_u8(obj + object::TARGET, v);
                    }
                    pc + 4
                }
                2 => {
                    if m.u8(ctx + frame::IN_BATTLE) == 0 {
                        log::error!(
                            "GAP: ET opcode 64 2: a field actor's body (86aee0) into the body table is not ported"
                        );
                    }
                    pc + 4
                }
                3 => {
                    if machine.debug {
                        log::error!("GAP: ET opcode 64 3 (the debug switch's body) is not ported");
                    }
                    pc + 4
                }
                5 => {
                    if let Ok(i) = usize::try_from(machine.status_by_id(s16(m, pc, 2) as u32)) {
                        let v = machine.status.index(i) as u8;
                        m.set_u8(obj + object::TARGET, v);
                    }
                    pc + 4
                }
                6 => {
                    let t = api.as_deref().map_or(0, |a| a.summoner(m.u8(obj + object::TARGET)));
                    m.set_u8(obj + object::TARGET, t);
                    if t < 0x20 { pc + 4 } else { rel(pc, s16(m, pc, 2)) }
                }
                8 => {
                    m.set_u8(obj + object::TARGET, bind.caster);
                    pc + 2
                }
                k @ (9 | 10) => {
                    // The body's weapon or shield, when the status table knows it.
                    let h = api
                        .as_deref()
                        .map_or(0, |a| a.weapon_handle(m.u8(obj + object::TARGET), usize::from(k == 10)));
                    if h == 0 {
                        rel(pc, s16(m, pc, 2))
                    } else {
                        if let Ok(i) = usize::try_from(machine.status.find(h)) {
                            let v = machine.status.index(i) as u8;
                            m.set_u8(obj + object::TARGET, v);
                        }
                        pc + 4
                    }
                }
                _ => pc,
            }
        }
        // opu_level (70): wait or jump by the body's effect level (bit 15 clear) or its motion signals (set).
        0x70 => {
            let slot = m.u8(obj + object::TARGET);
            let (level, signals) = if word & 0x8000 == 0 {
                let h = machine.chr(slot, api);
                (api.as_deref().map_or(0, |a| a.chr_effect_level(h)) as u8, 0)
            } else {
                (0, api.as_deref().map_or(0, |a| a.motion_signals(slot)))
            };
            let v = m.u16(pc + 2);
            let wait = |m: &mut Space| {
                m.set_u8(ctx + frame::YIELD, 1);
                pc
            };
            let jump = |m: &Space| rel(pc, s16(m, pc, 4));
            match word & 0xf000 {
                0x0000 => {
                    if u16::from(level) == v {
                        jump(m)
                    } else {
                        pc + 6
                    }
                }
                0x1000 => {
                    if u16::from(level) == v {
                        pc + 6
                    } else {
                        jump(m)
                    }
                }
                0x2000 => {
                    if level & v as u8 == 0 {
                        pc + 6
                    } else {
                        jump(m)
                    }
                }
                0x3000 => {
                    if level & v as u8 == 0 {
                        jump(m)
                    } else {
                        pc + 6
                    }
                }
                0x4000 => {
                    if u16::from(level) == v {
                        wait(m)
                    } else {
                        pc + 4
                    }
                }
                0x5000 => {
                    if u16::from(level) == v {
                        pc + 4
                    } else {
                        wait(m)
                    }
                }
                0x6000 => {
                    let h = machine.chr(slot, api);
                    if let Some(a) = api.as_deref_mut() {
                        a.set_chr_effect_level(h, u32::from(v));
                    }
                    pc + 4
                }
                0x8000 => {
                    if signals & u32::from(v) != 0 {
                        jump(m)
                    } else {
                        pc + 6
                    }
                }
                0x9000 => {
                    if signals & u32::from(v) == 0 {
                        jump(m)
                    } else {
                        pc + 6
                    }
                }
                0xa000 => {
                    if signals & u32::from(v) == 0 {
                        pc + 4
                    } else {
                        wait(m)
                    }
                }
                0xb000 => {
                    if signals & u32::from(v) == 0 {
                        wait(m)
                    } else {
                        pc + 4
                    }
                }
                _ => pc,
            }
        }
        // opu_part_init (dc): 0 the object's particle group (OEF2 kind 8, s16) and its part (u16 entry, scale
        // s16 / 256), bound and started (kind 3); 1 the scale × the body's size / 18; 2 an OEF2 kind-4 entry set
        // from a group's sub-part (a6a320).
        0xdc => {
            let file = m.u32(ctx + frame::HEADER + header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
            match word & 0xf000 {
                0 => {
                    let group = oef2_get(m, file, 8, s16(m, pc, 2) as u32);
                    let entry = m.u16(pc + 4) as u8;
                    m.set_u32(obj + 0xd0, group);
                    m.set_u8(obj + 0xd4, entry);
                    m.set_f32(obj + 0xdc, s16(m, pc, 6) as f32 * 0.003_906_25);
                    if group == 0 {
                        log::error!(
                            "ET: opcode dc: the file has no particle group {} (dbg_printf)",
                            s16(m, pc, 2)
                        );
                        return Some(pc + 8);
                    }
                    hooks.bind_group(m, obj);
                    hooks.start_part(m, obj);
                    m.set_u8(obj + 0xbb, 3);
                    pc + 8
                }
                0x1000 => {
                    let slot = m.u8(obj + object::TARGET);
                    let (h, w) =
                        api.as_deref().map_or((0.0, 0.0), |a| (a.chr_height(slot), a.chr_width(slot)));
                    let size = if h < w { w } else { h };
                    let v = m.f32(obj + 0xdc);
                    m.set_f32(obj + 0xdc, size / 18.0 * v);
                    pc + 2
                }
                0x2000 => {
                    let group = oef2_get(m, file, 8, s16(m, pc, 2) as u32);
                    let sub = group_sub(m, group, s16(m, pc, 4));
                    oef2_set(m, file, 4, s16(m, pc, 6), sub);
                    pc + 8
                }
                _ => pc,
            }
        }
        // opu_part_run (dd): the object's part placed (its scaled place, its turn × 16 as whole angles, the
        // group's scale vector × +0xdc × w / 256, its colour) and stepped under its parent's matrix; a finished
        // part jumps (s16), else on.
        0xdd => {
            if m.u8(obj + 0xbb) != 3 {
                return Some(rel(pc, s16(m, pc, 2)));
            }
            let rec = m.u32(obj + 0xbc);
            if rec == 0 {
                log::error!("ET: opcode dd: the object has no part (dbg_printf)");
                return Some(pc + 4);
            }
            let w = m.f32(obj + 0x3c);
            log::trace!("ET: the part scale [0230fd50] = {} (no program reads it)", w * 0.003_906_25);
            let slot = m.u8(obj + object::TARGET);
            if m.u8(obj + 0xb3) & machine.part_masks[usize::from(slot)] == 0 {
                for k in 0..4 {
                    let c = u16::from(m.u8(obj + 0xc8 + k)) << 5;
                    m.set_u16(rec + 0x70 + k * 2, c);
                }
            } else {
                m.set_u32(rec + 0x70, 0);
                m.set_u32(rec + 0x74, 0);
            }
            for k in 0..3 {
                let v = m.u32(obj + 0x90 + k * 4);
                m.set_u32(rec + 0x40 + k * 4, v);
            }
            m.set_f32(rec + 0x4c, 1.0);
            let mut turn =
                [m.f32(obj + 0x30) * 16.0, m.f32(obj + 0x34) * 16.0, m.f32(obj + 0x38) * 16.0, 1.0];
            if m.u8(obj + 0xc0) & 1 != 0 {
                turn[1] = -turn[1];
            }
            for (k, v) in turn.iter().enumerate() {
                m.set_u32(rec + 0x50 + k as u32 * 4, ftol(*v) as u32);
            }
            let s = m.f32(obj + 0xdc) * w * 0.003_906_25;
            let src = (u32::from(m.u8(obj + 0xd4)) + 2) * 0x10 + m.u32(obj + 0xd0);
            for k in 0..4 {
                let v = m.f32(src + k * 4);
                m.set_f32(rec + 0x60 + k * 4, s * v);
            }
            let frame_m = part_matrix(m, rec);
            let parent = parent_matrix(machine, m, ctx, obj);
            let mut world = IDENTITY;
            for (k, v) in world.iter_mut().enumerate() {
                *v = m.f32(parent + k as u32 * 4);
            }
            let screen = if m.u8(obj + 0x19) & 0x80 == 0 {
                let mut s = IDENTITY;
                for (k, v) in s.iter_mut().enumerate() {
                    *v = m.f32(ctx + frame::VIEW2 + k as u32 * 4);
                }
                s
            } else {
                log::error!(
                    "GAP: ET opcode dd: the screen matrix of DAT 113fd50 (object +0x19 bit 7) is not kept"
                );
                machine.screen
            };
            let camera = mul(&world, &frame_m);
            // (opu_part_run 80b800 lends the particle runtime the instance's PS2 packet cursor [230fd2c] around
            // the part's step and keeps where it ends: packets the remaster's draws send nowhere.)
            let mats = PartMatrices { world, frame: frame_m, camera, view: camera, screen };
            if hooks.run_part(m, obj, &mats) { rel(pc, s16(m, pc, 2)) } else { pc + 4 }
        }
        // opu_part_kill (de): the object's part freed (the overlay's +0x54).
        0xde => {
            hooks.kill_part(m, obj);
            pc + 2
        }
        // opu_ffx (c0): the latch, the effect's ready, the motion level wait, the scene's draws.
        0xc0 => {
            let id = machine.binds[usize::from(m.u16(obj + object::BIND))].id;
            match m.u16(pc + 2) {
                1 => machine.latch = 1,
                2 => machine.latch = 0,
                3 => {
                    if machine.latch != 0 {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    }
                }
                4 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.effect_ready(id, 1);
                    }
                }
                5 => {
                    if api.as_deref().map_or(0, |a| a.motion_level(id)) < 1 {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    }
                }
                6 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.effect_ready(id, 0);
                    }
                }
                7 | 8 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.enable_draw(m.u16(pc + 2) == 7);
                    }
                }
                _ => return Some(pc),
            }
            pc + 4
        }
        // 4d (ope_flash): +0xa8 the operand; 0 the object a flash drawer (kind 4), drawn; 1 a screen flash of its
        // colour (+0x40.., each cut to 0..255, whole); 2 that flash at the frame's end (op_func_final_set 81c2a0).
        0x4d => {
            m.set_u16(obj + 0xa8, m.u16(pc + 2));
            match word & 0xf000 {
                0 => {
                    m.set_u8(obj + 0xbb, 4);
                    draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
                }
                0x1000 => {
                    let rgba = flash_colour(m, obj);
                    let magic = api.as_deref().and_then(|a| u32::try_from(a.magic_id()).ok());
                    machine.flashes.push((Flash::new(rgba, m.u8(pc + 2), m.u8(pc + 3), magic), false));
                }
                0x2000 => {
                    let eternal = machine.inside_eternal;
                    machine.final_call(0x60, Final::Flash { eternal, obj, pc });
                }
                _ => {}
            }
            pc + 4
        }
        // 44 (ope_draw): 0 a drawer of kind byte(pc+2) with +0xa8 / +0xaa the next words, drawn; 1 / 3 bits of
        // +0xc0 on / off; 2 a drawer of kind byte(pc+2) whose list (+0xa8) follows (s16(pc+4) words), drawn;
        // 4 not drawn (kind 0).
        0x44 => match word & 0xf000 {
            0 => {
                m.set_u8(obj + 0xbb, m.u8(pc + 2));
                m.set_u16(obj + 0xa8, m.u16(pc + 4));
                m.set_u16(obj + 0xaa, m.u16(pc + 6));
                draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
                pc + 8
            }
            0x1000 => {
                let v = m.u16(obj + 0xc0) | m.u16(pc + 2);
                m.set_u16(obj + 0xc0, v);
                pc + 4
            }
            0x2000 => {
                m.set_u8(obj + 0xbb, m.u8(pc + 2));
                m.set_u32(obj + 0xa8, pc + 6);
                draw_on(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
                pc + 6 + u32::from((s16(m, pc, 4) * 2) as u16)
            }
            0x3000 => {
                let v = m.u16(obj + 0xc0) & !m.u16(pc + 2);
                m.set_u16(obj + 0xc0, v);
                pc + 4
            }
            0x4000 => {
                m.set_u8(obj + 0xbb, 0);
                draw_off(m, ctx + frame::HEADER, m.u16(ctx + frame::OBJECT_INDEX));
                pc + 2
            }
            _ => pc,
        },
        // 6e (818110), 0 / 1: jump by s16(pc+6) when the object's angle at byte(pc+2) lies within its angle at
        // byte(pc+3) ± s16(pc+4) (7e7f60, 4096ths), else on.
        0x6e => match word & 0xf000 {
            0 | 0x1000 => {
                let a = m.f32(obj + u32::from(m.u8(pc + 2)));
                let c = f64::from(m.f32(obj + u32::from(m.u8(pc + 3))));
                let r = f64::from(s16(m, pc, 4) as f32);
                let hi = (r + c) as f32;
                let lo = (c - r) as f32;
                if super::plane::angle_between(a, lo, hi) { rel(pc, s16(m, pc, 6)) } else { pc + 8 }
            }
            _ => pc,
        },
        // 9c (80c940): fields of the object (or with 0x400 the numbered one, its number first) by the word's byte
        // offsets lo / hi: 0 hi·lo as one s16 offset set to the next s16 as a float; 1 lo ← hi; 2 lo and hi
        // swapped; 3 the object's lo ← the other's hi; 4 the other's hi ← the object's lo; 5 the other's lo ← −the
        // object's lo; with 0x200 the other's kind step after.
        0x9c => {
            let (target, p) = if word & 0x400 == 0 {
                (obj, pc)
            } else {
                (no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2)), pc + 2)
            };
            let w = m.u16(p + 2);
            let (lo, hi) = (u32::from(w & 0xff), u32::from(w >> 8));
            let next = match word & 0xf000 {
                0 => {
                    let v = s16(m, p, 4) as f32;
                    m.set_f32(rel(target, i32::from(w as i16)), v);
                    p + 6
                }
                0x1000 => {
                    let v = m.u32(target + hi);
                    m.set_u32(target + lo, v);
                    p + 4
                }
                0x2000 => {
                    let (a, b) = (m.u32(target + lo), m.u32(target + hi));
                    m.set_u32(target + lo, b);
                    m.set_u32(target + hi, a);
                    p + 4
                }
                0x3000 => {
                    let v = m.u32(target + hi);
                    m.set_u32(obj + lo, v);
                    p + 4
                }
                0x4000 => {
                    let v = m.u32(obj + lo);
                    m.set_u32(target + hi, v);
                    p + 4
                }
                0x5000 => {
                    let v = -m.f32(obj + lo);
                    m.set_f32(target + lo, v);
                    p + 4
                }
                _ => p,
            };
            // The kind step's own pc is not taken (the original returns the next one).
            if word & 0x200 != 0 {
                let kind = m.u8(target + object::KIND);
                kind_step_as(machine, m, ctx, obj, kind, next)?;
            }
            next
        }
        // a9 / ad (80c6a0): arithmetic on floats by byte offsets: without 0x800 dst[byte 4] = s16(2) op
        // src[byte 5], with it dst[byte 2] = dst[byte 3] op src[byte 4]; 0 +, 1 −, 2 ×, 3 ÷ (0 by 0); src and
        // dst the object, or with 0x400 src the numbered one (its number first) and dst it too (a9) or the
        // object (ad); with 0x200 dst's kind step on the object after.
        0xa9 | 0xad => {
            let (src, dst, p) = if word & 0x400 == 0 {
                (obj, obj, pc)
            } else {
                let other = no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2));
                (other, if op == 0xa9 { other } else { obj }, pc + 2)
            };
            let (a, b, at) = if word & 0x800 == 0 {
                (m.f32(src + u32::from(m.u8(p + 5))), s16(m, p, 2) as f32, m.u8(p + 4))
            } else {
                (m.f32(dst + u32::from(m.u8(p + 3))), m.f32(src + u32::from(m.u8(p + 4))), m.u8(p + 2))
            };
            let r = match word & 0xf000 {
                0 => Some(b + a),
                0x1000 => Some(a - b),
                0x2000 => Some(b * a),
                0x3000 => Some(if b == 0.0 { 0.0 } else { a / b }),
                _ => None,
            };
            if let Some(r) = r {
                m.set_f32(dst + u32::from(at), r);
            }
            if word & 0x200 != 0 {
                let kind = m.u8(dst + object::KIND);
                kind_step_as(machine, m, ctx, obj, kind, p + 6)?;
            }
            p + 6
        }
        // a4 (80c7c0): compare floats and go on when it holds, else jump by s16(pc+2) (with 0x200: wait here):
        // a = s16(6) and b = the field at u16(4), or with 0x800 a = byte 5's and b = byte 4's; of the object or
        // with 0x400 the numbered one (its number at pc+4, the operands two on). 0 a = b, 1 a ≠ b, 2 a < b, 3 a ≤
        // b, 4 a > b, 5 a ≥ b (going on; NaN fails 0, 2, 3 and holds 1, 4, 5).
        0xa4 => {
            let (other, q) = if word & 0x400 == 0 {
                (obj, pc)
            } else {
                (no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 4)), pc + 2)
            };
            let (a, b, len) = if word & 0x800 == 0 {
                (s16(m, q, 6) as f32, m.f32(other + u32::from(m.u16(q + 4))), 8)
            } else {
                (m.f32(other + u32::from(m.u8(q + 5))), m.f32(other + u32::from(m.u8(q + 4))), 6)
            };
            let on = match word & 0xf000 {
                0 => a == b,
                0x1000 => a != b,
                0x2000 => a < b,
                0x3000 => a <= b,
                0x4000 => {
                    !matches!(a.partial_cmp(&b), Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal))
                }
                0x5000 => a.partial_cmp(&b) != Some(std::cmp::Ordering::Less),
                _ => false,
            };
            if on {
                q + len
            } else if word & 0x200 == 0 {
                rel(pc, s16(m, pc, 2))
            } else {
                m.set_u8(ctx + frame::YIELD, 1);
                pc
            }
        }
        // opu_file (df), 0: the body's textures and palettes written to the debug host (host0:, which the game
        // cannot open): nothing; others stay.
        0xdf => {
            if m.u16(pc + 2) != 0 {
                return Some(pc);
            }
            log::trace!("ET: opcode df (the debug host's texture dump) writes nothing");
            pc + 10
        }
        // opu_matrix_etc (8a): the object's matrix (+0xc0) and the body it is on (its target): 1 the body's bone
        // matrix (opus_get_bone_matrix, its vector after); 2 +0xf0 its scaled place through it; 3 it under the
        // view; 4 its scaled place added to the translation (op_trans_m); 5 the body's root matrix times the
        // bone's; 8 the root times it.
        0x8a => {
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let sub = word & 0xf000;
            match sub {
                0x2000 => {
                    apply_point(m, obj + 0xf0, obj + 0xc0, obj + object::SCALED);
                    pc + 2
                }
                0x3000 => {
                    let r = mul(&get_mat(m, obj + 0xc0), &get_mat(m, ctx + frame::VIEW));
                    put_mat(m, obj + 0xc0, &r);
                    pc + 2
                }
                0x4000 => {
                    for k in 0..3u32 {
                        let v = m.f32(obj + 0xf0 + k * 4) + m.f32(obj + object::SCALED + k * 4);
                        m.set_f32(obj + 0xf0 + k * 4, v);
                    }
                    pc + 2
                }
                0x1000 | 0x5000 | 0x8000 => {
                    let Some(a) = api.as_deref().filter(|a| a.chr_root(handle).is_some()) else {
                        log::error!(
                            "GAP: ET opcode 8a {:x}: the body has no matrices (none, or none batched yet)",
                            sub >> 12
                        );
                        return Some(if sub == 0x8000 { pc + 2 } else { pc + 4 });
                    };
                    match sub {
                        0x1000 => {
                            bone_matrix(m, obj + 0xc0, a, handle, u32::from(m.u16(pc + 2)));
                            pc + 4
                        }
                        0x5000 => {
                            put_mat(m, ctx, &root_matrix(machine, m, ctx, a, handle));
                            bone_matrix(m, ctx + 0x40, a, handle, u32::from(m.u16(pc + 2)));
                            let r = mul(&get_mat(m, ctx), &get_mat(m, ctx + 0x40));
                            put_mat(m, obj + 0xc0, &r);
                            pc + 4
                        }
                        _ => {
                            let root = root_matrix(machine, m, ctx, a, handle);
                            put_mat(m, ctx, &root);
                            let r = mul(&root, &get_mat(m, obj + 0xc0));
                            put_mat(m, obj + 0xc0, &r);
                            pc + 2
                        }
                    }
                }
                // 6 (8053a0): the body's origin matrix the object's (+0xc0), clipping off.
                0x6000 => {
                    if handle != 0 {
                        let inst = m.u16(ctx + frame::HEADER + header::SLOT);
                        machine.set_org(m, api, handle, Some((inst, obj + 0xc0)));
                        if let Some(a) = api.as_deref_mut() {
                            a.set_chr_clip(handle, false);
                        }
                    }
                    pc + 2
                }
                // 7: the object's matrix times its angles' turn (op_rot_m on a unit matrix).
                0x7000 => {
                    let t = rot_m(&IDENTITY, angles3(m, obj + 0x30));
                    put_mat(m, ctx, &t);
                    let r = mul(&get_mat(m, obj + 0xc0), &t);
                    put_mat(m, obj + 0xc0, &r);
                    pc + 2
                }
                0 => {
                    log::error!(
                        "GAP: ET opcode 8a 0 (the parent's rigid inverse 705db0, the part matrix) is not ported"
                    );
                    pc + 4
                }
                _ => pc,
            }
        }
        // opu_rgba_map (90): the scene's render state (see SceneRender); every sub-op goes on two, the unknown
        // ones set the colour scale and stay.
        0x90 => {
            use crate::ppp::sdk::SceneRender as S;
            let sub = word & 0xf000;
            let f = |m: &Space, at: u32| m.f32(obj + at);
            let scale: [f32; 4] = std::array::from_fn(|k| {
                let v = (f64::from(f(m, 0x40 + 4 * k as u32)) * 0.0078125) as f32;
                let v = if v < 0.0 { 0.0 } else { v };
                if 1.0 < v { 1.0 } else { v }
            });
            let clut = |m: &Space| {
                let c: [f32; 3] =
                    std::array::from_fn(|k| (f64::from(f(m, 0x40 + 4 * k as u32)) * 0.00390625) as f32);
                let p: [f32; 3] = std::array::from_fn(|k| {
                    ((f64::from(f(m, 0x30 + 4 * k as u32)) * 0.0625) as f32 as f64 * 0.00390625) as f32
                });
                (c, p)
            };
            let (op, next) = match sub {
                0 => (S::ColourScale(scale), pc + 2),
                0x1000 => (S::MapColourFree, pc + 2),
                0x2000 => (S::Bright, pc + 2),
                0x3000 => (S::Dark, pc + 2),
                0x4000 => (S::Scissor, pc + 2),
                0x5000 => (S::Sky, pc + 2),
                0x6000 => (S::Background(std::array::from_fn(|k| f(m, 0x40 + 4 * k as u32))), pc + 2),
                0x7000 => (S::DrawMask(true), pc + 2),
                0x8000 => (S::DrawMask(false), pc + 2),
                0x9000 => {
                    let (c, p) = clut(m);
                    (S::Clut(c, p), pc + 2)
                }
                0xa000 => (S::ClutOff, pc + 2),
                0xb000 => {
                    let (c, p) = clut(m);
                    (S::ClutKeep(c, p), pc + 2)
                }
                _ => (S::ColourScale(scale), pc),
            };
            if let S::ColourScale(c) = op
                && let Some(a) = api.as_deref_mut()
            {
                a.set_light_colour([c[0], c[1], c[2]]);
            }
            if sub == 0x4000 {
                log::error!(
                    "GAP: ET opcode 90 4: the scissor's four values (the x87 operands lost) are not read"
                );
            }
            match api.as_deref_mut() {
                Some(a) => a.scene_render(op),
                None => log::error!(
                    "GAP: ET opcode 90 outside the battle (the field's scene render state) is not ported"
                ),
            }
            next
        }
        // opu_motion_local (1a): the body follows the object: its origin matrix (Ch_SetOrgMatrix) the object's +0xc0 made
        // from the body's scale (opus_rt_m_chara by +0x3c) turned by the angles (+0x30) and moved to the scaled
        // place (4: turned only), with 0x800 under the parent's matrix (2 / 5: that, as 0 / 4); 1 off; 6 as 0 with the
        // place set back by half of option point 1's offset (unless the body's height mode or the formation's special
        // flag); 7 a scale from +0x3c / +0x4c alone.
        0x1a => {
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let in_battle = m.u8(ctx + frame::IN_BATTLE) != 0;
            let inst = m.u16(ctx + frame::HEADER + header::SLOT);
            let mut word = word;
            let mut parent = (word & 0x800 != 0).then(|| parent_matrix(machine, m, ctx, obj));
            let sub = word & 0xf000;
            if sub == 0x2000 || sub == 0x5000 {
                parent = Some(parent_matrix(machine, m, ctx, obj));
                word = if sub == 0x2000 { 0x800 } else { 0x4800 };
                m.set_u16(ctx + frame::WORD, word);
            }
            let Some(a) = api.as_deref() else {
                log::error!("GAP: ET opcode 1a outside the battle (the field's bodies) is not ported");
                return Some(pc + 2);
            };
            let angles = angles3(m, obj + 0x30);
            let place = [m.f32(obj + 0x90), m.f32(obj + 0x94), m.f32(obj + 0x98)];
            let result = match sub {
                0 | 0x2000 | 0x4000 | 0x5000 => {
                    let sc = chara_scale(a, handle, slot, m.f32(obj + 0x3c), in_battle);
                    Some(if word & 0x4000 == 0 { rt_m(&sc, angles, place) } else { rot_m(&sc, angles) })
                }
                0x1000 => {
                    if handle != 0 {
                        machine.set_org(m, api, handle, None);
                        if let Some(a) = api.as_deref_mut() {
                            a.set_chr_clip(handle, true);
                        }
                    }
                    return Some(pc + 2);
                }
                0x6000 => {
                    let sc = chara_scale(a, handle, slot, m.f32(obj + 0x3c), in_battle);
                    put_mat(m, ctx + 0x100, &sc);
                    let mut f = rt_m(&sc, angles, place);
                    if let Some(p) = parent {
                        f = mul(&get_mat(m, p), &f);
                    }
                    let (e, off) = a.option_element(handle, 1).unwrap_or((0, [0.0, 0.0, 0.0, 1.0]));
                    let base = a.element_base(handle, e as u32).unwrap_or(IDENTITY);
                    put_mat(m, ctx + 0x80, &base);
                    let pt = point_through(&base, [off[0], off[1], off[2]]);
                    for (k, v) in pt.iter().enumerate() {
                        m.set_f32(ctx + 0xb0 + 4 * k as u32, *v);
                    }
                    // 800b40: kept when the body's height mode is set or the formation is special.
                    let kept = a.height_mode(slot) != 0 || a.formation_special();
                    if !kept {
                        let p5 = point_through(&sc, [pt[0], pt[1], pt[2]]);
                        let p4 = point_through(&f, [pt[0], pt[1], pt[2]]);
                        let d = |x: f32| f64::from(x);
                        f[12] = (d(f[12]) - (d(p4[0]) - d(f[12])) * 0.5) as f32;
                        f[14] = (d(f[14]) - (d(p4[2]) - d(f[14])) * 0.5) as f32;
                        f[13] = (d(p5[1]) * 0.5 + (d(f[13]) - (d(p4[1]) - d(f[13])) * 0.5)) as f32;
                        for k in 0..4u32 {
                            m.set_f32(ctx + 0x50 + k * 4, p5[k as usize]);
                            m.set_f32(ctx + 0x40 + k * 4, p4[k as usize]);
                        }
                    }
                    put_mat(m, obj + 0xc0, &f);
                    put_mat(m, ctx, &f);
                    if handle != 0 {
                        machine.set_org(m, api, handle, Some((inst, obj + 0xc0)));
                        if let Some(a) = api.as_deref_mut() {
                            a.set_chr_clip(handle, false);
                        }
                    }
                    return Some(pc + 2);
                }
                0x7000 => {
                    let k = |at: u32| (f64::from(m.f32(obj + at)) * 0.00390625 * 0.001) as f32;
                    let (sx, sy) = (k(0x3c), k(0x4c));
                    let mut sc = IDENTITY;
                    sc[0] = sx;
                    sc[5] = sy;
                    sc[10] = sx;
                    for (i, v) in [sx, sy, sx].into_iter().enumerate() {
                        m.set_f32(ctx + 0x40 + 4 * i as u32, v);
                    }
                    Some(rt_m(&sc, angles, place))
                }
                _ => None,
            };
            let Some(f) = result else { return Some(pc) };
            put_mat(m, ctx, &f);
            let out = match parent.filter(|_| word & 0x800 != 0) {
                Some(p) => mul(&get_mat(m, p), &f),
                None => f,
            };
            put_mat(m, obj + 0xc0, &out);
            if handle != 0 {
                machine.set_org(m, api, handle, Some((inst, obj + 0xc0)));
                if let Some(a) = api.as_deref_mut() {
                    a.set_chr_clip(handle, false);
                }
            }
            pc + 2
        }
        // opu_matrix_bone (aa): the object's matrix (+0xc0) on a bone of the body: its origin or root matrix times
        // the bone's (0: s16 operand, 1: the object's float at byte(pc+2)), times a 1000-scale turned by the angles
        // and moved to the place × 1000, the three axes normalised, under the view.
        0xaa => {
            let sub = word & 0xf000;
            let bone = match sub {
                0 => s16(m, pc, 2) as u32,
                0x1000 => ftol(m.f32(obj + u32::from(m.u8(pc + 2)))) as u32,
                _ => return Some(pc),
            };
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let Some(a) = api.as_deref() else {
                log::error!("GAP: ET opcode aa outside the battle (the field's bodies) is not ported");
                return Some(pc + 4);
            };
            put_mat(m, ctx, &root_matrix(machine, m, ctx, a, handle));
            bone_matrix(m, ctx + 0x40, a, handle, bone);
            let mut f = mul(&get_mat(m, ctx), &get_mat(m, ctx + 0x40));
            let mut big = IDENTITY;
            for i in [0, 5, 10] {
                big[i] = 999.999_94;
            }
            let at: [f32; 3] = std::array::from_fn(|k| m.f32(obj + 0x90 + 4 * k as u32) * 999.999_94);
            let big = rt_m(&big, angles3(m, obj + 0x30), at);
            f = mul(&f, &big);
            // The three axes to unit length (the length's sqrt plus vf00.x, 1 / that); each column's w the VU
            // temporary's (0 here).
            for c in 0..3 {
                let v = [f[c * 4], f[c * 4 + 1], f[c * 4 + 2]];
                let sq = ((f64::from(v[2] * v[2]) + f64::from(v[1] * v[1])) as f32 as f64
                    + f64::from(v[0]) * f64::from(v[0])) as f32;
                let len = (f64::from(sq).sqrt() as f32) + 0.0;
                let inv = 1.0 / len;
                f[c * 4] = inv * v[0];
                f[c * 4 + 1] = v[1] * inv;
                f[c * 4 + 2] = inv * v[2];
                f[c * 4 + 3] = 0.0;
            }
            put_mat(m, ctx, &f);
            let out = mul(&get_mat(m, ctx + frame::VIEW), &f);
            put_mat(m, obj + 0xc0, &out);
            pc + 4
        }
        // opu_encount (84): the battle transition's broken screen.
        0x84 => return machine.encount(m, ctx, pc, hooks),
        // 6f (81c4f0): the file's models' drawing words: 4 one's, 6 a range's, from the eight bytes at pc + s16.
        0x6f => {
            let file = m.u32(ctx + frame::HEADER + header::FILES + u32::from(m.u8(obj + object::FILE)) * 4);
            let first = u32::from(m.u16(pc + 2));
            match word & 0xf000 {
                0x4000 => {
                    let at = rel(pc, s16(m, pc, 4));
                    let words = [m.u32(at), m.u32(at + 4)];
                    model_words(machine, m, oef2_at(m, file, 4, first), words);
                    pc + 6
                }
                0x6000 => {
                    // The range's second word is the first one's sign.
                    let at = rel(pc, s16(m, pc, 6));
                    let word = m.u32(at);
                    for n in first as i32..=s16(m, pc, 4) {
                        let model = oef2_at(m, file, 4, n as u32);
                        if model != 0 {
                            model_words(machine, m, model, [word, ((word as i32) >> 31) as u32]);
                        }
                    }
                    pc + 8
                }
                _ => {
                    log::error!(
                        "GAP: ET opcode 6f {:x} (a model copied, freed or drawn) is not ported",
                        word >> 12
                    );
                    return None;
                }
            }
        }
        // ab (808380): the PS2's frame and depth buffer copies: nothing is left of them.
        0xab => match word & 0xf000 {
            0x1000 => {
                if matches!(machine.magic, 0x11b | 0x1a6) {
                    log::error!("GAP: ET opcode ab 1 of magics 0x11b / 0x1a6 (644c40) is not ported");
                }
                pc + 4
            }
            0x2000 | 0x6000 => pc + 2,
            0x3000 => pc + 2,
            0x4000 | 0x5000 => pc + 0x12,
            0x7000 => pc + 4,
            0 => {
                m.set_u32(ctx + 0x354, 0);
                pc + 10
            }
            _ => pc,
        },
        // 28 (808000 pppSetFpTex): the body's colours. 1 its meshes in HSVPass, 2 / 5 the shift (+0x40 the hue, +0x44
        // the saturation, +0x48 the value, +0x3c the alpha; 2 not on a stone body), 3 off; the palettes and images it
        // changes (0, 4, 6 those alone) are the PS2 models'.
        0x28 => {
            let sub = word & 0xf000;
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let stone = machine.status_stone(handle) != 0;
            if let Some(a) = api.as_deref_mut() {
                // (Rikku's weapon with her.)
                let weapon = if slot == 6 { a.weapon_handle(6, 0) } else { 0 };
                let bodies = [handle, weapon].into_iter().filter(|&h| h != 0);
                match sub {
                    0x1000 => {
                        a.clut_copy(handle, true);
                        if !stone {
                            bodies.for_each(|h| a.hsv_make(h));
                        }
                    }
                    0x2000 | 0x5000 if sub == 0x5000 || !stone => {
                        let v = [0x40, 0x44, 0x48, 0x3c].map(|k| ftol(m.f32(obj + k)));
                        bodies.for_each(|h| a.hsv_set(h, v[0], v[1], v[2], v[3]));
                    }
                    0x3000 => a.clut_copy(handle, false),
                    _ => {}
                }
            }
            match sub {
                0 | 0x6000 => pc + 4,
                0x4000 => pc + 6,
                0x1000 | 0x2000 | 0x3000 | 0x5000 => pc + 2,
                _ => pc,
            }
        }
        // 82 (804270): the body in pieces ([`super::pieces`]): 0 broken by the numbers at pc + s16 (waiting for one of the
        // three places), 1 a step and the draw with the battle held, 2 let go.
        0x82 => {
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let taken = m.u8(ctx + 0x33b);
            match word & 0xf000 {
                0 => {
                    let Some(k) = (0..3u32).find(|k| taken >> k & 1 == 0) else {
                        m.set_u8(ctx + frame::YIELD, 1);
                        return Some(pc);
                    };
                    m.set_u8(ctx + 0x33b, taken | 1 << k);
                    m.set_u8(obj + 0xad, k as u8);
                    let in_battle = m.u8(ctx + frame::IN_BATTLE) != 0;
                    let at = rel(pc, s16(m, pc, 2));
                    let numbers = std::array::from_fn(|i| m.u16(at + 2 * i as u32) as i16);
                    let Some(a) = api.as_deref_mut() else {
                        log::error!(
                            "GAP: ET opcode 82 outside the battle (the field's bodies) is not ported"
                        );
                        return Some(pc + 4);
                    };
                    a.set_texture_base(handle, false, -1, 0x3c00);
                    a.set_texture_base(handle, true, -1, 12000);
                    a.set_calc_norm(handle, true);
                    let size = chara_scale(a, handle, slot, m.f32(obj + 0x3c), in_battle);
                    let place = [m.f32(obj + 0x90), m.f32(obj + 0x94), m.f32(obj + 0x98)];
                    let body = rt_m(&size, angles3(m, obj + 0x30), place);
                    let ground = if slot <= 0x1e { a.chr_ground(handle) } else { 0.0 };
                    match a.standing_mesh(handle) {
                        Some(s) => {
                            let middle = a.chr_point(handle, 0x10);
                            machine.broken[k as usize] = Some(Box::new(super::pieces::Broken::new(
                                &s,
                                &body,
                                middle,
                                ground,
                                numbers,
                                hooks.vu(),
                            )));
                        }
                        None => log::error!("GAP: ET opcode 82: body {handle:#x} has no mesh to break"),
                    }
                    pc + 4
                }
                0x1000 => {
                    let k = usize::from(m.u8(obj + 0xad)).min(2);
                    let paused = m.u16(ctx + 0x212) != 0;
                    match machine.broken[k].as_mut().map(|b| (b.over, b.step(paused, obj))) {
                        Some((_, Some(d))) => {
                            hooks.release_render(crate::ppp::RenderCall::Pieces(Box::new(d)));
                        }
                        Some((over, None)) => m.set_u16(obj + 0xb0, m.u16(obj + 0xb0) | over),
                        None => {}
                    }
                    if let Some(a) = api.as_deref_mut() {
                        a.set_hold_switch(true);
                    }
                    m.set_u8(obj + object::MOTION_FLAGS, m.u8(obj + object::MOTION_FLAGS) | 1);
                    pc + 2
                }
                0x2000 => {
                    let k = u32::from(m.u8(obj + 0xad)).min(2);
                    machine.broken[k as usize] = None;
                    m.set_u8(ctx + 0x33b, taken & !(1 << k));
                    m.set_u8(obj + object::MOTION_FLAGS, m.u8(obj + object::MOTION_FLAGS) & !1);
                    if let Some(a) = api.as_deref_mut() {
                        a.set_texture_base(handle, false, -1, -1);
                        a.set_texture_base(handle, true, -1, -1);
                        if taken & !(1 << k) == 0 {
                            a.set_hold_switch(false);
                        }
                    }
                    pc + 2
                }
                _ => pc,
            }
        }
        // 89 (803c00 opu_mdc): a copy of the body's PS2 mesh of the effect's own (0 made, 1 freed, 2 / 6 drawn); 4 the
        // body's texture records and palettes put back, 5 its textures loaded again (the PS2 models').
        0x89 => return super::mdc::opu_mdc(machine, m, ctx, pc, word, api, hooks),
        // a8 (opu_ffxlight): the scene's lights (0 kept, 1 put back, 2 from up to four objects) and its focus (3 off, 4 as
        // it was).
        0xa8 => return super::scene_ops::lights(machine, m, ctx, obj, pc, word, api),
        // d2 (819a20): the parts of one of the object's vectors negated (bits 12..15), with bit 15 of the operand the
        // place's (+0x90) as well.
        0xd2 => {
            const VECTORS: [u32; 16] =
                [0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0, 0, 0x1000, 0, 0x1000, 0, 0x1000, 0, 0x1000, 0];
            let which = m.u16(pc + 2);
            let v = obj + VECTORS[usize::from(which & 0xf)];
            let place = which & 0x8000 != 0;
            for k in (0..4u32).filter(|k| word & 0x1000 << k != 0) {
                m.set_f32(v + 4 * k, 0.0 - m.f32(v + 4 * k));
                if place && k < 3 {
                    let at = obj + 0x90 + 4 * k;
                    m.set_f32(at, 0.0 - m.f32(at));
                }
            }
            pc + 4
        }
        // d3 (804b70): 0 the body's draw situation, 1 the characters of one drawn here, 2 / 3 its clip on / off.
        0xd3 => {
            let body = machine.chr(m.u8(obj + object::TARGET), api);
            match word & 0xf000 {
                0 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.set_draw_situation(body, m.u8(pc + 2));
                    }
                    pc + 4
                }
                0x1000 => {
                    // (Ch_SysDrawSetSituation, as [`Effect::draw_situation`]; the context it keeps and puts back is
                    // the PS2 draw's.)
                    let situation = m.u8(pc + 2);
                    if situation != 0 {
                        machine.characters_apart = true;
                        hooks.release_render(crate::ppp::RenderCall::Situation(situation));
                    }
                    pc + 4
                }
                0x2000 | 0x3000 => {
                    if let Some(a) = api.as_deref_mut() {
                        a.set_chr_clip(body, word & 0xf000 == 0x2000);
                    }
                    pc + 2
                }
                _ => pc,
            }
        }
        // fe (opu_dvd): a character model of the effect's own, read (0, 1 waited for; 2, 3 its motions), made (4), let
        // go (5).
        0xfe => return super::scene_ops::own_body(machine, m, pc, api),
        // 39 (opu_debug_check): the effect camera by the word's top nibble.
        0x39 => return effect_camera(machine, m, ctx, pc, word, api),
        _ => {
            log::error!("GAP: ET opcode {op:#04x} (word {word:#06x}) is not ported");
            return None;
        }
    })
}

/// a69de0: the drawing words (+8, +0xc) of a model's batches (not for magics 0x94, 0x239 and 0xd0).
fn model_words(machine: &Machine, m: &mut Space, model: u32, words: [u32; 2]) {
    if !matches!(machine.magic, 0x94 | 0x239 | 0xd0) {
        batch_words(m, model, words);
    }
}

/// The drawing words of a model's batches.
pub(crate) fn batch_words(m: &mut Space, model: u32, words: [u32; 2]) {
    const VERTEX_SIZES: [u32; 8] = [20, 28, 32, 40, 24, 32, 40, 48];
    let mut at = model + 0x20;
    while m.u8(at + 1) != 0xff {
        m.set_u32(at + 8, words[0]);
        m.set_u32(at + 0xc, words[1]);
        let n = i32::from(m.u16(at + 2) as i16) as u32;
        at = at.wrapping_add(0x10).wrapping_add(n.wrapping_mul(VERTEX_SIZES[usize::from(m.u8(at + 1) & 7)]));
    }
}

/// The frame's effect camera handle (+0x35c) and its two points: the eye at +0, the focus at +0x10.
const EFFECT_CAMERA: u32 = 0x35c;
const EYE: u32 = 0;
const FOCUS: u32 = 0x10;

/// Three floats (an object's angles, 4096 a turn).
fn angles3(m: &Space, at: u32) -> [f32; 3] {
    [m.f32(at), m.f32(at + 4), m.f32(at + 8)]
}

/// op_rot_m (7e9530): `m` turned about z, then y, then x by the angles.
pub(super) fn rot_m(mx: &Mat, a: [f32; 3]) -> Mat {
    turn(&turn(&turn(mx, b'z', a[2]), b'y', a[1]), b'x', a[0])
}

/// op_rt_m (7e9850): op_rot_m, then the translation moved by `t`.
pub(super) fn rt_m(mx: &Mat, a: [f32; 3], t: [f32; 3]) -> Mat {
    let mut r = rot_m(mx, a);
    for k in 0..3 {
        r[12 + k] += t[k];
    }
    r
}

/// opus_rt_m_chara (8062c0) without turn or move: the body's scale (in a battle the record slot's) × its model
/// size × f / 256000 on the diagonal (opus_local_get).
pub(super) fn chara_scale(a: &(dyn EffectApi + '_), handle: u32, slot: u8, f: f32, in_battle: bool) -> Mat {
    let s = a.chr_scale(handle, slot, in_battle);
    let k = (f64::from(a.data_scale(handle)) * f64::from(f) * 0.0010000000474974513 * 0.00390625) as f32;
    let mut out = [0.0; 16];
    out[0] = s[0] * k;
    out[5] = s[1] * k;
    out[10] = s[2] * k;
    out[15] = 1.0;
    out
}

/// A colour from four floats as the original packs it: each cut to 255 (NaN to 255), then to at least 0, whole.
fn colour_bytes(m: &Space, at: u32) -> [u8; 4] {
    std::array::from_fn(|k| {
        let v = m.f32(at + 4 * k as u32);
        let v = if v < 255.0 { v } else { 255.0 };
        let v = if 0.0 < v { v } else { 0.0 };
        ftol(v) as u8
    })
}

/// op_rtp_w1 (7e9b50)(matrix, v): `v` (w 1) through the matrix, x / y / z over its w (each stored single), and all
/// four × 16, whole.
pub(super) fn rtp_w1(mx: &Mat, v: [f32; 4]) -> [i32; 4] {
    let d = f64::from;
    let p = |c: usize| (d(v[2]) * d(mx[8 + c]) + d(v[1]) * d(mx[4 + c]) + d(v[0]) * d(mx[c])) as f32;
    let w = (d(mx[15]) + d(p(3))) as f32;
    let k = (1.0 / d(w)) as f32;
    let x = (d(k) * (d(p(0)) + d(mx[12]))) as f32;
    let y = ((d(mx[13]) + d(p(1))) * d(k)) as f32;
    let z = (d(k) * (d(mx[14]) + d(p(2)))) as f32;
    [x, y, z, w].map(|c| ftol_wide(d(c) * 16.0))
}

/// op_vector_m (7ea760)(place, dir): a look matrix: row 0 |up × dir| (up (0, 1, 0), or (0, 0, 1) for a dir with
/// no x and z), row 2 |dir|, row 1 row 2 × row 0, their w 0; row 3 the place, w 1 (FFXSamp0TransMatrix).
fn vector_m(place: [f32; 3], dir: [f32; 4]) -> Mat {
    use crate::chr::elements::normalize;
    let d = f64::from;
    let cross = |a: [f32; 4], b: [f32; 4]| {
        [
            (d(a[1]) * d(b[2]) - d(b[1]) * d(a[2])) as f32,
            (d(b[0]) * d(a[2]) - d(b[2]) * d(a[0])) as f32,
            (d(b[1]) * d(a[0]) - d(a[1]) * d(b[0])) as f32,
            0.0,
        ]
    };
    let up =
        if dir[0].to_bits() | dir[2].to_bits() == 0 { [0.0, 0.0, 1.0, 1.0] } else { [0.0, 1.0, 0.0, 1.0] };
    let row0 = normalize(cross(up, dir));
    let row2 = normalize(dir);
    let row1 = cross(row2, row0);
    let mut out = IDENTITY;
    out[0..3].copy_from_slice(&row0[..3]);
    out[3] = 0.0;
    out[4..7].copy_from_slice(&row1[..3]);
    out[7] = 0.0;
    out[8..11].copy_from_slice(&row2[..3]);
    out[11] = 0.0;
    out[12..15].copy_from_slice(&place);
    out
}

/// 16 floats at `at` as a matrix / a matrix put there.
pub(super) fn get_mat(m: &Space, at: u32) -> Mat {
    std::array::from_fn(|i| m.f32(at + 4 * i as u32))
}
fn put_mat(m: &mut Space, at: u32, v: &Mat) {
    for (i, x) in v.iter().enumerate() {
        m.set_f32(at + 4 * i as u32, *x);
    }
}

/// 7e79a0 on values: the matrix applied to the point (w 1), each lane's three products summed (z, y, x) and
/// stored, then the translation added.
pub(super) fn point_through(mx: &Mat, p: [f32; 3]) -> [f32; 4] {
    let p = p.map(f64::from);
    std::array::from_fn(|i| {
        let s =
            ((p[2] * f64::from(mx[8 + i]) + p[1] * f64::from(mx[4 + i])) + p[0] * f64::from(mx[i])) as f32;
        (f64::from(mx[12 + i]) + f64::from(s)) as f32
    })
}

/// op_mul_m33 (7e8b00)(a, b): the first three columns `a`'s three times `b`'s (their x, y, z), each lane summed in
/// the original's order (the third column's first two products stored first); the fourth `b`'s.
fn mul_m33(a: &Mat, b: &Mat) -> Mat {
    let a = a.map(f64::from);
    let bd = b.map(f64::from);
    let mut out = *b;
    for i in 0..4 {
        let c0 = match i {
            0 => (bd[1] * a[4] + bd[0] * a[0]) + a[8] * bd[2],
            1 => (a[5] * bd[1] + a[1] * bd[0]) + bd[2] * a[9],
            2 => (a[10] * bd[2] + a[6] * bd[1]) + a[2] * bd[0],
            _ => (bd[0] * a[3] + a[7] * bd[1]) + a[11] * bd[2],
        };
        out[i] = c0 as f32;
        out[4 + i] = ((bd[6] * a[8 + i] + bd[5] * a[4 + i]) + bd[4] * a[i]) as f32;
        let t = if i == 3 { bd[8] * a[3] + bd[9] * a[7] } else { bd[9] * a[4 + i] + bd[8] * a[i] } as f32;
        out[8 + i] = (f64::from(t) + bd[10] * a[8 + i]) as f32;
    }
    out
}

/// 7e79a0 (Ch_GetRootGlobalMatrix): `out` = the matrix at `mat` applied to the point at `v` (w 1): each lane the
/// three products summed (z, y, x) and stored, then the translation added.
fn apply_point(m: &mut Space, out: u32, mat: u32, v: u32) {
    let mx = get_mat(m, mat);
    let r = point_through(&mx, [m.f32(v), m.f32(v + 4), m.f32(v + 8)]);
    for (i, x) in r.iter().enumerate() {
        m.set_f32(out + 4 * i as u32, *x);
    }
}

/// 805400: the body's origin matrix (Ch_GetOrgMatrix, +0x10c) when it has one, else its root matrix (+0x1d0).
pub(super) fn root_matrix(
    machine: &Machine,
    m: &Space,
    ctx: u32,
    a: &(dyn EffectApi + '_),
    handle: u32,
) -> Mat {
    let slot = m.u16(ctx + frame::HEADER + header::SLOT);
    machine.org(m, slot, handle, a).or_else(|| a.chr_root(handle)).unwrap_or(IDENTITY)
}

/// opus_get_bone_matrix (805430)(out, body, bone): bone < 0x8000: the element's base matrix and a zero vector
/// after it (out + 0x40); with 0x8000 option point (bone & 0xff)'s element's base matrix with its translation the
/// point's offset through it (the vector after it kept).
pub(super) fn bone_matrix(m: &mut Space, out: u32, a: &(dyn EffectApi + '_), handle: u32, bone: u32) {
    if bone & 0x8000 == 0 {
        let b = a.element_base(handle, bone).unwrap_or_else(|| {
            log::error!("GAP: ET bone {bone:#x}: no element matrix (past the body's last element)");
            IDENTITY
        });
        put_mat(m, out, &b);
        for i in 0..4 {
            m.set_f32(out + 0x40 + i * 4, 0.0);
        }
    } else {
        let (e, off) = a.option_element(handle, bone & 0xff).unwrap_or((0, [0.0, 0.0, 0.0, 1.0]));
        let b = a.element_base(handle, e as u32).unwrap_or(IDENTITY);
        put_mat(m, out, &b);
        let s: [f32; 4] = std::array::from_fn(|i| {
            let t = ((f64::from(off[2]) * f64::from(b[8 + i]) + f64::from(off[1]) * f64::from(b[4 + i]))
                + f64::from(off[0]) * f64::from(b[i])) as f32;
            (f64::from(b[12 + i]) + f64::from(t)) as f32
        });
        for (i, x) in s.iter().enumerate() {
            m.set_f32(out + 0x30 + 4 * i as u32, *x);
        }
    }
}

/// Four floats at `at`.
fn vec4(m: &Space, at: u32) -> [f32; 4] {
    std::array::from_fn(|i| m.f32(at + 4 * i as u32))
}

/// __ftol2 on a wide value: toward zero, the low word of the 64-bit result.
fn ftol_wide(x: f64) -> i32 {
    x.trunc() as i64 as i32
}

/// op_2p_m (7e7330)(a, b): the look matrix (op_vector_m) at `a` along b − a (its w 1).
fn two_point_m(a: [f32; 4], b: [f32; 4]) -> Mat {
    let way = [b[0] - a[0], b[1] - a[1], b[2] - a[2], 1.0];
    vector_m([a[0], a[1], a[2]], way)
}

/// 7ea2d0(coeffs, points, n): the path's knots at `coeffs` (0, then the running sum of the chord lengths between
/// the points (0x10 apart), over the whole; all 0 for a path of no length) and after them the three axes' tables
/// (op_spline_xyz_table), n floats each.
pub(crate) fn spline_tables(m: &mut Space, coeffs: u32, points: u32, n: i32) {
    let count = n.max(0) as usize;
    let p = |m: &Space, i: usize, axis: u32| m.f32(points + i as u32 * 0x10 + axis * 4);
    let places: Vec<[f32; 3]> = (0..count).map(|i| [0, 1, 2].map(|axis| p(m, i, axis))).collect();
    let t = spline_knots(&places);
    for (i, v) in t.iter().take(count).enumerate() {
        m.set_f32(coeffs + 4 * i as u32, *v);
    }
    for axis in 0..3u32 {
        let y: Vec<f32> = places.iter().map(|p| p[axis as usize]).collect();
        let table = spline_xyz_table(&t[..count], &y);
        let at = coeffs + (axis + 1) * count as u32 * 4;
        for (i, v) in table.into_iter().enumerate() {
            m.set_f32(at + 4 * i as u32, v);
        }
    }
}

/// A path through points with its tables, for a driver that keeps them itself (the same as [`spline_tables`] and
/// [`spline_point`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SplinePath {
    knots: Vec<f32>,
    values: [Vec<f32>; 3],
    tables: [Vec<f32>; 3],
}

impl SplinePath {
    pub(crate) fn new(points: &[[f32; 4]]) -> SplinePath {
        let places: Vec<[f32; 3]> = points.iter().map(|p| [p[0], p[1], p[2]]).collect();
        let knots = spline_knots(&places);
        let values: [Vec<f32>; 3] = std::array::from_fn(|axis| places.iter().map(|p| p[axis]).collect());
        let tables = std::array::from_fn(|axis| spline_xyz_table(&knots[..places.len()], &values[axis]));
        SplinePath { knots, values, tables }
    }

    pub(crate) fn at(&self, s: f32) -> [f32; 3] {
        std::array::from_fn(|axis| spline_xyz(s, &self.values[axis], &self.knots, &self.tables[axis]))
    }
}

/// A path's knots: 0, then the running sum of the chord lengths between the points, over the whole.
fn spline_knots(p: &[[f32; 3]]) -> Vec<f32> {
    let count = p.len();
    let mut t = vec![0.0f32; count.max(1)];
    for i in 1..count {
        let dx = p[i][0] - p[i - 1][0];
        let dy = p[i][1] - p[i - 1][1];
        let dz = p[i][2] - p[i - 1][2];
        let d = f64::from;
        let len = (d(dx) * d(dx) + d(dy) * d(dy) + d(dz) * d(dz)).sqrt() as f32;
        t[i] = (f64::from(len) + f64::from(t[i - 1])) as f32;
    }
    if count > 1 {
        let total = t[count - 1];
        if total == 0.0 {
            t[1..].fill(0.0);
        } else {
            for v in &mut t[1..count] {
                *v /= total;
            }
        }
    }
    t
}

/// op_spline_xyz_table (7e9f20)(table, knots, values, n): the natural cubic spline's second-derivative table
/// (both ends 0) by the forward sweep and back substitution, a step of no width (or a 0 pivot) giving 0. (For
/// fewer than 3 points the original reads its scratch past the steps; those tables are never used, the path being
/// then a point or a line.)
fn spline_xyz_table(t: &[f32], y: &[f32]) -> Vec<f32> {
    let n = t.len();
    let mut table = vec![0.0f32; n];
    if n < 3 {
        return table;
    }
    let mut h = vec![0.0f32; n];
    let mut d = vec![0.0f32; n + 1];
    for i in 0..n - 1 {
        h[i] = t[i + 1] - t[i];
        d[i + 1] = if h[i] == 0.0 { 0.0 } else { (y[i + 1] - y[i]) / h[i] };
    }
    table[1] = ((f64::from(d[2]) - f64::from(d[1])) - f64::from(h[0]) * f64::from(table[0])) as f32;
    d[1] = (t[2] - t[0]) * 2.0;
    for j in 0..n.saturating_sub(3) {
        let f = if d[1 + j] != 0.0 { h[1 + j] / d[1 + j] } else { 0.0 };
        table[2 + j] =
            ((f64::from(d[3 + j]) - f64::from(d[2 + j])) - f64::from(f) * f64::from(table[1 + j])) as f32;
        d[2 + j] = (f64::from(t[3 + j] - t[1 + j]) * 2.0 - f64::from(h[1 + j]) * f64::from(f)) as f32;
    }
    table[n - 2] = (f64::from(table[n - 2]) - f64::from(h[n - 2]) * f64::from(table[n - 1])) as f32;
    for i in (1..=n - 2).rev() {
        table[i] = if h[i] == 0.0 || d[i] == 0.0 {
            0.0
        } else {
            ((f64::from(table[i]) - f64::from(table[i + 1]) * f64::from(h[i])) / f64::from(d[i])) as f32
        };
    }
    table
}

/// op_spline_draw_path3 (7ea120)(out, s, points, coeffs, n): the path's place at `s` (0 to 1), each axis by
/// op_spline_xyz over the knots and that axis's table.
pub(crate) fn spline_point(m: &Space, s: f32, points: u32, coeffs: u32, n: i32) -> [f32; 3] {
    let count = n.max(0) as usize;
    let read = |at: u32| (0..count).map(|i| m.f32(at + 4 * i as u32)).collect::<Vec<f32>>();
    let t = read(coeffs);
    std::array::from_fn(|axis| {
        let y: Vec<f32> = (0..count).map(|i| m.f32(points + i as u32 * 0x10 + axis as u32 * 4)).collect();
        let table = read(coeffs + (axis as u32 + 1) * count as u32 * 4);
        spline_xyz(s, &y, &t, &table)
    })
}

/// op_spline_xyz (7e9e20)(s, values, knots, table, n): one point the value, two the line between them, else the
/// cubic on the step holding `s` (a binary search of the knots; one of no width its first value).
fn spline_xyz(s: f32, y: &[f32], t: &[f32], table: &[f32]) -> f32 {
    let n = y.len();
    match n {
        0 => return 0.0,
        1 => return y[0],
        2 => return ((f64::from(y[1]) - f64::from(y[0])) * f64::from(s) + f64::from(y[0])) as f32,
        _ => {}
    }
    let (mut lo, mut hi) = (0usize, n - 1);
    while lo < hi {
        let mid = (hi + lo) / 2;
        if t[mid] < s {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let i = lo.saturating_sub(1);
    let h = t[i + 1] - t[i];
    let u = s - t[i];
    if h == 0.0 {
        return y[i];
    }
    let d = f64::from;
    let (m0, m1) = (d(table[i]), d(table[i + 1]));
    let (h, u) = (d(h), d(u));
    ((((d(y[i + 1]) - d(y[i])) / h - (m0 + m0 + m1) * h) + u * (m0 * 3.0 + (u * (m1 - m0)) / h)) * u
        + d(y[i])) as f32
}

/// op_xyz_scale (7ea850): `dst`'s x, y, z = `src`'s × k (w kept).
fn xyz_scale(m: &mut Space, dst: u32, src: u32, k: f32) {
    for i in 0..3 {
        let v = m.f32(src + 4 * i) * k;
        m.set_f32(dst + 4 * i, v);
    }
}

/// A camera roll from the object's whole angle (4096 a turn): v · π / 2048 as the original rounds it.
fn camera_roll(v: f32) -> f32 {
    (f64::from(v) * 3.141592025756836 * 0.00048828125) as f32
}

/// A screen distance from the object's: v + 1024.
fn camera_distance(v: f32) -> f32 {
    (f64::from(v) + 1024.0) as f32
}

/// The frame's eye (the object's scaled place) and focus (the numbered object's scaled place, or with 0 the
/// object's place / 16); the numbered object.
fn eye_and_focus(machine: &Machine, m: &mut Space, ctx: u32, obj: u32, n: u16) -> Option<u32> {
    xyz_scale(m, ctx + EYE, obj + object::SCALED, 1.0);
    if n == 0 {
        xyz_scale(m, ctx + FOCUS, obj + object::PLACE, 0.0625);
        None
    } else {
        let found = no_get(machine, m, ctx + frame::HEADER, obj, n);
        xyz_scale(m, ctx + FOCUS, found + object::SCALED, 1.0);
        Some(found)
    }
}

/// opu_debug_check (8157a0), opcode 39: 0 the effect camera at the eye and focus (with the remaster's fixes for
/// some magic and formations), its roll (+0x4c) and screen distance (+0x3c); 1 taken, 2 let go; 3 the screen's
/// shake offsets from the scaled place; 4 / 5 the eye's / focus's output (MsCameraGetPosNow) as the scaled place
/// and × 16 the velocity; 6 screen distance and roll from the operands; 7 the effect's own view at the eye and
/// focus, 8 off; 9 the camera limit on (0x1000 + the operand) and applied, 10 off.
fn effect_camera(
    machine: &mut Machine,
    m: &mut Space,
    ctx: u32,
    pc: u32,
    word: u16,
    api: &mut Option<&mut (dyn EffectApi + '_)>,
) -> Option<u32> {
    let obj = m.u32(ctx + frame::OBJECT);
    let h = m.u32(ctx + EFFECT_CAMERA);
    let n = m.u16(pc + 2);
    let sub = word >> 12;
    let Some(a) = api.as_deref_mut() else {
        log::error!("GAP: ET opcode 39 {sub} outside the battle (the field's effect camera) is not ported");
        return None;
    };
    match sub {
        0 => {
            let magic = a.magic_id();
            let label = a.battle_label();
            let found = eye_and_focus(machine, m, ctx, obj, n);
            remaster_camera_fix(m, ctx, obj, found, magic, label);
            let eye = vec4(m, ctx + EYE);
            let focus = vec4(m, ctx + FOCUS);
            a.camera_set_vec(h, 1, eye);
            a.camera_set_vec(h, 0, focus);
            a.camera_set_roll(h, camera_roll(m.f32(obj + 0x4c)));
            a.camera_set_distance(h, camera_distance(m.f32(obj + 0x3c)));
        }
        1 => {
            let h = a.effect_camera_open();
            m.set_u32(ctx + EFFECT_CAMERA, h);
        }
        2 => {
            a.effect_camera_close(h);
            m.set_u32(ctx + EFFECT_CAMERA, 0);
        }
        3 => a.screen_offset(m.u32(obj + object::SCALED), m.u32(obj + object::SCALED + 4)),
        4 | 5 => {
            let v = a.camera_shown(u32::from(sub == 4));
            for (i, x) in v.into_iter().enumerate() {
                m.set_f32(obj + object::SCALED + 4 * i as u32, x);
            }
            xyz_scale(m, obj + 0x40, obj + object::SCALED, 16.0);
        }
        6 => {
            let roll = s16(m, pc, 4);
            a.camera_set_distance(h, camera_distance(n as i16 as f32));
            a.camera_set_roll(h, camera_roll(roll as f32));
            return Some(pc + 6);
        }
        7 => {
            eye_and_focus(machine, m, ctx, obj, n);
            let (focus, eye) = (vec4(m, ctx + FOCUS), vec4(m, ctx + EYE));
            a.effect_view(focus, eye, camera_distance(m.f32(obj + 0x3c)), camera_roll(m.f32(obj + 0x4c)));
        }
        8 => a.effect_view_off(),
        9 => {
            machine.camera_limit = n.wrapping_add(0x1000) as i16;
            camera_limit(machine, m, ctx, a);
        }
        10 => machine.camera_limit = 0,
        _ => {}
    }
    Some(pc + 4)
}

/// Opcode 39 0's fixes the remaster added (by the magic playing and the battle's label): for magic 0x253 / 0x94 the
/// eye moves toward the focus (a share by the formation, or a set nudge), for 0x132 in 0x610000 the eye stays at
/// or below −85, for 0xaa a screen distance of 400 when the places match.
fn remaster_camera_fix(m: &mut Space, ctx: u32, obj: u32, found: Option<u32>, magic: i32, label: u32) {
    let f = |m: &Space, at: u32| f64::from(m.f32(ctx + at));
    // The eye a share k of the way to the focus, each axis rounded.
    let lerp = |m: &mut Space, k: f64| {
        for i in 0..3 {
            let (e, t) = (f(m, EYE + 4 * i), f(m, FOCUS + 4 * i));
            m.set_f32(ctx + EYE + 4 * i, ((t - e) * k + e) as f32);
        }
    };
    if magic == 0x253 || magic == 0x94 {
        if ftol_wide(f(m, EYE + 4) * 10.0) == -0xcd {
            m.set_f32(ctx + EYE, (f(m, EYE) + 9.0) as f32);
            m.set_f32(ctx + EYE + 8, (f(m, EYE + 8) + 3.0) as f32);
        }
        if label == 0x0161_0014 {
            if ftol_wide(f(m, EYE)) <= 0xc
                && ftol_wide(f(m, EYE + 4)) <= 0x49
                && ftol_wide(f(m, FOCUS + 8) * 100.0) == -0x103f
            {
                lerp(m, 0.30000001192092896);
                let y = (f(m, FOCUS + 4) - f(m, EYE + 4)) * 0.3199999928474426 + f(m, FOCUS + 4);
                m.set_f32(ctx + FOCUS + 4, y as f32);
            }
        } else if label == 0x0238_0000 || label == 0x0105_0032 {
            lerp(m, 0.25);
            if ftol_wide(f(m, EYE + 4)) == -0x12 {
                lerp(m, 0.20000000298023224);
            }
        } else {
            let marked = m.f32(ctx + EYE + 4) == -20.5 && f(m, FOCUS + 4) == -13.0;
            let k = if label & 0xffff_0000 == 0x00f5_0000 && marked {
                0.3499999940395355
            } else if label == 0x014c_0000 && marked {
                0.4000000059604645
            } else {
                0.25
            };
            lerp(m, k);
        }
    }
    if magic == 0x132 {
        if label == 0x0061_0000 && -85.0 < m.f32(ctx + EYE + 4) {
            m.set_f32(ctx + EYE + 4, -85.0);
        }
    } else if magic == 0xaa && m.f32(obj + object::SCALED + 4) == -11.0 {
        match found {
            Some(o) => {
                if m.f32(o + object::SCALED + 4) == -17.0 && m.f32(obj + 0x3c) == 0.0 {
                    m.set_f32(obj + 0x3c, 400.0);
                }
            }
            // The original reads a null object here (it would fault).
            None => {
                log::error!("GAP: ET opcode 39 0 for magic 0xaa without a numbered object reads no object")
            }
        }
    }
}

/// opus_camera_limit (817590): with the limit on, where the line from the shown eye toward the focus leaves a
/// circle of 120 about the battle's centre, the effect camera's eye goes there (at the eye's height) and its
/// screen distance drops by (limit − 0x1000) · that distance / 256. (The original passes the focus's y where the
/// line's last z belongs; kept. Its debug flash, DAT 2322790, is off in the game.)
fn camera_limit(machine: &Machine, m: &mut Space, ctx: u32, a: &mut (dyn EffectApi + '_)) {
    if machine.camera_limit == 0 {
        return;
    }
    let c = a.battle_centre();
    let eye = a.camera_shown(1);
    let focus = a.camera_shown(0);
    let d0 = a.camera_distance();
    // 7e8fd0 writes x and z only (two crossings) or the whole point (one): y is set below, and w, the stack's left-over
    // word, goes only into the camera's w slots (filter +0x3c, side +0x5c), which nothing reads (0 here).
    let mut pt = [0.0f32; 4];
    let mut pt2 = [0.0f32; 4];
    if super::plane::line_circle_point(
        c[0], c[2], 120.0, eye[0], eye[2], focus[0], focus[1], &mut pt, &mut pt2,
    ) == 0
    {
        return;
    }
    let h = m.u32(ctx + EFFECT_CAMERA);
    pt[1] = eye[1];
    let len = super::plane::length([eye[0], eye[1], eye[2], 0.0], pt);
    let k =
        (f64::from((i32::from(machine.camera_limit) - 0x1000) as f32) * f64::from(len) * 0.00390625) as f32;
    a.camera_set_vec(h, 1, pt);
    a.camera_set_distance(h, (f64::from(d0) - f64::from(k)) as f32);
}

/// op_rot_m_x / op_apply_m_w1 / op_rot_m_z (7e9580 / 7e9670 / 7e9760): `m` turned about an axis by `angle`
/// (the engine's table, 4096 a turn): each column's (y, z), (x, z) or (x, y) pair.
pub fn turn(m: &Mat, axis: u8, angle: f32) -> Mat {
    let t = crate::traced_tables::sine();
    let i = ftol(angle);
    let s = f64::from(t[(i & 0xfff) as usize]);
    let c = f64::from(t[(i.wrapping_add(0x400) & 0xfff) as usize]);
    let mut o = *m;
    for col in 0..4 {
        let at = col * 4;
        let (p, q) = match axis {
            b'x' => (1, 2),
            b'y' => (0, 2),
            _ => (0, 1),
        };
        let a = f64::from(m[at + p]);
        let b = f64::from(m[at + q]);
        if axis == b'y' {
            o[at + p] = (a * c + b * s) as f32;
            o[at + q] = (b * c - a * s) as f32;
        } else {
            o[at + p] = (a * c - b * s) as f32;
            o[at + q] = (a * s + b * c) as f32;
        }
    }
    o
}

/// op_oef2_tex_clut_cue_check (7e4830): the file's textures (OEF2 kind 2) and palettes (kind 3) `first` ..=
/// `last` cued under `mask`: one outside the overlay pages' range (0x3800..0x3bff) goes to an overlay page at
/// once (7e56d0, the renderer's), the rest join the cue (a texture by its +0x10 size, a palette by its count ×
/// 0x10); then the remaster's texture variant for some magics.
fn tex_cue(machine: &mut Machine, m: &Space, file: u32, first: u16, last: i16, mask: u32) {
    let (textures, palettes) = (m.u16(file + 0x44), m.u16(file + 0x46));
    if textures == 0 && palettes == 0 {
        return;
    }
    let end = (last as u16).wrapping_add(1);
    let end2 = end.min(textures);
    let end3 = if palettes <= end { palettes } else { end };
    for k in first..end2 {
        let tex = oef2_get(m, file, 2, u32::from(k));
        if tex == 0 || m.u32(tex + 0x14) == 0 {
            continue;
        }
        let page = m.u32(tex) & 0x3fff;
        if !(0x3800..=0x3bff).contains(&page) {
            log::trace!("ET: texture {k} to an overlay page (7e56d0): the renderer's; taken as placed");
        } else if machine.tex_queue.len() < 0x40 {
            machine.tex_queue.push_back((mask, m.u32(tex + 0x10)));
        }
    }
    for k in first..end3 {
        let clut = oef2_get(m, file, 3, u32::from(k));
        if clut == 0 || m.u32(clut + 4) == 0 {
            continue;
        }
        let page = u32::from(m.u16(clut));
        if !(0x3800..=0x3bff).contains(&page) {
            log::trace!("ET: palette {k} to an overlay page (7e56d0): the renderer's; taken as placed");
        } else if machine.tex_queue.len() < 0x40 {
            machine.tex_queue.push_back((mask, u32::from(m.u16(clut + 2)) * 0x10));
        }
    }
    if machine.magic == u32::MAX {
        return;
    }
    texture_variant(&mut machine.texture_variant, machine.magic, first, last);
}

/// The remaster's texture variant (DAT ccb9d4) a cue of `first` ..= `last` picks for some magics (7e4830's end).
pub(crate) fn texture_variant(v: &mut u32, magic: u32, a: u16, b: i16) {
    let one = |v: &mut u32, cond: bool| {
        if cond {
            *v = 1;
        }
    };
    match magic {
        0x2a1 => return one(v, a == 0xf && b == 0xf),
        0xaa => return one(v, a == 0x14 && b == 0x18),
        0x9a => {
            if a == 0 {
                if b == 0xf {
                    *v = 0;
                }
                return;
            }
            return one(v, a == 0x10 && b == 0x17);
        }
        _ => {}
    }
    if matches!(magic, 0xa8 | 0x24b) {
        if a == 0 {
            if b == 8 {
                *v = 1;
            }
        } else if a == 9 && b == 10 {
            *v = 2;
        }
    }
    if matches!(magic, 0x130 | 0x238) {
        match (a, b) {
            (0, 0) => *v = 1,
            (1, 1) => *v = 2,
            (2, 2) => *v = 3,
            _ => {}
        }
    }
    if matches!(magic, 0x94 | 0x239 | 0xd0) {
        match a {
            0x14 => *v |= 1,
            0x15 => *v |= 2,
            0x16 => *v |= 4,
            0x17 => *v |= 8,
            _ => {}
        }
    }
    if matches!(magic, 0x1ae | 0x24c) && a == 0x13 && b == 0x13 {
        *v = 1;
    }
    if matches!(magic, 0x46 | 0x23a) && a == 10 {
        *v = 1;
    }
    if matches!(magic, 0x133 | 0x233) {
        match a {
            0 if b == 1 => *v = 1,
            2 if b == 3 => *v = 2,
            4 if b == 4 => *v = 3,
            5 => *v = 4,
            _ => {}
        }
    }
    if matches!(magic, 0x1ff | 0x24d) && a == 0 && b == 3 {
        *v = 1;
    }
    if matches!(magic, 0x203 | 0x29b) && (a != 0 || b != 10) {
        *v = *v * 2 + 1;
    }
    if matches!(magic, 0x263 | 0x29c) {
        match a {
            0 if b == 0x1d => *v |= 1,
            0x1e if b == 0x20 => *v |= 2,
            0x23 if b == 0x24 => *v |= 4,
            _ => {}
        }
    }
    match magic {
        0x207 => match a {
            0 if b == 0x13 => *v |= 1,
            0x14 if b == 0x27 => *v |= 2,
            0x28 if b == 0x31 => *v |= 4,
            _ => {}
        },
        0x280 => {
            if a == 0x14 && b == 0x27 {
                *v = 1;
            }
        }
        0x241 => match a {
            0x15 if b == 0x19 => *v |= 1,
            0 if b == 1 => *v |= 2,
            _ => {}
        },
        _ => {}
    }
}

/// MsEffectEndMotion's modes by index (DAT c48e28; opcode 41 2).
const END_MOTIONS: [i32; 7] = [1, 2, 0, 5, 4, 3, 0];

/// The vector fields the vector opcodes address (DAT c49388): +0x30 turn, +0x40 place, +0x50 / +0x60 velocities,
/// +0x70 / +0x80 accelerations; the last two entries 0.
const VECTOR_FIELDS: [u16; 8] = [0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0, 0];
/// Their scales (DAT c49398): 4096 for the turn and place, 16 for the velocities, 1 for the accelerations.
const SET_SCALES: [[i32; 4]; 8] = [[4096; 4], [4096; 4], [16; 4], [16; 4], [1; 4], [1; 4], [0; 4], [0; 4]];
/// Opcode e0's scales (DAT c493f8); its last two rows are the next table's words, as the original reads them.
const E0_SCALES: [[i32; 4]; 8] = [
    [0x10_0000; 4],
    [0x10_0000; 4],
    [4096; 4],
    [4096; 4],
    [256; 4],
    [256; 4],
    [19_874_176, 19_876_224, 19_875_200, 19_876_288],
    [19_876_352, 19_876_352, 0, 0],
];

/// The object's kind step (table c492c8 by +0xba): its scaled place (+0x90) from its place (+0x40) by its kind
/// (0 the sixteenth; 3 / 5 / 7 around object +0xa0 at the angle +0x48 (4096 a turn), radius +0x40 and height +0x44
/// (5: its own height; 7 also flags +0xb0 bit 13 while the radius reaches past +0x30 + the distance from +0xa0 to
/// +0xa2); 4 through the turn +0x30 at object +0xa0; 6 / 11 between objects +0xa0 and +0xa2 (11: from (+0xa4,
/// +0x44, +0x48)) by +0x40 / 256; 8 / 9 around its own place by the fields the bytes +0xa0..+0xa2 name; 10 along
/// a spline). Returns the pc a vector opcode goes on at (kind 10: none, its thread ends).
pub fn kind_step(machine: &Machine, m: &mut Space, ctx: u32, obj: u32, pc: u32) -> Option<u32> {
    kind_step_as(machine, m, ctx, obj, m.u8(obj + object::KIND), pc)
}

/// The step of kind `kind` (table c492c8) on the frame's object `obj` (9c takes the kind from another object).
pub fn kind_step_as(machine: &Machine, m: &mut Space, ctx: u32, obj: u32, kind: u8, pc: u32) -> Option<u32> {
    let head = ctx + frame::HEADER;
    let f = |m: &Space, o: u32, at: u32| f64::from(m.f32(o + at));
    let store = |m: &mut Space, at: u32, v: f64| m.set_f32(obj + at, v as f32);
    let sin_cos_of = |m: &Space, at: u32| -> (f64, f64) {
        let i = ftol(m.f32(at));
        let t = crate::traced_tables::sine();
        (f64::from(t[(i & 0xfff) as usize]), f64::from(t[((i & 0xfff) + 0x400) as usize & 0xfff]))
    };
    match kind {
        0 => {
            for k in 0..4 {
                let v = m.f32(obj + 0x40 + k * 4);
                m.set_f32(obj + 0x90 + k * 4, v * 0.0625);
            }
        }
        3 | 5 | 7 => {
            let t = no_get(machine, m, head, obj, m.u16(obj + 0xa0));
            let (s, c) = sin_cos_of(m, obj + 0x48);
            let r = f(m, obj, 0x40);
            store(m, 0x90, f(m, t, 0x90) + s * r * 0.0625);
            store(m, 0x98, c * r * 0.0625 + f(m, t, 0x98));
            let y =
                if kind == 5 { f(m, obj, 0x44) * 0.0625 } else { f(m, obj, 0x44) * 0.0625 + f(m, t, 0x94) };
            store(m, 0x94, y);
            if kind == 7 {
                let t2 = no_get(machine, m, head, obj, m.u16(obj + 0xa2));
                let dx = m.f32(t2 + 0x90) - m.f32(t + 0x90);
                let dz = m.f32(t2 + 0x98) - m.f32(t + 0x98);
                let d = ((f64::from(dz) * f64::from(dz) + f64::from(dx) * f64::from(dx)) as f32).abs();
                let d = f64::from(d).sqrt() as f32;
                let reach = (f(m, obj, 0x30) * 0.0625 + f64::from(d)) as f32;
                let radius = (f(m, obj, 0x40) * 0.0625) as f32;
                let flags = m.u16(obj + 0xb0);
                m.set_u16(obj + 0xb0, if radius < reach { flags & 0xdfff } else { flags | 0x2000 });
            }
        }
        8 | 9 => {
            let field = |m: &Space, at: u32| -> f64 {
                let b = m.u8(obj + at) as i8;
                f(m, obj, b as i32 as u32)
            };
            let angle_at = obj.wrapping_add(m.u8(obj + 0xa0) as i8 as i32 as u32);
            let r = field(m, 0xa1);
            let h = if m.u8(obj + 0xa2) == 0 { 0.0 } else { field(m, 0xa2) };
            let (s, c) = sin_cos_of(m, angle_at);
            let (a, b, up) = if kind == 8 { (0x90, 0x98, 0x94) } else { (0x94, 0x90, 0x98) };
            let (pa, pb, pu) = if kind == 8 { (0x40, 0x48, 0x44) } else { (0x44, 0x40, 0x48) };
            store(m, a, (f(m, obj, pa) + r * s) * 0.0625);
            store(m, b, (r * c + f(m, obj, pb)) * 0.0625);
            store(m, up, (f(m, obj, pu) + h) * 0.0625);
        }
        6 | 11 => {
            let (from, to) = if kind == 6 {
                let a = no_get(machine, m, head, obj, m.u16(obj + 0xa0));
                let b = no_get(machine, m, head, obj, m.u16(obj + 0xa2));
                (
                    [m.f32(a + 0x90), m.f32(a + 0x94), m.f32(a + 0x98)],
                    [m.f32(b + 0x90), m.f32(b + 0x94), m.f32(b + 0x98)],
                )
            } else {
                let b = no_get(machine, m, head, obj, m.u16(obj + 0xa0));
                (
                    [m.f32(obj + 0xa4), m.f32(obj + 0x44), m.f32(obj + 0x48)],
                    [m.f32(b + 0x90), m.f32(b + 0x94), m.f32(b + 0x98)],
                )
            };
            let t = f(m, obj, 0x40) * 0.003_906_25;
            for k in 0..3 {
                let d = to[k] - from[k];
                store(m, 0x90 + k as u32 * 4, t * f64::from(d) + f64::from(from[k]));
            }
        }
        4 => {
            let t = no_get(machine, m, head, obj, m.u16(obj + 0xa0));
            let mut mat = IDENTITY;
            for (axis, k) in [(b'z', 2), (b'y', 1), (b'x', 0)] {
                mat = turn(&mat, axis, m.f32(obj + 0x30 + k * 4));
            }
            for k in 0..3 {
                mat[12 + k] += m.f32(t + 0x90 + k as u32 * 4);
            }
            let v: [f32; 3] = std::array::from_fn(|k| m.f32(obj + 0x40 + k as u32 * 4) * 0.0625);
            for r in 0..3 {
                let p = (f64::from(v[2]) * f64::from(mat[8 + r])
                    + f64::from(v[1]) * f64::from(mat[4 + r])
                    + f64::from(v[0]) * f64::from(mat[r])) as f32;
                store(m, 0x90 + r as u32 * 4, f64::from(mat[12 + r]) + f64::from(p));
            }
        }
        10 => {
            // opf_spl_gw (815670): along the path of the object u16 +0xa0 names, as far as this one's float at the
            // s8 +0xa2 says (/ 256); then 0, as the next pc.
            let owner = no_get(machine, m, head, obj, m.u16(obj + 0xa0));
            let rec = m.u32(owner + 0xbc);
            let (n, points, coeffs) = (i32::from(m.u16(rec) as i16), m.u32(rec + 8), m.u32(rec + 0xc));
            let along = m.f32(rel(obj, i32::from(m.u8(obj + 0xa2) as i8)));
            let at = spline_point(m, (f64::from(along) * 0.003_906_25) as f32, points, coeffs, n);
            for (i, v) in at.into_iter().enumerate() {
                m.set_f32(ctx + 4 * i as u32, v);
            }
            let k = if m.u8(rec + 7) == 0 { 1.0 } else { 16.0 };
            xyz_scale(m, obj + 0x90, ctx, k);
            return None;
        }
        1 | 2 => log::error!("ET: object kind {kind} has no step (the original calls a null entry)"),
        _ => {}
    }
    Some(pc)
}

/// The vector unit's seed step (the double at b58250: 1.8872414 as a float, widened).
const VU_STEP: f64 = 1.887_241_363_525_390_6;

/// op_deg_get (7e7ed0): the angle (4096 a turn, −a·2048/π − 1024) from (x2, z2) to (x1, z1), and the distance.
pub(super) fn deg_get(x1: f32, z1: f32, x2: f32, z2: f32) -> (f32, f32) {
    let dz = z1 - z2;
    let dx = x1 - x2;
    let len = (f64::from(dz) * f64::from(dz) + f64::from(dx) * f64::from(dx)).sqrt() as f32;
    let a = f64::from(dz).atan2(f64::from(dx)) as f32;
    let a = (f64::from(a) * 2048.0 / 3.141_592_025_756_836) as f32;
    let a = (-f64::from(a) - 1024.0) as f32;
    ((ftol(a) & 0xfff) as f32, len)
}

/// The vector unit's stepped float (its seed turned; on from here).
pub(super) fn vu_step(vu: &mut crate::ppp::VuRand) -> f32 {
    let l = if vu.on {
        let s = vu.seed;
        f32::from_bits(((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1)
    } else {
        1.0
    };
    vu.on = true;
    l
}

/// op_random (7e6700): a vector-unit draw (2l − 3) · p; the seed becomes 2l − 1.8872414.
pub(super) fn op_random(vu: &mut crate::ppp::VuRand, p: f32) -> f32 {
    let l = if vu.on {
        let s = vu.seed;
        f32::from_bits(((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1)
    } else {
        1.0
    };
    vu.on = true;
    vu.seed = (((f64::from(l) + f64::from(l)) - VU_STEP) as f32).to_bits();
    ((l + l) - 3.0) * p
}

/// Ch_GetRot (82ba70): an angle into (−π, π] (π as the engine's 3.141592025756836), a turn at a time.
fn ch_get_rot(a: f32) -> f32 {
    const PI: f64 = 3.141_592_025_756_836;
    const TURN: f64 = 6.283_184_051_513_672;
    let mut a = a;
    while f64::from(a) > PI {
        a = (f64::from(a) - TURN) as f32;
    }
    while f64::from(a) < -PI {
        a = (f64::from(a) + TURN) as f32;
    }
    a
}

/// __ftol2: a float to a whole number, toward zero (0x80000000 when out of range).
pub(super) fn ftol(v: f32) -> i32 {
    if v.is_nan() || !(-2_147_483_648.0..2_147_483_648.0).contains(&v) { i32::MIN } else { v as i32 }
}

/// The engine's sine and cosine of a whole angle (0x10000 a turn, 16 to a table step).
fn sin_cos(a: i32) -> (f32, f32) {
    let t = crate::traced_tables::sine();
    (t[((a >> 4) & 0xfff) as usize], t[((a.wrapping_add(0x4000) >> 4) & 0xfff) as usize])
}

/// pppSetMatrix (717410): a part record's frame: its turn (+0x50 whole angles: Z · Y · X, pppGetRotMatrixXYZ)
/// with its rows scaled by +0x60 / +0x64 / +0x68, at its place (+0x40).
fn part_matrix(m: &Space, rec: u32) -> Mat {
    let angle = |k: u32| m.u32(rec + 0x50 + k * 4) as i32;
    let (sz, cz) = sin_cos(angle(2));
    let mut z = [0.0; 16];
    z[0] = cz;
    z[1] = sz;
    z[4] = -sz;
    z[5] = cz;
    z[10] = 1.0;
    z[15] = 1.0;
    let (sy, cy) = sin_cos(angle(1));
    let mut y = [0.0; 16];
    y[0] = cy;
    y[2] = -sy;
    y[5] = 1.0;
    y[8] = sy;
    y[10] = cy;
    y[15] = 1.0;
    let (sx, cx) = sin_cos(angle(0));
    let mut x = [0.0; 16];
    x[0] = 1.0;
    x[5] = cx;
    x[6] = sx;
    x[9] = -sx;
    x[10] = cx;
    x[15] = 1.0;
    let mut f = mul(&mul(&z, &y), &x);
    for row in 0..3 {
        let s = m.f32(rec + 0x60 + row * 4);
        for k in 0..3 {
            f[(row * 4 + k) as usize] *= s;
        }
    }
    for k in 0..3 {
        f[12 + k] = m.f32(rec + 0x40 + k as u32 * 4);
    }
    f
}

/// FFXVu0MulMatrix (801f00): where an object's parent matrix lies: the context's view (+0xb8 0), the object
/// with that +0x1a in the draw, run or third list (else object 0) for a positive id, its own (0xff00), its
/// parent's (0xffff), the bind owner's id with the low nibble (0xfeXX), else so many parents up; each object's
/// matrix at +0xc0.
pub(super) fn parent_matrix(machine: &Machine, m: &Space, ctx: u32, obj: u32) -> u32 {
    let head = ctx + frame::HEADER;
    let objects = m.u32(head + header::OBJECTS);
    let mut id = m.u16(obj + 0xb8);
    if id == 0 {
        return ctx + frame::VIEW;
    }
    if id & 0xff00 == 0xfe00 {
        let owner = machine.bind_owners[usize::from(m.u16(obj + object::BIND))];
        id = m.u16(owner + 0x1a) & 0x7ff0 | id & 0xf;
    } else if id == 0xff00 {
        return obj + 0xc0;
    } else if id == 0xffff {
        return objects + u32::from(m.u16(obj + 0x1c)) * 0x100 + 0xc0;
    } else if (id as i16) < 0 {
        let mut o = obj;
        for _ in 0..(id as i16).unsigned_abs() {
            o = u32::from(m.u16(o + 0x1c)) * 0x100 + objects;
        }
        return o + 0xc0;
    }
    for list in [header::DRAW_LIST, header::RUN_LIST, header::LIST_C] {
        let mut at = m.u32(head + list);
        loop {
            let i = m.u16(at) as i16;
            if i < 0 {
                break;
            }
            let o = i as u32 * 0x100 + objects;
            if m.u16(o + 0x1a) == id {
                return o + 0xc0;
            }
            at += 2;
        }
    }
    objects + 0xc0
}

/// op_oef2_a_get (7e3810).
/// op_oef2_a_get's kind-`kind` entry `n` (a byte).
pub(super) fn oef2_at(m: &Space, file: u32, kind: u32, n: u32) -> u32 {
    oef2_get(m, file, kind, n & 0xff)
}

pub(super) fn oef2_get(m: &Space, file: u32, kind: u32, n: u32) -> u32 {
    crate::ppp::relocate::oef2_get(m, file, kind, n)
}

/// op_oef2_a_set (7e38a0): an OEF2 table entry set (not kinds 2 / 3 / 6, within the kind's count rounded up
/// to four).
pub(super) fn oef2_set(m: &mut Space, file: u32, kind: u32, n: i32, v: u32) {
    if kind == 8 {
        log::error!("ET: op_oef2_a_set of kind 8 (dbg_printf)");
    }
    let count = u32::from(m.u16(file + 0x40 + kind * 2));
    if matches!(kind, 2 | 3 | 6) || count == 0 || ((count + 3) & 0xfc) as i32 <= n {
        return;
    }
    let at = m.u32(file + kind * 4).wrapping_add(n as u32 * 4).wrapping_add(file);
    m.set_u32(at, v);
}

/// a6a320: a particle group's sub-part record `n` (+0x14 list, 0x20 each, its +0x1c), as an address (0 none).
fn group_sub(m: &Space, group: u32, n: i32) -> u32 {
    let list = m.u32(group + 0x14);
    if list < 0x10_0000 {
        let r = list.wrapping_add((n * 0x20) as u32).wrapping_add(group);
        let v = m.u32(r + 0x1c);
        if v != 0 { v.wrapping_add(group) } else { 0 }
    } else {
        let v = m.u32(list.wrapping_add((n * 0x20) as u32) + 0x1c);
        if v != group { v } else { 0 }
    }
}

/// 7ff2d0: an op heap over `size` bytes at `base` (zeroed); its block table grows down from the end: entry k at
/// end − k × 0x10 {start, end, s16 prev, s16 next}, entry 1 the head {base, base}; end − 6 the first, end − 4
/// the highest entry, end − 2 the count. Returns the end.
pub(super) fn op_heap(m: &mut Space, base: u32, size: u32) -> u32 {
    if size == 0 {
        return 0;
    }
    for k in (0..size).step_by(4) {
        m.set_u32(base + k, 0);
    }
    let end = base + size;
    m.set_u32(end - 0x10, base);
    m.set_u32(end - 0xc, base);
    m.set_u32(end - 8, 0);
    m.set_u32(end - 4, 0);
    for k in 0..4 {
        m.set_u32(end - 0x20 + k * 4, 0);
    }
    end
}

/// op_malloc (7ff780): `n` bytes (rounded to 0x10) of the op heap ending at `end`, in the first gap after the
/// head that holds them; a free table entry takes it. Overflowing the heap is the original's crash (loud).
pub fn op_malloc(m: &mut Space, end: u32, n: u32) -> u32 {
    let size = (n + 0xf) & 0x0fff_fff0;
    let entry = |k: u32| end.wrapping_sub(k * 0x10);
    let mut prev = end - 0x10;
    let mut next = m.u16(end - 6) as i16 as i32;
    loop {
        if next != 0 {
            let e = entry(next as u32);
            if (size as i32) > (m.u32(e) as i32).wrapping_sub(m.u32(prev + 4) as i32) {
                next = m.u16(e + 0xa) as i16 as i32;
                prev = e;
                continue;
            }
        }
        let prev_index = (end - prev) >> 4;
        let start = m.u32(prev + 4);
        let stop = start.wrapping_add(size);
        if stop >= end {
            log::error!("ET: op_malloc error (heap area over): the original crashes here");
        }
        let mut k = 2;
        while m.u16(entry(k) + 8) != 0 {
            k += 1;
        }
        let e = entry(k);
        m.set_u32(e + 4, stop);
        m.set_u16(e + 8, prev_index as u16);
        m.set_u32(e, start);
        m.set_u16(e + 0xa, next as u16);
        m.set_u16(entry(prev_index) + 0xa, k as u16);
        if next != 0 {
            m.set_u16(entry(next as u32) + 8, k as u16);
        }
        if (m.u16(end - 4) as i16 as i32) < k as i32 {
            m.set_u16(end - 4, k as u16);
        }
        let c = m.u16(end - 2);
        m.set_u16(end - 2, c.wrapping_add(1));
        return start;
    }
}

/// op_free (7ff1d0): the op heap block starting at `p` unlinked.
pub fn op_free(m: &mut Space, end: u32, p: u32) {
    if p == 0 {
        return;
    }
    let top = m.u16(end - 4) as i16 as i32;
    for k in 2..=top.max(1) {
        let e = end.wrapping_sub(k as u32 * 0x10);
        if k > top {
            break;
        }
        if m.u16(e + 8) != 0 && m.u32(e) == p {
            if top <= k {
                m.set_u16(end - 4, (top - 1) as u16);
            }
            let prev = m.u16(e + 8);
            let next = m.u16(e + 0xa);
            m.set_u16(end.wrapping_sub(u32::from(prev) * 0x10) + 0xa, next);
            if next != 0 {
                m.set_u16(end.wrapping_sub(u32::from(next) * 0x10) + 8, prev);
            }
            m.set_u16(e + 8, 0);
            let c = m.u16(end - 2);
            m.set_u16(end - 2, c.wrapping_sub(1));
            return;
        }
    }
    log::error!("ET: op_free of {p:#x}: not a block of the heap (dbg_printf)");
}

/// 801700: a free object (its thread 0 empty, below the count less one) into the first free entry of list
/// `list`; the header's +0x38 counts it. −1 when none.
pub(super) fn new_object(m: &mut Space, head: u32, list: u32) -> i16 {
    let n = u32::from(m.u16(head + header::COUNT).wrapping_sub(1));
    let entries = m.u32(head + header::RUN_LIST + list * 4);
    let objects = m.u32(head + header::OBJECTS);
    for pos in 0..n {
        if (m.u16(entries + pos * 2) as i16) < 0 {
            for k in 0..n {
                if m.u32(objects + k * 0x100) == 0 {
                    m.set_u16(entries + pos * 2, k as u16);
                    let c = m.u16(head + 0x38);
                    m.set_u16(head + 0x38, c.wrapping_add(1));
                    return k as i16;
                }
            }
            return -1;
        }
    }
    -1
}

/// 801200: an object from the zero vector, +0xc8 grey.
pub fn clear_object(m: &mut Space, obj: u32) {
    for w in 0..0x40 {
        m.set_u32(obj + w * 4, 0);
    }
    m.set_u32(obj + 0xc8, 0x8080_8080);
}

/// 800eb0: a new object takes its parent's place (+0x30..+0x4f), scaled place (+0x90..), file, bind, body, kind
/// and +0xb3; +0x1c the parent's index.
pub(super) fn copy_object(m: &mut Space, head: u32, new: u32, parent: u32) {
    for at in (0x30..0x50).chain(0x90..0xa0).step_by(4) {
        let v = m.u32(parent + at);
        m.set_u32(new + at, v);
    }
    let index = (parent.wrapping_sub(m.u32(head + header::OBJECTS)) >> 8) as u16;
    m.set_u16(new + 0x1c, index);
    for at in [object::FILE, object::TARGET, object::KIND, 0xb3] {
        let v = m.u8(parent + at);
        m.set_u8(new + at, v);
    }
    let b = m.u16(parent + object::BIND);
    m.set_u16(new + object::BIND, b);
}

/// opus_prog_off (8014c0): object `index` out of the draw, run or third list; its threads cleared, its kind's
/// memory (+0xbc) let go (kind 3 by the overlay's part kill, else the op heap's block), the remaster's render
/// data of it let go, the header's live count one less.
pub(super) fn prog_off(m: &mut Space, hooks: &mut dyn Hooks, head: u32, index: u16) {
    let found = [header::DRAW_LIST, header::RUN_LIST, header::LIST_C].into_iter().find_map(|list| {
        let mut at = m.u32(head + list);
        loop {
            let i = m.u16(at) as i16;
            if i < 0 {
                return None;
            }
            if i as u16 == index {
                return Some(at);
            }
            at += 2;
        }
    });
    let Some(mut at) = found else { return };
    loop {
        let next = m.u16(at + 2);
        if (next as i16) < 0 {
            break;
        }
        m.set_u16(at, next);
        at += 2;
    }
    m.set_u16(at, 0xffff);
    let obj = u32::from(index) * 0x100 + m.u32(head + header::OBJECTS);
    for k in 0..4 {
        m.set_u32(obj + k * 4, 0);
    }
    // The remaster's render data of the object let go (InitVFXRenderDataShp 645280 by its kind, +0xbb): a
    // trail's (kind 5: instance (its block, 0)), the models' (kinds 10 and 0x11: (k, object) for the block's
    // count at +4), the sprite list's (kind 9: (0, sprite) of each sprite of +0xa8), a kind-0x10 thread's
    // lines ((k, object) for its count +0x17), a sprite's (kinds 1 and 2: (0, object)), and the wave's
    // ((0x15, object)).
    use crate::ppp::RenderCall;
    let (kind, data) = (m.u8(obj + 0xbb), m.u32(obj + 0xbc));
    if data != 0 {
        if kind == 3 {
            hooks.kill_part(m, obj);
        } else {
            match kind {
                5 => hooks.release_render(RenderCall::Destroy { object: data, ref_index: 0 }),
                10 | 0x11 => {
                    for k in 0..u32::from(m.u16(data + 4)) {
                        hooks.release_render(RenderCall::Destroy { object: obj, ref_index: k });
                    }
                }
                9 => {
                    let list = m.u32(obj + 0xa8);
                    for k in 0..u32::from(m.u16(list)) {
                        hooks.release_render(RenderCall::Release { object: list + 0x20 + k * 0x50 });
                    }
                }
                _ => {}
            }
            let heap = m.u32(head + 0xa8);
            op_free(m, heap, data);
        }
        m.set_u32(obj + 0xbc, 0);
    }
    if m.u8(obj + 0x16) == 0x10 {
        for k in 0..u32::from(m.u8(obj + 0x17)) {
            hooks.release_render(RenderCall::Destroy { object: obj, ref_index: k });
        }
    }
    if matches!(kind, 1 | 2) {
        hooks.release_render(RenderCall::Release { object: obj });
    }
    hooks.release_render(RenderCall::Destroy { object: obj, ref_index: 0x15 });
    let c = m.u16(head + 0x38);
    m.set_u16(head + 0x38, c.wrapping_sub(1));
}

/// opus_no_get (801060): the object a script names: a positive id (or 0xb001..0xcfff: relative to this one's +0x1a,
/// or 0xfeXX: the bind owner's with the low nibble) by +0x1a and file in the draw, run, third lists (else object
/// 0); 0xff00 itself; 0xffff its parent; else so many parents up (object 0 when that one has ended).
pub(super) fn no_get(machine: &Machine, m: &Space, head: u32, obj: u32, id: u16) -> u32 {
    let objects = m.u32(head + header::OBJECTS);
    let mut id = id;
    let mut o = obj;
    if (id as i16) < 0 {
        if id == 0xff00 {
            return obj;
        }
        if id == 0xffff {
            o = u32::from(m.u16(obj + 0x1c)) * 0x100 + objects;
        } else if id.wrapping_add(0x4fff) < 0x1fff {
            id = id.wrapping_add(m.u16(obj + 0x1a)).wrapping_add(0x4000);
            return find_object(m, head, obj, id);
        } else if id & 0xff00 == 0xfe00 {
            let owner = machine.bind_owners[usize::from(m.u16(obj + object::BIND))];
            id = m.u16(owner + 0x1a) & 0x7ff0 | id & 0xf;
            return find_object(m, head, obj, id);
        } else {
            for _ in 0..u32::from(id.wrapping_neg()) {
                o = u32::from(m.u16(o + 0x1c)) * 0x100 + objects;
            }
        }
        return if m.u32(o) == 0 { objects } else { o };
    }
    find_object(m, head, obj, id)
}

/// The listed object with +0x1a `id` and `obj`'s file (draw, run, third list), else object 0.
fn find_object(m: &Space, head: u32, obj: u32, id: u16) -> u32 {
    let objects = m.u32(head + header::OBJECTS);
    for list in [header::DRAW_LIST, header::RUN_LIST, header::LIST_C] {
        let mut at = m.u32(head + list);
        loop {
            let i = m.u16(at) as i16;
            if i < 0 {
                break;
            }
            let o = i as u32 * 0x100 + objects;
            if m.u16(o + 0x1a) as i16 == id as i16 && m.u8(o + object::FILE) == m.u8(obj + object::FILE) {
                return o;
            }
            at += 2;
        }
    }
    objects
}

/// 801780: object `index` into the first free entry of list `list` (the header's live count one more).
fn add_to_list(m: &mut Space, head: u32, index: u16, list: u32) {
    let n = u32::from(m.u16(head + header::COUNT).wrapping_sub(1));
    let l = m.u32(head + header::RUN_LIST + list * 4);
    for k in 0..n {
        if (m.u16(l + k * 2) as i16) < 0 {
            m.set_u16(l + k * 2, index);
            let c = m.u16(head + 0x38);
            m.set_u16(head + 0x38, c.wrapping_add(1));
            return;
        }
    }
}

/// opus_draw_off (800d10): object `index` out of the fourth list.
pub(super) fn draw_off(m: &mut Space, head: u32, index: u16) {
    let mut at = m.u32(head + header::LIST_D);
    loop {
        let i = m.u16(at) as i16;
        if i < 0 {
            return;
        }
        if i as u16 == index {
            break;
        }
        at += 2;
    }
    loop {
        let next = m.u16(at + 2);
        if (next as i16) < 0 {
            break;
        }
        m.set_u16(at, next);
        at += 2;
    }
    m.set_u16(at, 0xffff);
}

/// opus_draw_on (800d60): object `index` into the fourth list (header +0x1c) unless it is in it.
fn draw_on(m: &mut Space, head: u32, index: u16) {
    let list = m.u32(head + header::LIST_D);
    let n = u32::from(m.u16(head + header::COUNT).wrapping_sub(1));
    let mut k = 0;
    while k < n {
        let i = m.u16(list + k * 2) as i16;
        if i < 0 {
            break;
        }
        if i as u16 == index {
            return;
        }
        k += 1;
    }
    m.set_u16(list + k * 2, index);
}

/// op_irandom_p (800da0): the object's index among its bind's targets: its +0x1a & 7 when below the count, else
/// the position of its body among the targets (0 when not there).
fn irandom_p(machine: &Machine, m: &Space, obj: u32) -> u32 {
    let b = machine.binds[usize::from(m.u16(obj + object::BIND))];
    let i = u32::from(m.u16(obj + 0x1a) & 7);
    if u32::from(b.count) > i {
        return i;
    }
    let body = m.u8(obj + object::TARGET);
    (0..u32::from(b.count)).find(|&k| b.targets.get(k as usize) == Some(&body)).unwrap_or(0)
}

/// 7fc550 / MsStatusEffectClear: the flags (+0xb0) of the object owning the first bind of `id` or'd with `v`.
fn bind_flags(machine: &Machine, m: &mut Space, id: u32, v: u16) {
    if let Some(b) = machine.binds.iter().position(|b| b.id == id) {
        let owner = machine.bind_owners[b];
        let f = m.u16(owner + 0xb0);
        m.set_u16(owner + 0xb0, f | v);
    }
}

/// [`bind_flags`] for a bind owned in instance 0: on the space at hand while it runs, else on its own.
/// An object's colour as a flash takes it: each component cut to 0..255, whole.
fn flash_colour(m: &Space, obj: u32) -> [u8; 4] {
    std::array::from_fn(|i| ftol(m.f32(obj + 0x40 + 4 * i as u32).clamp(0.0, 255.0)) as u8)
}

/// A flash asked for at the frame's end: the object's colour as it is by then.
pub(crate) fn final_flash(m: &Space, obj: u32, pc: u32, magic: Option<u32>) -> Flash {
    Flash::new(flash_colour(m, obj), m.u8(pc + 2), m.u8(pc + 3), magic)
}

fn bind_flags_eternal(machine: &mut Machine, m: &mut Space, id: u32, v: u16) {
    if machine.inside_eternal {
        bind_flags(machine, m, id, v);
    } else if let Some(mut e) = machine.eternal.take() {
        bind_flags(machine, &mut e.space, id, v);
        machine.eternal = Some(e);
    }
}

/// opus_en_index (7e35c0): a random whole number below `p`: the vector unit's stepped float l, (l − 1) · p
/// truncated; the seed becomes l − 1.8872414.
pub(super) fn en_index(vu: &mut crate::ppp::VuRand, p: i32) -> i32 {
    let l = if vu.on {
        let s = vu.seed;
        f32::from_bits(((s >> 18 ^ s) >> 4 & 1) | ((s & 0x3f_ffff) | 0x1fc0_0000) << 1)
    } else {
        1.0
    };
    let v = (l - 1.0) * p as f32;
    vu.seed = (l - 1.887_241_4f32).to_bits();
    vu.on = true;
    ftol(v)
}
