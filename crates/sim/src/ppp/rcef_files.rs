//! The run functions of the rcef effect files ([`super::rcef`]), by file and address. Each file's thunks (a jump
//! through an API slot, [`super::rcef_layouts`]) go to the framework's own functions.

use super::rcef::{Ctx, Dll, cross, normalize, slot_function, task, vu0_normalize};
use crate::chr::elements::IDENTITY;

/// Run function `f` of the effect's file on task `t`; false when the file has no such function ported. A
/// thunk of the file runs the framework function behind its slot.
pub fn call(c: &mut Ctx, f: u32, t: u32) -> bool {
    let done = match c.rc.layout.dll {
        Dll::M0187 => m0187(c, f, t),
        Dll::M0196 => m0196(c, f, t),
        Dll::M0335 => m0335(c, f, t),
        Dll::M0336 => m0336(c, f, t),
        Dll::M0337 => m0337(c, f, t),
        Dll::M0339 => m0339(c, f, t),
        Dll::M0521 => m0521(c, f, t),
        Dll::M0528 => m0528(c, f, t),
        Dll::M0194 => m0194(c, f, t),
        Dll::M0359 => m0359(c, f, t),
        Dll::M0522 => m0522(c, f, t),
        Dll::M0195 => m0195(c, f, t),
        Dll::M0300 => m0300(c, f, t),
        Dll::M0313 => m0313(c, f, t),
        Dll::M0526 => m0526(c, f, t),
        Dll::M0534 => m0534(c, f, t),
        Dll::M0193 => m0193(c, f, t),
        Dll::M0378 => m0378(c, f, t),
        Dll::M0356 => m0356(c, f, t),
        Dll::M0357 => m0357(c, f, t),
        Dll::M0416 => m0416(c, f, t),
        Dll::M0525 => m0525(c, f, t),
        Dll::M0191 => m0191(c, f, t),
        Dll::M0382 => m0382(c, f, t),
        Dll::M0360 => m0360(c, f, t),
        Dll::M0301 => m0301(c, f, t),
        Dll::M0415 => m0415(c, f, t),
        Dll::M0384 => spray(c, &SPRAY_0384, f, t),
        Dll::M0535 => spray(c, &SPRAY_0535, f, t),
        Dll::M0421 => spray(c, &SPRAY_0421, f, t),
        Dll::M0312 => m0312(c, f, t),
        Dll::M0510 => m0510(c, f, t),
        Dll::M0529 => m0529(c, f, t),
        Dll::M0361 => m0361(c, f, t),
    };
    if done {
        return true;
    }
    let Some(&(_, slot)) = c.rc.layout.f.thunks.iter().find(|e| e.0 == f) else { return false };
    let Some(g) = slot_function(slot) else {
        log::error!("GAP: effect {}: rcef thunk {f:#x} to slot {slot:#x} is not ported", c.e.magic);
        return false;
    };
    c.call(g, t);
    true
}

/// Set the next function and push a wait (0x708, 0x704).
fn then_wait(c: &mut Ctx, t: u32, next: u32, wait: u32) {
    c.set_next(t, next);
    c.push(t, wait);
}

/// Set the next function and count frames (0x708, 0x70c).
fn then_count(c: &mut Ctx, t: u32, next: u32, n: i32) {
    c.set_next(t, next);
    c.wait(t, n);
}

/// An object's scale (x, y, z the same, w 0) as float bits.
fn scale(c: &mut Ctx, t: u32, bits: u32) {
    for k in 0..3 {
        c.set_u32(t + task::SCALE + 4 * k, bits);
    }
    c.set_u32(t + task::SCALE + 0xc, 0);
}

/// A vector of float bits at an object's field.
fn bits(c: &mut Ctx, at: u32, v: [u32; 4]) {
    for (k, x) in v.iter().enumerate() {
        c.set_u32(at + 4 * k as u32, *x);
    }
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
        _ => return false,
    }
    true
}

/// The status effects' common shape: ready, the screen ramped to a colour over 15 frames (some files), one part
/// on the first target (the file's own set-up), 30 frames on its hits land, the ramp back, the end motion.
struct Status {
    first_wait: u32,
    ready_wait: u32,
    colour: Option<[u8; 4]>,
    part_fn: u32,
    hits_fn: u32,
    hits_wait: u32,
    back_fn: u32,
    back_wait: u32,
    end_motion_fn: u32,
    end_motion_wait: Option<u32>,
    end_fn: u32,
}

fn status(c: &mut Ctx, s: &Status, f: u32, t: u32) -> bool {
    match f {
        0x1000_1000 => then_wait(c, t, 0x1000_1040, s.first_wait),
        0x1000_1040 => {
            c.ready(1);
            then_wait(c, t, 0x1000_1090, s.ready_wait);
        }
        0x1000_1090 => {
            if let Some(rgba) = s.colour {
                c.ramp_to(rgba, 0xf);
            }
            c.create(s.part_fn);
            then_count(c, t, s.hits_fn, 0x1e);
        }
        _ if f == s.hits_fn => {
            let target = c.target(0);
            c.hits(target, 0);
            // Without a colour the hits go straight to the end motion.
            let next = if s.colour.is_some() { s.back_fn } else { s.end_motion_fn };
            then_wait(c, t, next, s.hits_wait);
        }
        _ if s.colour.is_some() && f == s.back_fn => {
            c.ramp_back();
            then_wait(c, t, s.end_motion_fn, s.back_wait);
        }
        _ if f == s.end_motion_fn => {
            c.end_motion();
            c.set_next(t, s.end_fn);
            if let Some(w) = s.end_motion_wait {
                c.push(t, w);
            }
        }
        _ if f == s.end_fn => c.end(t),
        _ => return false,
    }
    true
}

/// A status file's part: on the first target's option point `point` (mode 0x40), its place (float bits, when
/// set), its scale, sound 0 (before the attach in some files), part 0 of group 0; it ends with its part.
struct StatusPart {
    point: u32,
    place: Option<[u32; 4]>,
    scale: u32,
    sound_first: bool,
    end_fn: u32,
    wait: u32,
}

fn status_part(c: &mut Ctx, p: &StatusPart, t: u32) {
    if p.sound_first {
        c.sound(0);
    }
    let target = c.target(0);
    c.attach_point(t, target, p.point);
    c.mode(t, 0x40);
    if let Some(v) = p.place {
        bits(c, t + task::PLACE, v);
    }
    scale(c, t, p.scale);
    if !p.sound_first {
        c.sound(0);
    }
    c.par(t, 0, 0);
    then_wait(c, t, p.end_fn, p.wait);
}

/// magic_0196 / 0334: the screen to (0, 0, 0, 0x40); the part on option point 3, scale 0.07; after the end
/// motion the effect waits to be the last task.
fn m0196(c: &mut Ctx, f: u32, t: u32) -> bool {
    if f == 0x1000_11d0 {
        let p = StatusPart {
            point: 3,
            place: None,
            scale: 0x3d8f_5c29,
            sound_first: false,
            end_fn: 0x1000_11c0,
            wait: 0x1000_1cc0,
        };
        status_part(c, &p, t);
        return true;
    }
    let s = Status {
        first_wait: 0x1000_1ce0,
        ready_wait: 0x1000_1d00,
        colour: Some([0, 0, 0, 0x40]),
        part_fn: 0x1000_11d0,
        hits_fn: 0x1000_10f0,
        hits_wait: 0x1000_1d20,
        back_fn: 0x1000_1140,
        back_wait: 0x1000_1d60,
        end_motion_fn: 0x1000_1180,
        end_motion_wait: Some(0x1000_1d20),
        end_fn: 0x1000_11c0,
    };
    status(c, &s, f, t)
}

/// magic_0335 / 0362: the screen to (0x30, 0, 0x30, 0x40); the part on option point 3, scale 0.1.
fn m0335(c: &mut Ctx, f: u32, t: u32) -> bool {
    if f == 0x1000_11c0 {
        let p = StatusPart {
            point: 3,
            place: None,
            scale: 0x3dcc_cccd,
            sound_first: false,
            end_fn: 0x1000_11b0,
            wait: 0x1000_1c10,
        };
        status_part(c, &p, t);
        return true;
    }
    let s = Status {
        first_wait: 0x1000_1c30,
        ready_wait: 0x1000_1c50,
        colour: Some([0x30, 0, 0x30, 0x40]),
        part_fn: 0x1000_11c0,
        hits_fn: 0x1000_10f0,
        hits_wait: 0x1000_1c70,
        back_fn: 0x1000_1140,
        back_wait: 0x1000_1c90,
        end_motion_fn: 0x1000_1180,
        end_motion_wait: None,
        end_fn: 0x1000_11b0,
    };
    status(c, &s, f, t)
}

/// magic_0336 / 0363: no screen colour; the part on option point 6, 2 below it, scale 0.06.
fn m0336(c: &mut Ctx, f: u32, t: u32) -> bool {
    if f == 0x1000_1170 {
        let p = StatusPart {
            point: 6,
            place: Some([0, 0xc000_0000, 0, 0]),
            scale: 0x3d75_c28f,
            sound_first: false,
            end_fn: 0x1000_1160,
            wait: 0x1000_1a70,
        };
        status_part(c, &p, t);
        return true;
    }
    let s = Status {
        first_wait: 0x1000_1a90,
        ready_wait: 0x1000_1ab0,
        colour: None,
        part_fn: 0x1000_1170,
        hits_fn: 0x1000_10e0,
        hits_wait: 0x1000_1ad0,
        back_fn: 0,
        back_wait: 0,
        end_motion_fn: 0x1000_1130,
        end_motion_wait: None,
        end_fn: 0x1000_1160,
    };
    status(c, &s, f, t)
}

/// magic_0337 / 0364: the screen to (0, 0, 0, 0x40); sound 0 first, the part on option point 6, 2 below it,
/// scale 0.08.
fn m0337(c: &mut Ctx, f: u32, t: u32) -> bool {
    if f == 0x1000_11c0 {
        let p = StatusPart {
            point: 6,
            place: Some([0, 0xc000_0000, 0, 0]),
            scale: 0x3da3_d70a,
            sound_first: true,
            end_fn: 0x1000_11b0,
            wait: 0x1000_1ba0,
        };
        status_part(c, &p, t);
        return true;
    }
    let s = Status {
        first_wait: 0x1000_1bc0,
        ready_wait: 0x1000_1be0,
        colour: Some([0, 0, 0, 0x40]),
        part_fn: 0x1000_11c0,
        hits_fn: 0x1000_10f0,
        hits_wait: 0x1000_1c00,
        back_fn: 0x1000_1140,
        back_wait: 0x1000_1c20,
        end_motion_fn: 0x1000_1180,
        end_motion_wait: None,
        end_fn: 0x1000_11b0,
    };
    status(c, &s, f, t)
}

/// magic_0339 / 0366: the screen to (0, 0, 0, 0x40); the part on option point 3, scale 0.1.
fn m0339(c: &mut Ctx, f: u32, t: u32) -> bool {
    if f == 0x1000_11c0 {
        let p = StatusPart {
            point: 3,
            place: None,
            scale: 0x3dcc_cccd,
            sound_first: false,
            end_fn: 0x1000_11b0,
            wait: 0x1000_1b30,
        };
        status_part(c, &p, t);
        return true;
    }
    let s = Status {
        first_wait: 0x1000_1b50,
        ready_wait: 0x1000_1b70,
        colour: Some([0, 0, 0, 0x40]),
        part_fn: 0x1000_11c0,
        hits_fn: 0x1000_10f0,
        hits_wait: 0x1000_1b90,
        back_fn: 0x1000_1140,
        back_wait: 0x1000_1bb0,
        end_motion_fn: 0x1000_1180,
        end_motion_wait: None,
        end_fn: 0x1000_11b0,
    };
    status(c, &s, f, t)
}

/// magic_0521: ready (0); the attacker's motion 0xba (then 0xbb when it ends); at 70 frames a part on its
/// element 0x23 (2 below, the facing base), 5 frames on sound 0, 54 more a part on its option point 0 turned
/// half round; the end motion once the sequence is the last task.
fn m0521(c: &mut Ctx, f: u32, t: u32) -> bool {
    match f {
        0x1000_1000 => then_wait(c, t, 0x1000_1040, 0x1000_1d70),
        0x1000_1040 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1090, 0x1000_1d90);
        }
        0x1000_1090 => {
            c.create(0x1000_13a0);
            then_count(c, t, 0x1000_10e0, 0x46);
        }
        0x1000_10e0 => {
            c.create(0x1000_1200);
            then_count(c, t, 0x1000_1130, 5);
        }
        0x1000_1130 => {
            c.sound(0);
            then_count(c, t, 0x1000_1170, 0x36);
        }
        0x1000_1170 => {
            c.create(0x1000_12d0);
            then_wait(c, t, 0x1000_11c0, 0x1000_1db0);
        }
        0x1000_11c0 => {
            c.end_motion();
            c.set_next(t, 0x1000_11f0);
        }
        0x1000_11f0 => c.end(t),
        0x1000_1200 => {
            let a = c.attacker();
            c.attach(t, a, 0x23);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0xc000_0000, 0, 0]);
            scale(c, t, 0x3e05_1eb8);
            c.par(t, 0, 1);
            then_wait(c, t, 0x1000_11f0, 0x1000_1d50);
        }
        0x1000_12d0 => {
            let a = c.attacker();
            c.attach_point(t, a, 0);
            c.mode(t, 0x10);
            bits(c, t + task::TURN, [0, 0x4334_0000, 0, 0]);
            scale(c, t, 0x3e05_1eb8);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_11f0, 0x1000_1d50);
        }
        0x1000_13a0 => {
            let a = c.attacker();
            c.set_motion(a, 0xba);
            then_wait(c, t, 0x1000_1400, 0x1000_1d30);
            let at = c.data(t);
            c.set_u32(at, a);
        }
        0x1000_1400 => {
            let a = c.attacker();
            c.set_motion(a, 0xbb);
            c.end(t);
        }
        _ => return false,
    }
    true
}

/// rand / 32767 · `k` + `base`. The effect files are SSE builds: their float arithmetic is single precision,
/// one rounding per operation, as Rust's f32.
fn rand_range(c: &mut Ctx, k: f32, base: f32) -> f32 {
    c.rand() as f32 / 32767.0 * k + base
}

/// magic_0528: the attacker's model part 1 shown at full alpha; its effect motion 0xc2 (the end motion when it
/// ends); parts flying out from its element 0xeb (a random direction, 10..30 out) on a frame count (DLL
/// 10080194), at 100 a second part, then part 1 fading out and hidden; the end once alone.
fn m0528(c: &mut Ctx, f: u32, t: u32) -> bool {
    const COUNT: u32 = 0x1008_0194;
    match f {
        0x1000_1000 => {
            let h = c.chr_handle(c.attacker());
            c.part_alpha(h, 1, 1.0);
            c.part_hidden(h, 1, 0);
            c.set_u32(COUNT, 0);
            then_wait(c, t, 0x1000_1080, 0x1000_1fe0);
        }
        0x1000_1080 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10d0, 0x1000_2000);
        }
        0x1000_10d0 => {
            c.sound(0);
            c.create(0x1000_15e0);
            c.go_to(t, 0x1000_1120);
        }
        0x1000_1120 => {
            // Every frame: a flying part every 8th frame of the first 20, every 5th to 70, every 3rd to 100;
            // at 100 the second part; to 120 part 1 fades; then hidden, the end once alone.
            let h = c.chr_handle(c.attacker());
            let n = c.u32(COUNT) as i32;
            let due = if n < 0x14 {
                n % 8 == 0
            } else if n < 0x46 {
                n == n / 5 * 5
            } else {
                n == n / 3 * 3
            };
            if due {
                c.create(0x1000_12a0);
            }
            if n < 100 {
                c.set_u32(COUNT, (n + 1) as u32);
                return true;
            }
            if n == 100 {
                c.create(0x1000_14f0);
            }
            if n < 0x78 {
                c.part_alpha(h, 1, 1.0 - (n - 100) as f32 / 20.0);
                c.set_u32(COUNT, (n + 1) as u32);
                return true;
            }
            c.part_hidden(h, 1, 1);
            then_wait(c, t, 0x1000_1270, 0x1000_2020);
            c.set_u32(COUNT, (n + 1) as u32);
        }
        0x1000_1270 => c.set_next(t, 0x1000_1290),
        0x1000_1290 => c.end(t),
        0x1000_12a0 => {
            let a = c.attacker();
            let v = [rand_range(c, 2.0, -1.0), rand_range(c, 2.0, -1.0), rand_range(c, 2.0, -1.0), 0.0];
            // The w lane is the DLL's unset local; the normalise keeps it and nothing reads it.
            let v = vu0_normalize(v);
            let k = rand_range(c, 20.0, 10.0);
            let m = c.u32(t + task::MODE);
            c.set_u32(t + task::MODE, m | 0x2000);
            c.attach(t, a, 0xeb);
            c.set_vec(t + task::PLACE, [v[0] * k, v[1] * k, v[2] * k, 0.0]);
            c.set_vec(t + task::SPEED, [v[0] * 0.1, v[1] * 0.1, v[2] * 0.1, 0.0]);
            bits(c, t + task::TURN, [0x42b4_0000, 0, 0, 0]);
            scale(c, t, 0x3f40_0000);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1290, 0x1000_1fc0);
        }
        0x1000_14f0 => {
            let a = c.attacker();
            let m = c.u32(t + task::MODE);
            c.set_u32(t + task::MODE, m | 0x10);
            c.attach(t, a, 0xeb);
            bits(c, t + task::PLACE, [0, 0x4170_0000, 0, 0]);
            bits(c, t + task::TURN, [0xc1f0_0000, 0, 0, 0]);
            scale(c, t, 0x3f26_6666);
            c.par(t, 0, 2);
            then_wait(c, t, 0x1000_1290, 0x1000_1fc0);
        }
        0x1000_15e0 => {
            let a = c.attacker();
            c.set_motion(a, 0xc2);
            then_wait(c, t, 0x1000_1640, 0x1000_1fa0);
            let at = c.data(t);
            c.set_u32(at, a);
        }
        0x1000_1640 => {
            c.end_motion();
            c.end(t);
        }
        _ => return false,
    }
    true
}

/// magic_0194: the attacker's effect motion 0x62; 43 frames on sounds 0 and 1, a part on its element 0x8c and
/// a flying object from there towards the first target's option point 6 (no part; 10 frames); 10 frames on a
/// part on the target, 2 more the hits; the end motion when the attacker's motion ends; the end once alone.
fn m0194(c: &mut Ctx, f: u32, t: u32) -> bool {
    match f {
        0x1000_1000 => {
            c.set_u32(0x100a_abd8, 0);
            c.set_u32(0x100a_abd4, 0);
            then_wait(c, t, 0x1000_1050, 0x1000_1f90);
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_1fb0);
        }
        0x1000_10a0 => {
            let a = c.attacker();
            c.set_motion(a, 0x62);
            then_count(c, t, 0x1000_10f0, 0x2b);
        }
        0x1000_10f0 => {
            c.sound(0);
            c.sound(1);
            c.create(0x1000_1280);
            c.create(0x1000_1370);
            then_count(c, t, 0x1000_1170, 10);
        }
        0x1000_1170 => {
            c.create(0x1000_1620);
            then_count(c, t, 0x1000_11c0, 2);
        }
        0x1000_11c0 => {
            let target = c.target(0);
            c.hits(target, 0);
            then_wait(c, t, 0x1000_1230, 0x1000_1f50);
            let a = c.attacker();
            let at = c.data(t);
            c.set_u32(at, a);
        }
        0x1000_1230 => {
            c.end_motion();
            then_wait(c, t, 0x1000_1270, 0x1000_1fd0);
        }
        0x1000_1270 => c.end(t),
        0x1000_1280 => {
            let a = c.attacker();
            c.attach(t, a, 0x8c);
            bits(c, t + task::PLACE, [0xbff3_3333, 0, 0, 0]);
            bits(c, t + task::TURN, [0, 0, 0x42b4_0000, 0]);
            scale(c, t, 0x3e4c_cccd);
            c.par(t, 0, 1);
            then_wait(c, t, 0x1000_1270, 0x1000_1f70);
        }
        0x1000_1370 => {
            let m = c.u32(t + task::MODE);
            c.set_u32(t + task::MODE, m | 0x2000);
            let a = c.element_place(c.attacker(), 0x8c);
            let b = c.point_place(c.target(0), 6);
            let dir = normalize(std::array::from_fn(|k| b[k] - a[k]));
            let a: [f32; 4] = std::array::from_fn(|k| a[k] - dir[k] * 14.0);
            let b: [f32; 4] = std::array::from_fn(|k| b[k] - dir[k] * 18.0);
            c.set_vec(t + task::PLACE, [a[0], a[1], a[2], 0.0]);
            let v = |k: usize| (b[k] - a[k]) * 0.1;
            c.set_vec(t + task::SPEED, [v(0), v(1), v(2), 0.0]);
            bits(c, t + task::TURN, [0x42b4_0000, 0, 0, 0]);
            bits(c, t + task::SCALE, [0x3d4c_cccd, 0x3ecc_cccd, 0x3d4c_cccd, 0]);
            bits(c, t + task::SCALE_SPEED, [0xba00_7358, 0x3c23_d70a, 0xbba0_902e, 0]);
            bits(c, t + task::COLOUR_SPEED, [0, 0, 0, 0xbdb8_51ec]);
            then_count(c, t, 0x1000_1270, 10);
        }
        0x1000_1620 => {
            c.sound(2);
            let target = c.target(0);
            c.attach_point(t, target, 6);
            c.mode(t, 0x10);
            scale(c, t, 0x3e4c_cccd);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1270, 0x1000_1f70);
        }
        _ => return false,
    }
    true
}

/// An object's mode bits set directly (not through 0x6ec).
fn mode_or(c: &mut Ctx, t: u32, bits: u32) {
    let m = c.u32(t + task::MODE);
    c.set_u32(t + task::MODE, m | bits);
}

/// Set the next function, push a motion wait on the attacker (0x708, 0x704 to 0x6ac, the data the slot).
fn then_motion(c: &mut Ctx, t: u32, next: u32, wait: u32, slot: u32) {
    then_wait(c, t, next, wait);
    let at = c.data(t);
    c.set_u32(at, slot);
}

/// magic_0359: the attacker steps forward (move kind 2) in its motion 0xb2 with sound 0 and a part on its
/// point 0 (one a frame from a count, DLL 10083e14 / e18), sprite pairs on its elements 0x1b and 0x2b every
/// frame of its motion; then 0xb3 with a part, a shake (mode 4, π a frame, 30 frames, 10 + rand % 4), a blur
/// (mode 2, 0x40, 30 frames) and the hits on target −5; 0xb4 stepping back (kind 1); 0xb5 with one more part
/// set; the end motion; the end once alone.
fn m0359(c: &mut Ctx, f: u32, t: u32) -> bool {
    const LEFT: u32 = 0x1008_3e14;
    const ALL: u32 = 0x1008_3e18;
    const WAIT_MOTION: u32 = 0x1000_2230;
    match f {
        0x1000_1000 => {
            c.set_u32(ALL, 8);
            c.set_u32(LEFT, 8);
            then_wait(c, t, 0x1000_1050, 0x1000_2270);
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_2290);
        }
        0x1000_10a0 => {
            let a = c.attacker();
            c.sound(0);
            c.timed_move(a, 2, 0, 0.0, 0x20, 0x20, 0x20, 0.0, 0.0, 0.0, 0.0);
            c.set_motion(a, 0xb2);
            c.create(0x1000_1530);
            then_count(c, t, 0x1000_1160, 4);
        }
        0x1000_1160 => {
            let a = c.attacker();
            c.create(0x1000_14d0);
            then_motion(c, t, 0x1000_11c0, WAIT_MOTION, a);
        }
        0x1000_11c0 => {
            let a = c.attacker();
            c.set_motion(a, 0xb3);
            c.create(0x1000_1420);
            c.shake(4, f32::from_bits(0x4049_0fdb), 0x1e, 10, 4);
            c.blur(2, 0x40, 0x1e);
            c.hits(0xffff_fffb, 0);
            then_motion(c, t, 0x1000_1280, WAIT_MOTION, a);
        }
        0x1000_1280 => {
            let a = c.attacker();
            c.timed_move(a, 1, 0, 0.0, 0x18, 0x20, 0x20, 0.0, 0.0, 0.0, 0.0);
            c.set_motion(a, 0xb4);
            c.set_u32(ALL, 1);
            c.set_u32(LEFT, 1);
            then_motion(c, t, 0x1000_1340, WAIT_MOTION, a);
        }
        0x1000_1340 => {
            let a = c.attacker();
            c.set_motion(a, 0xb5);
            c.set_u32(ALL, 3);
            c.set_u32(LEFT, 3);
            c.create(0x1000_1530);
            then_motion(c, t, 0x1000_13d0, WAIT_MOTION, a);
        }
        0x1000_13d0 => {
            c.end_motion();
            then_wait(c, t, 0x1000_1410, 0x1000_22b0);
        }
        0x1000_1410 => c.end(t),
        0x1000_1420 => {
            c.sound(1);
            let a = c.attacker();
            c.attach_point(t, a, 0);
            c.mode(t, 0x40);
            scale(c, t, 0x3f66_6666);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1410, 0x1000_2250);
        }
        0x1000_14d0 | 0x1000_1530 => {
            // Every frame while the count lasts.
            if (c.u32(LEFT) as i32) < 1 {
                c.set_next(t, 0x1000_1410);
                return true;
            }
            if f == 0x1000_14d0 {
                c.create(0x1000_1580);
                c.create(0x1000_16d0);
            } else {
                c.create(0x1000_1820);
            }
            let n = c.u32(LEFT).wrapping_sub(1);
            c.set_u32(LEFT, n);
        }
        0x1000_1580 | 0x1000_16d0 => {
            let n = (c.u32(LEFT) as i32).wrapping_add(1);
            let all = c.u32(ALL) as i32 as f32;
            let r = c.rand();
            let a = c.attacker();
            c.attach(t, a, if f == 0x1000_1580 { 0x1b } else { 0x2b });
            c.mode(t, 0x40);
            mode_or(c, t, 0x4000);
            c.set_vec(t + task::TURN, [0.0, 0.0, r as f32 / 32767.0 * 360.0, 0.0]);
            let alpha = n as f32 / all;
            c.set_vec(
                t + task::COLOUR,
                [
                    f32::from_bits(0x3f4c_cccd),
                    f32::from_bits(0x3f40_0000),
                    f32::from_bits(0x3f33_3333),
                    alpha,
                ],
            );
            scale(c, t, 0x3f0c_cccd);
            c.anime(t, 0);
            then_count(c, t, 0x1000_1410, 0x20);
        }
        0x1000_1820 => {
            let a = c.attacker();
            c.attach_point(t, a, 0);
            c.mode(t, 0x40);
            bits(c, t + task::PLACE, [0, 0xbf80_0000, 0, 0]);
            scale(c, t, 0x3f00_0000);
            c.par(t, 0, 1);
            then_wait(c, t, 0x1000_1410, 0x1000_2250);
        }
        _ => return false,
    }
    true
}

/// magic_0522: the attacker's motion 0xb2 then 0xb3; 84 frames on a part on its point 0 12 below, then six
/// sprites a frame (10 frames of them, DLL 100a8974) rising from its elements 0x1a / 0xf, a part on its point
/// 0, every target's hits 10 frames later; the attacker hidden (MsSetMonVisible 0), the end motion, the end
/// once alone.
fn m0522(c: &mut Ctx, f: u32, t: u32) -> bool {
    const ROUNDS: u32 = 0x100a_8974;
    match f {
        0x1000_1000 => {
            c.set_u32(ROUNDS, 0);
            then_wait(c, t, 0x1000_1040, 0x1000_2250);
        }
        0x1000_1040 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1090, 0x1000_2270);
        }
        0x1000_1090 => {
            c.sound(0);
            c.create(0x1000_1720);
            then_count(c, t, 0x1000_10f0, 0x54);
        }
        0x1000_10f0 => {
            c.create(0x1000_1290);
            then_count(c, t, 0x1000_1140, 2);
        }
        0x1000_1140 => {
            for _ in 0..6 {
                c.create(0x1000_1480);
            }
            let n = c.u32(ROUNDS).wrapping_add(1);
            c.set_u32(ROUNDS, n);
            if 9 < n as i32 {
                then_count(c, t, 0x1000_11b0, 10);
            }
        }
        0x1000_11b0 => {
            c.create(0x1000_1360);
            then_count(c, t, 0x1000_1200, 8);
        }
        0x1000_1200 => {
            let a = c.attacker();
            c.set_visible(a, 2, 0);
            then_wait(c, t, 0x1000_1250, 0x1000_2290);
        }
        0x1000_1250 => {
            c.end_motion();
            c.set_next(t, 0x1000_1280);
        }
        0x1000_1280 => c.end(t),
        0x1000_1290 => {
            let a = c.attacker();
            c.attach_point(t, a, 0);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0xc140_0000, 0, 0]);
            scale(c, t, 0x3e19_999a);
            c.par(t, 0, 1);
            then_wait(c, t, 0x1000_1280, 0x1000_2230);
        }
        0x1000_1360 => {
            let a = c.attacker();
            c.attach_point(t, a, 0);
            c.mode(t, 0x10);
            scale(c, t, 0x3f4c_cccd);
            c.par(t, 0, 0);
            then_count(c, t, 0x1000_1400, 10);
        }
        0x1000_1400 => {
            let n = c.main(super::rcef::main::TARGET_COUNT) as i32;
            for i in 0..n.max(0) as u32 {
                let target = c.target(i);
                c.hits(target, 0);
            }
            then_wait(c, t, 0x1000_1280, 0x1000_2230);
        }
        0x1000_1480 => {
            let a = c.attacker();
            let r1 = c.rand();
            let s = rand_range(c, 0.06, 0.02);
            let odd = c.rand() % 2 != 0;
            let mut p = c.element_place(a, if odd { 0xf } else { 0x1a });
            p[1] += c.rand() as f32 / 32767.0 * 5.0;
            let angle = c.rand() as f32 / 32767.0 * 6.283_185_5;
            let speed = rand_range(c, 0.6, 0.0);
            let (cs, sn) = ((f64::from(angle)).cos() as f32, (f64::from(angle)).sin() as f32);
            let up = rand_range(c, 0.2, 0.0);
            mode_or(c, t, 0x4000);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            c.set_vec(t + task::SPEED, [cs * speed, up, sn * speed, 0.0]);
            c.set_vec(t + task::TURN, [0.0, 0.0, r1 as f32 / 32767.0 * 360.0, 0.0]);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            bits(c, t + task::SCALE_SPEED, [0x3ca3_d70a, 0x3ca3_d70a, 0x3ca3_d70a, 0]);
            bits(c, t + task::COLOUR_SPEED, [0, 0, 0, 0xbd38_51ec]);
            c.anime(t, 0);
            then_count(c, t, 0x1000_1280, 0x14);
        }
        0x1000_1720 => {
            let a = c.attacker();
            c.set_motion(a, 0xb2);
            then_motion(c, t, 0x1000_1780, 0x1000_2210, a);
        }
        0x1000_1780 => {
            let a = c.attacker();
            c.set_motion(a, 0xb3);
            then_count(c, t, 0x1000_1280, 10);
        }
        _ => return false,
    }
    true
}

/// magic_0195: seven strikes, twice. At the start each of seven slots (in a random order) takes a target's
/// option point 6, or with the targets used up a random target's point 0 moved 10..20 out in a random ground
/// direction (DLL 100a1114 the kinds, 100a10f8 the targets, 100a1130 the places). Each strike (its frames
/// from the table at 100a0860) a part on the attacker's element (the table at 100a087c) and a flying object
/// from there to the place, which leaves a part there (kind 1 strikes land the hits, the second round's
/// without flag 8, with sound 1).
fn m0195(c: &mut Ctx, f: u32, t: u32) -> bool {
    const STEP: u32 = 0x100a_10f4;
    const ROUND: u32 = 0x100a_11a0;
    const KINDS: u32 = 0x100a_1114;
    const TARGETS: u32 = 0x100a_10f8;
    const PLACES: u32 = 0x100a_1130;
    const WAITS: u32 = 0x100a_0860;
    const ELEMENTS: u32 = 0x100a_087c;
    match f {
        0x1000_1000 => {
            c.set_u32(STEP, 0);
            c.set_u32(ROUND, 0);
            for i in 0..7 {
                c.set_u32(KINDS + 4 * i, 0);
                c.set_u32(TARGETS + 4 * i, 0);
            }
            let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
            for i in 0..7u32 {
                let r = loop {
                    let r = (c.rand() % 7) as u32;
                    if c.u32(KINDS + 4 * r) == 0 {
                        break r;
                    }
                };
                let place = PLACES + r * 0x10;
                if (i as i32) < count {
                    let target = c.target(i);
                    let p = c.point_place(target, 6);
                    c.set_vec(place, p);
                    c.set_u32(KINDS + 4 * r, 1);
                    c.set_u32(TARGETS + 4 * r, target);
                } else {
                    if count <= 0 {
                        log::error!(
                            "effect {}: rcef 0195 with no target (the original divides by 0)",
                            c.e.magic
                        );
                        return true;
                    }
                    let k = (c.rand() % count) as u32;
                    let p = c.point_place(c.target(k), 0);
                    c.set_vec(place, p);
                    let dir = c.random_ground();
                    let out = rand_range(c, 10.0, 10.0);
                    c.set_u32(KINDS + 4 * r, 2);
                    c.set_u32(TARGETS + 4 * r, 0xffff_ffff);
                    let p = c.vec(place);
                    c.set_vec(place, std::array::from_fn(|k| p[k] + dir[k] * out));
                }
            }
            then_wait(c, t, 0x1000_1220, 0x1000_22a0);
        }
        0x1000_1220 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1270, 0x1000_22c0);
        }
        0x1000_1270 => {
            c.create(0x1000_1990);
            let a = c.attacker();
            c.set_motion(a, 0x72);
            c.go_to(t, 0x1000_12c0);
        }
        0x1000_12c0 => {
            let step = c.u32(STEP);
            let n = c.u32(WAITS + 4 * step) as i32;
            then_count(c, t, 0x1000_1300, n);
        }
        0x1000_1300 => {
            c.create(0x1000_1430);
            c.create(0x1000_1520);
            c.set_next(t, 0x1000_1350);
        }
        0x1000_1350 => {
            let a = c.attacker();
            let step = c.u32(STEP).wrapping_add(1);
            c.set_u32(STEP, step);
            if (step as i32) < 7 {
                c.go_to(t, 0x1000_12c0);
                return true;
            }
            let round = c.u32(ROUND).wrapping_add(1);
            c.set_u32(ROUND, round);
            let next = if (round as i32) < 2 {
                c.set_u32(STEP, 0);
                0x1000_1270
            } else {
                0x1000_13f0
            };
            then_motion(c, t, next, 0x1000_2260, a);
        }
        0x1000_13f0 => {
            c.end_motion();
            c.set_next(t, 0x1000_1420);
        }
        0x1000_1420 => c.end(t),
        0x1000_1430 => {
            let a = c.attacker();
            let e = c.u32(ELEMENTS + 4 * c.u32(STEP));
            c.attach(t, a, e);
            bits(c, t + task::PLACE, [0xbff3_3333, 0, 0, 0]);
            bits(c, t + task::TURN, [0, 0, 0x42b4_0000, 0]);
            scale(c, t, 0x3dcc_cccd);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1420, 0x1000_2280);
        }
        0x1000_1520 => {
            let step = c.u32(STEP);
            let at = c.data(t);
            c.set_u32(at, step);
            let round = c.u32(ROUND);
            c.set_u32(at + 4, round);
            mode_or(c, t, 0x2000);
            let a = c.element_place(c.attacker(), c.u32(ELEMENTS + 4 * step));
            let p = c.vec(PLACES + c.u32(STEP) * 0x10);
            let dir = normalize(std::array::from_fn(|k| p[k] - a[k]));
            let a: [f32; 4] = std::array::from_fn(|k| a[k] - dir[k] * 14.0);
            c.set_vec(t + task::PLACE, [a[0], a[1], a[2], 0.0]);
            let v = |k: usize| ((p[k] - dir[k] * 18.0) - a[k]) * 0.1;
            c.set_vec(t + task::SPEED, [v(0), v(1), v(2), 0.0]);
            bits(c, t + task::TURN, [0x42b4_0000, 0, 0, 0]);
            bits(c, t + task::SCALE, [0x3d4c_cccd, 0x3ecc_cccd, 0x3d4c_cccd, 0]);
            bits(c, t + task::SCALE_SPEED, [0xba00_7358, 0x3c23_d70a, 0xbba0_902e, 0]);
            bits(c, t + task::COLOUR_SPEED, [0, 0, 0, 0xbdb8_51ec]);
            then_count(c, t, 0x1000_17d0, 10);
        }
        0x1000_17d0 => {
            let n = c.create(0x1000_1830);
            let (from, to) = (c.data(t), c.data(n));
            let (step, round) = (c.u32(from), c.u32(from + 4));
            c.set_u32(to, step);
            c.set_u32(to + 4, round);
            c.end(t);
        }
        0x1000_1830 => {
            let i = c.u32(c.data(t));
            let kind = c.u32(KINDS + 4 * i);
            let p = c.vec(PLACES + i * 0x10);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            scale(c, t, 0x3e4c_cccd);
            c.par(t, 0, kind);
            if kind == 1 {
                then_count(c, t, 0x1000_1910, 2);
                return true;
            }
            then_wait(c, t, 0x1000_1420, 0x1000_2280);
        }
        0x1000_1910 => {
            let at = c.data(t);
            let (i, round) = (c.u32(at), c.u32(at + 4));
            c.sound(1);
            let target = c.u32(TARGETS + 4 * i);
            c.hits(target, if round == 0 { 8 } else { 0 });
            then_wait(c, t, 0x1000_1420, 0x1000_2280);
        }
        0x1000_1990 => then_count(c, t, 0x1000_19c0, 0x20),
        0x1000_19c0 => {
            c.sound(0);
            c.end(t);
        }
        _ => return false,
    }
    true
}

/// magic_0300: stream 2; the attacker's motion 0x6a with sounds 0 and 2 (once loaded), a part on its element
/// 0x25 23 below (record 4); a part dropping from there, one rising under the first target's point 6 (150
/// below), one on the target's point 0; the target's hits with sound 1; the end once alone and its sounds
/// loaded.
fn m0300(c: &mut Ctx, f: u32, t: u32) -> bool {
    match f {
        0x1000_1000 => {
            c.stream_cue(2, 0);
            then_wait(c, t, 0x1000_1050, 0x1000_2130);
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_2150);
        }
        0x1000_10a0 => {
            c.sound(0);
            c.sound_when_loaded(2);
            c.create(0x1000_1280);
            c.create(0x1000_1300);
            then_count(c, t, 0x1000_1120, 8);
        }
        0x1000_1120 => {
            c.create(0x1000_13c0);
            then_count(c, t, 0x1000_1170, 0x14);
        }
        0x1000_1170 => {
            c.create(0x1000_14f0);
            c.create(0x1000_1600);
            then_count(c, t, 0x1000_11d0, 8);
        }
        0x1000_11d0 => {
            let target = c.target(0);
            c.sound(1);
            c.hits(target, 0);
            then_wait(c, t, 0x1000_1230, 0x1000_2170);
        }
        0x1000_1230 => then_wait(c, t, 0x1000_1270, 0x1000_2190),
        0x1000_1270 => c.end(t),
        0x1000_1280 => {
            let a = c.attacker();
            c.set_motion(a, 0x6a);
            then_motion(c, t, 0x1000_12e0, 0x1000_20f0, a);
        }
        0x1000_12e0 => {
            c.end_motion();
            c.end(t);
        }
        0x1000_1300 => {
            let a = c.attacker();
            c.attach(t, a, 0x25);
            bits(c, t + task::PLACE, [0, 0xc1b8_0000, 0, 0]);
            scale(c, t, 0x3d4c_cccd);
            c.par(t, 0, 4);
            then_wait(c, t, 0x1000_1270, 0x1000_2110);
        }
        0x1000_13c0 => {
            let a = c.attacker();
            let (_, p) = c.element_point(a, 0x25, [0.0, f32::from_bits(0xc1b8_0000), 0.0, 0.0]);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            bits(c, t + task::SPEED, [0, 0xc170_0000, 0, 0]);
            scale(c, t, 0x3d38_51ec);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1270, 0x1000_2110);
        }
        0x1000_14f0 => {
            let p = c.point_place(c.target(0), 6);
            c.set_vec(t + task::PLACE, [p[0], p[1] - 150.0, p[2], 0.0]);
            bits(c, t + task::SPEED, [0, 0x4170_0000, 0, 0]);
            scale(c, t, 0x3d38_51ec);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1270, 0x1000_2110);
        }
        0x1000_1600 => {
            let target = c.target(0);
            c.attach_point(t, target, 0);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0xbdcc_cccd, 0, 0]);
            scale(c, t, 0x3d75_c28f);
            c.par(t, 0, 1);
            then_wait(c, t, 0x1000_1270, 0x1000_2110);
        }
        _ => return false,
    }
    true
}

/// magic_0313: a beam from the attacker's element 0xc sweeping between the facings (DLL 100a289c..) of the
/// first, middle and last targets' option points 6 (its length scale the farthest's distance / 400): two parts
/// (records 1 and 2) on element 0x45 sweep there and back over 60 frames each (eased, 0x788 mode 1), the hits
/// on the three targets in turn (30, 25, 20 frames apart) with a part on each; stream 1, sounds 0 and 1.
fn m0313(c: &mut Ctx, f: u32, t: u32) -> bool {
    const FRAMES_A: u32 = 0x100a_2894;
    const FRAMES_B: u32 = 0x100a_2898;
    const ANGLES: u32 = 0x100a_289c;
    const INDICES: u32 = 0x100a_28a8;
    const LENGTH: u32 = 0x100a_28b4;
    const WAIT_PAR: u32 = 0x1000_24c0;
    // The sweeps: from angle 1 to 2 and back, a frame each, 60 frames a way.
    let sweep = |c: &mut Ctx, t: u32, count: u32, back: bool, done_next: u32, reset: bool| {
        let (a1, a2) = (c.f32(ANGLES + 4), c.f32(ANGLES + 8));
        let (from, to) = if back { (a2, a1) } else { (a1, a2) };
        let n = c.u32(count) as i32;
        let v = Ctx::between(from, to, n as f32 / 60.0, 1);
        let n = n + 1;
        c.set_u32(count, n as u32);
        c.set_vec(t + task::TURN, [0.0, v, 0.0, 0.0]);
        if 0x3b < n {
            if reset {
                c.set_u32(count, 0);
            }
            then_wait(c, t, done_next, WAIT_PAR);
        }
    };
    match f {
        0x1000_1000 => {
            let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
            c.set_u32(INDICES, (count / 2) as u32);
            c.set_u32(INDICES + 8, (count - 1) as u32);
            c.set_u32(INDICES + 4, 0);
            let a = c.element_place(c.attacker(), 0xc);
            let mut far = 0.0f32;
            for k in 0..3 {
                let i = c.u32(INDICES + 4 * k);
                let p = c.point_place(c.target(i), 6);
                let v = [p[0] - a[0], 0.0, p[2] - a[2], 0.0];
                let len = super::rcef::length3(v);
                if len > far {
                    far = len;
                }
                let v = normalize(v);
                let mut angle = f64::from(v[2]).acos() as f32;
                if v[0] > 0.0 {
                    angle = 6.283_185_5 - angle;
                }
                c.set_f32(ANGLES + 4 * k, (6.283_185_5 - angle) * 57.295_78);
            }
            c.set_f32(LENGTH, far / 400.0);
            c.set_u32(FRAMES_A, 0);
            c.set_u32(FRAMES_B, 0);
            c.stream_cue(1, 0);
            then_wait(c, t, 0x1000_11f0, 0x1000_24e0);
        }
        0x1000_11f0 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1240, 0x1000_2500);
        }
        0x1000_1240 => {
            let a = c.attacker();
            c.set_motion(a, 0xb2);
            c.create(0x1000_1340);
            c.create(0x1000_1630);
            c.create(0x1000_18f0);
            then_motion(c, t, 0x1000_12f0, 0x1000_24a0, a);
        }
        0x1000_12f0 => {
            c.end_motion();
            then_wait(c, t, 0x1000_1330, 0x1000_2520);
        }
        0x1000_1330 => c.end(t),
        0x1000_1340 | 0x1000_1630 => {
            let a = c.attacker();
            c.attach(t, a, 0x45);
            c.mode(t, 0x140);
            let len = c.u32(LENGTH);
            if f == 0x1000_1340 {
                bits(c, t + task::PLACE, [0, 0, 0xc0a0_0000, 0]);
                bits(c, t + task::SCALE, [0xbdcc_cccd, 0x3dcc_cccd, len, 0]);
                then_count(c, t, 0x1000_1400, 0x14);
            } else {
                bits(c, t + task::PLACE, [0, 0x4100_0000, 0, 0]);
                bits(c, t + task::SCALE, [0x3dcc_cccd, 0x3dcc_cccd, len, 0]);
                then_count(c, t, 0x1000_16f0, 0x14);
            }
        }
        0x1000_1400 => {
            c.sound(0);
            c.sound_when_loaded(1);
            let a1 = c.u32(ANGLES + 4);
            bits(c, t + task::TURN, [0, a1, 0, 0]);
            c.par(t, 0, 1);
            c.set_u32(FRAMES_B, 0);
            then_count(c, t, 0x1000_14a0, 10);
        }
        0x1000_14a0 => sweep(c, t, FRAMES_B, false, 0x1000_1570, true),
        0x1000_1570 => sweep(c, t, FRAMES_B, true, 0x1000_1330, false),
        0x1000_16f0 => {
            let a1 = c.u32(ANGLES + 4);
            bits(c, t + task::TURN, [0, a1, 0, 0]);
            c.par(t, 0, 2);
            c.set_u32(FRAMES_A, 0);
            c.set_next(t, 0x1000_1760);
        }
        0x1000_1760 => sweep(c, t, FRAMES_A, false, 0x1000_1830, true),
        0x1000_1830 => sweep(c, t, FRAMES_A, true, 0x1000_1330, false),
        0x1000_18f0 => then_count(c, t, 0x1000_1920, 0x1e),
        0x1000_1920 | 0x1000_1980 | 0x1000_19e0 => {
            let n = c.create(0x1000_1a40);
            let (k, next) = match f {
                0x1000_1920 => (1, Some((0x1000_1980, 0x19))),
                0x1000_1980 => (0, Some((0x1000_19e0, 0x14))),
                _ => (2, None),
            };
            let i = c.u32(INDICES + 4 * k);
            let at = c.data(n);
            c.set_u32(at, i);
            match next {
                Some((g, w)) => then_count(c, t, g, w),
                None => then_wait(c, t, 0x1000_1330, WAIT_PAR),
            }
        }
        0x1000_1a40 => {
            let target = c.target(c.u32(c.data(t)));
            c.attach_point(t, target, 6);
            c.mode(t, 0x10);
            scale(c, t, 0x3e80_0000);
            c.hits(target, 0);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1330, WAIT_PAR);
        }
        _ => return false,
    }
    true
}

/// A task's data word `k` at its current level.
fn data_word(c: &Ctx, t: u32, k: u32) -> u32 {
    c.u32(c.data(t) + 4 * k)
}

fn set_data_word(c: &mut Ctx, t: u32, k: u32, v: u32) {
    let at = c.data(t) + 4 * k;
    c.set_u32(at, v);
}

/// magic_0526: the attacker turns to each target in turn (0x730) and plays 0xba / 0xbb; for each a part on its
/// element 0x31 and a shot flying an eighth of the way a frame to the target's point 6, which after 8 frames
/// lands its hits with a part there; 0xbc, the end motion.
fn m0526(c: &mut Ctx, f: u32, t: u32) -> bool {
    const NEXT: u32 = 0x1007_d454;
    const WAIT_MOTION: u32 = 0x1000_20e0;
    let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
    match f {
        0x1000_1000 => {
            c.set_u32(NEXT, 0);
            then_wait(c, t, 0x1000_1040, 0x1000_2120);
        }
        0x1000_1040 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1090, 0x1000_2140);
        }
        0x1000_1090 => {
            let a = c.attacker();
            let target = c.target(0);
            c.turn(a, 2, target as u8, 2, 4);
            c.set_motion(a, 0xba);
            then_count(c, t, 0x1000_1100, 0x23);
        }
        0x1000_1100 | 0x1000_1230 => {
            c.create(0x1000_1380);
            c.go_to(t, if f == 0x1000_1100 { 0x1000_1140 } else { 0x1000_1270 });
        }
        0x1000_1140 => {
            let a = c.attacker();
            c.create(0x1000_1450);
            let n = c.u32(NEXT).wrapping_add(1);
            c.set_u32(NEXT, n);
            let next = if count < 2 { 0x1000_12e0 } else { 0x1000_11c0 };
            then_motion(c, t, next, WAIT_MOTION, a);
        }
        0x1000_11c0 => {
            let a = c.attacker();
            let target = c.target(c.u32(NEXT));
            c.turn(a, 2, target as u8, 4, 8);
            c.set_motion(a, 0xbb);
            then_count(c, t, 0x1000_1230, 0x1e);
        }
        0x1000_1270 => {
            let n = c.create(0x1000_1450);
            let i = c.u32(NEXT);
            set_data_word(c, n, 0, i);
            let i = i.wrapping_add(1);
            c.set_u32(NEXT, i);
            if (i as i32) < count {
                c.go_to(t, 0x1000_11c0);
                return true;
            }
            c.go_to(t, 0x1000_12e0);
        }
        0x1000_12e0 => {
            let a = c.attacker();
            c.set_motion(a, 0xbc);
            then_motion(c, t, 0x1000_1340, WAIT_MOTION, a);
        }
        0x1000_1340 => {
            c.end_motion();
            c.set_next(t, 0x1000_1370);
        }
        0x1000_1370 => c.end(t),
        0x1000_1380 => {
            let a = c.attacker();
            c.attach(t, a, 0x31);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0, 0xc0a0_0000, 0]);
            scale(c, t, 0x3e4c_cccd);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1370, 0x1000_2100);
        }
        0x1000_1450 => {
            let a = c.attacker();
            c.sound(0);
            let i = data_word(c, t, 0);
            let target = c.target(i);
            let n = c.create(0x1000_1650);
            set_data_word(c, n, 0, i);
            let p = c.element_place(a, 0x31);
            let q = c.point_place(target, 6);
            let d: [f32; 4] = std::array::from_fn(|k| q[k] - p[k]);
            // Its length (0x714) is taken and not used.
            let _ = super::rcef::length3(d);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            c.set_vec(t + task::SPEED, [d[0] * 0.125, d[1] * 0.125, d[2] * 0.125, 0.0]);
            scale(c, t, 0x3e4c_cccd);
            c.par(t, 0, 2);
            then_count(c, t, 0x1000_1370, 8);
        }
        0x1000_1650 => {
            let target = c.target(data_word(c, t, 0));
            c.attach_point(t, target, 6);
            c.mode(t, 0x10);
            scale(c, t, 0x3e19_999a);
            then_count(c, t, 0x1000_16e0, 8);
        }
        0x1000_16e0 => {
            let target = c.target(data_word(c, t, 0));
            c.hits(target, 0);
            c.par(t, 0, 1);
            then_wait(c, t, 0x1000_1370, 0x1000_2100);
        }
        _ => return false,
    }
    true
}

/// The bolt effects (0191, 0534): a shot (record 1) from the attacker towards a target's point 6 at a sixth
/// of its length a frame (its frame count in data word 1), three trailing sprites a frame on the way, at the
/// target its hits with a part (record 2).
struct Bolt {
    step_fn: u32,
    trail_fn: u32,
    trail_end_fn: u32,
    spark_fn: u32,
    spark_end_fn: u32,
    hit_fn: u32,
    end_fn: u32,
    par_wait: u32,
    /// The hit plays sound 1 first (0415).
    hit_sound: bool,
}

/// The shot's set-up from `from` (the attacker's element place) to target `i`'s point 6.
fn bolt_shot(c: &mut Ctx, b: &Bolt, t: u32, from: [f32; 4]) {
    let target = c.target(data_word(c, t, 0));
    let to = c.point_place(target, 6);
    let d: [f32; 4] = std::array::from_fn(|k| to[k] - from[k]);
    let len = super::rcef::length3(d);
    bolt_shot_with(c, b, t, from, d, len, false);
}

/// The shot over `d` in `len` / 6 frames (with `vibrate`, 0x828(0, 0) after its sound).
fn bolt_shot_with(c: &mut Ctx, b: &Bolt, t: u32, from: [f32; 4], d: [f32; 4], len: f32, vibrate: bool) {
    let n = (len / 6.0) as i32;
    let k = 1.0 / n as f32;
    c.set_vec(t + task::PLACE, [from[0], from[1], from[2], 0.0]);
    c.set_vec(t + task::SPEED, [d[0] * k, d[1] * k, d[2] * k, 0.0]);
    scale(c, t, 0x3e2e_147b);
    set_data_word(c, t, 1, n as u32);
    c.sound(0);
    if vibrate {
        c.vibrate(0, 0);
    }
    c.par(t, 0, 1);
    c.set_next(t, b.step_fn);
}

/// The bolt's shared run functions; false for the others.
fn bolt(c: &mut Ctx, b: &Bolt, f: u32, t: u32) -> bool {
    match f {
        _ if f == b.step_fn => {
            let left = data_word(c, t, 1).wrapping_sub(1);
            set_data_word(c, t, 1, left);
            if (left as i32) < 1 {
                let n = c.create(b.hit_fn);
                let i = data_word(c, t, 0);
                set_data_word(c, n, 0, i);
                c.end(t);
                return true;
            }
            // 0xeb8 is the pointer as the PC keeps it: the shot itself.
            for g in [b.trail_fn, b.spark_fn, b.spark_fn] {
                let n = c.create(g);
                set_data_word(c, n, 0, t);
            }
        }
        _ if f == b.trail_fn => {
            let o = data_word(c, t, 0);
            let r1 = c.rand();
            let s = rand_range(c, 0.15, 0.15);
            mode_or(c, t, 0x4000);
            let (p, v) = (c.vec(o + task::PLACE), c.vec(o + task::SPEED));
            let r3 = rand_range(c, 0.1, 0.1);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            c.set_vec(t + task::SPEED, [v[0] * 0.06, v[1] * 0.06 - r3, v[2] * 0.06, 0.0]);
            c.set_vec(t + task::TURN, [0.0, 0.0, r1 as f32 / 32767.0 * 360.0, 0.0]);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            bits(c, t + task::SCALE_SPEED, [0x3c03_126f, 0x3c03_126f, 0x3c03_126f, 0]);
            c.anime(t, 0);
            then_count(c, t, b.trail_end_fn, 0x14);
        }
        _ if f == b.trail_end_fn => {
            bits(c, t + task::COLOUR_SPEED, [0, 0, 0, 0xbda3_d70a]);
            then_count(c, t, b.end_fn, 0xc);
        }
        _ if f == b.spark_fn => {
            let o = data_word(c, t, 0);
            let r1 = c.rand();
            let s = rand_range(c, 0.15, 0.25);
            mode_or(c, t, 0x4000);
            let (p, v) = (c.vec(o + task::PLACE), c.vec(o + task::SPEED));
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            c.set_vec(t + task::SPEED, [v[0] * 0.1, v[1] * 0.1, v[2] * 0.1, 0.0]);
            c.set_vec(t + task::TURN, [0.0, 0.0, r1 as f32 / 32767.0 * 360.0, 0.0]);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            bits(c, t + task::COLOUR, [0x3fb5_c28f, 0x3f8e_147b, 0x3f4c_cccd, 0x3f80_0000]);
            c.anime(t, 1);
            then_count(c, t, b.spark_end_fn, 10);
        }
        _ if f == b.spark_end_fn => {
            bits(c, t + task::COLOUR_SPEED, [0, 0, 0, 0xbe23_d70a]);
            then_count(c, t, b.end_fn, 6);
        }
        _ if f == b.hit_fn => {
            if b.hit_sound {
                c.sound(1);
            }
            let target = c.target(data_word(c, t, 0));
            c.hits(target, 0);
            c.attach_point(t, target, 6);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0, 0xc080_0000, 0]);
            scale(c, t, 0x3e99_999a);
            c.par(t, 0, 2);
            then_wait(c, t, b.end_fn, b.par_wait);
        }
        _ if f == b.end_fn => c.end(t),
        _ => return false,
    }
    true
}

/// magic_0534: the attacker's motion 0xc0 (with several targets 0xc1, a bolt every 15 frames per target, DLL
/// 1007c334), each bolt a part on its element 0x48 and a shot from there; 0xc2 turning back (0x72c), the end
/// motion.
fn m0534(c: &mut Ctx, f: u32, t: u32) -> bool {
    const NEXT: u32 = 0x1007_c334;
    const WAIT_MOTION: u32 = 0x1000_2510;
    const B: Bolt = Bolt {
        step_fn: 0x1000_1630,
        trail_fn: 0x1000_1730,
        trail_end_fn: 0x1000_1950,
        spark_fn: 0x1000_19b0,
        spark_end_fn: 0x1000_1b60,
        hit_fn: 0x1000_1bc0,
        end_fn: 0x1000_1380,
        par_wait: 0x1000_2530,
        hit_sound: false,
    };
    let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
    match f {
        0x1000_1000 => {
            c.set_u32(NEXT, 0);
            then_wait(c, t, 0x1000_1040, 0x1000_2550);
        }
        0x1000_1040 => {
            c.ready(0);
            let next = if count < 2 { 0x1000_1250 } else { 0x1000_10a0 };
            then_wait(c, t, next, 0x1000_2570);
        }
        0x1000_10a0 | 0x1000_1250 => {
            let a = c.attacker();
            c.set_motion(a, 0xc0);
            let next = if f == 0x1000_10a0 { 0x1000_1100 } else { 0x1000_12b0 };
            then_motion(c, t, next, WAIT_MOTION, a);
        }
        0x1000_1100 => {
            let a = c.attacker();
            c.set_motion(a, 0xc1);
            c.go_to(t, 0x1000_1140);
        }
        0x1000_1140 => {
            c.create(0x1000_1390);
            let n = c.create(0x1000_1430);
            let i = c.u32(NEXT);
            set_data_word(c, n, 0, i);
            c.go_to(t, 0x1000_11a0);
        }
        0x1000_11a0 => {
            let i = c.u32(NEXT).wrapping_add(1);
            c.set_u32(NEXT, i);
            let a = c.attacker();
            if (i as i32) < count {
                then_count(c, t, 0x1000_1140, 0xf);
                return true;
            }
            c.set_motion(a, 0xc2);
            c.turn(a, 1, 0, 2, 4);
            then_motion(c, t, 0x1000_1350, WAIT_MOTION, a);
        }
        0x1000_12b0 => {
            let a = c.attacker();
            c.create(0x1000_1390);
            let n = c.create(0x1000_1430);
            let i = c.u32(NEXT);
            set_data_word(c, n, 0, i);
            c.set_motion(a, 0xc2);
            then_motion(c, t, 0x1000_1350, WAIT_MOTION, a);
        }
        0x1000_1350 => {
            c.end_motion();
            c.set_next(t, 0x1000_1380);
        }
        0x1000_1390 => {
            let a = c.attacker();
            c.attach(t, a, 0x48);
            c.mode(t, 0x10);
            scale(c, t, 0x3f0c_cccd);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1380, B.par_wait);
        }
        0x1000_1430 => {
            let (_, from) = c.element_point(c.attacker(), 0x48, [0.0; 4]);
            bolt_shot(c, &B, t, from);
        }
        _ => return bolt(c, &B, f, t),
    }
    true
}

/// magic_0191: for each target in turn the attacker turns to it (0x730) and plays 0xba (then 0xbb between
/// targets), two parts on its element 0xf and a bolt from there; 0xbc turning back, the end motion.
fn m0191(c: &mut Ctx, f: u32, t: u32) -> bool {
    const NEXT: u32 = 0x1007_c5f4;
    const WAIT_MOTION: u32 = 0x1000_2500;
    const B: Bolt = Bolt {
        step_fn: 0x1000_1620,
        trail_fn: 0x1000_1720,
        trail_end_fn: 0x1000_1940,
        spark_fn: 0x1000_19a0,
        spark_end_fn: 0x1000_1b50,
        hit_fn: 0x1000_1bb0,
        end_fn: 0x1000_1340,
        par_wait: 0x1000_2520,
        hit_sound: false,
    };
    match f {
        0x1000_1000 => {
            c.set_u32(NEXT, 0);
            // 0x718 op_et_bindeff_draw_off(attacker): the ET status table holds handles, the file gives the
            // slot, so nothing matches (as in the original).
            log::trace!("effect {}: 0x718 with a slot matches no ET status entry", c.e.magic);
            then_wait(c, t, 0x1000_1060, 0x1000_2540);
        }
        0x1000_1060 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10b0, 0x1000_2560);
        }
        0x1000_10b0 => {
            let a = c.attacker();
            let target = c.target(c.u32(NEXT));
            c.turn(a, 2, target as u8, 1, 2);
            then_count(c, t, 0x1000_1110, 3);
        }
        0x1000_1110 => {
            let a = c.attacker();
            c.set_motion(a, 0xba);
            then_count(c, t, 0x1000_1160, 0x16);
        }
        0x1000_1160 => {
            c.create(0x1000_1350);
            then_count(c, t, 0x1000_11b0, 1);
        }
        0x1000_11b0 => {
            c.create(0x1000_1350);
            let n = c.create(0x1000_1440);
            let i = c.u32(NEXT);
            set_data_word(c, n, 0, i);
            let a = c.attacker();
            then_motion(c, t, 0x1000_1240, WAIT_MOTION, a);
        }
        0x1000_1240 => {
            let i = c.u32(NEXT).wrapping_add(1);
            c.set_u32(NEXT, i);
            let a = c.attacker();
            let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
            if (i as i32) < count {
                c.set_motion(a, 0xbb);
                c.go_to(t, 0x1000_10b0);
                return true;
            }
            c.set_motion(a, 0xbc);
            c.turn(a, 1, 0, 2, 4);
            then_motion(c, t, 0x1000_12f0, WAIT_MOTION, a);
        }
        0x1000_12f0 => {
            // 0x71c op_et_bindeff_draw_on(attacker): as 0x718, no entry matches.
            c.end_motion();
            c.set_next(t, 0x1000_1340);
        }
        0x1000_1350 => {
            let a = c.attacker();
            c.attach(t, a, 0xf);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0x3f80_0000, 0xc020_0000, 0]);
            bits(c, t + task::TURN, [0; 4]);
            scale(c, t, 0x3f0c_cccd);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1340, B.par_wait);
        }
        0x1000_1440 => {
            let from = c.element_place(c.attacker(), 0xf);
            bolt_shot(c, &B, t, from);
        }
        _ => return bolt(c, &B, f, t),
    }
    true
}

/// The engine's sine table at a scaled angle (32768 a half turn, 16 to a step), as the files read it through
/// the API's +0xbbc.
fn sine_at(x: f32) -> f32 {
    crate::traced_tables::sine()[((x as i32) >> 4 & 0xfff) as usize]
}

/// The arc effects (0193, 0416): their DLL globals sit in the same layout from `base` (the spread): +4 the
/// start, +0x14 the step, +0x24 the pull, +0x34 half the frames, +0x38 a sixth, +0x3c the sprite rounds, +0x40
/// a third, +0x44 the spread's low end, +0x48 the frames, +0x4c the point's matrix, +0x8c all frames, +0x90
/// the end.
struct Arc {
    base: u32,
    element: u32,
    /// The start moved along the point's z axis (0: not), the end's offset along it, the frames' divisor, the
    /// bob's three factors.
    start_back: f32,
    end_back: f32,
    divisor: f32,
    bob: [f32; 3],
    /// Functions: the set-up's part, the sprite, its step, the targets' part, the hits step's next and its
    /// wait, the end; the wait on parts.
    part_fn: u32,
    sprite_fn: u32,
    step_fn: u32,
    target_fn: u32,
    after_hits: u32,
    alone_wait: u32,
    end_fn: u32,
    par_wait: u32,
}

impl Arc {
    const SPREAD: u32 = 0;
    const START: u32 = 4;
    const STEP: u32 = 0x14;
    const PULL: u32 = 0x24;
    const HALF: u32 = 0x34;
    const SIXTH: u32 = 0x38;
    const ROUNDS: u32 = 0x3c;
    const THIRD: u32 = 0x40;
    const SPREAD_LOW: u32 = 0x44;
    const FRAMES: u32 = 0x48;
    const POINT: u32 = 0x4c;
    const ALL: u32 = 0x8c;
    const END: u32 = 0x90;
}

/// The arc's set-up: from the attacker's element (moved back along its point 0's z axis) to the targets'
/// centre (their points 0) less that axis × `end_back`, in a multiple of 6 frames by the length; the step,
/// pull and spread; sound 2 once loaded, the element's part; 5 frames on `next`.
fn arc_set_up(c: &mut Ctx, r: &Arc, t: u32, next: u32) {
    let g = |o: u32| r.base + o;
    let a = c.attacker();
    let start = c.element_place(a, r.element);
    c.set_vec(g(Arc::START), start);
    let m = c.point_matrix(a, 0);
    c.set_mat(g(Arc::POINT), &m);
    let z = c.vec(g(Arc::POINT) + 0x20);
    if r.start_back != 0.0 {
        let back: [f32; 4] = std::array::from_fn(|i| z[i] * r.start_back);
        let s = c.vec(g(Arc::START));
        c.set_vec(g(Arc::START), std::array::from_fn(|i| s[i] + back[i]));
    }
    let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
    let mut sum = [0.0f32; 4];
    for i in 0..count.max(0) as u32 {
        let p = c.point_place(c.target(i), 0);
        sum = std::array::from_fn(|k| sum[k] + p[k]);
    }
    let k = 1.0 / count as f32;
    let end: [f32; 4] = std::array::from_fn(|i| sum[i] * k + z[i] * r.end_back);
    c.set_vec(g(Arc::END), end);
    let start = c.vec(g(Arc::START));
    let d: [f32; 4] = std::array::from_fn(|i| end[i] - start[i]);
    let len = super::rcef::length3(d);
    let frames = (5 - (len / r.divisor) as i32) / 6 * 6;
    c.set_u32(g(Arc::FRAMES), frames as u32);
    let mut sixth = frames as f32 / 6.0;
    let half = frames / 2;
    c.set_u32(g(Arc::HALF), half as u32);
    let all = half * 3;
    c.set_u32(g(Arc::ALL), all as u32);
    if sixth < 1.0 {
        sixth = 1.0;
    }
    c.set_f32(g(Arc::SIXTH), sixth);
    c.set_f32(g(Arc::THIRD), sixth * 2.0);
    let k = 1.0 / frames as f32;
    let step: [f32; 4] = std::array::from_fn(|i| d[i] * k);
    c.set_vec(g(Arc::STEP), step);
    let k2 = 1.0 / (half * -2) as f32;
    let spread = 400.0 / (((all + 1) * all) / 2) as f32;
    c.set_vec(g(Arc::PULL), std::array::from_fn(|i| step[i] * k2));
    c.set_f32(g(Arc::SPREAD), spread);
    c.set_f32(g(Arc::SPREAD_LOW), spread * -0.5);
    c.sound_when_loaded(2);
    c.create(r.part_fn);
    then_count(c, t, next, 5);
}

/// Three sprites a frame for 20 frames; true while they last (else the caller's next step).
fn arc_sprites(c: &mut Ctx, r: &Arc) -> bool {
    let rounds = r.base + Arc::ROUNDS;
    if (c.u32(rounds) as i32) < 0x14 {
        for _ in 0..3 {
            c.create(r.sprite_fn);
        }
        let n = c.u32(rounds).wrapping_add(1);
        c.set_u32(rounds, n);
        return true;
    }
    false
}

/// The arc's run functions shared by both files; false for the others.
fn arc(c: &mut Ctx, r: &Arc, f: u32, t: u32) -> bool {
    let g = |o: u32| r.base + o;
    match f {
        _ if f == r.part_fn => {
            let a = c.attacker();
            c.attach(t, a, r.element);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0, 0xc120_0000, 0]);
            scale(c, t, 0x3f00_0000);
            c.par(t, 0, 1);
            then_wait(c, t, r.end_fn, r.par_wait);
        }
        _ if f == r.sprite_fn => {
            set_data_word(c, t, 0, 0);
            let n = c.rand() & 0xff;
            set_data_word(c, t, 1, n as u32);
            set_data_word(c, t, 2, 0);
            let r2 = c.rand();
            let r3 = c.rand();
            mode_or(c, t, 0x4000);
            let start = c.vec(g(Arc::START));
            c.set_vec(t + task::PLACE, [start[0], start[1], start[2], 0.0]);
            c.set_vec(t + task::TURN, [0.0, 0.0, r2 as f32 / 32767.0 * 360.0, 0.0]);
            let all = c.u32(g(Arc::ALL)) as i32 as f32;
            let grow = 0.2 / all;
            let s = r3 as f32 / 32767.0 * 0.2 + 0.1;
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            c.set_vec(t + task::SCALE_SPEED, [grow, grow, grow, 0.0]);
            let m = rand_range(c, 0.4, 0.6);
            let step = c.vec(g(Arc::STEP));
            c.set_vec(t + task::SPEED, [step[0] * m, step[1] * m, step[2] * m, 0.0]);
            c.set_vec(t + task::COLOUR_SPEED, [-0.546_875 / all, -0.585_937_5 / all, -0.390_625 / all, 0.0]);
            bits(c, t + task::COLOUR, [0x3f1c_0000, 0x3f2a_0000, 0x3ed4_0000, 0x3f80_0000]);
            c.anime(t, 0);
            c.go_to(t, r.step_fn);
        }
        _ if f == r.step_fn => {
            // Each frame: a pull across at the start and the middle, the sine bob (its change added to the
            // place's y), to the end of the frames.
            let i = data_word(c, t, 0) as i32;
            let v =
                data_word(c, t, 1) as i32 as f32 * c.f32(g(Arc::SPREAD)) / 255.0 + c.f32(g(Arc::SPREAD_LOW));
            let axis = c.vec(g(Arc::POINT));
            let p = [axis[0] * v, axis[1] * v, axis[2] * v];
            let half = c.u32(g(Arc::HALF)) as i32;
            if i == 0 {
                c.set_vec(t + task::PUSH, [p[0], p[1], p[2], 0.0]);
            }
            if i == half {
                let q = c.vec(g(Arc::PULL));
                c.set_vec(t + task::PUSH, [q[0] + p[0], q[1] + p[1], q[2] + p[2], 0.0]);
            }
            let all = c.u32(g(Arc::ALL)) as i32;
            if i == all - 10 {
                c.set_u32(t + task::COLOUR_SPEED + 0xc, 0xbdb8_51ec);
            }
            let x = if i < half { i as f32 } else { (i - half) as f32 * 0.5 + half as f32 };
            let (sixth, third) = (c.f32(g(Arc::SIXTH)), c.f32(g(Arc::THIRD)));
            let y = if sixth > x {
                sine_at(x * 32768.0 / sixth) * r.bob[0]
            } else if third > x {
                sine_at((x - sixth) * 32768.0 / sixth) * r.bob[1]
            } else {
                let frames = c.u32(g(Arc::FRAMES)) as i32 as f32;
                sine_at((x - third) * 32768.0 / (frames - third)) * r.bob[2]
            };
            let at = c.data(t) + 8;
            let prev = c.f32(at);
            c.set_f32(at, y);
            let py = c.f32(t + task::PLACE + 4);
            c.set_f32(t + task::PLACE + 4, (y - prev) + py);
            c.set_u32(t + task::PLACE + 0xc, 0);
            if i + 1 < all {
                set_data_word(c, t, 0, (i + 1) as u32);
                return true;
            }
            c.end(t);
        }
        _ if f == r.target_fn => {
            let target = c.target(data_word(c, t, 0));
            c.attach_point(t, target, 6);
            c.mode(t, 0x10);
            scale(c, t, 0x3e19_999a);
            c.par(t, 0, 0);
            then_wait(c, t, r.end_fn, r.par_wait);
        }
        _ if f == r.end_fn => c.end(t),
        _ => return false,
    }
    true
}

/// The arc's hits: sound 1, every target's hits with a part each; then the end motion step once alone.
fn arc_hits(c: &mut Ctx, r: &Arc, t: u32) {
    c.sound(1);
    let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
    for i in 0..count.max(0) as u32 {
        let target = c.target(i);
        c.hits(target, 0);
        let n = c.create(r.target_fn);
        set_data_word(c, n, 0, i);
    }
    then_wait(c, t, r.after_hits, r.alone_wait);
}

/// magic_0193: the attacker's motion 0x7a with stream 2; 30 frames on the arc from its element 0x119 to the
/// targets (frames by length / 1.8, the end 100 back), a part on the element, three sprites a frame for 20
/// frames (bob −3 / 3 / −15), every target's hits; the end motion, the end once alone and loaded.
fn m0193(c: &mut Ctx, f: u32, t: u32) -> bool {
    const R: Arc = Arc {
        base: 0x1009_b6f4,
        element: 0x119,
        start_back: 0.0,
        end_back: -100.0,
        divisor: -1.8,
        bob: [-3.0, 3.0, -15.0],
        part_fn: 0x1000_1660,
        sprite_fn: 0x1000_1730,
        step_fn: 0x1000_19a0,
        target_fn: 0x1000_1bc0,
        after_hits: 0x1000_1610,
        alone_wait: 0x1000_2620,
        end_fn: 0x1000_1650,
        par_wait: 0x1000_25c0,
    };
    match f {
        0x1000_1000 => {
            c.set_u32(R.base + Arc::ROUNDS, 0);
            c.stream_cue(2, 0);
            then_wait(c, t, 0x1000_1050, 0x1000_25e0);
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_2600);
        }
        0x1000_10a0 => {
            c.create(0x1000_1c70);
            then_count(c, t, 0x1000_10f0, 0x1e);
        }
        0x1000_10f0 => arc_set_up(c, &R, t, 0x1000_14a0),
        0x1000_14a0 => {
            c.sound(0);
            c.go_to(t, 0x1000_14d0);
        }
        0x1000_14d0 => {
            if !arc_sprites(c, &R) {
                let n = c.u32(R.base + Arc::ALL) as i32 - 0x23;
                then_count(c, t, 0x1000_1560, n);
            }
        }
        0x1000_1560 => arc_hits(c, &R, t),
        0x1000_1610 => {
            c.end_motion();
            then_wait(c, t, 0x1000_1650, 0x1000_2640);
        }
        0x1000_1c70 => {
            let a = c.attacker();
            c.set_motion(a, 0x7a);
            then_motion(c, t, 0x1000_1cd0, 0x1000_25a0, a);
        }
        0x1000_1cd0 => {
            // 0x354 MsEffectEndMotion(attacker, 0).
            c.end_motion();
            c.end(t);
        }
        _ => return arc(c, &R, f, t),
    }
    true
}

/// magic_0416: the arc again from the attacker's element 0xb, moved 50 back along its point 0's z axis (the
/// end 300 back, frames by length / 1.6, bob −2 / 2 / −10), the attacker's motions 0xb8 / 0xb9 and 0xba (the
/// end motion when it ends), a vibration with sound 0.
fn m0416(c: &mut Ctx, f: u32, t: u32) -> bool {
    const R: Arc = Arc {
        base: 0x1009_be34,
        element: 0xb,
        start_back: -50.0,
        end_back: -300.0,
        divisor: -1.6,
        bob: [-2.0, 2.0, -10.0],
        part_fn: 0x1000_1710,
        sprite_fn: 0x1000_17e0,
        step_fn: 0x1000_1a50,
        target_fn: 0x1000_1c70,
        after_hits: 0x1000_16c0,
        alone_wait: 0x1000_2760,
        end_fn: 0x1000_1700,
        par_wait: 0x1000_2700,
    };
    const WAIT_MOTION: u32 = 0x1000_26e0;
    match f {
        0x1000_1000 => {
            c.set_u32(R.base + Arc::ROUNDS, 0);
            c.stream_cue(2, 0);
            then_wait(c, t, 0x1000_1050, 0x1000_2720);
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_2740);
        }
        0x1000_10a0 => {
            c.create(0x1000_1d20);
            then_count(c, t, 0x1000_10f0, 0x19);
        }
        0x1000_10f0 => arc_set_up(c, &R, t, 0x1000_1530),
        0x1000_1530 => {
            c.sound(0);
            c.vibrate(0, 0);
            c.go_to(t, 0x1000_1570);
        }
        0x1000_1570 => {
            if !arc_sprites(c, &R) {
                c.create(0x1000_1db0);
                let n = c.u32(R.base + Arc::ALL) as i32 - 0x23;
                then_count(c, t, 0x1000_1610, n);
            }
        }
        0x1000_1610 => arc_hits(c, &R, t),
        0x1000_16c0 => {
            c.end_motion();
            then_wait(c, t, 0x1000_1700, 0x1000_2780);
        }
        0x1000_1d20 | 0x1000_1db0 => {
            let a = c.attacker();
            c.set_motion(a, if f == 0x1000_1d20 { 0xb8 } else { 0xba });
            then_motion(c, t, if f == 0x1000_1d20 { 0x1000_1d80 } else { 0x1000_1e10 }, WAIT_MOTION, a);
        }
        0x1000_1d80 => {
            let a = c.attacker();
            c.set_motion(a, 0xb9);
            c.end(t);
        }
        0x1000_1e10 => {
            c.end_motion();
            c.end(t);
        }
        _ => return arc(c, &R, f, t),
    }
    true
}

/// magic_0378: ready (1); 45 frames on a part on the first target's point 0 (sound 0), 15 on a second (record
/// 1), 5 on its hits (0x3bc); the end motion once alone.
fn m0378(c: &mut Ctx, f: u32, t: u32) -> bool {
    match f {
        0x1000_1000 => then_wait(c, t, 0x1000_1040, 0x1000_1ba0),
        0x1000_1040 => {
            c.ready(1);
            then_count(c, t, 0x1000_1080, 0x2d);
        }
        0x1000_1080 => {
            c.create(0x1000_11b0);
            then_count(c, t, 0x1000_10d0, 0xf);
        }
        0x1000_10d0 => {
            c.create(0x1000_1250);
            then_count(c, t, 0x1000_1120, 5);
        }
        0x1000_1120 => {
            let target = c.target(0);
            c.hits(target, 0);
            then_wait(c, t, 0x1000_1170, 0x1000_1bc0);
        }
        0x1000_1170 => {
            c.end_motion();
            c.set_next(t, 0x1000_11a0);
        }
        0x1000_11a0 => c.end(t),
        0x1000_11b0 | 0x1000_1250 => {
            let target = c.target(0);
            c.attach_point(t, target, 0);
            if f == 0x1000_11b0 {
                scale(c, t, 0x3d4c_cccd);
                c.sound(0);
                c.par(t, 0, 0);
            } else {
                scale(c, t, 0x3dcc_cccd);
                c.par(t, 0, 1);
            }
            then_wait(c, t, 0x1000_11a0, 0x1000_1b80);
        }
        _ => return false,
    }
    true
}

/// 0356 / 0357's flying model: from a random spot of the attacker's point 0 (across its radius, down its
/// height, its radius ahead) to one of the first target's (half that ahead) over 15 frames (model record 1,
/// its blend byte 0x42); `next` after `frames` (the file's rand rule).
fn stream_piece(c: &mut Ctx, t: u32, next: u32, frames: i32) {
    let a = c.attacker();
    let u = c.target(0);
    let r1 = c.rand() as f32 / 32767.0;
    let r2 = c.rand() as f32 / 32767.0;
    let ma = c.point_matrix(a, 0);
    let mu = c.point_matrix(u, 0);
    let (ha, hu) = (c.point_height(a), c.point_height(u));
    let (ra, ru) = (c.radius(a), c.radius(u));
    let p = Ctx::apply(&ma, [ra * r1 * 2.0 - ra, -(ha * r2), ra * -2.0, 1.0]);
    let q = Ctx::apply(&mu, [ru * r1 * 2.0 - ru, -(hu * r2), -ru, 1.0]);
    mode_or(c, t, 0x2000);
    c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
    let k = 0.066_666_67;
    c.set_vec(t + task::SPEED, [(q[0] - p[0]) * k, (q[1] - p[1]) * k, (q[2] - p[2]) * k, 0.0]);
    scale(c, t, 0x3c23_d70a);
    c.model(t, 1);
    c.e.space.set_u8(t + task::MODEL + 0x18, 0x42);
    then_count(c, t, next, frames);
}

/// 0356 / 0357's spark: a sprite at a random spot of the first target's point 0 (half its radius ahead),
/// facing the camera, its size `base` .. 2 · `base`; ends with its animation.
fn stream_spark(c: &mut Ctx, t: u32, base: f32, end: u32, wait: u32) {
    let u = c.target(0);
    let mu = c.point_matrix(u, 0);
    let hu = c.point_height(u);
    let ru = c.radius(u);
    let x = c.rand() as f32 / 32767.0 * ru * 2.0 - ru;
    let y = -(c.rand() as f32 / 32767.0 * hu);
    let v = Ctx::apply(&mu, [x, y, ru * -0.5, 1.0]);
    let r3 = c.rand();
    let s = rand_range(c, base, base);
    mode_or(c, t, 0x4000);
    c.set_vec(t + task::PLACE, [v[0], v[1], v[2], 0.0]);
    c.set_vec(t + task::TURN, [0.0, 0.0, r3 as f32 / 32767.0 * 360.0, 0.0]);
    c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
    c.anime(t, 0);
    then_wait(c, t, end, wait);
}

/// magic_0356: the attacker's motions 0xb2, 0xb3 (sound 0; two flying models a frame for 60 frames, half of
/// them leaving a spark at the target) and 0xb4; the target's damage motion 5 twice, 20 frames apart, then its
/// hits; the end motion.
fn m0356(c: &mut Ctx, f: u32, t: u32) -> bool {
    const COUNT: u32 = 0x1003_5354;
    const WAIT_MOTION: u32 = 0x1000_2030;
    match f {
        0x1000_1000 => {
            c.set_u32(COUNT, 0);
            then_wait(c, t, 0x1000_1040, 0x1000_2050);
        }
        0x1000_1040 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1090, 0x1000_2070);
        }
        0x1000_1090 => {
            let a = c.attacker();
            c.set_motion(a, 0xb2);
            then_motion(c, t, 0x1000_10f0, WAIT_MOTION, a);
        }
        0x1000_10f0 => {
            let a = c.attacker();
            c.set_motion(a, 0xb3);
            c.create(0x1000_1770);
            c.sound(0);
            c.go_to(t, 0x1000_1160);
        }
        0x1000_1160 => {
            c.create(0x1000_1260);
            c.create(0x1000_1260);
            let n = c.u32(COUNT).wrapping_add(1);
            c.set_u32(COUNT, n);
            if 0x3b < n as i32 {
                c.set_next(t, 0x1000_11c0);
            }
        }
        0x1000_11c0 => {
            let a = c.attacker();
            c.set_motion(a, 0xb4);
            then_motion(c, t, 0x1000_1220, WAIT_MOTION, a);
        }
        0x1000_1220 => {
            c.end_motion();
            c.set_next(t, 0x1000_1250);
        }
        0x1000_1250 => c.end(t),
        0x1000_1260 => {
            // A first draw for the piece, the branch's after it (rand % 6 < 3: a spark after 15 frames).
            let next = |c: &mut Ctx| if c.rand() % 6 < 3 { (0x1000_1550, 0xf) } else { (0x1000_1250, 0x1e) };
            stream_piece_then(c, t, next);
        }
        0x1000_1550 => {
            c.create(0x1000_1580);
            c.end(t);
        }
        0x1000_1580 => stream_spark(c, t, 0.05, 0x1000_1250, 0x1000_2090),
        0x1000_1770 => then_count(c, t, 0x1000_17a0, 0xf),
        0x1000_17a0 | 0x1000_17f0 => {
            let u = c.target(0);
            c.damage_motion(u, 5, 1);
            then_count(c, t, if f == 0x1000_17a0 { 0x1000_17f0 } else { 0x1000_1840 }, 0x14);
        }
        0x1000_1840 => {
            let u = c.target(0);
            c.hits(u, 0);
            c.end(t);
        }
        _ => return false,
    }
    true
}

/// [`stream_piece`] with the next step drawn after the piece's set-up (the files draw the branch's rand last).
fn stream_piece_then(c: &mut Ctx, t: u32, next: impl Fn(&mut Ctx) -> (u32, i32)) {
    stream_piece(c, t, 0, 0);
    let (g, n) = next(c);
    then_count(c, t, g, n);
}

/// magic_0357: the attacker's motion 0xb2, 10 frames on sound 1 with a part on its point 0 (5 ahead) until it
/// ends; 0xb3 (sound 0; four flying models a frame for 180 frames, half leaving a spark) and 0xb4; after 15
/// frames the target's damage motion 5 every 20 frames, ten times (DLL 100359b8), then its hits.
fn m0357(c: &mut Ctx, f: u32, t: u32) -> bool {
    const COUNT: u32 = 0x1003_59b4;
    const HITS: u32 = 0x1003_59b8;
    const WAIT_MOTION: u32 = 0x1000_2170;
    match f {
        0x1000_1000 => {
            c.set_u32(COUNT, 0);
            c.set_u32(HITS, 0);
            then_wait(c, t, 0x1000_1050, 0x1000_21b0);
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_21d0);
        }
        0x1000_10a0 => {
            let a = c.attacker();
            c.set_motion(a, 0xb2);
            then_count(c, t, 0x1000_10f0, 10);
        }
        0x1000_10f0 => {
            let a = c.attacker();
            c.sound(1);
            c.create(0x1000_18e0);
            then_motion(c, t, 0x1000_1170, WAIT_MOTION, a);
        }
        0x1000_1170 => {
            let a = c.attacker();
            c.set_motion(a, 0xb3);
            c.create(0x1000_1830);
            c.sound(0);
            c.go_to(t, 0x1000_11e0);
        }
        0x1000_11e0 => {
            for _ in 0..4 {
                c.create(0x1000_1320);
            }
            let n = c.u32(COUNT).wrapping_add(1);
            c.set_u32(COUNT, n);
            if 0xb3 < n as i32 {
                c.set_next(t, 0x1000_1280);
            }
        }
        0x1000_1280 => {
            let a = c.attacker();
            c.set_motion(a, 0xb4);
            then_motion(c, t, 0x1000_12e0, WAIT_MOTION, a);
        }
        0x1000_12e0 => {
            c.end_motion();
            c.set_next(t, 0x1000_1310);
        }
        0x1000_1310 => c.end(t),
        0x1000_1320 => {
            // An even rand: the piece ends after 30 frames; odd: a spark after 15.
            let next = |c: &mut Ctx| if c.rand() % 2 == 0 { (0x1000_1310, 0x1e) } else { (0x1000_1610, 0xf) };
            stream_piece_then(c, t, next);
        }
        0x1000_1610 => {
            c.create(0x1000_1640);
            c.end(t);
        }
        0x1000_1640 => stream_spark(c, t, 0.08, 0x1000_1310, 0x1000_21f0),
        0x1000_1830 => then_count(c, t, 0x1000_1860, 0xf),
        0x1000_1860 => {
            let n = c.u32(HITS).wrapping_add(1);
            c.set_u32(HITS, n);
            let u = c.target(0);
            if (n as i32) < 10 {
                c.damage_motion(u, 5, 1);
                then_count(c, t, 0x1000_1860, 0x14);
                return true;
            }
            c.hits(u, 0);
            c.end(t);
        }
        0x1000_18e0 => {
            let a = c.attacker();
            c.attach_point(t, a, 0);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0, 0xc0a0_0000, 0]);
            scale(c, t, 0x3ca3_d70a);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1310, 0x1000_2190);
        }
        _ => return false,
    }
    true
}

/// magic_0525: whether the hits fell the first target (79aa50, DLL 1005bb34); the attacker steps in (move kind
/// 0xb, 84 frames, 20 short) through its motions 0xb0..0xb4 and back (kind 1, 104 frames) with a part on the
/// target and its hits (flag 2 when it stands); a target that stands plays 0x48, 0x49, 0x4a, then 0x23 / 0x24
/// by its weak state (record +0x63d) and its end motion.
fn m0525(c: &mut Ctx, f: u32, t: u32) -> bool {
    const FELL: u32 = 0x1005_bb34;
    const WAIT_MOTION: u32 = 0x1000_2100;
    match f {
        0x1000_1000 => {
            let id = c.main(super::rcef::main::ID);
            let target = c.target(0);
            let falls = c.h.api.as_deref().is_some_and(|a| a.damage_status(id as u8, target as u8).falls);
            c.set_u32(FELL, u32::from(falls));
            then_wait(c, t, 0x1000_1060, 0x1000_2140);
        }
        0x1000_1060 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10b0, 0x1000_2160);
        }
        0x1000_10b0 => {
            let a = c.attacker();
            c.timed_move(a, 0xb, 0, 0.0, 0x54, 0x20, 0x20, 20.0, 0.0, 0.0, 0.0);
            c.create(0x1000_13b0);
            then_count(c, t, 0x1000_1150, 0xd);
        }
        0x1000_1150 => {
            c.sound(0);
            then_count(c, t, 0x1000_1190, 0x46);
        }
        0x1000_1190 => then_count(c, t, 0x1000_11c0, 10),
        0x1000_11c0 => {
            let a = c.attacker();
            c.timed_move(a, 1, 0, 0.0, 0x68, 0x20, 0x20, 0.0, 0.0, 0.0, 0.0);
            c.create(0x1000_12f0);
            if c.u32(FELL) == 0 {
                c.create(0x1000_15a0);
            }
            then_count(c, t, 0x1000_1280, 0xd);
        }
        0x1000_1280 => then_wait(c, t, 0x1000_12c0, 0x1000_2180),
        0x1000_12c0 => c.set_next(t, 0x1000_12e0),
        0x1000_12e0 => c.end(t),
        0x1000_12f0 => {
            let u = c.target(0);
            let flags = if c.u32(FELL) == 0 { 2 } else { 0 };
            c.hits(u, flags);
            c.attach_point(t, u, 0);
            c.mode(t, 0x10);
            scale(c, t, 0x3d4c_cccd);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_12e0, 0x1000_2120);
        }
        0x1000_13b0 | 0x1000_1460 | 0x1000_14c0 | 0x1000_1520 => {
            let a = c.attacker();
            let (motion, next) = match f {
                0x1000_13b0 => (0xb0, 0x1000_1410),
                0x1000_1460 => (0xb2, 0x1000_14c0),
                0x1000_14c0 => (0xb3, 0x1000_1520),
                _ => (0xb4, 0x1000_1580),
            };
            c.set_motion(a, motion);
            then_motion(c, t, next, WAIT_MOTION, a);
        }
        0x1000_1410 => {
            let a = c.attacker();
            c.set_motion(a, 0xb1);
            then_count(c, t, 0x1000_1460, 0x26);
        }
        0x1000_1580 => {
            c.end_motion();
            c.end(t);
        }
        0x1000_15a0 => {
            let u = c.target(0);
            c.set_motion(u, 0x48);
            then_motion(c, t, 0x1000_1600, WAIT_MOTION, u);
        }
        0x1000_1600 => {
            let u = c.target(0);
            c.set_motion(u, 0x49);
            then_count(c, t, 0x1000_1650, 0xf);
        }
        0x1000_1650 => {
            let u = c.target(0);
            c.set_motion(u, 0x4a);
            let next = if (c.record_63d(u) as i32) < 2 { 0x1000_16d0 } else { 0x1000_1750 };
            then_motion(c, t, next, WAIT_MOTION, u);
        }
        0x1000_16d0 => {
            let u = c.target(0);
            let m = if (c.record_63d(u) as i32) < 1 { 0x23 } else { 0x24 };
            c.set_motion(u, m);
            then_motion(c, t, 0x1000_1750, WAIT_MOTION, u);
        }
        0x1000_1750 => {
            // 0x830 (92e780): MsEffectEndMotion(target, 0).
            let u = c.target(0);
            c.end_motion_of(u);
            c.end(t);
        }
        _ => return false,
    }
    true
}

/// magic_0382: a part on the attacker's element 0x29 (record 3) and its motion 0xba; 28 frames on an orb
/// there (record 2) that grows over 25 frames, at 50 flies to the first target's point 2 an eighth of the
/// length a frame (curving: pushed across, DLL 100c268c the step), a shadow model under it (record 2) and six
/// sparks a frame; at the target a part with its hits and sound 1; the end once alone.
fn m0382(c: &mut Ctx, f: u32, t: u32) -> bool {
    const TO: u32 = 0x100c_2674;
    const SHADOW: u32 = 0x100c_2684;
    const LEFT: u32 = 0x100c_2688;
    const DIR: u32 = 0x100c_268c;
    const FROM: u32 = 0x100c_269c;
    const ORB: u32 = 0x100c_26ac;
    const FRAMES: u32 = 0x100c_26b0;
    const AT: u32 = 0x100c_26b4;
    const COUNT: u32 = 0x100c_26c4;
    const END: u32 = 0x1000_1260;
    const WAIT_PAR: u32 = 0x1000_29a0;
    match f {
        0x1000_1000 => {
            c.set_u32(SHADOW, 0);
            c.set_u32(ORB, 0);
            then_wait(c, t, 0x1000_1050, 0x1000_29c0);
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_29e0);
        }
        0x1000_10a0 => {
            c.sound(0);
            c.create(0x1000_1ae0);
            then_count(c, t, 0x1000_1100, 0x23);
        }
        0x1000_1100 => c.set_next(t, 0x1000_1120),
        0x1000_1120 => {
            let n = c.u32(FRAMES);
            c.set_u32(LEFT, n);
            c.set_u32(COUNT, 0);
            then_count(c, t, 0x1000_1170, 8);
        }
        0x1000_1170 => {
            let orb = c.create(0x1000_1270);
            c.set_u32(ORB, orb);
            then_count(c, t, 0x1000_11c0, 0x14);
        }
        0x1000_11c0 => {
            let a = c.attacker();
            c.set_motion(a, 0xba);
            then_motion(c, t, 0x1000_1220, 0x1000_2980, a);
        }
        0x1000_1220 => {
            c.end_motion();
            then_wait(c, t, END, 0x1000_2a00);
        }
        0x1000_1260 => c.end(t),
        0x1000_1270 => {
            // Every frame until it flies.
            let u = c.target(0);
            bits(c, AT, [0x4020_0000, 0x4020_0000, 0, 0]);
            let (q, from) = c.element_point(c.attacker(), 0x29, c.vec(AT));
            c.set_vec(AT, q);
            c.set_vec(FROM, from);
            let mut s = 0.03f32;
            if c.u32(COUNT) == 0 {
                c.par(t, 0, 2);
            }
            let n = c.u32(COUNT).wrapping_add(1);
            c.set_u32(COUNT, n);
            if (n as i32) < 0x32 {
                if (n as i32) < 0x19 {
                    s = n as i32 as f32 * 0.03 / 25.0;
                }
            } else {
                let to = c.point_place(u, 2);
                c.set_vec(TO, to);
                let from = c.vec(FROM);
                let d: [f32; 4] = std::array::from_fn(|k| to[k] - from[k]);
                let len = super::rcef::length3(d);
                let frames = (len * 0.125) as i32;
                c.set_u32(LEFT, frames as u32);
                let k = 1.0 / frames as f32;
                c.set_vec(DIR, std::array::from_fn(|i| d[i] * k));
                c.set_u32(FRAMES, frames as u32);
                let shadow = c.create(0x1000_1bb0);
                c.set_u32(SHADOW, shadow);
                c.go_to(t, 0x1000_14e0);
            }
            let from = c.vec(FROM);
            c.set_vec(t + task::PLACE, [from[0], from[1], from[2], 0.0]);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
        }
        0x1000_14e0 => {
            let dir = normalize(c.vec(DIR));
            let side = cross(dir, [0.0, -1.0, 0.0, 0.0]);
            let side = [side[0] * 0.2, side[1] * 0.2, side[2] * 0.2];
            let k = (c.u32(FRAMES) as i32 / 2 + 1) as f32;
            let v = c.vec(DIR);
            let v = [v[0] - side[0] * k, v[1] - side[1] * k, v[2] - side[2] * k, v[3]];
            c.set_vec(DIR, v);
            let from = c.vec(FROM);
            c.set_vec(t + task::PLACE, [from[0], from[1], from[2], 0.0]);
            c.set_vec(t + task::SPEED, [v[0], v[1], v[2], 0.0]);
            c.set_vec(t + task::PUSH, [side[0], side[1], side[2], 0.0]);
            scale(c, t, 0x3cf5_c28f);
            c.create(0x1000_1790);
            let shadow = c.u32(SHADOW);
            c.set_vec(shadow + task::PLACE, [from[0], f32::from_bits(0xbdcc_cccd), from[2], 0.0]);
            let n = c.u32(FRAMES) as i32;
            then_count(c, t, 0x1000_1760, n);
        }
        0x1000_1760 => {
            c.create(0x1000_17f0);
            c.end(t);
        }
        0x1000_1790 => {
            let n = c.u32(LEFT).wrapping_sub(1);
            c.set_u32(LEFT, n);
            if (n as i32) < 0 {
                c.set_next(t, END);
                return true;
            }
            for _ in 0..6 {
                c.create(0x1000_18c0);
            }
        }
        0x1000_17f0 => {
            let u = c.target(0);
            c.sound(1);
            c.attach_point(t, u, 6);
            c.mode(t, 0x40);
            scale(c, t, 0x3d99_999a);
            c.par(t, 0, 1);
            c.hits(u, 0);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_18c0 => {
            let r = c.rand();
            mode_or(c, t, 0x4000);
            let o = c.u32(ORB);
            let s = r as f32 / 32767.0 * 0.005 + 0.005;
            let p = c.vec(o + task::PLACE);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            let v = c.vec(o + task::SPEED);
            let r7 = rand_range(c, 1.2, -0.6);
            let r8 = rand_range(c, 1.2, -0.6);
            let r9 = rand_range(c, 1.2, -0.6);
            c.set_vec(t + task::SPEED, [r7 + v[0] * -0.2, r8 + v[1] * -0.2, r9 + v[2] * -0.2, 0.0]);
            bits(c, t + task::COLOUR, [0x3f80_0000, 0x3e4c_cccd, 0x3e4c_cccd, 0x3f80_0000]);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            bits(c, t + task::COLOUR_SPEED, [0, 0, 0, 0xbdb8_51ec]);
            c.anime(t, 1);
            then_wait(c, t, END, 0x1000_2a20);
        }
        0x1000_1ae0 => {
            let a = c.attacker();
            c.attach(t, a, 0x29);
            c.mode(t, 0x100);
            bits(c, t + task::PLACE, [0x4020_0000, 0x4020_0000, 0, 0]);
            scale(c, t, 0x3d23_d70a);
            c.par(t, 0, 3);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_1bb0 => {
            scale(c, t, 0x4040_0000);
            bits(c, t + task::TURN, [0x42b4_0000, 0, 0, 0]);
            bits(c, t + task::COLOUR, [0x3f80_0000, 0x3f80_0000, 0x3f80_0000, 0x3ecc_cccd]);
            c.model(t, 2);
            c.e.space.set_u8(t + task::MODEL + 0x18, 0x48);
            c.set_next(t, 0x1000_1c70);
        }
        0x1000_1c70 => {
            let i = data_word(c, t, 0) as i32;
            if i + 1 < c.u32(FRAMES) as i32 {
                let o = c.u32(ORB);
                let p = c.vec(o + task::PLACE);
                c.set_vec(t + task::PLACE, [p[0], f32::from_bits(0xbdcc_cccd), p[2], 0.0]);
                set_data_word(c, t, 0, (i + 1) as u32);
                return true;
            }
            c.end(t);
        }
        _ => return false,
    }
    true
}

/// magic_0360: the screen darkened, two parts on the attacker's point 6 (records 3 and 1), its motion 0xba;
/// a ball (record 2) from 150 behind and 20 above the point thrown over 60 frames to the targets' centre
/// (falling: pushed up 0.1, less 3 a frame), 60 sprites trailing it a frame each (DLL 100b0558), two white
/// flashes, the hits on target −5 with a part, the screen back; 0xbb / 0xbc, the end once alone.
fn m0360(c: &mut Ctx, f: u32, t: u32) -> bool {
    const BALL: u32 = 0x100b_0554;
    const LEFT: u32 = 0x100b_0558;
    const WAIT_MOTION: u32 = 0x1000_26e0;
    const WAIT_PAR: u32 = 0x1000_2700;
    const END: u32 = 0x1000_13f0;
    match f {
        0x1000_1000 => {
            c.set_u32(BALL, 0);
            c.set_u32(LEFT, 0x3c);
            then_wait(c, t, 0x1000_1050, 0x1000_2720);
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_2740);
        }
        0x1000_10a0 => {
            c.ramp_to([0, 0, 0, 0x40], 0xf);
            c.sound(0);
            c.create(0x1000_1400);
            then_count(c, t, 0x1000_1110, 0x24);
        }
        0x1000_1110 => {
            let a = c.attacker();
            c.set_motion(a, 0xba);
            then_count(c, t, 0x1000_1160, 0x18);
        }
        0x1000_1160 => {
            let a = c.attacker();
            c.ramp([0xff, 0xff, 0xff, 0x80], [0, 0, 0, 0x40], 8);
            c.create(0x1000_14e0);
            let ball = c.create(0x1000_15c0);
            c.set_u32(BALL, ball);
            then_motion(c, t, 0x1000_1210, WAIT_MOTION, a);
        }
        0x1000_1210 => {
            let a = c.attacker();
            c.set_motion(a, 0xbb);
            then_count(c, t, 0x1000_1260, 0x1e);
        }
        0x1000_1260 => {
            c.ramp([0xff, 0xff, 0xff, 0x80], [0, 0, 0, 0x40], 0xc);
            c.sound(1);
            c.hits(0xffff_fffb, 0);
            c.create(0x1000_1a80);
            then_wait(c, t, 0x1000_1300, 0x1000_2780);
        }
        0x1000_1300 => {
            c.ramp([0, 0, 0, 0x40], [0, 0, 0, 0], 0xf);
            then_count(c, t, 0x1000_1350, 0x14);
        }
        0x1000_1350 => {
            let a = c.attacker();
            c.set_motion(a, 0xbc);
            then_motion(c, t, 0x1000_13b0, WAIT_MOTION, a);
        }
        0x1000_13b0 => {
            c.end_motion();
            then_wait(c, t, END, 0x1000_2760);
        }
        0x1000_13f0 => c.end(t),
        0x1000_1400 | 0x1000_14e0 => {
            let a = c.attacker();
            c.attach_point(t, a, 6);
            let (z, s, record) =
                if f == 0x1000_1400 { (0xc1a0_0000, 0x3e80_0000, 3) } else { (0xc150_0000, 0x3e19_999a, 1) };
            bits(c, t + task::PLACE, [0, 0, z, 0]);
            bits(c, t + task::TURN, [0xc170_0000, 0, 0, 0]);
            scale(c, t, s);
            c.par(t, 0, record);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_15c0 => {
            let a = c.attacker();
            let p = c.point_place(a, 6);
            let m = c.point_matrix(a, 6);
            let (r1, r2) = (row4(&m, 1), row4(&m, 2));
            let p: [f32; 4] = std::array::from_fn(|i| (p[i] + r2[i] * -150.0) + r1[i] * 20.0);
            let mut sum = [0.0f32; 3];
            let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
            for i in 0..count.max(0) as u32 {
                let q = c.point_place(c.target(i), 0);
                sum = [sum[0] + q[0], sum[1] + q[1], sum[2] + q[2]];
            }
            let k = 1.0 / count as f32;
            let step = f32::from_bits(0x3c88_8889);
            let v =
                [(sum[0] * k - p[0]) * step, (sum[1] * k - p[1]) * step - 3.0, (sum[2] * k - p[2]) * step];
            c.create(0x1000_18f0);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            c.set_vec(t + task::SPEED, [v[0], v[1], v[2], 0.0]);
            bits(c, t + task::PUSH, [0, 0x3dcc_cccd, 0, 0]);
            scale(c, t, 0x3e85_1eb8);
            c.par(t, 0, 2);
            then_count(c, t, END, 0x36);
        }
        0x1000_18f0 => {
            let n = c.u32(LEFT).wrapping_sub(1);
            c.set_u32(LEFT, n);
            if (n as i32) < 0 {
                c.set_next(t, END);
                return true;
            }
            c.create(0x1000_1930);
        }
        0x1000_1930 => {
            let r5 = c.rand();
            let s = rand_range(c, 0.2, 0.2);
            let o = c.u32(BALL);
            mode_or(c, t, 0x4000);
            let p = c.vec(o + task::PLACE);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            c.set_vec(t + task::TURN, [0.0, 0.0, r5 as f32 / 32767.0 * 360.0, 0.0]);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            bits(c, t + task::COLOUR, [0x3f80_0000, 0x3f80_0000, 0x3f80_0000, 0x3e99_999a]);
            c.anime(t, 0);
            then_wait(c, t, END, 0x1000_27a0);
        }
        0x1000_1a80 => {
            bits(c, t + task::PLACE, [0, 0xbdcc_cccd, 0, 0]);
            scale(c, t, 0x3f00_0000);
            c.par(t, 0, 0);
            then_wait(c, t, END, WAIT_PAR);
        }
        _ => return false,
    }
    true
}

/// A matrix row.
fn row4(m: &crate::chr::elements::Mat, i: usize) -> [f32; 4] {
    [m[i * 4], m[i * 4 + 1], m[i * 4 + 2], m[i * 4 + 3]]
}

/// magic_0301: four landing points before the first and last targets (DLL 100947c0.., 20 back along their
/// point 0's z axis, half the attacker's 0x18–0x25 span across, each by a random 1..1.4); the attacker turns to
/// each in turn (0xb0, then 0xb1) and fires a pair of shots from its elements 0x18 and 0x25 that arc there over
/// 30 frames and leave a part facing the target (the first with sound 1); the targets' hits with flag 8, 23
/// frames later without; 0xb2, the end motion, the end once alone.
fn m0301(c: &mut Ctx, f: u32, t: u32) -> bool {
    const TARGETS: u32 = 0x1009_47b4;
    const POINTS: u32 = 0x1009_47c0;
    const WAIT_MOTION: u32 = 0x1000_2d40;
    const WAIT_PAR: u32 = 0x1000_2d60;
    const END: u32 = 0x1000_1cb0;
    let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
    // The last target (ctx +0x19c + count · 4).
    let last = |c: &Ctx| c.main(super::rcef::main::TARGET_COUNT + 4 * count as u32);
    // A pair of shots from elements 0x18 and 0x25 (23 out from each), landing at points `k` and `k + 1`.
    let pair = |c: &mut Ctx, k: u32| {
        let a = c.attacker();
        c.sound(0);
        for (n, element, y) in [(k, 0x18, 0x41b8_0000u32), (k + 1, 0x25, 0xc1b8_0000)] {
            let shot = c.create(0x1000_1ea0);
            set_data_word(c, shot, 0, n);
            let (_, p) = c.element_point(a, element, [0.0, f32::from_bits(y), 0.0, 0.0]);
            c.set_vec(shot + task::PLACE, [p[0], p[1], p[2], 0.0]);
        }
    };
    match f {
        0x1000_1000 => {
            let l = last(c);
            let a = c.attacker();
            let u = c.target(0);
            let e1 = c.element_offset(a, 0x18);
            let e2 = c.element_offset(a, 0x25);
            let d: [f32; 4] = std::array::from_fn(|i| e1[i] - e2[i]);
            let h = super::rcef::length3(d) * 0.5;
            for (who, at, k) in [(u, TARGETS, 0u32), (l, TARGETS + 4, 2)] {
                let m = c.point_matrix(who, 0);
                c.set_u32(at, who);
                let (r0, r2, r3) = (row4(&m, 0), row4(&m, 2), row4(&m, 3));
                let g: [f32; 4] = std::array::from_fn(|_| rand_range(c, 0.4, 1.0));
                let (p, q): ([f32; 4], [f32; 4]) = if k == 0 {
                    (
                        std::array::from_fn(|i| (r3[i] + r2[i] * -20.0 * g[3]) - r0[i] * h * g[1]),
                        std::array::from_fn(|i| (r3[i] + r2[i] * -20.0 * g[2]) + r0[i] * h * g[0]),
                    )
                } else {
                    (
                        std::array::from_fn(|i| (r3[i] + r2[i] * -20.0 * g[3]) - r0[i] * h * g[1]),
                        std::array::from_fn(|i| (r2[i] * -20.0 * g[2] + r0[i] * h * g[0]) + r3[i]),
                    )
                };
                c.set_vec(POINTS + k * 0x10, p);
                c.set_vec(POINTS + (k + 1) * 0x10, q);
            }
            then_wait(c, t, 0x1000_16f0, 0x1000_2d80);
        }
        0x1000_16f0 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1740, 0x1000_2da0);
        }
        0x1000_1740 => {
            let a = c.attacker();
            let u = c.target(0);
            c.turn(a, 2, u as u8, 2, 2);
            then_count(c, t, 0x1000_17a0, 6);
        }
        0x1000_17a0 => {
            let a = c.attacker();
            c.set_motion(a, 0xb0);
            c.create(0x1000_1cc0);
            then_count(c, t, 0x1000_1810, 3);
        }
        0x1000_1810 => {
            let a = c.attacker();
            pair(c, 0);
            c.create(0x1000_2220);
            then_motion(c, t, 0x1000_19c0, WAIT_MOTION, a);
        }
        0x1000_19c0 => {
            let a = c.attacker();
            let l = last(c);
            c.turn(a, 2, l as u8, 2, 2);
            c.set_motion(a, 0xb1);
            then_count(c, t, 0x1000_1a30, 0xc);
        }
        0x1000_1a30 => {
            c.create(0x1000_1cc0);
            then_count(c, t, 0x1000_1a80, 3);
        }
        0x1000_1a80 => {
            pair(c, 2);
            then_count(c, t, 0x1000_1c10, 5);
        }
        0x1000_1c10 => {
            let a = c.attacker();
            c.set_motion(a, 0xb2);
            then_motion(c, t, 0x1000_1c70, WAIT_MOTION, a);
        }
        0x1000_1c70 => {
            c.end_motion();
            then_wait(c, t, END, 0x1000_2dc0);
        }
        0x1000_1cb0 => c.end(t),
        0x1000_1cc0 => {
            c.create(0x1000_1d00);
            c.create(0x1000_1de0);
            c.end(t);
        }
        0x1000_1d00 | 0x1000_1de0 => {
            let a = c.attacker();
            let (element, y) = if f == 0x1000_1d00 { (0x18, 0x41b8_0000) } else { (0x25, 0xc1b8_0000) };
            c.attach(t, a, element);
            bits(c, t + task::PLACE, [0, y, 0, 0]);
            if f == 0x1000_1d00 {
                bits(c, t + task::TURN, [0x4334_0000, 0, 0, 0]);
            }
            scale(c, t, 0x3ca3_d70a);
            c.par(t, 0, 4);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_1ea0 => {
            let k = data_word(c, t, 0);
            let to = c.vec(POINTS + k * 0x10);
            let p = c.vec(t + task::PLACE);
            let s = 0.033_333_335f32;
            c.set_vec(
                t + task::SPEED,
                [(to[0] - p[0]) * s, (to[1] - p[1]) * s - 9.6, (to[2] - p[2]) * s, 0.0],
            );
            bits(c, t + task::PUSH, [0, 0x3f19_999a, 0, 0]);
            scale(c, t, 0x3d75_c28f);
            c.par(t, 0, 0);
            then_count(c, t, 0x1000_1fb0, 0x14);
        }
        0x1000_1fb0 => {
            let k = data_word(c, t, 0);
            let n = c.create(if k & 1 == 0 { 0x1000_20c0 } else { 0x1000_2190 });
            let who = c.u32(TARGETS + (k as i32 / 2) as u32 * 4);
            let h = c.heading(who);
            let to = c.vec(POINTS + k * 0x10);
            c.set_vec(n + task::PLACE, [to[0], to[1] - 0.1, to[2], 0.0]);
            c.set_vec(n + task::TURN, [0.0, (-h - 1.570_796_4) * 57.295_78, 0.0, 0.0]);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_20c0 | 0x1000_2190 => {
            c.mode(t, 0x40);
            scale(c, t, 0x3d4c_cccd);
            c.par(t, 0, 2);
            if f == 0x1000_20c0 {
                then_count(c, t, 0x1000_2140, 9);
            } else {
                then_wait(c, t, END, WAIT_PAR);
            }
        }
        0x1000_2140 => {
            c.sound(1);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_2220 => then_count(c, t, 0x1000_2250, 0x1e),
        0x1000_2250 | 0x1000_22d0 => {
            for i in 0..count.max(0) as u32 {
                let target = c.target(i);
                c.hits(target, if f == 0x1000_2250 { 8 } else { 0 });
            }
            if f == 0x1000_2250 {
                then_count(c, t, 0x1000_22d0, 0x17);
            } else {
                c.end(t);
            }
        }
        _ => return false,
    }
    true
}

/// magic_0415: the target list reversed (92e7a0); the attacker's motion 0xc0, then 0xc1 with a bolt per target
/// (40 frames shared between them) from its element 0xb, each a part there, a shot (a vibration with it; in
/// battle 0x238 / 0 at the target's point 0 and 0.4 as long) and at the target its hits with sound 1; 0xc2
/// turning back, the end motion.
fn m0415(c: &mut Ctx, f: u32, t: u32) -> bool {
    const NEXT: u32 = 0x1007_cf34;
    const WAIT_MOTION: u32 = 0x1000_24f0;
    const B: Bolt = Bolt {
        step_fn: 0x1000_1600,
        trail_fn: 0x1000_1700,
        trail_end_fn: 0x1000_1920,
        spark_fn: 0x1000_1980,
        spark_end_fn: 0x1000_1b30,
        hit_fn: 0x1000_1b90,
        end_fn: 0x1000_1290,
        par_wait: 0x1000_2510,
        hit_sound: true,
    };
    match f {
        0x1000_1000 => {
            c.set_u32(NEXT, 0);
            then_wait(c, t, 0x1000_1050, 0x1000_2530);
            c.reverse_targets();
        }
        0x1000_1050 => {
            c.ready(0);
            then_wait(c, t, 0x1000_10a0, 0x1000_2550);
        }
        0x1000_10a0 => {
            let a = c.attacker();
            c.set_motion(a, 0xc0);
            then_motion(c, t, 0x1000_1100, WAIT_MOTION, a);
        }
        0x1000_1100 => {
            let a = c.attacker();
            c.set_motion(a, 0xc1);
            c.go_to(t, 0x1000_1140);
        }
        0x1000_1140 => {
            c.create(0x1000_12a0);
            let n = c.create(0x1000_1390);
            let i = c.u32(NEXT);
            set_data_word(c, n, 0, i);
            c.go_to(t, 0x1000_11a0);
        }
        0x1000_11a0 => {
            let a = c.attacker();
            let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
            let i = c.u32(NEXT).wrapping_add(1);
            c.set_u32(NEXT, i);
            if (i as i32) < count {
                then_count(c, t, 0x1000_1140, (0x28i64 / i64::from(count - 1)) as i32);
                return true;
            }
            c.set_motion(a, 0xc2);
            c.turn(a, 1, 0, 2, 4);
            then_motion(c, t, 0x1000_1260, WAIT_MOTION, a);
        }
        0x1000_1260 => {
            c.end_motion();
            c.set_next(t, 0x1000_1290);
        }
        0x1000_12a0 => {
            let a = c.attacker();
            c.attach(t, a, 0xb);
            c.mode(t, 0x10);
            bits(c, t + task::PLACE, [0, 0xbf80_0000, 0xc020_0000, 0]);
            bits(c, t + task::TURN, [0; 4]);
            scale(c, t, 0x3f0c_cccd);
            c.par(t, 0, 0);
            then_wait(c, t, 0x1000_1290, B.par_wait);
        }
        0x1000_1390 => {
            let target = c.target(data_word(c, t, 0));
            let from = c.element_place(c.attacker(), 0xb);
            let label = c.h.api.as_deref().map_or(0, |a| a.battle_label());
            let (point, k) = if label == 0x0238_0000 { (0, Some(0.4f32)) } else { (6, None) };
            let to = c.point_place(target, point);
            let d: [f32; 4] = std::array::from_fn(|i| to[i] - from[i]);
            let len = super::rcef::length3(d);
            let len = k.map_or(len, |k| len * k);
            bolt_shot_with(c, &B, t, from, d, len, true);
        }
        _ => return bolt(c, &B, f, t),
    }
    true
}

/// The spray effects (0384, 0535): a stream of sprites swept from the attacker's element across the targets
/// (from the farthest heading one side to the other and back, eased), each catching the targets it passes
/// near (their hits with a part), glowing parts on the way. The DLL globals and the file's functions.
struct Spray {
    count: u32,
    reach: u32,
    frames: u32,
    height: u32,
    places: u32,
    /// The facing plus and minus the spread; the first sweep goes from plus to minus (0535: minus to plus).
    high: u32,
    low: u32,
    from_low: bool,
    step: u32,
    done: u32,
    alpha: u32,
    own: u32,
    caught: u32,
    /// 0384 clears one more word at the start.
    extra: Option<u32>,
    element: u32,
    from_x: f32,
    /// The sweeps: the easing's frames, the two sweeps' ends, from which step the second catches (0: all), the
    /// catching distance.
    div: f32,
    first_end: i32,
    second_end: i32,
    catch_from: i32,
    catch_distance: f32,
    motions: [u32; 3],
    waits: [i32; 2],
    part_element: u32,
    part_place: Option<[u32; 2]>,
    part_scale: u32,
    /// 0421: the targets' point 0 in battle 0x238 / 0 (else 6), a vibration with the first sound.
    label_point: bool,
    vibrate: bool,
    fns: SprayFns,
}

struct SprayFns {
    /// The main steps after the set-up: ready, the first motion, the start, the second and third motions, the
    /// finish.
    main: [u32; 6],
    first_wait: u32,
    ready_wait: u32,
    wait_motion: u32,
    wait_par: u32,
    sweep1: u32,
    sweep2: u32,
    catch: u32,
    plain: u32,
    glow: u32,
    glow_end: u32,
    spark: u32,
    watch: u32,
    hit: u32,
    end: u32,
    part: u32,
    part_end: u32,
}

const SPRAY_0384: Spray = Spray {
    count: 0x1008_52f4,
    reach: 0x1008_52d8,
    frames: 0x1008_53f8,
    height: 0x1008_53fc,
    places: 0x1008_52f8,
    high: 0x1008_52e4,
    low: 0x1008_52e8,
    from_low: false,
    step: 0x1008_52dc,
    done: 0x1008_52ec,
    alpha: 0x1008_52f0,
    own: 0x1008_52e0,
    caught: 0x1008_5298,
    extra: Some(0x1008_5294),
    element: 0x4a,
    from_x: -4.0,
    div: 25.0,
    first_end: 0x19,
    second_end: 0x32,
    catch_from: 0x19,
    catch_distance: 5.0,
    motions: [0xb2, 0xb3, 0xb4],
    waits: [0x1e, 0x3c],
    part_element: 0x49,
    part_place: Some([0x4060_0000, 0x3f00_0000]),
    part_scale: 0x3e4c_cccd,
    label_point: false,
    vibrate: false,
    fns: SprayFns {
        main: [0x1000_1250, 0x1000_12a0, 0x1000_12f0, 0x1000_13b0, 0x1000_1400, 0x1000_1460],
        first_wait: 0x1000_2d70,
        ready_wait: 0x1000_2d90,
        wait_motion: 0x1000_2d30,
        wait_par: 0x1000_2d50,
        sweep1: 0x1000_1960,
        sweep2: 0x1000_1b60,
        catch: 0x1000_1e10,
        plain: 0x1000_1f10,
        glow: 0x1000_1f20,
        glow_end: 0x1000_2000,
        spark: 0x1000_2060,
        watch: 0x1000_2270,
        hit: 0x1000_22f0,
        end: 0x1000_14a0,
        part: 0x1000_14b0,
        part_end: 0x1000_15a0,
    },
};

const SPRAY_0535: Spray = Spray {
    count: 0x1008_52b0,
    reach: 0x1008_5154,
    frames: 0x1008_52b4,
    height: 0x1008_52b8,
    places: 0x1008_51b0,
    high: 0x1008_51a0,
    low: 0x1008_51a4,
    from_low: true,
    step: 0x1008_5198,
    done: 0x1008_51a8,
    alpha: 0x1008_51ac,
    own: 0x1008_519c,
    caught: 0x1008_5158,
    extra: None,
    element: 0x48,
    from_x: 0.0,
    div: 38.0,
    first_end: 0x25,
    second_end: 0x26,
    catch_from: 0,
    catch_distance: 10.0,
    motions: [0xc0, 0xc1, 0xc2],
    waits: [0x13, 0x5a],
    part_element: 0x48,
    part_place: None,
    part_scale: 0x3dcc_cccd,
    label_point: false,
    vibrate: false,
    fns: SprayFns {
        main: [0x1000_1250, 0x1000_12a0, 0x1000_12f0, 0x1000_13b0, 0x1000_1400, 0x1000_1460],
        first_wait: 0x1000_2d30,
        ready_wait: 0x1000_2d50,
        wait_motion: 0x1000_2cf0,
        wait_par: 0x1000_2d10,
        sweep1: 0x1000_1940,
        sweep2: 0x1000_1b40,
        catch: 0x1000_1de0,
        plain: 0x1000_1ee0,
        glow: 0x1000_1ef0,
        glow_end: 0x1000_1fc0,
        spark: 0x1000_2020,
        watch: 0x1000_2230,
        hit: 0x1000_22b0,
        end: 0x1000_14a0,
        part: 0x1000_14b0,
        part_end: 0x1000_1580,
    },
};

const SPRAY_0421: Spray = Spray {
    count: 0x1008_5810,
    reach: 0x1008_56b4,
    frames: 0x1008_5814,
    height: 0x1008_5818,
    places: 0x1008_5710,
    high: 0x1008_5704,
    low: 0x1008_5700,
    from_low: false,
    step: 0x1008_56f8,
    done: 0x1008_5708,
    alpha: 0x1008_570c,
    own: 0x1008_56fc,
    caught: 0x1008_56b8,
    extra: None,
    element: 0xb,
    from_x: 0.0,
    div: 38.0,
    first_end: 0x25,
    second_end: 0x26,
    catch_from: 0,
    catch_distance: 10.0,
    motions: [0xc0, 0xc1, 0xc2],
    waits: [0x19, 0x5a],
    part_element: 0xb,
    part_place: None,
    part_scale: 0x3dcc_cccd,
    label_point: true,
    vibrate: true,
    fns: SprayFns {
        main: [0x1000_1260, 0x1000_12b0, 0x1000_1300, 0x1000_13d0, 0x1000_1420, 0x1000_1480],
        first_wait: 0x1000_2d50,
        ready_wait: 0x1000_2d70,
        wait_motion: 0x1000_2d10,
        wait_par: 0x1000_2d30,
        sweep1: 0x1000_1960,
        sweep2: 0x1000_1b60,
        catch: 0x1000_1e00,
        plain: 0x1000_1f00,
        glow: 0x1000_1f10,
        glow_end: 0x1000_1fe0,
        spark: 0x1000_2040,
        watch: 0x1000_2250,
        hit: 0x1000_22d0,
        end: 0x1000_14c0,
        part: 0x1000_14d0,
        part_end: 0x1000_15a0,
    },
};

/// 100015e0 / 100015c0 (ecx the sprite, edx `k`, xmm1 the heading): a sprite from the attacker's element
/// (`from_x` out), along the heading (k = 1: a random ±10° and half a step ahead) reaching the farthest target
/// over the frames, falling by a random 0..15 over them, growing to 1.5 its size.
fn spray_sprite(c: &mut Ctx, r: &Spray, t: u32, k: i32, angle: f32) {
    let mut a = angle;
    if k != 0 {
        a += c.rand() as f32 / 32767.0 * 0.349_065_84 - 0.174_532_92;
    }
    let reach = c.f32(r.reach);
    let s = (f64::from(a)).sin() as f32;
    let vx = -(s * reach);
    let cs = (f64::from(a)).cos() as f32;
    let frames = c.u32(r.frames) as i32 as f32;
    let kf = 1.0 / frames;
    let vz = -(cs * reach) * kf;
    let vx = vx * kf;
    let vy = c.f32(r.height) * kf;
    let (_, p) = c.element_point(c.attacker(), r.element, [r.from_x, 0.0, 0.0, 0.0]);
    let turn = c.rand() as f32 / 32767.0 * 360.0;
    let size = c.rand() as f32 / 32767.0 * 0.2 + 0.14;
    let half = size * 0.5;
    let grow = (size * 1.5 - half) / frames;
    let ahead = k as f32 * 0.5;
    let p = [p[0] + vx * ahead, p[1] + vy * ahead, p[2] + vz * ahead];
    let drop = c.rand() as f32 / 32767.0 * 15.0 / frames;
    mode_or(c, t, 0x4000);
    c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
    c.set_vec(t + task::SPEED, [vx, vy - drop, vz, 0.0]);
    c.set_vec(t + task::TURN, [0.0, 0.0, turn, 0.0]);
    c.set_vec(t + task::SCALE, [half, half, half, 0.0]);
    c.set_vec(t + task::SCALE_SPEED, [grow, grow, grow, 0.0]);
    bits(c, t + task::COLOUR, [0x3f33_3333, 0x3f8c_cccd, 0x3f80_0000, 0x3ecc_cccd]);
    set_data_word(c, t, 1, k as u32);
    c.anime(t, 0);
}

/// 100xxd30: a sprite's frame: one in 16 a spark; its alpha (0.4 of the effect's) fading over its last 5
/// frames; it ends with its frames.
fn spray_frame(c: &mut Ctx, r: &Spray, t: u32) {
    let mut a = c.f32(r.alpha) * 0.4;
    let i = data_word(c, t, 0) as i32;
    if c.rand() % 16 == 0 {
        let n = c.create(r.fns.spark);
        set_data_word(c, n, 0, t);
    }
    let i = i + 1;
    let frames = c.u32(r.frames) as i32;
    if frames <= i {
        c.end(t);
        c.set_f32(t + task::COLOUR + 0xc, a);
        return;
    }
    if frames - 5 < i {
        a *= (frames - i) as f32 / 5.0;
    }
    set_data_word(c, t, 0, i as u32);
    c.set_f32(t + task::COLOUR + 0xc, a);
}

/// A sweep's frame: a sprite along the eased heading (and, on the first frame of the first sweep, the
/// attacker's part), a glow every 16th frame, a second sprite a little off.
fn spray_sweep(c: &mut Ctx, r: &Spray, t: u32, back: bool) {
    let step = c.u32(r.step) as i32;
    let (hi, lo) = (c.f32(r.high), c.f32(r.low));
    let (hi, lo) = if r.from_low { (lo, hi) } else { (hi, lo) };
    let (from, to) = if back { (lo, hi) } else { (hi, lo) };
    let angle = Ctx::between(from, to, step as f32 / r.div, 1);
    if !back && step == 0 {
        c.create(r.fns.part);
    }
    let first = if back && step >= r.catch_from { r.fns.catch } else { r.fns.plain };
    let n = c.create(first);
    spray_sprite(c, r, n, 0, angle);
    if step & 0xf == 0 {
        let (p, v) = (c.vec(n + task::PLACE), c.vec(n + task::SPEED));
        let g = c.create(r.fns.glow);
        c.set_vec(g + task::PLACE, [p[0], p[1], p[2], 0.0]);
        c.set_vec(g + task::SPEED, [v[0], v[1], v[2], 0.0]);
    }
    let n = c.create(r.fns.plain);
    spray_sprite(c, r, n, 1, angle);
    let step = step + 1;
    c.set_u32(r.step, step as u32);
    if !back {
        if r.first_end < step {
            c.set_u32(r.step, 0);
            c.set_next(t, r.fns.sweep2);
        }
    } else if r.second_end < step {
        c.end(t);
    }
}

fn spray(c: &mut Ctx, r: &Spray, f: u32, t: u32) -> bool {
    let fns = &r.fns;
    match f {
        0x1000_1000 => {
            let point = if r.label_point && c.h.api.as_deref().map_or(0, |a| a.battle_label()) == 0x0238_0000
            {
                0
            } else {
                6
            };
            c.target_angles(r.element, 0, point, 1);
            let count = c.main(super::rcef::main::TARGET_COUNT) as i32;
            c.set_u32(r.count, count as u32);
            let mut spread = 0.0f32;
            c.set_f32(r.reach, 0.0);
            let own = c.own_angle();
            // Its place is taken and not used.
            let _ = c.element_point(c.attacker(), r.element, [r.from_x, 0.0, 0.0, 0.0]);
            for i in 0..count.max(0) as u32 {
                let dist = c.angle_record(i, 8) + 20.0;
                if c.f32(r.reach) < dist {
                    c.set_u32(r.frames, (dist / 3.0) as i32 as u32);
                    c.set_f32(r.reach, dist);
                    let h = c.angle_record(i, 0x10);
                    c.set_f32(r.height, h);
                }
                let d = Ctx::angle_between(c.angle_record(i, 0xc), own);
                if spread < d {
                    spread = d;
                }
                let p = c.point_place_flat(c.target(i), 0);
                c.set_vec(r.places + i * 0x10, p);
            }
            if !(count > 0 && 0.436_332_32 <= spread) {
                spread = 0.436_332_32;
            }
            c.set_f32(r.high, own + spread);
            c.set_f32(r.low, own - spread);
            c.set_u32(r.step, 0);
            if let Some(x) = r.extra {
                c.set_u32(x, 0);
            }
            c.set_u32(r.done, 0);
            c.set_f32(r.alpha, 1.0);
            c.set_f32(r.own, own);
            for i in 0..16 {
                c.set_u32(r.caught + 4 * i, 0);
            }
            then_wait(c, t, fns.main[0], fns.first_wait);
        }
        _ if f == fns.main[0] => {
            c.ready(0);
            then_wait(c, t, fns.main[1], fns.ready_wait);
        }
        _ if f == fns.main[1] => {
            let a = c.attacker();
            c.set_motion(a, r.motions[0]);
            then_count(c, t, fns.main[2], r.waits[0]);
        }
        _ if f == fns.main[2] => {
            let a = c.attacker();
            let count = c.u32(r.count) as i32;
            for i in 0..count.max(0) as u32 {
                let n = c.create(fns.watch);
                set_data_word(c, n, 0, i);
            }
            c.sound(0);
            if r.vibrate {
                c.vibrate(0, 0);
            }
            c.create(fns.sweep1);
            then_motion(c, t, fns.main[3], fns.wait_motion, a);
        }
        _ if f == fns.main[3] => {
            let a = c.attacker();
            c.set_motion(a, r.motions[1]);
            then_count(c, t, fns.main[4], r.waits[1]);
        }
        _ if f == fns.main[4] => {
            let a = c.attacker();
            c.set_motion(a, r.motions[2]);
            then_motion(c, t, fns.main[5], fns.wait_motion, a);
        }
        _ if f == fns.main[5] => {
            c.set_u32(r.done, 1);
            c.end_motion();
            c.set_next(t, fns.end);
        }
        _ if f == fns.end => c.end(t),
        _ if f == fns.part => {
            let a = c.attacker();
            c.attach(t, a, r.part_element);
            c.mode(t, 0x100);
            if let Some([x, y]) = r.part_place {
                bits(c, t + task::PLACE, [x, y, 0, 0]);
            }
            bits(c, t + task::TURN, [0, 0xc2b4_0000, 0, 0]);
            scale(c, t, r.part_scale);
            c.par(t, 0, 2);
            then_count(c, t, fns.part_end, 0x46);
        }
        _ if f == fns.part_end => {
            c.set_u32(t + task::COLOUR_SPEED + 0xc, 0xbdcc_cccd);
            then_count(c, t, fns.end, 10);
        }
        _ if f == fns.sweep1 => spray_sweep(c, r, t, false),
        _ if f == fns.sweep2 => spray_sweep(c, r, t, true),
        _ if f == fns.catch => {
            let p = c.vec(t + task::PLACE);
            let count = c.u32(r.count) as i32;
            for i in 0..count.max(0) as u32 {
                let q = c.vec(r.places + i * 0x10);
                let d = [q[0] - p[0], q[1] - 0.0, q[2] - p[2], q[3] - p[3]];
                if super::rcef::length3(d) < r.catch_distance {
                    c.set_u32(r.caught + 4 * i, 1);
                }
            }
            spray_frame(c, r, t);
        }
        _ if f == fns.plain => spray_frame(c, r, t),
        _ if f == fns.glow => {
            scale(c, t, 0x3f80_0000);
            bits(c, t + task::COLOUR, [0x3f80_0000, 0x3f80_0000, 0x3f80_0000, 0]);
            let frames = c.u32(r.frames) as i32;
            let q = frames / 4;
            c.set_f32(t + task::COLOUR_SPEED + 0xc, 1.0 / q as f32);
            c.par(t, 0, 3);
            then_count(c, t, fns.glow_end, q);
        }
        _ if f == fns.glow_end => {
            let frames = c.u32(r.frames) as i32;
            let q = frames - frames / 4;
            c.set_f32(t + task::COLOUR_SPEED + 0xc, -1.0 / q as f32);
            then_count(c, t, fns.end, q);
        }
        _ if f == fns.spark => {
            let o = data_word(c, t, 0);
            let p = c.vec(o + task::PLACE);
            let r5 = c.rand();
            let r6 = c.rand();
            let r7 = c.rand();
            let r8 = c.rand();
            let s = rand_range(c, 0.24, 0.08);
            mode_or(c, t, 0x4000);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            let h = |r: i32| r as f32 / 32767.0 - 0.5;
            c.set_vec(t + task::SPEED, [h(r5), h(r6), h(r7), 0.0]);
            c.set_vec(t + task::TURN, [0.0, 0.0, r8 as f32 / 32767.0 * 360.0, 0.0]);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            let alpha = c.u32(r.alpha);
            c.set_u32(t + task::COLOUR + 0xc, alpha);
            bits(c, t + task::COLOUR_SPEED, [0, 0, 0, 0xbd4c_cccd]);
            c.anime(t, 1);
            then_count(c, t, fns.end, 0x14);
        }
        _ if f == fns.watch => {
            // Every frame: a caught target's hits with a part; all end with the effect's motions.
            let i = data_word(c, t, 0);
            if c.u32(r.caught + 4 * i) != 0 {
                let u = c.target(i);
                c.hits(u, 0);
                let n = c.create(fns.hit);
                set_data_word(c, n, 0, i);
                c.end(t);
            }
            if c.u32(r.done) != 0 {
                c.end(t);
            }
        }
        _ if f == fns.hit => {
            let u = c.target(data_word(c, t, 0));
            c.sound(1);
            c.attach_point(t, u, 6);
            c.mode(t, 0x10);
            scale(c, t, 0x3e38_51ec);
            c.par(t, 0, 0);
            then_wait(c, t, fns.end, fns.wait_par);
        }
        _ => return false,
    }
    true
}

/// A thrown body's frame (0312 / 0510): its point 6's element turned by `angles` at its place (0x77c), moved by
/// the speed (DLL +V), the speed by the push (+A), the push by its change (+J), as its origin matrix (0x790).
fn throw_frame(c: &mut Ctx, u: u32, base: u32, v: u32, a: u32, j: u32, angles: [f32; 4]) {
    let e = c.point_element(u, 6);
    let mut m = c.element_turn(u, e, angles);
    let (vv, av, jv) = (c.vec(v), c.vec(a), c.vec(j));
    for k in 0..4 {
        m[12 + k] += vv[k];
    }
    c.set_mat(base, &m);
    c.set_vec(v, std::array::from_fn(|k| av[k] + vv[k]));
    c.set_vec(a, std::array::from_fn(|k| jv[k] + av[k]));
    let m = c.mat(base);
    c.set_base_matrix(u, &m);
}

/// magic_0312: the attacker steps in (move kind 2, 20 frames) with motion 0xb0, three parts (on its point 7, on
/// the target's point 6, one under it), 0xb1, back (kind 1) in 0xb2, 0xb3; the first target, unless its hits
/// put it in status bit 8 (79aa50), is shaken in place (damage motion 5) for 20 frames; else it is thrown: up
/// and turned over 20 frames (eased), its hits with flag 0x1c, a blur, then it falls back along the
/// attacker's point 0's z axis turning for 30 frames with a white flash, its hits; the body's origin matrix
/// off after.
fn m0312(c: &mut Ctx, f: u32, t: u32) -> bool {
    const HANDLE: u32 = 0x1007_7454;
    const A: u32 = 0x1007_7498;
    const N: u32 = 0x1007_74a8;
    const SCALE: u32 = 0x1007_74ac;
    const J: u32 = 0x1007_74bc;
    const V: u32 = 0x1007_74cc;
    const WAIT_MOTION: u32 = 0x1000_2970;
    const WAIT_PAR: u32 = 0x1000_2990;
    const END: u32 = 0x1000_14a0;
    match f {
        0x1000_1000 => {
            c.set_u32(N, 0);
            for at in [V, A, J] {
                c.set_vec(at, [0.0; 4]);
            }
            let h = c.chr_handle(c.target(0));
            c.set_u32(HANDLE, h);
            let s = c.h.api.as_deref().map_or([0.0; 3], |a| a.body_scale(h));
            c.set_vec(SCALE, [s[0], s[1], s[2], c.f32(SCALE + 0xc)]);
            c.stream_cue(1, 0);
            then_wait(c, t, 0x1000_1100, 0x1000_29b0);
        }
        0x1000_1100 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1150, 0x1000_29d0);
        }
        0x1000_1150 => {
            let u = c.target(0);
            let a = c.attacker();
            c.sound(0);
            let id = c.main(super::rcef::main::ID);
            let st = c.h.api.as_deref().map_or(0, |api| api.damage_status(id as u8, u as u8).words_on[1]);
            c.create(if st & 0x100 == 0 { 0x1000_1d30 } else { 0x1000_1740 });
            c.timed_move(a, 2, 0, 0.0, 0x14, 0x20, 0x20, 15.0, 0.0, 0.0, 0.0);
            c.set_motion(a, 0xb0);
            then_motion(c, t, 0x1000_1260, WAIT_MOTION, a);
        }
        0x1000_1260 => {
            let a = c.attacker();
            c.create(0x1000_14b0);
            c.create(0x1000_15b0);
            c.create(0x1000_1640);
            c.set_motion(a, 0xb1);
            then_count(c, t, 0x1000_1300, 0x18);
        }
        0x1000_1300 => {
            let a = c.attacker();
            then_motion(c, t, 0x1000_1350, WAIT_MOTION, a);
        }
        0x1000_1350 => {
            let a = c.attacker();
            c.timed_move(a, 1, 0, 0.0, 10, 0x20, 0x20, 0.0, 1.0, f32::from_bits(0x3ecc_cccd), 0.0);
            c.set_motion(a, 0xb2);
            then_motion(c, t, 0x1000_1400, WAIT_MOTION, a);
        }
        0x1000_1400 => {
            let a = c.attacker();
            c.set_motion(a, 0xb3);
            then_motion(c, t, 0x1000_1460, WAIT_MOTION, a);
        }
        0x1000_1460 => {
            c.end_motion();
            then_wait(c, t, END, 0x1000_29f0);
        }
        0x1000_14a0 => c.end(t),
        0x1000_14b0 => {
            let a = c.attacker();
            c.mode(t, 0x10);
            c.attach_point(t, a, 7);
            bits(c, t + task::PLACE, [0, 0x40a0_0000, 0, 0]);
            bits(c, t + task::TURN, [0, 0x4334_0000, 0, 0]);
            scale(c, t, 0x3dcc_cccd);
            c.par(t, 0, 0);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_15b0 => {
            let u = c.target(0);
            c.attach_point(t, u, 6);
            scale(c, t, 0x3dcc_cccd);
            c.par(t, 0, 1);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_1640 => {
            let u = c.target(0);
            c.attach_point(t, u, 6);
            c.mode(t, 0x40);
            bits(c, t + task::PLACE, [0, 0xc0e0_0000, 0, 0]);
            scale(c, t, 0x3dcc_cccd);
            then_count(c, t, 0x1000_16f0, 0x17);
        }
        0x1000_16f0 => {
            c.par(t, 0, 2);
            then_wait(c, t, END, WAIT_PAR);
        }
        _ => return throw(c, &THROW_0312, f, t),
    }
    true
}

/// The thrown body's DLL globals and functions (0312, 0510).
struct Throw {
    base: u32,
    a: u32,
    n: u32,
    scale: u32,
    j: u32,
    v: u32,
    /// The lift's set-up and frames, the fall's frames, the shake's set-up and frames, the end.
    lift: u32,
    lift_frame: u32,
    fall_frame: u32,
    shake: u32,
    shake_frame: u32,
    end: u32,
}

const THROW_0312: Throw = Throw {
    base: 0x1007_7458,
    a: 0x1007_7498,
    n: 0x1007_74a8,
    scale: 0x1007_74ac,
    j: 0x1007_74bc,
    v: 0x1007_74cc,
    lift: 0x1000_1740,
    lift_frame: 0x1000_17b0,
    fall_frame: 0x1000_1ae0,
    shake: 0x1000_1d30,
    shake_frame: 0x1000_1d80,
    end: 0x1000_14a0,
};

const THROW_0510: Throw = Throw {
    base: 0x1007_7b18,
    a: 0x1007_7b58,
    n: 0x1007_7b68,
    scale: 0x1007_7b6c,
    j: 0x1007_7b84,
    v: 0x1007_7b94,
    lift: 0x1000_1770,
    lift_frame: 0x1000_17e0,
    fall_frame: 0x1000_1b10,
    shake: 0x1000_1d60,
    shake_frame: 0x1000_1db0,
    end: 0x1000_14d0,
};

/// The throw's run functions: the lift (up and turned over 20 frames, eased; then the hits with flag 0x1c,
/// the speed less 4 × the body's height scale, a blur, the push along the attacker's point 0's z axis × −100,
/// sound 1), the fall (turning on for 30 frames, a white flash at 5, the hits, the origin matrix off) and the
/// shake in place (damage motion 5, 20 frames, the hits).
fn throw(c: &mut Ctx, r: &Throw, f: u32, t: u32) -> bool {
    let (base, v, a, j, n_at) = (r.base, r.v, r.a, r.j, r.n);
    match f {
        _ if f == r.lift => {
            let sy = c.f32(r.scale + 4);
            c.set_f32(a + 4, sy * -2.5);
            c.set_f32(j + 4, sy * 4.75 / 20.0);
            then_count(c, t, r.lift_frame, 0x12);
        }
        _ if f == r.lift_frame => {
            let u = c.target(0);
            let n = c.u32(n_at) as i32;
            let pi = std::f32::consts::PI;
            let z = if n < 0x14 { Ctx::between(0.0, pi, n as f32 / 20.0, 2) } else { pi };
            let h = c.heading(u);
            throw_frame(c, u, base, v, a, j, [0.0, h, z, 0.0]);
            let n = n + 1;
            c.set_u32(n_at, n as u32);
            if 0x14 < n {
                let attacker = c.attacker();
                c.hits(u, 0x1c);
                let sy = c.f32(r.scale + 4);
                let vy = c.f32(v + 4);
                c.set_f32(v + 4, vy - sy * 4.0);
                c.set_u32(n_at, 0);
                c.blur(2, 0x40, 0x1e);
                let m = c.point_matrix(attacker, 0);
                c.set_vec(a, [m[8] * -100.0, m[9] * -100.0, m[10] * -100.0, m[11] * -100.0]);
                c.set_vec(j, [0.0; 4]);
                c.sound_when_loaded(1);
                c.set_next(t, r.fall_frame);
            }
        }
        _ if f == r.fall_frame => {
            let u = c.target(0);
            let n = c.u32(n_at) as i32;
            let h = c.heading(u);
            let z = n as f32 * 1.570_796_4 / 30.0 + std::f32::consts::PI;
            throw_frame(c, u, base, v, a, j, [0.0, h, z, 0.0]);
            if n == 5 {
                c.ramp([0xff, 0xff, 0xff, 0x40], [0, 0, 0, 0], 0x10);
            }
            let n = n + 1;
            c.set_u32(n_at, n as u32);
            if 0x1e < n {
                c.hits(u, 0);
                c.base_matrix_off(u);
                c.set_next(t, r.end);
            }
        }
        _ if f == r.shake => {
            c.set_f32(j + 4, 0.0);
            c.set_f32(a + 4, 0.0);
            then_count(c, t, r.shake_frame, 0x12);
        }
        _ if f == r.shake_frame => {
            let u = c.target(0);
            let n = c.u32(n_at) as i32;
            if n == 0 {
                c.damage_motion(u, 5, 1);
            }
            let h = c.heading(u);
            throw_frame(c, u, base, v, a, j, [0.0, h, 0.0, 0.0]);
            let n = n + 1;
            c.set_u32(n_at, n as u32);
            if 0x14 < n {
                c.hits(u, 0);
                c.base_matrix_off(u);
                c.end(t);
            }
        }
        _ => return false,
    }
    true
}

/// magic_0510: as 0312 with the lift chosen at the start (status bit 8 from 79aa50, kept for the effect
/// camera's buffer word 0), no steps in battle 0x205 / 0, the attacker's motions 0xc8..0xca, vibrations, the
/// three parts on its point 0.
fn m0510(c: &mut Ctx, f: u32, t: u32) -> bool {
    const HANDLE: u32 = 0x1007_7b14;
    const LABEL: u32 = 0x1007_7b7c;
    const LIFT: u32 = 0x1007_7b80;
    const WAIT_MOTION: u32 = 0x1000_29a0;
    const WAIT_PAR: u32 = 0x1000_29c0;
    const END: u32 = 0x1000_14d0;
    let r = &THROW_0510;
    match f {
        0x1000_1000 => {
            let u = c.target(0);
            for at in [r.v, r.a, r.j] {
                c.set_vec(at, [0.0; 4]);
            }
            c.set_u32(r.n, 0);
            let id = c.main(super::rcef::main::ID);
            let st = c.h.api.as_deref().map_or(0, |api| api.damage_status(id as u8, u as u8).words_on[1]);
            let lift = st >> 8 & 1;
            c.set_u32(LIFT, lift);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_camera_buf(0, lift as i32);
            }
            let h = c.chr_handle(u);
            c.set_u32(HANDLE, h);
            let sc = c.h.api.as_deref().map_or([0.0; 3], |a| a.body_scale(h));
            c.set_vec(r.scale, [sc[0], sc[1], sc[2], c.f32(r.scale + 0xc)]);
            c.stream_cue(1, 0);
            let label = c.h.api.as_deref().map_or(0, |a| a.battle_label());
            c.set_u32(LABEL, u32::from(label == 0x0205_0000));
            then_wait(c, t, 0x1000_1160, 0x1000_29e0);
        }
        0x1000_1160 => {
            c.ready(0);
            then_wait(c, t, 0x1000_11b0, 0x1000_2a00);
        }
        0x1000_11b0 => {
            let a = c.attacker();
            c.sound(0);
            c.vibrate(0, 0);
            c.create(if c.u32(LIFT) == 0 { r.shake } else { r.lift });
            if c.u32(LABEL) == 0 {
                c.timed_move(a, 2, 0, 0.0, 0x14, 0x20, 0x20, 15.0, 0.0, 0.0, 0.0);
            }
            c.set_motion(a, 200);
            then_count(c, t, 0x1000_12a0, 0x13);
        }
        0x1000_12a0 => {
            c.vibrate(0, 1);
            c.create(0x1000_14e0);
            c.create(0x1000_15c0);
            c.create(0x1000_1680);
            then_count(c, t, 0x1000_1330, 0x18);
        }
        0x1000_1330 => {
            let a = c.attacker();
            then_motion(c, t, 0x1000_1380, WAIT_MOTION, a);
        }
        0x1000_1380 => {
            let a = c.attacker();
            if c.u32(LABEL) == 0 {
                c.timed_move(a, 1, 0, 0.0, 10, 0x20, 0x20, 0.0, 1.0, f32::from_bits(0x3ecc_cccd), 0.0);
            }
            c.set_motion(a, 0xc9);
            then_motion(c, t, 0x1000_1430, WAIT_MOTION, a);
        }
        0x1000_1430 => {
            let a = c.attacker();
            c.set_motion(a, 0xca);
            then_motion(c, t, 0x1000_1490, WAIT_MOTION, a);
        }
        0x1000_1490 => {
            c.end_motion();
            then_wait(c, t, END, 0x1000_2a20);
        }
        0x1000_14d0 => c.end(t),
        0x1000_14e0 | 0x1000_15c0 | 0x1000_1680 => {
            let a = c.attacker();
            c.attach_point(t, a, 0);
            let y = match f {
                0x1000_14e0 => 0,
                0x1000_15c0 => 0xc120_0000,
                _ => 0xc140_0000,
            };
            bits(c, t + task::PLACE, [0, y, 0xc1f0_0000, 0]);
            if f == 0x1000_14e0 {
                bits(c, t + task::TURN, [0, 0x4334_0000, 0, 0]);
            }
            scale(c, t, 0x3dcc_cccd);
            match f {
                0x1000_14e0 => {
                    c.par(t, 0, 0);
                    then_wait(c, t, END, WAIT_PAR);
                }
                0x1000_15c0 => {
                    c.par(t, 0, 1);
                    then_wait(c, t, END, WAIT_PAR);
                }
                _ => then_count(c, t, 0x1000_1720, 0x17),
            }
        }
        0x1000_1720 => {
            c.par(t, 0, 2);
            then_wait(c, t, END, WAIT_PAR);
        }
        _ => return throw(c, r, f, t),
    }
    true
}

/// magic_0529: the attacker's model parts 0 and 2 shown, 1 hidden; its bind effects reset, effect level 0,
/// its motions 0x4a / 0x4b; a snapshot of its body (rcefChrCreate) fading over 130 frames under a darkened
/// held screen, debris flying off its point 0 (every 12th frame to 75, then every 8th to 150, again to 50),
/// a part at 150, its own hits with flag 10 at the end, then hidden (MsSetMonVisible 0), the snapshot freed,
/// the screen back; the end motion (1).
fn m0529(c: &mut Ctx, f: u32, t: u32) -> bool {
    const HANDLE: u32 = 0x100b_1f94;
    const COUNT: u32 = 0x100b_1f98;
    const SNAP: u32 = 0x100b_1f9c;
    const WHO: u32 = 0x100b_1fa0;
    const END: u32 = 0x1000_1260;
    const WAIT_PAR: u32 = 0x1000_2580;
    match f {
        0x1000_1000 => {
            let a = c.attacker();
            c.set_u32(WHO, a);
            let h = c.chr_handle(a);
            c.set_u32(HANDLE, h);
            c.part_hidden(h, 0, 0);
            c.part_hidden(h, 1, 1);
            c.part_hidden(h, 2, 0);
            c.set_u32(COUNT, 0);
            c.set_u32(SNAP, 0);
            then_wait(c, t, 0x1000_10b0, 0x1000_25a0);
        }
        0x1000_10b0 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1100, 0x1000_25c0);
        }
        0x1000_1100 => {
            c.sound(0);
            let h = c.u32(HANDLE);
            c.reset_bind_effect(h);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_chr_effect_level(h, 0);
            }
            c.create(0x1000_15c0);
            c.create(0x1000_1650);
            c.set_next(t, 0x1000_1190);
        }
        0x1000_1190 => then_wait(c, t, 0x1000_11d0, 0x1000_25e0),
        0x1000_11d0 => {
            c.ramp_back();
            then_wait(c, t, 0x1000_1210, 0x1000_2600);
        }
        0x1000_1210 => {
            let a = c.attacker();
            c.set_visible(a, 1, 0);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.end_motion(a as u8, 1);
            }
            c.set_next(t, END);
        }
        0x1000_1260 => c.end(t),
        0x1000_1270 => {
            let a = c.attacker();
            c.attach_point(t, a, 0);
            bits(c, t + task::PLACE, [0, 0xbdcc_cccd, 0, 0]);
            scale(c, t, 0x3e4c_cccd);
            c.par(t, 0, 2);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_1330 => {
            let a = c.attacker();
            let v = [rand_range(c, 2.0, -1.0), rand_range(c, -0.5, -0.5), rand_range(c, 2.0, -1.0), 0.0];
            let v = vu0_normalize(v);
            let sp = [v[0] * 0.001, v[1] * 0.001, v[2] * 0.001];
            let k = rand_range(c, 5.0, 20.0);
            let p = [v[0] * k, v[1] * k * 0.8, v[2] * k * 1.8];
            let s = rand_range(c, 0.15, 0.1);
            mode_or(c, t, 0x2000);
            c.attach_point(t, a, 0);
            c.set_vec(t + task::PLACE, [p[0], p[1], p[2], 0.0]);
            c.set_vec(t + task::SPEED, [sp[0], sp[1], sp[2], 0.0]);
            bits(c, t + task::TURN, [0x42b4_0000, 0, 0, 0]);
            c.set_vec(t + task::SCALE, [s, s, s, 0.0]);
            c.par(t, 0, 1);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_15c0 => {
            let a = c.attacker();
            c.set_motion(a, 0x4a);
            then_motion(c, t, 0x1000_1620, 0x1000_2560, a);
        }
        0x1000_1620 => {
            let a = c.attacker();
            c.set_motion(a, 0x4b);
            c.end(t);
        }
        0x1000_1650 => {
            let snap = c.chr_new();
            c.set_u32(SNAP, snap);
            let who = c.u32(WHO);
            c.chr_create(snap, who, 1, 1);
            c.ramp_to([0, 0, 0, 0x40], 0xf);
            c.ramp_hold(1);
            c.set_next(t, 0x1000_16c0);
        }
        0x1000_16c0 => {
            let n = c.u32(COUNT).wrapping_add(1) as i32;
            c.set_u32(COUNT, n as u32);
            if n < 0x96 {
                let due = if n < 0x4b { n == n / 0xc * 0xc } else { n % 8 == 0 };
                if due {
                    c.create(0x1000_1330);
                }
            } else {
                c.create(0x1000_1270);
                c.set_u32(COUNT, 0);
                c.set_next(t, 0x1000_1790);
            }
            c.ramp_now();
            let snap = c.u32(SNAP);
            c.chr_draw(snap);
        }
        0x1000_1790 => {
            let n = c.u32(COUNT).wrapping_add(1) as i32;
            c.set_u32(COUNT, n as u32);
            if 4 < n {
                let snap = c.u32(SNAP);
                let w = c.u32(snap + 0x10);
                c.set_u32(snap + 0x10, w & !8);
                c.set_u32(COUNT, 0);
                c.set_next(t, 0x1000_1800);
            }
            c.ramp_now();
            let snap = c.u32(SNAP);
            c.chr_draw(snap);
        }
        0x1000_1800 => {
            let n = c.u32(COUNT) as i32;
            if n < 0x32 && n % 8 == 0 {
                c.create(0x1000_1330);
            }
            let snap = c.u32(SNAP);
            c.e.space.set_u8(snap + 0x2b, ((0x82 - n) * 0x80 / 0x82) as u8);
            if n != 0x82 {
                c.ramp_now();
            }
            c.chr_draw(snap);
            let n = n + 1;
            c.set_u32(COUNT, n as u32);
            if 0x82 < n {
                let who = c.u32(WHO);
                c.hits(who, 10);
                let h = c.u32(snap + 4);
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_draw_situation(h, 0);
                }
                c.set_visible(who, 2, 0);
                c.chr_free(snap);
                c.ramp_hold(0);
                c.end(t);
                c.set_u32(SNAP, 0);
            }
        }
        _ => return false,
    }
    true
}

/// magic_0361: the attacker steps in (move kind 2, by its kind and the target's weak state) with sounds and
/// parts on its element 0x119, grabs the first target (hung on the element, swung round over its frames;
/// DLL 100ab3e0 the matrix, 100ab420 the speed, 100ab478 the push, 100ab488 the place), and on its hit (a
/// count in the grab's data) shades it (a palette effect unless a status shows), throws it down: it bounces
/// three times (the first lands its hits with flag 2, each leaves a part), then stands at its last place, the
/// shade fading over 10 frames; the end motions.
fn m0361(c: &mut Ctx, f: u32, t: u32) -> bool {
    use super::rcef::radians_to_turn;
    const KIND: u32 = 0x100a_b3d4;
    const STATUS: u32 = 0x100a_b3d8;
    const N: u32 = 0x100a_b3dc;
    const BASE: u32 = 0x100a_b3e0;
    const V: u32 = 0x100a_b420;
    const FALLS: u32 = 0x100a_b430;
    const GRAB: u32 = 0x100a_b434;
    const SAVE: u32 = 0x100a_b438;
    const A: u32 = 0x100a_b478;
    const P: u32 = 0x100a_b488;
    const WAIT_MOTION: u32 = 0x1000_3350;
    const WAIT_PAR: u32 = 0x1000_3370;
    const WAIT_MOVE: u32 = 0x1000_3410;
    const END: u32 = 0x1000_1690;
    // The flown body's matrix: a 0.01 scale turned by (x, the target's heading, 0) at the place, its rows
    // × 0.1, as the target's origin matrix.
    let fly = |c: &mut Ctx, u: u32, x: f32| {
        let mut m = IDENTITY;
        m[0] = f32::from_bits(0x3c23_d70a);
        m[5] = m[0];
        m[10] = m[0];
        let h = c.heading(u);
        let ang = radians_to_turn([x, h, 0.0, 0.0]);
        let p = c.vec(P);
        let mut b = super::rcef::turn_move(&m, ang, p);
        for v in b.iter_mut().take(12) {
            *v *= 0.1;
        }
        c.set_mat(BASE, &b);
        c.set_base_matrix(u, &b);
    };
    let add4 = |c: &mut Ctx, to: u32, by: u32| {
        let (a, b) = (c.vec(to), c.vec(by));
        c.set_vec(to, std::array::from_fn(|k| a[k] + b[k]));
    };
    match f {
        0x1000_1000 => {
            let a = c.attacker();
            let u = c.target(0);
            let st = c.status_effect_check(u);
            c.set_u32(STATUS, st);
            c.set_u32(GRAB, 0);
            let id = c.h.api.as_deref().map_or(0, |api| api.chr_id(a as u8));
            c.set_u32(KIND, u32::from(id == 0x1041));
            let rid = c.main(super::rcef::main::ID);
            let falls = c.h.api.as_deref().is_some_and(|api| api.damage_status(rid as u8, u as u8).falls);
            c.set_u32(FALLS, u32::from(falls));
            c.stream_cue(2, 0);
            then_wait(c, t, 0x1000_10c0, 0x1000_3390);
        }
        0x1000_10c0 => {
            c.ready(0);
            then_wait(c, t, 0x1000_1110, 0x1000_33b0);
        }
        0x1000_1110 => {
            let u = c.target(0);
            let a = c.attacker();
            c.set_motion(a, 0x10);
            let mut short = if 0 < c.record_63d(u) as i32 { 4.0f32 } else { 0.0 };
            let kind = c.u32(KIND);
            if kind == 0 || kind == 1 {
                short += if kind == 0 { 5.0 } else { 9.0 };
                c.timed_move(a, 2, 0, 0.0, 0x1e, 0x20, 0x20, short, 0.0, 0.0, 0.0);
            }
            c.sound(0);
            then_motion(c, t, 0x1000_1210, WAIT_MOVE, a);
        }
        0x1000_1210 => {
            let a = c.attacker();
            c.set_motion(a, 0xb0);
            then_count(c, t, 0x1000_1260, 0x19);
        }
        0x1000_1260 => {
            let g = c.create(0x1000_1cb0);
            c.set_u32(GRAB, g);
            c.create(0x1000_16a0);
            then_count(c, t, 0x1000_12d0, 0x14);
        }
        0x1000_12d0 => {
            let a = c.attacker();
            c.sound_when_loaded(2);
            then_motion(c, t, 0x1000_1330, WAIT_MOTION, a);
        }
        0x1000_1330 | 0x1000_13e0 => {
            let a = c.attacker();
            c.set_motion(a, 0xb1);
            for g in [0x1000_17f0, 0x1000_18f0, 0x1000_19f0] {
                c.create(g);
            }
            let next = if f == 0x1000_1330 { 0x1000_13e0 } else { 0x1000_1490 };
            then_motion(c, t, next, WAIT_MOTION, a);
        }
        0x1000_1490 => {
            let a = c.attacker();
            c.set_motion(a, 0xb2);
            then_count(c, t, 0x1000_14e0, 0x16);
        }
        0x1000_14e0 => {
            let a = c.attacker();
            c.sound(1);
            let g = c.u32(GRAB);
            let hits = data_word(c, g, 0).wrapping_add(1);
            set_data_word(c, g, 0, hits);
            c.create(0x1000_1af0);
            then_motion(c, t, 0x1000_1570, WAIT_MOTION, a);
        }
        0x1000_1570 => {
            let a = c.attacker();
            c.end_motion();
            c.timed_move(a, 1, 0, 0.0, 0x1e, 0x20, 0x20, 0.0, 0.0, 0.0, 0.0);
            then_motion(c, t, 0x1000_1610, WAIT_MOVE, a);
        }
        0x1000_1610 => then_wait(c, t, 0x1000_1650, 0x1000_33d0),
        0x1000_1650 => then_wait(c, t, END, 0x1000_33f0),
        0x1000_1690 => c.end(t),
        0x1000_16a0 | 0x1000_1af0 => {
            let a = c.attacker();
            c.attach(t, a, 0x119);
            if f == 0x1000_16a0 {
                c.mode(t, 0x100);
            }
            bits(c, t + task::PLACE, [0x40a0_0000, 0, 0, 0]);
            bits(c, t + task::TURN, [0, 0, 0xc2b4_0000, 0]);
            if f == 0x1000_16a0 {
                scale(c, t, 0x3da3_d70a);
                c.par(t, 0, 0);
                then_count(c, t, 0x1000_17a0, 6);
            } else {
                scale(c, t, 0x3e19_999a);
                c.par(t, 0, 2);
                then_wait(c, t, END, WAIT_PAR);
            }
        }
        0x1000_17a0 => {
            c.reset_mode(t);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_17f0 | 0x1000_18f0 | 0x1000_19f0 => {
            let a = c.attacker();
            c.attach(t, a, 0x119);
            c.mode(t, 0x100);
            let z = match f {
                0x1000_17f0 => 0,
                0x1000_18f0 => 0x4000_0000,
                _ => 0xc000_0000,
            };
            bits(c, t + task::PLACE, [0x4000_0000, 0, z, 0]);
            bits(c, t + task::TURN, [0, 0x42b4_0000, 0x4120_0000, 0]);
            scale(c, t, 0x3e80_0000);
            c.par(t, 0, 1);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_1be0 => {
            let u = c.target(0);
            c.attach_point(t, u, 0);
            c.mode(t, 0x20);
            bits(c, t + task::PLACE, [0, 0xbfc0_0000, 0, 0]);
            scale(c, t, 0x3e19_999a);
            c.par(t, 0, 3);
            then_wait(c, t, END, WAIT_PAR);
        }
        0x1000_1cb0 => {
            let a = c.attacker();
            c.set_u32(N, 0);
            let p = c.element_place(c.target(0), 0);
            c.set_vec(P, p);
            let d = c.facing_axis(a);
            let v = normalize([d[0], -1.0, d[2], 0.0]);
            let v = [v[0] * 1.5, v[1] * 1.5, v[2] * 1.5, v[3] * 1.5];
            c.set_vec(V, v);
            let w = c.f32(A + 0xc);
            c.set_vec(A, [v[0] / -6.0, v[1] / -6.0, v[2] / -6.0, w]);
            c.go_to(t, 0x1000_1df0);
        }
        0x1000_1df0 => {
            let a = c.attacker();
            let ha = c.chr_handle(a);
            let u = c.target(0);
            let e = c.point_element(u, 6);
            c.set_mat(BASE, &IDENTITY);
            let n = c.u32(N) as i32;
            if n < 10 {
                if 4 < n {
                    add4(c, V, A);
                    add4(c, P, V);
                    fly(c, u, n as f32 * 0.05);
                }
            } else {
                if n == 10 {
                    c.set_motion(u, 0x49);
                    c.weapon_shown(u, 0);
                }
                let mut m1 = c.handle_matrix(ha, 0x119);
                for r in 0..3 {
                    for k in 0..3 {
                        m1[r * 4 + k] = (f64::from(m1[r * 4 + k]) * 100.0) as f32;
                    }
                }
                let h = c.heading(u);
                let y = c.wrap_turn(h + 1.570_796_4);
                let m2 = c.element_turn_local(u, e, [0.0, y, 0.0, 0.0]);
                let b = crate::chr::elements::mul(&m1, &m2);
                c.set_mat(BASE, &b);
                c.set_base_matrix_to(u, &b, SAVE);
            }
            c.set_u32(N, (n + 1) as u32);
            if 0 < data_word(c, t, 0) as i32 {
                if c.u32(STATUS) == 0 {
                    c.palette("Ch_ClutCreate, 92dd30 (24, 16, 0, 0) × (1.4, 1.2, 0.1, 1)");
                }
                c.set_visible(u, 2, 1);
                c.weapon_shown(u, 1);
                let p = c.element_place(u, 0);
                c.set_vec(P, p);
                let d = c.facing_axis(a);
                c.set_vec(V, [d[0] * -2.0, d[1] * -2.0 + 2.0, d[2] * -2.0 * 2.5, d[3] * -2.0]);
                c.set_vec(A, [0.0, 1.0, d[2] * -2.0 / -20.0, 0.0]);
                c.set_u32(N, 0);
                c.set_motion(u, 0x48);
                c.go_to(t, 0x1000_23b0);
            }
        }
        0x1000_23b0 => {
            let u = c.target(0);
            c.set_mat(BASE, &IDENTITY);
            add4(c, V, A);
            add4(c, P, V);
            let (v, p) = (c.vec(V), c.vec(P));
            if 0.0 <= v[1] && 0.0 <= p[1] {
                c.set_vec(V, [v[0] * 0.6, -(v[1] * 0.6), v[2] * 0.6, v[3] * 0.6]);
                let a = c.vec(A);
                c.set_vec(A, [a[0] * 0.8, a[1] * 0.8, a[2] * 0.8, a[3] * 0.8]);
                c.set_f32(P + 4, 0.0);
                if c.u32(N) == 0 {
                    c.hits(u, 2);
                }
                c.create(0x1000_1be0);
                let n = c.u32(N).wrapping_add(1);
                c.set_u32(N, n);
                if 2 < n as i32 {
                    c.set_u32(N, 0);
                    then_motion(c, t, 0x1000_2770, WAIT_MOTION, u);
                }
            }
            fly(c, u, 0.0);
        }
        0x1000_2770 => {
            let u = c.target(0);
            let at = c.vec(BASE + 0x30);
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_place(u as u8, at);
            }
            c.base_matrix_off(u);
            c.set_motion(u, 0x4a);
            c.set_next(t, 0x1000_27d0);
        }
        0x1000_27d0 => {
            let u = c.target(0);
            if c.u32(STATUS) == 0 {
                c.palette("92dd30 fading");
            }
            let n = c.u32(N).wrapping_add(1) as i32;
            c.set_u32(N, n as u32);
            if 10 < n {
                if c.u32(STATUS) == 0 {
                    c.palette("Ch_ClutDispose");
                }
                then_motion(c, t, 0x1000_2920, WAIT_MOTION, u);
            }
        }
        0x1000_2920 => {
            let u = c.target(0);
            c.end_motion_of(u);
            c.end(t);
        }
        _ => return false,
    }
    true
}
