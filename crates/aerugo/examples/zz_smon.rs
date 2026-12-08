// Scratch (never commit): the sphere monitor on the real us data.
use aerugo_sim::smonitor::{Context, Input, SMonitor, Shown};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let mut s = SMonitor::open(&vfs, 1).unwrap();
    let save = vec![0u8; 0x68c0];
    let ctx = Context { save: &save, monsters: &[] };
    let keys: Vec<u16> = std::env::args().skip(1).map(|a| u16::from_str_radix(&a, 16).unwrap()).collect();
    for k in std::iter::once(0).chain(keys) {
        s.step(Input { held: k, trigger: k, repeat: k }, &ctx, 1.0 / 60.0);
        let d = s.draw(&ctx);
        println!("in {k:#06x}: page {} current {:?} asks {:?}", s.page, s.current, s.asks);
        s.asks.clear();
        for x in d {
            match x {
                Shown::Text { bytes, at } => println!(
                    "  text {at:?} {}",
                    bytes
                        .iter()
                        .map(|&b| if (0x50..0x6a).contains(&b) {
                            (b - 0x50 + b'A') as char
                        } else if (0x70..0x8a).contains(&b) {
                            (b - 0x70 + b'a') as char
                        } else if b == 0x3a {
                            ' '
                        } else if (0x30..0x3a).contains(&b) {
                            b as char
                        } else {
                            '.'
                        })
                        .collect::<String>()
                ),
                o => println!("  {o:?}"),
            }
        }
    }
}
