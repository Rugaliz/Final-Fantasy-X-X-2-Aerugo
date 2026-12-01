//! The remaster's sound-effect layer (FmodSfx.cpp and SfxEvent.cpp, the object at the sound layer's +0x14):
//! sequences. A sequence is a sound number; its events are the events named after it in one of the sound-effect
//! projects (`Sound_PC/SFX/<lang>/NNNN.fev`): `N` alone, or `N_0`, `N_1`, … started together. Each start makes
//! an instance (an SfxEvent) kept by sequence until none of its events plays.
//!
//! An event is the waveform of its name in the project's bank, played through the mixer.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use aerugo_audio::{AudioOutput, Sound, VoiceId, VoiceParams};
use aerugo_formats::fev::{Project, bank_prefix};
use aerugo_formats::fsb::Bank;
use aerugo_sim::field::sound::SoundCmd;
use aerugo_vfs::Vfs;

/// One event of an instance: its waveform, the mixer voice, whether it plays (cleared by its end) and, for a
/// waveform that ends by itself, the seconds it has left.
#[derive(Debug)]
struct Event {
    sound: Sound,
    voice: Option<VoiceId>,
    playing: bool,
    left: Option<f32>,
}

/// A value moving to a target (SfxEvent +0x18 / +0x1c: target, value, seconds left, rate a second).
#[derive(Debug, Clone, Copy)]
struct Fade {
    target: f32,
    value: f32,
    left: f32,
    rate: f32,
}

/// A started sequence (an SfxEvent).
#[derive(Debug)]
struct Instance {
    events: Vec<Event>,
    /// +0xc: seconds until a delayed start, with its volume and pan (+0x10, +0x14).
    delay: f32,
    delayed: (i32, i32),
    volume_fade: Option<Fade>,
    /// +0x20: its volume; the pan its channels were last given.
    volume: f32,
    pan: f32,
}

impl Instance {
    /// 70ed30: one of its events plays.
    fn is_playing(&self) -> bool {
        self.events.iter().any(|e| e.playing)
    }

    /// 70ec40: its first event plays and loops.
    fn loops(&self) -> bool {
        self.events.first().is_some_and(|e| e.playing && e.sound.looping.is_some())
    }

    fn apply(&self, audio: Option<&AudioOutput>, master: f32) {
        let Some(a) = audio else { return };
        for e in self.events.iter().filter(|e| e.playing) {
            if let Some(v) = e.voice {
                a.set_params(
                    v,
                    VoiceParams {
                        gain: self.volume * master,
                        pan: self.pan,
                        looping: e.sound.looping.is_some(),
                        ..VoiceParams::default()
                    },
                );
            }
        }
    }

    /// 70f310: every event starts; the volume (0–127) and the pan (0–127, 63.5 the middle).
    fn start(&mut self, audio: Option<&AudioOutput>, master: f32, volume: i32, pan: i32) {
        self.delay = 0.0;
        self.delayed = (0, 0);
        self.volume_fade = None;
        self.volume = (volume as f32 / 127.0).clamp(0.0, 1.0);
        self.pan = (pan as f32 / 127.0 + pan as f32 / 127.0 - 1.0).clamp(-1.0, 1.0);
        for e in &mut self.events {
            e.playing = true;
            e.left = e.sound.looping.is_none().then(|| e.sound.frames() as f32 / e.sound.rate as f32);
            e.voice = audio.map(|a| {
                a.play(
                    e.sound.clone(),
                    VoiceParams {
                        gain: self.volume * master,
                        pan: self.pan,
                        looping: e.sound.looping.is_some(),
                        ..VoiceParams::default()
                    },
                )
            });
        }
    }

    /// 70f490: every event stops.
    fn stop(&mut self, audio: Option<&AudioOutput>) {
        for e in &mut self.events {
            if let (Some(a), Some(v)) = (audio, e.voice.take()) {
                a.stop(v);
            }
            e.playing = false;
        }
        self.delay = 0.0;
        self.delayed = (0, 0);
        self.volume_fade = None;
    }

    /// 70f5c0: the delayed start, the events' ends and the volume's move, `dt` seconds on.
    fn update(&mut self, audio: Option<&AudioOutput>, master: f32, dt: f32) {
        if self.delay > 0.0 {
            self.delay -= dt;
            if self.delay <= 0.0 {
                let (v, p) = self.delayed;
                self.start(audio, master, v, p);
            }
        }
        for e in &mut self.events {
            if e.playing
                && let Some(left) = &mut e.left
            {
                *left -= dt;
                if *left <= 0.0 {
                    e.playing = false;
                    e.voice = None;
                }
            }
        }
        if let Some(f) = &mut self.volume_fade {
            f.left -= dt;
            f.value += f.rate * dt;
            if f.left <= 0.0 {
                f.value = f.target;
            }
            self.volume = f.value;
            if f.left <= 0.0 {
                self.volume_fade = None;
            }
            self.apply(audio, master);
        }
    }
}

type Index = HashMap<i32, (String, Vec<String>)>;

/// The sound-effect layer.
#[derive(Debug)]
pub struct SfxLayer {
    /// Every project's sequences (the sequence, its bank's path and its events' names), read by a worker thread
    /// from the layer's start.
    index: Option<Index>,
    index_from: Option<Receiver<Index>>,
    banks: HashMap<String, Option<Bank>>,
    /// The waveforms decoded so far, by bank and name.
    waves: HashMap<(String, String), Sound>,
    /// +100: the sequences' instances.
    instances: BTreeMap<i32, Vec<Instance>>,
    /// +200: the battle's stream (an event of its own, out of project 9999).
    stream: Option<Instance>,
    /// +0xd0: the layer's volume.
    master: f32,
    gaps: Vec<u32>,
}

impl SfxLayer {
    pub fn new(vfs: &Arc<Vfs>, japanese: bool) -> SfxLayer {
        log::error!(
            "GAP: the sound-effect layer counts every project as loaded (its loads and unloads, sound commands \
             0x30–0x32, are not ported; a sequence in both 0000 and 9999 comes from 9999), loops an event \
             when its waveform has loop points (the projects' loop and nonloop groups are not read), moves a \
             pan at once (its move over frames is not ported) and keeps its volume (+0xd0) at 1"
        );
        let (tx, rx) = std::sync::mpsc::channel();
        let thread_vfs = vfs.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read_index(&thread_vfs, japanese));
        });
        SfxLayer {
            index: None,
            index_from: Some(rx),
            banks: HashMap::new(),
            waves: HashMap::new(),
            instances: BTreeMap::new(),
            stream: None,
            master: 1.0,
            gaps: Vec::new(),
        }
    }

    /// Every project's sequences (waiting for the worker thread if it is still reading them).
    fn index(&mut self) -> &Index {
        if self.index.is_none() {
            self.index = Some(self.index_from.take().and_then(|rx| rx.recv().ok()).unwrap_or_default());
        }
        self.index.as_ref().expect("set above")
    }

    /// 70c8f0: an instance of a sequence: its events out of the projects.
    fn create(&mut self, vfs: &Vfs, sequence: i32) -> Option<Instance> {
        let (path, names) = self.index().get(&sequence)?.clone();
        let mut events = Vec::new();
        for name in &names {
            let key = (path.clone(), name.clone());
            if !self.waves.contains_key(&key) {
                let bank =
                    self.banks.entry(path.clone()).or_insert_with(|| load_bank(vfs, &path)).as_ref()?;
                let s = bank.samples.iter().find(|s| &s.name == name)?;
                let data = vfs.read_range(&path, s.data.start as u64, s.data.len() as u64).ok()?;
                let pcm = bank.decode_data(s, &data).ok()?;
                self.waves.insert(key.clone(), Sound::from_i16(&pcm, s.channels, s.rate, s.looping));
            }
            let sound = self.waves.get(&key)?.clone();
            events.push(Event { sound, voice: None, playing: false, left: None });
        }
        Some(Instance { events, delay: 0.0, delayed: (0, 0), volume_fade: None, volume: 1.0, pan: 0.0 })
    }

    /// Take the sound-effect commands out of the sound queue and run them (the queue's other commands stay).
    pub fn run(&mut self, vfs: &Vfs, audio: Option<&AudioOutput>, cmds: &mut Vec<SoundCmd>) {
        let mut rest = Vec::with_capacity(cmds.len());
        let master = self.master;
        for c in cmds.drain(..) {
            let [sequence, a, b, _] = c.args;
            match c.id {
                // 70d890: start, unless the sequence has a looping instance playing (70c7d0; not sequence 1).
                0x33 => {
                    let held = sequence != 1
                        && self.instances.get(&sequence).is_some_and(|l| l.iter().any(Instance::loops));
                    if held {
                        continue;
                    }
                    match self.create(vfs, sequence) {
                        Some(mut i) => {
                            log::debug!(
                                "sound effect: sequence {sequence} starts ({} events)",
                                i.events.len()
                            );
                            i.start(audio, master, a, b);
                            self.instances.entry(sequence).or_default().push(i);
                        }
                        None => log::error!(
                            "GAP: sound effect: sequence {sequence} is in no project (the original logs \
                             the same)"
                        ),
                    }
                }
                // 70d8f0: stop.
                0x36 => {
                    for i in self.instances.get_mut(&sequence).into_iter().flatten() {
                        i.stop(audio);
                    }
                }
                // 70d6e0 → 70f1a0: the volume at once.
                0x3b => {
                    for i in self.instances.get_mut(&sequence).into_iter().flatten() {
                        i.volume = (a as f32 / 127.0).clamp(0.0, 1.0);
                        i.apply(audio, master);
                    }
                }
                // 70d730 → 70f210: the volume over frames (30 a second), from where it is.
                0x3c => {
                    for i in self.instances.get_mut(&sequence).into_iter().flatten() {
                        if b == 0 {
                            i.volume = (a as f32 / 127.0).clamp(0.0, 1.0);
                            i.apply(audio, master);
                        } else {
                            let target = (a as f32 / 127.0).clamp(0.0, 1.0);
                            let from =
                                if i.events.first().is_some_and(|e| e.playing) { i.volume } else { 0.0 };
                            let seconds = b as f32 / 30.0;
                            i.volume_fade = Some(Fade {
                                target,
                                value: from,
                                left: seconds,
                                rate: (target - from) / seconds,
                            });
                        }
                    }
                }
                // 70d640 → 70ef80 (and 70d690 → 70f000 over frames: taken at once here).
                0x3d | 0x3e => {
                    for i in self.instances.get_mut(&sequence).into_iter().flatten() {
                        i.pan = (a as f32 / 127.0 + a as f32 / 127.0 - 1.0).clamp(-1.0, 1.0);
                        i.apply(audio, master);
                    }
                }
                // 70d190: the battle's stream: the one before stops.
                0x40 => {
                    if let Some(mut i) = self.stream.take() {
                        i.stop(audio);
                    }
                    match self.create(vfs, sequence) {
                        Some(mut i) => {
                            log::debug!("sound effect: battle stream {sequence} starts");
                            i.start(audio, master, a, b);
                            self.stream = Some(i);
                        }
                        None => log::error!(
                            "GAP: sound effect: battle stream {sequence} is in no project (the original logs \
                             the same)"
                        ),
                    }
                }
                0x30..=0x3f => {
                    if !self.gaps.contains(&c.id) {
                        self.gaps.push(c.id);
                        log::error!("GAP: sound-effect command {:#x} is not ported", c.id);
                    }
                }
                _ => rest.push(c),
            }
        }
        *cmds = rest;
    }

    /// The layer's update (70dec0), `dt` seconds on: the instances that ended go; the others update.
    pub fn tick(&mut self, audio: Option<&AudioOutput>, dt: f32) {
        let master = self.master;
        for list in self.instances.values_mut() {
            list.retain(|i| i.is_playing() || i.delay > 0.0);
            for i in list.iter_mut() {
                i.update(audio, master, dt);
            }
        }
        self.instances.retain(|_, l| !l.is_empty());
        if let Some(i) = &mut self.stream {
            i.update(audio, master, dt);
            if !i.is_playing() {
                self.stream = None;
            }
        }
    }

    /// 70ce90 for every sequence: the ones with an instance playing.
    pub fn playing(&self) -> Vec<i32> {
        self.instances.iter().filter(|(_, l)| l.iter().any(Instance::is_playing)).map(|(&s, _)| s).collect()
    }

    /// Everything stops (the field closes).
    pub fn close(&mut self, audio: Option<&AudioOutput>) {
        for i in self.instances.values_mut().flatten() {
            i.stop(audio);
        }
        self.instances.clear();
        if let Some(mut i) = self.stream.take() {
            i.stop(audio);
        }
    }
}

/// A bank's header (the sample data stays in the archive until a sequence starts).
fn load_bank(vfs: &Vfs, path: &str) -> Option<Bank> {
    let size = vfs.size(path)? as usize;
    let first = vfs.read_range(path, 0, 0x40).ok()?;
    let len = Bank::header_len(&first).ok()?;
    let head = vfs.read_range(path, 0, len as u64).ok()?;
    Bank::parse_header(&head, size).ok()
}

/// Every project's sequences: each project's events by the number their names start with.
fn read_index(vfs: &Vfs, japanese: bool) -> Index {
    let dir = format!("ffx_data/gamedata/ps3data/sound_pc/sfx/{}/", if japanese { "jp" } else { "us" });
    let mut paths: Vec<String> = vfs
        .archives()
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
        .filter(|p| p.starts_with(&dir) && p.ends_with(".fev"))
        .collect();
    // (9999 last: a sequence it shares with another project is taken from it.)
    paths.sort();
    let mut index = Index::new();
    for path in paths {
        let Some(project) = vfs.read(&path).ok().and_then(|d| Project::parse(&d).ok()) else { continue };
        let bank = format!("{}00.fsb", bank_prefix(&path));
        let mut found: HashMap<i32, Vec<String>> = HashMap::new();
        for name in project.events {
            let number = name.split('_').next().unwrap_or("");
            if let Ok(sequence) = number.parse::<i32>() {
                found.entry(sequence).or_default().push(name);
            }
        }
        for (sequence, mut names) in found {
            names.sort();
            index.insert(sequence, (bank.clone(), names));
        }
    }
    log::info!("sound effects: {} sequences in the projects", index.len());
    index
}
