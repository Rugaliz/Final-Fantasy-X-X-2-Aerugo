// Scratch (never commit): LocKit lines by number.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let d = vfs.read("ffx_data/gamedata/ps3data/lockit/ffx_loc_kit_ps3_us.bin").unwrap();
    let lines: Vec<&[u8]> = d.split(|&b| b == b'\n').collect();
    for a in std::env::args().skip(1) {
        let n = usize::from_str_radix(a.trim_start_matches("0x"), 16).unwrap();
        println!("{n:#x}: {}", String::from_utf8_lossy(lines.get(n).copied().unwrap_or_default()).trim_end());
    }
}
