// Scratch (never commit): a map model's instances with world translation, bounds, group and textures.
use aerugo_formats::phyre::Cluster;
use aerugo_vfs::{Vfs, install_from_env};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mut vfs = Vfs::new();
    vfs.mount_install(&install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&path).unwrap()).unwrap();
    let m = aerugo_formats::mesh::read_model(&c).unwrap();
    for (i, mesh) in m.meshes.iter().enumerate() {
        let grp = c.u32(mesh.instance, "m_groupID").unwrap_or(0);
        let tex: Vec<String> =
            mesh.materials.iter().map(|t| t.base_texture().unwrap_or("-").to_string()).collect();
        let w = mesh.world;
        println!(
            "{i:2} grp {grp:2} obj {:2} kind {} world diag ({:.1},{:.1},{:.1}) t ({:.1},{:.1},{:.1}) min {:?} size {:?} tex {:?}",
            mesh.object,
            mesh.kind,
            w[0],
            w[5],
            w[10],
            w[12],
            w[13],
            w[14],
            mesh.bounds_min.map(|v| v.round()),
            mesh.bounds_size.map(|v| v.round()),
            tex
        );
    }
}
