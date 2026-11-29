//! The run functions of the rcef effect files ([`super::rcef`]), by file and address. Each file's thunks (a jump
//! through an API slot, [`super::rcef_layouts`]) go to the framework's own functions.

use super::rcef::{Ctx, Dll, normalize, slot_function, task, vu0_normalize};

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
/// ends); one part flying out on its element 0xeb (a random direction, 10..30 out), a count (DLL 10080194)
/// that brings the second part at 100 and fades part 1 from there; the part 1 hidden; the end once alone.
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
            let h = c.chr_handle(c.attacker());
            let mut n = c.u32(COUNT) as i32;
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
                n += 1;
            }
            if n == 100 {
                c.create(0x1000_14f0);
            }
            if n < 0x78 {
                let a = 1.0 - (n - 100) as f32 / 20.0;
                c.part_alpha(h, 1, a);
                n += 1;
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
