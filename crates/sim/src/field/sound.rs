//! The sound driver state the music natives keep, and the remaster's sound commands they send. The remaster's
//! sound layer takes numbered commands with four arguments from a queue; the sim keeps that queue for the front
//! end, which plays them against the event projects and banks.
//!
//! Commands sent here: 0x30 load a sound-effect project, 0x31 let the projects go, 0x37 stop the sequence sounds, 0x1a read a music's data, 0x1c fade a music out (frames), 0x23 a music's volume, 0x25 and
//! 0x26 stop a music, 0x27 play a music, 0x28 read a music, 0x33 play a sequence sound (sound, volume, pan), 0x36 stop one, 0x3c
//! a sound's volume over frames (sound, volume, frames), 0x3e a sound's pan over frames (sound, pan, frames).

use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::Value;

use super::FieldState;

/// One command for the remaster's sound layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundCmd {
    pub id: u32,
    pub args: [i32; 4],
}

/// The music side of the sound driver.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundState {
    /// Commands not yet taken by the front end.
    pub cmds: Vec<SoundCmd>,
    /// The music playing (−1 none; 0 before any).
    pub music: i32,
    /// A music to start when the current one fades (low byte the music, next byte its volume; −1 none).
    pub pending_music: i32,
    /// Each music's volume as last set.
    pub music_volume: [u8; 256],
    /// The music the driver keeps as its current one (−1 none).
    pub music_slot: i32,
    /// The music last faded out.
    pub faded_music: i32,
    /// Music 0x25 is playing (other parts of the engine look at it).
    pub music_0x25: bool,
    /// Music reads requested (the driver's request bits).
    pub music_requests: u32,
    pub music_standby: u32,
    /// Sequence sounds are off.
    pub seq_off: bool,
    /// Sequence sounds started (never 0 once counting).
    pub seq_count: u32,
    pub seq_played: u32,
    /// Two sound switch masks (bit n: sound n on).
    pub mask_a: u32,
    pub mask_b: u32,
    /// The stream mode ([12fb8a0]: 1 keeps the stream on 00d7).
    pub stream_mode: i32,
    /// The voice volume ([1327134]: 018f; 0x7f at each event's set-up, 872ef0) the voice start passes on
    /// (00d6 → 887690: sound command 0x0f's second argument while voices are on).
    pub voice_volume: u8,
    /// The event's sound sets (its file's +0xc), the groups of them 013d loaded (bit n: group n).
    pub(super) pack: std::sync::Arc<[u8]>,
    pub(super) groups: u8,
    /// The background sounds that go on past an event's end or a battle's start, with their flags, and the list the
    /// sound layer stops all but (command 0x37).
    pub(super) kept: Vec<(i32, u32)>,
    /// The projects a battle asked for before its music task let the event's go (the original's battle waits for that).
    battle_loads: Vec<i32>,
    /// The steps' masks kept over a battle.
    foot_masks: (u32, u32),
    pub kept_list: Vec<i32>,
    /// What the front end's sound layer answers to the synchronous queries: the sounds it is playing (command
    /// 0x3f, FmodSfx::isPlaying) and the music manager's status word (command 0x16: the current music's state
    /// flags | the manager's own).
    pub sfx_playing: Vec<i32>,
    pub music_status: u32,
}

impl Default for SoundState {
    fn default() -> Self {
        SoundState {
            cmds: Vec::new(),
            music: 0,
            pending_music: -1,
            music_volume: [0; 256],
            music_slot: -1,
            faded_music: 0,
            music_0x25: false,
            music_requests: 0,
            music_standby: 0,
            seq_off: false,
            seq_count: 0,
            seq_played: 0,
            mask_a: !0,
            mask_b: !0,
            stream_mode: 0,
            voice_volume: VOICE_VOLUME,
            pack: std::sync::Arc::from([]),
            groups: 0,
            kept: Vec::new(),
            battle_loads: Vec::new(),
            foot_masks: (!0, !0),
            kept_list: Vec::new(),
            sfx_playing: Vec::new(),
            music_status: 0,
        }
    }
}

impl SoundState {
    pub(super) fn cmd(&mut self, id: u32, args: [i32; 4]) {
        self.cmds.push(SoundCmd { id, args });
    }

    /// A sound command the host's own screens send (the Esc menu's pauses: iMusicTempoDirect).
    pub fn host_command(&mut self, id: u32, args: [i32; 4]) {
        self.cmd(id, args);
    }

    /// Command 0x3f (a synchronous command): the sound layer plays the sound, or a play of it (0x33) is still
    /// queued.
    pub(super) fn is_playing(&self, sound: i32) -> bool {
        let sound = sound & 0x7FFF_FFFF;
        self.sfx_playing.contains(&sound) || self.cmds.iter().any(|c| c.id == 0x33 && c.args[0] == sound)
    }

    /// SndSepPlaySimple for other natives.
    pub fn play_simple_pub(&mut self, sound: i32, pan: i32, volume: i32) {
        self.play_simple(sound, pan, volume);
    }

    /// Stop a sequence sound (cmd 0x36).
    pub fn stop_sequence(&mut self, sound: i32) {
        self.cmd(0x36, [sound & 0x7FFF_FFFF, 0, 0, 0]);
    }

    /// SndSepPlaySimple: command 0x33(sound, volume, pan) unless sequence sounds are off.
    pub(super) fn play_simple(&mut self, sound: i32, pan: i32, volume: i32) {
        if !self.seq_off {
            self.seq_count = self.seq_count.wrapping_add(1).max(1);
            self.cmd(0x33, [sound & 0x7FFF_FFFF, volume & 0x7f, pan & 0x7f, 0]);
            self.seq_played |= 1;
        }
    }

    /// Read a music (the driver's read): only musics under 0x100; the sounds still playing finish first.
    pub(super) fn read_music(&mut self, voice: &mut super::voice::VoiceState, n: i32) {
        if !(0..0x100).contains(&n) {
            return;
        }
        // The driver spins until its voice and music flags clear: game time stands still meanwhile.
        voice.playing = 0;
        self.cmd(0x28, [n, 0, 0, 0]);
        self.music_requests |= 1;
        self.music_standby |= self.music_requests;
    }

    /// A music's volume.
    fn set_volume(&mut self, n: i32, v: i32) {
        if (0..0x100).contains(&n) {
            self.cmd(0x23, [n, v, 1, 0]);
            self.music_volume[n as usize] = v as u8;
        }
    }

    /// Start a music: the driver keeps it, the sound layer switches to it and plays it at full volume.
    pub(super) fn play_music(&mut self, n: i32) {
        if !(0..0x100).contains(&n) {
            return;
        }
        if self.music_slot != n {
            self.music_slot = n;
        }
        // 67a1e0: the music layer's current music (+0x18, with its +0x20) set, then its play (command 0x27; the
        // layer takes both from the command).
        self.cmd(0x27, [n, 0, 0, 0]);
        self.music_volume[n as usize] = 0x7f;
        self.set_volume(n, 0x7f);
    }

    /// A music's volume over frames (cmd 0x22; the driver keeps the volume).
    pub(super) fn volume_over(&mut self, n: i32, frames: i32, vol: i32) {
        if (0..0x100).contains(&n) {
            self.cmd(0x22, [n, frames, vol, 0]);
            self.music_volume[n as usize] = vol as u8;
        }
    }

    /// Stop a music (cmd 0x26) and let it go.
    fn stop(&mut self, n: i32) {
        if (0..0x100).contains(&n) {
            self.cmd(0x26, [n, 0, 0, 0]);
            self.release(n);
        }
    }

    /// Free a music (cmd 0x25) and let it go.
    fn free(&mut self, n: i32) {
        if (0..0x100).contains(&n) {
            self.cmd(0x25, [n, 0, 0, 0]);
            self.release(n);
        }
    }

    /// Fade a music out over frames: cmd 0x1c, its volume 0, the faded music, let go.
    pub(super) fn fade_out(&mut self, n: i32, frames: i32) {
        if (0..0x100).contains(&n) {
            self.cmd(0x1c, [n, frames, 0, 0]);
            self.music_volume[n as usize] = 0;
            self.faded_music = n;
            self.release(n);
        }
    }

    /// Play music `m` at `v`: another music than the kept one: under 0x100 the driver keeps it, its volume 0
    /// when it is the one last faded and nothing is kept (else 0x7f), cmd 0x17 (m, v); otherwise the kept one fades
    /// over v.
    pub(super) fn event_play(&mut self, m: i32, v: i32) {
        let old = self.music_slot;
        if m == old {
            return;
        }
        if (m as u32) < 0x100 {
            self.music_slot = m;
            self.music_volume[m as usize] = if self.faded_music == m && old == -1 { 0 } else { 0x7f };
            self.cmd(0x17, [m, v, 0, 0]);
        } else {
            self.fade_out(old, v);
        }
    }

    /// The fanfare stopped and let go.
    pub(super) fn stop_fanfare(&mut self) {
        self.stop(FANFARE);
        self.free(FANFARE);
    }

    /// The driver lets go of a music it keeps.
    fn release(&mut self, n: i32) {
        if self.music_slot == n {
            self.music_slot = -1;
        }
    }
}

/// The effect files' sounds outside a battle (one list in the original, DAT 23c37a0, which a battle's effect start,
/// op_ovl_effect_init 7fcdd0, frees whole; a battle keeps its own from there): the sequences cued with the masks
/// that hold each, and the stream cued (DAT c49498, −1 none) with the records of the two streams.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectSounds {
    pub banks: Vec<(i32, u32)>,
    pub stream_sequence: i32,
    pub streams: [u32; 2],
}

impl Default for EffectSounds {
    fn default() -> Self {
        EffectSounds { banks: Vec::new(), stream_sequence: -1, streams: [0; 2] }
    }
}

/// op_oef2_sep_free_all (7fff30): the field's effect sequences cued under `mask` stopped and forgotten.
pub(super) fn effect_banks_free(g: &mut FieldState, mask: u32) {
    let mut stopped = Vec::new();
    g.effect_sounds.banks.retain_mut(|(sequence, held)| {
        if *held & mask == 0 {
            return true;
        }
        *held &= !mask;
        if *held == 0 {
            stopped.push(*sequence);
        }
        *held != 0
    });
    for s in stopped {
        g.sound.stop_sequence(s);
    }
}

/// A sound of the battle's.
pub(super) fn battle_sound(g: &mut FieldState, call: crate::battle::sounds::SoundCall) {
    use crate::battle::sounds::SoundCall;
    let starting = g.callbacks.iter().any(|c| matches!(c.0, Callback::BattleMusic));
    let s = &mut g.sound;
    match call {
        SoundCall::Play { sound, pan, volume } => s.play_simple(sound, pan, volume),
        SoundCall::PlayUnlessPlaying { sound, pan, volume } => {
            if !s.is_playing(sound) {
                s.play_simple(sound, pan, volume);
            }
        }
        SoundCall::Stop(sound) => s.stop_sequence(sound),
        SoundCall::Volume(sound, v) => s.cmd(0x3b, [sound & 0x7FFF_FFFF, v & 0x7f, 0, 0]),
        SoundCall::Pan(sound, v) => s.cmd(0x3d, [sound & 0x7FFF_FFFF, v & 0x7f, 0, 0]),
        SoundCall::Fade { sound, frames, volume } => sound_volume(s, sound, frames, volume),
        SoundCall::Stream { sequence, volume, pan } => s.cmd(0x40, [sequence, volume, pan, 0]),
        SoundCall::StreamVolume(v) => s.cmd(0x0e, [v, 0, 0, 0]),
        SoundCall::StreamPan(v) => s.cmd(0x0c, [v, 0, 0, 0]),
        SoundCall::Shout(n) => s.cmd(0x06, [i32::from(n), 0x3f, 0x7f, 0]),
        SoundCall::StreamStop => s.cmd(0x0a, [0, 0, 0, 0]),
        SoundCall::MusicVolume { volume, frames } => s.volume_over(s.music_slot, frames, volume),
        SoundCall::Load(project) => {
            s.load_projects(&[project]);
            if starting {
                s.battle_loads.push(project);
            }
        }
    }
}

/// A sound's volume over frames: the sound without its top bit, the volume's low 7 bits.
pub(super) fn sound_volume(s: &mut SoundState, sound: i32, frames: i32, volume: i32) {
    s.cmd(0x3c, [sound & 0x7FFF_FFFF, volume & 0x7f, frames, 0]);
}

/// A sound's flags in the event's background table, 0 when it is not listed.
fn background_flags(script: &[u8], sound: i32) -> u32 {
    let u32_at =
        |at: usize| script.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let Some(table) = u32_at(0x2c).filter(|&t| t != 0) else { return 0 };
    let Some(list) = u32_at(table + 0xc).filter(|&l| l != 0) else { return 0 };
    let n = u32_at(list).unwrap_or(0) as i32;
    (0..n.max(0) as usize)
        .find(|&i| u32_at(list + 4 + i * 8).unwrap_or(0) as i32 == sound)
        .map_or(0, |i| u32_at(list + 8 + i * 8).unwrap_or(0) as u32)
}

/// The event's background sounds (the script header's table at +0x2c, list at its +0xc: a count, then (sound,
/// flags) pairs) fade over `frames` toward `volume`: those whose flags have no 0x30 and have 2 (or 10 when `all`).
/// With the save's +0x28 byte set the volume is halved (flag 0x80 sounds keep it with flag 0x40); without it, flag
/// 0x80 sounds fade to 0.
pub(super) fn fade_background(
    s: &mut SoundState,
    script: &[u8],
    save28: u8,
    frames: i32,
    volume: i32,
    all: bool,
) {
    let u32_at =
        |at: usize| script.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let Some(table) = u32_at(0x2c).filter(|&t| t != 0) else { return };
    let Some(list) = u32_at(table + 0xc).filter(|&l| l != 0) else { return };
    let n = u32_at(list).unwrap_or(0) as i32;
    for i in 0..n.max(0) as usize {
        let sound = u32_at(list + 4 + i * 8).unwrap_or(0) as i32;
        let flags = u32_at(list + 8 + i * 8).unwrap_or(0) as u32;
        let want = if all { flags & 10 } else { flags & 2 };
        if flags & 0x30 != 0 || want == 0 {
            continue;
        }
        let halved = |v: i32| (v * 0x80) / 0x100;
        let v = if flags & 0x80 != 0 {
            if save28 == 0 {
                0
            } else if flags & 0x40 == 0 {
                halved(volume)
            } else {
                volume
            }
        } else if save28 != 0 {
            halved(volume)
        } else {
            volume
        };
        sound_volume(s, sound, frames, v);
    }
}

/// One task of the callback queue (AtelRegistCallbackQue2's group 0): the head takes one step a frame, after
/// the scripts, and leaves the queue when its step says it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callback {
    /// "MUSIC" (AtelForceMusicAllStop 862470): a battle's start.
    BattleMusic,
    /// A battle's end: its cameras let go, which gives the picture back to the event's.
    Camera,
    /// "SNDCLR" (862120): a battle's end.
    MusicBack,
    /// "SNDREG" (MsVoiceStart 862220): the event's sound sets and background sounds back.
    SoundSets,
    /// A battle's end with an event effect after it (return modes 3 and 4: 861550 → task 861f90): the effect
    /// `id` loaded (the loader's request 1, 788c60), then started and waited on (8633e0) until it signals; at
    /// once for effect 0x121. The event is held (hold 1) unless it is 0x121.
    EventEffect {
        id: i32,
        worker: u8,
    },
    /// "EFFDONE" (861f20, return mode 3): done once the event effect is gone (788bd0 state 0 or 6; the loader's
    /// request 4).
    EffectGone,
    /// "MAPREG" (861650): after a battle on its own map, the field's read again.
    MapBack,
    /// "CHRREG" (861850): the workers' bodies read again and put back in their places.
    BodiesBack,
    /// "DONE" (861480) and "DONE2" (861510): the last of a battle's end; both bring the background sounds
    /// back, DONE2 also turns the guide map's display on (919d70(1)); DONE lets the workers run again.
    Done,
    Done2,
}

/// The voice volume and pan each event starts with (872ef0: [1327134] 0x7f, [1327135] 0x3f; the pan's natives 0190 /
/// 0191 are in no event).
pub(super) const VOICE_VOLUME: u8 = 0x7f;
pub(super) const VOICE_PAN: u8 = 0x3f;

/// The music a battle plays unless its return mode keeps the event's, and the results screen's fanfare.
const BATTLE_MUSIC: i32 = 0x10;
pub(super) const FANFARE: i32 = 0x8a;

/// SndPushFootStatus, SndClearFootStatus: the event's steps are silent in a battle.
pub(super) fn foot_status_kept(g: &mut FieldState) {
    let s = &mut g.sound;
    s.foot_masks = (s.mask_a, s.mask_b);
    (s.mask_a, s.mask_b) = (!0, !0);
    g.footsteps_kept = Some(std::mem::take(&mut g.footsteps));
}

/// 865b80, 886c10: they are back after it.
pub(super) fn foot_status_back(g: &mut FieldState) {
    if let Some(steps) = g.footsteps_kept.take() {
        g.footsteps = steps;
        g.footsteps.other = false;
    }
    (g.sound.mask_a, g.sound.mask_b) = g.sound.foot_masks;
}

/// One step of the queue's head task; the task leaves when its step is done.
pub fn callbacks_step(g: &mut FieldState, script: &[u8], save: &[u8]) {
    let Some(&(task, state)) = g.callbacks.front() else { return };
    let mut state = state;
    let done = match task {
        Callback::BattleMusic => battle_music_step(g, script, save, &mut state),
        Callback::Camera => {
            let first = state == 0;
            state += 1;
            if !first {
                g.cam.free_chr_cameras();
                g.cam.screens_reset_d0();
            }
            !first
        }
        Callback::MusicBack => music_back_step(g, &mut state),
        Callback::SoundSets => {
            let save28 = save.get(0x28).copied().unwrap_or(0);
            super::sound_sets::register_again(&mut g.sound, script, save28, &mut state)
        }
        Callback::EventEffect { id, worker } => {
            if state == 0 {
                super::effects::load(g, id);
                state = 1;
                false
            } else {
                super::effects::start_wait(g, worker) & 1 != 0 || id == 0x121
            }
        }
        Callback::EffectGone => {
            if matches!(g.effects.state, 0 | 6) {
                g.effects.request = 4;
                true
            } else {
                false
            }
        }
        Callback::MapBack => g.map_back_step(&mut state, save),
        Callback::BodiesBack => g.bodies_back_step(&mut state, save),
        Callback::Done | Callback::Done2 => {
            if matches!(task, Callback::Done2) {
                super::guide_map::set_display(g, true);
            } else {
                g.return_done();
            }
            // AtelBGSepFade(0x78, 0x7f, 1).
            let save28 = save.get(0x28).copied().unwrap_or(0);
            fade_background(&mut g.sound, script, save28, 0x78, 0x7f, true);
            true
        }
    };
    if done {
        if matches!(task, Callback::BattleMusic) {
            let loads = std::mem::take(&mut g.sound.battle_loads);
            g.sound.load_projects(&loads);
        }
        g.callbacks.pop_front();
    } else if let Some(head) = g.callbacks.front_mut() {
        head.1 = state;
    }
}

/// AtelForceMusicAllStop (862470), a state a step: 0 → 1; 1 the sound read and the loader idle (at once here);
/// 2 the event's sound sets let go (866520); 3 the background sounds fade to 0x3f over 15 frames, and unless
/// the battle takes the music over that is all (sound command 0x31 after the sets); 4 music 0x8a stopped and
/// freed unless it is the current one, and the event's music (unless it is 0x10 or the return mode's bit 10 is
/// set) after sound command 0x19; 5 the loader idle, straight on to 6, the battle's music standby; 7 its
/// answer; 8 the battle theme 0x10 played (stopped and read again first when it is the current one), sound
/// command 0x31.
fn battle_music_step(g: &mut FieldState, script: &[u8], save: &[u8], state: &mut u32) -> bool {
    match *state {
        0 => *state = 1,
        1 => *state = 2,
        2 => {
            g.battle_sound_sets = true;
            g.sound.clear_sets(script, false, true);
            *state = 3;
        }
        3 => {
            let save28 = save.get(0x28).copied().unwrap_or(0);
            fade_background(&mut g.sound, script, save28, 0xf, 0x3f, true);
            if g.battle_takes_music {
                *state = 4;
            } else {
                if std::mem::take(&mut g.battle_sound_sets) {
                    g.sound.cmd(0x31, [0; 4]);
                }
                return true;
            }
        }
        4 => {
            let s = &mut g.sound;
            if s.music_slot != FANFARE {
                s.stop(FANFARE);
                s.free(FANFARE);
            }
            let event_music = s.music;
            let mode = g.workers.sys.battle_return_params[0];
            if event_music >= 0 && mode & 0x400 == 0 && event_music != BATTLE_MUSIC {
                s.cmd(0x19, [0; 4]);
                s.stop(event_music);
                s.free(event_music);
            }
            *state = 5;
        }
        // 5: the loader idle (at once here), and on to 6 in the same call: SndMusicStandby (886a00: sound command
        // 0x15, the battle theme made ready by the music layer).
        5 | 6 => {
            g.sound.cmd(0x15, [0; 4]);
            *state = 7;
        }
        // 7: sound command 0x14 (709d80) until the battle theme's event is no longer loading: Aerugo's music layer
        // starts a music whose event is still loading once it has loaded (the pending start), so the battle goes on.
        7 => *state = 8,
        8 => {
            let s = &mut g.sound;
            if s.music_slot == BATTLE_MUSIC {
                s.stop(BATTLE_MUSIC);
                s.cmd(0x1a, [BATTLE_MUSIC, 0, 0, 0]);
            }
            s.play_music(BATTLE_MUSIC);
            if std::mem::take(&mut g.battle_sound_sets) {
                g.sound.cmd(0x31, [0; 4]);
            }
            *state = 9;
        }
        _ => return true,
    }
    false
}

/// SNDCLR (862120) on the return mode's copy: 0 → 1; 1: bit 11 clear → 2, else the current music fades over
/// 0x78 (when there is one and the low byte is set) and done; 2 the event's music read; 3 (its standby ready):
/// with bit 17 clear and the low byte set, the event's music played over 0x78, or the current one faded when
/// the event has none.
fn music_back_step(g: &mut FieldState, state: &mut u32) -> bool {
    let mode = g.battle_mode_copy;
    let low = mode & 0xff != 0;
    match *state {
        0 => *state = 1,
        1 => {
            if mode & 0x800 == 0 {
                *state = 2;
            } else {
                let current = g.sound.music_slot;
                if current >= 0 && low {
                    g.sound.fade_out(current, 0x78);
                }
                return true;
            }
        }
        2 => {
            let event_music = g.sound.music;
            if event_music >= 0 {
                g.sound.read_music(&mut g.voice, event_music);
            }
            *state = 3;
        }
        _ => {
            if mode & 0x20000 == 0 && low {
                let event_music = g.sound.music;
                if event_music >= 0 {
                    g.sound.event_play(event_music, 0x78);
                } else {
                    let current = g.sound.music_slot;
                    g.sound.fade_out(current, 0x78);
                }
            }
            return true;
        }
    }
    false
}

/// AtelJumpGameOver's (86da10) sounds: the event's music and the current one no longer held, the current one (the
/// battle's) fading out over 0x78 frames, the fanfare stopped and let go, the event's music forgotten, every
/// sequence sound stopped (886db0); then AtelEventRemove (871890): the sequence sounds 1–0x77 stopped, every music
/// not fading stopped (0x2c) and let go (0x2d); the event's sound sets forgotten. (SndClearWave does nothing.)
pub(super) fn game_over(g: &mut FieldState) {
    let s = &mut g.sound;
    if s.music >= 0 {
        s.cmd(0x1a, [s.music, 0, 0, 0]);
    }
    let current = s.music_slot;
    if current >= 0 {
        s.cmd(0x1a, [current, 0, 0, 0]);
        s.fade_out(current, 0x78);
    }
    s.stop_fanfare();
    s.music = -1;
    s.forget_sets();
    for n in 1..0x78 {
        s.stop_sequence(n);
    }
    s.cmd(0x2c, [0; 4]);
    s.cmd(0x2d, [0; 4]);
}

/// A battle's end asks for its music: the current one fades out; it is stopped and `music` read; it starts.
pub(super) fn battle_end_music(g: &mut FieldState, call: crate::battle::FieldCall) {
    use crate::battle::FieldCall;
    let s = &mut g.sound;
    let current = s.music_slot;
    match call {
        FieldCall::MusicFade(frames) => s.fade_out(current, frames),
        FieldCall::MusicRead(music) => {
            s.stop(current);
            s.free(current);
            s.read_music(&mut g.voice, music);
        }
        FieldCall::MusicStart(music) => {
            s.stop(current);
            s.free(current);
            s.cmd(0x1a, [music, 0, 0, 0]);
            s.play_music(music);
        }
        _ => {}
    }
}

/// The results screen's end (8bdf60) on the return mode's copy: with bit 17 clear, the event's music back
/// over 0x78 (nothing when it is the current one; the current one faded when the event has none), or with bit
/// 11 set the event's music forgotten and the current one faded.
pub fn results_end(g: &mut FieldState) {
    let mode = g.battle_mode_copy;
    if mode & 0x20000 != 0 {
        return;
    }
    if mode & 0x800 != 0 {
        g.sound.music = -1;
    } else {
        let event_music = g.sound.music;
        if event_music >= 0 {
            if event_music != g.sound.music_slot {
                g.sound.event_play(event_music, 0x78);
            }
            return;
        }
    }
    let current = g.sound.music_slot;
    g.sound.fade_out(current, 0x78);
}

/// 0188(frames): the event's music fades out over the frames (below 1: stops at once), then the music kept to start next
/// (a loaded save's) starts.
pub(super) fn music_over(g: &mut FieldState, frames: i32) {
    let s = &mut g.sound;
    let m = s.music;
    if frames < 1 {
        s.stop(m);
        s.free(m);
        s.music = -1;
        return;
    }
    if m >= 0 {
        s.fade_out(m, frames);
        s.music = -1;
    }
    if s.pending_music != -1 {
        let id = s.pending_music & 0xff;
        let volume = (s.pending_music >> 8) & 0xff;
        g.sound.read_music(&mut g.voice, id);
        let s = &mut g.sound;
        s.cmd(0x1a, [id, 0, 0, 0]);
        s.play_music(id);
        s.set_volume(id, volume);
        s.music = id;
        s.pending_music = -1;
    }
}

/// 0102(n) reads a music (its wait is done once the frame is on time); 0104(n) plays it; 0188(frames) fades the
/// current music out over that many frames (below 1: stops it) and starts a pending one.
pub fn register(n: &mut Natives<FieldState>) {
    // 015c(on): the steps' other tables.
    n.register(
        0x015C,
        Native::result(|g, c| {
            g.footsteps.other = c.stack.pop_int() != 0;
            Value::Int(i32::from(g.footsteps.other))
        }),
    );
    n.register(
        0x0102,
        Native {
            init: Some(|_, c| c.scratch[0] = c.stack.pop_int()),
            wait: Some(|_, _| 5),
            result: Some(|g, c| {
                let m = c.scratch[0];
                g.sound.read_music(&mut g.voice, m);
                Value::Int(m)
            }),
        },
    );
    // 0100(sound, frames, volume): a sound's volume over frames; returns the volume.
    n.register(
        0x0100,
        Native::result(|g, c| {
            let volume = c.stack.pop_int();
            let frames = c.stack.pop_int();
            let sound = c.stack.pop_int();
            sound_volume(&mut g.sound, sound, frames, volume);
            Value::Int(volume)
        }),
    );
    // 00fd(sound, pan, volume): play a sequence sound (unless they are off); returns the sound.
    n.register(
        0x00FD,
        Native::result(|g, c| {
            let volume = c.stack.pop_int();
            let pan = c.stack.pop_int();
            let sound = c.stack.pop_int();
            g.sound.play_simple(sound, pan, volume);
            Value::Int(sound)
        }),
    );
    // 0193(sound): play it (volume 0x7f, pan 0x3f) unless it plays; if it does, its volume goes over 12 frames to
    // 0x7f (0x3f with the save's +0x28 byte) unless the event's background table gives it flag 0x40. Returns the
    // sound.
    n.register(
        0x0193,
        Native::result(|g, c| {
            let sound = c.stack.pop_int();
            if !g.sound.is_playing(sound) {
                g.sound.play_simple(sound, 0x3f, 0x7f);
                return Value::Int(sound);
            }
            let save28 = c.memory.global[0].get(0x28).copied().unwrap_or(0);
            let flags = background_flags(&c.memory.script, sound);
            if flags & 0x40 == 0 {
                sound_volume(&mut g.sound, sound, 0xc, if save28 != 0 { 0x3f } else { 0x7f });
            }
            Value::Int(sound)
        }),
    );
    // 01a0(sound, pan, volume): play it unless it plays; if it does, volume (halved with the save's +0x28 byte)
    // and pan go there over 12 frames unless its background flags have 0x40. Returns the sound.
    n.register(
        0x01A0,
        Native::result(|g, c| {
            let mut volume = c.stack.pop_int();
            let pan = c.stack.pop_int();
            let sound = c.stack.pop_int();
            if !g.sound.is_playing(sound) {
                g.sound.play_simple(sound, pan, volume);
                return Value::Int(sound);
            }
            let save28 = c.memory.global[0].get(0x28).copied().unwrap_or(0);
            let flags = background_flags(&c.memory.script, sound);
            if save28 != 0 {
                volume = volume.wrapping_mul(0x80) / 0x100;
            }
            if flags & 0x40 == 0 {
                sound_volume(&mut g.sound, sound, 0xc, volume);
                // Command 0x3e(sound, pan, frames): the pan over 12 frames.
                g.sound.cmd(0x3e, [sound & 0x7FFF_FFFF, pan & 0x7f, 0xc, 0]);
            }
            Value::Int(sound)
        }),
    );
    // 01bb: the music manager's status word (command 0x16, answered by the sound layer).
    n.register(0x01BB, Native::result(|g, _| Value::Int(g.sound.music_status as i32)));
    // 0143(frames): fade the event's background sounds out; returns the frames.
    n.register(
        0x0143,
        Native::result(|g, c| {
            let frames = c.stack.pop_int();
            // The positional sounds' fade step.
            g.pos_sounds.rate = if frames == 0 { -1.0 } else { -1.0 / (frames as f32 * 0.5) };
            let save28 = c.memory.global[0].get(0x28).copied().unwrap_or(0);
            fade_background(&mut g.sound, &c.memory.script, save28, frames, 0, false);
            Value::Int(frames)
        }),
    );
    n.register(
        0x0104,
        Native::result(|g, c| {
            let m = c.stack.pop_int();
            g.sound.music_0x25 = m == 0x25;
            g.sound.cmd(0x1a, [m, 0, 0, 0]);
            g.sound.play_music(m);
            g.sound.music = m;
            Value::Int(1)
        }),
    );
    // 017c(m): read the music (cmd 0x1a), then kept (cmd 0x21, volume 0x7f); current = m. 01e7(m, v): the same
    // with cmd 0x1b (m, v). Both return 1.
    n.register(
        0x017C,
        Native::result(|g, c| {
            let m = c.stack.pop_int();
            let s = &mut g.sound;
            s.cmd(0x1a, [m, 0, 0, 0]);
            if (0..0x100).contains(&m) {
                s.music_slot = m;
                s.cmd(0x21, [m, 0, 0, 0]);
                s.set_volume(m, 0x7f);
            }
            s.music = m;
            Value::Int(1)
        }),
    );
    n.register(
        0x01E7,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let m = c.stack.pop_int();
            let s = &mut g.sound;
            s.cmd(0x1a, [m, 0, 0, 0]);
            if (0..0x100).contains(&m) {
                s.music_slot = m;
                s.cmd(0x1b, [m, v, 0, 0]);
                s.set_volume(m, 0x7f);
            }
            s.music = m;
            Value::Int(1)
        }),
    );
    // 017e(m, v): nothing kept → read and play m (as 0104); else play m at v; current = m; returns 1.
    n.register(
        0x017E,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let m = c.stack.pop_int();
            let s = &mut g.sound;
            if s.music_slot < 0 {
                s.cmd(0x1a, [m, 0, 0, 0]);
                s.play_music(m);
            } else {
                s.event_play(m, v);
            }
            s.music = m;
            Value::Int(1)
        }),
    );
    // 01f8(m, frames): frames < 1 → the current music stopped and freed; else m (≥ 0) fades out
    // over frames. Returns frames.
    n.register(
        0x01F8,
        Native::result(|g, c| {
            let frames = c.stack.pop_int();
            let m = c.stack.pop_int();
            let s = &mut g.sound;
            if frames < 1 {
                let cur = s.music;
                s.stop(cur);
                s.free(cur);
            } else if m >= 0 {
                s.fade_out(m, frames);
            }
            Value::Int(frames)
        }),
    );
    // 0184(v): the music tempo (cmd 0x1e, v clamped to −0x80..0x7f as a byte); 0185(m, v): a music's tempo
    // (cmd 0x1d). Both return 1.
    n.register(
        0x0184,
        Native::result(|g, c| {
            let v = c.stack.pop_int().clamp(-0x80, 0x7f);
            g.sound.cmd(0x1e, [i32::from(v as u8), 0, 0, 0]);
            Value::Int(1)
        }),
    );
    n.register(
        0x0185,
        Native::result(|g, c| {
            let v = c.stack.pop_int().clamp(-0x80, 0x7f);
            let m = c.stack.pop_int();
            g.sound.cmd(0x1d, [m, i32::from(v as u8), 0, 0]);
            Value::Int(1)
        }),
    );
    // 018f(a, b): the kept byte = b; cmd 0xd (a, b when settings bit 8 is set, else 0); returns 0.
    n.register(
        0x018F,
        Native::result(|g, c| {
            let b = c.stack.pop_int();
            let a = c.stack.pop_int();
            g.sound.voice_volume = b as u8;
            let settings = c.memory.global[0]
                .get(0x3d0c..0x3d10)
                .map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
            g.sound.cmd(0xd, [a, if settings >> 8 & 1 != 0 { b } else { 0 }, 0, 0]);
            Value::Int(0)
        }),
    );
    // 023a(on) (86f9e0): settings bit 7 set or cleared; returns 1. Its sound mode (887180 → SndSetSoundMode
    // 81ea00: 0 with the bit, else 2 − settings bit 0) and the pad's Dolby byte (AtelSetDolby: +0x9d = settings
    // bit 4) go to the PS2 sound processor's queue (SqsIopCommandSend / FFXSifCallRpc) and pad: their readers
    // (81f210) never run in the remaster.
    n.register(
        0x023A,
        Native::result(|_, c| {
            let on = c.stack.pop_int() != 0;
            let Some(b) = c.memory.global[0].get_mut(0x3d0c..0x3d10) else { return Value::Int(1) };
            let mut w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            w = if on { w | 0x80 } else { w & !0x80 };
            b.copy_from_slice(&w.to_le_bytes());
            Value::Int(1)
        }),
    );
    n.register(
        0x0188,
        Native::result(|g, c| {
            let frames = c.stack.pop_int();
            music_over(g, frames);
            Value::Int(frames)
        }),
    );
    // 0103(m): free a music (it stops being the current one); 0166(m): play it as the current one; 016c: stop the
    // current one; 016a(m, v): a music's volume (returns v).
    n.register(
        0x0103,
        Native::result(|g, c| {
            let m = c.stack.pop_int();
            let s = &mut g.sound;
            if s.music == m {
                s.music = -1;
            }
            s.free(m);
            Value::Int(1)
        }),
    );
    n.register(
        0x0166,
        Native::result(|g, c| {
            let m = c.stack.pop_int();
            g.sound.play_music(m);
            g.sound.music = m;
            Value::Int(1)
        }),
    );
    n.register(
        0x016C,
        Native::result(|g, _| {
            let s = &mut g.sound;
            if s.music >= 0 {
                let m = s.music;
                s.stop(m);
            }
            s.music = -1;
            Value::Int(1)
        }),
    );
    n.register(
        0x016A,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let m = c.stack.pop_int();
            g.sound.set_volume(m, v);
            Value::Int(v)
        }),
    );
    // 0155(id) / 0157(id): a bit of the first sound mask on / off; 0154 / 0156 the worker's own sound (none: 0).
    fn mask_a(g: &mut FieldState, id: i32, on: bool) {
        let b = 1u32 << (id as u32 & 31);
        let m = &mut g.sound.mask_a;
        *m = if on { *m | b } else { *m & !b };
    }
    n.register(
        0x0155,
        Native::result(|g, c| {
            let id = c.stack.pop_int();
            mask_a(g, id, true);
            Value::Int(1)
        }),
    );
    n.register(
        0x0157,
        Native::result(|g, c| {
            let id = c.stack.pop_int();
            mask_a(g, id, false);
            Value::Int(1)
        }),
    );
    for (id, on) in [(0x0154u16, true), (0x0156, false)] {
        n.register(
            id,
            Native::result(if on {
                |g, c| {
                    let s = g.workers.list[c.worker].i32(0x40);
                    if s == -1 {
                        return Value::Int(0);
                    }
                    mask_a(g, s, true);
                    Value::Int(1)
                }
            } else {
                |g, c| {
                    let s = g.workers.list[c.worker].i32(0x40);
                    if s == -1 {
                        return Value::Int(0);
                    }
                    mask_a(g, s, false);
                    Value::Int(1)
                }
            }),
        );
    }
    // 0201: both masks off for the worker's own sound.
    n.register(
        0x0201,
        Native::result(|g, c| {
            let s = g.workers.list[c.worker].i32(0x40);
            if s != -1 {
                let b = 1u32 << (s as u32 & 31);
                g.sound.mask_a &= !b;
                g.sound.mask_b &= !b;
            }
            Value::Int(1)
        }),
    );
    // 016d(m): stop a music (it stops being the current one). 017f(v): the current music's volume; returns it.
    n.register(
        0x016D,
        Native::result(|g, c| {
            let m = c.stack.pop_int();
            let s = &mut g.sound;
            if s.music == m {
                s.music = -1;
            }
            s.stop(m);
            Value::Int(1)
        }),
    );
    n.register(
        0x017F,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let m = g.sound.music;
            if -1 < m {
                g.sound.set_volume(m, v);
            }
            Value::Int(m)
        }),
    );
    // 0200(id) / 0202(id): both sound masks' bit on / off.
    n.register(
        0x0200,
        Native::result(|g, c| {
            let id = c.stack.pop_int();
            let b = 1u32 << (id as u32 & 31);
            g.sound.mask_a |= b;
            g.sound.mask_b |= b;
            Value::Int(1)
        }),
    );
    n.register(
        0x0202,
        Native::result(|g, c| {
            let id = c.stack.pop_int();
            mask_a(g, id, false);
            g.sound.mask_b &= !(1u32 << (id as u32 & 31));
            Value::Int(1)
        }),
    );
    // 015d(on) / 015e(on) (AtelSetGuideMapDrawBlizFlag 870160 / AtelSetGuideMapForceDrawFlag 8701c0): the guide
    // map's blitzball and force switches of the system's holds byte; return the switch before.
    n.register(
        0x015D,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            let holds = &mut g.workers.sys.holds;
            let bit = crate::workers::holds::GUIDE_MAP_BLITZ;
            let old = *holds & bit != 0;
            crate::workers::set_flag(holds, bit, on);
            Value::Int(i32::from(old))
        }),
    );
    n.register(
        0x015E,
        Native::result(|g, c| {
            let on = c.stack.pop_int() != 0;
            let holds = &mut g.workers.sys.holds;
            let bit = crate::workers::holds::GUIDE_MAP_FORCE;
            let old = *holds & bit != 0;
            crate::workers::set_flag(holds, bit, on);
            Value::Int(i32::from(old))
        }),
    );
    // 0144(frames) (857d40): the positional sounds' rate (877450, the same as 0143's: 1, or 1/(frames/2)) and the
    // background sounds back up to full volume over the frames; returns the frames.
    n.register(
        0x0144,
        Native::result(|g, c| {
            let frames = c.stack.pop_int();
            g.pos_sounds.rate =
                if frames == 0 { 1.0 } else { (1.0 / (f64::from(frames as f32) * 0.5)) as f32 };
            let save28 = c.memory.global[0].get(0x28).copied().unwrap_or(0);
            fade_background(&mut g.sound, &c.memory.script, save28, frames, 0x7f, false);
            Value::Int(frames)
        }),
    );
    // 00d7 (887780 unless the stream mode is 1): no voice stands by any more (TkSndSetStandbyVoice(0)) and the
    // sound stream stops (command 10).
    n.register(
        0x00D7,
        Native::result(|g, _| {
            if g.sound.stream_mode != 1 {
                g.voice.standby_pending = false;
                g.sound.cmd(10, [0; 4]);
            }
            Value::Int(0)
        }),
    );
    // 016b(m, frames, volume): a music's volume over frames (cmd 0x22); 0180(frames, volume): the current
    // music's (returns the current music).
    n.register(
        0x016B,
        Native::result(|g, c| {
            let vol = c.stack.pop_int();
            let frames = c.stack.pop_int();
            let m = c.stack.pop_int();
            g.sound.volume_over(m, frames, vol);
            Value::Int(vol)
        }),
    );
    n.register(
        0x0180,
        Native::result(|g, c| {
            let vol = c.stack.pop_int();
            let frames = c.stack.pop_int();
            let m = g.sound.music;
            if -1 < m {
                g.sound.volume_over(m, frames, vol);
            }
            Value::Int(m)
        }),
    );
    // 01cc: the music the driver keeps (its music list's first place).
    n.register(0x01CC, Native::result(|g, _| Value::Int(g.sound.music_slot)));
    // 0167: sound command 0x19; returns 1.
    n.register(
        0x0167,
        Native::result(|g, _| {
            g.sound.cmd(0x19, [0; 4]);
            Value::Int(1)
        }),
    );
}
