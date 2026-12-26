//! The overdrive input windows (the battle menu's, ticked every menu frame by 89ae20): Tidus's timing bar
//! (TOBtlCtrlTidusLimitWindow), Auron's button sequence (890f70) and Lulu's stick rotations
//! (TOBtlCtrlLuluLimitWindow), with their shared time limit (891ac0). Opened by TOBtlOpenLuluLimitWindow; each
//! ends with 7b0470 (the count, the time left and the total). The windows' menu scenes ("btidu", "bauro",
//! "blulu", "bgood"…) play in the scene player (crate::menu_seq: started, waited on, stopped), drawn by the battle
//! menu's draw (layers 0 and 1); the windows' own draws (TOBtlDraw*LimitWindow) are not ported yet.

use super::Battle;
use super::records::{self as r, Fields};

/// What the window reads of the pad in one menu frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WindowInput {
    /// The buttons pressed this frame (the menu pad word, DAT 25d09d4: 0x10 triangle, 0x20 circle, 0x40 cross,
    /// 0x80 square, 4 L1, 8 R1, 0x1000 up, 0x2000 right, 0x4000 down, 0x8000 left).
    pub pressed: u32,
    /// The right stick, 0..255 (0x80 at rest; y 0 up), and whether a pad with sticks is there (638e30).
    pub stick: [u8; 2],
    pub analog: bool,
    /// The clock in seconds (graphicGetTime).
    pub now: f32,
}

/// The shared time limit (DAT 133f77c: 0 off, 1 set, 2 running; f788 frames, f78c the total, f790 left, f794
/// the hundredths shown).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Timer {
    pub mode: u8,
    pub frames: f32,
    pub total: f32,
    pub left: f32,
    pub shown: f32,
    /// Its sound asked to start (true) or to stop, until the frame's end.
    pub sound: Option<bool>,
}

impl Timer {
    fn set(&mut self, total: f32) {
        self.total = total;
        self.mode = 1;
        self.left = total;
        self.shown = total;
    }
}

/// Which window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tidus,
    Auron,
    Lulu,
}

/// An open window (the original's statics, from DAT 133d6f2 on).
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub kind: Kind,
    pub state: u16,
    pub timer: Timer,
    /// Tidus / Auron: succeeded (d6f3 / d6f2).
    pub succeeded: bool,
    /// Tidus's bar: its start x (d736, 446 of 1920), y (d738), width (d73a, 1032), the zone (d73c..d73e, its
    /// width d740), the cursor (d742) and its speed (d744).
    pub bar_start: i16,
    pub bar_y: i16,
    pub bar_width: i16,
    pub zone: (i16, i16),
    pub zone_width: i16,
    pub cursor: i16,
    pub speed: i16,
    /// Auron's sequence (d704, a5ca60), its length (d700) and how far it is entered (d6fc).
    pub sequence: Vec<u16>,
    pub entered: usize,
    /// Lulu: the spells reached (d71f, 1..16), the rotations toward the next (d71e), the gauge (d71c, rising 3
    /// a frame toward spells · d70e/16), the thresholds (f798), the directions entered (d721.., d731 of them),
    /// the left / right presses (c928 / c92c), the clock now and at the last reset (c920 / c924), the stick
    /// read (c930 / c58ef0).
    pub spells: u8,
    pub rotations: u8,
    pub gauge: u16,
    pub gauge_unit: i16,
    pub thresholds: [u8; 16],
    pub directions: [u8; 13],
    pub direction_count: i8,
    pub keys: [bool; 2],
    pub clock: (f32, f32),
    pub analog: bool,
    /// The pad as the last menu frame left it (the pad history's previous entry): the pressed word, the stick.
    pub pressed_before: u32,
    pub stick_before: [u8; 2],
}

/// Swordplay's time limit by technique (c86bf0), the cursor speed (a5cb80) and the zone width (a5cb30).
const TIDUS_SPEEDS: [i16; 4] = [0xb, 0xc, 0xd, 0xe];
const TIDUS_ZONES: [i16; 4] = [0x18, 0x14, 0x14, 0x12];
/// Fury's time limit (a5cb10).
const LULU_TIME: f32 = 4.0;

/// graphicUiRemapX2 / Y2: 1920 × 1080 layout into the menu's 512 × 416.
fn remap_x(v: f32) -> i16 {
    (v * 512.0 / 1920.0) as i16
}
fn remap_y(v: f32) -> i16 {
    (v * 416.0 / 1080.0) as i16
}

impl Window {
    fn new(kind: Kind) -> Window {
        Window {
            kind,
            state: 0,
            timer: Timer::default(),
            succeeded: false,
            bar_start: 0,
            bar_y: 0,
            bar_width: 0,
            zone: (0, 0),
            zone_width: 0,
            cursor: 0,
            speed: 0,
            sequence: Vec::new(),
            entered: 0,
            spells: 0,
            rotations: 0,
            gauge: 0,
            gauge_unit: 0,
            thresholds: [0; 16],
            directions: [0; 13],
            direction_count: 0,
            keys: [false; 2],
            clock: (0.0, 0.0),
            analog: false,
            pressed_before: 0,
            stick_before: [0x80; 2],
        }
    }
}

/// The technique index the tables use by its input kind (898ca0 / 898ad0).
fn technique(kind: u8) -> usize {
    match kind & 0xf0 {
        0x30 => 1,
        0x40 => 2,
        0x50 => 3,
        _ => 0,
    }
}

/// TOBtlOpenLuluLimitWindow's windows: Tidus (slot 0: TOBtlInitTidusLimitWindow, 898ca0), Auron (2: 897970,
/// 898ad0), Lulu (5: 897f70, 898bf0 with the command's Fury index and her magic, +0x5aa). Others open none.
pub fn open(b: &mut Battle, slot: u8, kind: u8) {
    let id = b.records.get(usize::from(slot)).u16_at(r::COMMAND_ID);
    let w = match slot {
        0 => {
            let mut w = Window::new(Kind::Tidus);
            w.bar_start = remap_x(446.0);
            w.bar_y = remap_y(511.0);
            w.bar_width = remap_x(1032.0);
            let t = technique(kind);
            w.timer.set(crate::traced_tables::TIDUS_TIMES[t]);
            w.speed = TIDUS_SPEEDS[t];
            w.cursor = w.bar_start;
            w.zone_width = TIDUS_ZONES[t];
            let half = w.zone_width / 2;
            w.zone = (w.bar_width / 2 - half + w.bar_start, half + w.bar_width / 2 + w.bar_start);
            w.state = 1;
            w
        }
        2 => {
            let mut w = Window::new(Kind::Auron);
            let t = technique(kind);
            w.timer.set(crate::traced_tables::BUSHIDO_TIMES[t]);
            w.sequence = crate::traced_tables::BUSHIDO_SEQUENCES[t]
                .iter()
                .copied()
                .take_while(|&c| c != 0xffff)
                .collect();
            w.state = 1;
            w
        }
        5 => {
            let mut w = Window::new(Kind::Lulu);
            w.gauge_unit = 0xc0;
            w.timer.set(LULU_TIME);
            let magic = b.records.get(5).u8_at(r::STATS + 2);
            w.thresholds = fury_thresholds(u32::from(id).wrapping_sub(0x3078), magic);
            w.rotations = w.thresholds[0];
            w.gauge = 3;
            w.spells = 1;
            w.state = 1;
            w
        }
        _ => return,
    };
    b.commands.limit_window = Some(w);
}

/// NkzSetLuluLimitTbl / TOBtlSetLuluLimitTbl: the rotations each further spell needs, by the Fury (the
/// command's index from 0x3078) and Lulu's magic, as running sums of the table's digits.
fn fury_thresholds(fury: u32, magic: u8) -> [u8; 16] {
    let m = u32::from(magic);
    let tail = |m: u32| {
        if m < 200 {
            "1111122222222222"
        } else if m < 0xff {
            "1111111122222222"
        } else {
            "1111111111111111"
        }
    };
    let s = match fury {
        0..=3 => {
            if m < 0x23 {
                "1122333344444444"
            } else if m < 0x3c {
                "1111222222233333"
            } else if m < 100 {
                "1111122222222222"
            } else if m < 200 {
                "1111111122222222"
            } else if m < 0xff {
                "1111111111111222"
            } else {
                "1111111111111111"
            }
        }
        4..=7 => {
            if m < 0x19 {
                "1123444444445555"
            } else if m < 0x2d {
                "1122333344444444"
            } else if m < 0x5a {
                "1111222222233333"
            } else {
                tail(m)
            }
        }
        8..=0xe => {
            if m < 0x28 {
                "1123444444445555"
            } else if m < 0x4b {
                "1122333344444444"
            } else if m < 100 {
                "1111222222233333"
            } else if m < 200 {
                "1111122222222222"
            } else {
                "1111111122222222"
            }
        }
        0xf | 0x10 => {
            if m < 0x1e {
                "1123334444445555"
            } else if m < 0x32 {
                "1122333344444444"
            } else if m < 100 {
                "1111222222233333"
            } else {
                tail(m)
            }
        }
        0x11 => {
            if m < 0x32 {
                "1346666666666666"
            } else if m < 0x4b {
                "1245555555555555"
            } else if m < 100 {
                "1244445555555555"
            } else if m < 0xff {
                "1233334444555555"
            } else {
                "1122333344445555"
            }
        }
        0x12 => {
            if m < 0x28 {
                "1357777777777777"
            } else if m < 0x4b {
                "1356666666666666"
            } else if m < 0x96 {
                "1346666666666666"
            } else if m < 0xff {
                "1345566666666666"
            } else {
                "1344555666666666"
            }
        }
        _ => return [0; 16],
    };
    let mut t = [0u8; 16];
    for (i, c) in s.bytes().enumerate() {
        let d = c.wrapping_sub(b'0');
        t[i] = if i == 0 { d } else { t[i - 1].wrapping_add(d) };
    }
    t
}

/// One menu frame of the open window: the time limit (891ac0), then the window's own step; its end gives the
/// result to the battle (7b0470) and closes it.
pub fn frame(b: &mut Battle, input: &WindowInput) {
    let Some(mut w) = b.commands.limit_window.take() else { return };
    let pal = matches!(b.language_type, Some(2..=5) | Some(18));
    tick_timer(&mut w.timer, pal, &mut b.random);
    let tables = b.tables.clone();
    let script = tables.as_ref().and_then(|t| t.menu_script.as_ref());
    if let Some(s) = script {
        b.scenes.get_or_insert_with(|| crate::menu_seq::Player::new(s));
    }
    let mut sc = Scenes { player: b.scenes.as_mut(), script, clicks: Vec::new() };
    let result = match w.kind {
        Kind::Tidus => tidus(&mut w, input, &mut sc),
        Kind::Auron => auron(&mut w, input, &mut sc),
        Kind::Lulu => lulu(&mut w, input, &mut sc),
    };
    let clicks = std::mem::take(&mut sc.clicks);
    for n in clicks {
        b.menu.click(n);
    }
    let sound = w.timer.sound.take();
    timer_sound(b, sound);
    w.pressed_before = input.pressed;
    w.stick_before = input.stick;
    if let Some((count, gained, base)) = result {
        super::overdrive::window_result(b, count, gained, base);
    }
    // The window runs on while its state is (Lulu's stops its scenes after its result).
    if w.state != 0 {
        b.commands.limit_window = Some(w);
    }
}

/// The windows' scene calls on the battle script (menu file 2) and their clicks.
struct Scenes<'a> {
    player: Option<&'a mut crate::menu_seq::Player>,
    script: Option<&'a aerugo_formats::menu_script::MenuScript>,
    clicks: Vec<u32>,
}

impl Scenes<'_> {
    /// TOSeqStartSceneDrawContinue (`held`) / 8af0d0.
    fn start(&mut self, name: &str, held: bool) {
        if let (Some(p), Some(s)) = (self.player.as_deref_mut(), self.script) {
            p.start(s, name, held, false);
        }
    }
    /// 8ae070: in a slot and played to its end.
    fn played(&self, name: &str) -> bool {
        let Some(p) = self.player.as_deref() else { return false };
        p.slots
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.scene)
            .is_some_and(|n| p.scenes.get(n).is_some_and(|sc| !sc.live))
    }
    /// 8af4f0.
    fn stop(&mut self, name: &str) {
        if let Some(p) = self.player.as_deref_mut() {
            p.stop(name);
        }
    }
}

/// 891ac0: while running, the frames count up and the time left is the total less frames / 30 (25 in the
/// European languages, DAT 1865f00); the hundredths shown come from the master generator.
pub(crate) fn tick_timer(t: &mut Timer, pal: bool, random: &mut crate::field::rng_streams::RngStreams) {
    if t.mode != 2 {
        return;
    }
    t.frames += 1.0;
    let rate = if pal { 25.0 } else { 30.0 };
    t.left = t.total - t.frames / rate;
    if t.left <= 0.0 {
        t.left = 0.0;
        t.shown = 0.0;
        return;
    }
    // The hundredths shown jitter from the master generator (the draw kept; the figure is the display's).
    random.next_master();
    t.shown = t.left;
}

/// The running timer's sound (it loops).
const TIMER_SOUND: i32 = 0x4e;

/// TOBtlStartLimitTimer: the timer runs, and its sound with it.
fn start_timer(t: &mut Timer) {
    if t.mode != 2 {
        t.mode = 2;
        t.sound = Some(true);
    }
}

/// 89aba0 / 89ab20: the timer stands still (890e70: `mode` 0, off), its sound stopped.
fn stop_timer(t: &mut Timer, mode: u8) {
    t.mode = mode;
    t.sound = Some(false);
}

/// What the timer's sound was last asked, given to the sound layer.
fn timer_sound(b: &mut Battle, ask: Option<bool>) {
    match ask {
        Some(true) => super::sounds::ask(
            b,
            super::sounds::SoundCall::PlayUnlessPlaying { sound: TIMER_SOUND, pan: 0x3f, volume: 0x7f },
        ),
        Some(false) => super::sounds::ask(b, super::sounds::SoundCall::Stop(TIMER_SOUND)),
        None => {}
    }
}

/// TOBtlCtrlTidusLimitWindow: the cursor runs back and forth along the bar; circle (this frame or the last)
/// with the cursor in the zone succeeds, elsewhere sends the cursor back to the start; the time out fails.
fn tidus(w: &mut Window, input: &WindowInput, sc: &mut Scenes) -> Option<(i32, f32, f32)> {
    match w.state {
        1 => {
            w.succeeded = false;
            sc.start("btidu", true);
            w.state = 2;
        }
        2 => {
            if sc.played("btidu") {
                w.state = 3;
            }
        }
        3 => {
            stop_timer(&mut w.timer, 1);
            w.state = 4;
        }
        4 => {
            start_timer(&mut w.timer);
            let pressed = (w.pressed_before | input.pressed) & 0x20 != 0;
            if w.timer.left <= 0.0 {
                w.state = 7;
                return None;
            }
            let step = if !pressed {
                w.speed
            } else {
                if w.zone.0 <= w.cursor && w.cursor <= w.zone.1 {
                    w.state = 5;
                    return None;
                }
                sc.clicks.push(3);
                w.speed = w.speed.abs();
                w.cursor = w.bar_start;
                w.speed
            };
            w.cursor = w.cursor.wrapping_add(step);
            if i32::from(w.bar_width) + i32::from(w.bar_start) < i32::from(w.cursor) {
                w.cursor = (w.bar_width + w.bar_start) * 2 - w.cursor;
                w.speed = -w.speed;
            }
            if w.cursor < w.bar_start {
                w.cursor = w.bar_start * 2 - w.cursor;
                w.speed = -w.speed;
            }
        }
        5 => {
            stop_timer(&mut w.timer, 1);
            w.succeeded = true;
            sc.start("bgood", false);
            sc.clicks.push(0x68);
            w.state = 6;
        }
        6 => {
            if sc.played("bgood") {
                sc.stop("btidu");
                w.state = 9;
            }
        }
        7 => {
            stop_timer(&mut w.timer, 1);
            w.succeeded = false;
            w.state = 8;
        }
        8 => {
            sc.stop("btidu");
            w.state = 9;
        }
        9 => w.state = 10,
        10 => {
            w.state = 0;
            return Some((i32::from(w.succeeded), w.timer.left, w.timer.total));
        }
        _ => {}
    }
    None
}

/// 890f70: Auron's buttons in their order before the time runs out; a wrong one starts it over.
fn auron(w: &mut Window, input: &WindowInput, sc: &mut Scenes) -> Option<(i32, f32, f32)> {
    match w.state {
        1 => {
            w.succeeded = false;
            sc.start("bauro", true);
            w.state = 2;
        }
        2 => {
            if sc.played("bauro") {
                sc.start("bauro2", false);
                w.state = 3;
            }
        }
        3 => {
            stop_timer(&mut w.timer, 1);
            w.state = 4;
        }
        4 => {
            start_timer(&mut w.timer);
            if w.timer.left <= 0.0 {
                w.state = 7;
                return None;
            }
            let pad = input.pressed as u16;
            if pad != 0 {
                if w.sequence.get(w.entered) == Some(&pad) {
                    w.entered += 1;
                } else {
                    sc.clicks.push(0x69);
                    w.entered = 0;
                }
                if w.sequence.len() <= w.entered {
                    w.state = 5;
                }
            }
        }
        5 => {
            stop_timer(&mut w.timer, 1);
            w.succeeded = true;
            sc.start("bgood", false);
            sc.clicks.push(0x68);
            w.state = 6;
        }
        6 => {
            if sc.played("bgood") {
                sc.stop("bauro");
                sc.stop("bauro2");
                w.state = 9;
            }
        }
        7 => {
            stop_timer(&mut w.timer, 1);
            w.succeeded = false;
            w.state = 8;
        }
        8 => {
            sc.stop("bauro");
            sc.stop("bauro2");
            w.state = 9;
        }
        9 => w.state = 10,
        10 => {
            w.state = 0;
            return Some((i32::from(w.succeeded), w.timer.left, w.timer.total));
        }
        _ => {}
    }
    None
}

/// The diagonal the stick points to (4 up-right, 5 down-right, 6 down-left, 7 up-left; none between).
fn diagonal(x: u8, y: u8) -> Option<u8> {
    match (x >= 0xa0, x < 0x60, y >= 0xa0, y < 0x60) {
        (true, _, _, true) => Some(4),
        (true, _, true, _) => Some(5),
        (_, true, true, _) => Some(6),
        (_, true, _, true) => Some(7),
        _ => None,
    }
}

impl Window {
    /// One more rotation (or left-right pair): toward the next spell, up to 16.
    fn rotate(&mut self, halved: bool) {
        if self.spells < 0x10 {
            self.rotations = self.rotations.wrapping_add(1);
            let need = self.thresholds[usize::from(self.spells)];
            let done = if halved { (self.rotations.wrapping_add(1)) / 2 } else { self.rotations };
            if need <= done {
                self.spells += 1;
            }
        } else {
            self.spells = 0x10;
        }
    }

    /// The gauge climbs 3 a frame toward the spells' mark.
    fn gauge_step(&mut self) {
        let unit = (i32::from(self.gauge_unit) + ((i32::from(self.gauge_unit) >> 31) & 0xf)) >> 4;
        let mark = i32::from(self.spells) * unit;
        if i32::from(self.gauge) < mark {
            self.gauge += 3;
        } else {
            self.gauge = (i32::from(self.spells) * unit) as u16;
        }
    }
}

/// TOBtlCtrlLuluLimitWindow: each full turn of the right stick through the four diagonals (either way) counts
/// a rotation; without sticks, a left then right press counts half of one (reset after half a second without a
/// diagonal); the rotations reach the spells by Lulu's thresholds until the time runs out.
fn lulu(w: &mut Window, input: &WindowInput, sc: &mut Scenes) -> Option<(i32, f32, f32)> {
    w.clock.0 = input.now;
    if w.clock.1 == 0.0 {
        w.clock.1 = input.now;
    }
    let elapsed = w.clock.0 - w.clock.1;
    match w.state {
        1 => {
            sc.start("blulu", true);
            w.state = 2;
        }
        2 => {
            if sc.played("blulu") {
                sc.start("blulu2", false);
                w.state = 3;
            }
        }
        3 => {
            start_timer(&mut w.timer);
            w.analog = input.analog;
            w.state = 4;
        }
        4 => {
            if w.timer.left <= 0.0 {
                w.state = 6;
                return None;
            }
            let mut last = 0xffu8;
            let mut pairs = false;
            for pass in 0..2 {
                // Pass 0 the stick of the last frame, pass 1 this frame's; without sticks the left / right
                // presses (645eb0: left alone, or right alone).
                let (x, y) = if w.analog {
                    if pass == 0 {
                        (w.stick_before[0], w.stick_before[1])
                    } else {
                        (input.stick[0], input.stick[1])
                    }
                } else {
                    let left = input.pressed & 0x8000 != 0;
                    let right = input.pressed & 0x2000 != 0;
                    if left && !right {
                        w.keys[0] = true;
                    } else if right && !left {
                        w.keys[1] = true;
                    }
                    (0x80, 0x80)
                };
                let d = diagonal(x, y);
                if let Some(d) = d {
                    last = d;
                }
                if d.is_none() && elapsed > 0.5001 {
                    w.keys = [false; 2];
                    w.clock.1 = w.clock.0;
                } else if w.keys[0] && w.keys[1] {
                    w.keys = [false; 2];
                    w.rotate(true);
                    w.gauge_step();
                    pairs = true;
                    break;
                }
                if last != 0xff {
                    if w.direction_count == 0 {
                        w.directions[0] = last;
                        w.direction_count = 1;
                    } else if w.directions[(w.direction_count - 1) as usize] != last
                        && (w.direction_count as usize) < w.directions.len()
                    {
                        w.directions[w.direction_count as usize] = last;
                        w.direction_count += 1;
                    }
                }
            }
            let _ = pairs;
            if w.direction_count > 4 {
                let h = w.directions;
                let next = |d: u8, cw: bool| match (cw, d) {
                    (true, 7) => 4,
                    (true, d) => d + 1,
                    (false, 4) => 7,
                    (false, d) => d - 1,
                };
                let turned = |cw: bool| (0..4).all(|i| h[i + 1] == next(h[i], cw));
                if turned(true) || turned(false) {
                    sc.start("bgoodl", false);
                    w.rotate(false);
                }
                w.directions.copy_within(4..13, 0);
                w.direction_count = 0;
            }
            w.gauge_step();
        }
        6 => {
            w.clock.1 = 0.0;
            w.keys = [false; 2];
            stop_timer(&mut w.timer, 1);
            // NkzGetLuluLimitTime clears the time before 7b0470 reads it.
            w.timer = Timer { sound: w.timer.sound, ..Timer::default() };
            w.state = 7;
            return Some((i32::from(w.spells), 0.0, 0.0));
        }
        7 => w.state = 8,
        8 => {
            sc.stop("blulu");
            sc.stop("blulu2");
            w.state = 9;
        }
        9 => w.state = 0,
        _ => {}
    }
    None
}

/// Wakka's reel window's menu side (the reels are magic_0565's): shown ([133c93f], "bwakk" started by 0xa40,
/// ended by 0xa24), the shared time limit while the reels spin, its place (f780 / f782 from 0xa48), "bgood"
/// started (0xa54). The scenes are taken as played at once (their sounds as played) like the other windows'.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReelWindow {
    pub shown: bool,
    pub timer: Timer,
    pub place: (i16, i16),
    pub good: bool,
}

/// The reel window's calls from the effect (API 0xa20–0xa58).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReelCall {
    /// 0xa20 (890e70): the timer off (the timer sound stopped).
    TimerOff,
    /// 0xa24 (890f10): "bwakk" ended, not shown.
    Close,
    /// 0xa38 (897f00): the timer cleared, its place dum201's, off.
    TimerReset,
    /// 0xa3c (898230): the pad data reset, not shown.
    Prepare,
    /// 0xa40 (898dc0): "bwakk" started, shown.
    Open,
    /// 0xa44 (TOBtlSetLimitTimer): the timer set to `total` seconds.
    SetTimer(f32),
    /// 0xa48 (89a2d0): the timer's place.
    TimerPlace(i16, i16),
    /// 0xa4c / 0xa58 (89ab20 / 89aba0): the timer stopped.
    TimerStop,
    /// 0xa50 (TOBtlStartLimitTimer): the timer running.
    TimerStart,
    /// 0xa54 (89ab80): "bgood" started (the click 0x68).
    Good,
}

/// A reel window call.
pub fn reel_call(b: &mut Battle, call: ReelCall) {
    // The scenes: 0xa40 "bwakk" started, held once played (TOSeqStartSceneDrawContinue); 0xa24 it ended
    // (8af4f0; 8e89d0 lets the UI's own loaded textures go); 0xa54 "bgood" started with the click 0x68.
    match call {
        ReelCall::Open => {
            if let Some((tables, p)) = scenes(b) {
                p.start(
                    tables.menu_script.as_ref().expect("scenes come with their script"),
                    "bwakk",
                    true,
                    false,
                );
            }
        }
        ReelCall::Close => {
            if let Some(p) = b.scenes.as_mut() {
                p.stop("bwakk");
            }
        }
        ReelCall::Good => {
            if let Some((tables, p)) = scenes(b) {
                p.start(
                    tables.menu_script.as_ref().expect("scenes come with their script"),
                    "bgood",
                    false,
                    false,
                );
            }
            b.menu.click(0x68);
        }
        _ => {}
    }
    let w = b.commands.reel_window.get_or_insert_with(ReelWindow::default);
    match call {
        ReelCall::TimerOff => stop_timer(&mut w.timer, 0),
        ReelCall::Close => w.shown = false,
        ReelCall::TimerReset => {
            // NkzGetLuluLimitTime: the timer cleared and off, its place the script's dum201.
            w.timer = Timer::default();
            if let Some([x, y]) =
                b.tables.as_ref().and_then(|t| t.menu_script.as_ref()).and_then(|s| s.numbers::<2>("dum201"))
            {
                w.place = (x, y);
            }
        }
        ReelCall::Prepare => w.shown = false,
        ReelCall::Open => {
            w.shown = true;
            w.good = false;
        }
        ReelCall::SetTimer(total) => w.timer.set(total),
        ReelCall::TimerPlace(x, y) => w.place = (x, y),
        ReelCall::TimerStop => stop_timer(&mut w.timer, 1),
        ReelCall::TimerStart => start_timer(&mut w.timer),
        ReelCall::Good => w.good = true,
    }
    let sound = w.timer.sound.take();
    timer_sound(b, sound);
}

/// 891ac0's part for the reels: their timer, each menu frame.
pub fn reel_frame(b: &mut Battle) {
    let pal = matches!(b.language_type, Some(2..=5) | Some(18));
    if let Some(w) = b.commands.reel_window.as_mut() {
        tick_timer(&mut w.timer, pal, &mut b.random);
    }
}

/// The battle script's scenes (menu file 2) with the script, made when first needed.
pub fn scenes(b: &mut Battle) -> Option<(std::sync::Arc<super::BattleTables>, &mut crate::menu_seq::Player)> {
    let tables = b.tables.clone()?;
    let script = tables.menu_script.as_ref()?;
    let player = b.scenes.get_or_insert_with(|| crate::menu_seq::Player::new(script));
    Some((tables, player))
}

/// 8ae070: the named scene is in a slot and has played to its end (TOSeqCheckTermScene).
pub fn scene_played(b: &Battle, name: &str) -> bool {
    let Some(p) = b.scenes.as_ref() else { return false };
    p.slots
        .iter()
        .find(|s| s.name == name)
        .and_then(|s| s.scene)
        .is_some_and(|n| p.scenes.get(n).is_some_and(|sc| !sc.live))
}

/// The scenes' menu frame (8ae0f0, first in 89ae20).
pub fn scenes_frame(b: &mut Battle) {
    if let Some(p) = b.scenes.as_mut() {
        p.frame();
    }
}

/// The battle menu's draw of the scenes (89b360): layer 0 first, layer 1 after the windows; without their
/// boxes while an overdrive window or the reel window is open.
pub fn scenes_draw(b: &mut Battle) {
    let no_boxes = b.commands.limit_window.is_some() || b.commands.reel_window.is_some_and(|w| w.shown);
    let mut ui: [Vec<crate::ui2d::UiCommand>; 2] = Default::default();
    if let Some((tables, p)) = scenes(b) {
        let script = tables.menu_script.as_ref().expect("scenes come with their script");
        for (layer, out) in ui.iter_mut().enumerate() {
            p.draw(script, layer, no_boxes, out);
        }
    }
    b.scene_ui = ui;
}

/// TOBtlDrawWakkaLimitWindow (8974a0, the reel effect's 0xa28): while shown, its ground (TODrawWakkaLimitBG:
/// four strips of the battle frame texture, the 1920 × 1080 layout's), the layer 4 scenes without boxes
/// ("bwakk"), and once "bwakk" is held its title (battle text 0x3013, centred at y 71, scale 0.78).
pub fn draw_reel_window(b: &mut Battle, out: &mut Vec<crate::ui2d::UiCommand>) {
    use crate::ui2d::{Image, UiCommand, hd_to_ps2_x as hx, hd_to_ps2_y as hx_y};
    if !b.commands.reel_window.is_some_and(|w| w.shown) {
        return;
    }
    // TOMkpShapeXYWHUV(−1, …): x 210, y 173 / 367 / 375 / 727 high 66 / 8 / 352 / 10, 1505 wide; the texture's
    // rows 290–356, 362–370, 370–508, 508–518 (of 2048 × 1024).
    for (y, h, v0, v1) in [
        (173.0, 66.0, 290.0, 356.0),
        (367.0, 8.0, 362.0, 370.0),
        (375.0, 352.0, 370.0, 508.0),
        (727.0, 10.0, 508.0, 518.0),
    ] {
        out.push(UiCommand::Image {
            image: Image::BattleFrame,
            at: [hx(210.0), hx_y(y), hx(1505.0), hx_y(h)],
            uv: [0.0, v0 / 1024.0, 1505.0 / 2048.0, v1 / 1024.0],
            rgba: [0x80; 4],
        });
    }
    if let Some((tables, p)) = scenes(b) {
        let script = tables.menu_script.as_ref().expect("scenes come with their script");
        p.draw(script, 4, true, out);
    }
    let held = b.scenes.as_ref().is_some_and(|p| p.status("bwakk") == 3);
    if held && let Some(tables) = b.tables.clone() {
        let text = tables.rom_text(&tables.battle_text, 0x3013);
        out.push(UiCommand::Text { bytes: text, at: [256.0, 71.0], scale: 0.78, centred: true });
    }
}
