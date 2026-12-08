// Scratch (never commit): a kernel text field's raw bytes.
use aerugo_formats::KernelTable;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let t = KernelTable::parse(
        vfs.read_localized(
            &format!("ffx_ps2/ffx/master/jppc/battle/kernel/{}.bin", a[1]),
            aerugo_vfs::Language::English,
        )
        .unwrap(),
    )
    .unwrap();
    for id in a[2..].iter().map(|s| u32::from_str_radix(s, 16).unwrap()) {
        let r = t.record(id).unwrap();
        for f in [0usize, 8] {
            println!("{id:#x} f{f}: {:02x?}", t.text(&r, f).unwrap_or_default());
        }
    }
}
