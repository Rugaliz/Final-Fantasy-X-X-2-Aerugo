//! The remaster's "read Al Bhed primers from other saves": native 01c5 on worker 0x5045 (bound by mihn0300 and
//! bjyt0000) opens the save screen in its Al Bhed mode (save manager [ce81f4] +0x360); the file chosen gives only
//! its primer word (6efd10: file +0x3d50, the image's +0x3d10), ORed into the live file's and the letters known
//! ([1325ac4]); the main loop hands the letters to AtelRegistAlbhedDic, and native 0234 (86a040) grants the primers
//! not yet held. Trace: re/spec/native-cases.md (01c5 on worker 0x5045).

/// The live file's primer word (the 0x40-byte header, then the image's +0x3d10).
pub const FILE_PRIMERS: usize = 0x3d50;

/// The save manager's part this mode uses, and the screen's step word [ccb994].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlbhedRead {
    /// Manager +0x360: the Al Bhed mode (648640).
    pub mode: bool,
    /// [ccb994]: 0 none; 2 the screen up; 3 closing; 4 closed (81ff80 steps 2 → 3 → 4 → 0).
    pub step: u8,
    /// Manager +0xc: −1 while the screen is up; 1 a file was read (6efcd0), 0 left (6efde0).
    pub result: i32,
    /// Manager +0x364: the screen ended (647d40); the main loop takes it (648010 → 6f2120).
    found: bool,
}

impl AlbhedRead {
    /// 01c5's init with worker 0x5045 (85b1a0): the mode on (648640(1)), AtelRegistAlbhedDic(1, 1) (returned for the
    /// caller to set), [ccb994] = 2 (6486e0(2)), the screen opened (648790 → 6f1d10: +0x364 = 0, +0xc = −1,
    /// 6efeb0: the screen's state 0x15).
    pub fn open(&mut self) -> (u32, u32) {
        self.mode = true;
        self.step = 2;
        self.found = false;
        self.result = -1;
        (1, 1)
    }

    /// The screen is for the host to run (6efeb0 … 6efde0 while [ccb994] is 2 and the result not given).
    pub fn screen_up(&self) -> bool {
        self.step == 2 && self.result == -1
    }

    /// The main loop holds the scripts while [ccb994] ≠ 0 (648100).
    pub fn holds(&self) -> bool {
        self.step != 0
    }

    /// The screen's end (6efcd0 read / 6efde0 left): 648620(0), 647d50(1 / 0) the result, 647d40 (+0x364 = 1); the
    /// same frame 81ff80 finds the manager's load done (+8 = 4 by 648540(3)) and [ccb998] 0:
    /// TkMenuCloseSaveLoadScreen, [ccb994] = 3. (AtelGetKeepPlayStatusOtakara's other way waits on +0xc = −1,
    /// which was just set.)
    pub fn ended(&mut self, read: bool) {
        self.result = i32::from(read);
        self.found = true;
        if self.step == 2 {
            self.step = 3;
        }
    }

    /// 81ff80's frame for [ccb994] 3 (648530: manager +8 = 0; → 4) and 4 (→ 0, [12fb8c0] being 0 here).
    pub fn frame(&mut self) {
        self.step = match self.step {
            3 => 4,
            4 => 0,
            s => s,
        };
    }

    /// The main loop (820c2d): while the manager's +0x364 is set (taken, cleared), AtelRegistAlbhedDic(1,
    /// [1325ac4]) with the letters known.
    pub fn take_found(&mut self) -> bool {
        std::mem::take(&mut self.found)
    }

    /// 01c5's result with worker 0x5045 (85d8f0): 6 when a file was read, else 2; then the mode off (648640(0)).
    pub fn result(&mut self) -> i32 {
        self.mode = false;
        if self.result == 1 { 6 } else { 2 }
    }
}

/// 6efd10's read: the live file's primer word ORed with the chosen file's (both at +0x3d50); the new word is the
/// live file's, [1325ac4] and [1325b8c]. None when the chosen file has no word there.
pub fn collect_primers(live: &mut [u8], chosen: &[u8]) -> Option<u32> {
    let word = |d: &[u8]| {
        d.get(FILE_PRIMERS..FILE_PRIMERS + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let found = word(chosen)?;
    let new = word(live).unwrap_or(0) | found;
    if let Some(b) = live.get_mut(FILE_PRIMERS..FILE_PRIMERS + 4) {
        b.copy_from_slice(&new.to_le_bytes());
    }
    Some(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(primers: u32) -> Vec<u8> {
        let mut f = vec![0u8; crate::save::STEAM_HEADER_SIZE + crate::save::FFX_IMAGE_SIZE];
        f[FILE_PRIMERS..FILE_PRIMERS + 4].copy_from_slice(&primers.to_le_bytes());
        f
    }

    #[test]
    fn primers_of_another_save_are_ored_in() {
        let mut live = file(0b1011);
        let chosen = file(0x0300_0004);
        assert_eq!(collect_primers(&mut live, &chosen), Some(0x0300_000f));
        assert_eq!(u32::from_le_bytes(live[FILE_PRIMERS..FILE_PRIMERS + 4].try_into().unwrap()), 0x0300_000f);
        // A file too short to hold the word changes nothing.
        let mut live = file(1);
        assert_eq!(collect_primers(&mut live, &file(2)[..FILE_PRIMERS + 2]), None);
        assert_eq!(live[FILE_PRIMERS], 1);
    }

    #[test]
    fn the_screen_steps_and_the_result() {
        let mut a = AlbhedRead::default();
        assert_eq!(a.open(), (1, 1));
        assert!(a.mode && a.screen_up() && a.holds());
        a.ended(true);
        assert!(!a.screen_up() && a.holds());
        assert!(a.take_found());
        assert!(!a.take_found());
        a.frame();
        assert!(a.holds());
        a.frame();
        assert!(!a.holds());
        assert_eq!(a.result(), 6);
        assert!(!a.mode);
        let mut a = AlbhedRead::default();
        a.open();
        a.ended(false);
        assert_eq!(a.result(), 2);
    }
}
