//! Wakka's reels, the battle's side: which reels the command plays (MsGetWakkaLimitReel), what the stopped
//! symbols make (7b1710) and the commands they become (MsSetReelResult: the re-command table DAT be80, the
//! targets at the record's +0xd80, each hit calculated at once), and their reading back (7b1910). The reel game
//! itself is the effect magic_0565's (ppp::reels). Trace: work/decomp/magic0565/port-notes.md.

use super::Battle;
use super::hits::{self, BUFFER_SIZE, BUFFERS, Context};
use super::records::{self as r, Fields};

/// The record's list of the re-commands' targets (+0xd80) and the one read back for a result (+0xd40, 32
/// bytes, 0xff past its targets).
const RE_TARGETS: usize = 0xd80;
const READ_TARGETS: usize = 0xd40;

/// The commands the reels' results become (DAT c4395e, by result 0..0x11).
const RESULT_COMMANDS: [u16; 0x12] = [
    0x0000, 0x30ef, 0x30f0, 0x30f1, 0x30f2, 0x30f3, 0x30f4, 0x30f5, 0x30f6, 0x30f7, 0x30f8, 0x30f9, 0x30fa,
    0x30fb, 0x30fc, 0x30fd, 0x30fe, 0x312e,
];

/// MsGetWakkaLimitReel (7b19f0, effect API 0xa18): the reels the record's command plays, 0x3074–0x3077 → 0–3
/// (0 otherwise).
pub fn reel_kind(b: &Battle, slot: u8) -> i32 {
    if usize::from(slot) >= r::FULL_SLOTS {
        return 0;
    }
    match b.records.get(usize::from(slot)).u16_at(r::COMMAND_ID) {
        0x3075 => 1,
        0x3076 => 2,
        0x3077 => 3,
        _ => 0,
    }
}

/// 7b1e40: how many of the three symbols are `s`.
fn count(symbols: [u8; 3], s: u8) -> i32 {
    symbols.iter().filter(|&&v| v == s).count() as i32
}

/// 7b1710: the result of three stopped symbols and its hits: a missing reel (0xff) none; three 10s 0xf; three of
/// 0–3 2 / 4 / 6 / 8, two 1 / 3 / 5 / 7; three of 7–9 10 / 12 / 14, two 9 / 11 / 13; then the 5s and 6s: three 6s
/// 12 hits, three 5s 6, none 0x10, else (5s + 2 · 6s) hits, all 0x11.
pub fn symbols_result(symbols: [u8; 3]) -> (u32, i32) {
    if count(symbols, 0xff) != 0 {
        return (0, 0);
    }
    if count(symbols, 10) > 2 {
        return (0xf, 1);
    }
    let low: [i32; 4] = std::array::from_fn(|k| count(symbols, k as u8));
    for (k, &c) in low.iter().enumerate() {
        if c > 2 {
            return (2 + 2 * k as u32, 1);
        }
    }
    for (k, &c) in low.iter().enumerate() {
        if c > 1 {
            return (1 + 2 * k as u32, 1);
        }
    }
    let high: [i32; 3] = std::array::from_fn(|k| count(symbols, 7 + k as u8));
    for (k, &c) in high.iter().enumerate() {
        if c > 2 {
            return (10 + 2 * k as u32, 1);
        }
    }
    for (k, &c) in high.iter().enumerate() {
        if c > 1 {
            return (9 + 2 * k as u32, 1);
        }
    }
    let (fives, sixes) = (count(symbols, 5), count(symbols, 6));
    if sixes > 2 {
        (0x11, 12)
    } else if fives > 2 {
        (0x11, 6)
    } else if fives == 0 && sixes == 0 {
        (0x10, 1)
    } else {
        (0x11, fives + sixes * 2)
    }
}

/// MsSetReelResult (7b1b50, effect API 0xca0): for Wakka (slot 4) the timed bonus from the time left (+0xd2c,
/// on, +0xd30 the total); the command's targets are the records with a damage buffer from it (attacker and
/// command index), their buffers emptied; then each of the four symbol triples: its result and hits (none
/// without targets), the result's command, its targets (by the command's +0x1a bits 2–3: 0 one drawn per hit
/// (stream 0x13), 1–2 each once (the hits their count), 3 none) into +0xd80 with each hit calculated (789740) on
/// the target's buffer; the re-command entry (result, hits, command). Then the buffers' first bytes 0 and the
/// bonus off.
pub fn set_result(
    ctx: &mut Context<'_>,
    b: &mut Battle,
    slot: u8,
    symbols: [[u8; 3]; 4],
    left: f32,
    total: f32,
) {
    let s = usize::from(slot);
    if s == 4 {
        let rec = b.records.get_mut(s);
        rec.set_f32(r::TIMED_BONUS_GAINED, left);
        rec.set_u8(r::TIMED_BONUS_ON, 1);
        rec.set_f32(r::TIMED_BONUS_BASE, total);
    }
    let index = super::commands::chr_command(b, slot)[2];
    let mut targets: Vec<(usize, usize)> = Vec::new();
    for t in 0..=0x1e {
        for k in 0..2 {
            let at = BUFFERS + k * BUFFER_SIZE;
            let rec = b.records.get_mut(t);
            if rec.u8_at(at + 2) == slot && rec.u8_at(at + 3) == index {
                targets.push((t, at));
                rec.set_u8(at, 0);
                rec.set_u8(at + 1, 0);
                break;
            }
        }
    }
    let mut listed = 0usize;
    for (n, triple) in symbols.iter().enumerate() {
        let (mut result, mut hit_count) = symbols_result(*triple);
        let mut command = 0u16;
        if result == 0 || targets.is_empty() {
            result = 0;
            hit_count = 0;
        } else {
            command = RESULT_COMMANDS[result as usize];
            let ids = [command as u8, (command >> 8) as u8, 0, 0];
            if let Some((cmd, cid)) = hits::command_record(ctx.tables, &ids) {
                let hit =
                    |ctx: &mut Context<'_>, b: &mut Battle, listed: &mut usize, (t, at): (usize, usize)| {
                        b.records.get_mut(s).set_u8(RE_TARGETS + *listed, t as u8);
                        *listed += 1;
                        hits::calculate_target(ctx, b, s, t, &cmd, cid, at, 1);
                        let rec = b.records.get_mut(t);
                        let v = rec.u8_at(at).wrapping_add(1);
                        rec.set_u8(at, v);
                    };
                match (cmd.u16_at(0x1a) >> 2) & 3 {
                    0 => {
                        for _ in 0..hit_count {
                            let pick = ctx.random.next(0x13) as usize % targets.len();
                            hit(ctx, b, &mut listed, targets[pick]);
                        }
                    }
                    1 | 2 => {
                        hit_count = targets.len() as i32;
                        for &target in &targets {
                            hit(ctx, b, &mut listed, target);
                        }
                    }
                    _ => {}
                }
            }
        }
        b.globals.reel_results[n] = [result as u8, hit_count as u8, command as u8, (command >> 8) as u8];
    }
    for &(t, at) in &targets {
        b.records.get_mut(t).set_u8(at, 0);
    }
    b.records.get_mut(s).set_u8(r::TIMED_BONUS_ON, 0);
}

/// 7b1910 (effect API 0xa14): re-command `n`'s targets (after the earlier entries' hits in +0xd80) copied to
/// +0xd40 (0xff past them); its hits and result.
pub fn read_result(b: &mut Battle, slot: u8, n: usize) -> (u8, u8) {
    let s = usize::from(slot);
    if s >= r::FULL_SLOTS || n >= 4 {
        return (0, 0);
    }
    let before: usize = b.globals.reel_results[..n].iter().map(|e| usize::from(e[1])).sum();
    let [result, hit_count, ..] = b.globals.reel_results[n];
    let rec = b.records.get_mut(s);
    for k in 0..0x20 {
        let v = if k < usize::from(hit_count) { rec.u8_at(RE_TARGETS + before + k) } else { 0xff };
        rec.set_u8(READ_TARGETS + k, v);
    }
    (hit_count, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_symbols_make_the_original_results() {
        assert_eq!(symbols_result([0xff, 1, 1]), (0, 0));
        assert_eq!(symbols_result([10, 10, 10]), (0xf, 1));
        assert_eq!(symbols_result([2, 2, 2]), (6, 1));
        assert_eq!(symbols_result([3, 0, 3]), (7, 1));
        assert_eq!(symbols_result([9, 9, 9]), (14, 1));
        assert_eq!(symbols_result([8, 4, 8]), (11, 1));
        assert_eq!(symbols_result([6, 6, 6]), (0x11, 12));
        assert_eq!(symbols_result([5, 5, 5]), (0x11, 6));
        assert_eq!(symbols_result([5, 6, 4]), (0x11, 3));
        assert_eq!(symbols_result([4, 4, 1]), (0x10, 1));
    }
}
