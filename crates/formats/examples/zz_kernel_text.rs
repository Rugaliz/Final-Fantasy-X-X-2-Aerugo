//! Scratch: print kernel table text fields (`zz_kernel_text TABLE FIRST LAST`, hex ids).
use aerugo_formats::text::{Charset, charset_path, decode, to_display};
use aerugo_formats::{Game, KernelTable};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let hex = |s: &str| u16::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let lang = aerugo_vfs::Language::English;
    let t = KernelTable::parse(
        vfs.read_localized(&format!("ffx_ps2/ffx/master/jppc/battle/kernel/{}.bin", a[1]), lang).unwrap(),
    )
    .unwrap();
    let cs = Charset::parse(&vfs.read(&charset_path(Game::Ffx, lang)).unwrap()).unwrap();
    for id in hex(&a[2])..=hex(&a[3]) {
        let Some(r) = t.record(u32::from(id)) else { continue };
        let name = t.text(&r, 0).map(|s| to_display(&decode(s, &cs))).unwrap_or_default();
        println!("{id:#06x} {name}");
    }
}
