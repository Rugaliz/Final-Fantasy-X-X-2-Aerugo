//! The ET opcodes (table c48ec8 by the word's low byte). Each takes the context frame and the pc and gives the
//! next pc; None stops the thread (an opcode not ported, loud).

use super::{Machine, frame, header, object};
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
                prog_off(m, ctx, index);
                log::trace!(
                    "ET: object {index}'s draw entry off (opus_draw_off) and its map ids (yonExtMapDeleteId)"
                );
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
        _ => {
            log::error!("GAP: ET opcode {op:#04x} (word {word:#06x}) is not ported");
            return None;
        }
    })
}

/// opus_prog_off (8014c0): object `index` leaves the run list.
fn prog_off(m: &mut Space, ctx: u32, index: u16) {
    let list = m.u32(ctx + frame::HEADER + header::RUN_LIST);
    let _ = (list, index);
    log::error!("GAP: ET opus_prog_off (8014c0, the run list's removal) is not ported");
}
