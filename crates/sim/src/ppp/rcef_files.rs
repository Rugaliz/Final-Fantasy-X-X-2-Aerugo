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
        Dll::M0195 => m0195(c, f, t),
        Dll::M0300 => m0300(c, f, t),
        Dll::M0313 => m0313(c, f, t),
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
