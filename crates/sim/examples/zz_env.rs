//! Imports by class and the materials of a model's environment shaders: zz_env MODEL_PATH
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let p = std::env::args().nth(1).unwrap();
    let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&p).unwrap()).unwrap();
    let mut by = std::collections::BTreeMap::<String, Vec<String>>::new();
    for u in 0..c.user_fixups.len() {
        if let Some((id, class)) = c.import(u) {
            by.entry(class.to_string()).or_default().push(id.to_string());
        }
    }
    for (k, v) in &by {
        println!(
            "{k}: {} {:?}",
            v.len(),
            v.iter()
                .filter(|x| k.contains("Cube") || x.to_lowercase().contains("env") || x.contains("cube"))
                .collect::<Vec<_>>()
        );
    }
    let m = aerugo_formats::mesh::read_model(&c).unwrap();
    for mesh in &m.meshes {
        for (i, mat) in mesh.materials.iter().enumerate() {
            let segs = mesh.segments.iter().filter(|s| s.material as usize == i).count();
            println!(
                "mat {i} segs {segs} {} tex {:?}",
                mat.effect.rsplit('/').next().unwrap_or(""),
                mat.textures.iter().map(|t| (&t.parameter, &t.asset)).collect::<Vec<_>>()
            );
        }
    }
}
