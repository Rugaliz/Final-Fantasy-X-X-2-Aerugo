//! Scratch (not committed): drive effect 662's ported driver.
use aerugo_sim::ppp::driver::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let dll = aerugo_formats::magic::DllData::read(&std::fs::read(path).unwrap()).unwrap();
    let magic: u32 = std::env::args().nth(2).map_or(662, |s| s.parse().unwrap());
    let mut e = Effect::load(magic, &dll).unwrap();
    println!("missing {:?}", e.missing);
    let mut paused = false;
    let mut vu = aerugo_sim::ppp::VuRand::default();
    let mut crt = aerugo_sim::field::face::CrtRand::default();
    for f in 0..1200 {
        let bits = if f >= 3 { 1 } else { 0 } | if f == 1150 { 2 } else { 0 };
        let mut h = Host {
            ticking: true,
            busy: false,
            event_bits: bits,
            view: aerugo_sim::chr::elements::IDENTITY,
            screen: aerugo_sim::chr::elements::IDENTITY,
            paused: &mut paused,
            vu: &mut vu,
            crt: &mut crt,
            event: 0,
            map_id: 0x199,
            bodies: &NoBodies,
            api: None,
            et: None,
            streams: None,
        };
        let r = e.run(&mut h);
        let d = e.draw(&mut h);
        if f == 300 {
            let mut seen = std::collections::BTreeMap::new();
            for c in &e.render {
                if let aerugo_sim::ppp::RenderCall::Model(md) = c {
                    seen.insert(md.model, kinds(&e.space, md.model));
                }
            }
            for (m, k) in seen {
                println!("model {m:#x}: {k:?}");
            }
        }
        if f % 150 == 0 || r.ready || d.done {
            println!(
                "frame {f}: ready {} done {} draws {} timeline {} faults {} paused {} used {:#x}",
                r.ready,
                d.done,
                e.render.len(),
                e.frames,
                e.space.faults.get(),
                paused,
                e.env.pool.used
            );
        }
    }
}
#[allow(dead_code)]
fn kinds(m: &aerugo_sim::ppp::Space, model: u32) -> Vec<(u8, i16, u32)> {
    let mut out = Vec::new();
    let mut total = m.u16(model + 0x10) as i16 as i32;
    let mut p = model.wrapping_add(m.u32(model + 4));
    while total > 0 && out.len() < 30 {
        let k = m.u8(p + 1);
        let n = m.u16(p + 2) as i16;
        out.push((k, n, m.u32(p + 8) & 0x3fff));
        let size = match k {
            0 => 0x14,
            1 => 0x1c,
            2 => 0x20,
            3 => 0x28,
            4 => 0x18,
            5 => 0x20,
            6 => 0x28,
            7 => 0x30,
            _ => break,
        };
        p = p + 0x10 + size * n.max(0) as u32;
        total -= i32::from(n);
    }
    out
}
