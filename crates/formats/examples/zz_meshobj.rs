//! Scratch (never commit): per map model, how many meshes have no display object (m_objID < 0).
fn main() {
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    let paths: Vec<String> = vfs
        .archives()
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
        .filter(|p| {
            p.starts_with("ffx_data/gamedata/ps3data/map/")
                && p.ends_with(".dae.phyre")
                && p.contains("/mdl/d3d11/")
                && !p.contains("/2d/")
        })
        .collect();
    let (mut maps, mut none_maps) = (0, 0);
    for p in paths {
        let Ok(d) = vfs.read(&p) else { continue };
        let Ok(c) = aerugo_formats::phyre::Cluster::parse(d) else { continue };
        let Ok(m) = aerugo_formats::mesh::read_model(&c) else { continue };
        maps += 1;
        let none = m.meshes.iter().filter(|x| x.object < 0).count();
        if none > 0 {
            none_maps += 1;
            if none_maps <= 10 {
                println!("{p}: {none} of {} meshes without an object", m.meshes.len());
            }
        }
    }
    println!("{maps} maps, {none_maps} with meshes outside any display object");
}
