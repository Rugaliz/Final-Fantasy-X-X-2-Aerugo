//! The remaster's sound-effect layer (FmodSfx.cpp, SfxEvent.cpp and SfxBank.cpp, the object at the sound layer's +0x14):
//! sequences. A sequence is a sound number; a sound-effect project (`Sound_PC/SFX/<lang>/NNNN.fev`) has tables of the
//! ones in it: `NNNN_common.txt` gives a sequence one event of the group `nonloop`, `NNNN_loop.txt` several of the group
//! `loop`, started together. Only the projects the game asked for are searched (sound command 0x30: the number the
//! sound's record in the event's, the monster's or the effect's data carries): the ones asked for, then the ones kept
//! for the whole game (0, 1, 2005), each by number. Project 9999 holds the battle's streams alone.
//!
//! Each start makes an instance (an SfxEvent) kept by sequence until none of its events plays. An event is the waveform
//! of its name in the project's bank, played through the mixer.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use aerugo_audio::{AudioOutput, Bus, Sound, VoiceId, VoiceParams};
use aerugo_formats::fev;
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
    pan_fade: Option<Fade>,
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

    fn params(&self, sound: &Sound, paused: bool) -> VoiceParams {
        VoiceParams {
            gain: self.volume,
            pan: self.pan,
            looping: sound.looping.is_some(),
            paused,
            bus: Bus::Sfx,
            ..VoiceParams::default()
        }
    }

    fn apply(&self, audio: Option<&AudioOutput>, paused: bool) {
        let Some(a) = audio else { return };
        for e in self.events.iter().filter(|e| e.playing) {
            if let Some(v) = e.voice {
                a.set_params(v, self.params(&e.sound, paused));
            }
        }
    }

    /// 70f310: every event starts; the volume (0–127) and the pan (0–127, 63.5 the middle).
    fn start(&mut self, audio: Option<&AudioOutput>, volume: i32, pan: i32) {
        self.delay = 0.0;
        self.delayed = (0, 0);
        self.volume_fade = None;
        self.pan_fade = None;
        self.volume = (volume as f32 / 127.0).clamp(0.0, 1.0);
        self.pan = (pan as f32 / 127.0 + pan as f32 / 127.0 - 1.0).clamp(-1.0, 1.0);
        for i in 0..self.events.len() {
            let params = self.params(&self.events[i].sound, false);
            let e = &mut self.events[i];
            e.playing = true;
            e.left = e.sound.looping.is_none().then(|| e.sound.frames() as f32 / e.sound.rate as f32);
            e.voice = audio.map(|a| a.play(e.sound.clone(), params));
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
        self.pan_fade = None;
    }

    /// 70eac0: the events start in frames (30 a second; they count as playing until then).
    fn delay_start(&mut self, audio: Option<&AudioOutput>, frames: i32, volume: i32, pan: i32) {
        if frames == 0 {
            self.start(audio, volume, pan);
            return;
        }
        self.delayed = (volume, pan);
        self.delay = frames as f32 / 30.0;
        for e in &mut self.events {
            e.playing = true;
            e.left = None;
        }
    }

    /// 70f210 / 70f000: a move to a target (0–1) over frames (30 a second) from the first event's volume (0 when it does
    /// not play); a pan's starts there too.
    fn fade(&self, target: i32, frames: i32) -> Fade {
        let target = (target as f32 / 127.0).clamp(0.0, 1.0);
        let value = if self.events.first().is_some_and(|e| e.playing) { self.volume } else { 0.0 };
        let left = frames as f32 / 30.0;
        Fade { target, value, left, rate: (target - value) / left }
    }

    fn set_volume(&mut self, audio: Option<&AudioOutput>, v: i32) {
        self.volume = (v as f32 / 127.0).clamp(0.0, 1.0);
        self.apply(audio, false);
    }

    /// 70ef80.
    fn set_pan(&mut self, audio: Option<&AudioOutput>, p: i32) {
        self.pan = (p as f32 / 127.0 + p as f32 / 127.0 - 1.0).clamp(-1.0, 1.0);
        self.apply(audio, false);
    }

    /// 70f5c0: the delayed start, the events' ends and the volume's and the pan's moves, `dt` seconds on.
    fn update(&mut self, audio: Option<&AudioOutput>, dt: f32) {
        if self.delay > 0.0 {
            self.delay -= dt;
            if self.delay <= 0.0 {
                let (v, p) = self.delayed;
                self.start(audio, v, p);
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
        let step = |fade: &mut Option<Fade>| {
            let f = fade.as_mut()?;
            f.left -= dt;
            f.value = if f.left <= 0.0 { f.target } else { f.value + f.rate * dt };
            let value = f.value;
            if f.left <= 0.0 {
                *fade = None;
            }
            Some(value)
        };
        let (volume, pan) = (step(&mut self.volume_fade), step(&mut self.pan_fade));
        if let Some(v) = volume {
            self.volume = v;
        }
        if let Some(p) = pan {
            self.pan = p;
        }
        if volume.is_some() || pan.is_some() {
            self.apply(audio, false);
        }
    }
}

/// A sound-effect project (SfxBank): its sequences' events (the waveform's name, whether it loops).
#[derive(Debug)]
struct Project {
    bank: String,
    sequences: HashMap<i32, Vec<(String, bool)>>,
}

impl Project {
    fn load(vfs: &Vfs, japanese: bool, number: i32) -> Option<Project> {
        let language = if japanese { "jp" } else { "us" };
        let path = format!("ffx_data/gamedata/ps3data/sound_pc/sfx/{language}/{number:04}");
        let events = vfs.read(&format!("{path}.fev")).ok()?;
        let events = match fev::simple_events(&events) {
            Ok(e) => e,
            Err(e) => {
                log::error!("GAP: sound-effect project {number:04}: {e}");
                return None;
            }
        };
        let group = |name: &str| -> Vec<(String, bool)> {
            let events = events.iter().filter(|e| e.group == name);
            events.map(|e| (e.name.clone(), e.looping)).collect()
        };
        let (common, loops) = (group("nonloop"), group("loop"));
        // (Looked for in the common table first.)
        let mut sequences = HashMap::new();
        for (sequence, i) in fev::common_table(&vfs.read(&format!("{path}_common.txt")).unwrap_or_default()) {
            let Some(e) = common.get(i as usize) else { continue };
            sequences.entry(sequence).or_insert_with(|| vec![e.clone()]);
        }
        for (sequence, list) in fev::loop_table(&vfs.read(&format!("{path}_loop.txt")).unwrap_or_default()) {
            let list = list.iter().filter_map(|&i| loops.get(i as usize).cloned()).collect();
            sequences.entry(sequence).or_insert(list);
        }
        Some(Project { bank: format!("{}00.fsb", fev::bank_prefix(&format!("{path}.fev"))), sequences })
    }
}

/// The project of the battle's streams.
const STREAMS: i32 = 9999;

/// The sound-effect layer.
#[derive(Debug)]
pub struct SfxLayer {
    japanese: bool,
    /// +0x34: the projects loaded for the event, the battle or an effect; +4: the kept ones; +0xc4: the battle's
    /// streams.
    loaded: BTreeMap<i32, Arc<Project>>,
    kept: BTreeMap<i32, Arc<Project>>,
    streams: Option<Arc<Project>>,
    /// +0: paused.
    paused: bool,
    banks: HashMap<String, Option<Bank>>,
    /// The waveforms decoded so far, by bank and name.
    waves: HashMap<(String, String), Sound>,
    /// +100: the sequences' instances.
    instances: BTreeMap<i32, Vec<Instance>>,
    /// +200: the battle's stream (an event of its own, out of project 9999).
    stream: Option<Instance>,
    gaps: Vec<u32>,
}

impl SfxLayer {
    pub fn new(japanese: bool) -> SfxLayer {
        log::error!(
            "GAP: the sound-effect layer does not limit an event to its max playbacks (the FEV event's +0x14: 5, 1, 30 \
             for sequence 114): what FMOD does past it (the +0x10 mode word 0x80 / 0x100 / 0x200) is fmod_event.dll's, \
             not traced"
        );
        SfxLayer {
            japanese,
            loaded: BTreeMap::new(),
            kept: BTreeMap::new(),
            streams: None,
            paused: false,
            banks: HashMap::new(),
            waves: HashMap::new(),
            instances: BTreeMap::new(),
            stream: None,
            gaps: Vec::new(),
        }
    }

    /// 70cf10: a project is loaded, unless it is.
    fn load(&mut self, vfs: &Vfs, number: i32, kept: bool) {
        if self.kept.contains_key(&number) || self.loaded.contains_key(&number) {
            return;
        }
        match Project::load(vfs, self.japanese, number) {
            Some(p) => {
                log::debug!("sound effects: project {number:04} loaded ({} sequences)", p.sequences.len());
                let map = if kept { &mut self.kept } else { &mut self.loaded };
                map.insert(number, Arc::new(p));
            }
            // (The original logs the same: the game asks for 0001, which it does not have.)
            None => log::info!("sound effects: there is no project {number:04}"),
        }
    }

    /// 70c8f0: an instance of a sequence out of the projects loaded.
    fn create(&mut self, vfs: &Vfs, sequence: i32) -> Option<Instance> {
        let project = self
            .loaded
            .values()
            .chain(self.kept.values())
            .find(|p| p.sequences.contains_key(&sequence))?
            .clone();
        self.instance(vfs, &project, sequence)
    }

    fn instance(&mut self, vfs: &Vfs, project: &Project, sequence: i32) -> Option<Instance> {
        let mut events = Vec::new();
        for (name, looping) in project.sequences.get(&sequence)? {
            let key = (project.bank.clone(), name.clone());
            if !self.waves.contains_key(&key) {
                let bank = self
                    .banks
                    .entry(project.bank.clone())
                    .or_insert_with(|| load_bank(vfs, &project.bank))
                    .as_ref()?;
                let s = bank.samples.iter().find(|s| &s.name == name)?;
                let data = vfs.read_range(&project.bank, s.data.start as u64, s.data.len() as u64).ok()?;
                let pcm = bank.decode_data(s, &data).ok()?;
                self.waves.insert(key.clone(), Sound::from_i16(&pcm, s.channels, s.rate, s.looping));
            }
            let mut sound = self.waves.get(&key)?.clone();
            // The event loops (over its waveform's loop points, else over all of it) or plays once.
            let all = (0, (sound.frames() as u32).saturating_sub(1));
            sound.looping = looping.then(|| sound.looping.unwrap_or(all));
            events.push(Event { sound, voice: None, playing: false, left: None });
        }
        Some(Instance {
            events,
            delay: 0.0,
            delayed: (0, 0),
            volume_fade: None,
            pan_fade: None,
            volume: 1.0,
            pan: 0.0,
        })
    }

    /// 70c7d0: the sequence may start: no instance of it that loops plays (sequence 1 always may).
    fn may_start(&self, sequence: i32) -> bool {
        sequence == 1 || !self.instances.get(&sequence).is_some_and(|l| l.iter().any(Instance::loops))
    }

    /// The instances of a sequence.
    fn of(&mut self, sequence: i32) -> impl Iterator<Item = &mut Instance> {
        self.instances.get_mut(&sequence).into_iter().flatten()
    }

    /// Take the sound-effect commands out of the sound queue and run them (the queue's other commands stay). `keep`
    /// is the list of sequences command 0x37 leaves alone.
    pub fn run(&mut self, vfs: &Vfs, audio: Option<&AudioOutput>, keep: &[i32], cmds: &mut Vec<SoundCmd>) {
        let mut rest = Vec::with_capacity(cmds.len());
        for c in cmds.drain(..) {
            let [sequence, a, b, d] = c.args;
            match c.id {
                0x30 => self.load(vfs, sequence, a != 0),
                // 70dd10 and 70dbb0: let go (what plays plays on).
                0x31 => {
                    self.loaded.clear();
                    let kept: Vec<&String> = self.kept.values().map(|p| &p.bank).collect();
                    self.waves.retain(|(bank, _), _| kept.contains(&bank));
                }
                0x32 => {
                    let found = self.loaded.iter().find(|(_, p)| p.sequences.contains_key(&sequence));
                    if let Some(number) = found.map(|(&n, _)| n) {
                        self.loaded.remove(&number);
                    }
                }
                // 70d890 start, 70ccd0 start even when paused, 70cc30 start after a delay.
                0x33..=0x35 => {
                    if (self.paused && c.id != 0x34) || !self.may_start(sequence) {
                        continue;
                    }
                    match self.create(vfs, sequence) {
                        Some(mut i) => {
                            log::debug!(
                                "sound effect: sequence {sequence} starts ({} events)",
                                i.events.len()
                            );
                            i.delay_start(audio, if c.id == 0x35 { d } else { 0 }, a, b);
                            self.instances.entry(sequence).or_default().push(i);
                        }
                        None => log::error!(
                            "sound effect: sequence {sequence} is in no loaded project ({:?}; the original logs \
                             the same)",
                            self.loaded.keys().collect::<Vec<_>>()
                        ),
                    }
                }
                // 70d8f0: stop.
                0x36 => self.of(sequence).for_each(|i| i.stop(audio)),
                // 70d930: every sequence past 0x7f stops but the kept ones.
                0x37 => {
                    for (s, list) in &mut self.instances {
                        if *s > 0x7f && !keep.contains(s) {
                            list.iter_mut().for_each(|i| i.stop(audio));
                        }
                    }
                }
                // 70db90.
                0x38 if sequence >= 0x80 => self.of(sequence).for_each(|i| i.stop(audio)),
                0x38 => {}
                // 70d9e0: everything that does not loop stops, and the stream.
                0x39 => {
                    for i in self.instances.values_mut().flatten().filter(|i| !i.loops()) {
                        i.stop(audio);
                    }
                    if let Some(i) = &mut self.stream {
                        i.stop(audio);
                    }
                }
                // 70d0c0: paused, or on again.
                0x3a => {
                    self.paused = sequence != 0;
                    for i in self.instances.values().flatten().chain(&self.stream) {
                        i.apply(audio, self.paused);
                    }
                }
                // 70d6e0 → 70f1a0: the volume at once; 70d730 → 70f210: over frames.
                0x3b => self.of(sequence).for_each(|i| i.set_volume(audio, a)),
                0x3c => self.of(sequence).for_each(|i| match b {
                    0 => i.set_volume(audio, a),
                    _ => i.volume_fade = Some(i.fade(a, b)),
                }),
                // 70d640 → 70ef80: the pan at once; 70d690 → 70f000: over frames.
                0x3d => self.of(sequence).for_each(|i| i.set_pan(audio, a)),
                0x3e => self.of(sequence).for_each(|i| match b {
                    0 => i.set_pan(audio, a),
                    _ => i.pan_fade = Some(i.fade(a, b)),
                }),
                // 70d190: the battle's stream: the one before stops.
                0x40 => {
                    if self.paused {
                        continue;
                    }
                    if let Some(mut i) = self.stream.take() {
                        i.stop(audio);
                    }
                    if self.streams.is_none() {
                        self.streams = Project::load(vfs, self.japanese, STREAMS).map(Arc::new);
                    }
                    match self.streams.clone().and_then(|p| self.instance(vfs, &p, sequence)) {
                        Some(mut i) => {
                            log::debug!("sound effect: battle stream {sequence} starts");
                            i.start(audio, a, b);
                            self.stream = Some(i);
                        }
                        None => log::error!(
                            "GAP: sound effect: there is no battle stream {sequence} (the original logs the same)"
                        ),
                    }
                }
                0x3f => {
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

    /// The layer's update (70dec0), `dt` seconds on: the instances that ended go; the others update (unless paused).
    pub fn tick(&mut self, audio: Option<&AudioOutput>, dt: f32) {
        for list in self.instances.values_mut() {
            list.retain(Instance::is_playing);
            if !self.paused {
                list.iter_mut().for_each(|i| i.update(audio, dt));
            }
        }
        self.instances.retain(|_, l| !l.is_empty());
        if let Some(i) = &mut self.stream {
            if !i.is_playing() {
                self.stream = None;
            } else if !self.paused {
                i.update(audio, dt);
            }
        }
    }

    /// +0: paused (sound command 0x41 reads it).
    pub fn paused(&self) -> bool {
        self.paused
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
