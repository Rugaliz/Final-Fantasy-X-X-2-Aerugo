//! The remaster's broken screen (BrokenScreenEffect): the frame kept, cut into blocks that fall away, each with a
//! front showing the picture and a shine over it.

use crate::chr::elements::{IDENTITY, Mat};

/// Which of a block's two faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// The picture, lit.
    Front,
    /// The light's shine, added.
    Shine,
}

/// A corner: its place on the screen, its normal, its colour and its place in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vertex {
    pub place: [f32; 3],
    pub normal: [f32; 3],
    pub colour: [f32; 4],
    pub uv: [f32; 2],
}

/// One face of a block: its corners and the block's matrix (the normals turn by it).
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    pub vertices: Vec<Vertex>,
    pub turn: Mat,
}

impl Polygon {
    fn new(vertices: Vec<Vertex>) -> Polygon {
        Polygon { vertices, turn: IDENTITY }
    }

    /// The face's triangles (a block has six or eight corners).
    pub fn indices(&self) -> &'static [u16] {
        match self.vertices.len() {
            6 => &[0, 4, 1, 0, 1, 2, 0, 2, 3, 0, 3, 5, 0, 5, 4, 1, 4, 5, 5, 2, 1, 3, 2, 5],
            8 => &[
                0, 4, 6, 0, 6, 1, 0, 1, 2, 0, 2, 3, 1, 6, 7, 1, 7, 2, 4, 5, 7, 4, 7, 6, 0, 3, 4, 3, 5, 4, 3,
                2, 7, 3, 7, 5,
            ],
            _ => &[],
        }
    }
}

/// The effect's state.
#[derive(Debug, Clone, PartialEq)]
pub struct BrokenScreen {
    /// How often the frame shown was asked to be kept (a frame drawn that has not seen this number keeps the one
    /// before it).
    pub captures: u32,
    /// The blocks are drawn.
    pub active: bool,
    /// They stay drawn while nothing asks for them again.
    pub keep_frame: bool,
    /// The black behind the blocks, and their own colour.
    pub opacity: f32,
    pub light: [f32; 3],
    pub light_colour: [f32; 3],
    pub intensity: f32,
    /// The blocks' fronts and shines.
    pub blocks: Vec<[Polygon; 2]>,
}

impl Default for BrokenScreen {
    fn default() -> Self {
        BrokenScreen {
            captures: 0,
            active: false,
            keep_frame: false,
            opacity: 1.0,
            light: [0.0; 3],
            light_colour: [0.0; 3],
            intensity: 0.0,
            blocks: Vec::new(),
        }
    }
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let d = v.map(f64::from);
    let len = 1.0 / f64::from((d[1] * d[1] + d[2] * d[2] + d[0] * d[0]).sqrt() as f32);
    d.map(|x| (x * len) as f32)
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (a.map(f64::from), b.map(f64::from));
    (a[1] * b[1] + a[0] * b[0] + a[2] * b[2]) as f32
}

impl BrokenScreen {
    /// The blocks given back.
    pub fn reset(&mut self) {
        self.blocks.clear();
        self.opacity = 1.0;
    }

    pub fn add_block(&mut self, vertices: Vec<Vertex>) {
        self.blocks.push([Polygon::new(vertices.clone()), Polygon::new(vertices)]);
    }

    /// A face's corners and its block's matrix.
    pub fn place(&mut self, block: usize, face: Face, corners: &[([f32; 3], [f32; 3])], turn: &Mat) {
        let Some(b) = self.blocks.get_mut(block) else { return };
        let p = &mut b[usize::from(face == Face::Shine)];
        for (v, (place, normal)) in p.vertices.iter_mut().zip(corners) {
            v.place = *place;
            v.normal = *normal;
        }
        p.turn = *turn;
    }

    /// The corners lit (before a draw): the front by the light's angle, the shine by its reflection towards the
    /// eye; a corner off the screen or before it is clear.
    pub fn light_corners(&mut self) {
        let (light, colour, k) = (self.light, self.light_colour, self.intensity);
        for b in &mut self.blocks {
            for (face, p) in b.iter_mut().enumerate() {
                let t = p.turn;
                for v in &mut p.vertices {
                    let n = v.normal;
                    let turned = unit(std::array::from_fn(|i| {
                        (f64::from(n[1]) * f64::from(t[4 + i])
                            + f64::from(n[0]) * f64::from(t[i])
                            + f64::from(n[2]) * f64::from(t[8 + i])) as f32
                    }));
                    let to_light = unit(std::array::from_fn(|i| light[i] - v.place[i]));
                    let lit = dot(to_light, turned);
                    let c = if face == 0 {
                        let d = f64::from(lit.max(0.0));
                        let x = f64::from((f64::from(k) * (d * 8.0 + 0.5)) as f32) * 1.200_000_047_683_715_8;
                        [(x as f32).min(1.0); 3]
                    } else {
                        let twice = f64::from(lit) * 2.0;
                        let back = unit(std::array::from_fn(|i| {
                            ((f64::from(turned[i]) * twice) as f32) - to_light[i]
                        }));
                        let eye = unit(v.place.map(|x| -x));
                        let s = f64::from(dot(eye, back)).powf(4.0) as f32;
                        let s = (f64::from((f64::from(s) - 0.5) as f32) * 1.5) as f32;
                        let s = k * s.max(0.0);
                        colour.map(|c| (c * s).min(0.5))
                    };
                    let a = if (-1.0..=1.0).contains(&v.place[0]) && v.place[2] >= 0.0 { 1.0 } else { 0.0 };
                    v.colour = [c[0], c[1], c[2], a];
                }
            }
        }
    }
}
