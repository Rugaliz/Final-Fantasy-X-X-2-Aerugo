// Scratch (never commit): sizes of menu textures and (optionally) their PPM dumps.
use aerugo_formats::phyre::Cluster;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let out = std::env::var("OUT").ok();
    for p in std::env::args().skip(1) {
        let Ok(d) = vfs.read(&p) else {
            println!("missing {p}");
            continue;
        };
        let c = Cluster::parse(d).unwrap();
        let t = aerugo_formats::texture::read_textures(&c).into_iter().next().unwrap().unwrap();
        println!("{p}: {}x{} {:?}", t.width, t.height, t.format);
        if let Some(o) = &out {
            let data = c.texture_data();
            let px = aerugo_formats::texture::decode_rgba8(
                t.format.unwrap(),
                t.width,
                t.height,
                &data[t.levels[0].clone()],
            )
            .unwrap();
            let (w, h) = (t.width as usize, t.height as usize);
            let mut rgba =
                format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n")
                    .into_bytes();
            rgba.extend_from_slice(&px[..w * h * 4]);
            let name = p.rsplit('/').next().unwrap().replace(".dds.phyre", "");
            std::fs::write(format!("{o}/{name}.pam"), rgba).unwrap();
        }
    }
}
