//! Scratch (not committed): run a map package's effects.
use aerugo_sim::field::map_fx::*;
fn main() {
    let d = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let mut fx = MapEffects::from_map_package(&d);
    let mut rt = MapRuntime::new(&d).unwrap();
    let mut m: Vec<_> = rt.missing.clone();
    m.sort();
    m.dedup();
    let used: std::collections::BTreeSet<&str> = [
        "pppDrawMdlLoop",
        "pppDrawMdlSea",
        "pppDrawShape",
        "pppDrawShapeField",
        "pppDrawShapeX",
        "pppKeLnsFls",
        "pppKeLnsLp",
        "pppKeShpTail2",
        "pppKeShpTail3",
        "pppKeZCrctShp",
    ]
    .into_iter()
    .collect();
    println!("missing used: {:?}", m.iter().filter(|n| used.contains(*n)).collect::<Vec<_>>());
    let mut vu = aerugo_sim::ppp::VuRand::default();
    let mut crt = aerugo_sim::field::face::CrtRand::default();
    for f in 0..600 {
        let mut h = MapHost {
            view: aerugo_sim::chr::elements::IDENTITY,
            screen: aerugo_sim::chr::elements::IDENTITY,
            paused: false,
            vu: &mut vu,
            crt: &mut crt,
            event: 349,
            magic: u32::MAX,
            colour: [1.0; 4],
            map_id: 0x199,
        };
        rt.frame(&mut fx, &mut h);
        if f % 100 == 0 {
            let live = fx.0.iter().filter(|e| e.state != MapEffects::RESET).count();
            println!(
                "frame {f}: live {live} draws {} used {:#x} faults {}",
                rt.render.len(),
                rt.env.pool.used,
                rt.space.faults.get()
            );
        }
    }
}
