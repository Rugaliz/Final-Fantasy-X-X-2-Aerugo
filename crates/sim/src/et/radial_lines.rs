//! The remaster's blur of a boss's transition (BlurEffect): the picture drawn over itself growing, with lines of it
//! running out from the middle.

/// The screen the lines come from the edges of: one a point of its border.
const SIZE: (usize, usize) = (1280, 720);

/// A line: how far it has run from the edge to the middle and its step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub run: f32,
    pub step: f32,
    /// How much of its colours shows.
    pub show: f32,
}

/// A layer: its colour (with its weight) and how much the picture grows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layer {
    pub colour: [f32; 4],
    pub scale: [f32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct RadialLines {
    pub on: bool,
    /// The times it was asked for: a frame drawn that has not seen this number fills its buffers anew.
    pub starts: u32,
    pub time: f32,
    /// What goes into the gathered picture, the lines, and the last picture over them.
    pub layers: [Layer; 3],
    pub lines: Vec<Line>,
    pub colour: [f32; 3],
    /// The lines' weights in the middle and at the edge.
    pub weights: [f32; 2],
}

impl Default for RadialLines {
    fn default() -> Self {
        let layer = Layer { colour: [1.0; 4], scale: [1.0; 2] };
        // (The original draws the steps from the C library's rand, as it starts.)
        let mut seed = 1u32;
        let mut rand = || {
            seed = seed.wrapping_mul(214_013).wrapping_add(2_531_011);
            (seed >> 16 & 0x7fff) as f32
        };
        let lines = (0..2 * (SIZE.0 + SIZE.1))
            .map(|_| Line { run: 0.0, step: (rand() / 32767.0) * 0.001 * 2.0 - 0.001 + 0.002, show: 1.0 })
            .collect();
        RadialLines {
            on: false,
            starts: 0,
            time: 0.0,
            layers: [layer; 3],
            lines,
            colour: [1.0; 3],
            weights: [1.0; 2],
        }
    }
}

/// A line's corners: the middle and its edge point (place and colour), and their places in the picture.
pub type LineCorners = ([[f32; 3]; 2], [[f32; 4]; 2], [[f32; 2]; 2]);

impl RadialLines {
    /// graphicBrokenScreenReset's activation.
    pub fn start(&mut self) {
        self.on = true;
        self.starts = self.starts.wrapping_add(1);
        self.time = 0.0;
    }

    /// The frame's step: the layers by the time.
    pub fn step(&mut self) {
        if !self.on {
            return;
        }
        self.time = (f64::from(self.time) + 0.098) as f32;
        let t = self.time;
        let late = t - 4.0;
        let fading = (1.2 - t * 0.075).min(0.99);
        let (first, last, grow, last_grow) = if t >= 4.0 {
            (
                (late * 0.2 + 0.9).min(1.0),
                (0.9 - late * 0.1).max(0.6),
                late * 0.0025 + 1.03,
                late * 0.0035 + 1.05,
            )
        } else {
            let turn = |v: f32, d: f64| (f64::from(v) % d) as f32 + 1.0;
            (fading, fading, turn(t * 0.0075, 0.03), turn(t * 0.0125, 0.05))
        };
        self.layers[0].colour[3] = first;
        self.layers[0].scale = [grow; 2];
        self.layers[2].colour[3] = last;
        self.layers[2].scale = [last_grow; 2];
        if t > 10.0 {
            self.on = false;
        }
    }

    /// The lines' step (the script's, while it is not paused), with their colour and weights.
    pub fn lines_step(&mut self, paused: bool, colour: [f32; 3], weights: [f32; 2]) {
        self.colour = colour;
        self.weights = weights;
        for l in &mut self.lines {
            if !paused {
                l.run += l.step;
            }
            if l.run > 0.3 {
                let t = (l.run - 0.3) / l.step;
                if t < 16.0 {
                    l.show = (128.0 - t * 8.0) * 0.007_812_5;
                } else {
                    l.run = 0.0;
                    l.show = 0.0;
                }
            } else {
                let t = l.run / l.step;
                l.show = if t >= 16.0 { 1.0 } else { t * 8.0 * 0.007_812_5 };
            }
        }
    }

    /// The lines' corners, round the screen's edge.
    pub fn corners(&self) -> impl Iterator<Item = LineCorners> + '_ {
        let (w, h) = SIZE;
        self.lines.iter().enumerate().map(move |(i, l)| {
            let along = |k: usize, n: usize| k as f32 / n as f32;
            let back = |k: usize, n: usize| (n - k) as f32 - 1.0;
            let (x, y, u, v) = if i < w {
                (along(i, w) * 2.0 - 1.0, -1.0, along(i, w), 0.0)
            } else if i < w + h {
                let k = i - w;
                (1.0, along(k, h) * 2.0 - 1.0, 1.0, along(k, h))
            } else if i < 2 * w + h {
                let k = i - w - h;
                (back(k, w) / w as f32 * 2.0 - 1.0, 1.0, 1.0 - along(k, w), 1.0)
            } else {
                let k = i - 2 * w - h;
                (-1.0, back(k, h) / h as f32 * 2.0 - 1.0, 0.0, 1.0 - along(k, h))
            };
            let rgb = self.colour;
            let c = |weight: f32| [rgb[0], rgb[1], rgb[2], (l.show * weight).min(1.0)];
            let run = |edge: f32| edge - (edge - 0.5) * l.run;
            (
                [[0.0, 0.0, 1.0], [x, y, 1.0]],
                [c(self.weights[0]), c(self.weights[1])],
                [[0.5, 0.5], [run(u), run(v)]],
            )
        })
    }
}
