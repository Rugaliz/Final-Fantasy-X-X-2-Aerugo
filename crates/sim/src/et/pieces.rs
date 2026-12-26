//! ET opcode 82 (804270): a body's mesh broken into its triangles, each flying off, turning and falling by the numbers the
//! script gives, drawn in the body's own texture gone grey (a stone body shattered).

use super::ops::{en_index, op_random};
use crate::chr::elements::{Mat, apply4, mul};
use crate::chr::solid::Standing;
use crate::ppp::VuRand;

/// The triangles a broken body has at most.
const MOST: usize = 0x1000;

/// One triangle: its corners about its middle, how it flies.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    corners: [[f32; 4]; 3],
    uvs: [[f32; 2]; 3],
    life: i32,
    alpha: u8,
    /// Its way from the body's middle, how far along it is, its speed and that one's change.
    way: [f32; 3],
    far: f32,
    speed: f32,
    speeding: f32,
    /// Its turns (4096ths of a whole one) and what they change by.
    turns: [f32; 3],
    spin: [f32; 3],
    /// How far it fell, how fast, and that one's change.
    fallen: f32,
    falling: f32,
    pull: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Broken {
    texture: std::sync::Arc<str>,
    middle: [f32; 4],
    ground: f32,
    /// What the object's flags take once every piece is gone.
    pub over: u16,
    pieces: Vec<Piece>,
}

/// The pieces as drawn: places in the world, three corners a piece.
#[derive(Debug, Clone, PartialEq)]
pub struct PiecesDraw {
    pub object: u32,
    pub texture: std::sync::Arc<str>,
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colours: Vec<[f32; 4]>,
}

/// 802e20: the turn of a piece (its angles cut to whole 4096ths).
fn turned(angles: [f32; 3]) -> Mat {
    let sine = crate::traced_tables::sine();
    let at = |a: f32| {
        let k = a as i32 as u32;
        (sine[(k & 0xfff) as usize], sine[(k.wrapping_add(0x400) & 0xfff) as usize])
    };
    let [(sa, ca), (sb, cb), (sc, cc)] = angles.map(at);
    let mut m = [0.0; 16];
    m[0] = cc * cb;
    m[1] = sa * sb * cc + ca * sc;
    m[2] = sc * sa - ca * sb * cc;
    m[4] = -sc * cb;
    m[5] = cc * ca - sa * sb * sc;
    m[6] = sa * cc + ca * sb * sc;
    m[8] = sb;
    m[9] = -cb * sa;
    m[10] = ca * cb;
    m[15] = 1.0;
    m
}

impl Broken {
    /// opus_mdc_break_make: `body` the body's size, turn and place, `middle` its option point 0x10, `numbers` the
    /// script's (i16 from +0: the flags at the end; pairs of a base and a spread, / 256, for the speed, its change, the
    /// fall and its change; then the spreads of the three spins, the life and its spread).
    pub fn new(
        standing: &Standing,
        body: &Mat,
        middle: [f32; 4],
        ground: f32,
        numbers: [i16; 16],
        vu: &mut VuRand,
    ) -> Broken {
        let mut pieces = Vec::new();
        for part in &standing.parts {
            let mut bone = part.bone;
            for c in &mut bone[12..15] {
                *c *= 1000.0;
            }
            let m = mul(body, &bone);
            let mut round = m;
            round[12..16].copy_from_slice(&[0.0, 0.0, 0.0, 1.0]);
            for run in &part.runs {
                if pieces.len() + run.len() >= MOST {
                    continue;
                }
                for t in run {
                    let v =
                        t.vertices.map(|v| part.vertices.get(usize::from(v)).copied().unwrap_or([0.0; 4]));
                    let mean: [f32; 3] = std::array::from_fn(|c| (v[2][c] + v[0][c] + v[1][c]) / 3.0);
                    let at = apply4(&m, [mean[0], mean[1], mean[2], 1.0]);
                    let off: [f32; 3] = std::array::from_fn(|c| at[c] - middle[c]);
                    let far = f64::from(off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt() as f32;
                    let mut pair = |k: usize| {
                        let spread = op_random(vu, f32::from(numbers[k + 1]));
                        (spread + f32::from(numbers[k])) * 0.003_906_25
                    };
                    let (speed, speeding, falling, pull) = (pair(2), pair(4), pair(6), pair(8));
                    let spin = [11, 12, 13].map(|k| op_random(vu, f32::from(numbers[k])));
                    let life = en_index(vu, i32::from(numbers[15])) + 0x10 + i32::from(numbers[14]);
                    pieces.push(Piece {
                        corners: v
                            .map(|p| apply4(&round, [p[0] - mean[0], p[1] - mean[1], p[2] - mean[2], 1.0])),
                        uvs: t.uvs,
                        life: i32::from(life as u16),
                        alpha: 0x7f,
                        way: off.map(|c| c / far),
                        far,
                        speed,
                        speeding,
                        turns: [0.0; 3],
                        spin,
                        fallen: 0.0,
                        falling,
                        pull,
                    });
                }
            }
        }
        Broken { texture: standing.texture.clone(), middle, ground, over: numbers[0] as u16, pieces }
    }

    /// opus_mdc_break_draw: a step (unless paused) and the pieces as they are then; none once all are gone.
    pub fn step(&mut self, paused: bool, object: u32) -> Option<PiecesDraw> {
        if !paused {
            let mut left = 0;
            for p in &mut self.pieces {
                p.speed += p.speeding;
                p.far += p.speed;
                p.falling += p.pull;
                p.fallen += p.falling;
                for c in 0..3 {
                    p.turns[c] += p.spin[c];
                }
                p.life = (p.life - 1).max(0);
                left += i32::from(p.life > 0);
                p.alpha = (p.life * 8).min(0x80) as u8;
            }
            if left == 0 {
                return None;
            }
        }
        let mut out = PiecesDraw {
            object,
            texture: self.texture.clone(),
            positions: Vec::new(),
            uvs: Vec::new(),
            colours: Vec::new(),
        };
        for p in &mut self.pieces {
            let mut at: [f32; 3] = std::array::from_fn(|c| p.way[c] * p.far + self.middle[c]);
            at[1] += p.fallen;
            // (Back up off the ground.)
            if self.ground <= at[1] {
                p.falling = -p.falling;
            }
            if p.alpha == 0 {
                continue;
            }
            let mut m = turned(p.turns);
            m[12..15].copy_from_slice(&at);
            for c in p.corners {
                let v = apply4(&m, [c[0], c[1], c[2], 1.0]);
                out.positions.push([v[0], v[1], v[2]]);
                out.colours.push([0.75, 0.75, 0.75, f32::from(p.alpha) * 0.003_906_25]);
            }
            out.uvs.extend(p.uvs);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chr::elements::IDENTITY;
    use crate::chr::solid::{StandingPart, Triangle};

    /// A triangle off to the side flies further that way, sinks, fades and is gone at its life's end.
    #[test]
    fn a_piece_flies_and_goes() {
        let standing = Standing {
            texture: "t".into(),
            parts: vec![StandingPart {
                normals: Vec::new(),
                bone: IDENTITY,
                vertices: vec![[10.0, 0.0, 0.0, 1.0], [13.0, 0.0, 0.0, 1.0], [10.0, -3.0, 0.0, 1.0]],
                runs: vec![vec![Triangle { vertices: [0, 1, 2], normals: [0; 3], uvs: [[0.0; 2]; 3] }]],
            }],
        };
        let mut numbers = [0i16; 16];
        (numbers[0], numbers[2], numbers[8], numbers[14]) = (1, 0x100, 0x40, 4);
        let mut b =
            Broken::new(&standing, &IDENTITY, [0.0, 0.0, 0.0, 1.0], 1e9, numbers, &mut VuRand::default());
        let middle = |d: &PiecesDraw, c: usize| d.positions.iter().map(|p| p[c]).sum::<f32>() / 3.0;
        let first = b.step(false, 1).unwrap();
        assert_eq!(first.positions.len(), 3);
        let held = b.step(true, 1).unwrap();
        assert_eq!(held, first);
        let mut last = first.clone();
        for _ in 0..18 {
            last = b.step(false, 1).unwrap();
        }
        assert!(middle(&last, 0) > middle(&first, 0) + 15.0);
        assert!(middle(&last, 1) > middle(&first, 1) + 10.0);
        assert!(last.colours[0][3] < first.colours[0][3]);
        assert!(b.step(false, 1).is_none());
    }

    #[test]
    fn no_turn_is_no_turn() {
        assert_eq!(turned([0.0; 3]), IDENTITY);
    }
}
