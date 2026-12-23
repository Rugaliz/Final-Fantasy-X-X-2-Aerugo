//! Hellfire of Belgemine's Ifrit (0563 and its short version 0612): Ifrit on the enemy's side. No leap over the targets: the
//! fire bursts over their middle, embers fly from it, the rock is thrown into it, and three bursts strike every
//! target. The scene's timeline and the camera's run side by side. Decompiles: work/decomp/magic0563 and magic0612.

use super::*;

/// What only these two files have.
#[derive(Debug, PartialEq)]
pub(super) struct FoeFile {
    camera: u32,
    /// The frame the map is drawn for the rock on (none: at the set-up).
    map_on: Option<i32>,
    /// The camera point 5 lower in one battle, and where it is written again.
    lower: [u32; 2],
}

pub(super) const FULL: HellfireFile = HellfireFile {
    short: false,
    script: 0x1000_e908,
    sounds: 0x1000_f520,
    first_piece: 0x11,
    dust: 9,
    flame: 5,
    circle: 0,
    hand: 1,
    stream: 2,
    foot: 6,
    pillar_end: 5,
    burst: 8,
    landing: 9,
    last_view: 0,
    foe: Some(FoeFile { camera: 0x1000_ea70, map_on: Some(0x82), lower: [0x1000_ea6c, 0x1000_ee24] }),
};
pub(super) const SHORT: HellfireFile = HellfireFile {
    short: true,
    script: 0x1000_c9e0,
    sounds: 0x1000_d270,
    foe: Some(FoeFile { camera: 0x1000_ca48, map_on: None, lower: [0x1000_cbbc, 0x1000_cc48] }),
    ..FULL
};

/// The battles whose middle is one target's (the first: a monster of its own; else the first target).
const ONE_TARGET: [u32; 2] = [0x24a_0000, 0x238_0000];
const ITS_MONSTER: u32 = 0x1084;
/// The page the map is drawn into for these.
const MAP_PAGE: u32 = 0x3a00;

/// The functions their timelines call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoeStep {
    /// One of the other files'.
    Shared(HellfireStep),
    /// The burst over the targets (10003000) and its embers (10003310, each frame); only its sphere (612's 10009a20).
    Burst,
    Embers,
    Sphere,
    /// The bursts on the targets (10005120) and the last embers (10005400, each frame).
    Strike,
    LastEmbers,
    /// The camera's point `at` over the middle, at this height (10005670, 100056f0, 10005770).
    LookAt {
        at: u32,
        y: i32,
    },
}

impl FoeStep {
    pub(in super::super) fn of(addr: u32) -> Option<FoeStep> {
        use FoeStep::*;
        use HellfireStep as H;
        Some(match addr {
            0x1000_2440 | 0x1000_8320 => Shared(H::Dim),
            0x1000_2490 => Shared(H::Jump),
            0x1000_24f0 => Shared(H::Move),
            0x1000_2530 => Shared(H::JumpAbove),
            0x1000_25a0 => Shared(H::Circle),
            0x1000_2660 => Shared(H::HandFire),
            0x1000_2e50 => Shared(H::Streams),
            0x1000_50f0 => Shared(H::HidePillar),
            0x1000_5100 => Shared(H::ShowPillar),
            0x1000_3880 | 0x1000_8370 => Shared(H::Land),
            0x1000_4d60 | 0x1000_9690 => Shared(H::TearRock),
            0x1000_4ff0 | 0x1000_9920 => Shared(H::RockGone),
            0x1000_3000 => Burst,
            0x1000_3310 => Embers,
            0x1000_9a20 => Sphere,
            0x1000_5120 | 0x1000_9ad0 => Strike,
            0x1000_5400 | 0x1000_9db0 => LastEmbers,
            0x1000_5670 => LookAt { at: 0x1000_ee44, y: -28 },
            0x1000_56f0 => LookAt { at: 0x1000_ed38, y: -50 },
            0x1000_5770 => LookAt { at: 0x1016_8bd0, y: -10 },
            0x1000_a020 => LookAt { at: 0x1000_cba8, y: -50 },
            0x1000_a0a0 => LookAt { at: 0x100c_46a8, y: -10 },
            _ => return None,
        })
    }
}

/// 10001800: the map asked for, seen from beside where Ifrit is. (The view's place is turned about against 0307's.)
fn map_asked(s: &Hellfire, api: &mut dyn super::super::sdk::EffectApi) {
    let at = [s.held[12], s.held[13], s.held[14], 1.0];
    let beside = [f32::from_bits(0x41fb_779b), 0.0, f32::from_bits(0x3ed6_6dbd), 1.0];
    let mut matrix = rigid_inverse(&map_place(at, s.turn[1], beside));
    matrix[12] = -matrix[12];
    matrix[14] = -matrix[14];
    api.world_to_texture(WorldToTexture { page: MAP_PAGE, matrix, ..MAP_ASKED });
}

/// 100014a0's count: the map drawn on its frame.
pub(super) fn ask_map(s: &mut Hellfire, h: &mut Host) {
    let on = s.file.foe.as_ref().and_then(|f| f.map_on);
    if on == Some(s.frames)
        && let Some(api) = h.api.as_deref_mut()
    {
        map_asked(s, api);
    }
    s.frames += 1;
}

/// 10006c00: the middle the fire goes to, on its target's ground: in two battles one target's point 0x10, else the
/// middle of their places.
fn foe_middle(t: &Toolkit, h: &Host) -> Option<[f32; 4]> {
    let api = h.api.as_deref()?;
    let f = &t.frame.targets;
    let label = api.battle_label();
    let mut one = 0;
    let mut p = match ONE_TARGET.iter().position(|&l| l == label) {
        Some(k) => {
            if k == 0 {
                one = f.slots.iter().position(|&s| api.chr_id(s) == ITS_MONSTER).unwrap_or(0);
            }
            api.chr_point(f.handle(one as i32), 0x10)
        }
        None => targets_middle(t, h)?,
    };
    p[1] = api.chr_ground(f.handle(one as i32));
    p[3] = 1.0;
    Some(p)
}

impl Effect {
    /// 100057f0 with 100014f0, 10001b20 and 10001f40.
    pub(in super::super) fn hellfire_foe_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
    ) {
        od.ended = false;
        let Some(file) = hellfire_file(self.magic) else { return };
        let Some(foe) = file.foe.as_ref() else { return };
        let attacker = t.frame.targets.attacker_handle;
        let pieces = self.rock_pieces(file);
        let Some(middle) = foe_middle(t, h) else { return };
        let Some(api) = h.api.as_deref_mut() else { return };
        let p = api.chr_position(attacker);
        let ground = [p[0], p[1], p[2], 1.0];
        let (_, yaw) = way([middle[0] - p[0], 0.0, middle[2] - p[2]]);
        let mut s = Hellfire::new(file, api, t, pieces, yaw, ground);
        s.middle = middle;
        s.landing = ahead(ground, yaw, -60.0);
        s.camera_script = Script { pc: foe.camera, ..Script::default() };
        s.hold(api, attacker, ground);
        api.set_org(attacker, Some(s.held));
        if foe.map_on.is_none() {
            map_asked(&s, api);
        }
        api.display_set(4);
        if api.battle_label() == ONE_TARGET[0] {
            let y = self.space.f32(foe.lower[0]) - 5.0;
            for at in foe.lower {
                self.space.set_f32(at, y);
            }
        }
        hellfire_tasks(t, od, s);
    }

    /// The camera's timeline (100085d0's second call).
    pub(super) fn foe_camera_script(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        for turn in 0..2 {
            if let Some(s) = od.hellfire.as_mut() {
                std::mem::swap(&mut od.script, &mut s.camera_script);
            }
            if turn == 0 {
                self.step_overdrive_script(t, od, h);
            }
        }
    }

    /// One of the functions their timelines call.
    pub(in super::super) fn hellfire_foe_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: FoeStep,
    ) {
        let Some(mut s) = od.hellfire.take() else { return };
        match step {
            FoeStep::Shared(step) => self.hellfire_call(t, od, &mut s, h, step),
            FoeStep::Burst => {
                add_fade(t, od, fade([0xff, 0xff, 0xff, 0x80], [0xff, 0xff, 0xff, 0], 0, 0x10, 0));
                add_blur(&mut t.frame, od, [100, 0, 3, 100]);
                add_shake(t, od, [4.0, 2.0, 0.0], f32::from_bits(0x3caa_aaab), 0, 0x30);
                self.foe_sphere(t, &mut s, h);
                let m = s.middle;
                self.fire_part(t, h, 0, 4, 0.5, 0, [m[0], m[1] - 20.0, m[2], m[3]], [0.0, s.yaw]);
                if let Some(api) = h.api.as_deref_mut() {
                    for &slot in &t.frame.targets.slots {
                        api.damage_motion(slot, 6, 1);
                    }
                }
            }
            FoeStep::Sphere => self.foe_sphere(t, &mut s, h),
            FoeStep::Embers | FoeStep::LastEmbers => {
                if let Some(mut pool) = od.sprites.take() {
                    self.foe_embers(&mut pool, &s, step == FoeStep::LastEmbers, h);
                    od.sprites = Some(pool);
                }
            }
            FoeStep::Strike => self.foe_strike(t, od, h),
            FoeStep::LookAt { at, y } => {
                let mut seen = rot_y(&IDENTITY, s.yaw);
                seen[12..16].copy_from_slice(&s.ground);
                let p = apply4(&rigid_inverse(&seen), s.middle);
                for (c, v) in [p[0], y as f32, p[2]].into_iter().enumerate() {
                    self.space.set_f32(at + 4 * c as u32, v);
                }
            }
        }
        od.hellfire = Some(s);
    }

    /// The sphere of fire 60 over the middle.
    fn foe_sphere(&mut self, t: &mut Toolkit, s: &mut Hellfire, h: &mut Host) {
        let m = s.middle;
        s.above = [m[0], m[1] - 60.0, m[2], m[3]];
        self.fire_part(t, h, PART_PILLAR, 5, 0.15, 0, s.above, [0.0, s.yaw]);
    }

    /// 10003310: eight embers a frame thrown up out of the burst; 10005400: three a frame about it at the end.
    fn foe_embers(&mut self, pool: &mut SpritePool, s: &Hellfire, last: bool, h: &mut Host) {
        let shape = self.fire_shape(s.file.flame);
        for _ in 0..if last { 3 } else { 8 } {
            let Some(i) = pool.take() else { break };
            let mut e = pool.sprites[i];
            start_sprite(&mut e, shape, s.above);
            let m = rot_y(&IDENTITY, self.reel_random(h, PI));
            let away = self.reel_random(h, if last { 100.0 } else { 80.0 });
            let v = apply4(&m, [0.0, 0.0, away, 1.0]);
            for c in 0..3 {
                e.position[c] += v[c];
            }
            if last {
                e.position[1] += self.reel_random(h, 30.0) + 10.0;
                e.velocity[0] = self.reel_random(h, 0.1);
                e.velocity[1] = -self.reel_unit(h, 0.1);
                e.velocity[2] = self.reel_random(h, 0.1);
                e.angle = self.reel_random(h, PI);
                e.acceleration = [0.0, e.velocity[1] * -0.01, 0.0];
                e.scale = (self.reel_random(h, 0.2) + 1.0) * 0.1;
                (e.grow_to, e.grow_frames) = (0.0, 0x20);
                (e.life, e.fade_frames, e.faded) = (0x20, 0x10, -0x10);
            } else {
                e.position[1] += self.reel_random(h, 40.0);
                e.velocity[0] = (self.reel_unit(h, 0.01) + 0.03) * v[0];
                e.velocity[1] = -self.reel_unit(h, 5.0);
                e.velocity[2] = (self.reel_unit(h, 0.01) + 0.03) * v[2];
                e.angle = self.reel_random(h, PI);
                e.acceleration = [e.velocity[0] * -0.01, 0.1, e.velocity[2] * -0.01];
                e.scale = (self.reel_random(h, 0.2) + 1.0) * 0.15;
                (e.grow_to, e.grow_frames) = (0.5, 0x40);
                (e.life, e.fade_frames) = (0x40, 0x40);
            }
            e.colour_to[3] = 0;
            pool.sprites[i] = e;
        }
    }

    /// 10005120: three bursts on every target, the last with its hits; Ifrit let go, the others of its side shown.
    fn foe_strike(&mut self, t: &mut Toolkit, od: &mut OverdriveState, h: &mut Host) {
        let f = t.frame.targets.clone();
        for (i, &slot) in f.slots.iter().enumerate() {
            let handle = f.handle(i as i32);
            let Some(api) = h.api.as_deref_mut() else { return };
            let p = api.chr_point(handle, 0x11);
            let yaw = turned(api.chr_facing(handle));
            let mut delay = (api.effect_random() % 5) as i32;
            for k in 0..3 {
                let scale = (self.reel_random(h, 0.2) + 1.0) * 0.2;
                let n = self.fire_part(t, h, 0, 9, scale, delay, [p[0], p[1], p[2], 1.0], [0.0, yaw]);
                for (c, spread) in [20.0, 20.0, 10.0].into_iter().enumerate() {
                    t.frame.parts[n].origin[c] = self.reel_random(h, spread);
                }
                if k == 2 {
                    t.frame.parts[n].at_frame = Some(Callback::TargetHits);
                    t.frame.parts[n].value = u32::from(slot);
                }
                let more = h.api.as_deref_mut().map_or(0, |a| a.effect_random() % 10);
                delay += 5 + more as i32;
            }
        }
        let Some(api) = h.api.as_deref_mut() else { return };
        api.hold_body(f.attacker, false);
        if od.motions.mode == 0 {
            api.end_motion(f.attacker, 0);
        }
        od.motions.done = true;
        show_summoner(api, f.attacker, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_load() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        for (magic, file) in [(563, &FULL), (612, &SHORT)] {
            let bytes = std::fs::read(format!("{dir}/magicFiles/FFX/magic_{magic:04}.dll")).unwrap();
            let dll = aerugo_formats::magic::DllData::read(&bytes).unwrap();
            let e = Effect::load(magic, &dll).unwrap();
            assert!(e.missing.is_empty(), "{magic}: {:?}", e.missing);
            let list = e.space.u32(e.group + 0x10);
            assert!((0..=9).all(|k| e.space.u32(list + 4 * k) != 0), "{magic}");
            // Both timelines' functions are known.
            let foe = file.foe.as_ref().unwrap();
            for script in [file.script, foe.camera] {
                let mut at = script;
                loop {
                    let (op, f) = (e.space.u16(at), e.space.u32(at + 4));
                    at += match op {
                        0 | 16 | 23 => 4,
                        7 | 9 => {
                            assert!(f == 0 || FoeStep::of(f).is_some(), "{magic}: {f:#x}");
                            8
                        }
                        21 | 24..=27 | 45 => 8,
                        13 | 15 | 35 | 50 => 12,
                        30 | 31 => 16,
                        28 | 29 => 20,
                        12 => break,
                        _ => panic!("{magic}: opcode {op} at {at:#x}"),
                    };
                }
            }
            assert!(e.rock_pieces(file).iter().all(|p| p.middle[..3].iter().any(|v| *v != 0.0)));
        }
    }
}
