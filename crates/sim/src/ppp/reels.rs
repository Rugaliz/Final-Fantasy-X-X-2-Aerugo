//! Wakka's reels (magic_0565; 0644 in the special variant, an underwater battle's): the overdrive toolkit's
//! timeline runs the reel game (script 0x1000eb1c: the window, the reels spun and stopped by the circle or the time limit, the stopped
//! symbols handed to MsSetReelResult), then one script per result (table 0x1000e108 by the result's kind) for
//! its attack. The battle's side is battle::reels; the reel window's scenes and timer battle::limit_windows.
//! The block's values (DAT 10323990 +): the actor's place (+0x2f80) and facing (+0xebf0), the results (+0xebf4,
//! 0x28 each: kind, hits, the targets' indices from +8), their count (+0xec98) and the next (+0xec9c), the
//! timeline's state (+0xeca0) and the end (+0xeca4). Trace: work/decomp/magic0565/port-notes.md.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::overdrives::OverdriveState;
use super::timeline::{Script, ScriptState};
use crate::chr::elements::Mat;

/// A reel effect file's addresses: the remaster plays the reel commands by the language variant (887d00: 0 / 2
/// magic_0697, 3 0693, 4 0691, 5 0695, else the command's own 0565; the special variant one more), one build
/// whose tables sit apart in each (generated from each file's code: reel_files.rs). The reel game's script, the
/// result scripts by kind (1..0x12), the reel sets by kind and their strips (three per set: count, symbols),
/// the stop's bounce (by the frames left), the OEF2 of the reels' textures and sounds, the toolkit's OEF2,
/// program table and work, the result attacks' part tables (see [`ThrowSet::tables`]), the symbols' textures
/// and corners (0xc each), the hit parts and scales by the weapon's model (indexed from model 0), the catch
/// motion list.
///
/// The special variant (an underwater battle's: 0644, and one after each language variant) is another build of the
/// same source with a few things changed (`second`): the ball that sinks slowly away, its sparks, the three 10s'
/// places, some parts' records. Its functions matched to 0565's and every difference: re/spec/wakka-reels.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReelFile {
    pub second: bool,
    pub oef2: u32,
    pub table: u32,
    pub work: u32,
    pub main_script: u32,
    pub result_scripts: u32,
    pub sets: u32,
    pub bounce: u32,
    pub reel_oef2: u32,
    pub glow_parts: u32,
    pub flash_parts: u32,
    pub ball_parts: u32,
    pub ball_scales: u32,
    pub hit_parts: u32,
    pub hit_sounds: u32,
    pub status_glow_parts: u32,
    pub status_ball_parts: u32,
    pub status_ball_scales: u32,
    pub status_hit_parts: u32,
    pub status_hit_scales: u32,
    pub status_hit_sounds: u32,
    pub symbols: u32,
    pub weapon_hit_parts: u32,
    pub weapon_hit_scales: u32,
    pub catch_motions: u32,
    pub strips: [u32; 4],
}

/// The file's addresses, when it is a reel effect.
pub fn reel_file(magic: u32) -> Option<&'static ReelFile> {
    super::reel_files::REEL_FILES.iter().find(|(m, _)| *m == magic).map(|(_, f)| f)
}

/// The reels' time limit (seconds) and the timer's place.
const LIMIT: f32 = 20.0;
const TIMER_PLACE: (i16, i16) = (0x138, 0x81);
/// The circle in the pad word.
const CIRCLE: u16 = 0x20;

/// One reel (7 words): its strip ({count, symbols}), place (16.16: the symbol is the high half), speed, frame
/// counter, stop place, its blink step (+0x14, the draw's) and state (0 stopped, 1 speeding up, 2 spinning, 3
/// stopping, 4 bouncing).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reel {
    pub strip: u32,
    pub place: i32,
    pub speed: i32,
    pub counter: i32,
    pub stop: i32,
    pub blink: i32,
    pub state: i32,
}

/// A group of three reels (0x78 at 1014cf28): its top speed, x and y on the screen (512 × 416), counter, the
/// reel to stop next, state (0 sliding in … 4 done), the plate's fade, won, shown.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReelGroup {
    pub reels: [Reel; 3],
    pub top: i32,
    pub x: i32,
    pub y: i32,
    pub counter: i32,
    pub turn: i32,
    pub state: i32,
    pub plate: i32,
    pub won: bool,
    pub shown: bool,
}

/// A result to play (+0xebf4): its kind (MsSetReelResult's result), hits and targets (indices in the effect's
/// target list, −1 the actor).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResultEntry {
    pub kind: u8,
    pub hits: u8,
    pub targets: Vec<i8>,
}

/// The reel game's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReelGame {
    /// The window's frame count ([1014ced8]), state ([1014d18c]), the pause set ([1014cee4]), the reel window
    /// drawn ([10332648]), the dim task ([10332644]).
    pub window_count: i32,
    pub window_state: i32,
    pub paused: bool,
    pub drawing: bool,
    pub dim: bool,
    /// The groups' sets ([1014d108]), the groups, the current one ([1014d118]), the game's state ([1014d120]),
    /// the reels' task ([1033264c]).
    pub sets: Vec<i32>,
    pub groups: Vec<ReelGroup>,
    pub current: usize,
    pub game_state: i32,
    pub reel_task: bool,
    /// The pad's buttons newly down this frame ([10337a78]).
    pub pad: u16,
    /// The timeline's chain (+0xeca0), the results, the next, the end.
    pub chain: i32,
    pub results: Vec<ResultEntry>,
    pub next: usize,
    pub playing: Option<usize>,
    pub done: bool,
    /// The actor's place and facing (+0x2f80, +0xebf0).
    pub place: [f32; 4],
    pub facing: f32,
    /// The ball attacks' (kinds 1–8) state: the variant (the script's register 0: +0x5c04), the part at the
    /// weapon (+0x5bfc), the trail's frames (+0x5c00), the ribbon's frames after it (+0x5bd8), the trail's last
    /// place (+0x30a0), the throws (0x520 blocks from +0x30b0), how many were thrown and have landed (+0x5c08,
    /// +0x5c0c) and all landed (+0x5c10).
    pub variant: u32,
    pub weapon_part: Option<usize>,
    pub trail_left: i32,
    pub ribbon_left: i32,
    pub ribbon: Ribbon,
    pub trail_place: [f32; 4],
    pub throws: Vec<Throw>,
    pub thrown: usize,
    pub landed: usize,
    pub all_landed: bool,
    /// The hits storms' (kinds 0x10 / 0x11) state: whether the balls come from the weapon (0x10: +0xd748; else
    /// from above the actor), the frames to the next ball (+0xd740), the next (+0xd744), how many (+0xd74c),
    /// how many are done (+0xd750); the part at the actor (0x11's part 13).
    pub from_weapon: bool,
    pub hit_delay: i32,
    pub hit_next: usize,
    pub hit_count: usize,
    pub hit_done: usize,
    pub aura_part: Option<usize>,
    /// The alpha of the frame's last ball copy yet (10339920 + its number · 4).
    pub copy_alpha: f32,
}

/// A throw of the ball at one hit's target (a 0x520 block): its start (the weapon's element 0: +0x260) and end
/// (the target's point 0x10: +0x270), its pitch and turn (+0x280 / +0x284), its frames left and all (+0x50c /
/// +0x510; distance / 6), the ribbon's frames after it lands (variant 0: +0x4e8), the target (its index in the
/// target list, −1 the actor: +0x514), the throw's number (+0x518) and its part (the block's first).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Throw {
    pub start: [f32; 4],
    pub end: [f32; 4],
    pub turn: [f32; 2],
    pub left: i32,
    pub frames: i32,
    pub ribbon_left: i32,
    pub ribbon: Ribbon,
    pub target: i8,
    pub number: usize,
    pub part: Option<usize>,
    pub set: ThrowSet,
    /// The hits storms' ball after it lands: its stage, its velocity (+0x2a0, its w the speed), the way it left
    /// (+0x2b0), its spins (+0x290..), its speed then (+0x27c).
    pub stage: ThrowStage,
    pub velocity: [f32; 4],
    pub away: [f32; 4],
    pub spin: [f32; 3],
    pub speed: f32,
}

/// A ribbon of sprites behind the ball (10006e10's record: the shape its sprites draw and the frame it plays
/// (+0, +4, +8, +0xa), the last 32 places (+0xc), the colours from the head to the tail (+0x20c, +0x210), the
/// widths (+0x214, +0x218), the step along the places (+0x21c), the turns' seed (+0x220), the newest place
/// (+0x224), which places are set (+0x22c); its sprite count (+0x228) is the owner's `ribbon_left`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ribbon {
    pub shape: u32,
    pub animating: bool,
    pub frame: i16,
    pub frame_time: i16,
    pub places: [[f32; 4]; 32],
    pub colour_from: [u8; 4],
    pub colour_to: [u8; 4],
    pub width_from: f32,
    pub width_to: f32,
    pub spacing: f32,
    pub seed: u32,
    pub head: usize,
    pub placed: [bool; 32],
}

/// How a ribbon is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RibbonStyle {
    /// A sprite's size at width 1; what makes its seed an angle (half turns, then radians).
    pub unit: f32,
    pub turns: [f32; 2],
    /// Through the screen matrix too, and with a work matrix 3 nearer.
    pub screen: bool,
    pub nearer: bool,
    /// Every sprite a render entry of its own (else they share the shape's).
    pub keyed: bool,
    /// The picture bent about each sprite, this much wider than it.
    pub bends: Option<f32>,
}

/// A hits storm's ball: in flight (10005470), bouncing away (10004f00, 0x11's) or back to the actor (10005220,
/// 0x10's).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThrowStage {
    #[default]
    Flight,
    Bounce,
    Return,
}

/// Which results' throws: the element symbols' (kinds 1–8, variants 0–3: 100040d0 / 10003e40, blocks from
/// +0x30b0) or the status symbols' (kinds 9–14, variants 0–2: 100048e0 / 10004750, blocks from +0x5c20, their
/// variant +0x8524, their counts +0x8528 / +0x852c).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThrowSet {
    #[default]
    Element,
    Status,
    /// Three 10s (kind 0xf: 100065e0 / 10006330, three balls round the targets' centre; +0xebe0 / +0xebe4).
    Ten,
    /// The hits storms (kinds 0x10 / 0x11: 10005bd0 / 10005470, one ball per hit; blocks from +0x8540).
    Hits,
}

impl ThrowSet {
    /// The ball's part and scale tables, the hit's part table, its scale (a table or one float) and sounds: the
    /// element symbols' ball (0565: 1000eac8, scale 1000eaa0), hit (1000eec8 at 0.2, sound 1000efc0); the status
    /// symbols' (1000ed1c, scale 1000eb88; 1000ea88, scale 1000ed04, sound 1000ee40).
    fn tables(self, f: &ReelFile, variant: u32) -> (u32, u32, u32, u32, u32) {
        let v = variant * 4;
        match self {
            ThrowSet::Element => {
                (f.ball_parts + v, f.ball_scales + v, f.hit_parts + v, 0x1000_d45c, f.hit_sounds + v)
            }
            ThrowSet::Ten | ThrowSet::Hits => (0, 0, 0, 0, 0),
            ThrowSet::Status => (
                f.status_ball_parts + v,
                f.status_ball_scales + v,
                f.status_hit_parts + v,
                f.status_hit_scales + v,
                f.status_hit_sounds + v,
            ),
        }
    }
}

/// A copy of the ball added to the frame's draws, none past the 0x15th, with the alpha the instance's draw callback
/// (10007410) leaves on its material: its own, but 1.0 for the frame's last copy (the callback ends by putting the
/// alpha back before that one is drawn), and at 0 the one set before it (63b810 only hides the instance then, which
/// its event's draw does not read; a frame starts from the 1.0 the last one ended with). `last_alpha` keeps the own
/// alpha of the last copy yet.
fn add_copy(render: &mut Vec<super::RenderCall>, last_alpha: &mut f32, mut copy: super::BodyCopyDraw) {
    use super::RenderCall;
    let mut copies: Vec<&mut super::BodyCopyDraw> = render
        .iter_mut()
        .filter_map(|c| if let RenderCall::BodyCopy(d) = c { Some(&mut **d) } else { None })
        .collect();
    if copies.len() >= 0x15 {
        return;
    }
    if let Some(last) = copies.len().checked_sub(1) {
        let set_before = last.checked_sub(1).map_or(1.0, |k| copies[k].alpha);
        copies[last].alpha = if *last_alpha > 0.0 { *last_alpha } else { set_before };
    }
    *last_alpha = copy.alpha;
    copy.alpha = 1.0;
    render.push(RenderCall::BodyCopy(Box::new(copy)));
}

/// The ball attacks' sparks: the shape, the sideways speed (±), the rise (a random up to `rise` plus `lift`),
/// the fall a frame, the size, the life and fade frames, the colours' alphas or whole colours changed,
/// and whether it goes down instead of up.
struct Spark {
    shape: u32,
    side: f32,
    rise: f32,
    lift: f32,
    fall: f32,
    size: f32,
    life: i32,
    fade: i32,
    from_alpha: Option<u8>,
    to: Option<[u8; 4]>,
    down: bool,
}

/// The UI's place from the reels' 1/16ths (100020c0's): x / 16 − 2048 + 256, y / 16 − 2048 + 208, truncated.
fn ui_x(v: i32) -> f32 {
    ((v as f32 * 0.0625 - 2048.0) + 256.0) as i32 as f32
}
fn ui_y(v: i32) -> f32 {
    ((v as f32 * 0.0625 - 2048.0) + 208.0) as i32 as f32
}

fn corner(x: f32, y: f32, u: f32, v: f32, rgba: [u8; 4]) -> crate::ui2d::Corner {
    crate::ui2d::Corner { x, y, u, v, rgba }
}

/// graphicDrawUIElementAfterSet (0xcb0): a rectangle between two corners, mode 0 coloured by columns, 2 by rows.
fn ui_rect(
    h: &mut Host,
    a: crate::ui2d::Corner,
    b: crate::ui2d::Corner,
    image: Option<crate::ui2d::Image>,
    mode: u32,
) {
    use crate::ui2d::{Fill, UiCommand};
    let fill = if mode == 2 { Fill::Rows } else { Fill::Columns };
    if let Some(api) = h.api.as_deref_mut() {
        api.ui_draw(UiCommand::Rect { a, b, image, fill });
    }
}

/// A turn wrapped into ±π.
fn wrap(v: f32) -> f32 {
    if v > std::f32::consts::PI {
        v - 6.283_185_5
    } else if v < -std::f32::consts::PI {
        v + 6.283_185_5
    } else {
        v
    }
}

/// The reel's functions the timeline names (op 7 / 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReelStep {
    /// 10001650: the window armed; 100016c0: its frame (the reel game); 100017b0: its end.
    Arm,
    Window,
    Disarm,
    /// The ball attacks (kinds 1–8, script 1000e090): 100030d0 the glow at the weapon; 10003bb0 the trail on;
    /// 10003c60 the flash; 100040d0 the throws; 100078b0 the weapon back; 10004540 (callback) until all landed.
    BallGlow,
    BallTrail,
    BallFlash,
    Throws,
    BallBack,
    ThrowsLanded,
    /// The status symbols' (kinds 9–14, script 1000eef8): 10004570 the part at the actor; 100045e0 the glow at the
    /// weapon; 100048e0 the throws; 10004d30 (callback) until all landed.
    ActorAura,
    StatusGlow,
    StatusThrows,
    StatusLanded,
    /// Three 10s (kind 0xf, script 1000ed28): 10006190 the parts at the actor and the weapon; 10006240 the part
    /// at the actor; 100062b0 the part at the weapon; 100065e0 the three throws; 10006b10 (callback) until all
    /// landed.
    TenAura,
    TenRise,
    TenPoint,
    TenThrows,
    TenLanded,
    /// The hits storms (0x10, script 1000ef60; 0x11, 1000edc8): 10007910 the balls from the weapon (0x10);
    /// 10004d60 the part at the actor, the balls from above (0x11); 10005b00 the storm set; 10005bd0
    /// (callback) a ball each few frames; 100060e0 (callback) until all done; 10006110 the storm's sound faded
    /// (0x11); 10006140 the part at the actor freed (0x11).
    FromWeapon,
    StormAura,
    StormSet,
    StormBalls,
    StormDone,
    StormHush,
    StormAuraOff,
}

impl ReelStep {
    /// The function at `addr` (the first build's address, then the special variant's; no address is in both).
    pub fn of(addr: u32) -> Option<ReelStep> {
        Some(match addr {
            0x1000_1650 | 0x1000_57e0 => ReelStep::Arm,
            0x1000_16c0 | 0x1000_5850 => ReelStep::Window,
            0x1000_17b0 | 0x1000_5940 => ReelStep::Disarm,
            0x1000_30d0 | 0x1000_7260 => ReelStep::BallGlow,
            0x1000_3bb0 | 0x1000_7bd0 => ReelStep::BallTrail,
            0x1000_3c60 | 0x1000_7c80 => ReelStep::BallFlash,
            0x1000_40d0 | 0x1000_80f0 => ReelStep::Throws,
            0x1000_78b0 | 0x1000_b750 => ReelStep::BallBack,
            0x1000_4540 | 0x1000_8560 => ReelStep::ThrowsLanded,
            0x1000_4570 | 0x1000_8590 => ReelStep::ActorAura,
            0x1000_45e0 | 0x1000_8600 => ReelStep::StatusGlow,
            0x1000_48e0 | 0x1000_8900 => ReelStep::StatusThrows,
            0x1000_4d30 | 0x1000_8d50 => ReelStep::StatusLanded,
            0x1000_6190 | 0x1000_9fc0 => ReelStep::TenAura,
            0x1000_6240 | 0x1000_a070 => ReelStep::TenRise,
            0x1000_62b0 | 0x1000_a100 => ReelStep::TenPoint,
            0x1000_65e0 | 0x1000_a430 => ReelStep::TenThrows,
            0x1000_6b10 | 0x1000_a940 => ReelStep::TenLanded,
            0x1000_7910 | 0x1000_b7b0 => ReelStep::FromWeapon,
            0x1000_4d60 | 0x1000_8d80 => ReelStep::StormAura,
            0x1000_5b00 | 0x1000_9940 => ReelStep::StormSet,
            0x1000_5bd0 | 0x1000_9a00 => ReelStep::StormBalls,
            0x1000_60e0 | 0x1000_9f10 => ReelStep::StormDone,
            0x1000_6110 | 0x1000_9f40 => ReelStep::StormHush,
            0x1000_6140 | 0x1000_9f70 => ReelStep::StormAuraOff,
            _ => return None,
        })
    }
}

impl Effect {
    /// The reel file's addresses (only reel effects reach the reels' code: their layouts are these files').
    fn rf(&self) -> &'static ReelFile {
        reel_file(self.magic).expect("the reels' code runs only for the reel files")
    }

    /// A float of the file's, its constants (.rdata) named by 0565's address.
    fn reel_f32(&self, at: u32) -> f32 {
        if !self.rf().second || !(0x1000_d000..0x1000_e000).contains(&at) {
            return self.file_f32(at);
        }
        let there = super::reel_files::SECOND_CONSTANTS.iter().find(|(first, _)| *first == at);
        self.file_f32(there.expect("every constant the reels read is in the generated table").1)
    }

    fn reels<'a>(&self, od: &'a mut OverdriveState) -> &'a mut ReelGame {
        od.reels.get_or_insert_with(Default::default)
    }

    /// The set-up (10007920 with 10006c90 / 10006d00): the actor's weapon textures' bases (image 0x3c00, CLUT
    /// 12000, then both put back: −1), its place and facing (3π/2 less its facing, wrapped), the display bits 4,
    /// the reels' textures; the timeline (kind 1), the sprites (kind 0) and the parts (kind 2).
    pub(super) fn reels_set_up(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = false;
        od.motions.done = true;
        let mut g = ReelGame::default();
        if let Some(api) = h.api.as_deref_mut() {
            // 10007920: the throws' sounds cued (the reels' own came with the start's).
            api.sounds_cue(&super::sdk::EffectSound::sequences(&self.space, self.rf().reel_oef2, 2, 0x16), 1);
            let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
            api.set_texture_base(weapon, false, -1, 0x3c00);
            api.set_texture_base(weapon, true, -1, 12000);
            api.set_texture_base(weapon, false, -1, -1);
            api.set_texture_base(weapon, true, -1, -1);
            let handle = t.frame.targets.attacker_handle;
            let p = api.chr_position(handle);
            g.place = [p[0], p[1], p[2], 1.0];
            g.facing = wrap(4.712_389 - api.chr_facing(handle));
            api.display_set(4);
        }
        log::trace!(
            "effect {}: the reels' textures (OEF2 {:#x} kind 2, 0x16) are the HD folder's",
            self.magic,
            self.rf().reel_oef2
        );
        od.reels = Some(Box::new(g));
        od.sprites = Some(super::timeline::SpritePool::with_size(0x200));
        t.frame.tasks.add(1, Job::ReelScript);
        t.frame.tasks.add(0, Job::Sprites);
        t.frame.tasks.add(2, Job::OverdriveParts);
    }

    /// The timeline task (10007a50): the pad read (1000a310: pad 0's buttons newly down); the chain's state: 0
    /// the reel game's script; 1 its frame until it ends, then the magic camera again (0xa1c) and the results
    /// read (10006ba0) → 2: the next result's script (by its kind) → 3: its frame until it ends, then the next or,
    /// with none left, the end (the pause off, the motion ended: 10006dd0). The motions each frame (10008330).
    pub(super) fn reels_script(&mut self, t: &mut Toolkit, h: &mut Host) -> super::sdk::TaskEnd {
        use super::sdk::TaskEnd;
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Keep };
        let pad = h.api.as_deref().map_or(0, |a| a.pad_pressed(0));
        self.reels(&mut od).pad = pad;
        let mut out = TaskEnd::Keep;
        loop {
            match self.reels(&mut od).chain {
                0 => {
                    od.script = Script { pc: self.rf().main_script, ..Script::default() };
                    self.reels(&mut od).chain = 1;
                    break;
                }
                1 => {
                    if !self.step_overdrive_script(t, &mut od, h) {
                        break;
                    }
                    let actor = t.frame.targets.attacker;
                    if let Some(api) = h.api.as_deref_mut() {
                        api.restart_magic_camera(actor);
                    }
                    self.reels_collect(t, &mut od, h);
                    self.reels(&mut od).chain = 2;
                    break;
                }
                2 => {
                    let g = self.reels(&mut od);
                    let Some(entry) = g.results.get(g.next).cloned() else {
                        log::error!(
                            "GAP: effect {}: no reel result to play (the original runs the table's empty script)",
                            self.magic
                        );
                        self.reels_end(t, &mut od, h);
                        out = TaskEnd::Free;
                        break;
                    };
                    g.playing = Some(g.next);
                    g.next += 1;
                    g.chain = 3;
                    let pc = self.space.u32(self.rf().result_scripts + u32::from(entry.kind) * 4);
                    od.script = Script { pc, ..Script::default() };
                }
                _ => {
                    if !self.step_overdrive_script(t, &mut od, h) {
                        break;
                    }
                    let g = self.reels(&mut od);
                    if g.results.len() <= g.next {
                        g.done = true;
                        self.reels_end(t, &mut od, h);
                        out = TaskEnd::Free;
                        break;
                    }
                    g.chain = 2;
                    break;
                }
            }
        }
        if !self.reels(&mut od).done {
            self.step_motions(t, &mut od, h);
        }
        t.overdrive = Some(od);
        out
    }

    /// 10006dd0: the pause off; the motion ended unless the record's own motions run (+0x1014ce0c).
    fn reels_end(&mut self, _t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        od.ended = true;
        if let Some(api) = h.api.as_deref_mut() {
            api.set_effect_pause(false);
            if !od.motions.done && od.motions.mode != 1 {
                api.end_motion(od.motions.slot, 0);
            }
        }
        od.motions.done = true;
    }

    /// 10006ba0: the four re-commands read back (0xa14): each with a result its kind, hits and targets (their
    /// indices in the effect's target list).
    fn reels_collect(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let actor = t.frame.targets.attacker;
        let slots = t.frame.targets.slots.clone();
        let mut results = Vec::new();
        for n in 0..4 {
            let Some(api) = h.api.as_deref_mut() else { break };
            let (hits, result, targets) = api.reel_read(actor, n);
            if result == 0 {
                continue;
            }
            let indices = targets
                .iter()
                .take(usize::from(hits))
                .map(|&s| slots.iter().position(|&x| x == s).map_or(-1, |i| i as i8))
                .collect();
            results.push(ResultEntry { kind: result, hits, targets: indices });
        }
        self.reels(od).results = results;
    }

    /// A reel function by its step.
    pub(super) fn reel_step(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, s: ReelStep) {
        match s {
            ReelStep::Arm => self.reels_arm(od, h),
            ReelStep::Window => self.reels_window(t, od, h),
            ReelStep::Disarm => {
                // 100017b0: the pause off, the dim task gone.
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_effect_pause(false);
                }
                self.reels(od).dim = false;
            }
            ReelStep::BallGlow => self.ball_glow(t, od, h),
            ReelStep::BallTrail => self.ball_trail(t, od, h),
            ReelStep::BallFlash => self.ball_flash(t, od, h),
            ReelStep::Throws => self.throws(t, od, h, ThrowSet::Element),
            ReelStep::StatusThrows => {
                self.throws(t, od, h, ThrowSet::Status);
                // The glow part freed after the throws (100048e0's end).
                if let Some(k) = self.reels(od).weapon_part {
                    self.free_sdk_part(&mut t.frame, h, k);
                }
            }
            ReelStep::ActorAura => {
                // 10004570: part 0x10 (0.1) at the actor's place, turned by the facing.
                let g = self.reels(od);
                let (place, facing) = (g.place, g.facing);
                let scale = self.reel_f32(0x1000_d450);
                let k = self.reel_part(t, h, 0x10, scale, 0, None);
                t.frame.parts[k].offset = place;
                t.frame.parts[k].turn[1] = facing;
            }
            ReelStep::StatusGlow => {
                // 100045e0: the variant (register 0); the glow part [1000ea94] (0.12) at the weapon each frame,
                // turned by the facing.
                let variant = od.script.registers[0];
                let facing = self.reels(od).facing;
                let record = self.space.u32(self.rf().status_glow_parts + variant * 4);
                let scale = self.reel_f32(0x1000_d454);
                let k = self.reel_part(t, h, record, scale, 0, None);
                t.frame.parts[k].turn[1] = facing;
                t.frame.parts[k].each_frame = Some(Callback::WeaponPlace);
                let g = self.reels(od);
                g.variant = variant;
                g.weapon_part = Some(k);
            }
            ReelStep::BallBack => {
                // 100078b0: the weapon shown again, its transparency to 1 over 10 frames.
                if let Some(api) = h.api.as_deref_mut() {
                    let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
                    api.hide_effect(weapon, false);
                    api.chr_transparency(weapon, 1.0, 10);
                }
            }
            ReelStep::TenAura => {
                // 10006190: part 5 (0.4) at the actor, turned by the facing, its origin z −5; part 0x21 (0.08; the
                // special variant's 0x20) at the weapon each frame, so turned, the part kept.
                let held = if self.rf().second { 0x20 } else { 0x21 };
                let g = self.reels(od);
                let (place, facing) = (g.place, g.facing);
                let k = self.reel_part(t, h, 5, self.reel_f32(0x1000_d460), 0, None);
                let p = &mut t.frame.parts[k];
                p.offset = place;
                p.turn[1] = facing;
                p.origin[2] = -5.0;
                let k = self.reel_part(t, h, held, self.reel_f32(0x1000_d44c), 0, None);
                t.frame.parts[k].turn[1] = facing;
                t.frame.parts[k].each_frame = Some(Callback::WeaponPlace);
                self.reels(od).weapon_part = Some(k);
            }
            ReelStep::TenRise => {
                // 10006240: part 0x10 (0.2) at the actor, turned by the facing, its origin z −17 (the special
                // variant: 5 lower, z −18).
                let (down, back) = if self.rf().second { (5.0, -18.0) } else { (0.0, -17.0) };
                let g = self.reels(od);
                let (mut place, facing) = (g.place, g.facing);
                place[1] += down;
                let k = self.reel_part(t, h, 0x10, self.reel_f32(0x1000_d45c), 0, None);
                let p = &mut t.frame.parts[k];
                p.offset = place;
                p.turn[1] = facing;
                p.origin[2] = back;
            }
            ReelStep::TenPoint => {
                // 100062b0: part 2 (0.1) at the weapon, pitched π/100, turned by the facing, its origin y 4.
                let facing = self.reels(od).facing;
                let at = self.weapon_place(t, h);
                let k = self.reel_part(t, h, 2, self.reel_f32(0x1000_d450), 0, None);
                let p = &mut t.frame.parts[k];
                if let Some(at) = at {
                    p.offset = at;
                }
                p.turn[0] = f32::from_bits(0x3d00_adfd);
                p.turn[1] = facing;
                p.origin[1] = 4.0;
            }
            ReelStep::TenThrows => self.ten_throws(t, od, h),
            ReelStep::FromWeapon => self.reels(od).from_weapon = true,
            ReelStep::StormAura => {
                // 10004d60: part 0xd (0.5; the special variant's 0xf) at the actor, turned by the facing; the balls
                // from above.
                let aura = if self.rf().second { 0xf } else { 0xd };
                let g = self.reels(od);
                let (place, facing) = (g.place, g.facing);
                let k = self.reel_part(t, h, aura, self.reel_f32(0x1000_d468), 0, None);
                t.frame.parts[k].offset = place;
                t.frame.parts[k].turn[1] = facing;
                let g = self.reels(od);
                g.aura_part = Some(k);
                g.from_weapon = false;
            }
            ReelStep::StormSet => {
                // 10005b00: from the weapon it is hidden; no wait, the first ball next, one per hit, none done.
                if self.reels(od).from_weapon {
                    if let Some(api) = h.api.as_deref_mut() {
                        let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
                        api.hide_effect(weapon, true);
                    }
                }
                let g = self.reels(od);
                let hits = g.playing.and_then(|n| g.results.get(n)).map_or(0, |e| usize::from(e.hits));
                g.hit_delay = 0;
                g.hit_next = 0;
                g.hit_count = hits;
                g.hit_done = 0;
            }
            ReelStep::StormBalls => self.storm_ball(t, od, h),
            ReelStep::StormDone => {
                let g = self.reels(od);
                if g.hit_count == g.hit_done {
                    od.script.state = ScriptState::Running;
                }
            }
            ReelStep::StormHush => {
                // 10006110: the storm's sound (the reels' OEF2 kind 6 entry 0xc) faded out over 0x78 frames.
                let record = super::relocate::oef2_get(&self.space, self.rf().reel_oef2, 6, 0xc);
                let sound = super::sdk::EffectSound::of(&self.space, record);
                if let Some(api) = h.api.as_deref_mut() {
                    api.sound_fade(sound, 0x78);
                }
            }
            ReelStep::StormAuraOff => {
                if let Some(k) = self.reels(od).aura_part {
                    self.free_sdk_part(&mut t.frame, h, k);
                }
            }
            ReelStep::ThrowsLanded | ReelStep::StatusLanded | ReelStep::TenLanded => {
                let g = self.reels(od);
                if g.thrown == g.landed {
                    g.all_landed = true;
                    od.script.state = ScriptState::Running;
                }
            }
        }
    }

    /// 10001650: the window's count 10, state 0, no pause yet, not drawn; the dim task (100013f0); both focus
    /// channels off (Sg_SetFocus(0 / 1, 0)).
    fn reels_arm(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let g = self.reels(od);
        g.window_count = 10;
        g.window_state = 0;
        g.paused = false;
        g.drawing = false;
        g.dim = true;
        if let Some(api) = h.api.as_deref_mut() {
            api.set_focus(0, 0);
            api.set_focus(1, 0);
        }
    }

    /// The dim task's frame (100013f0, a frame-final like the other windows' dim): the effect paused once; the
    /// screen's dim (10 − count) · 64 / 10 and (10 − count) · 128 / 10 in three UI rectangles; while drawn the
    /// reel window (0xa28). The drawing is not ported yet.
    pub(super) fn reels_dim(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let g = self.reels(od);
        if !g.dim {
            return;
        }
        if !g.paused {
            g.paused = true;
            if let Some(api) = h.api.as_deref_mut() {
                api.set_effect_pause(true);
            }
        }
        // The blur effect (0xcd4(1)); the whole screen dimmed by (10 − count) · 64 / 10, its top 80 and bottom
        // 80 shaded from (10 − count) · 128 / 10 to none toward the middle; the reel window (0xa28) while drawn.
        if let Some(m) = h.et.as_deref_mut() {
            m.blur_effect(1);
        }
        let g = self.reels(od);
        let (count, drawing) = (g.window_count, g.drawing);
        let a1 = ((10 - count) * 0x40) / 10;
        let a2 = ((10 - count) * 0x80) / 10;
        let black = |a: i32| [0, 0, 0, a as u8];
        let rects = [
            (0.0, 0.0, black(a1), 512.0, 416.0, black(a1), 0),
            (0.0, 0.0, black(a2), 512.0, 80.0, black(0), 2),
            (0.0, 336.0, black(0), 512.0, 416.0, black(a2), 2),
        ];
        for (x0, y0, c0, x1, y1, c1, mode) in rects {
            ui_rect(h, corner(x0, y0, 0.0, 0.0, c0), corner(x1, y1, 0.0, 0.0, c1), None, mode);
        }
        if drawing && let Some(api) = h.api.as_deref_mut() {
            api.ui_draw(crate::ui2d::UiCommand::ReelWindow);
        }
    }

    /// The reels' texture (OEF2 kind 2 entry `n`: its GS texture word and palette word name the HD file
    /// `<base>_<format>_0_0_<width>_<height>` of the effect's folder: graphicDrawUIElementAfterSet).
    fn reel_image(&self, n: u32) -> Option<crate::ui2d::Image> {
        let record = super::relocate::oef2_get(&self.space, self.rf().reel_oef2, 2, n);
        if record == 0 {
            log::error!("GAP: effect {}: the reels' texture {n} has no record", self.magic);
            return None;
        }
        let (tex, clut) = (self.space.u32(record), self.space.u32(record + 4));
        let base = tex & 0x3fff;
        let format = (tex >> 20) & 0x3f;
        let width = 1u32 << ((tex >> 26) & 0xf);
        let height = 1u32 << ((tex >> 30) | ((clut << 2) & 0xf));
        Some(crate::ui2d::Image::Asset(format!(
            "ffx_data/gamedata/ps3data/magic/magic_{:04}/tex/d3d11/{base}_{format}_0_0_{width}_{height}.dds.phyre",
            self.magic
        )))
    }

    /// 100020c0: symbol `sym` (its texture entry and corner at 1000ebb0, 0xc each; half its texture wide, 0.48
    /// high) from (x, y) (y in 1/16ths) `w` × `hh` large, coloured (c, c, c, a).
    #[allow(clippy::too_many_arguments)]
    fn reel_symbol_rect(&self, h: &mut Host, sym: u8, x: i32, y16: i32, w: i32, hh: i32, c: i32, a: i32) {
        let at = self.rf().symbols + u32::from(sym) * 0xc;
        let (entry, u, v) = (self.space.u32(at), self.file_f32(at + 4), self.file_f32(at + 8));
        let rgba = [c as u8, c as u8, c as u8, a as u8];
        let p = corner(ui_x(x * 16 + 0x6ff8), ui_y(y16 + 0x72f8), u, v, rgba);
        let q = corner(ui_x((w + x) * 16 + 0x6ff8), ui_y(hh * 16 + 0x72f8 + y16), u + 0.5, v + 0.48, rgba);
        ui_rect(h, p, q, self.reel_image(entry), 0);
    }

    /// 10002300: a frame of half-unit lines round (x, y) `w` × `hh` (outer colour `c1`, the inner line `c2`).
    #[allow(clippy::too_many_arguments)]
    fn reel_frame_box(&self, h: &mut Host, x: i32, y: i32, w: i32, hh: i32, c1: i32, c2: i32, a: i32) {
        let x0 = ui_x(x * 16 + 0x6ff8);
        let y0 = ui_y(y * 16 + 0x72f8);
        let x1 = ui_x((w + x) * 16 + 0x6ff8);
        let y1 = ui_y((hh + y) * 16 + 0x72f8);
        let ix0 = ui_x(x * 16 + 0x7008);
        let iy0 = ui_y(y * 16 + 0x7308);
        let ix1 = ui_x((w + x) * 16 + 0x6fe8);
        let iy1 = ui_y((hh + y) * 16 + 0x72e8);
        let lines = [
            (c1, [x0, y0, x1, y0 + 0.5]),
            (c1, [x1, y0, x1 - 0.5, y1]),
            (c1, [x1, y1, x0, y1 - 0.5]),
            (c1, [x0, y1, x0 + 0.5, y0]),
            (c2, [ix0, iy0, ix1, iy0 - 0.5]),
            (c2, [ix1, iy0, ix1 + 0.5, iy1]),
            (c2, [ix1, iy1, ix0, iy1 + 0.5]),
            (c2, [ix0, iy1, ix0 - 0.5, iy0]),
        ];
        for (c, [ax, ay, bx, by]) in lines {
            let rgba = [c as u8, c as u8, c as u8, a as u8];
            // One colour: the corners' order draws the same box.
            let p = corner(ax.min(bx), ay.min(by), 0.0, 0.0, rgba);
            let q = corner(ax.max(bx), ay.max(by), 0.0, 0.0, rgba);
            ui_rect(h, p, q, None, 0);
        }
    }

    /// 10002c80: a reel's strip at (x, y): its blink step on (past 3 back to −3); four symbols from the one at its
    /// place, scrolled by its place's fraction (0x23 a symbol), clipped to the reel; a 10 lit by the blink; then
    /// its frame (10002a00: shades at its top and bottom, the frame box).
    fn reel_strip(&self, od: &mut OverdriveState, h: &mut Host, group: usize, r: usize, x: i32, y: i32) {
        let reel = {
            let g = self.reels(od);
            let reel = &mut g.groups[group].reels[r];
            reel.blink += 1;
            if reel.blink > 3 {
                reel.blink = -3;
            }
            *reel
        };
        let mut y16 = y * 16 - (((reel.place & 0xffff) * 0x23) >> 12);
        let mut k = reel.place >> 16;
        let top = (((y * 16 + 0x72f8) as f32 * 0.0625) - 2048.0) + 208.0;
        let bottom = ((((y * 16 + 0x7998) as f32 * 0.0625) - 2048.0) + 208.0) - 1.0;
        if let Some(api) = h.api.as_deref_mut() {
            api.ui_draw(crate::ui2d::UiCommand::Scissor(Some([0.0, top, 512.0, bottom])));
        }
        let count = self.strip_count(reel.strip);
        for _ in 0..4 {
            let sym = self.strip_symbol(reel.strip, k);
            let c = if sym == 10 { (0x2d0 - reel.blink.abs() * 0x70) / 3 } else { 0x80 };
            self.reel_symbol_rect(h, sym, x, y16, 0x37, 0x23, c, 0x80);
            y16 += 0x230;
            k += 1;
            if count <= k {
                k = 0;
            }
        }
        if let Some(api) = h.api.as_deref_mut() {
            api.ui_draw(crate::ui2d::UiCommand::Scissor(None));
        }
        let shade = |a: i32| [0, 0, 0, a as u8];
        let (xa, xb) = (ui_x(x * 16 + 0x6ff8), ui_x(x * 16 + 0x7368));
        let y16 = y * 16;
        ui_rect(
            h,
            corner(xa, ui_y(y16 + 0x72f8), 0.0, 0.0, shade(0x70)),
            corner(xb, ui_y(y16 + 0x76b8), 0.0, 0.0, shade(0)),
            None,
            2,
        );
        ui_rect(
            h,
            corner(xa, ui_y(y16 + 0x75d8), 0.0, 0.0, shade(0)),
            corner(xb, ui_y(y16 + 0x7998), 0.0, 0.0, shade(0x70)),
            None,
            2,
        );
        self.reel_frame_box(h, x, y, 0x37, 0x69, 0xc0, 0x50, 0x80);
    }

    /// 10002de0: a played group's plate at x: its fade on (8 frames); the symbol after each reel's place (0x28 ×
    /// 0x19 each, at y 0x4e0/16), its frame box.
    fn reel_plate(&self, od: &mut OverdriveState, h: &mut Host, group: usize, x0: i32) {
        let g = self.reels(od);
        let grp = &mut g.groups[group];
        if grp.plate > 0 {
            grp.plate -= 1;
        }
        let alpha = ((8 - grp.plate) << 7) / 8;
        let reels = grp.reels;
        let mut x = x0;
        for r in reels {
            let count = self.strip_count(r.strip);
            let mut k = i32::from((r.place >> 16) as i16) + 1;
            if count <= k {
                k = 0;
            }
            let sym = self.strip_symbol(r.strip, k);
            self.reel_symbol_rect(h, sym, x, 0x4e0, 0x28, 0x19, 0x80, alpha);
            x += 0x28;
        }
        self.reel_frame_box(h, x0 - 2, 0x4c, 0x7c, 0x1d, 0x40, 0x20, alpha);
    }

    /// The reels' draw (10002e80, a frame-final callback while the reels' task is on): each shown group's three
    /// reels (0x3f apart); the plates of the groups played before the current one (0x82 apart from 0x41).
    pub(super) fn reels_draw(&mut self, od: &mut OverdriveState, h: &mut Host) {
        let g = self.reels(od);
        if !g.reel_task {
            return;
        }
        let groups: Vec<(bool, i32, i32)> = g.groups.iter().map(|grp| (grp.shown, grp.x, grp.y)).collect();
        let current = g.current;
        for (i, &(shown, x, y)) in groups.iter().enumerate() {
            if shown {
                for r in 0..3 {
                    self.reel_strip(od, h, i, r, x + r as i32 * 0x3f, y);
                }
            }
        }
        for i in 0..groups.len().saturating_sub(1) {
            if i < current {
                self.reel_plate(od, h, i, 0x41 + i as i32 * 0x82);
            }
        }
    }

    /// 100016c0 (the timeline's callback): 0 the count down, then the reel window prepared and opened (0xa3c,
    /// 0xa40), drawn → 1 once its scene has played (0xa30) the reels start (100017e0) → 2 the reel game
    /// (10001f30) until done, then the window closed (0xa24), not drawn → 3 the count up to 10, then the timeline
    /// on.
    fn reels_window(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        use crate::battle::limit_windows::ReelCall;
        match self.reels(od).window_state {
            0 => {
                let g = self.reels(od);
                g.window_count -= 1;
                if g.window_count < 1 {
                    g.drawing = true;
                    g.window_state = 1;
                    if let Some(api) = h.api.as_deref_mut() {
                        api.reel_call(ReelCall::Prepare);
                        api.reel_call(ReelCall::Open);
                    }
                }
            }
            1 => {
                if h.api.as_deref().is_some_and(|a| a.reel_window_ready()) {
                    self.reels_start(t, od, h);
                    self.reels(od).window_state = 2;
                }
            }
            2 => {
                if self.reels_game(t, od, h) {
                    if let Some(api) = h.api.as_deref_mut() {
                        api.reel_call(ReelCall::Close);
                    }
                    let g = self.reels(od);
                    g.drawing = false;
                    g.window_count = 0;
                    g.window_state = 3;
                }
            }
            3 => {
                let g = self.reels(od);
                g.window_count += 1;
                if g.window_count > 9 {
                    g.window_state = 4;
                    od.script.state = ScriptState::Running;
                }
            }
            _ => {}
        }
    }

    /// 100017e0: the reels by the command (0xa18: set [1000eca8 + kind · 4]), one group, its state 0, the reels'
    /// task on.
    fn reels_start(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let actor = t.frame.targets.attacker;
        let kind = h.api.as_deref().map_or(0, |a| a.reel_kind(actor));
        let set = self.space.u32(self.rf().sets + kind as u32 * 4) as i32;
        let g = self.reels(od);
        g.sets = vec![set];
        g.groups = vec![ReelGroup::default(); 1];
        g.current = 0;
        g.game_state = 0;
        g.reel_task = true;
        // 0x4e0: the reels' draw as a frame-final callback.
        od.finals.push(super::overdrives::Final::ReelDraw);
    }

    /// 10001f30: the current group set up (10001870), its frames (10001c10) until done, the next group or, with
    /// none left, the results (10001fc0) and the reels' task gone; true then.
    fn reels_game(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) -> bool {
        match self.reels(od).game_state {
            0 => {
                self.reels_group_set_up(od);
                self.reels(od).game_state = 1;
                false
            }
            1 => {
                if self.reels_group_frame(od, h) {
                    let g = self.reels(od);
                    g.game_state = if g.current + 1 < g.groups.len() { 0 } else { 2 };
                    g.current += 1;
                }
                false
            }
            _ => {
                self.reels_result(t, od, h);
                self.reels(od).reel_task = false;
                od.finals.retain(|&f| f != super::overdrives::Final::ReelDraw);
                true
            }
        }
    }

    /// 10001870: the current group's three strips by its set (1000eae8 / 1000ec74 / 1000eed8 / 1000ec5c, each
    /// reel's 8 bytes on), its top speed 0x3000, x 512, y 0xa2, 15 frames to slide in, state 0, shown.
    fn reels_group_set_up(&mut self, od: &mut OverdriveState) {
        let g = self.reels(od);
        let i = g.current;
        let set = g.sets.get(i).copied().unwrap_or(0);
        let strips = self.rf().strips[usize::try_from(set).ok().filter(|&s| s < 4).unwrap_or(0)];
        let group = &mut g.groups[i];
        *group = ReelGroup {
            reels: std::array::from_fn(|k| Reel { strip: strips + 8 * k as u32, ..Reel::default() }),
            top: 0x3000,
            x: 0x200,
            y: 0xa2,
            counter: 15,
            shown: true,
            ..ReelGroup::default()
        };
    }

    /// A reel strip's symbol count and symbol `k`.
    fn strip_count(&self, strip: u32) -> i32 {
        self.space.u32(strip) as i32
    }
    fn strip_symbol(&self, strip: u32, k: i32) -> u8 {
        self.space.u8(self.space.u32(strip + 4) + k as u32)
    }

    /// The symbol after the reel's place (its high half + 1, wrapping).
    fn reel_symbol(&self, r: &Reel) -> u8 {
        let mut k = (r.place >> 16) + 1;
        if self.strip_count(r.strip) <= k {
            k = 0;
        }
        self.strip_symbol(r.strip, k)
    }

    /// 10001c10: the group's frame: 0 sliding in over 15 frames (a quartic, x 512 → 166), then the timer reset,
    /// set to 20 s at (0x138, 0x81), stopped and started (0xa38, 0xa44, 0xa48, 0xa4c, 0xa50), x 0xa6, the reels
    /// spun up (100019b0) → 1: the reels (100019f0) until all stopped, the timer stopped (0xa58); a win (10001b90:
    /// three equal symbols) plays its sound (10008610) and "bgood" (0xa54), 1 frame, else 5 → 2: (a win waits for
    /// "bgood") the frames, then the timer off (0xa20), 10 frames → 3: sliding out (166 → −231), then not shown,
    /// the plate 8, x 0xb5 → 4: done (true).
    fn reels_group_frame(&mut self, od: &mut OverdriveState, h: &mut Host) -> bool {
        use crate::battle::limit_windows::ReelCall;
        let i = self.reels(od).current;
        let state = self.reels(od).groups[i].state;
        match state {
            0 => {
                let grp = &mut self.reels(od).groups[i];
                grp.counter -= 1;
                if grp.counter < 1 {
                    grp.x = 0xa6;
                    for r in &mut grp.reels {
                        r.speed = 0;
                        r.counter = 0x14;
                        r.state = 1;
                    }
                    grp.state = 1;
                    if let Some(api) = h.api.as_deref_mut() {
                        api.reel_call(ReelCall::TimerReset);
                        api.reel_call(ReelCall::SetTimer(LIMIT));
                        api.reel_call(ReelCall::TimerPlace(TIMER_PLACE.0, TIMER_PLACE.1));
                        api.reel_call(ReelCall::TimerStop);
                        api.reel_call(ReelCall::TimerStart);
                    }
                    return false;
                }
                let t = grp.counter as f32 / 15.0;
                let u = 1.0 - t;
                let (u2, t2) = (u * u, t * t);
                let f = ((u2 * u2 * 0.0 - u * t * u2 * 4.0 * 0.05) - t2 * u2 * 4.0 * 0.1)
                    + t2 * u * t * 4.0 * 0.2
                    + t2 * t2;
                grp.x = ((1.0 - f) * 166.0 + f * 512.0) as i32;
                false
            }
            1 => {
                if self.reels_spin(od, h) {
                    if let Some(api) = h.api.as_deref_mut() {
                        api.reel_call(ReelCall::TimerStop);
                    }
                    let won = {
                        let grp = &self.reels(od).groups[i];
                        let s = grp.reels.map(|r| self.reel_symbol(&r));
                        s[0] == s[1] && s[0] == s[2]
                    };
                    let grp = &mut self.reels(od).groups[i];
                    grp.won = won;
                    grp.state = 2;
                    if won {
                        grp.counter = 1;
                        // 10008610: the win's sound (OEF2 kind 6 entry 1).
                        let record = super::relocate::oef2_get(&self.space, self.rf().reel_oef2, 6, 1);
                        let sound = super::sdk::EffectSound::of(&self.space, record);
                        if let Some(api) = h.api.as_deref_mut() {
                            api.sound_on(sound, 0x40, 0x100);
                            api.reel_call(ReelCall::Good);
                        }
                    } else {
                        grp.counter = 5;
                    }
                }
                false
            }
            2 => {
                let good = h.api.as_deref().is_some_and(|a| a.reel_good_done());
                let grp = &mut self.reels(od).groups[i];
                if !grp.won || good {
                    grp.counter -= 1;
                    if grp.counter < 1 {
                        grp.counter = 10;
                        grp.state = 3;
                        if let Some(api) = h.api.as_deref_mut() {
                            api.reel_call(ReelCall::TimerOff);
                        }
                    }
                }
                false
            }
            3 => {
                let grp = &mut self.reels(od).groups[i];
                grp.counter -= 1;
                if grp.counter < 1 {
                    grp.shown = false;
                    grp.plate = 8;
                    grp.x = 0xb5;
                    grp.state = 4;
                    return false;
                }
                let t = grp.counter as f32 / 10.0;
                let u = 1.0 - t;
                let (u2, t2) = (u * u, t * t);
                let f = u * t * u2 * 4.0 * 0.6
                    + u2 * u2 * 0.0
                    + t2 * u2 * 4.0 * 0.9
                    + t2 * u * t * 4.0 * 0.999
                    + t2 * t2;
                grp.x = ((1.0 - f) * -231.0 + f * 166.0) as i32;
                false
            }
            _ => true,
        }
    }

    /// 100019f0: each reel's frame: 1 speeding up over 20 frames, 2 spinning; on its turn the circle or the
    /// timer at 0 stops it (its sound: OEF2 kind 6 entry 0) → 3 on to the next symbol, snapped → 4 the bounce
    /// (1000ee88 by the frames left) → 0. Below 0 the place wraps by the strip. True with all three stopped.
    fn reels_spin(&mut self, od: &mut OverdriveState, h: &mut Host) -> bool {
        let i = self.reels(od).current;
        let pad = self.reels(od).pad;
        let left = h.api.as_deref().map_or(0.0, |a| a.reel_time_left());
        let mut stopped = 0;
        let mut snapped = false;
        for k in 0..3 {
            let grp = self.reels(od).groups[i];
            let mut r = grp.reels[k];
            let mut state = r.state;
            if state == 0 {
                stopped += 1;
            }
            if state == 1 {
                r.counter -= 1;
                if r.counter < 1 {
                    r.place -= grp.top;
                    r.state = 2;
                    r.speed = grp.top;
                } else {
                    let v = ((0x14 - r.counter) * grp.top) / 0x14;
                    r.place -= v;
                    r.speed = v;
                }
            }
            if state == 2 {
                if grp.turn == k as i32 && (pad & CIRCLE != 0 || left == 0.0) {
                    let record = super::relocate::oef2_get(&self.space, self.rf().reel_oef2, 6, 0);
                    let sound = super::sdk::EffectSound::of(&self.space, record);
                    if let Some(api) = h.api.as_deref_mut() {
                        api.sound_on(sound, 0x40, 0x100);
                    }
                    r.state = 3;
                    state = 3;
                } else {
                    r.place -= r.speed;
                }
            }
            if state == 3 {
                let low = r.place & 0xffff;
                if low <= r.speed {
                    let at = r.place - low;
                    r.place = at;
                    r.stop = at;
                    r.counter = 8;
                    r.state = 4;
                    snapped = true;
                    state = 4;
                } else {
                    r.place -= r.speed;
                }
            }
            if state == 4 {
                r.counter -= 1;
                if r.counter < 1 {
                    r.place = r.stop;
                    r.speed = 0;
                    r.state = 0;
                } else {
                    r.place = self.space.u32(self.rf().bounce + r.counter as u32 * 4) as i32 + r.stop;
                }
            }
            if r.place < 0 {
                r.place += self.strip_count(r.strip) * 0x10000;
            }
            self.reels(od).groups[i].reels[k] = r;
        }
        if snapped {
            self.reels(od).groups[i].turn += 1;
        }
        stopped > 2
    }

    /// 10001fc0: each group's three symbols (after each reel's place; 0xff for the groups not played) to
    /// MsSetReelResult with the time left and the limit (0xca0).
    fn reels_result(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let mut symbols = [[0xffu8; 3]; 4];
        let groups = self.reels(od).groups.clone();
        for (n, grp) in groups.iter().enumerate().take(4) {
            symbols[n] = grp.reels.map(|r| self.reel_symbol(&r));
        }
        let actor = t.frame.targets.attacker;
        if let Some(api) = h.api.as_deref_mut() {
            let left = api.reel_time_left();
            api.reel_result(actor, symbols, left, LIMIT);
        }
    }
}

// ---- The ball attacks (kinds 1–8). ----

impl Effect {
    /// op_random(x) (0x4e8): the VU random in [−x, x).
    pub(super) fn reel_random(&mut self, h: &mut Host, x: f32) -> f32 {
        let mut dummy = super::Part::default();
        self.run_part(h, false, &mut dummy, |r, _| r.vu_sym(x) as f32)
    }

    /// 0x650: the VU random in [0, x).
    pub(super) fn reel_unit(&mut self, h: &mut Host, x: f32) -> f32 {
        let mut dummy = super::Part::default();
        self.run_part(h, false, &mut dummy, |r, _| r.vu_unit(x) as f32)
    }

    /// The attacker's weapon's element 0 (0x36c, 0x3b4), w 1.
    fn weapon_place(&self, t: &Toolkit, h: &Host) -> Option<[f32; 4]> {
        let api = h.api.as_deref()?;
        let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
        let Some(at) = api.element_place(weapon, 0) else {
            log::error!("GAP: effect {}: the weapon's element 0 is not placed yet", self.magic);
            return None;
        };
        Some([at[0], at[1], at[2], 1.0])
    }

    /// 1000a580: part `record` started (its turns and place 0, its scale), listed.
    fn reel_part(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        record: u32,
        scale: f32,
        frame: i32,
        at: Option<Callback>,
    ) -> usize {
        let p = self.start_sdk_part(h, record, scale, frame, at);
        t.frame.parts.push(p);
        let k = t.frame.parts.len() - 1;
        t.frame.list_part(k);
        k
    }

    /// A copy of the ball along a throw (100074f0), turned as the throw, at `at`: the weapon's model (its size ·
    /// 0.001 times its scale times 1000, turned about Z (0: no throw rolls), X by the pitch and Y by the turn) added
    /// to the effects' draws (0xe8c with flag 0), its alpha `alpha` / 128 ([`add_copy`]). (The screen matrix products
    /// and the packet are never read; the texture bases set are put back.)
    fn ball_copy(
        &mut self,
        t: &Toolkit,
        od: &mut OverdriveState,
        h: &Host,
        th: &Throw,
        at: [f32; 4],
        alpha: i32,
    ) {
        use super::BodyCopyDraw;
        let Some(api) = h.api.as_deref() else { return };
        let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
        let Some(body) = api.body_key(weapon) else { return };
        let mut m = super::overdrives::sized_body_matrix(api, weapon, [th.turn[0], th.turn[1], 0.0], 1000.0);
        m[12..16].copy_from_slice(&at);
        let copy = BodyCopyDraw {
            body,
            thing: th.number as u32,
            matrix: m,
            alpha: alpha as f32 * 0.007_812_5,
            depth_only: false,
            parts: false,
            cut: None,
        };
        let last_alpha = &mut self.reels(od).copy_alpha;
        add_copy(&mut self.render, last_alpha, copy);
    }

    /// 10006e10 with its callers' settings (10003bb0 / 100040d0): the ribbon's shape (the group's second list,
    /// entry 10), its frames playing from −1 (0x200 to the next), grey to clear, widths 1 to 1, the turns' seed
    /// rand() & 0xffff, no place set; then the callers' step 1.0, tail width 0.5 and head alpha 0x40.
    fn ribbon_set_up(&self, rand: i32) -> Ribbon {
        let mut r = Ribbon {
            shape: self.space.u32(self.env.lists[1] + if self.rf().second { 0x2c } else { 0x28 }),
            animating: true,
            frame: -1,
            frame_time: 0x200,
            colour_from: [0x80; 4],
            colour_to: [0; 4],
            width_from: 1.0,
            width_to: 1.0,
            seed: rand as u32 & 0xffff,
            ..Ribbon::default()
        };
        r.spacing = 1.0;
        r.width_to = 0.5;
        r.colour_from[3] = 0x40;
        r
    }

    /// The ribbon drawn (10006ea0) with `at` its newest place and `count` sprites, each of the 0.2 unit matrix
    /// (the callers' 0x3ac with 0.2 down the diagonal): the place set; the shape's frame stepped (10001370);
    /// then from the newest place back, up to 32 set places, a sprite every step along the way (a place as far
    /// as the one before it starts none), each coloured from the head's colour to the tail's, sized from the
    /// head's width to the tail's, turned about Z by the seed's next value (·0x80d + 7, of 0xffff: (n −
    /// 0x7fff) · [1000d428] · [1000d488]), at its point through the camera matrix (0xb50), then through the
    /// screen matrix (0xb4c; the file's own: the trails of the other files stop at the camera), drawn
    /// (10007bb0) when its alpha is not 0: one render entry for the shape (0xc10(shape, 0)), the ribbon's
    /// frame, the blend of the frame its seed picks (the frame plus the seed modulo the frames). The seed is
    /// not kept: every frame turns the sprites alike. The special variant's (1000acd0) also takes a work matrix: the
    /// camera-space matrix 3 nearer, through the screen matrix (the parameters' +0x1c, so the entry is made with
    /// 0xc24's bit).
    pub(super) fn draw_ribbon(
        &mut self,
        r: &mut Ribbon,
        style: &RibbonStyle,
        count: i32,
        at: [f32; 4],
        view: &Mat,
        screen: &Mat,
    ) {
        use crate::chr::elements::{IDENTITY, apply4, mul, rot_z};
        let newest = r.head;
        r.places[newest] = at;
        r.placed[newest] = true;
        r.head = if newest + 1 > 0x1f { 0 } else { newest + 1 };
        let mut seed = r.seed;
        super::timeline::shape_frame_step(
            &self.space,
            r.shape,
            &mut r.animating,
            &mut r.frame,
            &mut r.frame_time,
        );
        let unit = style.unit;
        let frames = i32::from(self.space.u16(r.shape + 6) as i16);
        if frames < 1 {
            // (The file's idiv by the frames would fault.)
            log::error!("GAP: effect {}: the ribbon's shape {:#x} has no frames", self.magic, r.shape);
            return;
        }
        let mut idx = newest;
        let mut budget = 0x20;
        let (mut length, mut along) = (0.0f32, 0.0f32);
        let mut base = [0.0f32; 4];
        let mut delta = [0.0f32; 3];
        let mut draws = Vec::new();
        let mut i = 0;
        while i < count {
            let draw = if along < length {
                true
            } else {
                let prev = if idx == 0 { 0x1f } else { idx - 1 };
                along -= length;
                if !r.placed[prev] {
                    break;
                }
                base = r.places[idx];
                let q = r.places[prev];
                delta = [q[0] - base[0], q[1] - base[1], q[2] - base[2]];
                length =
                    f64::from(delta[1] * delta[1] + delta[0] * delta[0] + delta[2] * delta[2]).sqrt() as f32;
                idx = prev;
                budget -= 1;
                if budget < 1 {
                    break;
                }
                length != 0.0
            };
            if draw {
                seed = (seed.wrapping_mul(0x80d).wrapping_add(7)) & 0xffff;
                let colour: [u8; 4] = std::array::from_fn(|c| {
                    ((i32::from(r.colour_from[c]) * (count - i) + i32::from(r.colour_to[c]) * i) / count)
                        as u8
                });
                let p = if along < length {
                    let f = along / length;
                    along += r.spacing;
                    [f * delta[0] + base[0], f * delta[1] + base[1], f * delta[2] + base[2]]
                } else {
                    [base[0], base[1], base[2]]
                };
                let k = (i + 1) as f32 / count as f32;
                let size = (1.0 - k) * r.width_from + r.width_to * k;
                let mut sized = IDENTITY;
                sized[0] = unit * size;
                sized[5] = unit * size;
                sized[10] = unit * size;
                let mut matrix =
                    rot_z(&sized, (seed as i32 - 0x7fff) as f32 * style.turns[0] * style.turns[1]);
                matrix[12..16].copy_from_slice(&apply4(view, [p[0], p[1], p[2], 1.0]));
                let place = [matrix[12], matrix[13], matrix[14], matrix[15]];
                let work_matrix = style.nearer.then(|| {
                    let mut nearer = matrix;
                    nearer[14] -= 3.0;
                    mul(screen, &nearer)
                });
                let matrix = if style.screen { mul(screen, &matrix) } else { matrix };
                if colour[3] != 0 {
                    let mut picked = i32::from(r.frame) + seed as i32 % frames;
                    if frames <= picked {
                        picked -= frames;
                    }
                    let record = r.shape.wrapping_add(((picked + 2) * 8) as u32);
                    let sprites = r.shape.wrapping_add(self.space.u16(record) as i16 as i32 as u32);
                    let blend = self.space.u8(sprites.wrapping_add(self.space.u32(sprites + 4)) + 4);
                    draws.push(super::RenderCall::Sprite(Box::new(super::SpriteDraw {
                        index: if style.keyed { (r.head as u32) << 16 | i as u32 } else { 0 },
                        shape: r.shape,
                        frame: r.frame as u16,
                        param_flags: 0,
                        colour,
                        matrix,
                        work_matrix,
                        create: super::programs::blend_state(blend) | u32::from(work_matrix.is_some()),
                    })));
                    // 0x96c, 0x970: an octagon of the picture behind, drawn out along the world's Z.
                    if let Some(wider) = style.bends {
                        let mut level = *view;
                        level[12..16].copy_from_slice(&[0.0, 0.0, 0.0, 0.0]);
                        let shift = apply4(&level, [0.0, 0.0, 1.0, 1.0]);
                        draws.push(super::RenderCall::ShapeDistort(Box::new(super::ShapeDistortDraw {
                            object: (r.head as u32 + 160_000) << 8 | i as u32,
                            ref_index: u32::MAX,
                            place,
                            screen: *screen,
                            shift: [shift[0], shift[1], shift[2], 0.0],
                            size: [size * wider; 2],
                            colour: [136.0, 120.0, 128.0, 128.0],
                            solid_rim: false,
                            mode: None,
                        })));
                    }
                }
            }
            i += 1;
        }
        self.render.extend(draws);
    }

    /// The reels' ribbons.
    fn reel_ribbon(&self) -> RibbonStyle {
        RibbonStyle {
            unit: 0.2,
            turns: [self.reel_f32(0x1000_d428), self.reel_f32(0x1000_d488)],
            screen: true,
            nearer: self.rf().second,
            ..RibbonStyle::default()
        }
    }

    /// One spark of the sprite pool at `at` moved ±2 in x and z: drifting sideways, rising, falling back, turned
    /// at random; its size (1 + op_random(0.2)) times its own.
    fn spark(&mut self, pool: &mut super::timeline::SpritePool, h: &mut Host, at: [f32; 4], k: &Spark) {
        let Some(i) = pool.take() else { return };
        let x = self.reel_random(h, 2.0);
        let z = self.reel_random(h, 2.0);
        let vx = self.reel_random(h, k.side);
        let rise = self.reel_unit(h, k.rise) + k.lift;
        let vy = if k.down { rise } else { -rise };
        let vz = self.reel_random(h, k.side);
        let angle = self.reel_random(h, std::f32::consts::PI);
        let size = self.reel_random(h, 0.2);
        let s = &mut pool.sprites[i];
        s.shape = k.shape;
        s.frame = -1;
        s.frame_time = 0x200;
        s.animating = true;
        s.position = [at[0] + x, at[1], at[2] + z, 1.0];
        s.velocity = [vx, vy, vz];
        s.angle = angle;
        s.acceleration = [0.0, k.fall, 0.0];
        s.damping = 1.0;
        s.life = k.life;
        s.fade_frames = k.fade;
        if let Some(a) = k.from_alpha {
            s.colour_from[3] = a;
        }
        if let Some(c) = k.to {
            s.colour_to = c;
        }
        s.scale = (size + 1.0) * k.size;
    }

    /// The trail of sparks behind the ball by its variant (10003170 / 10003450 / 10003730; variant 1 none): the
    /// shapes from the file's shape table (OEF2 kind 9 entry 0) and the group's second list; some only on the
    /// main loop's every fourth or eighth frame. The special variant's (10007300 / 100075e0 / 100078c0): variant 2's
    /// shapes the next ones of the list, variant 3 one spark that goes down.
    fn ball_sparks(&mut self, od: &mut OverdriveState, h: &mut Host, at: [f32; 4]) {
        let variant = self.reels(od).variant;
        let count = h.api.as_deref().map_or(0, |a| a.loop_count());
        let list = self.env.lists[1];
        let shape = |e: &Effect, off: u32| e.space.u32(list + off);
        let second = self.rf().second;
        let sparks: Vec<Spark> = match variant {
            0 => {
                let mut v = vec![Spark {
                    shape: super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 0),
                    side: 0.1,
                    rise: 0.5,
                    lift: 0.0,
                    fall: 0.01,
                    size: 0.025,
                    life: 32,
                    fade: 32,
                    from_alpha: None,
                    to: Some([0x80, 0x80, 0x80, 0]),
                    down: false,
                }];
                if count & 3 == 0 {
                    v.push(Spark {
                        shape: shape(self, 0x18),
                        side: 0.25,
                        rise: 0.25,
                        lift: 0.0,
                        fall: 0.01,
                        size: 0.1,
                        life: -1,
                        fade: 0,
                        from_alpha: None,
                        to: None,
                        down: false,
                    });
                }
                v
            }
            2 => {
                let mut v = vec![Spark {
                    shape: shape(self, if second { 4 } else { 0 }),
                    side: 0.1,
                    rise: 0.1,
                    lift: 0.2,
                    fall: 0.01,
                    size: 0.2,
                    life: -1,
                    fade: 0,
                    from_alpha: None,
                    to: Some([0x8c, 0x96, 0xb4, 0x18]),
                    down: false,
                }];
                if count & 7 == 0 {
                    v.push(Spark {
                        shape: shape(self, if second { 0x34 } else { 0x30 }),
                        side: 0.25,
                        rise: 0.5,
                        lift: 0.0,
                        fall: 0.025,
                        size: 0.02,
                        life: -1,
                        fade: 0,
                        from_alpha: None,
                        to: None,
                        down: false,
                    });
                }
                v
            }
            3 if count & 3 == 0 && second => vec![Spark {
                shape: shape(self, 0x28),
                side: 0.1,
                rise: 0.05,
                lift: 0.1,
                fall: -0.01,
                size: 0.02,
                life: 32,
                fade: 32,
                from_alpha: Some(0xa0),
                to: Some([0x80, 0x80, 0x80, 0]),
                down: true,
            }],
            3 if count & 3 == 0 => vec![
                Spark {
                    shape: shape(self, 0x40),
                    side: 0.25,
                    rise: 0.5,
                    lift: 0.5,
                    fall: 0.05,
                    size: 0.08,
                    life: 32,
                    fade: 32,
                    from_alpha: Some(0xa0),
                    to: Some([0x80, 0x80, 0x80, 0]),
                    down: false,
                },
                Spark {
                    shape: shape(self, 0x44),
                    side: 0.1,
                    rise: 0.3,
                    lift: 0.2,
                    fall: 0.01,
                    size: 0.1,
                    life: -1,
                    fade: 0,
                    from_alpha: None,
                    to: Some([0xa0, 0xc8, 0xb4, 0x40]),
                    down: false,
                },
            ],
            _ => Vec::new(),
        };
        if sparks.is_empty() {
            return;
        }
        let Some(mut pool) = od.sprites.take() else { return };
        // The second spark only when the first was had (a full pool ends them).
        for k in &sparks {
            let before = pool.sprites.iter().filter(|s| s.live).count();
            self.spark(&mut pool, h, at, k);
            if pool.sprites.iter().filter(|s| s.live).count() == before {
                break;
            }
        }
        od.sprites = Some(pool);
    }

    /// 100030d0: the variant (register 0); its glow part [1000e05c] at the weapon each frame (10007860), turned by
    /// the facing, 0.1; variant 2 also part 10 (callback frame 0x14, 0.06; the special variant's 9) by the weapon's
    /// matrix (10002f90, mode 2), which is then the part kept.
    fn ball_glow(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let variant = od.script.registers[0];
        let facing = self.reels(od).facing;
        let record = self.space.u32(self.rf().glow_parts + variant * 4);
        let scale = self.reel_f32(0x1000_d450);
        let mut k = self.reel_part(t, h, record, scale, 0, None);
        t.frame.parts[k].turn[1] = facing;
        t.frame.parts[k].each_frame = Some(Callback::WeaponPlace);
        if variant == 2 {
            let scale = self.reel_f32(0x1000_d444);
            let second = if self.rf().second { 9 } else { 10 };
            k = self.reel_part(t, h, second, scale, 0x14, None);
            t.frame.parts[k].each_frame = Some(Callback::WeaponMatrix);
            t.frame.parts[k].mode = 2;
        }
        let g = self.reels(od);
        g.variant = variant;
        g.weapon_part = Some(k);
    }

    /// 10003bb0: variant 0 the ribbon set up (+0x59b0: 16 sprites, run down after the trail); every variant
    /// but 1 the trail of sparks for 0x71 frames (task 10003a20).
    fn ball_trail(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if self.reels(od).variant == 0 {
            let ribbon = self.ribbon_set_up(h.crt.rand());
            let g = self.reels(od);
            g.ribbon = ribbon;
            g.ribbon_left = 0x10;
        }
        let g = self.reels(od);
        if g.variant != 1 {
            g.trail_left = 0x71;
            t.frame.tasks.add(0, Job::ReelBallTrail);
        }
    }

    /// 10003a20 (each frame): the trail's frames down; while they last the sparks at the weapon (its place
    /// kept), then variant 0's ribbon runs down at the place kept; variant 0 draws its ribbon each frame.
    pub(super) fn reel_ball_trail(&mut self, t: &mut Toolkit, h: &mut Host) -> super::sdk::TaskEnd {
        use super::sdk::TaskEnd;
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let g = self.reels(&mut od);
        if g.trail_left > 0 {
            g.trail_left -= 1;
        }
        let weapon = self.weapon_place(t, h);
        let g = self.reels(&mut od);
        let variant = g.variant;
        let at = if g.trail_left < 1 {
            if variant != 0 || g.ribbon_left < 1 {
                t.overdrive = Some(od);
                return TaskEnd::Free;
            }
            g.ribbon_left -= 1;
            Some(g.trail_place)
        } else if let Some(at) = weapon {
            self.ball_sparks(&mut od, h, at);
            self.reels(&mut od).trail_place = at;
            Some(at)
        } else {
            None
        };
        if variant == 0
            && let Some(at) = at
        {
            let g = self.reels(&mut od);
            let (mut ribbon, count) = (g.ribbon, g.ribbon_left);
            self.draw_ribbon(&mut ribbon, &self.reel_ribbon(), count, at, &h.view, &h.screen);
            self.reels(&mut od).ribbon = ribbon;
        }
        t.overdrive = Some(od);
        TaskEnd::Keep
    }

    /// 10003c60: the glow part freed; the flash part [1000ee4c] (0.2) at the weapon, turned by the facing, its
    /// origin (0, 3, −3).
    fn ball_flash(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        if let Some(k) = self.reels(od).weapon_part {
            self.free_sdk_part(&mut t.frame, h, k);
        }
        let g = self.reels(od);
        let (variant, facing) = (g.variant, g.facing);
        let record = self.space.u32(self.rf().flash_parts + variant * 4);
        let scale = self.reel_f32(0x1000_d45c);
        let at = self.weapon_place(t, h);
        let k = self.reel_part(t, h, record, scale, 0, None);
        let p = &mut t.frame.parts[k];
        if let Some(at) = at {
            p.offset = at;
        }
        p.turn[1] = facing;
        p.origin[1] = 3.0;
        p.origin[2] = -3.0;
    }

    /// 100040d0: one throw per hit of the result played, from the weapon to the target's point 0x10 (the actor's
    /// for −1): pitched and turned along the way, distance / 6 frames (1 for a negative count), variant 0 its
    /// ribbon set up; its ball part [1000eac8] (scale [1000eaa0]) so turned; its task (10003e40). Then the
    /// weapon hidden and faded out at once.
    fn throws(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, set: ThrowSet) {
        let g = self.reels(od);
        let entry = g.playing.and_then(|n| g.results.get(n)).cloned().unwrap_or_default();
        let variant = g.variant;
        let start = self.weapon_place(t, h).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let (ball, ball_scale, ..) = set.tables(self.rf(), variant);
        let record = self.space.u32(ball);
        let scale = self.file_f32(ball_scale);
        let mut throws = Vec::new();
        for n in 0..usize::from(entry.hits) {
            let target = entry.targets.get(n).copied().unwrap_or(-1);
            let Some(api) = h.api.as_deref() else { break };
            let handle = if target == -1 {
                t.frame.targets.attacker_handle
            } else {
                t.frame.targets.handle(i32::from(target))
            };
            let p = api.chr_point(handle, 0x10);
            let end = [p[0], p[1], p[2], 1.0];
            let (dx, dy, dz) = (end[0] - start[0], end[1] - start[1], end[2] - start[2]);
            let pitch = dy.atan2((dz * dz + dx * dx).sqrt());
            let turn = wrap(4.712_389 - dz.atan2(dx));
            let dist =
                ((start[1] - end[1]).powi(2) + (start[0] - end[0]).powi(2) + (start[2] - end[2]).powi(2))
                    .sqrt();
            // Element: distance / 6 (1000d494); status: distance · 0.125 (1000d458).
            let frames = match set {
                ThrowSet::Element => (dist / self.reel_f32(0x1000_d494)) as i32,
                ThrowSet::Status | ThrowSet::Ten | ThrowSet::Hits => {
                    (dist * self.reel_f32(0x1000_d458)) as i32
                }
            };
            let frames = if frames < 0 { 1 } else { frames };
            // Variant 0's ribbon (the block's +0x2c0: 16 sprites, run down after it lands).
            let ribbon = (set == ThrowSet::Element && variant == 0).then(|| self.ribbon_set_up(h.crt.rand()));
            let k = self.reel_part(t, h, record, scale, 0, None);
            t.frame.parts[k].turn = [pitch, turn, 0.0];
            throws.push(Throw {
                start,
                end,
                turn: [pitch, turn],
                left: frames,
                frames,
                ribbon_left: if ribbon.is_some() { 0x10 } else { 0 },
                ribbon: ribbon.unwrap_or_default(),
                target,
                number: n,
                part: Some(k),
                set,
                ..Throw::default()
            });
            t.frame.tasks.add(0, Job::ReelThrow(n));
        }
        let g = self.reels(od);
        g.thrown = throws.len();
        g.landed = 0;
        g.throws = throws;
        if let Some(api) = h.api.as_deref_mut() {
            let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
            api.hide_effect(weapon, true);
            api.chr_transparency(weapon, 0.0, 1);
        }
    }

    /// 10003e40 (a throw, each frame): its frames down; the ball from the start to the end by them, its sparks
    /// and copies, its part there; at 0 it lands (10003d30) and its part is freed; variant 0 then runs its
    /// ribbon down at the end, the others are done (+0x5c0c up).
    pub(super) fn reel_throw(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> super::sdk::TaskEnd {
        use super::sdk::TaskEnd;
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let g = self.reels(&mut od);
        let variant = g.variant;
        let Some(th) = g.throws.get_mut(n) else {
            t.overdrive = Some(od);
            return TaskEnd::Free;
        };
        if th.set == ThrowSet::Hits {
            t.overdrive = Some(od);
            return self.storm_throw(t, h, n);
        }
        if th.left > 0 {
            th.left -= 1;
        }
        if th.set == ThrowSet::Ten {
            let th = *th;
            let at = lerp_to(th.start, th.end, th.left as f32 / th.frames as f32);
            self.ball_copy(t, &mut od, h, &th, at, 0x80);
            if let Some(p) = th.part {
                t.frame.parts[p].offset = at;
            }
            if th.left < 1 {
                self.ten_lands(t, &od, h, &th);
                if let Some(p) = th.part {
                    self.free_sdk_part(&mut t.frame, h, p);
                }
                self.reels(&mut od).landed += 1;
                t.overdrive = Some(od);
                return TaskEnd::Free;
            }
            t.overdrive = Some(od);
            return TaskEnd::Keep;
        }
        if th.set == ThrowSet::Status {
            // 10004750: the ball from the start to the end by its frames left, its copies, its part there; at
            // under 1 it lands (10004640), its part freed, the landed count up and the task done.
            let k = th.left as f32 / th.frames as f32;
            let r = 1.0 - k;
            let at = [
                th.end[0] * r + th.start[0] * k,
                th.end[1] * r + th.start[1] * k,
                th.end[2] * r + th.start[2] * k,
                1.0,
            ];
            let th = *th;
            self.ball_copy(t, &mut od, h, &th, at, 0x80);
            if let Some(p) = th.part {
                t.frame.parts[p].offset = at;
            }
            if th.left < 1 {
                self.ball_lands(t, h, &th, variant);
                if let Some(p) = th.part {
                    self.free_sdk_part(&mut t.frame, h, p);
                }
                self.reels(&mut od).landed += 1;
                t.overdrive = Some(od);
                return TaskEnd::Free;
            }
            t.overdrive = Some(od);
            return TaskEnd::Keep;
        }
        let ribbon_at = if th.left < 0 {
            if th.ribbon_left < 1 {
                g.landed += 1;
                t.overdrive = Some(od);
                return TaskEnd::Free;
            }
            th.ribbon_left -= 1;
            th.end
        } else {
            let k = th.left as f32 / th.frames as f32;
            let r = 1.0 - k;
            let at = [
                th.end[0] * r + th.start[0] * k,
                th.end[1] * r + th.start[1] * k,
                th.end[2] * r + th.start[2] * k,
                1.0,
            ];
            let th = *th;
            let (left, part) = (th.left, th.part);
            self.ball_sparks(&mut od, h, at);
            self.ball_copy(t, &mut od, h, &th, at, 0x80);
            if let Some(p) = part {
                t.frame.parts[p].offset = at;
            }
            if left == 0 {
                let th = self.reels(&mut od).throws[n];
                self.ball_lands(t, h, &th, variant);
                if let Some(p) = part {
                    self.free_sdk_part(&mut t.frame, h, p);
                }
                let g = self.reels(&mut od);
                if variant != 0 {
                    g.landed += 1;
                    t.overdrive = Some(od);
                    return TaskEnd::Free;
                }
                g.throws[n].left -= 1;
            }
            at
        };
        // Variant 0: the throw's ribbon at the place (the end once it has landed).
        if variant == 0 {
            let th = &self.reels(&mut od).throws[n];
            let (mut ribbon, count) = (th.ribbon, th.ribbon_left);
            self.draw_ribbon(&mut ribbon, &self.reel_ribbon(), count, ribbon_at, &h.view, &h.screen);
            self.reels(&mut od).throws[n].ribbon = ribbon;
        }
        t.overdrive = Some(od);
        TaskEnd::Keep
    }

    /// 10003d30 (element; status 10004640 by its own tables): the hit part [1000eec8] (0.2) at the throw's end, pitched and turned as it, its value the
    /// target's slot (the actor's for −1) whose hits land on its first frame (1000ab90); the first throw's sound
    /// there ([1000efc0] of the reels' OEF2, 0x100); the pad's vibration (channel 7, OEF2 kind 9 entry 1).
    fn ball_lands(&mut self, t: &mut Toolkit, h: &mut Host, th: &Throw, variant: u32) {
        let (_, _, hit, hit_scale, sounds) = th.set.tables(self.rf(), variant);
        let record = self.space.u32(hit);
        let scale = self.reel_f32(hit_scale);
        let slot = if th.target == -1 {
            t.frame.targets.attacker
        } else {
            t.frame.targets.slots.get(th.target as usize).copied().unwrap_or(0xff)
        };
        let k = self.reel_part(t, h, record, scale, 0, Some(Callback::TargetHits));
        let p = &mut t.frame.parts[k];
        p.offset = th.end;
        p.turn[0] = th.turn[0];
        p.turn[1] = th.turn[1];
        p.value = u32::from(slot);
        let at = p.offset;
        let sound = (th.number == 0).then(|| {
            let n = self.space.u32(sounds);
            super::sdk::EffectSound::of(
                &self.space,
                super::relocate::oef2_get(&self.space, self.rf().reel_oef2, 6, n),
            )
        });
        let table = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 1);
        let bytes = super::sdk::vibration_bytes(&self.space, table, 1);
        if let Some(api) = h.api.as_deref_mut() {
            if let Some(sound) = sound {
                api.sound_play(sound, at, 0x100);
            }
            api.vibration(7, 1, bytes);
        }
    }
}

/// The point `k` of the way back from `end` to `start` (start · k + end · (1 − k)), w 1.
fn lerp_to(start: [f32; 4], end: [f32; 4], k: f32) -> [f32; 4] {
    let r = 1.0 - k;
    [start[0] * k + r * end[0], start[1] * k + r * end[1], start[2] * k + r * end[2], 1.0]
}

/// The pitch (atan2 of the rise over the level distance) and turn (3π/2 less the level heading, wrapped) along
/// `d`.
fn heading(d: [f32; 3]) -> (f32, f32) {
    let pitch = d[1].atan2((d[2] * d[2] + d[0] * d[0]).sqrt());
    (pitch, wrap(4.712_389 - d[2].atan2(d[0])))
}

/// A matrix turned by `pitch` about X then `turn` about Y (unit, 0x520, 0x524) applied to `v` (0x394).
fn turned(pitch: f32, turn: f32, v: [f32; 4]) -> [f32; 4] {
    use crate::chr::elements::{IDENTITY, apply4, rot_x, rot_y};
    apply4(&rot_y(&rot_x(&IDENTITY, pitch), turn), v)
}

// ---- Three 10s and the hits storms. ----

impl Effect {
    /// 100065e0: three throws from the weapon to round the targets' centre (10007d80: their places' mean, its
    /// height the first target's ground): 25 above it, then 40 to either side (±15 deep at random), turned by
    /// the facing; distance / 10 frames (the first two more); ball part 0x27 (0.08) so turned; each its task
    /// (10006330). Then three thrown, none landed, the weapon's part freed, the weapon hidden and faded out. The
    /// special variant's (1000a430): the centre at the targets' mean height, 15 above it and 10 below at the
    /// sides, part 3.
    fn ten_throws(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let start = self.weapon_place(t, h).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        let facing = self.reels(od).facing;
        let mut centre = [0.0f32; 4];
        if let Some(api) = h.api.as_deref() {
            let n = t.frame.targets.slots.len();
            let mut sum = [0.0f32; 3];
            for i in 0..n {
                let p = api.chr_position(t.frame.targets.handle(i as i32));
                for c in 0..3 {
                    sum[c] += p[c];
                }
            }
            centre = [sum[0] / n as f32, sum[1] / n as f32, sum[2] / n as f32, 1.0];
            if !self.rf().second {
                centre[1] = api.chr_ground(t.frame.targets.handle(0));
            }
        }
        let scale = self.reel_f32(0x1000_d44c);
        let (above, beside, part) = if self.rf().second { (-15.0, 10.0, 3) } else { (-25.0, 0.0, 0x27) };
        let mut throws = Vec::new();
        for k in 0..3usize {
            let off = match k {
                0 => [0.0, above, 0.0, 1.0],
                1 => [40.0, beside, self.reel_random(h, 15.0), 1.0],
                _ => [-40.0, beside, self.reel_random(h, 15.0), 1.0],
            };
            let o = super::overdrives::turned_by(facing, off);
            let end = [centre[0] + o[0], centre[1] + o[1], centre[2] + o[2], 1.0];
            let (pitch, turn) = heading([end[0] - start[0], end[1] - start[1], end[2] - start[2]]);
            let dist =
                ((start[1] - end[1]).powi(2) + (start[0] - end[0]).powi(2) + (start[2] - end[2]).powi(2))
                    .sqrt();
            let mut frames = (dist / 10.0) as i32;
            if frames < 0 {
                frames = 1;
            }
            if k == 0 {
                frames += 2;
            }
            let p = self.reel_part(t, h, part, scale, 0, None);
            t.frame.parts[p].turn = [pitch, turn, 0.0];
            throws.push(Throw {
                start,
                end,
                turn: [pitch, turn],
                left: frames,
                frames,
                number: k,
                part: Some(p),
                set: ThrowSet::Ten,
                ..Throw::default()
            });
            t.frame.tasks.add(0, Job::ReelThrow(k));
        }
        let g = self.reels(od);
        g.throws = throws;
        g.thrown = 3;
        g.landed = 0;
        if let Some(k) = g.weapon_part {
            self.free_sdk_part(&mut t.frame, h, k);
        }
        if let Some(api) = h.api.as_deref_mut() {
            let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
            api.hide_effect(weapon, true);
            api.chr_transparency(weapon, 0.0, 1);
        }
    }

    /// 10006330's landing: the first ball lands every hit of the result (0x3bc on each target), the vibration
    /// (channel 7, entry 2) and the sound (kind 6 entry 0x12) at its end, with part 0x19 (the special
    /// variant's: part 4); the others part 4; the part (0.4) at the end 0.5 higher, turned by the facing.
    fn ten_lands(&mut self, t: &mut Toolkit, od: &OverdriveState, h: &mut Host, th: &Throw) {
        let record = if th.number == 0 {
            let g = od.reels.as_deref();
            let entry = g.and_then(|g| g.playing.and_then(|n| g.results.get(n))).cloned().unwrap_or_default();
            let table = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 1);
            let bytes = super::sdk::vibration_bytes(&self.space, table, 2);
            let sound = super::sdk::EffectSound::of(
                &self.space,
                super::relocate::oef2_get(&self.space, self.rf().reel_oef2, 6, 0x12),
            );
            let attacker = t.frame.targets.attacker;
            if let Some(api) = h.api.as_deref_mut() {
                // A target of −1 (the actor) reads past the list in the original (the byte taken unsigned).
                for &target in entry.targets.iter().take(usize::from(entry.hits)) {
                    let slot = if target == -1 {
                        attacker
                    } else {
                        t.frame.targets.slots.get(target as usize).copied().unwrap_or(0xff)
                    };
                    api.set_damage_all(attacker, i32::from(slot), 0);
                }
                api.vibration(7, 2, bytes);
                api.sound_play(sound, th.end, 0x100);
            }
            if self.rf().second { 4 } else { 0x19 }
        } else {
            4
        };
        let facing = od.reels.as_deref().map_or(0.0, |g| g.facing);
        let k = self.reel_part(t, h, record, self.reel_f32(0x1000_d460), 0, None);
        let p = &mut t.frame.parts[k];
        p.offset = th.end;
        p.offset[1] -= 0.5;
        p.turn[1] = facing;
    }

    /// 10005bd0 (the timeline's callback): after its wait, a ball for the next hit: from the weapon, or from 16
    /// above the actor moved ±5 / ±2 at random (turned by the facing); to the target's point 0x10 (from above:
    /// moved ±4 each way); pitched and turned along the way, 1 + distance / 10 frames; its task (10005470). The
    /// next waits 4–11 frames (the master random, signed, mod 8, + 4); after the last the actor's part fades out
    /// over 60 frames (10005b70) and the timeline goes on.
    fn storm_ball(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let g = self.reels(od);
        if g.hit_delay > 0 {
            g.hit_delay -= 1;
            return;
        }
        let (from_weapon, place, facing, n) = (g.from_weapon, g.place, g.facing, g.hit_next);
        let entry = g.playing.and_then(|i| g.results.get(i)).cloned().unwrap_or_default();
        let mut start = if from_weapon { self.weapon_place(t, h).unwrap_or(place) } else { place };
        if !from_weapon {
            let x = self.reel_random(h, 5.0);
            let y = self.reel_random(h, 2.0) - self.reel_f32(0x1000_d4a4);
            let o = turned(0.0, facing, [x, y, 0.0, 1.0]);
            start = [start[0] + o[0], start[1] + o[1], start[2] + o[2], 1.0];
        }
        let target = entry.targets.get(n).copied().unwrap_or(-1);
        let handle = t.frame.targets.handle(i32::from(target));
        let p = h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(handle, 0x10));
        let mut end = [p[0], p[1], p[2], 1.0];
        if !from_weapon {
            for c in 0..3 {
                end[c] += self.reel_random(h, 4.0);
            }
        }
        let (pitch, turn) = heading([end[0] - start[0], end[1] - start[1], end[2] - start[2]]);
        let dist =
            ((start[1] - end[1]).powi(2) + (start[0] - end[0]).powi(2) + (start[2] - end[2]).powi(2)).sqrt();
        let mut frames = 1 - (dist / -10.0) as i32;
        if frames < 0 {
            frames = 1;
        }
        let g = self.reels(od);
        if g.throws.len() <= n {
            g.throws.resize(n + 1, Throw::default());
        }
        g.throws[n] = Throw {
            start,
            end,
            turn: [pitch, turn],
            left: frames,
            frames,
            target,
            number: n,
            set: ThrowSet::Hits,
            ..Throw::default()
        };
        t.frame.tasks.add(0, Job::ReelThrow(n));
        let r = h.master_random() as i32 % 8;
        let g = self.reels(od);
        g.hit_next += 1;
        g.hit_delay = r + 4;
        if g.hit_count <= g.hit_next {
            if let Some(k) = g.aura_part {
                let p = &mut t.frame.parts[k];
                p.each_frame = Some(Callback::FadeOut(0x3c));
                p.value = 0x3c;
            }
            od.script.state = ScriptState::Running;
        }
    }

    /// A hits storm's ball, each frame: its flight (10005470), its bounce away (10004f00) or its way back
    /// (10005220).
    fn storm_throw(&mut self, t: &mut Toolkit, h: &mut Host, n: usize) -> super::sdk::TaskEnd {
        use super::sdk::TaskEnd;
        let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
        let mut th = self.reels(&mut od).throws[n];
        let out = match th.stage {
            ThrowStage::Flight => self.storm_flight(t, &mut od, h, &mut th),
            ThrowStage::Bounce => self.storm_bounce(t, &mut od, h, &mut th),
            ThrowStage::Return => self.storm_return(t, &mut od, h, &mut th),
        };
        self.reels(&mut od).throws[n] = th;
        t.overdrive = Some(od);
        out
    }

    /// 10005470: the ball from the start to the end by its frames left (its copies drawn); at under 1 it lands
    /// (10004dd0); from the weapon the screen flashes (grey at half to none over 0x14 frames, blend 0x48) and
    /// the ball goes back (8 more frames, from the actor's point 0xb: 10005220); else it bounces away
    /// (10004f00, 0x28 frames): a random push (±1, up 3 ± 1, back 1 ± 2, never under 0.5) turned along its
    /// way, its spins at random.
    fn storm_flight(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        th: &mut Throw,
    ) -> super::sdk::TaskEnd {
        use super::sdk::TaskEnd;
        if th.left > 0 {
            th.left -= 1;
        }
        let at = lerp_to(th.start, th.end, th.left as f32 / th.frames as f32);
        self.ball_copy(t, od, h, th, at, 0x80);
        if th.left >= 1 {
            return TaskEnd::Keep;
        }
        self.storm_lands(t, od, h, th);
        if self.reels(od).from_weapon {
            od.fades.push(super::overdrives::Fade {
                from: [0x80, 0x80, 0x80, 0x80],
                to: [0x80, 0x80, 0x80, 0],
                delay: 0,
                left: 0x14,
                frames: 0x14,
                hold: 0,
                blend: 0x48,
            });
            t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
            th.frames += 8;
            th.left = th.frames;
            let p = h.api.as_deref().map_or([0.0; 4], |a| a.chr_point(t.frame.targets.attacker_handle, 0xb));
            th.start = [p[0], p[1], p[2], 1.0];
            th.stage = ThrowStage::Return;
            return TaskEnd::Keep;
        }
        th.start = at;
        // (The special variant's (100092b0): ±0.5, up 1 ± 0.5, back 0.5 ± 0.5, never under 0.25.)
        let (side, up, depth, least) =
            if self.rf().second { (0.5, 1.0, 0.05, 0.025) } else { (1.0, 3.0, 0.1, 0.05) };
        let spread = if self.rf().second { 0.05 } else { 0.2 };
        let x = self.reel_random(h, side);
        let y = -(self.reel_random(h, side) + up);
        let mut back = self.reel_random(h, spread) + depth;
        if back < least && -least < back {
            back = depth;
        }
        let z = -(back * 10.0);
        let v = turned(th.turn[0], th.turn[1], [x, y, z, 1.0]);
        th.velocity = [v[0], v[1], v[2], 1.0];
        let (pitch, turn) = heading([x, y, z]);
        let a = turned(pitch, turn, [0.0, 0.0, -0.7, 1.0]);
        th.away = [a[0], a[1], a[2], 1.0];
        th.end = th.velocity;
        th.speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        th.end[3] = th.speed;
        th.spin[0] = (self.reel_random(h, 0.1) + 0.05) * std::f32::consts::PI;
        th.spin[1] = (self.reel_unit(h, 0.1) + 0.05) * -std::f32::consts::PI;
        th.spin[2] = 0.0;
        th.left = 0x28;
        th.stage = ThrowStage::Bounce;
        TaskEnd::Keep
    }

    /// 10004dd0: the hit part (by the actor's weapon model: [1000edcc + (model − 0x4000) · 4], its scale the
    /// same at 1000ef04) at the end, pitched and turned as the ball, its value the target's slot whose hits
    /// land on its first frame; the vibration (channel 7, entry 1 from the weapon, else 0) and the sound (kind
    /// 6 entry 0xb from the weapon, else 0xd) at the end.
    fn storm_lands(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host, th: &Throw) {
        let model = h.api.as_deref().map_or(0, |a| a.weapon_model(t.frame.targets.attacker));
        let index = u32::from(model).wrapping_mul(4);
        let record = self.space.u32(index.wrapping_add(self.rf().weapon_hit_parts));
        let scale = self.file_f32(index.wrapping_add(self.rf().weapon_hit_scales));
        let slot = if th.target == -1 {
            t.frame.targets.attacker
        } else {
            t.frame.targets.slots.get(th.target as usize).copied().unwrap_or(0xff)
        };
        let k = self.reel_part(t, h, record, scale, 0, Some(Callback::TargetHits));
        let p = &mut t.frame.parts[k];
        p.offset = th.end;
        p.turn[0] = th.turn[0];
        p.turn[1] = th.turn[1];
        p.value = u32::from(slot);
        let from_weapon = self.reels(od).from_weapon;
        let table = super::relocate::oef2_entry(&self.space, self.layout.oef2, 9, 1);
        let n = u32::from(from_weapon);
        let bytes = super::sdk::vibration_bytes(&self.space, table, n);
        let entry = if from_weapon { 0xb } else { 0xd };
        let sound = super::sdk::EffectSound::of(
            &self.space,
            super::relocate::oef2_get(&self.space, self.rf().reel_oef2, 6, entry),
        );
        if let Some(api) = h.api.as_deref_mut() {
            api.vibration(7, n, bytes);
            api.sound_play(sound, th.end, 0x100);
        }
    }

    /// 10004f00 (0x28 frames): the ball falls (0.4 a frame more); at the actor's ground less 2 it bounces (up
    /// 0.75 of its speed, 0.95 of its sideways speed, which stops if it would carry it on the way it left), set
    /// back to the ground along its last step, its spins slowed by its speed; it spins; its copies fade over
    /// the last 0x14 frames; then it is done. The special variant's (10008f20) sinks (0.05 a frame more) and meets no
    /// ground.
    fn storm_bounce(
        &mut self,
        t: &Toolkit,
        od: &mut OverdriveState,
        h: &Host,
        th: &mut Throw,
    ) -> super::sdk::TaskEnd {
        use super::sdk::TaskEnd;
        if th.left > 0 {
            th.left -= 1;
        }
        let second = self.rf().second;
        let prev = th.start;
        th.velocity[1] += if second { 0.05 } else { 0.4 };
        th.start[0] += th.velocity[0];
        th.start[1] += th.velocity[1];
        th.start[2] += th.velocity[2];
        let floor = self.reels(od).place[1] - 2.0;
        if th.start[1] >= floor && !second {
            let ny = th.velocity[1] * -0.75;
            let nx = th.velocity[0] * 0.95;
            let nz = th.velocity[2] * 0.95;
            let mut v = [nx, ny, nz, th.end[3]];
            if 0.0 < ny {
                v[1] = 0.0;
            }
            if (th.away[0] >= 0.0) == (nx >= 0.0) {
                v[0] = 0.0;
            }
            if (th.away[2] >= 0.0) == (nz >= 0.0) {
                v[2] = 0.0;
            }
            th.end = v;
            th.velocity = v;
            if 0.0 < v[1] {
                let k = (th.start[1] - floor) / (th.start[1] - prev[1]);
                th.start[0] = (th.start[0] - prev[0]) * k + prev[0];
                th.start[2] = (th.start[2] - prev[2]) * k + prev[2];
            }
            th.start[1] = floor;
            let k = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt() / th.end[3];
            th.spin[0] *= k;
            th.spin[1] *= k;
        }
        th.turn[0] = wrap(th.spin[0] + th.turn[0]);
        th.turn[1] = wrap(th.spin[2] + th.turn[1]);
        let alpha = if th.left < 0x14 { th.left * 0x80 / 0x14 } else { 0x80 };
        self.ball_copy(t, od, h, th, th.start, alpha);
        if th.left < 1 {
            self.reels(od).hit_done += 1;
            return TaskEnd::Free;
        }
        TaskEnd::Keep
    }

    /// 10005220: the ball back from the hit to the actor's point 0xb (an arc 15 above it); 8 frames before, the
    /// actor's catch motion (motion list 1000eeb0) and 0x1f frames to hold (the special variant's 0x27); at 0 the weapon shown; then the ball
    /// at the actor's point 5 until the hold runs out, and it is done.
    fn storm_return(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        th: &mut Throw,
    ) -> super::sdk::TaskEnd {
        use super::sdk::TaskEnd;
        if th.left > 0 {
            th.left -= 1;
            if th.left == 8 {
                let f = &t.frame.targets;
                let handle = if f.actor {
                    f.handle(-1)
                } else {
                    h.api.as_deref().map_or(0, |a| a.chr_handle(f.attacker))
                };
                od.motions = super::overdrives::MotionSeq {
                    list: self.rf().catch_motions,
                    target: -1,
                    slot: f.attacker,
                    handle,
                    at: -1,
                    done: false,
                    wait: 1,
                    count: 0,
                    mode: u16::from(f.actor),
                };
                self.reels(od).hit_delay = if self.rf().second { 0x27 } else { 0x1f };
            }
            if th.left == 0 {
                if let Some(api) = h.api.as_deref_mut() {
                    let weapon = api.weapon_handle(t.frame.targets.attacker, 0);
                    api.hide_effect(weapon, false);
                }
            }
        }
        if th.left < 1 {
            self.reels(od).hit_delay -= 1;
        } else {
            let back = th.left as f32 / th.frames as f32;
            let gone = 1.0 - back;
            let at = [
                th.start[0] * gone + th.end[0] * back,
                gone * back * 2.0 * (th.start[1] - 15.0)
                    + gone * gone * th.start[1]
                    + back * back * th.end[1],
                th.start[2] * gone + th.end[2] * back,
                1.0,
            ];
            self.ball_copy(t, od, h, th, at, 0x80);
            return TaskEnd::Keep;
        }
        let g = self.reels(od);
        if g.hit_delay < 1 {
            g.hit_done += 1;
            return TaskEnd::Free;
        }
        TaskEnd::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The copies' matrices and alphas as the file's own code sets them (re/tools/emu/reel_copies.py: 100074f0 and
    /// 10007410 of both builds).
    #[test]
    fn the_balls_copies_are_the_files() {
        use super::super::{BodyCopyDraw, RenderCall};
        let m = super::super::overdrives::sized_matrix(0.9, [1.1, 1.2, 1.3], [1.3, -0.7, 0.0], 1000.0);
        let file = [
            [7.571_938_6e-1, 0.0, 6.377_755_4e-1],
            [-6.704_005e-1, 2.888_987_9e-1, 7.959_275_8e-1],
            [-2.016_231_9e-1, -1.127_363_2, 2.393_755e-1],
        ];
        for (r, row) in file.iter().enumerate() {
            for (c, v) in row.iter().enumerate() {
                assert!((m[r * 4 + c] - v).abs() < 1e-5, "{r} {c}: {} {v}", m[r * 4 + c]);
            }
        }
        let drawn = |own: &[f32]| -> Vec<f32> {
            let (mut render, mut last) = (Vec::new(), 0.0);
            for &alpha in own {
                let copy = BodyCopyDraw {
                    body: 1,
                    thing: 0,
                    matrix: m,
                    alpha,
                    depth_only: false,
                    parts: false,
                    cut: None,
                };
                add_copy(&mut render, &mut last, copy);
            }
            let alpha = |c: &RenderCall| if let RenderCall::BodyCopy(d) = c { d.alpha } else { -1.0 };
            render.iter().map(alpha).collect()
        };
        assert_eq!(drawn(&[1.0, 0.5, 0.148_437_5]), [1.0, 0.5, 1.0]);
        assert_eq!(drawn(&[0.148_437_5]), [1.0]);
        assert_eq!(drawn(&[0.5, 0.0, 0.25]), [0.5, 0.5, 1.0]);
        assert_eq!(drawn(&[0.0, 0.25]), [1.0, 1.0]);
        assert_eq!(drawn(&[1.0; 23]).len(), 21);
    }

    /// The reel files, loaded with all their programs.
    fn reel_files() -> Vec<(Effect, &'static ReelFile, aerugo_vfs::Vfs)> {
        let Some(inst) = aerugo_vfs::install_from_env() else { return Vec::new() };
        let mut out = Vec::new();
        for (magic, f) in &super::super::reel_files::REEL_FILES {
            let mut vfs = aerugo_vfs::Vfs::new();
            vfs.mount_install(&inst).unwrap();
            let file = vfs.read(&format!("FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&file).unwrap();
            let e = Effect::load(*magic, &dll).expect("the reel file loads");
            assert!(e.missing.is_empty(), "magic {magic}: programs missing: {:?}", e.missing);
            out.push((e, f, vfs));
        }
        out
    }

    /// Each reel file's reel game script names only ported functions, and its tables are where its code says.
    #[test]
    fn the_reel_game_script_names_ported_functions() {
        use super::super::overdrives::Overdrive;
        for (e, f, _) in reel_files() {
            let mut pc = f.main_script;
            loop {
                let op = e.space.u16(pc);
                let word = |k: u32| e.space.u32(pc + 4 * k);
                pc += match op {
                    0 | 37 => 4,
                    7 | 8 => {
                        assert!(Overdrive::Reels.handler(word(1)).is_some(), "function {:#x}", word(1));
                        8
                    }
                    12 => break,
                    _ => panic!("magic {}: opcode {op} at {pc:#x}", e.magic),
                };
            }
            assert_eq!(e.space.u32(f.sets + 3 * 4), 3, "magic {}", e.magic);
        }
    }

    /// Every result's script (kinds 1–0x11) of each reel file names only ported functions.
    #[test]
    fn every_result_script_names_ported_functions() {
        use super::super::overdrives::Overdrive;
        for (e, f, _) in reel_files() {
            let mut named = 0;
            for kind in 1..=0x11u32 {
                let mut pc = e.space.u32(f.result_scripts + kind * 4);
                loop {
                    let op = e.space.u16(pc);
                    pc = match op {
                        0 => pc + 4,
                        1 => e.space.u32(pc + 4),
                        7 | 8 => {
                            let at = e.space.u32(pc + 4);
                            assert!(Overdrive::Reels.handler(at).is_some(), "kind {kind}: function {at:#x}");
                            named += 1;
                            pc + 8
                        }
                        10 => pc + 8,
                        13 | 35 | 50 => pc + 12,
                        12 => break,
                        _ => panic!("magic {}: kind {kind}: opcode {op} at {pc:#x}", e.magic),
                    };
                }
            }
            assert!(named > 6 * 8);
            assert_eq!(e.space.u32(f.glow_parts + 4), 0x12);
            assert_eq!(e.file_f32(f.ball_scales + 12), 0.2);
        }
    }

    /// Every reel symbol's texture (OEF2 kind 2 by the symbols' table) names a file of the effect's HD folder —
    /// for the files the remaster plays (0565 and 0644, the command's own pair, keep them only in `tex1`, which the draw
    /// never names; the PC's language variant stays 0: magic_0697 and 0698).
    #[test]
    fn the_symbols_textures_are_files() {
        for (e, f, vfs) in reel_files() {
            if matches!(e.magic, 565 | 644) {
                continue;
            }
            for sym in 0..11u32 {
                let entry = e.space.u32(f.symbols + sym * 0xc);
                let Some(crate::ui2d::Image::Asset(path)) = e.reel_image(entry) else {
                    panic!("magic {}: symbol {sym}: no texture", e.magic)
                };
                assert!(vfs.read(&path).is_ok(), "symbol {sym}: {path}");
            }
        }
    }

    /// A ribbon sprite as the file's code draws it: the frame, the blend, the colour, the matrix.
    type RibbonSprite = (u16, u8, [u8; 4], [f32; 16]);

    #[rustfmt::skip]
    #[allow(clippy::excessive_precision)]
    const RIBBON_CALL_5: [RibbonSprite; 13] = [
        (2, 0x22, [128, 128, 128, 64], [55.336372, 16.601843, 0.0, 0.0, -17.787687, 51.64728, 0.0, 0.0, 396.80002, 396.80002, 0.096875004, 0.19375001, 86694.0, 84624.0, 120.25, 40.5]),
        (2, 0x33, [120, 120, 120, 60], [56.067253, -4.228483, 0.0, 0.0, 4.5305176, 52.329437, 0.0, 0.0, 384.0, 384.0, 0.09375, 0.1875, 86038.12, 83868.69, 120.12371, 40.247425]),
        (2, 0x22, [112, 112, 112, 56], [-53.920193, -6.5502234, 0.0, 0.0, 7.0180964, -50.325512, 0.0, 0.0, 371.2, 371.2, 0.090625, 0.18125, 85382.23, 83113.37, 119.99742, 39.994846]),
        (2, 0x11, [104, 104, 104, 52], [46.621925, -22.52886, 0.0, 0.0, 24.138063, 43.513798, 0.0, 0.0, 358.4, 358.4, 0.0875, 0.175, 84726.34, 82358.055, 119.87114, 39.74227]),
        (2, 0x11, [96, 96, 96, 48], [-3.6467547, 47.12725, 0.0, 0.0, -50.493484, -3.403638, 0.0, 0.0, 345.6, 345.6, 0.084375, 0.16875, 84185.664, 81741.58, 119.77739, 39.55477]),
        (2, 0x11, [88, 88, 88, 44], [32.887135, -33.587025, 0.0, 0.0, 35.986095, 30.694658, 0.0, 0.0, 332.80002, 332.80002, 0.081250004, 0.16250001, 83682.68, 81170.52, 119.69428, 39.388565]),
        (2, 0x22, [80, 80, 80, 40], [-38.86996, -24.452475, 0.0, 0.0, 26.19908, -36.27863, 0.0, 0.0, 3.2e+02, 3.2e+02, 0.078125, 0.15625, 83179.71, 80599.48, 119.61118, 39.222363]),
        (2, 0x22, [72, 72, 72, 36], [44.939487, 2.177468, 0.0, 0.0, -2.3330014, 41.94352, 0.0, 0.0, 307.2, 307.2, 0.075, 0.15, 82897.32, 80293.42, 119.58898, 39.177967]),
        (2, 0x11, [64, 64, 64, 32], [42.85674, -4.482466, 0.0, 0.0, 4.8026423, 39.999622, 0.0, 0.0, 294.4, 294.4, 0.071875, 0.14375, 82618.12, 79991.19, 119.567665, 39.135326]),
        (2, 0x11, [56, 56, 56, 28], [-26.844427, 29.231956, 0.0, 0.0, -31.319954, -25.054798, 0.0, 0.0, 281.6, 281.6, 0.06875, 0.1375, 82543.984, 79934.34, 119.60133, 39.20266]),
        (2, 0x22, [48, 48, 48, 24], [-22.431082, -30.203646, 0.0, 0.0, 32.36105, -20.935677, 0.0, 0.0, 268.80002, 268.80002, 0.065625004, 0.13125001, 82584.92, 80015.18, 119.66585, 39.331696]),
        (2, 0x33, [40, 40, 40, 20], [30.628345, -20.194418, 0.0, 0.0, 21.636877, 28.586456, 0.0, 0.0, 256.0, 256.0, 0.0625, 0.125, 82880.87, 80399.6, 119.79613, 39.592247]),
        (2, 0x11, [32, 32, 32, 16], [5.0380006, 32.91584, 0.0, 0.0, -35.26697, 4.7021337, 0.0, 0.0, 243.2, 243.2, 0.059375, 0.11875, 83329.42, 80965.69, 119.965744, 39.931496]),
    ];

    #[rustfmt::skip]
    #[allow(clippy::excessive_precision)]
    const RIBBON_CALL_8: [RibbonSprite; 7] = [
        (2, 0x22, [89, 89, 89, 44], [45.697136, 13.7099085, 0.0, 0.0, -14.689188, 42.650658, 0.0, 0.0, 327.68002, 327.68002, 0.080000006, 0.16000001, 86694.0, 84624.0, 120.25, 40.5]),
        (2, 0x33, [76, 76, 76, 38], [44.8538, -3.3827868, 0.0, 0.0, 3.6244142, 41.86355, 0.0, 0.0, 307.2, 307.2, 0.075, 0.15, 86038.12, 83868.69, 120.12371, 40.247425]),
        (2, 0x22, [64, 64, 64, 32], [-41.648697, -5.0594826, 0.0, 0.0, 5.420874, -38.872116, 0.0, 0.0, 286.72, 286.72, 0.07, 0.14, 85382.23, 83113.37, 119.99742, 39.994846]),
        (2, 0x11, [51, 51, 51, 25], [34.63343, -16.735723, 0.0, 0.0, 17.931133, 32.324535, 0.0, 0.0, 266.24, 266.24, 0.065, 0.13, 84726.34, 82358.055, 119.87114, 39.74227]),
        (2, 0x11, [38, 38, 38, 19], [-2.593248, 33.51271, 0.0, 0.0, -35.90648, -2.4203649, 0.0, 0.0, 245.76001, 245.76001, 0.060000002, 0.120000005, 84185.664, 81741.58, 119.77739, 39.55477]),
        (2, 0x11, [25, 25, 25, 12], [22.262062, -22.735832, 0.0, 0.0, 24.35982, 20.777925, 0.0, 0.0, 225.28001, 225.28001, 0.055000003, 0.11000001, 83682.68, 81170.52, 119.69428, 39.388565]),
        (2, 0x22, [12, 12, 12, 6], [-24.876776, -15.649584, 0.0, 0.0, 16.767412, -23.218325, 0.0, 0.0, 204.8, 204.8, 0.05, 0.1, 83179.71, 80599.48, 119.61118, 39.222363]),
    ];

    /// The ribbon (10006ea0) draws as the file does: the same shape, places, matrices and seed as
    /// re/tools/emu/reel_ribbon.py gives magic_0565's own code (its sprites' count per call; calls 5 and 8 in
    /// full: the frame, the blend of the frame the seed picks, the colour, the matrix).
    #[test]
    fn the_ribbon_draws_as_the_file() {
        let (call5, call8) = (&RIBBON_CALL_5, &RIBBON_CALL_8);
        let counts = [0, 2, 4, 7, 9, 13, 11, 9, 7];
        let view = [1.0, 0.0, 0.0, 0.0, 0.0, 0.8, 0.6, 0.0, 0.0, -0.6, 0.8, 0.0, 5.0, -3.0, 40.0, 1.0];
        let screen =
            [300.0, 0.0, 0.0, 0.0, 0.0, 280.0, 0.0, 0.0, 2048.0, 2048.0, 0.5, 1.0, 0.0, 0.0, 100.0, 0.0];
        for (mut e, f, _) in reel_files() {
            // Three looping frames of 0x200, their sprite lists' blends 0x11, 0x22, 0x33.
            let shape = f.work;
            e.space.set_u16(shape + 6, 3);
            for k in 0..3u32 {
                let (record, list) = (shape + (k + 2) * 8, 0x40 + k * 0x10);
                e.space.set_u16(record, list as u16);
                e.space.set_u16(record + 2, 0x200);
                e.space.set_u8(record + 4, 0x80);
                e.space.set_u32(shape + list + 4, 4);
                e.space.set_u8(shape + list + 8, 0x11 * (k as u8 + 1));
            }
            let mut r = e.ribbon_set_up(0x1234);
            r.shape = shape;
            let places: Vec<(i32, [f32; 4])> = (0..6)
                .map(|n| {
                    (0x10, [n as f32 * 1.5, (0.3 * f64::from(n) * f64::from(n)) as f32, -(n as f32), 1.0])
                })
                .chain([12, 11, 10].map(|c| (c, [7.5, 7.5, -5.0, 1.0])))
                .collect();
            for (n, &(count, at)) in places.iter().enumerate() {
                e.render.clear();
                let style = e.reel_ribbon();
                e.draw_ribbon(&mut r, &style, count, at, &view, &screen);
                let drawn: Vec<_> = e
                    .render
                    .iter()
                    .filter_map(|c| match c {
                        super::super::RenderCall::Sprite(d) => Some(d.as_ref().clone()),
                        _ => None,
                    })
                    .collect();
                assert_eq!(drawn.len(), counts[n], "magic {}: call {n}", e.magic);
                let want: &[RibbonSprite] = match n {
                    5 => call5,
                    8 => call8,
                    _ => continue,
                };
                for (i, (d, w)) in drawn.iter().zip(want).enumerate() {
                    assert_eq!((d.index, d.shape, d.frame), (0, shape, w.0), "call {n} sprite {i}");
                    let blend = super::super::programs::blend_state(w.1);
                    assert_eq!(d.create, blend | u32::from(f.second), "call {n} sprite {i}");
                    assert_eq!((d.colour, d.param_flags), (w.2, 0), "call {n} sprite {i}");
                    // The special variant's work matrix: the sprite's 3 nearer (call 8's last as its own code has it:
                    // reel_ribbon.py 0644).
                    assert_eq!(d.work_matrix.is_some(), f.second);
                    if let Some(work) = d.work_matrix {
                        assert_eq!(work[..12], d.matrix[..12]);
                        if n == 8 && i + 1 == drawn.len() {
                            let place = [7.703_571e4, 7.445_547_7e4, 1.181_111_8e2, 3.622_236_3e1f32];
                            for (got, exp) in work[12..].iter().zip(place) {
                                assert!((got - exp).abs() <= exp.abs() * 1e-5, "{got} against {exp}");
                            }
                        }
                    }
                    for k in 0..16 {
                        let (got, exp) = (d.matrix[k], w.3[k]);
                        assert!(
                            (got - exp).abs() <= exp.abs() * 1e-5 + 1e-5,
                            "call {n} sprite {i} [{k}]: {got} against {exp}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_steps_are_the_files() {
        assert_eq!(ReelStep::of(0x1000_16c0), Some(ReelStep::Window));
        assert_eq!(ReelStep::of(0x1000_2000), None);
        assert!((wrap(4.0) - (4.0 - 6.283_185_5)).abs() < 1e-6);
    }
}
