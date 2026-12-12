//! The remaster's texture videos: a movie played onto screens in the scene (Luca's stadium; the attract demo
//! asks for one that is not in the video lists). One for the whole game (PhyreScene's +0xd68..+0x10dc4).
//!
//! A script asks for a video ahead (01b0 → AtelSetOnMemoryMovieFileWait 873f70 → 643aa0 →
//! graphicSetTextureVideoInfo 66e800: the video and its loop flag; [c322a8] keeps both for the autosave); the
//! next map load starts it (PhyreScene::textureVideoLoad 66fb70: the video's file by number from the video
//! lists, the screens from a layout file chosen by the map's name, three textures for its Y, U and V planes,
//! the decoding thread); the map's unload stops it (textureVideoUnload 670760: the request goes too). A script
//! shows it (01b5 → 644280(1)), and so does a part of 0x33 sub-parts or any part while magic 0x296 is loaded
//! (pppRunPartStd 716c40 sets [ccb9cc]; the main loop's 7185e0 shows the video while the first screen exists).
//! Each frame (PhyreScene::UpdateTextureVideo 654960): the picture at the video's clock goes to the planes;
//! once the first picture is in, the video is paused while not shown and runs while shown (the game's pause
//! pausing it too), and while shown every screen is drawn as a VFX entry of the sorted list.

use std::sync::Arc;

use crate::ppp::vfx::Segment;

/// The video the attract demo's event asks for (not in the video lists: nothing plays).
pub const LOGO_VIDEO: i32 = 200;
/// The video the story value 0x194 asks for (the only one graphicSetTextureVideoInfo refuses).
pub const STORY_VIDEO: i32 = 0x6b;

#[derive(Debug, Clone, PartialEq)]
pub struct TextureVideo {
    /// The video asked for (−1 none) and its loop flag (+0x10c4, +0x10c8).
    pub request: (i32, bool),
    pub loaded: Option<Loaded>,
    /// Shown (+0x10c9).
    pub shown: bool,
    /// A part run asked for the video to be shown ([ccb9cc]: pppRunPartStd 716c40, a part of 0x33 sub-parts or
    /// magic 0x296 loaded; cleared by the map's unload).
    pub magic_shows: bool,
}

impl Default for TextureVideo {
    fn default() -> TextureVideo {
        TextureVideo { request: (-1, false), loaded: None, shown: false, magic_shows: false }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub video: i32,
    /// The movie file (an archive path).
    pub path: String,
    pub looping: bool,
    /// The screens: one VFX entry each (0x78 + k, 0x5bc).
    pub screens: Arc<Vec<Segment>>,
    /// The decoding paused (each PhyFMVPlayerManager::pauseMovie turns it over), paused for being hidden
    /// (+0x10ca), the first picture in (+0xdd1), the game's pause as last seen (+0x10dc4).
    pub paused: bool,
    pub hidden: bool,
    pub picture_in: bool,
    pub game_paused: bool,
    /// The video's clock: frames played.
    pub frames: u32,
}

/// What the frame draws of it: the movie, its clock and the screens.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub path: String,
    pub seconds: f64,
    pub looping: bool,
}

/// A layout file (`TextureVideo/texVideo*.bin`): its screens. Each: u32 N, u32 M, N positions (3 f32), M normals
/// (3 f32), M colours (4 f32), M texture points (2 f32), M u16 indices. The render data takes the arrays as they
/// are (M of each); the draw's vertices are the first N.
pub fn read_layout(d: &[u8]) -> Option<Vec<Segment>> {
    let u32_at = |at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let f32s = |at: usize, n: usize| -> Option<Vec<f32>> {
        (0..n).map(|k| u32_at(at + 4 * k).map(f32::from_bits)).collect()
    };
    let count = u32_at(0)? as usize;
    let mut at = 4;
    let mut screens = Vec::with_capacity(count);
    for _ in 0..count {
        let (n, m) = (u32_at(at)? as usize, u32_at(at + 4)? as usize);
        at += 8;
        let positions = f32s(at, n * 3)?;
        at += n * 12;
        let normals = f32s(at, m * 3)?;
        at += m * 12;
        let colours = f32s(at, m * 4)?;
        at += m * 16;
        let uvs = f32s(at, m * 2)?;
        at += m * 8;
        let indices: Vec<u16> = (0..m)
            .map(|k| d.get(at + 2 * k..at + 2 * k + 2).map(|b| u16::from_le_bytes([b[0], b[1]])))
            .collect::<Option<_>>()?;
        at += m * 2;
        // (The vertices: the first N of each array.)
        let take = |v: &[f32], w: usize| -> Vec<f32> { v.iter().copied().take(n * w).collect() };
        screens.push(Segment {
            positions: positions.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
            normals: take(&normals, 3).chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
            colours: take(&colours, 4).chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]).collect(),
            uvs: take(&uvs, 2).chunks_exact(2).map(|c| [c[0], c[1]]).collect(),
            indices,
            // (The segment's sampler word +0x24 is 1: the repeating sampler.)
            wraps: true,
            ..Segment::default()
        });
    }
    Some(screens)
}

/// The layout file for a map (by its name: lchb01, lchb04, else Luca's; the test for luca08 picks nothing).
pub fn layout_path(map: &str) -> &'static str {
    if map.contains("lchb01") {
        "ffx_data/gamedata/ps3data/texturevideo/texvideolchb.bin"
    } else if map.contains("lchb04") {
        "ffx_data/gamedata/ps3data/texturevideo/texvideolchb04.bin"
    } else {
        "ffx_data/gamedata/ps3data/texturevideo/texvideoluca.bin"
    }
}

impl TextureVideo {
    /// graphicSetTextureVideoInfo 66e800: the video asked for and its loop flag (video 0x6b only by the story).
    pub fn set_info(&mut self, video: i32, looping: i32) {
        if video != STORY_VIDEO {
            self.request = (video, looping != 0);
        }
    }

    /// textureVideoLoad 66fb70, at a map's load. `path_of` finds a video's file in the lists.
    pub fn map_load(
        &mut self,
        vfs: &aerugo_vfs::Vfs,
        map: &str,
        story: u16,
        event: Option<u16>,
        path_of: impl Fn(u32) -> Option<String>,
    ) {
        if story == 0x194 {
            self.request = (STORY_VIDEO, true);
        }
        if event == Some(0x15d) {
            // (A u16 write over the loop flag and the shown flag.)
            self.request = (LOGO_VIDEO, true);
            self.shown = false;
        }
        let (video, looping) = self.request;
        if video == -1 || self.loaded.is_some() {
            return;
        }
        let Some(path) = u32::try_from(video).ok().and_then(&path_of) else {
            log::info!("Texture Video not found for video {video}");
            self.request.0 = -1;
            return;
        };
        let layout = layout_path(map);
        let screens = match vfs.read(layout).ok().as_deref().and_then(read_layout) {
            Some(s) => s,
            None => {
                log::error!("GAP: the texture video's layout {layout} does not read");
                return;
            }
        };
        log::info!(
            "texture video {video} ({path}, {} screens from {layout}) loaded for {map}",
            screens.len()
        );
        self.loaded = Some(Loaded {
            video,
            path,
            looping,
            screens: Arc::new(screens),
            paused: false,
            hidden: false,
            picture_in: false,
            game_paused: false,
            frames: 0,
        });
    }

    /// textureVideoUnload 670760, at a map's unload: [ccb9cc] cleared; a loaded video stops, its screens go,
    /// the shown flag and the request too (643aa0(−1, 0)). Returns whether the request was cleared.
    pub fn map_unload(&mut self) -> bool {
        self.magic_shows = false;
        crate::ppp::take_texture_video_ask();
        if self.loaded.take().is_none() {
            return false;
        }
        self.shown = false;
        self.request = (-1, false);
        true
    }

    /// The main loop's 7185e0 then UpdateTextureVideo 654960 for a frame; `game_paused` is [1340828]. Returns
    /// what the frame draws.
    pub fn frame(&mut self, game_paused: bool) -> Option<Shown> {
        // ([ccb9cc]: set by the part runs since the last frame, kept until the map's unload.)
        if crate::ppp::take_texture_video_ask() {
            self.magic_shows = true;
        }
        // (7185e0: while the first screen's VFX entry, 0x78 / 0x5bc, exists.)
        if self.magic_shows && self.loaded.as_ref().is_some_and(|l| !l.screens.is_empty()) {
            self.shown = true;
        }
        let shown = self.shown;
        let l = self.loaded.as_mut()?;
        if shown && game_paused != l.game_paused {
            l.game_paused = game_paused;
            l.paused = !l.paused;
        }
        // The picture at the clock goes to the planes this frame (the decoding thread always has one).
        let seconds = f64::from(l.frames) / 30.0;
        if l.picture_in {
            if !shown {
                if !l.hidden {
                    l.paused = !l.paused;
                    l.hidden = true;
                }
            } else if l.hidden {
                l.paused = !l.paused;
                l.hidden = false;
            }
        }
        l.picture_in = true;
        if !l.paused {
            l.frames += 1;
        }
        shown.then(|| Shown { path: l.path.clone(), seconds, looping: l.looping })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// texVideoLuca.bin's shape: one screen, 12 vertices, 18 indices.
    #[test]
    fn a_layout_reads_as_the_original_reads_it() {
        let mut d = Vec::new();
        let (n, m) = (4u32, 6u32);
        d.extend(1u32.to_le_bytes());
        d.extend(n.to_le_bytes());
        d.extend(m.to_le_bytes());
        for k in 0..n * 3 {
            d.extend((k as f32).to_le_bytes());
        }
        for _ in 0..m * 3 {
            d.extend(0f32.to_le_bytes());
        }
        for _ in 0..m * 4 {
            d.extend(1f32.to_le_bytes());
        }
        for k in 0..m * 2 {
            d.extend((k as f32 / 10.0).to_le_bytes());
        }
        for i in [0u16, 1, 2, 0, 3, 1] {
            d.extend(i.to_le_bytes());
        }
        let s = read_layout(&d).expect("reads");
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].positions.len(), s[0].uvs.len(), s[0].indices.len()), (4, 4, 6));
        assert_eq!(s[0].positions[1], [3.0, 4.0, 5.0]);
        assert_eq!(s[0].uvs[3], [0.6, 0.7]);
    }

    /// Loaded, the first picture comes in; not shown, the video then pauses; shown, it runs and draws.
    #[test]
    fn the_video_waits_until_it_is_shown() {
        let mut t = TextureVideo::default();
        t.loaded = Some(Loaded {
            video: 107,
            path: "v".into(),
            looping: true,
            screens: Arc::new(Vec::new()),
            paused: false,
            hidden: false,
            picture_in: false,
            game_paused: false,
            frames: 0,
        });
        assert_eq!(t.frame(false), None);
        assert_eq!(t.frame(false), None);
        // (Hidden from the second frame on: paused, the clock held.)
        let l = t.loaded.as_ref().unwrap();
        assert_eq!((l.paused, l.frames), (true, 1));
        t.shown = true;
        assert_eq!(t.frame(false).map(|s| s.seconds), Some(1.0 / 30.0));
        assert_eq!(t.loaded.as_ref().unwrap().frames, 2);
        // The game's pause pauses it; going on resumes it.
        t.frame(true);
        assert!(t.loaded.as_ref().unwrap().paused);
        t.frame(false);
        assert!(!t.loaded.as_ref().unwrap().paused);
    }

    /// pppRunPartStd 716c40: 0x33 sub-parts, or magic 0x296 loaded (any count); nothing else.
    #[test]
    fn which_part_runs_ask_for_the_video() {
        use crate::ppp::part_shows_texture_video as asks;
        assert!(asks(0x33, u32::MAX));
        assert!(asks(1, 0x296));
        assert!(asks(0, 0x296));
        assert!(!asks(0x32, 0x295));
        assert!(!asks(0x34, u32::MAX));
    }

    /// A part run's ask ([ccb9cc]) shows a loaded video from the next frame on, until the map's unload; with no
    /// video loaded it waits (the flag stays set).
    #[test]
    fn a_part_run_shows_the_video_until_the_unload() {
        let mut t = TextureVideo::default();
        crate::ppp::ask_texture_video();
        assert_eq!(t.frame(false), None);
        assert!(t.magic_shows && !t.shown);
        t.loaded = Some(Loaded {
            video: 106,
            path: "v".into(),
            looping: true,
            screens: Arc::new(vec![Segment::default()]),
            paused: false,
            hidden: false,
            picture_in: false,
            game_paused: false,
            frames: 0,
        });
        assert!(t.frame(false).is_some());
        assert!(t.map_unload());
        crate::ppp::ask_texture_video();
        t.map_unload();
        assert!(!t.magic_shows && !crate::ppp::take_texture_video_ask());
    }
}
