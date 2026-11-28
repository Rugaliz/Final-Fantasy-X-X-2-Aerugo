//! The ET opcodes (table c48ec8 by the word's low byte). Each takes the context frame and the pc and gives the
//! next pc; None stops the thread (an opcode not ported, loud).

use super::{Hooks, Machine, PartMatrices, frame, header, object};
use crate::chr::elements::{IDENTITY, Mat, mul};
use crate::ppp::Space;
use crate::ppp::sdk::EffectApi;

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
                log::trace!("ET: object {index}'s map ids (yonExtMapDeleteId) are the renderer's");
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
            log::error!("GAP: ET 7fe6c0 (the end of every list of instance 1) is not ported");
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
                a.set_damage_all(bind.id as u8, i32::from(target), (u32::from(word) & 0x800) >> 10);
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
        // 53: a trail object's next point (7e6110) from this one's scaled place.
        0x53 => {
            let t = no_get(machine, m, ctx + frame::HEADER, obj, m.u16(pc + 2));
            let kind = m.u8(t + 0xbb);
            if (kind == 10 || kind == 0x11) && m.u16(ctx + 0x212) == 0 {
                log::error!("GAP: ET opcode 53: the trail's point list (7e6110) is not ported");
            }
            pc + 4
        }
        // 55: 0 an object from another file's script (7fd7f0 on DAT 0119fe90); 1 / 2 the flags of the objects bound
        // to id −2 (0 / 0x4000, MsStatusEffectClear).
        0x55 => match word & 0xf000 {
            0 => {
                log::error!(
                    "GAP: ET opcode 55 0: an object from the ET body file (7fd7f0, DAT 0119fe90) is not ported"
                );
                pc + 6
            }
            0x1000 => {
                bind_flags(machine, m, u32::MAX - 1, 0);
                pc + 4
            }
            0x2000 => {
                bind_flags(machine, m, u32::MAX - 1, 0x4000);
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
            if let Some(a) = api.as_deref_mut() {
                log::trace!("ET: TkStopVibrate(7) before the new stream");
                a.vibration(7, s16(m, pc, 4) as u32, table);
            }
            pc + 6
        }
        // 6d: the body's ET status (DAT 012a22d4 +3 bit 0) set / cleared.
        0x6d => {
            log::error!("GAP: ET opcode 6d: the bodies' ET status table (DAT 012a22c0) is not ported");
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
                0x1000 | 0x2000 => {
                    log::error!(
                        "GAP: ET opcode 27 {:x}: the monster texture swaps (DAT 0119fef0) are not ported",
                        word >> 12
                    );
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
                    log::error!(
                        "GAP: ET opcode ff: the root global matrix (Ch_GetRootGlobalMatrix) is not ported"
                    );
                    local
                }
                (true, true) => {
                    log::error!("GAP: ET opcode ff: the 3 × 3 product (op_mul_m33) is not ported");
                    local
                }
            };
            for (k, v) in out.iter().enumerate() {
                m.set_f32(obj + 0xc0 + k as u32 * 4, *v);
            }
            next
        }
        // opu_se (2b): the file's sounds (OEF2 kind 6; the mask 0x10000 << the file slot, or 8 with bit 11): 0 on,
        // 1 the banks cued, 2 freed, 3 wait for the loading, 4 one at the object's place, 5 moved there, 6 a stream,
        // 7 / 8 the body's footsteps on / off, 9 / a every body's, b a fade, c 8863f0's.
        0x2b => {
            let slot_f = u32::from(m.u8(obj + object::FILE));
            let file = m.u32(ctx + frame::HEADER + header::FILES + slot_f * 4);
            let mask = if word & 0x800 == 0 { 0x10000u32.wrapping_shl(slot_f) } else { 8 };
            let rec = |m: &Space| oef2_get(m, file, 6, u32::from(m.u16(pc + 2)));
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
                    a.sounds_cue(file, 0, 1000);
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
                    log::error!("GAP: ET opcode 2b c (8863f0 / 886b40) is not ported");
                    pc + 4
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
        // opu_motion (3f): the locked body's motions.
        0x3f => {
            let slot = m.u8(obj + object::TARGET);
            let handle = machine.chr(slot, api);
            let battle = api.is_some();
            match word & 0xf000 {
                0x0000 | 0x1000 => {
                    let (motion, len) = if word & 0xf000 == 0 {
                        (u32::from(m.u16(pc + 4)), 6)
                    } else {
                        (u32::from(m.u16(pc + 2)), 4)
                    };
                    if let Some(api) = api.as_deref_mut() {
                        if slot < 0x20 {
                            api.effect_motion(slot, motion);
                        } else if handle != 0 {
                            log::error!(
                                "GAP: ET opcode 3f: a non-battle body's motion (chr_motion_stop, 837d00) is not ported"
                            );
                        }
                    }
                    pc + len
                }
                0x2000 => {
                    let idle = match api.as_deref_mut() {
                        Some(api) if slot < 0x20 => api.wait_motion_check(slot) != 0,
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
                    let v = match api.as_deref_mut() {
                        None => {
                            m.set_u32(at, 0);
                            return Some(pc + 6);
                        }
                        Some(api) if slot < 0x20 => api.effect_motion(slot, motion) as f32,
                        Some(_) if handle == 0 => motion as f32,
                        Some(_) => {
                            log::error!(
                                "GAP: ET opcode 3f 3: a non-battle body's motion length (836af0) is not ported"
                            );
                            0.0
                        }
                    };
                    m.set_f32(at, v);
                    pc + 6
                }
                0x4000 => {
                    if !battle && handle != 0 {
                        log::error!(
                            "GAP: ET opcode 3f 4: a field body's motion (chr_set_motion) is not ported"
                        );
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
                    log::error!(
                        "GAP: ET opcode 64 5: a body by its chr number (opus_get_chr_status_index_by_chrno) is not ported"
                    );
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
                9 | 10 => {
                    log::error!(
                        "GAP: ET opcode 64 {}: the body's weapon (MsGetWeaponHandle): the battle has no weapon models",
                        word >> 12
                    );
                    rel(pc, s16(m, pc, 2))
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
            log::trace!("ET: the draw packet pointer [0230fd2c] is the renderer's");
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
        _ => {
            log::error!("GAP: ET opcode {op:#04x} (word {word:#06x}) is not ported");
            return None;
        }
    })
}

/// op_rot_m_x / op_apply_m_w1 / op_rot_m_z (7e9580 / 7e9670 / 7e9760): `m` turned about an axis by `angle`
/// (the engine's table, 4096 a turn): each column's (y, z), (x, z) or (x, y) pair.
fn turn(m: &Mat, axis: u8, angle: f32) -> Mat {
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
fn texture_variant(v: &mut u32, magic: u32, a: u16, b: i16) {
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

/// __ftol2: a float to a whole number, toward zero (0x80000000 when out of range).
fn ftol(v: f32) -> i32 {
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
fn parent_matrix(machine: &Machine, m: &Space, ctx: u32, obj: u32) -> u32 {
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

/// op_oef2_a_get (7e3810): an OEF2 directory's entry `n` of kind `kind` (2 / 3 / 6 records, else the address
/// in its table).
fn oef2_get(m: &Space, file: u32, kind: u32, n: u32) -> u32 {
    let n = n & 0xff;
    match kind {
        2 => {
            let r = m.u32(file + 8).wrapping_add(n * 0x20).wrapping_add(file);
            if m.u32(r + 0x10) != 0 { r } else { 0 }
        }
        3 => {
            let r = m.u32(file + 0xc).wrapping_add(n * 0x10).wrapping_add(file);
            if m.u16(r + 2) != 0 { r } else { 0 }
        }
        6 => m.u32(file + 0x18).wrapping_add(n * 0x10).wrapping_add(file),
        _ => m.u32(m.u32(file + kind * 4).wrapping_add(n * 4).wrapping_add(file)),
    }
}

/// op_oef2_a_set (7e38a0): an OEF2 table entry set (not kinds 2 / 3 / 6, within the kind's count rounded up
/// to four).
fn oef2_set(m: &mut Space, file: u32, kind: u32, n: i32, v: u32) {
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
fn op_heap(m: &mut Space, base: u32, size: u32) -> u32 {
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
#[expect(dead_code, reason = "the allocating opcodes come with the object kinds")]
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
fn new_object(m: &mut Space, head: u32, list: u32) -> i16 {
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
fn copy_object(m: &mut Space, head: u32, new: u32, parent: u32) {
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
/// memory (+0xbc) let go (kind 3 by the overlay's part kill, else the op heap's block; the remaster's render
/// data releases are the renderer's), the header's live count one less.
fn prog_off(m: &mut Space, hooks: &mut dyn Hooks, head: u32, index: u16) {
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
    if m.u32(obj + 0xbc) != 0 {
        if m.u8(obj + 0xbb) == 3 {
            hooks.kill_part(m, obj);
        } else {
            let heap = m.u32(head + 0xa8);
            let p = m.u32(obj + 0xbc);
            op_free(m, heap, p);
        }
        m.set_u32(obj + 0xbc, 0);
    }
    log::trace!("ET: object {index}'s render data (InitVFXRenderDataShp) is the renderer's");
    let c = m.u16(head + 0x38);
    m.set_u16(head + 0x38, c.wrapping_sub(1));
}

/// opus_no_get (801060): the object a script names: a positive id (or 0xb001..0xcfff: relative to this one's +0x1a,
/// or 0xfeXX: the bind owner's with the low nibble) by +0x1a and file in the draw, run, third lists (else object
/// 0); 0xff00 itself; 0xffff its parent; else so many parents up (object 0 when that one has ended).
fn no_get(machine: &Machine, m: &Space, head: u32, obj: u32, id: u16) -> u32 {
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

/// opus_draw_off (800d10): object `index` out of the fourth list.
fn draw_off(m: &mut Space, head: u32, index: u16) {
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

/// opus_en_index (7e35c0): a random whole number below `p`: the vector unit's stepped float l, (l − 1) · p
/// truncated; the seed becomes l − 1.8872414.
fn en_index(vu: &mut crate::ppp::VuRand, p: i32) -> i32 {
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
