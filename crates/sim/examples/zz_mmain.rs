// Scratch (never commit): mmain_txt entries with their raw bytes.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let path = std::env::var("TABLE")
        .map(|t| format!("ffx_ps2/ffx/master/jppc/battle/kernel/{t}.bin"))
        .unwrap_or("ffx_ps2/ffx/master/jppc/battle/kernel/mmain_txt.bin".into());
    let t =
        aerugo_formats::KernelTable::parse(vfs.read_localized(&path, aerugo_vfs::Language::English).unwrap())
            .unwrap();
    let cs = aerugo_formats::text::Charset::parse(
        &vfs.read(&aerugo_formats::text::charset_path(
            aerugo_formats::Game::Ffx,
            aerugo_vfs::Language::English,
        ))
        .unwrap(),
    )
    .unwrap();
    let from: u32 = std::env::args().nth(1).and_then(|s| u32::from_str_radix(&s, 16).ok()).unwrap_or(0x16);
    let to: u32 = std::env::args().nth(2).and_then(|s| u32::from_str_radix(&s, 16).ok()).unwrap_or(0x36);
    for n in from..=to {
        let Some(r) = t.record(n & 0xfff) else { continue };
        for f in 0..2 {
            let b = t.text(&r, f).unwrap_or_default();
            let hex: String = b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ");
            println!("{n:#x}.{f}: {:?}  [{hex}]", aerugo_formats::text::decode(b, &cs));
        }
    }
}
