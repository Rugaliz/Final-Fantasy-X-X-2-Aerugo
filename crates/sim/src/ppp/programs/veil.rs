//! pppDrawFilter (757280): a texture over the whole picture, repeated and scrolled, in the object's colour (the
//! spring of Macalania's haze).

use super::super::{Program, RenderCall, Run, VeilDraw};
use super::{at, packed_colour, works};

/// The key: the texture's page, its width and height, where on it the picture starts, what the scroll grows by a
/// frame (across, down; 256ths of a texel) and the blend.
mod key {
    pub const PAGE: u32 = 4;
    pub const WIDTH: u32 = 0xc;
    pub const HEIGHT: u32 = 0x10;
    pub const LEFT: u32 = 0x14;
    pub const TOP: u32 = 0x18;
    pub const SPEED: u32 = 0x1c;
    pub const BLEND: u32 = 0x24;
}

/// The second work: a buffer's pointer, then the scroll across and down.
const MADE: u32 = 0;
const SCROLL: u32 = 4;

/// 757210: the buffer allocated.
fn init(r: &mut Run, o: u32, rf: u32) {
    let (_, work) = works(r, rf);
    r.m.set_u32(at(o, work) + MADE, 1);
}

/// pppDrawFilterDraw (757280): the scroll on, each way around at the texture's edge, then the draw (756740).
fn draw(r: &mut Run, o: u32, k: u32, rf: u32) {
    let (colour, work) = works(r, rf);
    let w = at(o, work);
    if r.m.u32(w + MADE) == 0 {
        r.m.set_u32(w + MADE, 1);
        r.m.set_u32(w + SCROLL, 0);
        r.m.set_u32(w + SCROLL + 4, 0);
    }
    let size = [r.m.u32(k + key::WIDTH), r.m.u32(k + key::HEIGHT)];
    let mut start = [0.0; 2];
    let mut end = [0.0; 2];
    for (axis, &texels) in size.iter().enumerate() {
        let i = axis as u32 * 4;
        let round = texels.wrapping_mul(0x100);
        let mut v = r.m.u32(w + SCROLL + i).wrapping_add(r.m.u32(k + key::SPEED + i));
        if (v as i32) < 0 {
            v = v.wrapping_add(round);
        }
        if round <= v {
            v = v.wrapping_sub(round);
        }
        r.m.set_u32(w + SCROLL + i, v);
        let from = r.m.u32(k + if axis == 0 { key::LEFT } else { key::TOP });
        let scroll = f64::from(v as i32) * 0.003_906_25;
        start[axis] = (scroll / f64::from(texels as f32)) as f32;
        end[axis] = ((scroll + f64::from(from as f32)) / f64::from(texels as f32)) as f32;
    }
    let draw = VeilDraw {
        object: o,
        page: r.m.u32(k + key::PAGE) & 0x3fff,
        size,
        blend: r.m.u8(k + key::BLEND),
        colour: packed_colour(r, at(o, colour)),
        start,
        end,
    };
    r.render.push(RenderCall::Veil(Box::new(draw)));
}

/// 757250: its render entry let go.
fn free(r: &mut Run, o: u32, _rf: u32) {
    r.render.push(RenderCall::Release { object: o });
}

pub(super) fn by_name(name: &'static str) -> Option<Program> {
    (name == "pppDrawFilter").then(|| Program {
        name,
        second: Some(draw),
        init: Some(init),
        free: Some(free),
        ..Program::default()
    })
}
