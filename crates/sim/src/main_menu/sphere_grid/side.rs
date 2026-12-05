//! The panel at the side (a4fbe0): the character's portrait (sliding when the character changes), its plate with
//! the "S.Lv" picture, its name and the sphere levels left; on the left, or on the right while the camera is
//! near the grid's left edge, sliding between the two.

use super::{SphereGrid, hd};

/// A text the grid draws in its font layers: a line (shadowed, at a scale and alpha), right-aligned at `at`'s x
/// when `right`.
#[derive(Debug, Clone, PartialEq)]
pub struct GridText {
    pub bytes: Vec<u8>,
    pub at: [f32; 2],
    pub scale: f32,
    pub alpha: u8,
    pub right: bool,
    /// The font's colour (0 white, 1 grey) and the clip (x0, y0, x1, y1; TODrawScissorXYWH).
    pub colour: u8,
    pub clip: Option<[f32; 4]>,
}

/// The portraits' sheet (menu/D3D11/face_ply: four 100 × 100 faces a row on 512 × 256).
const FACE_SHEET: (f32, f32) = (512.0, 256.0);

impl SphereGrid {
    /// a45ab0: the plate (12288_19) at `x` and the "S.Lv" picture over it (the language's cell of 128 × 44).
    fn side_plate(&mut self, x: f32, language: u32) {
        let (cu, cv) = match language {
            1 | 0x12 => (1.0f32, 0.0f32),
            2 => (2.0, 0.0),
            3 => (1.0, 1.0),
            5 => (0.0, 1.0),
            _ => (0.0, 0.0),
        };
        let rgba = [0x80; 4];
        let corner = |x: f32, y: f32, u: f32, v: f32| hd::Corner { x, y, u, v, rgba };
        let (y0, y1) = (f32::from_bits(0x431c_629b), f32::from_bits(0x433d_82d8));
        let x1 = x + 85.333_336;
        self.hd.element(
            6,
            &[
                corner(x, y0, 0.0, 0.251_953_12),
                corner(x, y1, 0.0, 0.336_914_06),
                corner(x1, y0, 0.297_851_56, 0.251_953_12),
                corner(x1, y1, 0.297_851_56, 0.336_914_06),
            ],
            None,
        );
        let wide = if language == 0xb { 6.0 } else { 0.0 };
        let (x0, x1) = ((x + 8.533_334) - wide, x + 41.866_665 + wide);
        let (y0, y1) = (f32::from_bits(0x432c_f2ba), f32::from_bits(0x433c_5b06));
        let k = 0.000_976_562_5f32;
        let (u0, u1) = (cu * 128.0 * k, (cu + 1.0) * 128.0 * k);
        let (v0, v1) = (cv * 44.0 * k, (cv + 1.0) * 44.0 * k);
        self.hd.element(
            6,
            &[corner(x0, y0, u0, v0), corner(x0, y1, u0, v1), corner(x1, y0, u1, v0), corner(x1, y1, u1, v1)],
            None,
        );
    }

    /// TkMn2DrawCharFace(…, 6): a character's portrait at (x, y), 53.3 × 77 (kind 6's "face" sub-mesh).
    fn side_face(&mut self, chr: u8, x: f32, y: f32) {
        let cell = if chr == 6 && self.second_face { 7 } else { u32::from(chr) };
        let (cu, cv) = ((cell % 4 * 100) as f32, (cell / 4 * 100) as f32);
        let rgba = [0x80, 0x80, 0x80, i32::from(self.alpha)];
        let (u0, v0) = (cu / FACE_SHEET.0, cv / FACE_SHEET.1);
        let (u1, v1) = ((cu + 100.0) / FACE_SHEET.0, (cv + 100.0) / FACE_SHEET.1);
        let (x1, y1) = (x + 53.333_332, y + 77.037_04);
        let c = |x: f32, y: f32, u: f32, v: f32| hd::Corner { x, y, u, v, rgba };
        self.hd.element(
            6,
            &[c(x, y, u0, v0), c(x, y1, u0, v1), c(x1, y, u1, v0), c(x1, y1, u1, v1)],
            Some("face"),
        );
    }

    /// a461b0: the portrait at (x, y); for four frames after the character changes the one before stays and the
    /// new one slides in beside it.
    fn side_faces(&mut self, x: i32, y: i32) {
        let dx = match self.chr_turn {
            1 => Some(((i32::from(self.face_frame) * 0x5b) >> 2) - 0x50),
            2 => Some(0x50 - ((i32::from(self.face_frame) * 0x5b) >> 2)),
            _ => None,
        };
        if let Some(dx) = dx {
            self.face_frame = self.face_frame.wrapping_add(1);
            if self.face_frame < 5 {
                self.side_face(self.prev_chr, x as f32, y as f32);
                self.side_face(self.chr, (dx + x) as f32, y as f32);
                return;
            }
            self.chr_turn = 0;
        }
        self.side_face(self.chr, x as f32, y as f32);
    }

    /// One side's panel at `at` (the left's 0xa0 at rest, the right's 0).
    fn side_set(&mut self, at: i32, right: bool, language: u32, out: &mut Vec<GridText>) {
        self.side_plate((if right { at + 0x17c } else { at - 0x70 }) as f32, language);
        let face_x = if right { at + 0x18d } else { at - 0x5f };
        self.side_faces(face_x, 0x50);
        let c = usize::from(self.chr).min(6);
        let tw = self.name_text_widths[c];
        let name_x = if right { (at - tw / 2) + 0x1a6 } else { (at - tw / 2) - 0x46 };
        // a594c0: the name.
        out.push(GridText {
            bytes: self.names[c].clone(),
            at: [name_x as f32, 158.0],
            scale: 0.78,
            alpha: self.alpha,
            right: false,
            colour: 0,
            clip: None,
        });
        // 905660: the sphere levels left, ending at the plate's right.
        let levels = i32::from(self.chr_levels) - self.moves;
        let lx = if right { at + 0x1bd } else { at - 0x2f };
        out.push(GridText {
            bytes: crate::menu_text::digits(levels),
            at: [lx as f32, 172.0],
            scale: 0.8,
            alpha: 0x80,
            right: true,
            colour: 0,
            clip: None,
        });
    }

    /// a4fbe0: the panel, sliding when it changes sides (four frames).
    pub(super) fn draw_side(&mut self, language: u32) -> Vec<GridText> {
        let mut out = Vec::new();
        let sliding = self.side_sliding;
        let at = if !sliding {
            if self.side { 0 } else { 0xa0 }
        } else {
            let f = self.side_frame;
            let n = if self.side { 3 - i32::from(f) } else { i32::from(f) };
            self.side_frame = f.wrapping_add(1);
            if self.side_frame > 3 {
                self.side_sliding = false;
                self.side_frame = 0;
            }
            n * 0xa0 / 4 + 0x20
        };
        if !(self.side && !sliding) && at > 0 {
            self.side_set(at, false, language, &mut out);
        }
        if at <= 0x9f {
            self.side_set(at, true, language, &mut out);
        }
        out
    }
}
