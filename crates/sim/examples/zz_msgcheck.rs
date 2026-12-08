// Scratch (never commit): Aerugo's layout of znkd0801's "Auron: I hope you know how to use it." (text type 2, size
// type 1, frame type 1, names on, jppc's separator ":"), text origin x 100 → 148 mapped, as re/tools/emu's run;
// prints the measures and each face glyph's left edge in PS2 units.
use aerugo_sim::msgwin::*;
use aerugo_sim::ui2d::{Canvas, Image};
fn main() {
    let ftc = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let font = aerugo_formats::ftc::Ftc::parse(&ftc).unwrap();
    let m = Metrics::font_screen();
    let kind = TextKind::from_flags(0x2002);
    let text: Vec<u8> = [
        &[0x50u8, 0x84, 0x81, 0x7e, 0x7d, 0x03][..],
        &[
            0x58, 0x3a, 0x77, 0x7e, 0x7f, 0x74, 0x3a, 0x88, 0x7e, 0x84, 0x3a, 0x7a, 0x7d, 0x7e, 0x86, 0x3a,
            0x77, 0x7e, 0x86, 0x3a, 0x83, 0x7e, 0x3a, 0x84, 0x82, 0x74, 0x3a, 0x78, 0x83, 0x48,
        ],
    ]
    .concat();
    let d = Dialogue { names: true, separator: &[0x4a], language_type: Some(1), event: 0x84 };
    let table = std::env::args().nth(2).map(|p| std::fs::read(p).unwrap());
    let known =
        std::env::args().nth(3).map_or(0, |k| u32::from_str_radix(k.trim_start_matches("0x"), 16).unwrap());
    let ab = table.as_deref().map(|t| AlBhed { table: t, known, language_type: Some(1), macros: &[0..5] });
    let (w, h) = measure_dialogue(&text, &font, &m, kind, 1, &d, ab.as_ref());
    let (pw, ph) = measure_dialogue_page(&text, &font, &m, kind, 1, &d, ab.as_ref());
    println!("text {w}x{h} page {pw}x{ph}");
    let placement = Placement { frame: [0.0, 0.0, 512.0, 416.0], text: [148.0, 300.0, pw as f32, ph as f32] };
    let mut c = Canvas::new();
    let wd = WindowDraw {
        bytes: &text,
        placement,
        frame_type: 1,
        kind,
        shown: 99,
        choice: None,
        title_choice: false,
        time: 0.0,
        frame_on: false,
        frame_t: 0x1000,
        dialogue: Some(d),
        al_bhed: ab,
    };
    draw(&mut c, &font, &m, &wd, false, Default::default());
    let mut xs: Vec<(f32, f32)> = c
        .draws
        .iter()
        .filter(|d| matches!(d.image, Some(Image::Font { shadow: false, .. })))
        .flat_map(|d| d.quads.iter())
        .map(|q| {
            let x = (q.iter().map(|v| v.pos[0]).fold(f32::MAX, f32::min) + 960.0) / 3.75;
            let u = q.iter().map(|v| v.uv[0]).fold(f32::MAX, f32::min);
            (x, u)
        })
        .collect();
    xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    for (x, u) in xs {
        println!("{x:.3} {u:.3}");
    }
}
