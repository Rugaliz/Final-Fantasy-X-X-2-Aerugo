// Scratch (never commit): glyph advances of the separator and space.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    for p in ["ffx_ps2/ffx/master/new_uspc/menu/base.ftc", "ffx_ps2/ffx/master/uspc/menu/base.ftc"] {
        let Ok(d) = vfs.read(p) else {
            println!("{p}: none");
            continue;
        };
        let f = aerugo_formats::ftc::Ftc::parse(&d).unwrap();
        for i in [10u32, 0x1a, 0x19, 0x59 - 0x30 + 0x30 - 0x30] {
            println!("{p} glyph {i:#x}: width {:?}", f.width(i));
        }
    }
}
