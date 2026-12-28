//! The event's 2D shapes (the credits): 128 slots, each showing an animated shape from data in the script's own
//! memory. 011a turns the shapes on (and names the event's texture list), 011b puts shape data in a slot, 011c
//! takes a slot off, 011d sets its alpha, 011e its brightness, 011f its position, 0120 its scale (the float × 256
//! is kept, drawn ×1/256); 023f switches the drawing. Slot numbers are clamped to 0–127.
//!
//! Shape data: an i16 frame count at +4, then 8-byte frames from +0x10 (i16 shape offset, i16 duration in 1/256
//! steps, a flags byte: 0x80 loops). The step runs twice a frame before the scripts: a slot's clock gains 0x100 a
//! step until it reaches the frame's duration, then the next frame starts; past the last frame the slot starts
//! over, and turns off unless that last frame loops.

use aerugo_script::memory::{Memory, Place};
use aerugo_script::natives::{Native, Natives};
use aerugo_script::vm::Value;

use super::FieldState;

pub const SLOTS: usize = 128;

/// One shape slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeSlot {
    /// Shown and stepping.
    pub on: bool,
    /// Brightness (the colour's rgb times this / 255).
    pub bright: u8,
    /// A byte only the reset clears, and the switch 011b and 012a set: the remaster's shape draw reads neither.
    pub unused_byte: u8,
    pub unread_switch: u8,
    pub x: i16,
    pub y: i16,
    /// Scale ×1/256 on x and y.
    pub scale: [u16; 2],
    pub frame: u16,
    /// R, g, b, alpha.
    pub color: [u8; 4],
    /// Where the shape data is.
    pub data: Option<Place>,
    /// The current frame's clock (0x100 a step).
    pub clock: i32,
}

impl Default for ShapeSlot {
    /// A slot as the event start leaves it.
    fn default() -> Self {
        ShapeSlot {
            on: false,
            bright: 0x80,
            unused_byte: 0,
            unread_switch: 0,
            x: 0,
            y: 0,
            scale: [0x100, 0x100],
            frame: 0,
            color: [0x80; 4],
            data: None,
            clock: 0,
        }
    }
}

/// The shape slots and the switches around them.
#[derive(Debug, Clone, PartialEq)]
pub struct Shapes {
    pub slots: [ShapeSlot; SLOTS],
    /// 011a's first table (shapes step and draw only once it is set).
    pub base: Option<Place>,
    /// 011a's count less 0xa0, the offset from `base` of a second table (874b70: [1327f48] = base + count − 0xa0;
    /// only 8743b2 and 874b90 write it and nothing in the exe reads it, so neither does Aerugo).
    pub base_plus: i32,
    /// 011a's texture list table: once set, the first 011b loads the event's texture list.
    pub tex_table: Option<Place>,
    /// The event's texture list is loaded.
    pub tex_loaded: bool,
    /// The drawing switch (023f; on at the event start).
    pub drawn: i32,
    /// Where the script's data starts in the event file (the EV01 header's size): the texture page is the
    /// texture table's offset from the file's start.
    pub file_base: u32,
}

/// One sprite of a shape frame: its rectangle (x0, y0, x1, y1 in 1/16 units), its texture rectangle (u, v, w,
/// h in 1/4096) and colour (r, g, b, a) and blend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub rect: [i16; 4],
    pub uv: [i16; 4],
    pub colour: [u8; 4],
    pub blend: u8,
}

/// One slot's shape as the remaster draws it this frame (the 2D effect path): its matrix (scale ÷ 256 on x
/// and y, its place), colour (rgb × brightness ÷ 255, alpha), the frame's pieces, the texture's page and size.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeDraw2d {
    pub slot: usize,
    pub scale: [f32; 2],
    pub place: [f32; 2],
    pub colour: [u8; 4],
    pub pieces: Vec<Piece>,
    pub page: u32,
    pub width: u32,
    pub height: u32,
}

impl Default for Shapes {
    fn default() -> Self {
        Shapes {
            slots: [ShapeSlot::default(); SLOTS],
            base: None,
            base_plus: -0xa0,
            tex_table: None,
            tex_loaded: false,
            drawn: 1,
            file_base: 0,
        }
    }
}

/// The events of a Blitzball match, whose sheet lies in a folder of every language's.
const MATCHES: [&str; 5] = ["bltz0000", "bltz0005", "bltz0006", "bltz0200", "bltz0201"];

/// The folder of an event's own sheet (getEventLocTexListPath 874c50): beside the others' for French, Spanish, German and
/// Italian (one of the events inside Sin has only the common one), for a match each language's.
pub fn texture_folder(event_path: &str, lang: aerugo_vfs::Language) -> Option<String> {
    use aerugo_vfs::Language::*;
    let (_, rest) = event_path.split_once("/event/")?;
    let (event, _) = rest.rsplit_once('/')?;
    let own = match lang {
        French => "fr/",
        Spanish => "sp/",
        German => "de/",
        Italian => "it/",
        _ => "",
    };
    let folder = if MATCHES.iter().any(|m| event.contains(m)) {
        match lang {
            Japanese => "",
            Korean => "kr/",
            ChineseTraditional => "ch/",
            English | ChineseSimplified => "us/",
            _ => own,
        }
    } else if event.contains("sins05") {
        ""
    } else {
        own
    };
    Some(format!("ffx_data/gamedata/ps3data/event/{folder}{event}/tex/d3d11"))
}

fn bytes(mem: &Memory, p: Place, off: usize, n: usize) -> Option<&[u8]> {
    mem.bytes_at(p.offset(off), n)
}

fn i16_at(mem: &Memory, p: Option<Place>, off: usize) -> i16 {
    p.and_then(|p| bytes(mem, p, off, 2)).map_or(0, |b| i16::from_le_bytes([b[0], b[1]]))
}

fn u8_at(mem: &Memory, p: Option<Place>, off: usize) -> u8 {
    p.and_then(|p| bytes(mem, p, off, 1)).map_or(0, |b| b[0])
}

impl Shapes {
    /// One step of every slot that is on (nothing before 011a or while the drawing is off).
    pub fn step(&mut self, mem: &Memory) {
        if self.base.is_none() || self.drawn == 0 {
            return;
        }
        for s in self.slots.iter_mut().filter(|s| s.on) {
            let frame = usize::from(s.frame);
            if s.clock + 0x100 < i32::from(i16_at(mem, s.data, 0x12 + frame * 8)) {
                s.clock += 0x100;
                continue;
            }
            let mut next = frame as i32 + 1;
            if i32::from(i16_at(mem, s.data, 4)) <= next {
                next = 0;
                if u8_at(mem, s.data, frame * 8 + 0x14) & 0x80 == 0 {
                    s.on = false;
                }
            }
            s.frame = next as u16;
            s.clock = 0;
        }
    }

    /// The frame's draws (011a set, drawing on): every slot that is on with data and a visible alpha, at its
    /// current frame (scene 0x17e, the airship's map, leaves out slots 5, 0xb, 0x11 and 0x15: digits its script never places); frames whose shape has no pieces are
    /// left out. The rectangle-piece layout is read (flag bit 3 clear).
    pub fn draws(&self, mem: &Memory, scene: u16) -> Vec<ShapeDraw2d> {
        let mut out = Vec::new();
        if self.base.is_none() || self.drawn == 0 {
            return out;
        }
        let page = match self.tex_table {
            Some(Place::Script(o)) => o as u32 + self.file_base,
            _ => 0,
        };
        for (i, s) in self.slots.iter().enumerate() {
            if scene == 0x17e && matches!(i, 5 | 0xb | 0x11 | 0x15) {
                continue;
            }
            let Some(data) = s.data.filter(|_| s.on) else { continue };
            let shape = i32::from(i16_at(mem, Some(data), 0x10 + usize::from(s.frame) * 8)) as usize;
            let at = |off: usize| shape + off;
            let n = i16_at(mem, Some(data), at(2));
            if n == 0 || s.color[3] == 0 {
                continue;
            }
            let flags = u8_at(mem, Some(data), at(0));
            if flags & 8 != 0 {
                continue;
            }
            let u32_at = |off: usize| -> u32 {
                bytes(mem, data, off, 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            };
            let headers = shape + u32_at(at(4)) as usize;
            let tex = crate::ppp::vfx::Texture::shape_query(u32_at(at(0x10)), u32_at(at(0x14)));
            let pieces = (0..n.max(0) as usize)
                .map(|k| {
                    let p = at(0x20) + k * 0x10;
                    let h = headers + k * 8;
                    Piece {
                        rect: std::array::from_fn(|j| i16_at(mem, Some(data), p + 2 * j)),
                        uv: std::array::from_fn(|j| i16_at(mem, Some(data), p + 8 + 2 * j)),
                        colour: std::array::from_fn(|j| u8_at(mem, Some(data), h + j)),
                        blend: u8_at(mem, Some(data), h + 4),
                    }
                })
                .collect();
            let b = u32::from(s.bright);
            let c = |v: u8| ((u32::from(v) * b) / 0xff) as u8;
            out.push(ShapeDraw2d {
                slot: i,
                scale: [f32::from(s.scale[0]) * 0.003_906_25, f32::from(s.scale[1]) * 0.003_906_25],
                place: [f32::from(s.x), f32::from(s.y)],
                colour: [c(s.color[0]), c(s.color[1]), c(s.color[2]), s.color[3]],
                pieces,
                page,
                width: tex.width,
                height: tex.height,
            });
        }
        out
    }

    fn slot(&mut self, n: i32) -> &mut ShapeSlot {
        &mut self.slots[n.clamp(0, SLOTS as i32 - 1) as usize]
    }
}

/// A float times `by` (in double precision) truncated as the original converts it (out of range: 0), kept to
/// 16 bits.
fn ftol16(f: f32, by: f64) -> u16 {
    let v = (f64::from(f) * by).trunc();
    if v.is_finite() && v.abs() < 9.223_372_036_854_776e18 { v as i64 as u16 } else { 0 }
}

pub fn register(n: &mut Natives<FieldState>) {
    // 011a(table, count, texture table): the shapes on; returns 1.
    n.register(
        0x011A,
        Native::result(|g, c| {
            let b = c.stack.pop_int();
            let count = c.stack.pop_int();
            let a = c.stack.pop_int();
            let tex = c.place(b);
            let base = c.place(a);
            let s = &mut g.shapes;
            s.base_plus = count.wrapping_sub(0xa0);
            s.base = Some(base);
            s.tex_table = Some(tex);
            s.drawn = 1;
            s.tex_loaded = true;
            Value::Int(1)
        }),
    );
    // 011b(slot, data): shape data in a slot, on at full brightness and the default colour, from its first frame.
    n.register(
        0x011B,
        Native::result(|g, c| {
            let desc = c.stack.pop_int();
            let n = c.stack.pop_int();
            let data = c.place(desc);
            let s = &mut g.shapes;
            let slot = s.slot(n);
            slot.data = Some(data);
            slot.on = true;
            slot.bright = 0xff;
            slot.color = [0x80; 4];
            slot.unread_switch = 1;
            slot.clock = 0;
            slot.frame = 0;
            if s.tex_table.is_some() && !s.tex_loaded {
                s.tex_loaded = true;
            }
            Value::Int(n)
        }),
    );
    n.register(
        0x011C,
        Native::result(|g, c| {
            let n = c.stack.pop_int();
            g.shapes.slot(n).on = false;
            Value::Int(n)
        }),
    );
    n.register(
        0x011D,
        Native::result(|g, c| {
            let a = c.stack.pop_int();
            let n = c.stack.pop_int();
            g.shapes.slot(n).color[3] = a as u8;
            Value::Int(n)
        }),
    );
    n.register(
        0x011E,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            let n = c.stack.pop_int();
            g.shapes.slot(n).bright = v.clamp(0, 0xff) as u8;
            Value::Int(n)
        }),
    );
    // 011f(slot, x, y); language type 0xb on map 0x199 moves (0x10e, 0xd5) to (0x122, 0xd5).
    n.register(
        0x011F,
        Native::result(|g, c| {
            let y = c.stack.pop_int();
            let mut x = c.stack.pop_int();
            if g.language_type == Some(0xb) && g.map_id == 0x199 && (x, y) == (0x10e, 0xd5) {
                x = 0x122;
            }
            let n = c.stack.pop_int();
            let slot = g.shapes.slot(n);
            slot.x = x as i16;
            slot.y = y as i16;
            Value::Int(n)
        }),
    );
    // 0120(slot, x scale, y scale): each float times 256 (as a double), truncated, kept as 16 bits.
    n.register(
        0x0120,
        Native::result(|g, c| {
            let sy = c.stack.pop_float();
            let sx = c.stack.pop_float();
            let n = c.stack.pop_int();
            g.shapes.slot(n).scale = [ftol16(sx, 256.0), ftol16(sy, 256.0)];
            Value::Int(n)
        }),
    );
    // The drawing switch; returns the value.
    n.register(
        0x023F,
        Native::result(|g, c| {
            let v = c.stack.pop_int();
            g.shapes.drawn = v;
            Value::Int(v)
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_steps_through_frames_and_stops_without_loop() {
        // Two frames of 0x200 each, the last without the loop flag.
        let mut script = vec![0u8; 0x40];
        script[4..6].copy_from_slice(&2i16.to_le_bytes());
        for f in 0..2 {
            script[0x12 + f * 8..0x14 + f * 8].copy_from_slice(&0x200i16.to_le_bytes());
        }
        let mem = Memory::new(script, 0);
        let mut s = Shapes { base: Some(Place::Script(0)), ..Shapes::default() };
        s.slots[0] = ShapeSlot { on: true, data: Some(Place::Script(0)), ..ShapeSlot::default() };
        s.step(&mem);
        assert_eq!((s.slots[0].frame, s.slots[0].clock), (0, 0x100));
        s.step(&mem);
        assert_eq!((s.slots[0].frame, s.slots[0].clock), (1, 0));
        s.step(&mem);
        s.step(&mem);
        assert!(!s.slots[0].on);
        assert_eq!(s.slots[0].frame, 0);
    }

    /// A match's sheet is there for every western language under the name its shapes ask for (a sheet 128 high asks as 8).
    /// The airship's map (scene 0x17e) leaves out the four digits its script never places, and only there.
    #[test]
    fn the_airships_map_leaves_out_four_digits() {
        // One frame that loops, its shape at 0x18 with one piece.
        let mut script = vec![0u8; 0x80];
        script[4..6].copy_from_slice(&1i16.to_le_bytes());
        script[0x10..0x12].copy_from_slice(&0x18i16.to_le_bytes());
        script[0x14] = 0x80;
        script[0x1a..0x1c].copy_from_slice(&1i16.to_le_bytes());
        script[0x1c..0x20].copy_from_slice(&0x30u32.to_le_bytes());
        let mem = Memory::new(script, 0);
        let mut s = Shapes { base: Some(Place::Script(0)), ..Shapes::default() };
        for slot in &mut s.slots[..22] {
            slot.on = true;
            slot.data = Some(Place::Script(0));
        }
        let shown = |scene| s.draws(&mem, scene).iter().map(|d| d.slot).collect::<Vec<_>>();
        assert_eq!(shown(0x100), (0..22).collect::<Vec<_>>());
        assert_eq!(shown(0x17e), (0..22).filter(|i| ![5, 11, 17, 21].contains(i)).collect::<Vec<_>>());
    }

    #[test]
    fn the_matches_have_their_sheets() {
        use aerugo_vfs::Language::*;
        let path = |e: &str| format!("ffx_ps2/ffx/master/jppc/event/obj/{}/{e}/{e}.ebp", &e[..2]);
        let folder = |e: &str, l| texture_folder(&path(e), l).unwrap();
        assert_eq!(folder("loopdemo", English), "ffx_data/gamedata/ps3data/event/obj/lo/loopdemo/tex/d3d11");
        assert_eq!(
            folder("loopdemo", French),
            "ffx_data/gamedata/ps3data/event/fr/obj/lo/loopdemo/tex/d3d11"
        );
        assert_eq!(folder("sins0500", French), "ffx_data/gamedata/ps3data/event/obj/si/sins0500/tex/d3d11");
        let Some(inst) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&inst).unwrap();
        for (event, sheet) in [("bltz0000", 4_660_640), ("bltz0005", 524_672), ("bltz0200", 118_336)] {
            for lang in [English, French, Spanish, German, Italian] {
                let file = format!("{}/{sheet}_256_8.dds.phyre", folder(event, lang));
                assert!(vfs.exists(&file), "{file}");
            }
        }
    }

    #[test]
    fn ftol16_truncates() {
        assert_eq!(ftol16(128.9, 1.0), 128);
        assert_eq!(ftol16(-1.5, 1.0), 0xffff);
        assert_eq!(ftol16(f32::NAN, 256.0), 0);
        // The opening's black cover: 128 → 0x8000, drawn 128 times its size.
        assert_eq!(ftol16(128.0, 256.0), 0x8000);
        assert_eq!(ftol16(1.0, 256.0), 0x100);
    }
}
