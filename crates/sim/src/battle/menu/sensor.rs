//! The sensor window: an enemy target's figures, element rows and statuses beside the target choice, while a
//! party member with Sensor stands ready or the target has been Scanned (891480 / 899fd0 / 895240 / 893a30).
//! Trace: re/spec/sensor-window.md (the slide and the rows' arguments read in re/tools/emu/sensor_window.py).

use crate::battle::Battle;
use crate::battle::records::Fields;

/// The window's state (DAT 133c93e shown, c944 the clock as it showed, f5b8 the target it was set up for, f5c4 /
/// f5c2 / f5c6 / f5c8 the statuses' cycle).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sensor {
    pub shown: bool,
    pub since: f32,
    pub target: Option<u8>,
    /// The status texts (menu_txt ids) and the one shown, with its frames left.
    pub statuses: Vec<u16>,
    pub status_at: usize,
    pub status_wait: i16,
}

/// MsMenuCheckLook (78f9e0): a party record (0..0x12) with Sensor (+0x6bc bit 0), +0xdcc clear and able to act
/// (MsAutoCommandStatusCheck(record, 1, 1, 0)).
pub(super) fn sensor_ready(b: &Battle) -> bool {
    (0..0x12).any(|s| {
        let rec = b.records.get(s);
        rec.u8_at(0x6bc) & 1 != 0
            && rec.u8_at(0xdcc) == 0
            && crate::battle::script_calls::auto_command_status(rec, true, true, false)
    })
}

/// 899fd0: the statuses of a new target as texts: the status word's bits 0..11 (0x1006 on), its counters (13
/// bytes at +0x608: 0x1012 on), the second word's bits 0..14 (0x1020 on).
fn set_up(b: &Battle, target: u8) -> Vec<u16> {
    let rec = b.records.get(usize::from(target));
    let mut list = Vec::new();
    let first = rec.u16_at(0x606);
    list.extend((0..12).filter(|i| first >> i & 1 != 0).map(|i| 0x1006 + i));
    list.extend((0..13).filter(|&i| rec.u8_at(0x608 + i) != 0).map(|i| 0x1012 + i as u16));
    let second = rec.u16_at(0x616);
    list.extend((0..15).filter(|i| second >> i & 1 != 0).map(|i| 0x1020 + i));
    list
}

/// 891480 (each menu frame): shown while the targets window is in front with an enemy (0x14..0x1b) alone in
/// front that Sensor reads (a monster without +0x5b8 bit 3) or that is Scanned (+0x616 bit 0); a new target sets
/// the window up (899fd0); the clock is kept as it shows.
pub fn frame(b: &mut Battle, now: f32) {
    let was = b.menu.sensor.shown;
    if !b.menu.choosing_targets() {
        b.menu.sensor.shown = false;
        return;
    }
    let target = b.menu.targets.front.filter(|t| (0x14..0x1c).contains(t));
    let mut shown = false;
    if let Some(t) = target {
        let rec = b.records.get(usize::from(t));
        let readable = sensor_ready(b) && rec.u8_at(0x5b8) & 8 == 0;
        let scanned = rec.u16_at(0x616) & 1 != 0;
        if readable || scanned {
            if b.menu.sensor.target != Some(t) {
                let statuses = set_up(b, t);
                let s = &mut b.menu.sensor;
                s.statuses = statuses;
                s.status_at = 0;
                s.status_wait = 0x14;
                s.target = Some(t);
                // 899fd0's end: the info line's first entry takes the target's sensor text.
                super::info_line::sensor_set_up(b, t);
            }
            shown = true;
        }
    }
    let s = &mut b.menu.sensor;
    s.shown = shown;
    if !was && shown {
        s.since = now;
    }
}

/// 895240's cycle (each drawn frame with statuses): the next status every 0x14 frames.
pub fn draw_step(b: &mut Battle) {
    let s = &mut b.menu.sensor;
    if !s.shown || s.statuses.is_empty() {
        return;
    }
    if s.status_wait == 0 {
        s.status_wait = 0x14;
        s.status_at += 1;
        if s.status_at == s.statuses.len() {
            s.status_at = 0;
        }
    } else {
        s.status_wait -= 1;
    }
}

/// 893a30's slide-in: k = the time shown / 0.2, kept in [0, 1]; x = k · (0xb3 + 0x181) − 385 truncated (the
/// window's x in the 1920 layout) and the fade-in's alpha k · 128 rounded.
pub fn slide(shown_for: f32) -> (i32, u8) {
    let k = (shown_for / 0.2).clamp(0.0, 1.0);
    ((f64::from(k * (0xb3 + 0x181) as f32) - 385.0) as i32, (k * 128.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the emulator reads 893a30 (re/tools/emu/sensor_window.py): its float time makes 0.05 s a hair over
    /// a quarter.
    #[test]
    fn the_window_slides_in_over_a_fifth_of_a_second() {
        assert_eq!(slide(0.0), (-385, 0));
        assert_eq!(slide(10.05_f32 - 10.0).0, -243);
        assert_eq!(slide(10.1_f32 - 10.0).0, -102);
        assert_eq!(slide(10.2_f32 - 10.0).0, 178);
        assert_eq!(slide(1.0), (179, 128));
    }
}
