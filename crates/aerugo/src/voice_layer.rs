//! The remaster's voice layer (FmodVoice.cpp, the object at the sound layer's +0x10): one voice at a time. A
//! standby (sound command 0x10) reads the voice's event, stopping the one before; a start (0x0f) plays it at
//! full volume. The event is the waveform of the voice's name in its project's bank (see the sim's
//! `VoiceState::locate`).
//!
//! The scripts' waits do not ask this layer: the sim counts each voice's length itself.

use std::collections::HashMap;

use aerugo_audio::{AudioOutput, Sound, VoiceId, VoiceParams};
use aerugo_formats::fsb::Bank;
use aerugo_sim::field::sound::SoundCmd;
use aerugo_sim::field::voice::VoiceState;
use aerugo_vfs::Vfs;

/// The voice layer.
#[derive(Debug, Default)]
pub struct VoiceLayer {
    /// +0x14: the event read, and the mixer voice playing it.
    event: Option<Sound>,
    voice: Option<VoiceId>,
    /// The banks' headers read so far.
    banks: HashMap<String, Option<Bank>>,
    gaps: Vec<u32>,
}

impl VoiceLayer {
    pub fn new() -> VoiceLayer {
        log::error!(
            "GAP: the voice layer plays each voice at full volume from its start: its volume commands, its \
             fade (70acf0), its mute and the voices it leaves out (ids 0x290d1c1–0x29101c1 unless its +8 is \
             set) are not ported"
        );
        VoiceLayer::default()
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
                // 707da0 → 707540 → 70b5c0: the event read starts.
                0x0f => {
                    if let Some(sound) = &self.event {
                        log::debug!("voice: starts ({:.2} s)", sound.frames() as f64 / f64::from(sound.rate));
                        self.voice = audio.map(|a| a.play(sound.clone(), VoiceParams::default()));
                    }
                }
                // 7074f0 → 70add0: the voice before stops (70b6b0); the voice's event is read.
                0x10 => {
                    self.stop(audio);
                    self.event = self.read(vfs, event, voices, c.args[0]);
                    if self.event.is_none() {
                        log::error!("GAP: voice {:#x} in event {event:#x} does not load", c.args[0]);
                    }
                }
                0x07..=0x12 => {
                    if !self.gaps.contains(&c.id) {
                        self.gaps.push(c.id);
                        log::error!("GAP: voice command {:#x} is not ported", c.id);
                    }
                }
                _ => rest.push(c),
            }
        }
        *cmds = rest;
    }

    fn read(&mut self, vfs: &Vfs, event: u16, voices: &mut VoiceState, voice: i32) -> Option<Sound> {
        let (path, name) = voices.locate(vfs, event, voice)?;
        let bank = self.banks.entry(path.clone()).or_insert_with(|| load_bank(vfs, &path)).as_ref()?;
        let s = bank.samples.iter().find(|s| s.name == name)?;
        let data = vfs.read_range(&path, s.data.start as u64, s.data.len() as u64).ok()?;
        let pcm = bank.decode_data(s, &data).ok()?;
        log::debug!("voice: {voice:#x} {name} read from {path}");
        Some(Sound::from_i16(&pcm, s.channels, s.rate, None))
    }

    fn stop(&mut self, audio: Option<&AudioOutput>) {
        if let (Some(a), Some(v)) = (audio, self.voice.take()) {
            a.stop(v);
        }
        self.event = None;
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
