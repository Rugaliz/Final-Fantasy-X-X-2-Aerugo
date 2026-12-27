//! 0348 Metamorphosis, out of the first of Yunalesca's shapes: the party out of sight, the ground dark under her, a flash; her old
//! shape flies to pieces (a model of its own, every triangle of it on a way of its own) while a light runs up the new one,
//! parts at five of its joints, the picture shaken; then the lights as they were. The first half of 0350
//! ([`super::metamorphosis`]).
//!
//! Decompile: work/decomp/magic0348.

use super::battle_magic::{Callback, Job, Toolkit};
use super::driver::{Effect, Host};
use super::metamorphosis::running_light;
use super::overdrives::{Fade, OverdriveState, Shake};
use super::relocate;
use super::sdk::TaskEnd;
use super::vfx::Texture;
use crate::chr::elements::{IDENTITY, Mat, apply4, mul, rot_x, rot_y};
use std::f32::consts::PI;

/// Its tasks: the timeline with the motions (kind 1), the light over the body and the pieces (0), the parts and the end (2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstJob {
    Timeline,
    Light,
    Pieces,
    Parts,
}

/// Its timeline's functions: 10006810, 10006c70, 10006ca0, 10006e40, 10006940, 100070b0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstStep {
    Dark,
    Break,
    Flash,
    Joints,
    Shake,
    LightsBack,
}

impl FirstStep {
    pub fn of(f: u32) -> Option<FirstStep> {
        Some(match f {
            0x1000_6810 => FirstStep::Dark,
            0x1000_6c70 => FirstStep::Break,
            0x1000_6ca0 => FirstStep::Flash,
            0x1000_6e40 => FirstStep::Joints,
            0x1000_6940 => FirstStep::Shake,
            0x1000_70b0 => FirstStep::LightsBack,
            _ => return None,
        })
    }
}

const SCRIPT: u32 = 0x1000_9830;
/// The file's sound that is streamed.
const STREAM: u32 = 1;
/// The particle records, their sizes and how far over the ground: at first, with the shake, at the end; at the joints.
const FIRST: (u32, f32, f32) = (0, 0.12, 1.5);
const SECOND: (u32, f32, f32) = (2, 0.24, 0.2);
const LAST: (u32, f32, f32) = (3, 0.28, 1.0);
const JOINT: (u32, f32) = (4, 0.12);
/// The joints' elements, and when each one's part goes to it (0x2d frames less).
const ELEMENTS: u32 = 0x1000_9174;
const FRAMES: u32 = 0x1000_989c;
const JOINTS: u32 = 5;
const JOINT_LEAD: i32 = 0x2d;
/// The light over the body: its texture, its frames, its strength at first.
const LIGHT_TEXTURE: u32 = 6;
const LIGHT: i32 = 0xfa;
const LIGHT_STRENGTH: i32 = 0x50;
/// The pieces' model (kind 4) and its size.
const MODEL_KIND: u32 = 4;
const MODEL_SIZE: f32 = 0.025;
/// The map's effects of this id are not drawn from the flash on.
const MAP_EFFECTS: i32 = 0x5a;
/// The body's effect level while it changes, and after.
const LEVELS: (u32, u32) = (0, 2);

/// 0348's own state: the light's frames left, the pieces, whether its timeline is over.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MetamorphosisFirst {
    light: i32,
    pieces: Option<Pieces>,
    pub(super) over: bool,
}

/// The old shape's model as loose triangles: by packet, each its texture and its triangles.
#[derive(Debug, Clone, PartialEq, Default)]
struct Pieces {
    packets: Vec<(Texture, Vec<Triangle>)>,
}

/// A triangle on its way (0x7c bytes at +0xd30): its corners about its middle, how far it has gone and how it turns.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Triangle {
    corners: [[f32; 3]; 3],
    uvs: [[f32; 2]; 3],
    middle: [f32; 3],
    way: [f32; 3],
    turn: [f32; 2],
    velocity: [f32; 3],
    pull: [f32; 3],
    spin: [f32; 2],
    spin_pull: [f32; 2],
    life: i32,
    left: i32,
}

/// The pieces as drawn (100058e0): by packet its texture, places, texture places, strengths, and the corners each triangle
/// names; and the model's matrix, which the world's goes through once more.
#[derive(Debug, Clone, PartialEq)]
pub struct TrianglesDraw {
    pub model: Mat,
    pub packets: Vec<TrianglePacket>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrianglePacket {
    pub texture: Texture,
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colours: Vec<[f32; 4]>,
    pub indices: Vec<u16>,
}

/// An angle past half a turn, once around less.
fn around(a: f32) -> f32 {
    if PI < a {
        a - 2.0 * PI
    } else if a < -PI {
        a + 2.0 * PI
    } else {
        a
    }
}

impl Triangle {
    /// A frame of its way; false once its life is over.
    fn step(&mut self) -> bool {
        if self.left < 1 {
            return false;
        }
        self.left -= 1;
        for c in 0..3 {
            self.velocity[c] += self.pull[c];
            self.way[c] += self.velocity[c];
        }
        for c in 0..2 {
            // (Its turn takes the spin twice.)
            self.spin[c] += self.spin_pull[c];
            self.turn[c] += self.spin[c];
            self.turn[c] = around(self.spin[c] + self.turn[c]);
        }
        true
    }

    fn matrix(&self) -> Mat {
        let mut m = rot_x(&rot_y(&IDENTITY, self.turn[1]), self.turn[0]);
        for c in 0..3 {
            m[12 + c] = self.middle[c] + self.way[c];
        }
        m[15] = 1.0;
        m
    }
}

impl Pieces {
    /// A frame of them all (100058e0), seen through `camera` (the view times the model's matrix); none once all are gone.
    fn step(&mut self, camera: &Mat) -> Option<Vec<TrianglePacket>> {
        let mut any = false;
        let packets = self.packets.iter_mut().map(|(texture, triangles)| {
            let n = triangles.len();
            let mut p = TrianglePacket {
                texture: *texture,
                positions: Vec::with_capacity(n * 3),
                uvs: Vec::with_capacity(n * 3),
                colours: Vec::with_capacity(n * 3),
                indices: Vec::with_capacity(n * 3),
            };
            for (k, t) in triangles.iter_mut().enumerate() {
                if !t.step() {
                    continue;
                }
                any = true;
                let m = mul(camera, &t.matrix());
                let alpha = (t.left * 0x80 / t.life) as f32 * 0.007_812_5;
                for (corner, uv) in t.corners.iter().zip(t.uvs) {
                    let [x, y, z, w] = apply4(&m, [corner[0], corner[1], corner[2], 1.0]);
                    p.positions.push([x / w * 16.0, y / w * 16.0, z / w * 16.0]);
                    p.uvs.push(uv);
                    p.colours.push([1.0, 1.0, 1.0, alpha]);
                }
                // The original numbers the corners by the triangle, though those gone have left none: from the first one
                // gone (its last ten frames, next to nothing left to see) each shows a later one's. The last name corners
                // never written; here those are nothing.
                p.indices.extend([0, 1, 2].map(|c| (k * 3 + c) as u16));
            }
            p.positions.resize(n * 3, [0.0; 3]);
            p.uvs.resize(n * 3, [0.0; 2]);
            p.colours.resize(n * 3, [0.0; 4]);
            p
        });
        let packets = packets.collect();
        any.then_some(packets)
    }
}

impl Effect {
    /// 10007490 with 10006600 and 10006790.
    pub(super) fn metamorphosis_first_set_up(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
    ) {
        self.metamorphosis_begin(t, od, h, STREAM, SCRIPT);
        od.metamorphosis_first = Some(Box::default());
        t.frame.tasks.add(1, Job::MetamorphosisFirst(FirstJob::Timeline));
        t.frame.tasks.add(1, Job::LightRamps);
        t.frame.tasks.add(2, Job::MetamorphosisFirst(FirstJob::Parts));
    }

    pub(super) fn metamorphosis_first_job(
        &mut self,
        t: &mut Toolkit,
        h: &mut Host,
        job: FirstJob,
    ) -> TaskEnd {
        match job {
            FirstJob::Timeline => {
                let Some(mut od) = t.overdrive.take() else { return TaskEnd::Free };
                let over = self.metamorphosis_run(t, &mut od, h);
                if over && let Some(m) = od.metamorphosis_first.as_mut() {
                    m.over = true;
                }
                t.overdrive = Some(od);
                if over { TaskEnd::Free } else { TaskEnd::Keep }
            }
            FirstJob::Light => {
                let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
                let (Some(hf), Some(m)) = (od.hue.as_mut(), od.metamorphosis_first.as_mut()) else {
                    return TaskEnd::Free;
                };
                if m.light < 1 {
                    return TaskEnd::Free;
                }
                m.light -= 1;
                let strength = m.light * LIGHT_STRENGTH / LIGHT;
                let scroll = hf.scroll_down();
                self.body_in_light(t, h, LIGHT_TEXTURE, running_light(scroll, strength));
                TaskEnd::Keep
            }
            FirstJob::Pieces => self.metamorphosis_pieces(t, h),
            FirstJob::Parts => {
                let none = self.toolkit_parts(t, h);
                let over = t
                    .overdrive
                    .as_ref()
                    .and_then(|od| od.metamorphosis_first.as_ref())
                    .is_some_and(|m| m.over);
                if none
                    && over
                    && let Some(api) = h.api.as_deref_mut()
                {
                    api.effect_done(t.id);
                }
                TaskEnd::Keep
            }
        }
    }

    /// 10006b40: the pieces a frame further, drawn; the task over once they are gone.
    fn metamorphosis_pieces(&mut self, t: &mut Toolkit, h: &mut Host) -> TaskEnd {
        let Some(od) = t.overdrive.as_mut() else { return TaskEnd::Free };
        let (Some(hf), Some(m)) = (od.hue.as_ref(), od.metamorphosis_first.as_mut()) else {
            return TaskEnd::Free;
        };
        let mut model = IDENTITY;
        for k in [0, 5, 10] {
            model[k] = MODEL_SIZE;
        }
        model[12..16].copy_from_slice(&[hf.place[0], hf.place[1] - 1.5, hf.place[2], hf.place[3]]);
        let camera = mul(&h.view, &model);
        let Some(packets) = m.pieces.as_mut().and_then(|p| p.step(&camera)) else {
            m.pieces = None;
            return TaskEnd::Free;
        };
        self.render.push(super::RenderCall::Triangles(Box::new(TrianglesDraw { model, packets })));
        TaskEnd::Keep
    }

    /// 10005360: the model's triangles, each with a way of its own.
    fn metamorphosis_break(&mut self, h: &mut Host) -> Pieces {
        let file = relocate::oef2_get(&self.space, self.layout.oef2, MODEL_KIND, 0);
        let mut packet = file + self.space.u32(file + 4);
        let vertices = file + self.space.u32(file + 8);
        let mut left = i32::from(self.space.u16(file + 0x10) as i16);
        let mut pieces = Pieces::default();
        while 0 < left {
            if self.space.u8(packet + 1) != 2 {
                log::error!("GAP: effect {}: a packet of its model is of another kind", self.magic);
                break;
            }
            let count = i32::from(self.space.u16(packet + 2) as i16);
            let texture = Texture::from_words(self.space.u32(packet + 8), self.space.u32(packet + 0xc));
            let mut record = packet + 0x10;
            let mut triangles = Vec::new();
            for _ in 0..count {
                triangles.push(self.metamorphosis_triangle(h, vertices, record));
                record += 0x20;
            }
            pieces.packets.push((texture, triangles));
            left -= count;
            packet = record;
        }
        pieces
    }

    fn metamorphosis_triangle(&mut self, h: &mut Host, vertices: u32, record: u32) -> Triangle {
        let m = &self.space;
        let at: [[f32; 3]; 3] = [0, 1, 2].map(|c| {
            let v = vertices + u32::from(m.u16(record + 0xc + 2 * c)) * 6;
            [0, 1, 2].map(|k| f32::from(m.u16(v + 2 * k) as i16))
        });
        let uvs = [0, 1, 2].map(|c| {
            let whole = |k: u32| f32::from(m.u16(record + 0x14 + 4 * c + k)) * 0.000_244_140_62;
            [whole(0), 1.0 - whole(2)]
        });
        let middle: [f32; 3] = std::array::from_fn(|k| (at[1][k] + at[0][k] + at[2][k]) / 3.0);
        let up = -(self.reel_random(h, 30.0) + 40.0);
        let pull = -((self.reel_random(h, f32::from_bits(0x3b23_d70a)) + 0.005) * up);
        let mut spin = [0.0; 2];
        for s in &mut spin {
            *s = self.reel_unit(h, f32::from_bits(0x3d23_d70a)) + 0.01;
        }
        for s in &mut spin {
            if h.crt.rand() & 1 == 0 {
                *s = -*s;
            }
        }
        let mut spin_pull = [0.0; 2];
        for (p, s) in spin_pull.iter_mut().zip(spin) {
            *p = -((self.reel_unit(h, f32::from_bits(0x3ba3_d70a)) + 0.005) * s);
        }
        let life = h.crt.rand() % 0xb + 0x32;
        Triangle {
            corners: at.map(|v| std::array::from_fn(|k| v[k] - middle[k])),
            uvs,
            middle,
            way: [0.0; 3],
            turn: [0.0; 2],
            velocity: [0.0, up, 0.0],
            pull: [0.0, pull, 0.0],
            spin,
            spin_pull,
            life,
            left: life,
        }
    }

    /// A part over the attacker's ground place, turned as it is.
    fn metamorphosis_part(&mut self, t: &mut Toolkit, od: &OverdriveState, h: &mut Host, p: (u32, f32, f32)) {
        let Some(hf) = od.hue.as_ref() else { return };
        let mut part = self.start_sdk_part(h, p.0, p.1, 0, None);
        part.offset = [hf.place[0], hf.place[1] - p.2, hf.place[2], hf.place[3]];
        part.turn[1] = hf.facing;
        t.frame.parts.push(part);
        t.frame.list_part(t.frame.parts.len() - 1);
    }

    pub(super) fn metamorphosis_first_step(
        &mut self,
        t: &mut Toolkit,
        od: &mut OverdriveState,
        h: &mut Host,
        step: FirstStep,
    ) {
        let body = t.frame.targets.attacker_handle;
        match step {
            FirstStep::Dark => {
                self.metamorphosis_part(t, od, h, FIRST);
                if let Some(l) = od.lights.as_mut() {
                    l.colours[3].set([0.0, 0.0, 0.0, 1.0], 0x1e);
                }
                self.add_light(t, 1.0, 0.5, 0x1e, 0);
            }
            FirstStep::Break => {
                let pieces = self.metamorphosis_break(h);
                if let Some(m) = od.metamorphosis_first.as_mut() {
                    m.pieces = Some(pieces);
                }
            }
            FirstStep::Flash => {
                if let Some(api) = h.api.as_deref_mut() {
                    api.hide_map_effects(MAP_EFFECTS);
                }
                od.fades.push(Fade {
                    from: [0xff, 0xff, 0xff, 0x80],
                    to: [0xff, 0xff, 0xff, 0],
                    delay: 0,
                    left: 0x1e,
                    frames: 0x1e,
                    hold: 0,
                    blend: 0x48,
                });
                t.frame.tasks.add(0, Job::Fade(od.fades.len() - 1));
                if let Some(hf) = od.hue.as_mut() {
                    hf.scroll = 0.0;
                }
                if let Some(m) = od.metamorphosis_first.as_mut() {
                    m.light = LIGHT;
                }
                t.frame.tasks.add(0, Job::MetamorphosisFirst(FirstJob::Light));
                t.frame.tasks.add(0, Job::MetamorphosisFirst(FirstJob::Pieces));
            }
            FirstStep::Joints => {
                let facing = od.hue.as_ref().map_or(0.0, |hf| hf.facing);
                for k in 0..JOINTS {
                    let element = self.space.u32(ELEMENTS + 4 * k);
                    let frame = self.space.u32(FRAMES + 4 * k) as i32 - JOINT_LEAD;
                    let there = Some(Callback::AtElement(element));
                    let mut p = self.start_sdk_part(h, JOINT.0, JOINT.1, frame, there);
                    p.turn[1] = facing;
                    t.frame.parts.push(p);
                    t.frame.list_part(t.frame.parts.len() - 1);
                }
                if let Some(l) = od.lights.as_mut() {
                    let turn = &mut l.turns[2];
                    (turn.current[0], turn.current[1]) = (f32::from_bits(0x4032_b8c3), 0.0);
                    turn.set([f32::from_bits(0x3f32_b8c0), 0.0, 0.0, 1.0], 100);
                    l.colours[0].set([0.0, 0.0, 0.0, 1.0], 0x1e);
                    l.colours[1].set([0.0, 0.0, 0.0, 1.0], 0x1e);
                    l.colours[2].set([1.5, 1.4, 1.3, 1.0], 100);
                }
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_chr_effect_level(body, LEVELS.0);
                }
            }
            FirstStep::Shake => {
                self.metamorphosis_part(t, od, h, SECOND);
                od.shakes.push(Shake {
                    x: [0.0, 0.2, 0.0],
                    y: [0.0, 5.0, 0.0],
                    t: 0.0,
                    step: f32::from_bits(0x3bea_0ea1),
                    delay: 0x1e,
                    frames: 0x8c,
                    flags: 3,
                });
                t.frame.tasks.add(1, Job::Shake(od.shakes.len() - 1));
            }
            FirstStep::LightsBack => {
                self.metamorphosis_part(t, od, h, LAST);
                if let Some(l) = od.lights.as_mut() {
                    l.back_over(0x50);
                }
                self.add_light(t, 0.5, 1.0, 0x50, 0);
                if let Some(api) = h.api.as_deref_mut() {
                    api.set_chr_effect_level(body, LEVELS.1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle(life: i32) -> Triangle {
        Triangle {
            corners: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            uvs: [[0.0; 2]; 3],
            middle: [0.0; 3],
            way: [0.0; 3],
            turn: [0.0; 2],
            velocity: [0.0, -40.0, 0.0],
            pull: [0.0, 0.2, 0.0],
            spin: [0.01, -0.02],
            spin_pull: [0.0; 2],
            life,
            left: life,
        }
    }

    #[test]
    fn a_triangle_rises_and_its_turn_takes_the_spin_twice() {
        let mut t = triangle(50);
        assert!(t.step());
        assert_eq!(t.way, [0.0, -39.8, 0.0]);
        assert_eq!(t.turn, [0.02, -0.04]);
        assert_eq!(t.left, 49);
    }

    #[test]
    fn the_pieces_end_with_the_last_and_keep_the_corners_numbers() {
        let mut p = Pieces { packets: vec![(Texture::from_words(0, 0), vec![triangle(1), triangle(2)])] };
        let first = p.step(&IDENTITY).unwrap();
        assert_eq!(first[0].indices, [0, 1, 2, 3, 4, 5]);
        assert_eq!(first[0].colours[3][3], 0.5);
        let second = p.step(&IDENTITY).unwrap();
        assert_eq!(second[0].indices, [3, 4, 5]);
        assert_eq!(second[0].positions.len(), 6);
        assert!(p.step(&IDENTITY).is_none());
    }

    #[test]
    fn the_file_loads_with_its_model_and_its_timeline_is_known() {
        let Ok(dir) = std::env::var("AERUGO_GAME_DIR") else { return };
        let file = std::fs::read(format!("{dir}/magicFiles/FFX/magic_0348.dll")).unwrap();
        let e = Effect::load(348, &aerugo_formats::magic::DllData::read(&file).unwrap()).unwrap();
        assert!(e.missing.is_empty(), "{:?}", e.missing);
        for record in [FIRST.0, SECOND.0, LAST.0, JOINT.0] {
            assert_ne!(e.space.u32(e.space.u32(e.group + 0x10) + record * 4), 0, "record {record}");
        }
        let steps = [7, 10, 12, 14, 17, 24].map(|n| FirstStep::of(e.space.u32(SCRIPT + 4 * n)));
        use FirstStep::{Break, Dark, Flash, Joints, LightsBack, Shake};
        assert_eq!(steps, [Dark, Break, Flash, Joints, Shake, LightsBack].map(Some));
        assert_eq!([0, 4].map(|k| e.space.u32(ELEMENTS + k)), [0x57, 0x67]);
        assert_eq!([0, 4].map(|k| e.space.u32(FRAMES + k)), [140, 159]);
        // Its model: every packet of textured triangles, their corners among the vertices.
        let file = relocate::oef2_get(&e.space, e.layout.oef2, MODEL_KIND, 0);
        let count = e.space.u16(file + 0x10) as i16;
        assert!(0 < count, "{count} triangles");
        assert_eq!(e.space.u8(file + e.space.u32(file + 4) + 1), 2);
    }
}
