//! Private scratch: zz_face MODEL...: a character model's texture animation data: its .chr groups, its sprites and textures, its materials' animation switches.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    for a in std::env::args().skip(1) {
        let m = u16::from_str_radix(&a, 16).unwrap();
        let path = aerugo_sim::field::model_path(aerugo_formats::Game::Ffx, m).unwrap();
        println!("== {m:#x} {path}");
        let dir = path.rsplit_once("/mdl/").unwrap().0.to_owned();
        let name = dir.rsplit('/').next().unwrap().to_owned();
        match vfs.read(&format!("{dir}/{name}.ahwin32")) {
            Ok(h) => println!(
                "header {}",
                String::from_utf8_lossy(&h).chars().take(1500).collect::<String>().replace('\n', " | ")
            ),
            Err(e) => println!("no header: {e}"),
        }
        if let Some(f) = aerugo_sim::field::face::CharFace::load(&vfs, &path) {
            for s in &f.sprites {
                println!("sprite {} {} ids {:?} uv {:?}", s.group, s.name, s.ids, s.uv);
            }
            println!("textures {:?}", f.textures);
        } else {
            println!("no sprites");
        }
        let rel = path.split("/chr/").nth(1).unwrap().split("/mdl/").next().unwrap();
        let chr = format!("ffx_ps2/ffx/master/jppc/chr/{rel}/mdl/{name}.chr");
        match vfs.read(&chr).ok().and_then(|d| aerugo_sim::field::face::FaceData::from_chr(&d)) {
            Some(d) => {
                println!("data count {}", d.count);
                for (i, g) in d.groups.iter().enumerate().filter(|(_, g)| g.mode != 0xff) {
                    println!(
                        " group {i} mode {} scroll {:?} patterns {:?}",
                        g.mode,
                        g.scroll_step,
                        g.patterns
                            .iter()
                            .enumerate()
                            .filter(|(_, p)| !p.is_empty())
                            .map(|(k, p)| (
                                k,
                                p.iter().map(|f| (f.hold, f.image, f.jitter)).collect::<Vec<_>>()
                            ))
                            .collect::<Vec<_>>()
                    );
                }
            }
            None => println!("no texture animation data in {chr}"),
        }
        let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&path).unwrap()).unwrap();
        for k in ["PMaterial", "PEffectVariant", "PMaterialSwitch"] {
            println!("{k}: {}", c.objects(k).len());
        }
    }
}
