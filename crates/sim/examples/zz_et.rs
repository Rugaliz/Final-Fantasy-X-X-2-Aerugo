//! Scratch (not committed to Aerugo): run an ET overlay effect (group c13c) outside the battle, api None, to see
//! its opcodes (AERUGO_ET=1 AERUGO_ET_TRACE=1 zz_et <magic_NNNN.dll> <magic> [frames]).
use aerugo_sim::ppp::driver::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let dll = aerugo_formats::magic::DllData::read(&std::fs::read(path).unwrap()).unwrap();
    let magic: u32 = std::env::args().nth(2).map_or(157, |s| s.parse().unwrap());
    let frames: u32 = std::env::args().nth(3).map_or(60, |s| s.parse().unwrap());
    let mut e = Effect::load(magic, &dll).expect("no driver");
    let mut paused = false;
    let mut vu = aerugo_sim::ppp::VuRand::default();
    let mut crt = aerugo_sim::field::face::CrtRand::default();
    let bodies = NoBodies;
    let mut machine = aerugo_sim::et::Machine::default();
    for f in 0..frames {
        let mut h = Host {
            ticking: true,
            busy: false,
            event_bits: 0,
            view: aerugo_sim::chr::elements::IDENTITY,
            screen: aerugo_sim::chr::elements::IDENTITY,
            paused: &mut paused,
            vu: &mut vu,
            crt: &mut crt,
            event: 0,
            map_id: 0,
            bodies: &bodies,
            api: None,
            et: Some(&mut machine),
        };
        if f == 0 {
            e.start(&mut h, 0x200);
        }
        eprintln!("-- frame {f}");
        e.run(&mut h);
        e.draw(&mut h);
    }
}
