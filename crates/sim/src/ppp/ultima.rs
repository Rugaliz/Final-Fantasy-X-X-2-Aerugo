//! Ultima (magic_0106, on the Ego toolkit): the scene goes dark and everyone in the battle but the targets fades away,
//! those shown over the dark; the sphere gathers over the targets' middle and bursts with a white flash; the hits, the others
//! back, the scene's colours back. Decompile: work/decomp/magic0106.

use super::ego::{Class, Ctx, EgoFile, mat, node};
use super::energy_ray::COLOUR_ENDS;

/// The task (the data itself) and its job.
const TASK: u32 = 0x1034_5aa0;
const JOB: u32 = 0x1000_6c30;
mod task {
    pub const STATE: u32 = 0x18;
    /// The frames of the state.
    pub const FRAMES: u32 = 0x2c;
    /// The slots faded away (two bytes each), how many.
    pub const AWAY: u32 = 0x30;
    pub const AWAY_COUNT: u32 = 0x70;
    /// Whether the characters are drawn apart from the scene.
    pub const APART: u32 = 0x74;
}
/// The script's states.
mod state {
    pub const BEGIN: u32 = 0;
    pub const GATHER: u32 = 20;
    pub const BURST: u32 = 30;
    pub const DARK: u32 = 40;
    pub const BACK: u32 = 50;
    pub const END: u32 = 10000;
}

/// The targets' characters; their middle, the point 10 over it with its scale and matrix; the scene's colours; the flash.
const TARGETS: u32 = 0x1034_5c20;
const MIDDLE: u32 = 0x1034_5960;
const SCALE: u32 = 0x1034_598c;
const OVER: u32 = 0x1034_59c0;
const OVER_MAT: u32 = 0x1034_64c0;
const COLOURS: u32 = 0x1034_6120;
const FLASH: u32 = 0x1034_6460;
/// The parts: what the dark begins with (record 2), the gathering (1), the burst (0).
const DARK_PART: u32 = 0x100c_5510;
const GATHER_PART: u32 = 0x100c_5610;
const BURST_PART: u32 = 0x100c_5710;
/// The sounds: the first at the middle, the gathering's, the burst's two.
const SOUND: u32 = 0x1034_6380;
const GATHER_SOUND: u32 = 0x1034_63b8;
const BURST_SOUNDS: [u32; 2] = [0x1034_63f0, 0x1034_6428];

/// The colours' step a frame, and the flash's.
const STEP: f32 = 0.05;

/// The file's globals, with the task its start adds.
pub fn file(row: EgoFile) -> EgoFile {
    EgoFile { task: TASK, job: JOB, ..row }
}

/// 10007560: the targets, the tag and roots, the file, the script's task.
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
    log::trace!("Ultima: 0x8fc sets the ET machine's flag [11a006e] bit 1 (nothing ported reads it)");
}

pub(super) fn part(c: &mut Ctx, n: u32, matrix: u32, record: u32) {
    let (root, group, env) = (c.eg.layout.file.roots[1], c.eg.group, c.eg.layout.file.env);
    c.part_init(n, root, matrix, group, env, record);
}

/// A sound of the file, started at once (`flags` past the start: 2 without a place).
pub(super) fn sound(c: &mut Ctx, n: u32, matrix: u32, place: u32, index: u32, flags: u32) {
    let f = c.eg.layout.file;
    c.se_init(n, f.roots[0], matrix, place, f.oef2, index);
    let now = c.u32(n + 0x2c) | 1 | flags;
    c.set_u32(n + 0x2c, now);
    c.set_u32(n + 0x30, 0);
}

/// Everyone but the targets, faded away and back: the list of their slots (two bytes each) and how many.
#[derive(Clone, Copy)]
pub(super) struct Others {
    pub list: u32,
    pub count: u32,
}

const OTHERS: Others = Others { list: TASK + task::AWAY, count: TASK + task::AWAY_COUNT };

impl Others {
    fn slots(self, c: &Ctx) -> Vec<u8> {
        (0..u32::from(c.u16(self.count))).map(|k| c.u16(self.list + 2 * k) as u8).collect()
    }

    /// Everyone in the battle but `targets` fades away over 15 frames.
    pub fn fade(self, c: &mut Ctx, targets: u32) {
        let count = c.u32(targets + 0x4dc);
        let targets: Vec<u32> = (0..count).map(|i| c.u32(targets + 0x1c + i * 0x98 + 0x50)).collect();
        let all = c.h.api.as_deref().map_or(Vec::new(), |x| x.battle_list(0x10));
        let mut n = 0u16;
        for slot in all.into_iter().filter(|&s| !targets.contains(&u32::from(s))) {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.shade(slot, 0, 0xf);
            }
            c.set_u16(self.list + 2 * u32::from(n), u16::from(slot));
            n += 1;
        }
        c.set_u16(self.count, n);
    }

    /// Faded: not drawn any more.
    pub fn hide(self, c: &mut Ctx) {
        for slot in self.slots(c) {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_visible(slot, 2, 0);
            }
        }
    }

    /// Drawn again, back over 15 frames.
    pub fn show(self, c: &mut Ctx) {
        for slot in self.slots(c) {
            if let Some(api) = c.h.api.as_deref_mut() {
                api.set_visible(slot, 2, 1);
                api.shade(slot, 1.0f32.to_bits() as i32, 0xf);
            }
        }
    }
}

/// The scene's colours sent to black, `STEP` of the way a frame.
pub(super) fn darken(c: &mut Ctx, colours: u32) {
    for at in COLOUR_ENDS {
        c.set_f32(colours + at, 0.0);
    }
    c.colour_ramp(colours, STEP);
}

/// The scene's colours back, their node gone then.
pub(super) fn lighten(c: &mut Ctx, colours: u32) {
    for at in COLOUR_ENDS {
        c.set_f32(colours + at, 1.0);
    }
    c.colour_ramp_end(colours, STEP, 1.0);
}

/// 10006c30: the script.
pub fn job(c: &mut Ctx, item: u32, d: u32) {
    let f = c.eg.layout.file;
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
                c.set_u32(d + task::APART, 0);
                Some(state::DARK)
            }
            state::DARK => {
                part(c, DARK_PART, f.parts_mat, 2);
                next(c);
                None
            }
            41 if frames > 9 => {
                darken(c, COLOURS);
                OTHERS.fade(c, TARGETS);
                next(c);
                c.set_u32(d + task::APART, 1);
                None
            }
            42 => {
                if frames == 1 {
                    clears_depth(c, true);
                }
                (frames >= 0x28).then(|| {
                    OTHERS.hide(c);
                    state::GATHER
                })
            }
            state::GATHER => {
                gather(c);
                next(c);
                None
            }
            21 => (frames >= 0x7a).then_some(state::BURST),
            state::BURST => {
                for (n, index) in BURST_SOUNDS.into_iter().zip([1, 3]) {
                    sound(c, n, OVER_MAT, f.parts_place, index, 0);
                }
                part(c, BURST_PART, OVER_MAT, 0);
                flash_white(c, FLASH);
                let ends = c.u16(FLASH + flash::ENDS) | 1;
                c.set_u16(FLASH + flash::ENDS, ends);
                next(c);
                None
            }
            31 => (frames >= 0x5a).then(|| {
                let attacker = c.u32(f.attacker) as u8;
                if let Some(api) = c.h.api.as_deref_mut() {
                    api.set_damage_all(attacker, -5, 0);
                }
                state::BACK
            }),
            state::BACK => {
                next(c);
                None
            }
            51 if frames > 0xe => {
                OTHERS.show(c);
                next(c);
                None
            }
            52 => (frames >= 0xf).then(|| {
                lighten(c, COLOURS);
                c.set_u32(d + task::APART, 0);
                clears_depth(c, false);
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
    if c.u32(d + task::APART) != 0
        && let Some(m) = c.h.et.as_deref_mut()
    {
        m.characters_apart(true);
    }
    let frames = c.u32(d + task::FRAMES);
    c.set_u32(d + task::FRAMES, frames.wrapping_add(1));
}

pub(super) fn clears_depth(c: &mut Ctx, on: bool) {
    if let Some(m) = c.h.et.as_deref_mut() {
        m.clears_depth = on;
    }
}

/// The targets' characters and middle, the first sound there, the colours, the flash (not on yet).
fn begin(c: &mut Ctx) {
    let f = c.eg.layout.file;
    let id = c.u32(f.id);
    c.tgts_init(TARGETS, f.roots[0], id, 0, 1);
    let from = c.vec(f.parts_place + node::VALUE);
    let middle = super::energy_ray::targets_middle(c, from);
    c.vec_init(MIDDLE, Class::Vec, f.roots[0], middle);
    sound(c, SOUND, f.parts_mat, MIDDLE, 0, 6);
    c.colour_init(COLOURS, f.roots[1]);
    flash_init(c, FLASH);
}

/// 10006a90: a flash, not on yet.
pub(super) fn flash_init(c: &mut Ctx, n: u32) {
    let root = c.eg.layout.file.roots[1];
    c.node_init(n, Class::Flash, root);
    for at in [flash::ALONG, flash::STEP] {
        c.set_f32(n + at, 0.0);
    }
    c.set_u32(n + flash::COUNT, 0);
    c.set_u16(n + flash::ENDS, 0);
    c.set_u16(n + flash::BLEND, 0x48);
}

/// The sphere gathers, 10 over the targets' middle.
fn gather(c: &mut Ctx) {
    let f = c.eg.layout.file;
    c.node_init(OVER, Class::OfsVec, f.roots[0]);
    c.set_u32(OVER + 0x38, MIDDLE);
    c.set_f32(OVER + 0x28, 1.0);
    for (k, v) in [0.0, -10.0, 0.0].into_iter().enumerate() {
        c.set_f32(OVER + 0x2c + 4 * k as u32, v);
    }
    c.vec_init(SCALE, Class::Vec, f.roots[0], [1.0, 1.0, 1.0, f32::from_bits(0x3f0f_5c29)]);
    c.std_mat_init(OVER_MAT, f.roots[0], f.parts_mat, OVER, f.parts_angles, SCALE);
    debug_assert_eq!(c.u32(OVER_MAT + mat::PARENT), f.parts_mat);
    part(c, GATHER_PART, OVER_MAT, 1);
    sound(c, GATHER_SOUND, OVER_MAT, f.parts_place, 2, 0);
}

/// EgoFlash: a screen fade from one colour to another (0 to 255, the alpha to 128).
pub(super) mod flash {
    pub const NOW: u32 = 0x1c;
    pub const TO: u32 = 0x2c;
    pub const WAY: u32 = 0x3c;
    pub const ALONG: u32 = 0x4c;
    pub const STEP: u32 = 0x50;
    /// The runs left; whether it goes away after them; its blend.
    pub const COUNT: u32 = 0x54;
    pub const ENDS: u32 = 0x58;
    pub const BLEND: u32 = 0x5a;
}

/// 10006be0: the flash from white runs once, `STEP` of its way a frame.
pub(super) fn flash_white(c: &mut Ctx, n: u32) {
    let (from, to) = ([255.0, 255.0, 255.0, 128.0], [0.0, 0.0, 0.0, 128.0]);
    c.set_vec(n + flash::NOW, from);
    c.set_vec(n + flash::TO, to);
    c.set_vec(n + flash::WAY, std::array::from_fn(|k| to[k] - from[k]));
    c.set_u32(n + flash::COUNT, 1);
    c.set_f32(n + flash::STEP, STEP);
    c.set_f32(n + flash::ALONG, 0.0);
}

/// EgoFlash's run (100034c0). In 0445 it draws through 0x3f0, which does nothing in the remaster.
pub fn flash_run(c: &mut Ctx, n: u32) {
    let count = c.u32(n + flash::COUNT);
    if count == 0 {
        if c.u16(n + flash::ENDS) & 1 != 0 {
            c.unlink(n);
        }
        return;
    }
    let step = c.f32(n + flash::STEP);
    let (now, way) = (c.vec(n + flash::NOW), c.vec(n + flash::WAY));
    let now: [f32; 4] = std::array::from_fn(|k| way[k] * step + now[k]);
    c.set_vec(n + flash::NOW, now);
    let along = step + c.f32(n + flash::ALONG);
    c.set_f32(n + flash::ALONG, along);
    let blend = super::programs::blend_state(c.u16(n + flash::BLEND) as u8);
    let shown = [now[0] / 255.0, now[1] / 255.0, now[2] / 255.0, now[3] * 0.007_812_5];
    match c.h.et.as_deref_mut() {
        _ if c.e.magic == 445 => {}
        Some(m) => m.screen_fade(shown, blend),
        None => c.gap("0xe4c: a screen fade without the engine's ET machine"),
    }
    if 0.999 <= along {
        // (Back where it began, for the next run.)
        let to = c.vec(n + flash::TO);
        c.set_vec(n + flash::NOW, std::array::from_fn(|k| to[k] - way[k]));
        c.set_u32(n + flash::COUNT, count - 1);
        c.set_f32(n + flash::ALONG, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::driver::Effect;

    #[test]
    fn the_file_loads() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0106.dll")).unwrap();
        let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
        let e = Effect::load(106, &dll).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        assert_eq!(e.ego.as_ref().unwrap().layout.file.job, super::JOB);
    }
}
