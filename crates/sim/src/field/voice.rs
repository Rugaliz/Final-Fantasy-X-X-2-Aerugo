//! Voices: 00d5 stands a voice by, 00d6 starts it, 00d8 asks whether it plays, 00d9 waits for its end. Each stage
//! first asks the sync list for a frame count; a voice listed for the stage counts those frames instead of
//! following the sound. Otherwise the standby is ready unless a 0203 character read runs, the start is ready at
//! once (the PC build has no sound processor status to wait on), and the voice plays for its sample's length.
//!
//! The voice plays from its start for its sample's length in ticks (rounded up): the remaster's sound thread
//! follows the device clock, which a deterministic run replaces by the sample's own length.

use std::collections::HashMap;

use aerugo_formats::Game;
use aerugo_formats::voice_map::{self, SyncEntry};
use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::{NativeCall, Value};
use aerugo_vfs::Vfs;

use super::FieldState;

const ROOT: &str = "ffx_data/gamedata/ps3data";
const FFX2_ROOT: &str = "ffx-2_data/gamedata/ps3data";

/// A stage's frame count from the sync list, and whether it is counting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Countdown {
    pub frames: i32,
    pub on: bool,
}

impl Countdown {
    fn set(frames: i32) -> Countdown {
        Countdown { frames, on: frames != 0 }
    }
}

/// The voice state the natives keep (the script side's and the sound driver's flags).
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceState {
    /// The voice the last standby named.
    pub voice: i32,
    pub standby: Countdown,
    pub start: Countdown,
    pub status: Countdown,
    pub sync: Countdown,
    /// A standby was sent and no start followed.
    pub standby_pending: bool,
    /// Ticks the started voice still plays.
    pub playing: u32,
    /// The start delay 024e left for the next start (the system's +0x214; −1 none).
    pub start_delay: i32,
    /// Japanese voices (else English).
    pub japanese: bool,
    /// The language's master version (the language type's +0: 0 Japanese, 1 the western versions, 3 Korean /
    /// Chinese; the voice layer's +8, 707080).
    pub master_version: u32,
    /// The game whose voices they are (FFX's when none is said).
    pub game: Option<Game>,
    /// Events 0x189–0x18e put every voice in one project from then on.
    pub single_project: bool,
    sync_list: Option<Vec<SyncEntry>>,
    names: Option<HashMap<u32, String>>,
    projects: Option<Vec<(u32, String)>>,
    lengths: HashMap<(i32, u16), u32>,
}

impl Default for VoiceState {
    fn default() -> Self {
        VoiceState {
            voice: 0,
            standby: Countdown::default(),
            start: Countdown::default(),
            status: Countdown::default(),
            sync: Countdown::default(),
            standby_pending: false,
            playing: 0,
            start_delay: -1,
            japanese: false,
            // (Set from the text's language at each event's load.)
            master_version: 1,
            game: None,
            single_project: false,
            sync_list: None,
            names: None,
            projects: None,
            lengths: HashMap::new(),
        }
    }
}

impl VoiceState {
    fn lang(&self) -> &'static str {
        if self.japanese { "jp" } else { "us" }
    }

    fn root(&self) -> &'static str {
        if self.game == Some(Game::Ffx2) { FFX2_ROOT } else { ROOT }
    }

    /// The sync list's frames for a voice's stage.
    fn sync_frames(&mut self, vfs: Option<&Vfs>, voice: i32, stage: u32) -> i32 {
        if self.sync_list.is_none() {
            let root = self.root();
            let path = format!("{root}/syncdata/syncvoicelist.txt");
            self.sync_list = Some(
                vfs.and_then(|v| v.read(&path).ok())
                    .and_then(|d| voice_map::parse_sync(&d))
                    .unwrap_or_default(),
            );
        }
        voice_map::sync_frames(self.sync_list.as_deref().unwrap_or(&[]), voice as u32, stage)
    }

    /// Where a voice's waveform is in `event` (the voice layer's read, 70add0): its name from the id map; the
    /// event's project in the voice's slot (its name's first two digits; slot 0 in event 0x10e and once events
    /// 0x189–0x18e came), or the battle project for the battle voices; the project's bank and the name.
    pub fn locate(&mut self, vfs: &Vfs, event: u16, voice: i32) -> Option<(String, String)> {
        let (lang, root) = (self.lang(), self.root());
        if self.names.is_none() {
            let d = vfs.read(&format!("{root}/sound_pc/voice/voiceidmapper.txt")).ok();
            self.names =
                Some(d.and_then(|d| voice_map::parse_ml(&d)).unwrap_or_default().into_iter().collect());
        }
        if self.projects.is_none() {
            let d = vfs.read(&format!("{root}/sound_pc/voice/{lang}/voicefevmapper.txt")).ok();
            self.projects = Some(d.and_then(|d| voice_map::parse_ml(&d)).unwrap_or_default());
        }
        if self.game == Some(Game::Ffx2) {
            return self.locate_ffx2(event, voice as u32);
        }
        if (0x189..=0x18e).contains(&event) {
            self.single_project = true;
        }
        let name = self.names.as_ref()?.get(&(voice as u32))?.clone();
        let id = voice as u32;
        let battle =
            id >= 0x3300_0001 || matches!(id, 0x0834_1504 | 0x0c54_5504 | 0x2874_5504 | 0x2874_6504 | 0x504);
        let project = if battle {
            format!("ffx_{lang}_voice_btl")
        } else {
            let single = self.single_project || event == 0x10e;
            let slot = if single { 0 } else { voice_map::voice_slot(&name)? };
            self.projects
                .as_ref()?
                .iter()
                .find(|(e, p)| {
                    u32::from(event) == *e && (single || voice_map::project_slot(p) == Some(slot))
                })?
                .1
                .clone()
        };
        let fev = format!("{ROOT}/sound_pc/voice/{lang}/{project}.fev");
        Some((format!("{}00.fsb", aerugo_formats::fev::bank_prefix(&fev)), name))
    }

    /// The same in FFX-2: a chapter's voices are in two projects, the later scenes' in the second; two events have one
    /// of their own.
    fn locate_ffx2(&self, event: u16, voice: u32) -> Option<(String, String)> {
        /// The first scene of each chapter's second project.
        const SECOND_HALF: [i32; 10] = [10, 50, 32, 28, 12, 35, 35, 2, 26, 1];
        let lang = self.lang();
        let name = self.names.as_ref()?.get(&voice)?.clone();
        let project = if voice > 0x1d52_0000 {
            format!("ffx2_{lang}_voice_btl")
        } else {
            let single = event == 0x153 || event == 0x58 && !self.japanese;
            let n = name.as_bytes();
            let chapter = voice_map::slot(*n.first()?, *n.get(1)?);
            let scene = voice_map::slot(*n.get(2)?, *n.get(3)?);
            let second =
                usize::try_from(chapter).ok().and_then(|c| SECOND_HALF.get(c)).is_some_and(|&s| s <= scene);
            let wanted = format!("{chapter:02}_{}", if second { 2 } else { 1 });
            let mut projects = self.projects.as_ref()?.iter().filter(|(e, _)| u32::from(event) == *e);
            projects.find(|(_, p)| single || p.ends_with(&wanted))?.1.clone()
        };
        let fev = format!("{}/sound_pc/voice/{lang}/{project}.fev", self.root());
        Some((format!("{}00.fsb", aerugo_formats::fev::bank_prefix(&fev)), name))
    }

    /// Where a battle shout's waveform is (FmodShout): its name from the id map, in the shouts' own bank.
    pub fn locate_shout(&mut self, vfs: &Vfs, shout: i32) -> Option<(String, String)> {
        let lang = self.lang();
        if self.names.is_none() {
            let d = vfs.read(&format!("{ROOT}/sound_pc/voice/voiceidmapper.txt")).ok();
            self.names =
                Some(d.and_then(|d| voice_map::parse_ml(&d)).unwrap_or_default().into_iter().collect());
        }
        let name = self.names.as_ref()?.get(&(shout as u32))?.clone();
        Some((format!("{ROOT}/sound_pc/voice/{lang}/ffx_{lang}_voice_btl_iop_bank00.fsb"), name))
    }

    /// A voice's length in ticks in `event`: its name, the event's project in the voice's slot, the project's
    /// bank sample of that name.
    pub fn length_ticks(&mut self, vfs: Option<&Vfs>, event: u16, voice: i32) -> u32 {
        if let Some(&t) = self.lengths.get(&(voice, event)) {
            return t;
        }
        let Some(vfs) = vfs else { return 0 };

        let ticks = (|| {
            let (bank, name) = self.locate(vfs, event, voice)?;
            let first = vfs.read_range(&bank, 0, 0x40).ok()?;
            let len = aerugo_formats::fsb::Bank::header_len(&first).ok()?;
            let head = vfs.read_range(&bank, 0, len as u64).ok()?;
            let total = vfs.size(&bank)? as usize;
            let b = aerugo_formats::fsb::Bank::parse_header(&head, total).ok()?;
            let s = b.samples.iter().find(|s| s.name == name)?;
            let ticks = (u64::from(s.frames) * u64::from(crate::tick::GAME_TICK_HZ))
                .div_ceil(u64::from(s.rate.max(1)));
            Some(ticks as u32)
        })()
        .unwrap_or(0);
        self.lengths.insert((voice, event), ticks);
        ticks
    }

    /// The driver's playing flags (00d8 / 00d9's poll).
    fn playing(&self) -> bool {
        self.playing > 0
    }

    /// A tick of the sound driver.
    pub fn tick(&mut self) {
        self.playing = self.playing.saturating_sub(1);
    }
}

/// FFX-2's 00d5 to 00d7: a voice stands by, starts, stops. Its waits are the sync list's and the sample's length, as in
/// FFX; the sound itself is not played yet.
pub fn register_ffx2(n: &mut Natives<FieldState>) {
    n.register(
        0x00D5,
        Native {
            init: Some(|g, c| {
                let v = c.stack.pop_int();
                c.scratch[0] = v;
                g.voice.voice = v;
                g.voice.standby = Countdown::set(g.voice.sync_frames(g.vfs.as_ref(), v, 1));
            }),
            wait: Some(standby_wait),
            result: Some(|g, _| {
                g.voice.standby_pending = true;
                Value::Int(0)
            }),
        },
    );
    n.register(
        0x00D6,
        Native {
            init: Some(|g, _| {
                g.voice.start = Countdown::set(g.voice.sync_frames(g.vfs.as_ref(), g.voice.voice, 2));
                g.voice.start_delay = -1;
            }),
            wait: Some(|g, _| {
                let s = &mut g.voice.start;
                if s.on && s.frames > 0 {
                    s.frames -= 1;
                    return 0;
                }
                *s = Countdown::default();
                5
            }),
            result: Some(|g, _| {
                let (v, vfs) = (g.voice.voice, g.vfs.clone());
                g.voice.standby_pending = false;
                g.voice.playing = g.voice.length_ticks(vfs.as_ref(), g.event_number.unwrap_or(0), v).max(1);
                log::error!("GAP: voice {v} is not heard (its {} frames are waited)", g.voice.playing);
                g.voice.status.on = g.voice.status.frames != 0;
                g.voice.sync = Countdown::set(g.voice.sync_frames(vfs.as_ref(), v, 3));
                Value::Int(0)
            }),
        },
    );
    n.register(
        0x00D7,
        Native::result(|g, _| {
            g.voice.playing = 0;
            Value::Int(0)
        }),
    );
}

/// 00d5's wait: the sync list's frames, or no character read running.
fn standby_wait(g: &mut FieldState, _: &mut NativeCall<'_>) -> u32 {
    let s = &mut g.voice.standby;
    if s.on {
        if s.frames > 0 {
            s.frames -= 1;
            return 0;
        }
        *s = Countdown::default();
        return 5;
    }
    if g.chr_read_mask != 0 { 0 } else { 5 }
}

/// What a battle's scripts ask of the voice layer (natives 7064 / 7065): a voice stood by (887570:
/// SndStandbyStream, sound command 0x10) or the one standing by started (887630 → 67a770(0x3f, 0x7f): sound
/// command 0x0f), which then plays for its length.
pub fn battle_request(g: &mut FieldState, q: crate::battle::natives::VoiceRequest) {
    use crate::battle::natives::VoiceRequest;
    match q {
        VoiceRequest::Standby(voice) => {
            g.voice.voice = voice;
            g.sound.cmds.push(super::sound::SoundCmd { id: 0x10, args: [voice, 0, 0, 0] });
            g.voice.standby_pending = true;
        }
        VoiceRequest::Start => {
            let voice = g.voice.voice;
            let event = g.scene.unwrap_or(0);
            let vfs = g.vfs.clone();
            g.voice.standby_pending = false;
            g.sound.cmds.push(super::sound::SoundCmd { id: 0x0f, args: [0x3f, 0x7f, 0, 0] });
            g.voice.playing = g.voice.length_ticks(vfs.as_ref(), event, voice).max(1);
        }
    }
}

pub fn register(n: &mut Natives<FieldState>) {
    // 00d5(voice): stand a voice by; the result sends the standby unless one is pending.
    n.register(
        0x00D5,
        Native {
            init: Some(|g, c| {
                let v = c.stack.pop_int();
                c.scratch[0] = v;
                g.voice.voice = v;
                let f = g.voice.sync_frames(g.vfs.as_ref(), v, 1);
                g.voice.standby = Countdown::set(f);
            }),
            wait: Some(standby_wait),
            result: Some(|g, _| {
                if !g.voice.standby_pending {
                    // 887570: SndStandbyStream (sound command 0x10: the voice layer reads the voice).
                    let voice = g.voice.voice;
                    g.sound.cmds.push(super::sound::SoundCmd { id: 0x10, args: [voice, 0, 0, 0] });
                    g.voice.standby_pending = true;
                }
                Value::Int(0)
            }),
        },
    );
    // 024e(frames): the delay the next 00d6 keeps (the system's +0x214).
    n.register(
        0x024E,
        Native::result(|g, c| {
            g.voice.start_delay = c.stack.pop_int();
            Value::Int(0)
        }),
    );
    // 00d6: start the standing-by voice (after the delay a script left, none by default).
    n.register(
        0x00D6,
        Native {
            init: Some(|g, c| {
                let v = g.voice.voice;
                let f = g.voice.sync_frames(g.vfs.as_ref(), v, 2);
                g.voice.start = Countdown::set(f);
                c.scratch[1] = 0;
                // The delay 024e left (the system's +0x214, then −1 again), else the driver's own (885d20); both
                // stand only in the driver's alternative mode ([1330831], FFXGetVideoMode: set only by the debug
                // options, 887cb0), so the start waits none.
                let kept = std::mem::replace(&mut g.voice.start_delay, -1);
                const ALTERNATIVE_MODE: bool = false;
                c.scratch[0] = if ALTERNATIVE_MODE && kept >= 0 { kept } else { 0 };
            }),
            wait: Some(|g, c| {
                let s = &mut g.voice.start;
                if s.on {
                    if s.frames > 0 {
                        s.frames -= 1;
                        return 0;
                    }
                    *s = Countdown::default();
                    return 5;
                }
                match c.scratch[1] {
                    0 => c.scratch[1] = 1,
                    1 => {}
                    _ => return 0,
                }
                if c.scratch[0] > 0 {
                    c.scratch[0] -= 1;
                    return 0;
                }
                5
            }),
            result: Some(|g, c| {
                let v = g.voice.voice;
                let event = g.scene.unwrap_or(0);
                let vfs = g.vfs.clone();
                g.voice.standby_pending = false;
                // 887690 → 67a770: sound command 0x0f (pan [1327135], the voice volume [1327134] while voices are
                // on (TkCheckPlayVoice: settings bit 8), else 0); the voice layer starts the voice it read and takes
                // nothing from the arguments.
                let settings = c.memory.global[0]
                    .get(0x3d0c..0x3d10)
                    .map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
                let volume = if settings >> 8 & 1 != 0 { i32::from(g.sound.voice_volume) } else { 0 };
                g.sound.cmds.push(super::sound::SoundCmd {
                    id: 0x0f,
                    args: [i32::from(super::sound::VOICE_PAN), volume, 0, 0],
                });
                g.voice.playing = g.voice.length_ticks(vfs.as_ref(), event, v).max(1);
                g.voice.status.on = g.voice.status.frames != 0;
                let f = g.voice.sync_frames(vfs.as_ref(), v, 3);
                g.voice.sync = Countdown::set(f);
                Value::Int(0)
            }),
        },
    );
    // 00d8: 1 while the voice plays.
    n.register(
        0x00D8,
        Native::result(|g, _| {
            let s = &mut g.voice.status;
            if s.on {
                if s.frames < 1 {
                    *s = Countdown::default();
                    return Value::Int(0);
                }
                s.frames -= 1;
                return Value::Int(1);
            }
            Value::Int(i32::from(g.voice.playing()))
        }),
    );
    // 00d9: wait for the voice's end.
    n.register(
        0x00D9,
        Native {
            init: None,
            wait: Some(|g, _| {
                let s = &mut g.voice.sync;
                if s.on {
                    if s.frames < 1 {
                        *s = Countdown::default();
                        return 1;
                    }
                    s.frames -= 1;
                    return 0;
                }
                u32::from(!g.voice.playing())
            }),
            result: None,
        },
    );
}
