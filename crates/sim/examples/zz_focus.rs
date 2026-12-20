//! An effect's scene passes, states and code to files: zz_focus EFFECT OUTDIR
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&a[1]).unwrap()).unwrap();
    let e = aerugo_formats::effect::read_effect(&c).unwrap();
    for p in &e.scene_passes {
        for (i, s) in p.shaders.iter().enumerate() {
            for (k, q) in s.iter().enumerate() {
                println!("{} #{i}.{k} {:?} {:?}", p.kind, q.state, q.inputs);
                for (n, code) in [("vs", &q.vertex), ("ps", &q.fragment)] {
                    if let Some(code) = code {
                        std::fs::write(format!("{}/{}_{i}{k}.{n}", a[2], p.kind), code).unwrap();
                    }
                }
            }
        }
    }
}
