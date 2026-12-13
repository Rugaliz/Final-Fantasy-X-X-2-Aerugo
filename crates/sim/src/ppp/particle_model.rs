//! The engine's particle-simulated models (rcbgPSim 91f7a0..91ffd0 over rcfxParticle 928600..9298e0): a model's
//! vertices as masses held by springs along its edges, nailed at up to two points (the ropes of pppDrawMdlPSim).
//! The arithmetic is the original's: sums and products in double, every stored value rounded to single.

use super::Space;
use crate::field::face::CrtRand;

type Vec3 = [f32; 3];

fn d(x: f32) -> f64 {
    f64::from(x)
}

/// 735100 / 74b670 / 710ea0 and their wrappers: the sum, difference and product with a number, each part rounded.
fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|k| (d(a[k]) + d(b[k])) as f32)
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|k| (d(a[k]) - d(b[k])) as f32)
}

fn times(a: Vec3, s: f32) -> Vec3 {
    std::array::from_fn(|k| (d(a[k]) * d(s)) as f32)
}

/// RcVec3fLength (921250).
fn length(v: Vec3) -> f32 {
    ((d(v[0]) * d(v[0]) + d(v[1]) * d(v[1])) + d(v[2]) * d(v[2])).sqrt() as f32
}

/// The springs (928ce0, rcfxSpringCalc 928aa0): the pairs they join and their lengths at rest.
#[derive(Debug, Clone, PartialEq)]
pub struct Springs {
    pub pairs: Vec<[u32; 2]>,
    pub rest: Vec<f32>,
    /// +0x28, +0x2c: the stiffness and the share of the speeds' difference taken off.
    pub stiffness: f32,
    pub damping: f32,
}

/// A nail (929100): its particles, where they stand from its middle, and where they are brought to.
#[derive(Debug, Clone, PartialEq)]
pub struct Nail {
    pub particles: Vec<u32>,
    pub rest: Vec<Vec3>,
    /// +0x2c: where its particles are now.
    pub now: Vec<Vec3>,
    /// +0x30: the time it was last brought on.
    pub time: f64,
    /// Which of the model's two points it hangs at.
    pub point: usize,
}

/// A wind (929850, 9296d0): a direction, and one added times a random share that goes to its next value in
/// `period`.
#[derive(Debug, Clone, PartialEq)]
pub struct Wind {
    pub direction: Vec3,
    pub gust: Vec3,
    /// +0x40; +0x48 and +0x50 the current change's start and end; +0x58 and +0x5c the shares there.
    pub period: f64,
    pub from_time: f64,
    pub to_time: f64,
    pub from: f32,
    pub to: f32,
}

/// What acts on the particles, in the order it was added (the nails after the rest: their +0x18 is 2).
#[derive(Debug, Clone, PartialEq)]
pub enum Force {
    Springs(Springs),
    /// 929360: the speeds times this taken off.
    Damp(f32),
    /// 929500.
    Gravity(Vec3),
    Wind(Wind),
    Nail(Nail),
}

impl Force {
    /// +0x18: the order forces act in.
    fn order(&self) -> i32 {
        if matches!(self, Force::Nail(_)) { 2 } else { 0 }
    }
}

/// A particle-simulated model (rcbgPSim's 0xb0 bytes and its particles).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleModel {
    /// The engine model it moves (+0x14's +0x14) and that model's scale (its +0xc0 / 10).
    pub model: u32,
    pub scale: f32,
    /// The draw flags its set-up gives it (its model's +0x20).
    pub flags: u32,
    pub places: Vec<Vec3>,
    pub speeds: Vec<Vec3>,
    pushes: Vec<Vec3>,
    pub forces: Vec<Force>,
    /// The particles' time, step and the time they are brought to.
    time: f64,
    step: f64,
    until: f64,
    /// +0x10 bit 0: both its points are set, the simulation runs; +0xa8 its time.
    pub running: bool,
    pub clock: f64,
    /// +0x4c, +0x8c: the two points; +0x9c, +0xa0: given; +0xa4: how many are still to be given.
    pub points: [Vec3; 2],
    given: [bool; 2],
    to_give: u32,
}

/// Rcfx's particle mass (+0x20).
const MASS: f32 = 0.1;

/// The bytes of a model primitive of each kind (91fa40 / 91fa47).
const PRIMITIVE: [u32; 8] = [0x14, 0x1c, 0x20, 0x28, 0x18, 0x20, 0x28, 0x30];

impl ParticleModel {
    /// 91fd00 / rcbgPSimCreate (91f9d0): the model's vertices at the scale as particles, a spring along each edge of
    /// its primitives.
    pub fn new(m: &Space, model: u32, scale: f32) -> ParticleModel {
        // (rcbgModelSetScale 928540 keeps ten times it; 928300 gives a tenth of that.)
        let scale = (d((d(scale) * 10.0) as f32) / 10.0) as f32;
        let count = (m.u16(model + 0x12) as i16).max(0) as u32;
        let vertices = model.wrapping_add(m.u32(model + 8));
        let places: Vec<Vec3> = (0..count)
            .map(|i| std::array::from_fn(|k| f32::from(m.u16(vertices + 6 * i + 2 * k as u32) as i16)))
            .map(|v| times(v, scale))
            .collect();
        let edges = edges(m, model);
        // Each edge marks the next one after it that joins the same two.
        let mut doubled = vec![false; edges.len()];
        for (i, e) in edges.iter().enumerate() {
            let same = |o: &[u32; 2]| e.contains(&o[0]) && e.contains(&o[1]);
            if let Some(j) = edges[i + 1..].iter().position(same) {
                doubled[i + 1 + j] = true;
            }
        }
        let pairs: Vec<[u32; 2]> =
            edges.iter().zip(&doubled).filter(|(_, doubled)| !**doubled).map(|(e, _)| *e).collect();
        let rest = pairs.iter().map(|&[a, b]| length(sub(places[a as usize], places[b as usize]))).collect();
        ParticleModel {
            model,
            scale,
            flags: 0,
            speeds: vec![[0.0; 3]; places.len()],
            pushes: vec![[0.0; 3]; places.len()],
            places,
            forces: vec![Force::Springs(Springs { pairs, rest, stiffness: 0.8, damping: 0.4 })],
            time: 0.0,
            step: 0.03,
            until: 0.0,
            running: false,
            clock: 0.0,
            points: [[0.0; 3]; 2],
            given: [false; 2],
            to_give: 0,
        }
    }

    /// RcfxParticleAddForce (928660): before the first force of a higher order.
    pub fn add(&mut self, force: Force) {
        let at = self.forces.iter().position(|f| force.order() < f.order()).unwrap_or(self.forces.len());
        self.forces.insert(at, force);
    }

    /// 91fef0: the simulation starts when this many points have been given.
    pub fn wait_for(&mut self, points: u32) {
        self.to_give = points;
    }

    /// RcbgPSimAddNail (91f850): the particles nailed to a point, which starts at their middle (they are then
    /// counted from it).
    pub fn nail(&mut self, point: usize, particles: &[u32]) {
        let mut middle = [0.0; 3];
        for &i in particles {
            middle = add(middle, self.places[i as usize]);
        }
        let share = (1.0 / d(particles.len() as f32)) as f32;
        middle = times(middle, share);
        let mut rest = Vec::with_capacity(particles.len());
        for &i in particles {
            let p = &mut self.places[i as usize];
            *p = sub(*p, middle);
            rest.push(*p);
        }
        // (Any point but the first is the second.)
        let point = point.min(1);
        self.points[point] = middle;
        self.add(Force::Nail(Nail {
            particles: particles.to_vec(),
            now: vec![[0.0; 3]; particles.len()],
            rest,
            time: 0.0,
            point,
        }));
    }

    /// Yn_PSimSetPos (919f10, 91ff10): point 0 or 1 at `place`; the simulation starts once the nails' points have
    /// been given.
    pub fn set_point(&mut self, point: usize, place: Vec3) {
        if point > 1 {
            return;
        }
        self.points[point] = place;
        if self.given[point] {
            return;
        }
        self.given[point] = true;
        if self.to_give != 0 {
            self.to_give -= 1;
            if self.to_give == 0 {
                self.start();
            }
        }
    }

    /// RcbgPSimSetPos (91ffb0): the forces' set-up (928970: each nail's particles counted and placed, 929190), the
    /// speeds cleared; the simulation runs.
    fn start(&mut self) {
        for f in &mut self.forces {
            if let Force::Nail(n) = f {
                let at = self.points[n.point];
                for (k, &i) in n.particles.iter().enumerate() {
                    n.rest[k] = self.places[i as usize];
                    n.now[k] = nailed(n.rest[k], at);
                }
                n.time = self.time;
            }
        }
        self.speeds.fill([0.0; 3]);
        self.running = true;
    }

    /// 91fe70: the particles brought to the clock's time (which then goes on by half a second), and the model's
    /// vertices written from them.
    pub fn update(&mut self, m: &mut Space, crt: &mut CrtRand) {
        if self.running {
            self.bring_to(self.clock, crt);
            self.clock += 0.5;
        }
        let vertices = self.model.wrapping_add(m.u32(self.model + 8));
        let share = (1.0 / d(self.scale)) as f32;
        for (i, p) in self.places.iter().enumerate() {
            for (k, v) in times(*p, share).into_iter().enumerate() {
                // (__ftol2, its low half.)
                m.set_u16(vertices + 6 * i as u32 + 2 * k as u32, v as i32 as u16);
            }
        }
    }

    /// RcfxParticleSetTime (928a60).
    fn bring_to(&mut self, until: f64, crt: &mut CrtRand) {
        self.until = until;
        while self.time < until {
            self.advance(crt);
            self.time += self.step;
        }
    }

    /// 928710: one step: what acts on the particles, then their speeds and places.
    fn advance(&mut self, crt: &mut CrtRand) {
        let step = self.step as f32;
        self.pushes.fill([0.0; 3]);
        let mut forces = std::mem::take(&mut self.forces);
        for f in &mut forces {
            match f {
                Force::Springs(s) => s.act(self),
                Force::Damp(share) => {
                    for (push, speed) in self.pushes.iter_mut().zip(&self.speeds) {
                        *push = sub(*push, times(*speed, *share));
                    }
                }
                Force::Gravity(g) => {
                    let pull = times(*g, MASS);
                    for push in &mut self.pushes {
                        *push = add(*push, pull);
                    }
                }
                Force::Wind(w) => {
                    let _ = w.now(self.time, crt);
                    static ONCE: std::sync::Once = std::sync::Once::new();
                    ONCE.call_once(|| {
                        log::error!(
                            "GAP: a particle model's wind acts along the particles' +0x28 vectors, which nothing sets"
                        );
                    });
                }
                Force::Nail(n) => {
                    let at = self.points[n.point];
                    let share = ((self.time - n.time) / (self.until - n.time)) as f32;
                    n.time = self.time;
                    for (k, &i) in n.particles.iter().enumerate() {
                        let way = times(sub(nailed(n.rest[k], at), n.now[k]), share);
                        n.now[k] = add(n.now[k], way);
                        self.places[i as usize] = n.now[k];
                        self.pushes[i as usize] = [0.0; 3];
                    }
                }
            }
        }
        self.forces = forces;
        let share = (d(step) / d(MASS)) as f32;
        for ((place, speed), push) in self.places.iter_mut().zip(&mut self.speeds).zip(&self.pushes) {
            *speed = add(*speed, times(*push, share));
            *place = add(*place, times(*speed, step));
        }
        // (The step is kept as the single it was used as.)
        self.step = d(step);
    }
}

/// RcVec3fMulMat4f (921300) by a nail's matrix: no turn, its point's place.
fn nailed(v: Vec3, at: Vec3) -> Vec3 {
    add(v, at)
}

impl Springs {
    /// RcfxSpringCalc (928aa0).
    fn act(&self, p: &mut ParticleModel) {
        for (&[a, b], &rest) in self.pairs.iter().zip(&self.rest) {
            let (a, b) = (a as usize, b as usize);
            let way = sub(p.places[b], p.places[a]);
            let least = (d(rest) / 1000.0) as f32;
            let mut long = length(way);
            if least > long {
                long = least;
            }
            let share = (1.0 / d(long)) as f32;
            let pull = ((d(long) - d(rest)) * d(self.stiffness)) as f32;
            for k in 0..3 {
                let along = (d(way[k]) * d(share) * d(pull)) as f32;
                let speeds = d(p.speeds[b][k]) - d(p.speeds[a][k]);
                let push = (speeds * d(self.damping) + d(along)) as f32;
                p.pushes[a][k] = (d(push) + d(p.pushes[a][k])) as f32;
                p.pushes[b][k] = (d(p.pushes[b][k]) - d(push)) as f32;
            }
        }
    }
}

impl Wind {
    pub fn new(direction: Vec3, gust: Vec3, period: f32) -> Wind {
        Wind { direction, gust, period: d(period), from_time: 0.0, to_time: 0.0, from: 0.0, to: 0.0 }
    }

    /// The wind at a time (9296d0's first half).
    fn now(&mut self, time: f64, crt: &mut CrtRand) -> Vec3 {
        if self.to_time < time {
            self.from_time = self.to_time;
            self.from = self.to;
            self.to_time += self.period;
            let drawn = crt.rand() as f32;
            self.to = (1.0 - d(drawn) / 32767.0 * 2.0) as f32;
        }
        let t = (time - self.from_time) / self.period;
        let eased = (t * t * (3.0 - t * 2.0)) as f32;
        let share = ((d(self.to) - d(self.from)) * d(eased) + d(self.from)) as f32;
        add(self.direction, times(self.gust, share))
    }
}

/// The edges of the model's primitives (91f9d0): three of a triangle, four of a quad's outline.
fn edges(m: &Space, model: u32) -> Vec<[u32; 2]> {
    let mut edges = Vec::new();
    let mut header = model.wrapping_add(m.u32(model + 4));
    loop {
        let kind = m.u8(header + 1);
        if kind == 0xff {
            return edges;
        }
        let Some(&size) = PRIMITIVE.get(usize::from(kind)) else {
            log::error!("GAP: a particle model's primitive of kind {kind}");
            return edges;
        };
        let mut at = header + 0x10;
        for _ in 0..(m.u16(header + 2) as i16).max(0) {
            let corner = |o: u32| u32::from(m.u16(at + o));
            let around: &[u32] = if kind < 4 { &[0xc, 0xe, 0x10] } else { &[0x10, 0x12, 0x16, 0x14] };
            for (k, &o) in around.iter().enumerate() {
                edges.push([corner(o), corner(around[(k + 1) % around.len()])]);
            }
            at += size;
        }
        header = at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ppp::Region;

    /// The ribbon of re/tools/emu/sea_ropes.py: five rows of two vertices, four quads and a doubled triangle.
    fn ribbon() -> Space {
        let mut bytes = vec![0u8; 0x20];
        bytes[4..8].copy_from_slice(&0x20u32.to_le_bytes());
        let header = |kind: u8, n: i16| {
            let mut h = [0u8; 0x10];
            h[1] = kind;
            h[2..4].copy_from_slice(&n.to_le_bytes());
            h
        };
        bytes.extend(header(6, 4));
        for row in 0..4u16 {
            bytes.extend([0x80; 16]);
            for k in 0..4 {
                bytes.extend((2 * row + k).to_le_bytes());
            }
            bytes.extend([0; 16]);
        }
        bytes.extend(header(2, 1));
        bytes.extend([0x80; 12]);
        for k in [0u16, 1, 3] {
            bytes.extend(k.to_le_bytes());
        }
        bytes.extend([0; 14]);
        bytes.extend([0xff; 0x10]);
        let vertices = bytes.len() as u32;
        bytes[8..12].copy_from_slice(&vertices.to_le_bytes());
        bytes[0x12..0x14].copy_from_slice(&10i16.to_le_bytes());
        for row in 0..5i16 {
            for x in 0..2 {
                for v in [x * 37 - 20, row * 11 - 9 * x, 100 * row - 210] {
                    bytes.extend(v.to_le_bytes());
                }
            }
        }
        let mut m = Space::default();
        m.regions.push(Region { base: 0x1000, bytes });
        m
    }

    /// Six frames against the original run offline (re/tools/emu/sea_ropes.py): the points given from the
    /// second on.
    #[test]
    fn ropes_match_the_original() {
        let mut m = ribbon();
        let mut p = ParticleModel::new(&m, 0x1000, 0.0123);
        p.wait_for(2);
        p.nail(0, &[0, 1]);
        p.nail(1, &[8, 9]);
        p.add(Force::Damp(0.05));
        p.add(Force::Gravity([0.0, 1.0, -0.1]));
        let want: [(usize, [[u32; 3]; 10]); 3] = [
            (
                0,
                [
                    [3194553054, 1029879470, 0],
                    [1047069406, 3177363118, 0],
                    [3195791212, 1040878613, 3215798042],
                    [1045831247, 1019839984, 3215798042],
                    [3195791212, 1049267221, 3187402604],
                    [1045831247, 1042529491, 3187402604],
                    [3195791212, 1053807136, 1066250797],
                    [1045831247, 1050092660, 1066250797],
                    [3194553054, 1029879472, 0],
                    [1047069406, 3177363120, 0],
                ],
            ),
            (
                2,
                [
                    [1061535560, 1057109599, 3212836864],
                    [1067262044, 1053540115, 3212836864],
                    [3192332308, 1038266026, 3214774577],
                    [1045478376, 3175457962, 3215193837],
                    [1040243892, 1037232607, 1049721800],
                    [1058129513, 3164559202, 1049281388],
                    [1061744378, 3191908131, 1073888429],
                    [1067346982, 3197783660, 1073875725],
                    [1081092132, 3220761162, 1083199980],
                    [1082565696, 3221457627, 1083199980],
                ],
            ),
            (
                5,
                [
                    [1061535560, 3201766240, 3212836864],
                    [1067262044, 3204964486, 3212836864],
                    [1056358669, 3195782034, 1049273210],
                    [1059395939, 3205101689, 1027276181],
                    [1070973449, 3205883095, 1071175130],
                    [1073897624, 3208977513, 1070116782],
                    [1077947161, 3213985139, 1078229840],
                    [1079756515, 3215095154, 1078019006],
                    [1084757010, 3220761162, 1081123799],
                    [1085711424, 3221457627, 1081123799],
                ],
            ),
        ];
        let mut crt = CrtRand::default();
        for f in 0..6usize {
            if f > 0 {
                let t = f as f32;
                p.set_point(1, [3.0 + t * 0.5, -2.0, 5.0 - t * 0.25]);
                p.set_point(0, [1.0, (0.5 * f64::from(t).sin()) as f32, -1.0]);
            }
            p.update(&mut m, &mut crt);
            if let Some((_, places)) = want.iter().find(|w| w.0 == f) {
                let got: Vec<[u32; 3]> = p.places.iter().map(|v| v.map(f32::to_bits)).collect();
                assert_eq!(got, places, "frame {f}");
            }
        }
        let vertices = 0x1000 + m.u32(0x1008);
        let written: Vec<i16> = (0..30).map(|k| m.u16(vertices + 2 * k) as i16).collect();
        assert_eq!(
            written,
            [
                62, -34, -81, 99, -43, -81, 39, -19, 22, 52, -43, 3, 135, -47, 137, 165, -62, 127, 244, -92,
                249, 279, -103, 245, 427, -158, 305, 464, -167, 305
            ]
        );
    }
}
