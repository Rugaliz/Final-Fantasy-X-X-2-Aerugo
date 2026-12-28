//! The mixer: voices playing sounds at any rate, mixed in 32-bit float to stereo at the device rate, then
//! through a peak limiter.

use crate::output::{CHANNELS, Frame, Output, Shaping};
use std::collections::HashMap;
use std::sync::Arc;

use crate::resample::SincTable;

/// Decoded audio: interleaved samples in −1…1.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub samples: Arc<[f32]>,
    pub channels: u16,
    pub rate: u32,
    /// Loop start and end (inclusive), in frames.
    pub looping: Option<(u32, u32)>,
}

impl Sound {
    pub fn from_i16(samples: &[i16], channels: u16, rate: u32, looping: Option<(u32, u32)>) -> Sound {
        let samples: Arc<[f32]> = samples.iter().map(|&s| f32::from(s) / 32768.0).collect();
        Sound { samples, channels: channels.max(1), rate: rate.max(1), looping }
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels as usize
    }
}

/// What a sound belongs to: each has its own volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bus {
    Music,
    Voice,
    Sfx,
    /// Movies and the viewers: the master volume alone.
    #[default]
    Other,
}

/// The volumes (0–1): the master over each bus's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volumes {
    pub master: f32,
    pub music: f32,
    pub voice: f32,
    pub sfx: f32,
    /// What it is heard with.
    pub output: Output,
    /// Loud and quiet brought nearer to each other.
    pub night: bool,
}

impl Default for Volumes {
    fn default() -> Self {
        Volumes { master: 1.0, music: 1.0, voice: 1.0, sfx: 1.0, output: Output::Stereo, night: false }
    }
}

impl Volumes {
    fn of(&self, bus: Bus) -> f32 {
        match bus {
            Bus::Music => self.music,
            Bus::Voice => self.voice,
            Bus::Sfx => self.sfx,
            Bus::Other => 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VoiceParams {
    /// Linear gain.
    pub gain: f32,
    /// −1 left … 1 right (mono sounds by constant power; of a stereo sound the other side goes down).
    pub pan: f32,
    /// Playback speed (1 = original pitch).
    pub pitch: f32,
    /// Follow the sound's loop points.
    pub looping: bool,
    /// Held where it is, silent, until let go.
    pub paused: bool,
    pub bus: Bus,
}

impl Default for VoiceParams {
    fn default() -> Self {
        VoiceParams { gain: 1.0, pan: 0.0, pitch: 1.0, looping: false, paused: false, bus: Bus::Other }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VoiceId(pub u64);

/// Audio fed while it plays (movies, streamed music): interleaved samples appended by the producer.
#[derive(Debug, Default)]
pub struct Stream {
    pub samples: std::collections::VecDeque<f32>,
    /// No more samples will come; the voice ends when the queue runs dry.
    pub finished: bool,
    /// Frames the mixer has consumed so far (a clock for synchronising pictures).
    pub played_frames: u64,
}

pub type SharedStream = Arc<std::sync::Mutex<Stream>>;

#[derive(Debug)]
struct StreamVoice {
    id: VoiceId,
    shared: SharedStream,
    channels: usize,
    rate: u32,
    gain: f32,
    /// Local window of interleaved samples; `base` is the frame index of its first frame.
    buf: Vec<f32>,
    base: i64,
    pos: f64,
    /// Held where it is, silent (its stream not read on), until let go.
    paused: bool,
    ramp: Ramp,
    ending: bool,
}

#[derive(Debug)]
struct Voice {
    id: VoiceId,
    sound: Sound,
    params: VoiceParams,
    /// Position in source frames.
    pos: f64,
    /// It went round its loop: what comes before the loop's start is then its end.
    looped: bool,
    ramp: Ramp,
    /// Stopped: it goes silent, then it is gone.
    ending: bool,
}

/// The cutoffs a kernel is made for, in parts of the source's own highest frequency.
const CUTOFFS: u32 = 64;

/// Frames a voice's volume takes to a new value (some 10 ms: the game sets volumes 30 times a second, and a step
/// in the middle of a wave is a click), and those it takes to silence when it stops or pauses.
const RAMP: u32 = 512;
const STOP_RAMP: u32 = 192;

/// A pair of gains (left, right) on its way to a target.
#[derive(Debug, Clone, Copy, Default)]
struct Ramp {
    now: [f32; 2],
    target: [f32; 2],
    left: u32,
    /// A voice starts at its volume at once.
    started: bool,
}

impl Ramp {
    fn toward(&mut self, target: [f32; 2], frames: u32) {
        if !self.started {
            *self = Ramp { now: target, target, left: 0, started: true };
        } else if self.target != target {
            self.target = target;
            self.left = frames;
        }
    }

    fn next(&mut self) -> [f32; 2] {
        if self.left > 0 {
            for c in 0..2 {
                self.now[c] += (self.target[c] - self.now[c]) / self.left as f32;
            }
            self.left -= 1;
            if self.left == 0 {
                self.now = self.target;
            }
        }
        self.now
    }

    fn silent(&self) -> bool {
        self.started && self.left == 0 && self.now == [0.0; 2]
    }
}

/// Peak limiter, the channels linked: it hears some 5 ms ahead, so its gain is down before a peak comes and the wave keeps
/// its shape (one that acts on the peak itself cuts the wave's top off: the very clipping it is there to stop).
#[derive(Debug, Clone)]
pub struct Limiter {
    pub threshold: f32,
    release: f32,
    /// The frames that wait, and for each the gain it asks for.
    ahead: std::collections::VecDeque<(Frame, f32)>,
    /// The envelope: the lowest gain asked for over the window, released slowly; its last values and their sum.
    envelope: f32,
    last: std::collections::VecDeque<f32>,
    sum: f64,
    gain: f32,
}

impl Limiter {
    /// Frames it is behind.
    pub const AHEAD: usize = 240;

    pub fn new(rate: u32) -> Limiter {
        Limiter {
            threshold: 0.98,
            // About 80 ms to recover.
            release: 1.0 - (-1.0 / (0.08 * rate as f32)).exp(),
            ahead: std::iter::repeat_n((Frame::default(), 1.0), Self::AHEAD).collect(),
            envelope: 1.0,
            last: std::iter::repeat_n(1.0, Self::AHEAD + 1).collect(),
            sum: (Self::AHEAD + 1) as f64,
            gain: 1.0,
        }
    }

    pub fn process(&mut self, frame: &mut Frame) {
        let peak = frame.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let asked = if peak > self.threshold { self.threshold / peak } else { 1.0 };
        self.ahead.push_back((*frame, asked));
        // (Nothing is too loud nearly always: then there is nothing to look through.)
        let lowest = if self.envelope >= 1.0 && asked >= 1.0 {
            1.0
        } else {
            self.ahead.iter().fold(1.0f32, |m, f| m.min(f.1))
        };
        if lowest < self.envelope {
            self.envelope = lowest;
        } else {
            self.envelope += (lowest - self.envelope) * self.release;
            if self.envelope > 0.9999 && lowest >= 1.0 {
                self.envelope = 1.0;
            }
        }
        let gone = self.last.pop_front().unwrap_or(1.0);
        self.last.push_back(self.envelope);
        self.sum += f64::from(self.envelope) - f64::from(gone);
        self.gain = (self.sum / self.last.len() as f64).min(1.0) as f32;
        let (out, _) = self.ahead.pop_front().unwrap_or_default();
        *frame = out.map(|v| v * self.gain);
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }
}

#[derive(Debug)]
pub struct Mixer {
    rate: u32,
    voices: Vec<Voice>,
    streams: Vec<StreamVoice>,
    /// The kernels by their cutoff in parts of [`CUTOFFS`] (a sound played faster than the output takes its own).
    tables: HashMap<u32, Arc<SincTable>>,
    pub volumes: Volumes,
    /// The master volume on its way to its setting.
    master: Option<f32>,
    limiter: Limiter,
    /// How many channels go out (2 or [`CHANNELS`]), and what makes them of the mix.
    channels: usize,
    shaping: Shaping,
    /// The block's mix of both sides, and what belongs in the middle.
    mix: Vec<f32>,
    middle: Vec<f32>,
    /// Peak of the last block before the limiter, for meters.
    pub last_peak: f32,
}

impl Mixer {
    pub fn new(rate: u32) -> Mixer {
        Mixer::with_channels(rate, 2)
    }

    /// A mixer for an output of 2 or [`CHANNELS`] channels.
    pub fn with_channels(rate: u32, channels: usize) -> Mixer {
        Mixer {
            rate: rate.max(1),
            voices: Vec::new(),
            streams: Vec::new(),
            tables: HashMap::from([(CUTOFFS, Arc::new(SincTable::new(1.0)))]),
            volumes: Volumes::default(),
            master: None,
            limiter: Limiter::new(rate.max(1)),
            channels: if channels >= CHANNELS { CHANNELS } else { 2 },
            shaping: Shaping::new(rate.max(1)),
            mix: Vec::new(),
            middle: Vec::new(),
            last_peak: 0.0,
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn play(&mut self, id: VoiceId, sound: Sound, params: VoiceParams) {
        self.voices.push(Voice {
            id,
            sound,
            params,
            pos: 0.0,
            looped: false,
            ramp: Ramp::default(),
            ending: false,
        });
    }

    /// The kernel for a sound that goes `step` of its frames a frame of ours: downsampling needs a lower cutoff to avoid
    /// aliasing. (Its pitch may change while it plays.)
    fn table(&mut self, step: f64) -> Arc<SincTable> {
        let cutoff = if step > 1.0 { (0.95 / step * f64::from(CUTOFFS)) as u32 } else { CUTOFFS };
        let made = || Arc::new(SincTable::new(cutoff.max(1) as f32 / CUTOFFS as f32));
        self.tables.entry(cutoff).or_insert_with(made).clone()
    }

    /// Play a stream; samples are pulled from `shared` as needed.
    pub fn play_stream(&mut self, id: VoiceId, shared: SharedStream, channels: u16, rate: u32, gain: f32) {
        self.streams.push(StreamVoice {
            id,
            shared,
            channels: channels.max(1) as usize,
            rate: rate.max(1),
            gain,
            buf: Vec::new(),
            base: 0,
            pos: 0.0,
            paused: false,
            ramp: Ramp::default(),
            ending: false,
        });
    }

    pub fn stop(&mut self, id: VoiceId) {
        // (One not heard yet is gone at once.)
        self.voices.retain(|v| v.id != id || v.ramp.started);
        self.streams.retain(|v| v.id != id || v.ramp.started);
        self.voices.iter_mut().filter(|v| v.id == id).for_each(|v| v.ending = true);
        self.streams.iter_mut().filter(|v| v.id == id).for_each(|v| v.ending = true);
    }

    /// What plays once is over (a scene was skipped); loops go on.
    pub fn stop_passing(&mut self) {
        let passing = |v: &Voice| !(v.params.looping && v.sound.looping.is_some());
        let ids: Vec<VoiceId> = self.voices.iter().filter(|v| passing(v)).map(|v| v.id).collect();
        ids.into_iter().for_each(|id| self.stop(id));
    }

    pub fn stop_all(&mut self) {
        self.voices.clear();
        self.streams.clear();
    }

    pub fn set_params(&mut self, id: VoiceId, params: VoiceParams) {
        if let Some(v) = self.voices.iter_mut().find(|v| v.id == id) {
            v.params = params;
        }
        // A stream takes its gain and pause.
        if let Some(s) = self.streams.iter_mut().find(|s| s.id == id) {
            s.gain = params.gain;
            s.paused = params.paused;
        }
    }

    pub fn is_playing(&self, id: VoiceId) -> bool {
        self.voices.iter().any(|v| v.id == id && !v.ending)
    }

    /// Position of a voice in seconds.
    pub fn position(&self, id: VoiceId) -> Option<f64> {
        self.voices.iter().find(|v| v.id == id).map(|v| v.pos / f64::from(v.sound.rate))
    }

    pub fn voice_count(&self) -> usize {
        self.voices.iter().filter(|v| !v.ending).count() + self.streams.iter().filter(|s| !s.ending).count()
    }

    /// Mix into `out`, its channels interleaved (overwrites it).
    pub fn render(&mut self, out: &mut [f32]) {
        let frames = out.len() / self.channels;
        let output = match self.volumes.output {
            Output::Surround if self.channels < CHANNELS => Output::Stereo,
            output => output,
        };
        let (mut mix, mut middle) = (std::mem::take(&mut self.mix), std::mem::take(&mut self.middle));
        mix.clear();
        mix.resize(2 * frames, 0.0);
        middle.clear();
        middle.resize(frames, 0.0);
        let rate = f64::from(self.rate);
        let mut finished = Vec::new();
        let step = |v: &Voice| f64::from(v.sound.rate) / rate * f64::from(v.params.pitch.max(0.01));
        let steps: Vec<f64> = self.voices.iter().map(step).collect();
        let tables: Vec<Arc<SincTable>> = steps.iter().map(|&s| self.table(s)).collect();
        for ((v, step), table) in self.voices.iter_mut().zip(steps).zip(&tables) {
            let silent = v.params.paused || v.ending;
            if silent && (!v.ramp.started || v.ramp.silent()) {
                if v.ending {
                    finished.push(v.id);
                }
                continue;
            }
            let ch = v.sound.channels as usize;
            let n = v.sound.frames() as i64;
            let loop_range = if v.params.looping {
                v.sound.looping.map(|(a, b)| (i64::from(a), i64::from(b).min(n - 1))).filter(|&(a, b)| b > a)
            } else {
                None
            };
            let samples = &v.sound.samples;
            // Frames past a loop end wrap to its start, and those before its start to its end once it went round;
            // outside the sound they are silent.
            let mut looped = v.looped;
            let fetch = |i: i64, c: usize, looped: bool| -> f32 {
                let i = match loop_range {
                    Some((a, b)) if i > b || looped && i < a => a + (i - a).rem_euclid(b - a + 1),
                    _ => i,
                };
                if i < 0 || i >= n { 0.0 } else { samples[i as usize * ch + c] }
            };
            let pan = v.params.pan.clamp(-1.0, 1.0);
            let gain = v.params.gain * self.volumes.of(v.params.bus);
            let (gl, gr) = if ch == 1 {
                let theta = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
                (theta.cos() * gain, theta.sin() * gain)
            } else {
                ((1.0 - pan).min(1.0) * gain, (1.0 + pan).min(1.0) * gain)
            };
            match silent {
                true => v.ramp.toward([0.0; 2], STOP_RAMP),
                false => v.ramp.toward([gl, gr], RAMP),
            }
            for f in 0..frames {
                if loop_range.is_none() && v.pos >= n as f64 + crate::resample::HALF_TAPS as f64 {
                    finished.push(v.id);
                    break;
                }
                // (Well inside of the sound and its loop nothing has to be looked up.)
                let edge = crate::resample::HALF_TAPS as f64;
                let plain =
                    loop_range.is_none_or(|(a, b)| v.pos >= a as f64 + edge && v.pos + edge < b as f64);
                let at = |c: usize| {
                    let quick = if plain { table.interpolate_within(v.pos, samples, ch, c) } else { None };
                    quick.unwrap_or_else(|| table.interpolate(v.pos, |i| fetch(i, c, looped)))
                };
                let l = at(0);
                let r = if ch == 1 { l } else { at(1) };
                let [gl, gr] = v.ramp.next();
                if output == Output::Surround && v.params.bus == Bus::Voice {
                    middle[f] += (l * gl + r * gr) * std::f32::consts::FRAC_1_SQRT_2;
                } else {
                    mix[2 * f] += l * gl;
                    mix[2 * f + 1] += r * gr;
                }
                v.pos += step;
                if let Some((a, b)) = loop_range
                    && v.pos > b as f64 + 1.0
                {
                    v.pos -= (b - a + 1) as f64;
                    looped = true;
                }
            }
            v.looped = looped;
        }
        self.voices.retain(|v| !finished.contains(&v.id));
        self.render_streams(&mut mix);
        let mut peak = 0.0f32;
        let glide = 1.0 - (-1.0 / (0.005 * self.rate as f32)).exp();
        for ((frame, mix), middle) in
            out.chunks_exact_mut(self.channels).zip(mix.chunks_exact(2)).zip(&middle)
        {
            // (Towards its setting over some 10 ms: a slider's steps would click.)
            let master = self.master.get_or_insert(self.volumes.master);
            *master += (self.volumes.master - *master) * glide;
            // (The night mode hears the game before the player's own volume: a quiet setting is not brought up again.)
            let mut fr = self.shaping.next([mix[0], mix[1]], *middle, output, self.volumes.night);
            fr.iter_mut().for_each(|v| *v *= *master);
            peak = fr.iter().fold(peak, |m, v| m.max(v.abs()));
            self.limiter.process(&mut fr);
            frame.copy_from_slice(&fr[..self.channels]);
        }
        (self.mix, self.middle) = (mix, middle);
        self.last_peak = peak;
    }
}

impl Mixer {
    fn render_streams(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        let rate = f64::from(self.rate);
        let half = crate::resample::HALF_TAPS as i64;
        let steps: Vec<f64> = self.streams.iter().map(|s| f64::from(s.rate) / rate).collect();
        let tables: Vec<Arc<SincTable>> = steps.iter().map(|&s| self.table(s)).collect();
        let mut ended = Vec::new();
        for ((s, step), table) in self.streams.iter_mut().zip(steps).zip(&tables) {
            let silent = s.paused || s.ending;
            if silent && (!s.ramp.started || s.ramp.silent()) {
                if s.ending {
                    ended.push(s.id);
                }
                continue;
            }
            match silent {
                true => s.ramp.toward([0.0; 2], STOP_RAMP),
                false => s.ramp.toward([s.gain; 2], RAMP),
            }
            let ch = s.channels;
            let need_frames = (s.pos + step * frames as f64).ceil() as i64 + half + 1 - s.base;
            let finished = {
                let Ok(mut shared) = s.shared.lock() else { continue };
                let have = (s.buf.len() / ch) as i64;
                let want = ((need_frames - have).max(0) as usize * ch).min(shared.samples.len());
                s.buf.extend(shared.samples.drain(..want));
                shared.finished
            };
            let available = (s.buf.len() / ch) as i64;
            if finished && s.pos as i64 >= s.base + available {
                ended.push(s.id);
                continue;
            }
            let (buf, base) = (&s.buf, s.base);
            let fetch = |i: i64, c: usize| -> f32 {
                let k = i - base;
                if k < 0 || k >= available { 0.0 } else { buf[k as usize * ch + c] }
            };
            let start_pos = s.pos;
            for f in 0..frames {
                // Without data yet, wait (silence) rather than run ahead of the producer.
                if (s.pos as i64) + half >= s.base + available && !finished {
                    break;
                }
                let at = |c: usize| {
                    let quick = table.interpolate_within(s.pos - base as f64, buf, ch, c);
                    quick.unwrap_or_else(|| table.interpolate(s.pos, |i| fetch(i, c)))
                };
                let l = at(0);
                let r = if ch > 1 { at(1) } else { l };
                let [gl, gr] = s.ramp.next();
                out[2 * f] += l * gl;
                out[2 * f + 1] += r * gr;
                s.pos += step;
            }
            let played = (s.pos.floor() - start_pos.floor()).max(0.0) as u64;
            if let Ok(mut shared) = s.shared.lock() {
                shared.played_frames += played;
            }
            // Drop frames well behind the read position.
            let keep_from = (s.pos as i64 - half - 2).max(s.base);
            let drop = ((keep_from - s.base) as usize * ch).min(s.buf.len());
            s.buf.drain(..drop);
            s.base = keep_from;
        }
        self.streams.retain(|s| !ended.contains(&s.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f32, secs: f32, amp: f32) -> Sound {
        let n = (rate as f32 * secs) as usize;
        let s: Vec<i16> = (0..n)
            .map(|i| ((i as f32 * hz / rate as f32 * std::f32::consts::TAU).sin() * amp * 32767.0) as i16)
            .collect();
        Sound::from_i16(&s, 1, rate, None)
    }

    /// A steady stereo sound through a bus: what the left and the right side end up at.
    fn sides(bus: Bus, pan: f32, volumes: Volumes) -> (f32, f32) {
        let mut m = Mixer::new(48_000);
        m.volumes = volumes;
        let sound = Sound::from_i16(&[8192; 9600], 2, 48_000, Some((0, 4799)));
        let params = VoiceParams { pan, bus, looping: true, ..VoiceParams::default() };
        m.play(VoiceId(1), sound, params);
        let mut out = vec![0.0; 4096];
        m.render(&mut out);
        (out[2000], out[2001])
    }

    #[test]
    fn buses_have_their_volumes_under_the_master() {
        let volumes = Volumes { master: 0.5, music: 0.2, voice: 1.0, sfx: 0.4, ..Volumes::default() };
        for (bus, part) in [(Bus::Music, 0.1), (Bus::Voice, 0.5), (Bus::Sfx, 0.2), (Bus::Other, 0.5)] {
            let (l, r) = sides(bus, 0.0, volumes);
            assert!((l - 0.25 * part).abs() < 1e-3 && (r - l).abs() < 1e-6, "{bus:?} {l}");
        }
    }

    #[test]
    fn a_stereo_pan_is_a_balance() {
        let (l, r) = sides(Bus::Sfx, 0.5, Volumes::default());
        assert!((l - 0.125).abs() < 1e-3 && (r - 0.25).abs() < 1e-3, "{l} {r}");
    }

    #[test]
    fn mono_voice_reaches_both_sides_and_ends() {
        let mut m = Mixer::new(48000);
        m.play(VoiceId(1), tone(24000, 440.0, 0.1, 0.5), VoiceParams::default());
        let mut out = vec![0.0; 2 * 4800];
        m.render(&mut out);
        let peak_l = out.iter().step_by(2).fold(0.0f32, |a, &b| a.max(b.abs()));
        assert!((peak_l - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 0.02, "{peak_l}");
        assert_eq!(
            out[0..200].iter().step_by(2).zip(out[1..200].iter().step_by(2)).filter(|(a, b)| a != b).count(),
            0
        );
        let mut more = vec![0.0; 2 * 4800];
        m.render(&mut more);
        assert!(!m.is_playing(VoiceId(1)));
    }

    #[test]
    fn limiter_keeps_the_output_in_range() {
        let mut m = Mixer::new(48000);
        for i in 0..8 {
            m.play(
                VoiceId(i),
                tone(48000, 200.0, 0.2, 0.9),
                VoiceParams { pan: 0.0, ..VoiceParams::default() },
            );
        }
        let mut out = vec![0.0; 2 * 9600];
        m.render(&mut out);
        assert!(
            out.iter().all(|s| s.abs() <= 0.981),
            "max {}",
            out.iter().fold(0.0f32, |a, &b| a.max(b.abs()))
        );
        assert!(m.last_peak > 1.0);
    }

    /// The largest second difference: a click's size.
    fn step(out: &[f32]) -> f32 {
        let l: Vec<f32> = out.iter().step_by(2).copied().collect();
        l.windows(3).map(|w| (w[0] - 2.0 * w[1] + w[2]).abs()).fold(0.0, f32::max)
    }

    /// Too loud a tone comes out lower and still a tone: no tops cut off.
    #[test]
    fn the_limiter_keeps_the_waves_shape() {
        let mut m = Mixer::new(48000);
        for i in 0..2 {
            let params = VoiceParams { pan: -1.0, ..VoiceParams::default() };
            m.play(VoiceId(i), tone(48000, 200.0, 0.5, 0.9), params);
        }
        let mut out = vec![0.0; 2 * 23000];
        m.render(&mut out);
        let clean = (std::f32::consts::TAU * 200.0 / 48000.0).powi(2) * 0.98;
        // (The tone's own start is no distortion.)
        let worst = step(&out[2 * (Limiter::AHEAD + 3)..]);
        assert!(worst < clean * 1.6, "{worst} against {clean}");
        assert!(out.iter().all(|s| s.abs() <= 0.981));
    }

    /// Volumes set in steps, a pause and a stop in the middle of a wave do not click.
    #[test]
    fn volume_steps_and_stops_do_not_click() {
        let mut m = Mixer::new(48000);
        let mut params = VoiceParams { pan: -1.0, ..VoiceParams::default() };
        m.play(VoiceId(1), tone(48000, 100.0, 2.0, 0.8), params);
        let mut all = Vec::new();
        let mut run = |m: &mut Mixer, frames: usize| {
            let mut out = vec![0.0; 2 * frames];
            m.render(&mut out);
            all.extend(out);
        };
        run(&mut m, 1000);
        for gain in [0.2, 0.9, 0.5] {
            params.gain = gain;
            m.set_params(VoiceId(1), params);
            run(&mut m, 1000);
        }
        params.paused = true;
        m.set_params(VoiceId(1), params);
        run(&mut m, 1000);
        params.paused = false;
        m.set_params(VoiceId(1), params);
        run(&mut m, 1037);
        m.stop(VoiceId(1));
        assert!(!m.is_playing(VoiceId(1)));
        run(&mut m, 1000);
        run(&mut m, 10);
        assert!(m.voices.is_empty());
        // (The tone's own start is no click of ours.)
        let worst = step(&all[2 * (Limiter::AHEAD + 3)..]);
        assert!(worst < 0.006, "{worst}");
    }

    /// A whole-waveform loop of whole periods goes round without a step.
    #[test]
    fn a_loop_goes_round_without_a_click() {
        let mut m = Mixer::new(48000);
        let frames = 4410;
        let wave = |i: f32| 0.5 * (std::f32::consts::TAU * i / 441.0 + 1.0).sin();
        let pcm: Vec<i16> = (0..frames).map(|i| (wave(i as f32) * 32767.0) as i16).collect();
        let s = Sound::from_i16(&pcm, 1, 44100, Some((0, frames - 1)));
        m.play(VoiceId(1), s, VoiceParams { looping: true, pan: -1.0, ..VoiceParams::default() });
        let mut out = vec![0.0f32; 2 * 48000];
        m.render(&mut out);
        let late = Limiter::AHEAD;
        let worst =
            (200..48000 - late).map(|k| (out[2 * (k + late)] - wave(k as f32 * 44100.0 / 48000.0)).abs());
        assert!(worst.fold(0.0f32, f32::max) < 0.005);
    }

    /// A sound whose pitch goes up while it plays is not left with a kernel that lets what the output cannot hold through.
    #[test]
    fn a_rising_pitch_does_not_alias() {
        let mut m = Mixer::new(48000);
        // 15 kHz played twice as fast would be 30 kHz: more than the output has, so nothing is left of it.
        let mut params = VoiceParams { pan: -1.0, ..VoiceParams::default() };
        m.play(VoiceId(1), tone(48000, 15_000.0, 1.0, 0.8), params);
        let mut out = vec![0.0; 2 * 4800];
        m.render(&mut out);
        let loud = |o: &[f32]| o.iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        assert!(loud(&out[4800..]) > 0.7);
        params.pitch = 2.0;
        m.set_params(VoiceId(1), params);
        m.render(&mut out);
        assert!(loud(&out[4800..]) < 0.01, "{}", loud(&out[4800..]));
    }

    /// The master volume's steps do not click.
    #[test]
    fn the_master_volume_glides() {
        let mut m = Mixer::new(48000);
        m.play(VoiceId(1), tone(48000, 100.0, 2.0, 0.8), VoiceParams { pan: -1.0, ..VoiceParams::default() });
        let mut all = Vec::new();
        for master in [1.0, 0.3, 0.9, 0.0, 0.6] {
            m.volumes.master = master;
            let mut out = vec![0.0; 2 * 3000];
            m.render(&mut out);
            all.extend(out);
        }
        assert!(step(&all[2 * (Limiter::AHEAD + 3)..]) < 0.008, "{}", step(&all[2 * (Limiter::AHEAD + 3)..]));
    }

    #[test]
    fn looping_voice_keeps_playing_and_stop_removes_it() {
        let mut m = Mixer::new(48000);
        let mut s = tone(48000, 100.0, 0.05, 0.3);
        s.looping = Some((0, s.frames() as u32 - 1));
        m.play(VoiceId(7), s, VoiceParams { looping: true, ..VoiceParams::default() });
        let mut out = vec![0.0; 2 * 48000];
        m.render(&mut out);
        assert!(m.is_playing(VoiceId(7)));
        assert!(out[2 * 47000..].iter().any(|s| s.abs() > 0.1));
        m.stop(VoiceId(7));
        assert_eq!(m.voice_count(), 0);
    }

    #[test]
    fn streams_play_what_is_fed_and_end() {
        let mut m = Mixer::new(48000);
        let shared: SharedStream = Default::default();
        m.play_stream(VoiceId(3), shared.clone(), 2, 48000, 1.0);
        let mut out = vec![0.0; 2 * 480];
        m.render(&mut out);
        assert!(out.iter().all(|s| *s == 0.0), "no data yet: silence");
        {
            let mut s = shared.lock().unwrap();
            s.samples.extend(std::iter::repeat_n([0.5f32, -0.25], 4800).flatten());
            s.finished = true;
        }
        m.render(&mut out);
        let at = 2 * (Limiter::AHEAD + 100);
        assert!((out[at] - 0.5).abs() < 0.01 && (out[at + 1] + 0.25).abs() < 0.01);
        for _ in 0..12 {
            m.render(&mut out);
        }
        assert!(shared.lock().unwrap().played_frames >= 4800 - 40);
        assert_eq!(m.voice_count(), 0);
    }

    #[test]
    fn pan_is_constant_power() {
        let mut m = Mixer::new(48000);
        m.play(
            VoiceId(1),
            tone(48000, 300.0, 0.05, 0.5),
            VoiceParams { pan: -1.0, ..VoiceParams::default() },
        );
        let mut out = vec![0.0; 2 * 1200];
        m.render(&mut out);
        let right = out.iter().skip(1).step_by(2).fold(0.0f32, |a, &b| a.max(b.abs()));
        assert!(right < 1e-6);
    }

    /// On six channels: the voices come from the centre and nothing else does; without surround only the front plays.
    #[test]
    fn surround_puts_voices_in_the_centre() {
        let heard = |output, bus| {
            let mut m = Mixer::with_channels(48000, CHANNELS);
            m.volumes.output = output;
            m.play(VoiceId(1), tone(48000, 200.0, 0.5, 0.5), VoiceParams { bus, ..VoiceParams::default() });
            let mut out = vec![0.0; CHANNELS * 9600];
            m.render(&mut out);
            let mut most = Frame::default();
            for f in out.chunks_exact(CHANNELS) {
                (0..CHANNELS).for_each(|c| most[c] = most[c].max(f[c].abs()));
            }
            most.map(|v| v > 0.05)
        };
        assert_eq!(heard(Output::Surround, Bus::Voice), [false, false, true, false, false, false]);
        assert_eq!(heard(Output::Surround, Bus::Sfx), [true, true, false, false, true, true]);
        assert_eq!(heard(Output::Stereo, Bus::Voice), [true, true, false, false, false, false]);
    }
}
