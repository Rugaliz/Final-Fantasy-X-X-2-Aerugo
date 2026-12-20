// Scratch: the effects (magic files) of command ids from stdin: "id name first second", each with its driver.
use std::io::Read;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let t = aerugo_sim::battle::BattleTables::load(&vfs, aerugo_vfs::Language::English).unwrap();
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    let state = |m: u16| {
        let file = vfs.exists(&format!("FFX/magic_{m:04}.dll"));
        match (file, aerugo_sim::ppp::driver::driver(u32::from(m)).is_some()) {
            (false, _) => "nofile",
            (_, true) => "ok",
            _ => "NONE",
        }
    };
    for w in s.split_whitespace() {
        let Some(m) = w.strip_prefix('m') else {
            let id: u32 = w.parse().unwrap();
            let table = match id >> 12 {
                2 => &t.items,
                3 => &t.command,
                4 => &t.monster_magic1,
                6 => &t.monster_magic2,
                _ => continue,
            };
            let Some(r) = table.record(id & 0xfff) else {
                println!("{id:#x}\tno record");
                continue;
            };
            let d = r.bytes;
            let at = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
            let name = table.text(&r, 0).map(|n| {
                n.iter()
                    .map(|&b| {
                        if (0x50..0x6a).contains(&b) {
                            (b - 0x50 + b'A') as char
                        } else if (0x70..0x8a).contains(&b) {
                            (b - 0x70 + b'a') as char
                        } else {
                            ' '
                        }
                    })
                    .collect::<String>()
            });
            println!(
                "{id:#x}\t{}\t{}\t{}\t{}\t{}",
                name.unwrap_or_default().trim(),
                at(0x10),
                state(at(0x10)),
                at(0x12),
                state(at(0x12))
            );
            continue;
        };
        let m: u16 = m.parse().unwrap();
        println!("magic {m}\t{}", state(m));
    }
}
