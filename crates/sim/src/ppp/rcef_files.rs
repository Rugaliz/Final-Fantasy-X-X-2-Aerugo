//! The run functions of the rcef effect files ([`super::rcef`]), by file and address. Each file's thunks (a jump
//! through an API slot) go to the framework's own functions.

use super::rcef::{Ctx, Dll, slot_function};

/// Run function `f` of the effect's file on task `t`; false when the file has no such function ported.
pub fn call(c: &mut Ctx, f: u32, t: u32) -> bool {
    match c.rc.layout.dll {
        Dll::M0187 => m0187(c, f, t),
    }
}

/// A thunk of the file: the framework function behind its slot.
fn thunk(c: &mut Ctx, thunks: &[(u32, u32)], f: u32, t: u32) -> bool {
    let Some(&(_, slot)) = thunks.iter().find(|e| e.0 == f) else { return false };
    let Some(g) = slot_function(slot) else {
        log::error!("GAP: effect {}: rcef thunk {f:#x} to slot {slot:#x} is not ported", c.e.magic);
        return false;
    };
    c.call(g, t);
    true
}

/// The float of bits.
fn fb(b: u32) -> f32 {
    f32::from_bits(b)
}

/// magic_0187: the attacker's effect motion 0xba, after 20 frames two parts: one on the attacker's element 0x12
/// (sound 0, sound 2 once the banks are loaded) and one on the first target's option point 6 (sound 1), whose
/// hits land at once; the motion 0xbc, then the end motion; the effect ends once its sounds are loaded and its
/// sequence is the last task.
fn m0187(c: &mut Ctx, f: u32, t: u32) -> bool {
    const THUNKS: [(u32, u32); 6] = [
        (0x1000_1c80, 0x6ac),
        (0x1000_1ca0, 0x6b0),
        (0x1000_1cc0, 0x6b4),
        (0x1000_1ce0, 0x6b8),
        (0x1000_1d00, 0x6bc),
        (0x1000_1d20, 0x738),
    ];
    match f {
        0x1000_1000 => {
            c.stream_cue(2, 0);
            c.set_next(t, 0x1000_1050);
            c.push(t, 0x1000_1cc0);
        }
        0x1000_1050 => {
            c.ready(0);
            c.set_next(t, 0x1000_10a0);
            c.push(t, 0x1000_1ce0);
        }
        0x1000_10a0 => {
            let a = c.attacker();
            c.set_motion(a, 0xba);
            c.set_next(t, 0x1000_10f0);
            c.wait(t, 0x14);
        }
        0x1000_10f0 | 0x1000_1170 => {
            let a = c.attacker();
            if f == 0x1000_10f0 {
                c.create(0x1000_1260);
                c.create(0x1000_1360);
                c.set_next(t, 0x1000_1170);
            } else {
                c.set_motion(a, 0xbc);
                c.set_next(t, 0x1000_11d0);
            }
            c.push(t, 0x1000_1c80);
            let at = c.data(t);
            c.set_u32(at, a);
        }
        0x1000_11d0 => {
            c.end_motion();
            c.set_next(t, 0x1000_1210);
            c.push(t, 0x1000_1d00);
        }
        0x1000_1210 => {
            c.set_next(t, 0x1000_1250);
            c.push(t, 0x1000_1d20);
        }
        0x1000_1250 => c.end(t),
        0x1000_1260 => {
            use super::rcef::task;
            c.sound(0);
            c.sound_when_loaded(2);
            let a = c.attacker();
            c.attach(t, a, 0x12);
            c.set_vec(t + task::PLACE, [0.0, fb(0x4020_0000), fb(0xc0c0_0000), 0.0]);
            c.set_vec(t + task::TURN, [0.0, fb(0x4334_0000), 0.0, 0.0]);
            let s = fb(0x3e19_999a);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            c.par(t, 0, 1);
            c.set_next(t, 0x1000_1250);
            c.push(t, 0x1000_1ca0);
        }
        0x1000_1360 => {
            use super::rcef::task;
            let target = c.target(0);
            c.sound(1);
            c.attach_point(t, target, 6);
            c.mode(t, 0x10);
            let s = fb(0x3e4c_cccd);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            c.par(t, 0, 0);
            c.hits(target, 0);
            c.set_next(t, 0x1000_1250);
            c.push(t, 0x1000_1ca0);
        }
        _ => return thunk(c, &THUNKS, f, t),
    }
    true
}
