//! The remaster's voice layer (FmodVoice.cpp, the object at the sound layer's +0x10): one voice at a time. A
//! standby (sound command 0x10) reads the voice's event, stopping the one before; a start (0x0f) plays it at
//! full volume; 0x0a stops it; 0x0d sets its volume, at once or over frames. The event is the waveform of the
//! voice's name in its project's bank (see the sim's `VoiceState::locate`).
//!
//! The scripts' waits do not ask this layer: the sim counts each voice's length itself.

use std::collections::HashMap;

use aerugo_audio::{AudioOutput, Bus, Sound, VoiceId, VoiceParams};
use aerugo_formats::fsb::Bank;
use aerugo_sim::field::sound::SoundCmd;
use aerugo_sim::field::voice::VoiceState;
use aerugo_vfs::Vfs;

fn voice_params(gain: f32) -> VoiceParams {
    VoiceParams { gain, bus: Bus::Voice, ..VoiceParams::default() }
}

/// The voice layer.
#[derive(Debug, Default)]
pub struct VoiceLayer {
    /// +0x14: the event read, and the mixer voice playing it.
    event: Option<Sound>,
    voice: Option<VoiceId>,
    /// The event sounds (FMOD's playing state): the layer's updates it has left.
    left: u32,
    /// +0x38: the volume's level (0–1) as last set; +0x50 the volume kept (0–127).
    level: f32,
    kept: f32,
    /// +0x2c: the volume moves: +0x30 the frames left, +0x34 the step a frame, +0x3c the target.
    fading: bool,
    frames: i32,
    step: f32,
    target: f32,
    /// The banks' headers read so far.
    banks: HashMap<String, Option<Bank>>,
    /// +0x54: the state word command 8 sets (the pause's 0 / 1).
    state_word: i32,
    /// +0x80: the voice is silent (sound command 0 with which 2: Sg_SetMuteSound, from the remaster's speed-up,
    /// SpdCtrl_ScaleElapsedTime).
    mute: bool,
    gaps: Vec<u32>,
}

/// The voices the Japanese version leaves out (70add0: while the layer's +8, the language's master version
/// (707080), is 0).
const LEFT_OUT_IN_JAPANESE: [i32; 4] = [0x290_d1c1, 0x290_e1c1, 0x290_f1c1, 0x291_01c1];

impl VoiceLayer {
    pub fn new() -> VoiceLayer {
        VoiceLayer::default()
    }

    /// +0x54: the state word (sound command 0x12 reads it; the pauses set it to 1).
    pub fn state_word(&self) -> i32 {
        self.state_word
    }

    /// Take the voice commands out of the sound queue and run them (the queue's other commands stay).
    pub fn run(
        &mut self,
        vfs: &Vfs,
        audio: Option<&AudioOutput>,
        event: u16,
        voices: &mut VoiceState,
        cmds: &mut Vec<SoundCmd>,
    ) {
        let mut rest = Vec::with_capacity(cmds.len());
        for c in cmds.drain(..) {
            match c.id {
                // 707c10 → 706fd0 → 70b430 → 70e480: a battle shout, over whatever plays.
                0x06 => {
                    let found = voices.locate_shout(vfs, c.args[0]);
                    match found.and_then(|(path, name)| self.waveform(vfs, &path, &name)) {
                        Some(sound) => {
                            log::debug!("voice: shout {} starts", c.args[0]);
                            if let Some(a) = audio {
                                a.play(sound, voice_params(1.0));
                            }
                        }
                        None => log::error!("GAP: battle shout {} does not load", c.args[0]),
                    }
                }
                // 707b90 → 7072f0(on, which): which 2 the voice's mute (70b330: +0x80; on → volume 0, off → the
                // kept volume, neither kept).
                0x00 if c.args[1] == 2 => {
                    self.mute = c.args[0] == 1;
                    let v = if self.mute { 0.0 } else { self.kept };
                    self.set_volume(audio, v, false);
                }
                // 707da0 → 707540 → 70b5c0: the event read starts.
                0x0f => {
                    if let Some(sound) = &self.event {
                        let seconds = sound.frames() as f64 / f64::from(sound.rate);
                        log::debug!("voice: starts ({seconds:.2} s)");
                        // (Its volume 127, 0 while muted, not kept: 70b7f0(127 / 0, 0).)
                        let level = if self.mute { 0.0 } else { 1.0 };
                        self.voice = audio.map(|a| a.play(sound.clone(), voice_params(level)));
                        self.left = (seconds * 30.0).ceil() as u32;
                        self.level = level;
                        self.fading = false;
                    }
                }
                // 7074f0 → 70add0: the Japanese version leaves four voices out; the voice before stops (70b6b0);
                // the voice's event is read.
                0x10 if voices.master_version == 0 && LEFT_OUT_IN_JAPANESE.contains(&c.args[0]) => {}
                0x10 => {
                    self.stop(audio);
                    self.event = self.read(vfs, event, voices, c.args[0]);
                    if self.event.is_none() {
                        log::error!("GAP: voice {:#x} in event {event:#x} does not load", c.args[0]);
                    }
                }
                // 707c80 → 707550 → 70b6b0: the voice stops and its event is let go.
                0x0a => self.stop(audio),
                // 707d10 → 707580 → 70b880: the volume, at once or over ceil(frames / 2) updates.
                0x0d => {
                    let frames = (c.args[0] as f32 * 0.5).ceil() as i32;
                    self.volume_over(audio, frames, c.args[1]);
                }
                // 707d70 → 707560 → 70b7f0(volume, keep): the volume at once, kept when asked.
                0x0e => self.set_volume(audio, c.args[0] as f32, c.args[1] != 0),
                // 707c30 → 707510 → 70b0b0: the voice stops and the event's projects are let go (Aerugo reads a
                // voice's bank header when it is asked for: nothing to let go).
                0x07 => self.stop(audio),
                // 707c60 → 707480 → 70a630 (TK:Init Scene, 88e070, at each event change): the event's voice
                // projects (Aerugo finds a voice's project when it is read: VoiceState::locate) and the music
                // layer's event number (+0x28; the music layer takes the field's).
                0x09 => {}
                // 707c90 → 7074d0, 707cf0 → 7074c0: nothing.
                0x0b | 0x0c => {}
                // 707de0 → 7074e0, 707df0 → 7074b0: the playing flags and the state word, read by the game
                // ([`VoiceLayer::state_word`]).
                0x11 | 0x12 => {}
                // 707c40 → 707520 → 70b370: with an event read, the state word; a change to a word with bit 8
                // would pause the event (FMOD setPaused), which the game's words (the pause's 0 / 1) never have.
                0x08 => {
                    let word = c.args[0];
                    if self.event.is_some() {
                        if word != self.state_word && word & 8 != 0 && !self.gaps.contains(&c.id) {
                            self.gaps.push(c.id);
                            log::error!("GAP: voice state word {word:#x} would pause the voice: not ported");
                        }
                        self.state_word = word;
                    }
                }
                _ => rest.push(c),
            }
        }
        *cmds = rest;
    }

    fn read(&mut self, vfs: &Vfs, event: u16, voices: &mut VoiceState, voice: i32) -> Option<Sound> {
        let (path, name) = voices.locate(vfs, event, voice)?;
        let sound = self.waveform(vfs, &path, &name)?;
        log::debug!("voice: {voice:#x} {name} read from {path}");
        Some(sound)
    }

    fn waveform(&mut self, vfs: &Vfs, path: &str, name: &str) -> Option<Sound> {
        let bank = self.banks.entry(path.to_owned()).or_insert_with(|| load_bank(vfs, path)).as_ref()?;
        let s = bank.samples.iter().find(|s| s.name == name)?;
        let data = vfs.read_range(path, s.data.start as u64, s.data.len() as u64).ok()?;
        let pcm = bank.decode_data(s, &data).ok()?;
        Some(Sound::from_i16(&pcm, s.channels, s.rate, None))
    }

    fn stop(&mut self, audio: Option<&AudioOutput>) {
        if let (Some(a), Some(v)) = (audio, self.voice.take()) {
            a.stop(v);
        }
        self.event = None;
        self.left = 0;
    }

    /// 70b7f0: the volume (0–127) of the voice while it sounds; kept with `keep`.
    fn set_volume(&mut self, audio: Option<&AudioOutput>, volume: f32, keep: bool) {
        if self.event.is_none() || self.left == 0 {
            return;
        }
        if keep {
            self.kept = volume;
        }
        self.level = volume / 127.0;
        if let (Some(a), Some(v)) = (audio, self.voice) {
            a.set_params(v, voice_params(self.level.max(0.0)));
        }
    }

    /// 70b880: the volume to `volume` over frames (at once with none); a step is never under 1 a frame.
    fn volume_over(&mut self, audio: Option<&AudioOutput>, frames: i32, volume: i32) {
        if self.event.is_none() {
            return;
        }
        if frames == 0 {
            self.fading = false;
            (self.frames, self.step, self.target) = (0, 0.0, 0.0);
            self.set_volume(audio, volume as f32, true);
            return;
        }
        if self.left == 0 {
            return;
        }
        self.frames = frames;
        self.target = volume as f32;
        let step = (volume as f32 - self.level * 127.0) / frames as f32;
        self.fading = true;
        self.step = if step < 0.0 && step > -1.0 {
            -1.0
        } else if step > 0.0 && step < 1.0 {
            1.0
        } else {
            step
        };
    }

    /// The layer's update (70acf0: the volume's move), once every 1/30 s.
    pub fn tick(&mut self, audio: Option<&AudioOutput>) {
        if self.fading {
            let frames = self.frames;
            self.frames -= 1;
            if frames < 0 {
                let target = self.target;
                self.set_volume(audio, target, true);
                self.fading = false;
                (self.frames, self.step, self.target) = (0, 0.0, 0.0);
            } else if self.event.is_some() && self.left > 0 {
                let mut v = self.level * 127.0 + self.step;
                if (v - self.target).abs() < 1e-6 {
                    v = self.target;
                }
                self.set_volume(audio, v, true);
            }
        }
        self.left = self.left.saturating_sub(1);
    }

    /// The voice stops (the field closes).
    pub fn close(&mut self, audio: Option<&AudioOutput>) {
        self.stop(audio);
    }
}

/// A bank's header (the sample data stays in the archive until a voice is read).
fn load_bank(vfs: &Vfs, path: &str) -> Option<Bank> {
    let size = vfs.size(path)? as usize;
    let first = vfs.read_range(path, 0, 0x40).ok()?;
    let len = Bank::header_len(&first).ok()?;
    let head = vfs.read_range(path, 0, len as u64).ok()?;
    Bank::parse_header(&head, size).ok()
}
