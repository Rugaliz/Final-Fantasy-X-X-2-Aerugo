//! Photo mode (Aerugo's own): the game stands still, nothing of the interface is drawn, and the player flies the camera and
//! takes pictures.

use std::path::PathBuf;
use std::time::Instant;

use aerugo_debug_ui::egui::{self, Key};
use aerugo_platform::pads::{PadState, bit};
use glam::{Quat, Vec3};

/// The camera in the game's space (y down), and how the page about it stands.
#[derive(Debug, Default)]
pub struct Photo {
    /// The place, the direction it looks in and how far away what the scene's camera looked at is (the measure for its
    /// speed); none until the first picture tells where the scene's camera is.
    pose: Option<(Vec3, Vec3, f32)>,
    roll: f32,
    /// The lens against the scene's own: 1, less is nearer.
    zoom: f32,
    help_hidden: bool,
    /// A picture is wanted of the next frame.
    pub wanted: bool,
    /// What came of the last one, and when.
    said: Option<(String, Instant)>,
    buttons: u32,
}

const UP: Vec3 = Vec3::new(0.0, -1.0, 0.0);

impl Photo {
    pub fn new() -> Photo {
        Photo { zoom: 1.0, ..Photo::default() }
    }

    /// The camera of this frame, from the scene's own the first time: eye, focus, up, and the lens's half height.
    pub fn camera(&mut self, eye: [f32; 3], focus: [f32; 3], fov_y: f32) -> (Vec3, Vec3, Vec3, f32) {
        let (eye, focus) = (Vec3::from(eye), Vec3::from(focus));
        let (at, ahead, _) = *self.pose.get_or_insert_with(|| {
            let far = (focus - eye).length().max(1.0);
            (eye, (focus - eye).normalize_or(Vec3::Z), far)
        });
        let up = Quat::from_axis_angle(ahead, self.roll) * UP;
        let fov = 2.0 * ((fov_y * 0.5).tan() * self.zoom).atan();
        (at, at + ahead, up, fov.clamp(0.02, 2.6))
    }

    /// The camera moved: `shift` right, up and ahead, `turn` to the right and up (radians), each already for this frame.
    fn fly(&mut self, shift: Vec3, turn: [f32; 2]) {
        let Some((at, ahead, far)) = &mut self.pose else { return };
        let right = ahead.cross(UP).normalize_or(Vec3::X);
        let turned = Quat::from_axis_angle(UP, -turn[0]) * Quat::from_axis_angle(right, turn[1]) * *ahead;
        // (Not over the top: there right and left would change places.)
        if turned.cross(UP).length() > 0.05 {
            *ahead = turned.normalize_or(*ahead);
        } else {
            *ahead = (Quat::from_axis_angle(UP, -turn[0]) * *ahead).normalize_or(*ahead);
        }
        *at += (right * shift.x + UP * shift.y + *ahead * shift.z) * *far;
    }

    /// A frame's input; true when the player is done.
    pub fn frame(&mut self, ui: &egui::Ui, pad: &PadState, dt: f32) -> bool {
        let pressed = pad.buttons & !std::mem::replace(&mut self.buttons, pad.buttons);
        let held = |b: u32| pad.buttons & b != 0;
        let axis = |more: bool, less: bool| f32::from(u8::from(more)) - f32::from(u8::from(less));
        let (shift, turn, roll, lens, leave, take, help, reset) = ui.input(|i| {
            let on = |k: Key| i.key_down(k);
            let slow = if i.modifiers.shift { 0.2 } else { 1.0 };
            let x = axis(on(Key::D) || on(Key::ArrowRight), on(Key::A) || on(Key::ArrowLeft)) + pad.left[0];
            let z = axis(on(Key::W) || on(Key::ArrowUp), on(Key::S) || on(Key::ArrowDown)) + pad.left[1];
            let y = axis(on(Key::E) || held(bit::R2), on(Key::Q) || held(bit::L2));
            let drag = if i.pointer.primary_down() { i.pointer.delta() } else { egui::Vec2::ZERO };
            let size = i.content_rect().height().max(1.0);
            let look = 1.6 * self.zoom.min(1.0);
            let turn = [
                drag.x / size * look + pad.right[0] * look * dt,
                -drag.y / size * look + pad.right[1] * look * dt,
            ];
            (
                Vec3::new(x, y, z) * 0.7 * slow * dt,
                turn,
                axis(on(Key::C) || held(bit::R1), on(Key::Z) || held(bit::L1)) * dt * 0.6,
                i.smooth_scroll_delta().y / 400.0 + axis(held(bit::UP), held(bit::DOWN)) * dt,
                i.key_pressed(Key::Escape) || i.key_pressed(Key::F10) || pressed & bit::CANCEL != 0,
                i.key_pressed(Key::Enter) || i.key_pressed(Key::Space) || pressed & bit::CONFIRM != 0,
                i.key_pressed(Key::H) || pressed & bit::TRIANGLE != 0,
                i.key_pressed(Key::R) || pressed & bit::SQUARE != 0,
            )
        });
        self.fly(shift, turn);
        self.roll += roll;
        self.zoom = (self.zoom * (-lens).exp()).clamp(0.08, 2.0);
        self.wanted |= take;
        self.help_hidden ^= help;
        if reset {
            (self.pose, self.roll, self.zoom) = (None, 0.0, 1.0);
        }
        leave
    }

    /// The picture written (RGBA, `size` pixels) among the user's pictures.
    pub fn save(&mut self, pixels: &[u8], size: (u32, u32)) {
        let folder = aerugo_platform::pictures_dir().map(|d| d.join("Aerugo"));
        let folder = folder.unwrap_or_else(|| aerugo_platform::user_dir().join("pictures"));
        let written = write(&folder, pixels, size);
        self.said = Some(match written {
            Ok(p) => (format!("Saved: {}", p.display()), Instant::now()),
            Err(e) => (format!("The picture could not be written: {e}"), Instant::now()),
        });
    }

    pub fn paint(&self, ui: &egui::Ui, rect: egui::Rect) {
        let size = (rect.height() * 0.024).max(13.0);
        let font = egui::FontId::proportional(size);
        let mut lines = Vec::new();
        if let Some((said, at)) = &self.said
            && at.elapsed().as_secs_f32() < 4.0
        {
            lines.push(said.clone());
        }
        if !self.help_hidden {
            lines.push(
                "Photo mode    Enter / A: take the picture    H / Y: hide this    Esc / B: back".into(),
            );
            lines.push(
                "W A S D, Q E / left stick, L2 R2: move    mouse / right stick: look    wheel / d-pad: lens    \
                 Z C / L1 R1: tilt    R / X: reset"
                    .into(),
            );
        }
        let mut y = rect.bottom() - size;
        for line in lines.iter().rev() {
            let text = ui.painter().layout(
                line.clone(),
                font.clone(),
                egui::Color32::from_white_alpha(230),
                rect.width() - 2.0 * size,
            );
            y -= text.size().y;
            let at = egui::pos2(rect.left() + size, y);
            let plate =
                egui::Rect::from_min_size(at, text.size()).expand2(egui::vec2(size * 0.4, size * 0.15));
            ui.painter().rect_filled(plate, size * 0.25, egui::Color32::from_black_alpha(140));
            ui.painter().galley(at, text, egui::Color32::WHITE);
            y -= size * 0.4;
        }
    }
}

fn write(folder: &std::path::Path, pixels: &[u8], (w, h): (u32, u32)) -> Result<PathBuf, String> {
    let l = aerugo_platform::local_time(std::time::SystemTime::now()).ok_or("no time")?;
    let stamp =
        format!("{}-{:02}-{:02} {:02}.{:02}.{:02}", l.year, l.month, l.day, l.hour, l.minute, l.second);
    // (The picture's own see-through values mean nothing.)
    let solid: Vec<u8> = pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    let png = aerugo_formats::change::picture::png(w, h, &solid)?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let name =
        |k: u32| folder.join(if k == 0 { format!("{stamp}.png") } else { format!("{stamp} ({k}).png") });
    let to = (0..1000).map(name).find(|p| !p.exists()).ok_or("no free name")?;
    std::fs::write(&to, png).map_err(|e| e.to_string())?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_where_the_scenes_camera_is_and_flies() {
        let mut p = Photo::new();
        let (eye, focus) = ([10.0, -20.0, 5.0], [10.0, -20.0, 105.0]);
        let (at, ahead, up, fov) = p.camera(eye, focus, 0.8);
        assert_eq!((at, ahead - at, up), (Vec3::from(eye), Vec3::Z, UP));
        assert!((fov - 0.8).abs() < 1e-5);
        // Ahead by a tenth of the way to what was looked at; the scene's own camera no longer matters.
        p.fly(Vec3::new(0.0, 0.0, 0.1), [0.0; 2]);
        assert!((p.camera([0.0; 3], focus, 0.8).0 - Vec3::new(10.0, -20.0, 15.0)).length() < 1e-3);
        // Up is up, and a look far up stops short of the top.
        p.fly(Vec3::new(0.0, 0.1, 0.0), [0.0; 2]);
        assert!(p.camera(eye, focus, 0.8).0.y < -29.0);
        for _ in 0..100 {
            p.fly(Vec3::ZERO, [0.0, 0.1]);
        }
        let (at, ahead, ..) = p.camera(eye, focus, 0.8);
        let ahead = ahead - at;
        assert!(ahead.y < -0.9 && ahead.is_finite(), "{ahead}");
    }

    #[test]
    fn right_is_right_on_the_screen() {
        let mut p = Photo::new();
        p.camera([0.0; 3], [0.0, 0.0, 10.0], 0.8);
        p.fly(Vec3::ZERO, [0.3, 0.0]);
        let (at, ahead, up, _) = p.camera([0.0; 3], [0.0; 3], 0.8);
        // What is ahead now stood on the right half before: as the remaster's space shows it.
        let hd = |v: Vec3| Vec3::new(-v.x, -v.y, v.z);
        let view = glam::Mat4::look_at_rh(Vec3::ZERO, hd(Vec3::Z), Vec3::Y);
        assert!(view.transform_point3(hd(ahead - at)).x > 0.1, "{ahead}");
        assert_eq!(up, UP);
        let mut q = Photo::new();
        q.camera([0.0; 3], [0.0, 0.0, 10.0], 0.8);
        q.fly(Vec3::new(0.1, 0.0, 0.0), [0.0; 2]);
        assert!(view.transform_point3(hd(q.camera([0.0; 3], [0.0; 3], 0.8).0)).x > 0.1);
    }
}
