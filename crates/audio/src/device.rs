//! SDL3 playback: a float stereo stream whose callback runs the mixer. The rest of the program sends
//! commands; the mixer's state (positions, peak) comes back through a shared snapshot.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use aerugo_platform::sdl3::Sdl;
use aerugo_platform::sdl3::audio::{
    AudioCallback, AudioFormat, AudioSpec, AudioStream, AudioStreamWithCallback,
};
use anyhow::{Result, anyhow};

use crate::mixer::{Mixer, Sound, VoiceId, VoiceParams, Volumes};
use crate::output::CHANNELS;

/// The rate the mixer runs at when the device does not say its own.
const RATE: u32 = 48_000;

/// The device's own rate, so that sounds are resampled once, by us, and not again on their way out. (Not past 96 kHz:
/// nothing in the game goes that high, and every step costs a weak processor.)
fn rate_of(device: Option<&AudioSpec>) -> u32 {
    let own = device.and_then(|spec| spec.freq);
    own.and_then(|f| u32::try_from(f).ok()).filter(|f| (44_100..=96_000).contains(f)).unwrap_or(RATE)
}

enum Command {
    Play(VoiceId, Sound, VoiceParams),
    PlayStream(VoiceId, crate::mixer::SharedStream, u16, u32, f32),
    Params(VoiceId, VoiceParams),
    Stop(VoiceId),
    StopAll,
    StopPassing,
    Volumes(Volumes),
}

/// What the audio thread reports back.
#[derive(Debug, Clone, Default)]
pub struct Status {
    pub voices: Vec<(VoiceId, f64)>,
    pub peak: f32,
}

struct Callback {
    mixer: Mixer,
    commands: Receiver<Command>,
    status: Arc<Mutex<Status>>,
    channels: usize,
    buffer: Vec<f32>,
}

impl AudioCallback<f32> for Callback {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        while let Ok(c) = self.commands.try_recv() {
            match c {
                Command::Play(id, s, p) => self.mixer.play(id, s, p),
                Command::PlayStream(id, s, ch, rate, gain) => self.mixer.play_stream(id, s, ch, rate, gain),
                Command::Params(id, p) => self.mixer.set_params(id, p),
                Command::Stop(id) => self.mixer.stop(id),
                Command::StopAll => self.mixer.stop_all(),
                Command::StopPassing => self.mixer.stop_passing(),
                Command::Volumes(v) => self.mixer.volumes = v,
            }
        }
        // `requested` counts samples of all channels; mix whole frames.
        let frames = (requested.max(0) as usize).div_ceil(self.channels);
        self.buffer.resize(frames * self.channels, 0.0);
        self.mixer.render(&mut self.buffer);
        let _ = stream.put_data_f32(&self.buffer);
        if let Ok(mut s) = self.status.try_lock() {
            s.peak = self.mixer.last_peak;
            s.voices.clear();
        }
    }
}

/// An open playback device.
pub struct AudioOutput {
    _stream: AudioStreamWithCallback<Callback>,
    commands: Sender<Command>,
    next: AtomicU64,
    status: Arc<Mutex<Status>>,
    /// There are speakers around the player.
    pub surround: bool,
}

impl std::fmt::Debug for AudioOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioOutput").finish_non_exhaustive()
    }
}

impl AudioOutput {
    pub fn open(sdl: &Sdl) -> Result<AudioOutput> {
        let audio = sdl.audio().map_err(|e| anyhow!("SDL audio: {e}"))?;
        let device = audio.default_playback_device().format().ok().map(|(spec, _)| spec);
        let rate = rate_of(device.as_ref());
        // (Six channels where there are speakers for them; what they are given is the player's choice.)
        let many = device.as_ref().and_then(|d| d.channels).is_some_and(|c| c as usize >= CHANNELS);
        let channels = if many { CHANNELS } else { 2 };
        let format = Some(AudioFormat::f32_sys());
        let spec = AudioSpec { freq: Some(rate as i32), channels: Some(channels as i32), format };
        let (tx, rx) = channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let mixer = Mixer::with_channels(rate, channels);
        let callback = Callback { mixer, commands: rx, status: status.clone(), channels, buffer: Vec::new() };
        let stream =
            audio.open_playback_stream(&spec, callback).map_err(|e| anyhow!("opening audio output: {e}"))?;
        stream.resume().map_err(|e| anyhow!("starting audio output: {e}"))?;
        log::info!("audio output open: {rate} Hz, {channels} channels, float");
        Ok(AudioOutput { surround: many, _stream: stream, commands: tx, next: AtomicU64::new(1), status })
    }

    pub fn play(&self, sound: Sound, params: VoiceParams) -> VoiceId {
        let id = VoiceId(self.next.fetch_add(1, Ordering::Relaxed));
        let _ = self.commands.send(Command::Play(id, sound, params));
        id
    }

    /// Play audio that is appended to `stream` while it plays.
    pub fn play_stream(
        &self,
        stream: crate::mixer::SharedStream,
        channels: u16,
        rate: u32,
        gain: f32,
    ) -> VoiceId {
        let id = VoiceId(self.next.fetch_add(1, Ordering::Relaxed));
        let _ = self.commands.send(Command::PlayStream(id, stream, channels, rate, gain));
        id
    }

    pub fn set_params(&self, id: VoiceId, params: VoiceParams) {
        let _ = self.commands.send(Command::Params(id, params));
    }

    pub fn stop(&self, id: VoiceId) {
        let _ = self.commands.send(Command::Stop(id));
    }

    /// What plays once ends; loops go on.
    pub fn stop_passing(&self) {
        let _ = self.commands.send(Command::StopPassing);
    }

    pub fn stop_all(&self) {
        let _ = self.commands.send(Command::StopAll);
    }

    pub fn set_volumes(&self, volumes: Volumes) {
        let _ = self.commands.send(Command::Volumes(volumes));
    }

    /// Peak level of the last mixed block (before the limiter).
    pub fn peak(&self) -> f32 {
        self.status.lock().map(|s| s.peak).unwrap_or(0.0)
    }
}

impl Drop for AudioOutput {
    /// The sdl3 crate frees the callback (the mixer) before it destroys the stream, so the sound thread could still
    /// be in it. Pausing takes the device's lock, which that thread holds through a whole turn: once this returns the
    /// callback is not running and is not called again.
    fn drop(&mut self) {
        if let Err(e) = self._stream.pause() {
            log::error!("stopping the audio output: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Closed again and again while it mixes, with voices whose samples are freed with the mixer.
    #[test]
    fn it_closes_while_it_plays() {
        aerugo_platform::sdl3::hint::set("SDL_AUDIO_DRIVER", "dummy");
        let sdl = aerugo_platform::sdl3::init().unwrap();
        for i in 0..20 {
            let out = AudioOutput::open(&sdl).unwrap();
            let sound = Sound::from_i16(&vec![1000; 2_000_000], 2, 44_100, Some((0, 1_000_000)));
            for _ in 0..200 {
                out.play(sound.clone(), VoiceParams::default());
            }
            drop(sound);
            std::thread::sleep(std::time::Duration::from_millis(20 + i % 11));
        }
    }
}
