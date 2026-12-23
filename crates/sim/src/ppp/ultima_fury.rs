//! Ultima Fury (magic_0445, on the Ego toolkit): the dark and the sphere of Ultima ([`super::ultima`]) once, then a burst
//! for every hit, 85 frames apart, each of its own size and (but the first) somewhere else about the targets' middle;
//! each lands its hits 90 frames on. Decompile: work/decomp/magic0445.

use super::drain::random_one;
use super::ego::{Class, Ctx, EgoFile, node};
use super::ultima::{self, Others};

/// The script's task (the data itself), its job and the bursts' job.
const TASK: u32 = 0x100b_9750;
const JOB: u32 = 0x1000_6ed0;
const BURST_JOB: u32 = 0x1000_6b00;
mod task {
    pub const STATE: u32 = 0x18;
    pub const FRAMES: u32 = 0x1c;
    /// The frames to the next burst, the bursts left, the bursts begun.
    pub const WAIT: u32 = 0x20;
    pub const LEFT: u32 = 0x24;
    pub const BEGUN: u32 = 0x28;
    /// The bursts' tasks; the slots faded away and how many.
    pub const BURSTS: u32 = 0x30;
    pub const AWAY: u32 = 0x1290;
    pub const AWAY_COUNT: u32 = 0x12d0;
}
/// A burst's task: the part, the place, the scale, their matrix, the frames, the state, the sound.
mod burst {
    pub const SIZE: u32 = 0x310;
    pub const PART: u32 = 0x20;
    pub const PLACE: u32 = 0x120;
    pub const SCALE: u32 = 0x14c;
    pub const MATRIX: u32 = 0x178;
    pub const FRAMES: u32 = 0x2cc;
    pub const STATE: u32 = 0x2d0;
    pub const SOUND: u32 = 0x2d8;
}
/// The bursts at once (five; the task clears one more), and a free one's state.
const BURSTS: u32 = 5;
const FREE: u32 = 0xff;
/// The script's states.
mod state {
    pub const BEGIN: u32 = 0;
    pub const HITS: u32 = 10;
    pub const LAST: u32 = 60;
    pub const DARK: u32 = 70;
    pub const GATHER: u32 = 80;
    pub const END: u32 = 10000;
}

const TARGETS: u32 = 0x1033_ad80;
const MIDDLE: u32 = 0x1033_ab80;
const SCALE: u32 = 0x1033_abac;
const MATRIX: u32 = 0x1033_b5c0;
const COLOURS: u32 = 0x1033_b280;
const FLASH: u32 = 0x1033_b560;
const DARK_PART: u32 = 0x100b_9550;
const GATHER_PART: u32 = 0x100b_9650;
const SOUND: u32 = 0x1033_b4e0;
const GATHER_SOUND: u32 = 0x1033_b518;
const OTHERS: Others = Others { list: TASK + task::AWAY, count: TASK + task::AWAY_COUNT };

/// The file's globals, with the task its start adds.
pub fn file(row: EgoFile) -> EgoFile {
    EgoFile { task: TASK, job: JOB, ..row }
}

/// How many bursts come (0x48c on the first target).
fn hits(c: &Ctx, target: u8) -> i32 {
    let attacker = c.u32(c.eg.layout.file.attacker) as u8;
    c.h.api.as_deref().map_or(0, |api| api.damage_info(attacker, target)[0])
}

/// 10007890: the targets, the tag and roots, the file, the script's task; the camera told how long it takes.
pub fn start(c: &mut Ctx, id: u32) {
    let f = c.eg.layout.file;
    c.set_u32(f.id, id);
    c.targets_init(id);
    c.tag_init();
    c.root_init(f.roots[0], true);
    c.root_init(f.roots[1], false);
    c.file_init_for(2);
    c.task_add(TASK, JOB, TASK);
    c.set_u32(TASK + task::STATE, state::BEGIN);
    let frames = hits(c, c.u8(f.targets)) * 0x55 + 0xcf;
    if let Some(api) = c.h.api.as_deref_mut() {
        api.set_camera_buf(0, frames);
    }
    log::trace!("Ultima Fury: 0x8fc sets the ET machine's flag [11a006e] bit 1 (nothing ported reads it)");
}

/// The file's jobs: the script, or a burst.
pub fn job(c: &mut Ctx, job: u32, item: u32, d: u32) {
    if job == BURST_JOB { burst_job(c, item, d) } else { script(c, item, d) }
}

/// 10006ed0.
fn script(c: &mut Ctx, item: u32, d: u32) {
    let f = c.eg.layout.file;
    let attacker = c.u32(f.attacker) as u8;
    let next = |c: &mut Ctx| {
        let s = c.u32(d + task::STATE);
        c.set_u32(d + task::STATE, s + 1);
        c.set_u32(d + task::FRAMES, 0);
    };
    loop {
        let frames = c.u32(d + task::FRAMES) as i32;
        // The state it goes on with at once (none: over for this frame).
        let on = match c.u32(d + task::STATE) {
            state::BEGIN => {
                begin(c);
                Some(state::DARK)
            }
            state::DARK => {
                ultima::part(c, DARK_PART, f.parts_mat, 2);
                next(c);
                None
            }
            71 if frames > 9 => {
                ultima::darken(c, COLOURS);
                OTHERS.fade(c, TARGETS);
                next(c);
                None
            }
            72 => {
                if frames == 1 {
                    ultima::clears_depth(c, true);
                }
                (frames > 0x27).then(|| {
                    OTHERS.hide(c);
                    state::GATHER
                })
            }
            state::GATHER => {
                let small = f32::from_bits(0x3f0f_5c29);
                c.vec_init(SCALE, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, small]);
                c.std_mat_init(MATRIX, f.roots[0], f.parts_mat, MIDDLE, f.parts_angles, SCALE);
                ultima::part(c, GATHER_PART, MATRIX, 1);
                ultima::sound(c, GATHER_SOUND, MATRIX, f.parts_place, 1, 0);
                next(c);
                None
            }
            81 => (frames >= 0x7a).then_some(state::HITS),
            state::HITS => {
                let left = hits(c, c.u32(TARGETS + 0x1c + 0x50) as u8);
                c.set_u32(d + task::LEFT, left as u32);
                for k in 0..=BURSTS {
                    c.set_u32(d + task::BURSTS + k * burst::SIZE + burst::STATE, FREE);
                }
                c.set_u32(d + task::BEGUN, 0);
                c.set_u32(d + task::WAIT, 0);
                Some(state::HITS + 1)
            }
            11 => {
                hit(c, d, attacker);
                None
            }
            state::LAST => {
                next(c);
                None
            }
            61 => {
                if let Some(api) = c.h.api.as_deref_mut()
                    && api.motion_check(attacker) != 0
                {
                    api.end_motion(attacker, 0);
                    c.set_u32(d + task::STATE, 62);
                }
                None
            }
            62 if frames >= 0x69 => {
                OTHERS.show(c);
                next(c);
                None
            }
            63 => (frames > 0xe).then(|| {
                ultima::lighten(c, COLOURS);
                c.unlink(FLASH);
                ultima::clears_depth(c, false);
                state::END
            }),
            state::END => {
                c.item_remove(item);
                None
            }
            _ => None,
        };
        let Some(to) = on else { break };
        c.set_u32(d + task::STATE, to);
    }
    let frames = c.u32(d + task::FRAMES);
    c.set_u32(d + task::FRAMES, frames.wrapping_add(1));
}

/// The targets' characters, the point 10 over their middle and the first sound there, the colours, the flash.
fn begin(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let id = c.u32(f.id);
    c.tgts_init(TARGETS, f.roots[0], id, 0, 1);
    let from = c.vec(f.parts_place + node::VALUE);
    let mut over = super::energy_ray::targets_middle(c, from);
    over[1] -= 10.0;
    c.vec_init(MIDDLE, Class::Vec, f.roots[0], over);
    ultima::sound(c, SOUND, f.parts_mat, MIDDLE, 0, 6);
    c.colour_init(COLOURS, f.roots[1]);
    ultima::flash_init(c, FLASH);
}

/// The next burst, once its time has come and its place is free; with the last the attacker's closing motion.
fn hit(c: &mut Ctx, d: u32, attacker: u8) {
    let wait = c.u32(d + task::WAIT) as i32;
    c.set_u32(d + task::WAIT, (wait - 1) as u32);
    let left = c.u32(d + task::LEFT) as i32;
    let b = (d + task::BURSTS).wrapping_add(((left % BURSTS as i32) * burst::SIZE as i32) as u32);
    if wait >= 1 || c.u32(b + burst::STATE) != FREE {
        return;
    }
    ultima::flash_white(c, FLASH);
    let size = (random_one(c.h) - 0.99) * 0.4 + 0.8;
    let begun = c.u32(d + task::BEGUN);
    burst_start(c, b, size, begun == 0);
    c.set_u32(d + task::LEFT, (left - 1) as u32);
    c.set_u32(d + task::BEGUN, begun + 1);
    if left == 1 {
        if let Some(api) = c.h.api.as_deref_mut() {
            api.effect_motion(attacker, 0x72);
        }
        c.set_u32(d + task::STATE, state::LAST);
    } else {
        c.set_u32(d + task::WAIT, 0x55);
    }
}

/// 10006bf0: a burst at the middle, or up to 40 aside and 20 up or down of it.
fn burst_start(c: &mut Ctx, b: u32, size: f32, first: bool) {
    let f = c.eg.layout.file;
    c.task_add(b, BURST_JOB, b);
    let middle = c.vec(MIDDLE + node::VALUE);
    c.vec_init(b + burst::PLACE, Class::Vec, f.roots[0], middle);
    c.vec_init(b + burst::SCALE, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, size * 0.56]);
    let (matrix, place) = (b + burst::MATRIX, b + burst::PLACE);
    c.std_mat_init(matrix, f.roots[0], f.parts_mat, place, f.parts_angles, b + burst::SCALE);
    ultima::part(c, b + burst::PART, matrix, 0);
    ultima::sound(c, b + burst::SOUND, f.parts_mat, place, 2, 0);
    if !first {
        for (k, way) in [80.0, 40.0, 80.0].into_iter().enumerate() {
            let at = place + node::VALUE + 4 * k as u32;
            let to = ((random_one(c.h) - 0.99) * way - way * 0.5) + c.f32(at);
            c.set_f32(at, to);
        }
    }
    c.set_u32(b + burst::FRAMES, 0);
    c.set_u32(b + burst::STATE, 0);
}

/// 10006b00: a burst's hits on every target at 90 frames; its place free again once its part is over.
fn burst_job(c: &mut Ctx, item: u32, b: u32) {
    let frames = c.u32(b + burst::FRAMES);
    match c.u32(b + burst::STATE) {
        0 if frames as i32 > 0x59 => {
            let attacker = c.u32(c.eg.layout.file.attacker) as u8;
            for i in 0..c.u32(TARGETS + 0x4dc) {
                let target = c.u32(TARGETS + 0x1c + i * 0x98 + 0x50) as i32;
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(attacker, target, 0x20);
                }
            }
            c.set_u32(b + burst::STATE, 1);
        }
        1 if c.u32(b + burst::PART + 0xe8) & 4 != 0 => {
            for n in [burst::PLACE, burst::SCALE, burst::MATRIX, burst::SOUND] {
                c.unlink(b + n);
            }
            c.item_remove(item);
            c.set_u32(b + burst::STATE, FREE);
        }
        _ => {}
    }
    c.set_u32(b + burst::FRAMES, frames.wrapping_add(1));
}

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0445.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
        let e = Effect::load(445, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        assert_eq!(e.ego.as_ref().unwrap().layout.file.job, super::JOB);
    }
}
