//! The effect view: an effect (ET opcode 39 7) can show the scene from its own eye and focus for a while instead
//! of the shown record's sides (7bbb10 on, 7bbb00 off), with its own screen distance and roll. The camera's
//! frame step takes the distance (7bea24) and the view is built from these vectors (7bc3d1); the records keep
//! running underneath.

use super::{CamMem, EFFECT_EYE, EFFECT_FOCUS, EFFECT_ROLL, EFFECT_UP, SIDE};

impl CamMem {
    /// 7bba70 (from the camera system's start): distance 1024, roll 0, eye and focus at the origin, up (0, −1),
    /// off.
    pub fn effect_view_reset(&mut self) {
        self.effect_distance = 1024.0;
        self.set_f32(EFFECT_ROLL, 0.0);
        self.set_vec4(EFFECT_FOCUS, [0.0; 4]);
        self.set_vec4(EFFECT_EYE, [0.0; 4]);
        self.set_vec4(EFFECT_UP, [0.0, -1.0, 0.0, 0.0]);
        self.effect_view = false;
    }

    /// 7bbb10(focus, eye, distance, roll): the effect view on; a vector not given keeps the one before.
    pub fn effect_view_set(
        &mut self,
        focus: Option<[f32; 4]>,
        eye: Option<[f32; 4]>,
        distance: f32,
        roll: f32,
    ) {
        self.effect_view = true;
        if let Some(v) = focus {
            self.set_vec4(EFFECT_FOCUS, v);
        }
        if let Some(v) = eye {
            self.set_vec4(EFFECT_EYE, v);
        }
        self.effect_distance = distance;
        self.set_f32(EFFECT_ROLL, roll);
    }

    /// 7bbb00: the effect view off.
    pub fn effect_view_off(&mut self) {
        self.effect_view = false;
    }

    /// MsCameraGetPosNow (7bd470(side, out)): the output (+0x20) of a side of the record the last stepped screen
    /// slot shows (record +0x50 + side · 0x61c).
    pub fn shown_output(&self, side: u32) -> [f32; 3] {
        self.vec3(self.screen_record + 0x30 + (side & 1) * SIDE + 0x20)
    }

    /// The effect view's eye, focus, up and roll (what 7c1be0 builds the view from while it is on).
    pub fn effect_view_vectors(&self) -> ([f32; 4], [f32; 4], [f32; 4], f32) {
        (self.vec4(EFFECT_EYE), self.vec4(EFFECT_FOCUS), self.vec4(EFFECT_UP), self.f32(EFFECT_ROLL))
    }
}
