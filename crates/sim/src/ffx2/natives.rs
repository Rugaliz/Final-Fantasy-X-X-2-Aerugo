//! FFX-2's natives: which of FFX's serve it, and its own.

use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::Value;

use super::same_natives::SAME_CODE;
use crate::field::{FieldState, worker_natives};

/// Natives read side by side with FFX's: a fifth sub-camera to a camera record, larger records and other stores apart,
/// they do the same (what single scenes add is in [`SCENE_RULES`]).
#[rustfmt::skip]
const READ_AS_SAME: [u16; 53] = [
    0x0000, 0x0001, 0x0002, 0x0007, 0x0011, 0x0015, 0x0018, 0x0042, 0x005D, 0x005E, 0x0060, 0x0095, 0x010B, 0x0134,
    0x4004, 0x4005, 0x4008, 0x4013, 0x401A,
    0x5001, 0x5003, 0x5008, 0x5010, 0x501B, 0x5021, 0x5033, 0x5040, 0x504E, 0x504F, 0x5061, 0x5065, 0x5066, 0x5068,
    0x6001, 0x6002, 0x6004, 0x6006, 0x6008, 0x6012, 0x6014, 0x6015, 0x6016, 0x601A, 0x6020, 0x6027, 0x6029, 0x602B,
    0x602D, 0x6030, 0x6032, 0x6034, 0x6035, 0x6038,
];
#[rustfmt::skip]
const READ_AS_SAME_CAMERA: [u16; 10] = [
    0x603A, 0x603B, 0x6046, 0x6047, 0x6048, 0x6049, 0x604A, 0x604B, 0x605A, 0x605B,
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
            0x21, 0xa7, 0xaa, 0xb7, 0xbb, 0xbc, 0xbd, 0xbf, 0xd5, 0xdd, 0xf6, 0x101, 0x10c, 0x113, 0x165, 0x1e4,
            0x1f5, 0x220,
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

/// Turn FFX's natives into FFX-2's: those without FFX-2's code behind them go, its own come in.
pub fn register(n: &mut Natives<FieldState>) {
    n.retain(|id| {
        SAME_CODE.binary_search(&id).is_ok() || READ_AS_SAME.contains(&id) || READ_AS_SAME_CAMERA.contains(&id)
    });
    // 0013(x, y, z): the worker placed; the remaster moves two placements (one on event 100, one by its numbers).
    n.register(
        0x0013,
        Native::result(|g, c| {
            let (z, y, x) = (c.stack.pop_float(), c.stack.pop_float(), c.stack.pop_float());
            let near = |a: f32, b: f32| (a - b).abs() < 0.001;
            if near(x, -250.430_31) && near(y, -67.308_85) && near(z, -122.111_11) || g.event_number == Some(100) {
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
            let (id, mode) = (c.stack.pop(), c.stack.pop_int());
            if mode & 0x1_0000 != 0 {
                c.stack.pop();
                log::error!("GAP: worker {}'s turn made by its body (mode {mode:#x}) does not start", c.worker);
                return Value::Int(0);
            }
            c.stack.push(Value::Int(mode));
            c.stack.push(id);
            worker_natives::turn_start(g, c, |speed, angle| {
                (f64::from(speed) / f64::from(angle) * f64::from(5.0f32 / 6.0)).abs() as f32
            })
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
