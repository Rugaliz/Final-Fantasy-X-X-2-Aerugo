// Scratch (never commit): every command's two effects and whether each has a driver.
use aerugo_sim::battle::{BattleTables, kernel_record};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let t = BattleTables::load(&vfs, aerugo_vfs::Language::English).unwrap();
    let dir = format!("{}/magicFiles/FFX", std::env::var("AERUGO_GAME_DIR").unwrap());
    for (kind, table) in [
        (0x3000u32, &t.command),
        (0x4000, &t.monster_magic1),
        (0x6000, &t.monster_magic2),
        (0x2000, &t.items),
    ] {
        for i in 0..table.len() as u32 {
            let Some(r) = kernel_record(table, i) else { break };
            let u = |a: usize| u16::from_le_bytes([r.bytes[a], r.bytes[a + 1]]);
            let (a, b, class) = (u(0x10), u(0x12), r.bytes[0x19]);
            let has = |m: u16| {
                if !std::path::Path::new(&format!("{dir}/magic_{m:04}.dll")).exists() {
                    "nofile"
                } else if aerugo_sim::ppp::driver::driver(u32::from(m)).is_some() {
                    "ok"
                } else {
                    "MISSING"
                }
            };
            println!("{:#x} class {class:#x} first {a} {} second {b} {}", kind | i, has(a), has(b));
        }
    }
}
