//! FFX-2's natives: which of FFX's serve it, and its own.

use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::{NativeCall, Value, WAIT_DONE};

use super::body::{self, Look};
use super::same_natives::SAME_CODE;
use crate::field::{FieldState, worker_natives};
use crate::workers::{BODY_TURN, math, rt};

/// Natives read side by side with FFX's: a fifth sub-camera to a camera record, larger records and other stores apart,
/// they do the same (what single scenes add is in [`SCENE_RULES`]).
#[rustfmt::skip]
const READ_AS_SAME: [u16; 74] = [
    0x0000, 0x0001, 0x0002, 0x0007, 0x0011, 0x0015, 0x0018, 0x0042, 0x005D, 0x005E, 0x0060, 0x0095, 0x010B, 0x0126,
    0x0134, 0x0148, 0x4004, 0x4005, 0x4008, 0x4013, 0x4015, 0x401A, 0x4034, 0x5001, 0x5003, 0x5008, 0x5010, 0x501B,
    0x501E, 0x5021, 0x5033, 0x5040, 0x504E, 0x504F, 0x5061, 0x5065, 0x5066, 0x5068, 0x6000, 0x6001, 0x6002, 0x6004,
    0x6006, 0x6008, 0x6012, 0x6014, 0x6015, 0x6016, 0x601A, 0x6020, 0x6027, 0x6028, 0x6029, 0x602B, 0x602D, 0x6030,
    0x6032, 0x6034, 0x6035, 0x6038, 0x603A, 0x603B, 0x6046, 0x6047, 0x6048, 0x6049, 0x604A, 0x604B, 0x605A, 0x605B,
    0x6062, 0x6063, 0x6083, 0x6084,
];

/// Where a scene's own rule applies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scene {
    /// Event numbers.
    Events(&'static [u16]),
    /// Map ids ([`crate::field::map_id`]).
    Maps(&'static [u32]),
}

/// What the remaster adds to a native in single scenes, none of it ported: each is reported as its event opens, when
/// the event's script calls the native.
pub const SCENE_RULES: &[(&[u16], Scene, &str)] = &[
    (&[0x0000], Scene::Events(&[0xbc]), "a wait of 31 or 46 frames sets a switch of the picture"),
    (&[0x0001, 0x0134], Scene::Events(&[0x160, 0x192, 0x193]), "a second model bound to some bodies"),
    (&[0x0015], Scene::Events(&[0xea, 0x18d]), "a move's target put elsewhere"),
    (&[0x005D, 0x005E], Scene::Events(&[0x16f]), "a switch with the player's control"),
    (&[0x0148], Scene::Events(&[0xb3]), "another actor watched in one place"),
    (&[0x0095], Scene::Events(&[0x58]), "two bodies kept facing one way"),
    (&[0x010B, 0x4004], Scene::Events(&[0xbb, 0xa9]), "the picture's switch at story 1200"),
    (&[0x4004], Scene::Events(&[0xaa]), "a colour laid over the fade"),
    (&[0x4005], Scene::Events(&[0x1ff]), "no fade over one frame"),
    (&[0x4008], Scene::Events(&[0x21, 0x11f]), "the colour filter's strength"),
    (&[0x4013], Scene::Maps(&[0xe87, 0x2009]), "another scale for the light's colour"),
    (&[0x5033], Scene::Events(&[0x1e4]), "one body's transparency left alone"),
    (&[0x504E, 0x504F], Scene::Events(&[0x153]), "a longer wait for a model's data"),
    (
        &[0x6002, 0x6020],
        Scene::Events(&[
            0x21, 0xa7, 0xaa, 0xb7, 0xbb, 0xbc, 0xbd, 0xbf, 0xd5, 0xdd, 0xf6, 0x101, 0x10c, 0x113, 0x165,
            0x1e4, 0x1f5, 0x220,
        ]),
        "camera places put elsewhere",
    ),
    (&[0x6002, 0x6020], Scene::Maps(&[0x3a6]), "camera places put elsewhere"),
    (
        &[0x6004],
        Scene::Events(&[0x2c, 0xf6, 0x16b, 0x177, 0x220, 0x260, 0x293]),
        "a camera move's target put elsewhere",
    ),
    (&[0x6006, 0x6008], Scene::Maps(&[0x125c]), "a camera path's angle"),
    (&[0x602B], Scene::Events(&[0x25]), "a switch of the picture"),
];

/// The rules of an event and its map whose native the event's script calls.
pub fn scene_rules(
    event: Option<u16>,
    map: u32,
    calls: impl Fn(u16) -> bool,
) -> impl Iterator<Item = (u16, &'static str)> {
    SCENE_RULES.iter().filter_map(move |(ids, scene, what)| {
        let here = match scene {
            Scene::Events(l) => event.is_some_and(|e| l.contains(&e)),
            Scene::Maps(l) => l.contains(&map),
        };
        let id = ids.iter().copied().find(|&i| calls(i))?;
        here.then_some((id, *what))
    })
}

/// The running worker's body looks at something.
fn look_at(g: &mut FieldState, c: &mut NativeCall<'_>, look: Look) -> Value {
    if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
        body::look_at(ch, look);
    }
    Value::Int(0)
}

/// Turn FFX's natives into FFX-2's: those without FFX-2's code behind them go, its own come in.
pub fn register(n: &mut Natives<FieldState>) {
    n.retain(|id| SAME_CODE.binary_search(&id).is_ok() || READ_AS_SAME.contains(&id));
    // 0013(x, y, z): the worker placed; the remaster moves two placements (one on event 100, one by its numbers).
    n.register(
        0x0013,
        Native::result(|g, c| {
            let (z, y, x) = (c.stack.pop_float(), c.stack.pop_float(), c.stack.pop_float());
            let near = |a: f32, b: f32| (a - b).abs() < 0.001;
            if near(x, -250.430_31) && near(y, -67.308_85) && near(z, -122.111_11)
                || g.event_number == Some(100)
            {
                log::error!("GAP: the place the remaster may give a body instead of {x}, {y}, {z}");
            }
            worker_natives::place_worker(g, &mut c.memory.global[0], c.worker, [x, y, z], false);
            Value::Int(0)
        }),
    );
    // 0019(mask, mode, id): bit 16 of the mode is a turn the body makes by itself towards 0272's heading.
    n.register(
        0x0019,
        Native::result(|g, c| {
            let (id, mode, mask) = (c.stack.pop_int(), c.stack.pop_int(), c.stack.pop_int());
            if mode as u32 & BODY_TURN != 0 {
                worker_natives::body_flag_400_off(g, c.worker);
                let w = worker_natives::wk(g, c);
                w.rot_start(mask as u32, mode as u32, id as u16);
                w.set_turn_word(w.cur_rot(), mode as u32);
                return Value::Int(0);
            }
            for v in [mask, mode, id] {
                c.stack.push(Value::Int(v));
            }
            worker_natives::turn_start(g, c, |speed, angle| {
                (f64::from(speed) / f64::from(angle) * f64::from(5.0f32 / 6.0)).abs() as f32
            })
        }),
    );
    // 0272(yaw): the target of a turn the body makes by itself: the body heads there and may turn at once (0019 holds
    // it until the turn starts); 0273(begun, frames): the times of a turn by them.
    n.register(
        0x0272,
        Native::result(|g, c| {
            let yaw = math::wrap(c.stack.pop_float());
            let w = worker_natives::wk(g, c);
            let r = w.cur_rot();
            if w.u32(crate::workers::CHR) != 0 {
                w.set_f32(r + rt::TARGET, yaw);
                w.set_f32(r + rt::DELTA, yaw);
                let speed = w.f32(r + rt::TOTAL);
                if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                    ch.set_f32(crate::chr::SPEED, speed);
                    ch.set_flag(crate::chr::AUTO_FACE, true);
                    ch.set_f32(crate::chr::HEADING, yaw);
                }
            }
            Value::Float(yaw)
        }),
    );
    n.register(
        0x0273,
        Native::result(|g, c| {
            let (frames, begun) = (c.stack.pop_float(), c.stack.pop_float());
            let w = worker_natives::wk(g, c);
            let r = w.rot_of(i32::from(c.level));
            w.set_f32(r + rt::TOTAL, if frames <= 0.0 { 1.0 } else { frames });
            w.set_f32(r + rt::T, begun);
            Value::Float(0.0)
        }),
    );
    // 507a(worker), 507b(x, y, z), 507c, 507d(yaw, pitch): the body looks at another, at a point, at the camera, along
    // angles; 5079(on): its look on or off.
    n.register(
        0x507A,
        Native::result(|g, c| {
            let i = c.stack.pop_int();
            let other = worker_natives::by_index(g, i);
            let there = g.chrs.get(other).and_then(Option::as_ref).map(|ch| ch.u16(0));
            let model = g.chrs.get(c.worker).and_then(Option::as_ref).map(|ch| ch.u16(0));
            let at_the_place = match g.event_number {
                Some(0x51 | 0xd8) => true,
                Some(0xfb) => model == Some(0x33),
                Some(0x2d) => model == Some(0xcb),
                _ => g.map_id == 0x211 && model == Some(0x212f) && there == Some(0x1a),
            };
            let look = if at_the_place {
                // In single scenes the place of the other's head as it is now.
                let place = g.chr_frames.get(other).and_then(Option::as_ref).map_or([0.0; 4], |f| {
                    let body = [f.world[12], f.world[13], f.world[14]];
                    crate::chr::elements::point(&f.points, body::HEAD_POINT, body)
                });
                Look::Point(place)
            } else {
                Look::Body(there.map_or(0, |_| other as u32 + 1))
            };
            look_at(g, c, look)
        }),
    );
    n.register(
        0x507B,
        Native::result(|g, c| {
            let (z, y, x) = (c.stack.pop_float(), c.stack.pop_float(), c.stack.pop_float());
            // (The fourth value the original copies is what its stack held.)
            look_at(g, c, Look::Point([x, y, z, 0.0]))
        }),
    );
    n.register(0x507C, Native::result(|g, c| look_at(g, c, Look::Camera)));
    n.register(
        0x507D,
        Native::result(|g, c| {
            let mut angle = || {
                let degrees = f64::from(c.stack.pop_float());
                crate::chr::wrap((degrees * f64::from(crate::chr::BODY_PI) / 180.0) as f32)
            };
            let (pitch, yaw) = (angle(), angle());
            look_at(g, c, Look::Angles(yaw, pitch))
        }),
    );
    n.register(
        0x5079,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            if let Some(ch) = g.chrs.get_mut(c.worker).and_then(Option::as_mut) {
                if on && !body::looks_at_something(ch) {
                    log::error!("GAP: worker {}'s look goes on with nothing set to look at", c.worker);
                }
                body::looks(ch, on);
            }
            Value::Int(0)
        }),
    );
    // 4011(light, x, y, z): the direction a light shines in.
    n.register(
        0x4011,
        Native::result(|g, c| {
            let (z, y, x) = (c.stack.pop_float(), c.stack.pop_float(), c.stack.pop_float());
            let light = usize::try_from(c.stack.pop_int()).ok().and_then(|i| g.lights.0.get_mut(i));
            if let Some(l) = light {
                l.dir = [x, y, z, 0.0];
            }
            Value::Int(0)
        }),
    );
    // 026c(character, item): the character's weapon models for an item (the kernel's), hung on the body.
    n.register(
        0x026C,
        Native::result(|_, c| {
            let (item, character) = (c.stack.pop_int(), c.stack.pop_int());
            log::error!("GAP: character {character}'s weapon {item:#x} does not come to the body");
            Value::Int(1)
        }),
    );
    // 0269(v): the save's word +0x128.
    n.register(
        0x0269,
        Native::result(|_, c| {
            let v = c.stack.pop_int() as u16;
            if let Some(b) = c.memory.global[0].get_mut(0x128..0x12a) {
                b.copy_from_slice(&v.to_le_bytes());
            }
            Value::Int(0)
        }),
    );
    register_messages(n);
    crate::field::voice::register_ffx2(n);
    // 400a(v): the motion blur at v / 128; a blur already on goes on with the frame it kept.
    n.register(
        0x400A,
        Native::result(|g, c| {
            let v = c.stack.pop_int() as i16;
            let screen = &mut g.globals.screen;
            let (was_on, starting) = (screen.motion_blur.is_some(), screen.motion_blur_start);
            screen.blur(v);
            if was_on {
                screen.motion_blur_start = starting;
            }
            Value::Int(0)
        }),
    );
}

/// The window a native names.
fn window(c: &mut NativeCall<'_>) -> usize {
    c.stack.pop_int().clamp(0, 7) as usize
}

/// The message windows' natives.
fn register_messages(n: &mut Natives<FieldState>) {
    // 0064(window, message): the text, and its choices and digits.
    n.register(
        0x0064,
        Native::result(|g, c| {
            let message = c.stack.pop_int();
            let win = &mut g.windows[window(c)];
            g.last_text = message;
            win.message = usize::try_from(message).ok();
            win.entry_counts = win.message.and_then(|m| g.messages.get(m)).map_or(0, |m| m.word);
            Value::Int(0)
        }),
    );
    // 0065(window, x, y, align).
    n.register(
        0x0065,
        Native::result(|g, c| {
            let (align, y, x) = (c.stack.pop_int(), c.stack.pop_int(), c.stack.pop_int());
            let win = &mut g.windows[window(c)];
            (win.x, win.y, win.align) = (x, y, align);
            Value::Int(0)
        }),
    );
    // 006a(window, mode): the window opens.
    n.register(
        0x006A,
        Native::result(|g, c| {
            let mode = c.stack.pop_int();
            let w = window(c);
            super::window::open(g, w, &c.memory.global[0], mode as u32);
            Value::Int(w as i32)
        }),
    );
    // 006b(window): it closes.
    n.register(
        0x006B,
        Native::result(|g, c| {
            let w = window(c);
            super::window::close(g, w);
            if g.event_number == Some(0x78) {
                log::error!("GAP: what closing a window counts for in event 0x78");
            }
            Value::Int(w as i32)
        }),
    );
    // 0256(window): its text leans.
    n.register(
        0x0256,
        Native::result(|g, c| {
            let w = window(c);
            g.windows[w].extra_text_flags = 0x1000;
            Value::Int(w as i32)
        }),
    );
    // 008f(window): not shown, or shown with its text all shown.
    n.register(
        0x008F,
        Native::result(|g, c| {
            let win = &g.windows[window(c)];
            Value::Int(i32::from(win.atel_state != 1 && (win.atel_state != 2 || win.text_state() == 3)))
        }),
    );
    // 007d(window): the answer picked. 013b, 013c(window, message, first, cancel, x, y, align): the window asks in one
    // call (013c with a size of its own).
    n.register(0x007D, choice_native());
    n.register(0x013B, Native { init: Some(|g, c| ask(g, c, 0)), ..choice_native() });
    n.register(0x013C, Native { init: Some(|g, c| ask(g, c, 8)), ..choice_native() });
    // 009e(window, slot, type, value): what a place left open in the window's text shows; 009f its value and 00a0 its
    // type alone.
    n.register(
        0x009E,
        Native::result(|g, c| {
            let (value, kind) = (c.stack.pop_int(), c.stack.pop_int());
            place_value(g, c, Some(kind), Some(value))
        }),
    );
    n.register(
        0x009F,
        Native::result(|g, c| {
            let value = c.stack.pop_int();
            place_value(g, c, None, Some(value))
        }),
    );
    n.register(
        0x00A0,
        Native::result(|g, c| {
            let kind = c.stack.pop_int();
            place_value(g, c, Some(kind), None)
        }),
    );
    // 025b(window, worker, align, way, distance): the place of a window that is its speaker's balloon.
    n.register(
        0x025B,
        Native::result(|g, c| {
            let (far, way, align) = (c.stack.pop_int(), c.stack.pop_int(), c.stack.pop_int());
            let speaker = c.stack.pop_int();
            let win = &mut g.windows[window(c)];
            (win.x, win.y, win.align, win.speaker) = (way, far, align, speaker);
            Value::Int(0)
        }),
    );
    // 0084(window, flag), 007c(window): the player has read it and it closes; with the flag the wait goes on until it
    // has closed.
    n.register(
        0x0084,
        Native {
            init: Some(|g, c| {
                let flag = c.stack.pop_int();
                let w = window(c);
                message_wait(g, c, w, flag);
            }),
            wait: Some(message_waits),
            result: Some(message_read),
        },
    );
    n.register(
        0x007C,
        Native {
            init: Some(|g, c| {
                let w = window(c);
                message_wait(g, c, w, 0);
            }),
            wait: Some(message_waits),
            result: Some(message_read),
        },
    );
}

/// The slots a window's text has for values.
const SLOTS: usize = 32;

fn place_value(g: &mut FieldState, c: &mut NativeCall<'_>, kind: Option<i32>, value: Option<i32>) -> Value {
    let (slot, w) = (c.stack.pop_int(), c.stack.pop_int());
    let win = usize::try_from(w).ok().and_then(|w| g.windows.get_mut(w));
    match (win, usize::try_from(slot)) {
        (Some(win), Ok(slot)) if slot < SLOTS => {
            if win.values.len() < SLOTS {
                win.values.resize(SLOTS, (0xff, -1));
            }
            let place = &mut win.values[slot];
            (place.0, place.1) = (kind.map_or(place.0, |k| k as u8), value.unwrap_or(place.1));
        }
        _ => log::error!("GAP: a value for slot {slot} of window {w}, which is past the windows' own"),
    }
    Value::Int(w)
}

fn message_wait(g: &mut FieldState, c: &mut NativeCall<'_>, w: usize, flag: i32) {
    (c.scratch[0], c.scratch[1]) = (w as i32, flag);
    g.windows[w].mode |= 0x10;
}

fn message_waits(g: &mut FieldState, c: &mut NativeCall<'_>) -> u32 {
    use crate::workers::state::ADVANCE_PRESSED;
    let w = c.scratch[0] as usize;
    match g.windows[w].atel_state {
        0 | 4 => WAIT_DONE,
        3 if c.scratch[1] == 0 => WAIT_DONE,
        2 if g.windows[w].text_state() == 3 && g.workers.sys.state & ADVANCE_PRESSED != 0 => {
            super::window::close(g, w);
            g.workers.sys.state &= !ADVANCE_PRESSED;
            0
        }
        _ => 0,
    }
}

/// The choice's wait and what comes of it: the answer picked, −1 when the window closed without one.
fn choice_native() -> Native<FieldState> {
    Native {
        init: Some(|g, c| {
            let w = window(c);
            choice_starts(g, c, w);
        }),
        wait: Some(|g, c| {
            let w = c.scratch[0] as usize;
            match g.windows[w].atel_state {
                0 | 3 | 4 => {
                    c.scratch[1] = -1;
                    WAIT_DONE
                }
                2 if g.windows[w].text_state() == 3 => match g.ffx2_windows.records[w].choice.picked {
                    Some(answer) => {
                        c.scratch[1] = i32::from(answer);
                        WAIT_DONE
                    }
                    None => 0,
                },
                _ => 0,
            }
        }),
        result: Some(|g, c| {
            super::window::close(g, c.scratch[0] as usize);
            if g.event_number == Some(0x78) {
                log::error!("GAP: what a choice counts for in event 0x78");
            }
            Value::Int(c.scratch[1])
        }),
    }
}

fn choice_starts(g: &mut FieldState, c: &mut NativeCall<'_>, w: usize) {
    (c.scratch[0], c.scratch[1]) = (w as i32, -1);
    g.windows[w].mode |= 0x20;
}

/// A window given its place, its message and the answers it starts at and goes to on cancel, opened to ask.
fn ask(g: &mut FieldState, c: &mut NativeCall<'_>, mode: u32) {
    let (align, y, x) = (c.stack.pop_int(), c.stack.pop_int(), c.stack.pop_int());
    let (cancel, first, message) = (c.stack.pop_int(), c.stack.pop_int(), c.stack.pop_int());
    let w = window(c);
    let win = &mut g.windows[w];
    g.last_text = message;
    (win.x, win.y, win.align, win.style, win.flags) = (x, y, align, Some(0), 0);
    win.message = usize::try_from(message).ok();
    win.entry_counts = win.message.and_then(|m| g.messages.get(m)).map_or(0, |m| m.word);
    (win.first_choice, win.cancel_choice) = (first as u8, cancel as u8);
    super::window::open(g, w, &c.memory.global[0], mode | 2);
    choice_starts(g, c, w);
}

fn message_read(g: &mut FieldState, c: &mut NativeCall<'_>) -> Value {
    super::window::close(g, c.scratch[0] as usize);
    Value::Int(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_compared_natives_serve_ffx2() {
        assert!(SAME_CODE.windows(2).all(|w| w[0] < w[1]) && READ_AS_SAME.windows(2).all(|w| w[0] < w[1]));
        assert!(READ_AS_SAME.iter().all(|id| SAME_CODE.binary_search(id).is_err()));
        let mut n = Natives::new(aerugo_formats::Game::Ffx2);
        crate::field::register(&mut n);
        let lacking: Vec<_> = READ_AS_SAME.iter().filter(|&&id| !n.implemented(id)).collect();
        assert!(lacking.is_empty(), "read as FFX's but FFX has none: {lacking:04x?}");
        register(&mut n);
        // A plain wait is FFX's (0000), a choice's is FFX-2's own (007d), one nobody compared is missing (004d).
        assert!(n.implemented(0x0000) && n.implemented(0x007D) && !n.implemented(0x004D));
    }

    #[test]
    fn scene_rules_are_told_for_the_scripts_that_meet_them() {
        let told =
            |event, map, called: &[u16]| scene_rules(Some(event), map, |id| called.contains(&id)).count();
        assert_eq!(told(0xb9, 0, &[0x6002, 0x4013]), 0);
        assert_eq!(told(0x21, 0, &[0x6020]), 1);
        assert_eq!(told(0x21, 0, &[0x0000]), 0);
        assert_eq!(told(1, 0x2009, &[0x4013]), 1);
    }
}
