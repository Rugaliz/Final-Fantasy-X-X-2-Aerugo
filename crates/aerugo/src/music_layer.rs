//! The remaster's music layer (FmodMusic.cpp, the object at the sound layer's +0xc): 0xb6 musics, each an event
//! of the music project (`Sound_PC/Music/ffx_music.fev`, group `music`) found by a table of the executable,
//! with the commands the sound queue brings it (read, play, stop, free, volume, volume over frames, fade out) and
//! its update, 30 times a second.
//!
//! An event here is one waveform of the project's bank, named like the event (the projects only have such simple
//! events); it plays through the mixer. Its state as the layer asks it (FMOD's event state): loading (2) while
//! a worker thread reads and decodes the waveform, ready (1) once loaded, with playing (8) and channels active
//! (0x10) while it sounds, paused or not; error (4) when the waveform did not load.

use std::sync::Arc;

use aerugo_audio::{AudioOutput, Bus, Sound, VoiceId, VoiceParams};
use aerugo_formats::fev::{Project, bank_prefix, simple_events};
use aerugo_formats::fsb::Bank;
use aerugo_sim::field::sound::SoundCmd;
use aerugo_vfs::Vfs;

/// The musics the layer keeps.
const MUSICS: usize = 0xb6;

/// Each music's event in the project's group, by its index (DAT b4f1c8; −1: none).
#[rustfmt::skip]
const EVENT_INDEX: [i16; MUSICS] = [
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 29, 10, 13, 21, 47, 69, 6, 18, 9, 34,
    42, 65, 16, 19, 14, 76, 49, 32, 52, 45, 43, 11, 22, 37, 38, 31, 44, 67, 35, 15,
    51, 53, 77, 84, 5, 39, 88, -1, 1, 3, 80, 46, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, 25, 30, 0, 54, 40, 36, 63, 59, 24, 62, 7, 26,
    8, 70, 85, 23, 86, 72, 33, 28, 87, 17, 60, 78, 41, 66, 27, 50, 20, 75, 68, 71,
    17, 2, 73, 12, 83, 4, 56, 55, 57, 58, 48, 64, 74, -1, 61, -1, 79, 82, 81, 75,
    -1, 56
];

/// The music projects: the rearranged music's and the PS2 music's.
const PROJECTS: [&str; 2] = [
    "ffx_data/gamedata/ps3data/sound_pc/music/ffx_music.fev",
    "ffx_data/gamedata/ps3data/sound_pc/music_ps2/ffx_music_ps2.fev",
];

/// An event's waveform: on its way from the worker thread, here, or failed.
#[derive(Debug)]
enum Wave {
    Loading(std::sync::mpsc::Receiver<Option<Sound>>),
    Ready(Sound),
    Failed,
}

/// A loaded event.
#[derive(Debug)]
struct Event {
    wave: Wave,
    voice: Option<VoiceId>,
    /// It sounds (FMOD's playing state; a paused event still does).
    active: bool,
    paused: bool,
    volume: f32,
    /// The event's own volume in the project (the layer's volume scales it).
    base: f32,
    /// A waveform with no loop ends by itself: the update ticks it has left.
    left: Option<u32>,
}

impl Event {
    fn state(&self) -> u32 {
        match self.wave {
            Wave::Loading(_) => 2,
            Wave::Failed => 4,
            Wave::Ready(_) => {
                if self.active {
                    0x19
                } else {
                    1
                }
            }
        }
    }

    fn sound(&self) -> Option<&Sound> {
        match &self.wave {
            Wave::Ready(s) => Some(s),
            _ => None,
        }
    }

    fn looping(&self) -> bool {
        self.sound().is_some_and(|s| s.looping.is_some())
    }

    /// Take the waveform when the worker thread has it.
    fn poll(&mut self, music: usize) {
        if let Wave::Loading(rx) = &self.wave {
            match rx.try_recv() {
                Ok(Some(s)) => self.wave = Wave::Ready(s),
                Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    log::error!("GAP: music {music:#x}: its event's waveform does not load");
                    self.wave = Wave::Failed;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }
}

/// One music's record (0x3c bytes in the original; the offsets in the comments).
#[derive(Debug, Default)]
struct Music {
    /// +0: its event, once read.
    event: Option<Event>,
    /// +4: a stop pauses it instead (it comes back with its volume faded in).
    hold: bool,
    /// +8: it fades out, then stops and is freed.
    stopping: bool,
    /// +0xc: a volume to set once it plays (+0x10 the volume, +0x14 whether it is kept).
    pending: Option<(f32, i32)>,
    /// +0x18: it starts silent and fades in over +0x1c frames.
    fade_in: bool,
    fade_in_frames: i32,
    /// +0x20: it plays (cleared by the event's end).
    playing: bool,
    /// +0x24: its volume moves: +0x28 the frames left, +0x2c the step a frame, +0x30 the target.
    fading: bool,
    frames: i32,
    step: f32,
    target: f32,
    /// +0x34: its volume as last set to keep (0–127); +0x38: its level (0–1).
    kept_volume: f32,
    level: f32,
}

impl Music {
    fn clear_fade(&mut self) {
        self.frames = 0;
        self.step = 0.0;
        self.target = 0.0;
        self.fading = false;
    }
}

/// The music layer.
#[derive(Debug)]
pub struct MusicLayer {
    musics: Vec<Music>,
    /// +0x18: the music last played.
    current: u32,
    /// +0x1c: the current music starts once its event is ready.
    start_pending: bool,
    /// +0x24: the musics are silent.
    mute: bool,
    /// The voice layer's single project (DAT cec174, the events 0x189–0x18e): no battle theme is read then.
    pub voice_single_project: bool,
    /// +0x2c: the PS2 music.
    original: bool,
    /// The project's event names in order, its bank and the bank's path.
    events: Vec<String>,
    /// Each event's own properties in the project (by name): its volume (the game's Event::setVolume scales it)
    /// and whether it loops (else it plays once).
    props: std::collections::HashMap<String, (f32, bool)>,
    bank: Option<(String, Bank)>,
    gaps: Vec<u32>,
    /// The commands behind a music whose waveform is still being read, in order: the original's driver has a music
    /// ready before it goes on (0102's standby), so a volume, a fade or a stop never meets one that is not.
    held: std::collections::VecDeque<SoundCmd>,
    /// Updates so far (for the debug log).
    ticks: u32,
}

impl MusicLayer {
    pub fn new(vfs: &Arc<Vfs>, original: bool) -> MusicLayer {
        let (events, props, bank) = load_project(vfs, original);
        MusicLayer {
            musics: (0..MUSICS).map(|_| Music::default()).collect(),
            current: 0,
            start_pending: false,
            mute: false,
            voice_single_project: false,
            original,
            events,
            props,
            bank,
            gaps: Vec::new(),
            held: Default::default(),
            ticks: 0,
        }
    }

    /// Take the music commands out of the sound queue and run them (the queue's other commands stay).
    pub fn run(&mut self, vfs: &Arc<Vfs>, audio: Option<&AudioOutput>, event: u32, cmds: &mut Vec<SoundCmd>) {
        self.poll();
        self.start_ready(audio, event);
        let (musics, rest) = cmds
            .drain(..)
            .partition::<Vec<_>, _>(|c| (0x13..=0x2f).contains(&c.id) || (c.id == 0 && c.args[1] == 1));
        *cmds = rest;
        self.held.extend(musics);
        // (Another music's read does not wait: they are read side by side.)
        while self.held.front().is_some_and(|c| c.id == 0x28 || !self.loading())
            && let Some(c) = self.held.pop_front()
        {
            let (m, a, b) = (c.args[0] as u32, c.args[1], c.args[2]);
            log::debug!("music: command {:#x} {:?} (event {event:#x})", c.id, c.args);
            match c.id {
                // 707b90 → 7072f0(on, which): which 1 the musics' mute (709520); 2 is the voice layer's.
                0x00 if c.args[1] == 1 => self.set_mute(audio, c.args[0] == 1),
                // 707e20 → 706a20 → 708a00 (SndMusicStandby before a battle): the battle theme made ready.
                0x15 => self.battle_standby(vfs, audio),
                // 707e60 → 708900.
                0x17 => self.event_play(vfs, audio, event, m, a),
                // 706b30: the current music is held.
                0x19 => {
                    if let Some(r) = self.musics.get_mut(self.current as usize) {
                        r.hold = true;
                    }
                }
                // 706b00.
                0x1a => {
                    if let Some(r) = self.musics.get_mut(m as usize) {
                        r.hold = false;
                    }
                }
                // 706a80 / 706a40 (natives 01e7 / 017c) → 7096f0: played; the volume 01e7 hands on is not read.
                0x1b | 0x21 => self.play(vfs, audio, event, m),
                0x1c => self.fade_out(audio, event, m, a),
                // 707ff0: the frames halved, rounded up.
                0x22 => self.volume_over(audio, event, m, (a as f32 * 0.5).ceil() as i32, b),
                0x23 => self.set_volume(audio, m, a as f32, b),
                0x25 => self.free(audio, m),
                0x26 => self.stop(audio, m),
                // 67a1e0 → 706b70 / 706b80 (musics under 0xb6): the current music (+0x18) and +0x20 (nothing reads
                // it) set before the play, whether the music was read or not.
                0x27 => {
                    if m < 0xb6 {
                        self.current = m;
                    }
                    self.play(vfs, audio, event, m)
                }
                0x28 => self.read(vfs, audio, event, m),
                // 706bb0 → 709b10 (67a230): every music stopped, each as by 0x26.
                0x2c => (0..MUSICS as u32).for_each(|m| self.stop(audio, m)),
                // 7069f0 → 708810 (67a030): every music let go, each as by 0x25.
                0x2d => (0..MUSICS as u32).for_each(|m| self.free(audio, m)),
                // (Nothing: 706ac0, 706c10, 706c00, 706ab0, 706aa0, 706a60.)
                0x18 | 0x1d | 0x1e | 0x1f | 0x20 | 0x24 => {}
                0x13..=0x2f => {
                    if !self.gaps.contains(&c.id) {
                        self.gaps.push(c.id);
                        log::error!("GAP: music command {:#x} is not ported", c.id);
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether a music's waveform is still being read.
    fn loading(&self) -> bool {
        self.musics.iter().any(|r| r.event.as_ref().is_some_and(|e| matches!(e.wave, Wave::Loading(_))))
    }

    /// 709c80: the other set of music: everything stops, the musics read are read again and those that played play.
    pub fn set_original(&mut self, vfs: &Arc<Vfs>, audio: Option<&AudioOutput>, event: u32, original: bool) {
        if self.original == original {
            return;
        }
        let of = |f: fn(&Music) -> bool| -> Vec<u32> {
            (0..).zip(&self.musics).filter(|(_, r)| f(r)).map(|(m, _)| m).collect()
        };
        let read = of(|r| r.event.is_some());
        let mut played = of(|r| r.event.is_some() && r.playing && r.kept_volume > 0.0 && !r.stopping);
        // (The original reads a music at once; one that still waits for its waveform here counts as playing.)
        let waits = self.start_pending && read.contains(&self.current);
        if waits && !played.contains(&self.current) {
            played.push(self.current);
        }
        for r in &mut self.musics {
            if let Some(e) = &mut r.event {
                Self::halt(audio, e);
            }
            *r = Music::default();
        }
        self.original = original;
        (self.events, self.props, self.bank) = load_project(vfs, original);
        for m in read {
            self.read(vfs, audio, event, m);
        }
        for m in played {
            self.play(vfs, audio, event, m);
        }
    }

    fn apply(audio: Option<&AudioOutput>, e: &Event) {
        if let (Some(a), Some(v)) = (audio, e.voice) {
            a.set_params(
                v,
                VoiceParams {
                    gain: e.volume * e.base,
                    looping: e.looping(),
                    paused: e.paused,
                    bus: Bus::Music,
                    ..VoiceParams::default()
                },
            );
        }
    }

    fn start(audio: Option<&AudioOutput>, e: &mut Event) {
        if let (Some(a), Some(v)) = (audio, e.voice.take()) {
            a.stop(v);
        }
        let Some(sound) = e.sound().cloned() else { return };
        e.active = true;
        e.paused = false;
        e.left = sound
            .looping
            .is_none()
            .then(|| (sound.frames() as f64 / f64::from(sound.rate) * 30.0).ceil() as u32);
        let params = VoiceParams {
            gain: e.volume * e.base,
            looping: sound.looping.is_some(),
            bus: Bus::Music,
            ..VoiceParams::default()
        };
        e.voice = audio.map(|a| a.play(sound, params));
    }

    fn halt(audio: Option<&AudioOutput>, e: &mut Event) {
        if let (Some(a), Some(v)) = (audio, e.voice.take()) {
            a.stop(v);
        }
        e.active = false;
        e.paused = false;
    }

    /// The waveforms the worker threads have finished.
    fn poll(&mut self) {
        for (m, r) in self.musics.iter_mut().enumerate() {
            if let Some(e) = &mut r.event {
                e.poll(m);
            }
        }
    }

    /// 709080: read a music (its event out of the project).
    fn read(&mut self, vfs: &Arc<Vfs>, audio: Option<&AudioOutput>, event: u32, m: u32) {
        let Some(r) = self.musics.get(m as usize) else { return };
        let special = r.event.is_some() && r.stopping && event == 0xd0 && m == 0xc;
        if special {
            return;
        }
        if r.stopping {
            self.musics[m as usize].stopping = false;
            self.stop(audio, m);
            self.free(audio, m);
            self.musics[m as usize].clear_fade();
        }
        self.musics[m as usize].level = 1.0;
        if self.musics[m as usize].event.is_none() {
            let index = EVENT_INDEX[m as usize];
            if (index as u32) < 0xb6 {
                let event = self.load(vfs, index as usize);
                if event.is_none() {
                    log::error!("GAP: music {m:#x}: event {index} of the music project does not load");
                }
                self.musics[m as usize].event = event;
            }
            self.start_pending = false;
        }
    }

    /// An event of the project: its waveform is read and decoded on a worker thread.
    fn load(&self, vfs: &Arc<Vfs>, index: usize) -> Option<Event> {
        let name = self.events.get(index)?.clone();
        let (path, bank) = self.bank.as_ref()?;
        let sample = bank.samples.iter().find(|s| s.name == name)?.clone();
        let Some(&(base, loops)) = self.props.get(&name) else {
            log::error!("GAP: music event {name}: its properties (volume, loop mode) are not in the project");
            return None;
        };
        // A looping event loops by its waveform's loop points, or the whole waveform; one that plays once does not.
        let looping =
            if loops { sample.looping.or(Some((0, sample.frames.saturating_sub(1)))) } else { None };
        let (path, bank, vfs) = (path.clone(), bank.clone(), vfs.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let sound = vfs
                .read_range(&path, sample.data.start as u64, sample.data.len() as u64)
                .ok()
                .and_then(|data| bank.decode_data(&sample, &data).ok())
                .map(|pcm| Sound::from_i16(&pcm, sample.channels, sample.rate, looping));
            log::info!(
                "music: event {index} {name} read ({} Hz, {} channels, {:.1} s, loop {:?}, volume {base})",
                sample.rate,
                sample.channels,
                f64::from(sample.frames) / f64::from(sample.rate.max(1)),
                looping
            );
            let _ = tx.send(sound);
        });
        Some(Event {
            wave: Wave::Loading(rx),
            voice: None,
            active: false,
            paused: false,
            volume: 1.0,
            base,
            left: None,
        })
    }

    /// 708720: free a music's event (unless it is held or fading out).
    fn free(&mut self, audio: Option<&AudioOutput>, m: u32) {
        let Some(r) = self.musics.get_mut(m as usize) else { return };
        if r.event.is_some() && !r.hold && !r.stopping {
            if let Some(e) = &mut r.event {
                Self::halt(audio, e);
            }
            let (fading, frames, step, target, kept, level) =
                (r.fading, r.frames, r.step, r.target, r.kept_volume, r.level);
            *r = Music { fading, frames, step, target, kept_volume: kept, level, ..Music::default() };
        }
    }

    /// 7099a0: stop a music; a held one pauses.
    fn stop(&mut self, audio: Option<&AudioOutput>, m: u32) {
        let Some(r) = self.musics.get_mut(m as usize) else { return };
        if r.stopping {
            return;
        }
        let Some(e) = &mut r.event else { return };
        if r.fading {
            r.frames = 0;
            r.step = 0.0;
            r.target = 0.0;
            r.fading = false;
        }
        if e.state() & 8 != 0 {
            r.playing = false;
            if r.hold {
                if !e.paused {
                    e.paused = true;
                    Self::apply(audio, e);
                }
            } else {
                Self::halt(audio, e);
            }
        }
    }

    /// 7091b0: the other musics that sound fade out over 0x12 frames.
    fn fade_others(&mut self, audio: Option<&AudioOutput>, event: u32, m: u32) {
        if m as usize >= MUSICS {
            return;
        }
        for other in 0..MUSICS as u32 {
            let r = &self.musics[other as usize];
            let Some(e) = &r.event else { continue };
            if other != m && !r.stopping && r.playing && e.volume > 0.0 && !e.paused {
                self.fade_out(audio, event, other, 0x12);
            }
        }
    }

    /// 709eb0: fade a music out over frames; it stops and is freed at the end.
    fn fade_out(&mut self, audio: Option<&AudioOutput>, event: u32, m: u32, frames: i32) {
        let Some(r) = self.musics.get_mut(m as usize) else { return };
        if r.event.as_ref().is_some_and(|e| e.state() & 8 != 0) {
            r.stopping = true;
            self.volume_over(audio, event, m, frames, 0);
        }
    }

    /// 709ff0: a music's volume to `volume` over frames (at once with none).
    fn volume_over(&mut self, audio: Option<&AudioOutput>, event: u32, m: u32, frames: i32, volume: i32) {
        let zanarkand_plays = self.musics[0x82].playing;
        let Some(r) = self.musics.get_mut(m as usize) else { return };
        let Some(e) = &r.event else { return };
        if frames == 0 {
            r.clear_fade();
            self.set_volume(audio, m, volume as f32, 1);
            return;
        }
        if e.state() & 8 == 0 {
            return;
        }
        let frames = if event == 0x84 && m == 0x82 && zanarkand_plays && frames > 0x168 {
            0x168
        } else if event == 0x15d && m == 0x82 && zanarkand_plays && frames > 0xb4 {
            0xb4
        } else if frames > 0x78 {
            0x78
        } else {
            frames
        };
        r.frames = frames;
        r.target = volume as f32;
        r.step = (volume as f32 - r.level * 127.0) / frames as f32;
        r.fading = true;
    }

    /// 709520 (sound command 0, which 1): the musics' mute. On: every music playing is silent at once (a volume
    /// waiting for it dropped), every other one takes silence once it plays; off: each its kept volume again.
    /// (Only Sg_SetMuteSound sends command 0, with which 2: nothing in the game turns this one on.)
    fn set_mute(&mut self, audio: Option<&AudioOutput>, on: bool) {
        self.mute = on;
        if on {
            for r in &mut self.musics {
                let Some(e) = &mut r.event else { continue };
                if r.playing {
                    r.pending = None;
                    r.level = 0.0;
                    e.volume = 0.0;
                    Self::apply(audio, e);
                } else {
                    r.pending = Some((0.0, 0));
                }
            }
        } else {
            for m in 0..self.musics.len() {
                let kept = self.musics[m].kept_volume;
                self.set_volume(audio, m as u32, kept, 0);
            }
        }
    }

    /// 708a00 (sound command 0x15: SndMusicStandby, AtelForceMusicAllStop's state 6 before a battle): the battle
    /// theme (music 0x10): one still fading out is stopped and freed at once; its level 1; its event (the
    /// project's event 6) read when it has none, unless the voice layer's single project is on ([cec174]), and
    /// then no start pending.
    fn battle_standby(&mut self, vfs: &Arc<Vfs>, audio: Option<&AudioOutput>) {
        const BATTLE_THEME: u32 = 0x10;
        let m = BATTLE_THEME as usize;
        if self.musics[m].stopping {
            self.musics[m].stopping = false;
            self.stop(audio, BATTLE_THEME);
            self.free(audio, BATTLE_THEME);
            self.musics[m].clear_fade();
        }
        self.musics[m].level = 1.0;
        if self.musics[m].event.is_none() && !self.voice_single_project && self.bank.is_some() {
            let event = self.load(vfs, 6);
            if event.is_none() {
                log::error!("GAP: the battle theme's event (6 of the music project) does not load");
            }
            self.musics[m].event = event;
            self.start_pending = false;
        }
    }

    /// 709dd0: a music's volume (0–127; kept with `keep` 1); one not playing takes it once it does.
    fn set_volume(&mut self, audio: Option<&AudioOutput>, m: u32, volume: f32, keep: i32) {
        let mute = self.mute;
        let Some(r) = self.musics.get_mut(m as usize) else { return };
        let Some(e) = &mut r.event else { return };
        if !r.playing {
            r.pending = Some((volume, keep));
            return;
        }
        if keep == 1 {
            r.kept_volume = volume;
        }
        r.pending = None;
        r.level = if mute { 0.0 } else { volume } / 127.0;
        e.volume = r.level;
        Self::apply(audio, e);
    }

    /// 7096f0: play a music: the others fade out; its event starts when it is ready and silent.
    fn play(&mut self, _vfs: &Arc<Vfs>, audio: Option<&AudioOutput>, event: u32, m: u32) {
        if self.musics.get(m as usize).is_none_or(|r| r.event.is_none()) {
            // (+0x20 = 0: the layer's own flag, read by nothing ported.)
            return;
        }
        self.fade_others(audio, event, m);
        self.current = m;
        let r = &mut self.musics[m as usize];
        if r.fading {
            r.clear_fade();
        }
        if !r.playing {
            let e = r.event.as_mut().expect("checked above");
            let state = e.state();
            if state == 1 {
                Self::start(audio, e);
                r.kept_volume = 127.0;
                r.playing = true;
            } else {
                if state & 8 == 0 || event != 0x79 {
                    self.start_pending = true;
                    return;
                }
                self.stop(audio, m);
                let r = &mut self.musics[m as usize];
                Self::start(audio, r.event.as_mut().expect("checked above"));
                r.kept_volume = 127.0;
                r.playing = true;
                r.hold = false;
            }
        }
        self.started(audio, event, m);
    }

    /// The end of a start (7096f0, 709270): silent when the musics are, or fading in when asked to.
    fn started(&mut self, audio: Option<&AudioOutput>, event: u32, m: u32) {
        if self.mute {
            let r = &mut self.musics[m as usize];
            r.fade_in = false;
            r.fade_in_frames = 0;
            self.set_volume(audio, m, 0.0, 0);
        }
        let r = &mut self.musics[m as usize];
        if r.fade_in && r.fade_in_frames != 0 {
            let frames = r.fade_in_frames;
            self.set_volume(audio, m, 0.0, 1);
            self.volume_over(audio, event, m, frames, 0x7f);
            let r = &mut self.musics[m as usize];
            r.fade_in = false;
            r.fade_in_frames = 0;
        }
    }

    /// 708900: an event's music: a held one comes back (faded in over 0x12 frames); another than the current
    /// one is read and played, fading in over `frames`, the current one fading out over 0x3c.
    fn event_play(&mut self, vfs: &Arc<Vfs>, audio: Option<&AudioOutput>, event: u32, m: u32, frames: i32) {
        let Some(r) = self.musics.get_mut(m as usize) else { return };
        if r.hold {
            let Some(e) = &mut r.event else {
                r.hold = false;
                return;
            };
            e.paused = false;
            Self::apply(audio, e);
            self.fade_out(audio, event, 0x10, 0x12);
            self.fade_out(audio, event, 0x8a, 0x12);
            self.fade_others(audio, event, m);
            self.current = m;
            let r = &mut self.musics[m as usize];
            r.playing = true;
            r.hold = false;
            self.set_volume(audio, m, 0.0, 1);
            self.volume_over(audio, event, m, 0x12, 0x7f);
        } else if self.current != m {
            r.fade_in = true;
            r.fade_in_frames = frames;
            let current = self.current;
            self.fade_out(audio, event, current, 0x3c);
            self.read(vfs, audio, event, m);
            self.play(vfs, audio, event, m);
        }
    }

    /// The layer's update (708e50, then 709270 for the current music), once every 1/30 s.
    pub fn tick(&mut self, audio: Option<&AudioOutput>, event: u32) {
        self.poll();
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(150) && log::log_enabled!(log::Level::Debug) {
            let playing: Vec<String> = self
                .musics
                .iter()
                .enumerate()
                .filter(|(_, r)| r.playing)
                .map(|(m, r)| format!("{m:#x} at {:.2}", r.level))
                .collect();
            log::debug!(
                "music: playing {playing:?}; output peak {:.3}",
                audio.map_or(0.0, AudioOutput::peak)
            );
        }
        for m in 0..MUSICS as u32 {
            let r = &mut self.musics[m as usize];
            // The event's end (its callback 707a50) clears the playing flag.
            if let Some(e) = &mut r.event
                && e.active
                && !e.paused
                && let Some(left) = &mut e.left
            {
                *left = left.saturating_sub(1);
                if *left == 0 {
                    Self::halt(audio, e);
                    r.playing = false;
                }
            }
            // 709f20: a volume waiting for the music to play.
            if let Some((v, keep)) = r.pending
                && r.event.is_some()
                && r.playing
            {
                self.set_volume(audio, m, v, keep);
            }
            let r = &mut self.musics[m as usize];
            if !r.fading {
                continue;
            }
            let frames = r.frames;
            r.frames -= 1;
            if frames < 0 {
                let target = r.target;
                self.set_volume(audio, m, target, 1);
                if self.musics[m as usize].stopping {
                    self.musics[m as usize].stopping = false;
                    self.stop(audio, m);
                    self.free(audio, m);
                }
                self.musics[m as usize].clear_fade();
            } else {
                let Some(e) = &r.event else { return };
                if e.state() & 8 != 0 {
                    let v = (r.step + r.level * 127.0).clamp(0.0, 127.0);
                    self.set_volume(audio, m, v, 1);
                }
            }
        }
        self.start_ready(audio, event);
    }

    /// 709270: the current music starts once its event is ready.
    fn start_ready(&mut self, audio: Option<&AudioOutput>, event: u32) {
        let m = self.current;
        if self.start_pending && m != 0 && (m as usize) < MUSICS {
            let r = &mut self.musics[m as usize];
            if !r.playing
                && let Some(e) = &mut r.event
                && e.state() == 1
            {
                Self::start(audio, e);
                self.start_pending = false;
                r.kept_volume = 127.0;
                r.playing = true;
                self.started(audio, event, m);
            }
        }
    }

    /// Everything stops (the field closes).
    pub fn close(&mut self, audio: Option<&AudioOutput>) {
        for r in &mut self.musics {
            if let Some(e) = &mut r.event {
                Self::halt(audio, e);
            }
            *r = Music::default();
        }
        self.current = 0;
        self.start_pending = false;
        self.held.clear();
    }
}

/// A music project's event names, its bank and the bank's path.
fn load_project(
    vfs: &Arc<Vfs>,
    original: bool,
) -> (Vec<String>, std::collections::HashMap<String, (f32, bool)>, Option<(String, Bank)>) {
    let path = PROJECTS[usize::from(original)];
    let data = vfs.read(path).ok();
    let project = data.as_deref().and_then(|d| Project::parse(d).ok());
    let props = data
        .as_deref()
        .and_then(|d| simple_events(d).ok())
        .map(|ev| ev.into_iter().map(|e| (e.name, (e.volume, e.looping))).collect())
        .unwrap_or_default();
    let bank_path = format!("{}00.fsb", bank_prefix(path));
    let bank = load_bank(vfs, &bank_path).map(|b| (bank_path, b));
    if project.is_none() || bank.is_none() {
        log::error!("GAP: the music project {path} or its bank does not load: no music");
    }
    (project.map(|p| p.events).unwrap_or_default(), props, bank)
}

/// A bank's header (the sample data stays in the archive until an event is read).
fn load_bank(vfs: &Arc<Vfs>, path: &str) -> Option<Bank> {
    let size = vfs.size(path)? as usize;
    let first = vfs.read_range(path, 0, 0x40).ok()?;
    let len = Bank::header_len(&first).ok()?;
    let head = vfs.read_range(path, 0, len as u64).ok()?;
    Bank::parse_header(&head, size).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The other set of music while one plays (the settings, or the Esc menu): the same music goes on, out of the other
    /// project. (The game's files: skipped without them.)
    #[test]
    fn the_other_set_plays_the_same_music_on() {
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = Vfs::new();
        vfs.mount_install(&install).unwrap();
        let vfs = Arc::new(vfs);
        let mut l = MusicLayer::new(&vfs, false);
        let cmd = |id: u32, m: i32| SoundCmd { id, args: [m, 0, 0, 0] };
        for m in [11, 22, 0x14] {
            let mut cmds = vec![cmd(0x28, m), cmd(0x27, m)];
            l.run(&vfs, None, 0, &mut cmds);
            let plays = |l: &mut MusicLayer| {
                for _ in 0..400 {
                    l.run(&vfs, None, 0, &mut Vec::new());
                    l.tick(None, 0);
                    if l.musics[m as usize].playing {
                        return true;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                false
            };
            assert!(plays(&mut l), "music {m:#x} starts");
            // Twice before the waveform is read: it still goes on.
            l.set_original(&vfs, None, 0, true);
            l.set_original(&vfs, None, 0, false);
            assert!(plays(&mut l), "music {m:#x} goes on after two changes at once");
            for original in [true, false] {
                l.set_original(&vfs, None, 0, original);
                assert!(plays(&mut l), "music {m:#x} goes on in the other set ({original})");
            }
        }
    }

    /// A scene's start: the music comes in and is turned down at once, then another faded before it has sounded
    /// (slik1000: 0x17 then 0x22 to 48; the commands come in one frame, long before the waveform is read).
    #[test]
    fn commands_wait_for_the_waveform() {
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = Vfs::new();
        vfs.mount_install(&install).unwrap();
        let vfs = Arc::new(vfs);
        let mut l = MusicLayer::new(&vfs, false);
        let cmd = |id: u32, a: i32, b: i32, c: i32| SoundCmd { id, args: [a, b, c, 0] };
        let settle = |l: &mut MusicLayer| {
            for _ in 0..600 {
                l.run(&vfs, None, 0, &mut Vec::new());
                l.tick(None, 0);
                if l.held.is_empty() && !l.loading() && l.musics.iter().all(|r| !r.fading) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("the music does not settle");
        };
        let other = SoundCmd { id: 0x33, args: [1, 0, 0, 0] };
        let mut cmds = vec![cmd(0x28, 15, 0, 0), cmd(0x17, 15, 240, 0), other, cmd(0x22, 15, 120, 48)];
        l.run(&vfs, None, 0, &mut cmds);
        assert_eq!(
            cmds.iter().map(|c| c.id).collect::<Vec<_>>(),
            [0x33],
            "the other layers' commands do not wait"
        );
        settle(&mut l);
        assert!(l.musics[15].playing);
        assert!((l.musics[15].level - 48.0 / 127.0).abs() < 0.01, "level {}", l.musics[15].level);
        // Another played and faded out in one frame: both are silent in the end.
        let mut cmds = vec![cmd(0x28, 22, 0, 0), cmd(0x27, 22, 0, 0), cmd(0x1c, 22, 30, 0)];
        l.run(&vfs, None, 0, &mut cmds);
        settle(&mut l);
        assert!(l.musics.iter().all(|r| !r.playing), "a music faded before it was read plays on");
    }
}
