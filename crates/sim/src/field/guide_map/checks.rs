//! The camera, the frame, the grid, the markers, the doors and the unexplored ground against the original's
//! rcbgGuideUpdateEx run offline (checks.txt: re/tools/emu/guide_map.py --text).

use super::camera::{Camera, Surroundings, camera};
use super::draw::{self, Margins, Shapes, Texture};
use super::markers::{self, Look, Marker};
use super::model::Model;
use super::{fog, markers::PLAYER};
use crate::chr::elements::{IDENTITY, mul, vu0_inverse};

/// A line's numbers after its name.
fn numbers(line: &str) -> Vec<f32> {
    line.split_whitespace().skip(1).map(|w| w.parse().unwrap()).collect()
}

fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect()
}

/// How far two values are apart, in steps of the larger one's last place.
fn apart(a: f32, b: f32) -> f32 {
    if a == b { 0.0 } else { (a - b).abs() / (a.abs().max(b.abs()) * f32::EPSILON) }
}

fn close(what: &str, ours: &[f32], theirs: &[f32], steps: f32) {
    assert_eq!(ours.len(), theirs.len(), "{what}");
    for (k, (a, b)) in ours.iter().zip(theirs).enumerate() {
        assert!(
            apart(*a, *b) <= steps || (a - b).abs() < 1e-7,
            "{what} [{k}]: {a} for {b}\n{ours:?}\n{theirs:?}"
        );
    }
}

#[test]
fn as_the_original_draws_it() {
    let cases: Vec<&str> = include_str!("checks.txt").split("case ").filter(|c| !c.is_empty()).collect();
    assert_eq!(cases.len(), 7);
    for (n, text) in cases.iter().enumerate() {
        let lines: Vec<&str> = text.lines().collect();
        let named = |name: &str| -> Vec<&str> {
            lines.iter().filter(|l| l.split(' ').next() == Some(name)).copied().collect()
        };
        let one = |name: &str| numbers(named(name)[0]);
        let head = numbers(&format!("case {}", lines[0]));
        let (size, centre) = (head[0] as i32, (head[1] as i32, head[2] as i32));
        let (alpha, frames) = (head[10] as i32, head[11] as i32);
        let vec4 = |name: &str| -> [f32; 4] { one(name).try_into().unwrap() };
        let mut local = IDENTITY;
        (local[0], local[5], local[10]) = (head[12], head[12], head[12]);
        let model =
            Model { flags: 6, min: vec4("min"), max: vec4("max"), local, triangles: Vec::new(), drawn: true };
        let mut kept = Vec::new();
        let listed: Vec<Marker> = named("marker")
            .into_iter()
            .enumerate()
            .map(|(i, line)| {
                let v = numbers(line);
                kept.push(v[10]);
                Marker {
                    worker: i,
                    flags: v[0] as u32,
                    drawn_as: None,
                    pos: [v[1], v[2], v[3]],
                    facing: v[4],
                    ends: [[v[5], 0.0, v[6]], [v[7], 0.0, v[8]]],
                    line: v[9] != 0.0,
                }
            })
            .collect();
        let around = Surroundings {
            event: head[4] as u16,
            three_d: head[5] != 0.0,
            distance: head[3],
            middle: [2048.0; 2],
            depth: [1.0, f32::from_bits(0x4b7f_e3d0)],
            planes: [1.0, 65536.0],
            units: head[7],
            deep: head[8] != 0.0,
            turn: head[9],
            player: listed.iter().find(|m| m.flags & PLAYER != 0).map(|m| m.pos),
        };
        let (scale, x, y) = draw::scale_and_centre(size, centre);
        let c: Camera = camera(&model, scale, [x, y], head[6], &around);
        close(&format!("{n} view"), &c.view, &one("view"), 0.0);
        close(&format!("{n} turned"), &c.turned, &one("rotation"), 0.0);
        close(&format!("{n} marks"), &c.marks, &one("marks"), 0.0);
        close(&format!("{n} inverse"), &vu0_inverse(&c.view), &one("inverse"), 2.0);
        // (The object's +0x10 goes through the inverse: 717620.)
        let object: [f32; 16] = one("model").try_into().unwrap();
        let mut world = mul(&one("inverse").try_into().unwrap(), &object);
        (world[3], world[7], world[11], world[15]) = (0.0, 0.0, 0.0, 1.0);
        // (The inverse and the view are some 3000 units apart and all but cancel: one last place of those.)
        for (a, b) in c.model_world.iter().zip(&world) {
            assert!((a - b).abs() < 1e-3, "{n} model: {:?}\n{world:?}", c.model_world);
        }

        let mut shapes = Shapes::new(Margins::SCENE_UNSET);
        let frame = draw::frame_box(size, centre);
        draw::frame(&mut shapes, size, centre, alpha);
        let corner = shapes.elements[0].screen_corner.unwrap_or(0);
        assert_eq!(corner as f32, one("corner")[0], "{n}");
        draw::grid(&mut shapes, size, centre, alpha, c.project(draw::GRID_ORIGIN));
        if let [line] = named("fog")[..] {
            let before = bytes(named("table")[0].split(' ').nth(1).unwrap());
            let squares = fog::squares(&before, &model, &c, &frame, corner);
            let theirs = numbers(line);
            assert_eq!(squares.len(), theirs[0] as usize, "{n}");
            assert_eq!(squares.iter().filter(|q| q[0][2] == 0.0).count(), theirs[1] as usize, "{n}");
            let ends: Vec<f32> =
                [squares[0], squares[squares.len() - 1]].iter().flatten().flatten().copied().collect();
            close(&format!("{n} fog"), &ends, &theirs[2..], 1.0);
            let mut after = before;
            let [x, _, z] = around.player.unwrap();
            fog::walk(&mut after, &model, x, z);
            assert_eq!(after, bytes(named("walked")[0].split(' ').nth(1).unwrap()), "{n}");
        }
        let look = Look { alpha_factor: alpha as f32 * 0.007_812_5, turn: around.turn, frames, frame };
        let angles = std::cell::RefCell::new(kept);
        let before = |w: usize| angles.borrow()[w];
        markers::draw(&mut shapes, &listed, &c, &look, before, |w, a| angles.borrow_mut()[w] = a);
        close(&format!("{n} doors"), &angles.borrow(), &one("doors"), 1.0);
        let theirs = named("element");
        assert_eq!(shapes.elements.len(), theirs.len(), "{n}");
        for (i, (e, line)) in shapes.elements.iter().zip(theirs).enumerate() {
            let v = numbers(line);
            let what = format!("{n} element {i}");
            assert_eq!((e.kind as f32, e.texture == Texture::Circle), (v[0], v[1] != 0.0), "{what}");
            for (c, v) in e.corners.iter().zip(v[2..].chunks(8)) {
                close(&what, &[c.x, c.y, c.u, c.v], &v[..4], 1.0);
                assert_eq!(c.rgba.map(f32::from)[..], v[4..], "{what}");
            }
        }
    }
}
