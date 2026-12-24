//! The remaster's autosave and what the save records at each event's start.
//!
//! TK:Init Scene (88e070) ends, for most events, by writing the save's way back and its music, then building the
//! save file and keeping a copy of it (TkPushEvStatus 88e800, TkMenuPreSave 8b50b0, 6484d0). The first time the
//! player's worker takes its turn with a body after that (graphicShowAutoSavePrompt 869e40, from 866800), the copy
//! is written as ffx_000 (647e10 → 6f1c40 → 6f0510) and the running chocobo comes up
//! (PhyreScene::showAutoSavingPrompt 66f480). A loaded file's music word becomes the music 0188 starts
//! (648540(3)). Trace: re/spec/autosave.md.

/// Events TK:Init Scene records nothing for (besides the Eternal Calm scenes): the title and system events and a
/// few scenes of their own.
const LEFT_OUT: [u16; 12] = [0x11a, 0xc2, 0x15c, 0x15d, 0x170, 0xff, 0xd1, 0xd4, 0x10e, 0x140, 0x77, 0xf7];
/// The system event (the title, the game over); the second event after it is the first recorded.
const SYSTEM_EVENT: u16 = 0x17;
/// The place the autosave never writes for (6f1c40).
const NO_AUTOSAVE_PLACE: u16 = 0x1b;
/// The save file's place word (the header's +0x18).
const FILE_PLACE: usize = 0x18;
/// The autosave's file number.
pub const FILE: usize = 0;

/// The autosave's state (globals of the original that outlive an event).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoSave {
    /// [023cbebc]: the copy waits for the player's turn.
    pub due: bool,
    /// [c58e40] / [1330840]: the system event was entered; the events after it are counted, and the second is
    /// the first recorded.
    hold: bool,
    held_events: u32,
    /// [1597f70]: the save file as last built (the 0x40-byte header, then the image).
    pub file: Vec<u8>,
    /// [ce81f0]: the copy taken at the event's start.
    pub copy: Vec<u8>,
}

/// TkPushEvStatus (88e800): the save's first twelve bytes kept at +0xc0, and the entrances (+0xc, +0xd) as words
/// at +0xcc and +0xce (the way back map changes read).
fn push_ev_status(save: &mut [u8]) {
    if save.len() < 0xd0 {
        return;
    }
    save.copy_within(0..0xc, 0xc0);
    let (a, b) = (u16::from(save[0xc]), u16::from(save[0xd]));
    save[0xcc..0xce].copy_from_slice(&a.to_le_bytes());
    save[0xce..0xd0].copy_from_slice(&b.to_le_bytes());
}

fn set_u16(save: &mut [u8], at: usize, v: u16) {
    if let Some(b) = save.get_mut(at..at + 2) {
        b.copy_from_slice(&v.to_le_bytes());
    }
}

fn u16_at(d: &[u8], at: usize) -> u16 {
    d.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

/// What TK:Init Scene's end reads besides the save.
#[derive(Debug)]
pub struct SceneStart<'a> {
    pub event: u16,
    /// [1327130]: the music the scripts last made the current one (−1 none).
    pub music: i32,
    /// [13300e0]: each music's volume as last set (8863d0).
    pub music_volume: &'a [u8; 256],
    /// [c322a8]: the texture video playing (its number, the next byte its kind; 0xffff none).
    pub texture_video: u16,
    pub language_type: u8,
    /// [1841c14]: the menu's party list as last built.
    pub party: &'a [u8],
}

/// The save's music word (+0xa8): the event's music ([1327130], −1 none) and its volume above it.
pub fn music_word(music: i32, volumes: &[u8; 256]) -> u16 {
    let volume = if music == -1 {
        0
    } else {
        volumes.get(music as usize).copied().unwrap_or_else(|| {
            log::error!("GAP: music {music} past the volume table for a save's music");
            0
        })
    };
    u16::from(volume) << 8 | music as u16
}

impl AutoSave {
    /// TK:Init Scene's end (88e070) for event `s.event`; `counter` is the save counter (8b3e60 adds one).
    pub fn scene_start(&mut self, save: &mut [u8], s: &SceneStart, counter: &mut u32) {
        let event = s.event;
        if event == SYSTEM_EVENT {
            self.hold = true;
            self.held_events = 0;
            return;
        }
        let calm = (0..=6).contains(&(i32::from(event) - crate::escmenu::ETERNAL_CALM_FIRST));
        if LEFT_OUT.contains(&event) || calm {
            return;
        }
        if self.hold {
            self.held_events += 1;
            if self.held_events != 2 {
                return;
            }
            self.hold = false;
        }
        self.due = true;
        // The way back (+0xb8 the entrance, +0xba the map), the music with its volume, the texture video + 1.
        let entrance = u16::from(save.get(0xc).copied().unwrap_or(0));
        set_u16(save, 0xb8, entrance);
        set_u16(save, 0xba, u16_at(save, 0));
        set_u16(save, 0xa8, music_word(s.music, s.music_volume));
        set_u16(save, 0xaa, s.texture_video.wrapping_add(1));
        push_ev_status(save);
        // TkMenuPreSave: the save file (8b3e60 with the counter one up). Its location, play time and icon go to
        // the platform's save info (SaveDataGetLoc 6486c0, SaveDataUpdateIcon 648920) and its PS2 icon file to
        // 159e870, none of which anything reads on PC. Then 6484d0: the copy.
        *counter = counter.saturating_add(1);
        self.file = crate::save::steam_file(save, *counter, s.language_type, s.party);
        self.copy = self.file.clone();
    }

    /// graphicShowAutoSavePrompt's end (869e40) for the player's worker with a body: the copy written when due.
    /// The file to write as ffx_000 (the prompt comes up with it), none when not due or the place is the one never
    /// written (0x1b).
    pub fn player_turn(&mut self) -> Option<Vec<u8>> {
        if !std::mem::take(&mut self.due) {
            return None;
        }
        // 6f1c40: the file's place word into the copy, then 6f0510 its checksum (SaveDataWriteCrc 648f20) and
        // the write.
        let place = u16_at(&self.file, FILE_PLACE);
        if place == NO_AUTOSAVE_PLACE || self.copy.len() < crate::save::STEAM_HEADER_SIZE {
            return None;
        }
        let mut copy = self.copy.clone();
        set_u16(&mut copy, FILE_PLACE, place);
        crate::save::write_checksum(&mut copy);
        Some(copy)
    }
}

/// 648540(3) after a load (al_bhed_letters, [1325ac4], 0): the file's music word (+0xa8, sign-extended) becomes
/// the music 0188 starts ([c526d0]); its texture video word less one (sign-extended) is the texture video asked
/// for: 643aa0(its low byte, the rest shifted down by 8). Returns the music and (video, flag).
pub fn loaded(image: &[u8], al_bhed_letters: i32) -> Option<(i32, (i32, i32))> {
    if al_bhed_letters != 0 {
        return None;
    }
    let word = i32::from(u16_at(image, 0xaa).wrapping_sub(1) as i16);
    Some((i32::from(u16_at(image, 0xa8) as i16), (word & 0xff, word >> 8)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(event: u16) -> SceneStart<'static> {
        static VOLUMES: [u8; 256] = {
            let mut v = [0u8; 256];
            v[0x2e] = 0x50;
            v
        };
        SceneStart {
            event,
            music: 0x2e,
            music_volume: &VOLUMES,
            texture_video: 0xffff,
            language_type: 1,
            party: &[],
        }
    }

    #[test]
    fn an_event_start_records_the_way_back_and_the_music() {
        let mut save = vec![0u8; crate::save::FFX_IMAGE_SIZE];
        save[0..2].copy_from_slice(&0x41u16.to_le_bytes());
        save[2..4].copy_from_slice(&0x40u16.to_le_bytes());
        save[0xc] = 3;
        save[0xd] = 1;
        let mut a = AutoSave::default();
        let mut counter = 4;
        a.scene_start(&mut save, &start(0x41), &mut counter);
        assert!(a.due);
        assert_eq!(counter, 5);
        assert_eq!(u16_at(&save, 0xb8), 3);
        assert_eq!(u16_at(&save, 0xba), 0x41);
        assert_eq!(u16_at(&save, 0xa8), 0x502e);
        assert_eq!(u16_at(&save, 0xaa), 0);
        assert_eq!(u16_at(&save, 0xc0), 0x41);
        assert_eq!(u16_at(&save, 0xc2), 0x40);
        assert_eq!(u16_at(&save, 0xcc), 3);
        assert_eq!(u16_at(&save, 0xce), 1);
        // The file's image: the save with +0x2a set and its checksum.
        assert_eq!(&a.copy[0x40..0x40 + 0x2a], &save[..0x2a]);
        assert_eq!(a.copy[0x40 + 0x2a], 1);
        assert_eq!(&a.copy[0x40 + 0xa8..0x40 + 0xd0], &save[0xa8..0xd0]);
        let file = a.player_turn().unwrap();
        assert_eq!(file, a.copy);
        assert!(a.player_turn().is_none());
    }

    #[test]
    fn the_system_event_holds_the_next_one() {
        let mut save = vec![0u8; crate::save::FFX_IMAGE_SIZE];
        let mut a = AutoSave::default();
        let mut counter = 0;
        a.scene_start(&mut save, &start(SYSTEM_EVENT), &mut counter);
        a.scene_start(&mut save, &start(0x41), &mut counter);
        assert!(!a.due);
        a.scene_start(&mut save, &start(0x42), &mut counter);
        assert!(a.due);
        a.due = false;
        a.scene_start(&mut save, &start(0xc2), &mut counter);
        assert!(!a.due);
        a.scene_start(&mut save, &start(393), &mut counter);
        assert!(!a.due);
    }
}
