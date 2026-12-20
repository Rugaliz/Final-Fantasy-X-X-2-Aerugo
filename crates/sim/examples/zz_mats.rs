//! Private scratch: zz_mats MODEL...: a character model's materials: effect, animation id, textures, animation values.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    for a in std::env::args().skip(1) {
        let path =
            aerugo_sim::field::model_path(aerugo_formats::Game::Ffx, u16::from_str_radix(&a, 16).unwrap())
                .unwrap();
        let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&path).unwrap()).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for mesh in &aerugo_formats::mesh::read_model(&c).unwrap().meshes {
            for s in &mesh.segments {
                let Some(m) = mesh.materials.get(s.material as usize) else { continue };
                if !seen.insert(format!("{:?}", m.object)) {
                    continue;
                }
                println!(
                    "{a} {} anim {:?} textures {:?}",
                    m.effect,
                    m.tex_anim_id,
                    m.textures
                        .iter()
                        .map(|t| (t.parameter.as_str(), t.asset.rsplit('/').next().unwrap_or("")))
                        .collect::<Vec<_>>()
                );
                println!(
                    "    values {:?}",
                    m.values
                        .iter()
                        .filter(|(n, _)| n.contains("nim") || n.contains("layer"))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
}
