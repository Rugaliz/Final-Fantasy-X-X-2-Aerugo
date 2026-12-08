// Scratch (never commit): each scene pass's D3D11 depth-stencil state and stencil ref.
use aerugo_formats::phyre::Cluster;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    let e = aerugo_formats::effect::read_effect(&c).unwrap();
    for sp in &e.scene_passes {
        for s in sp.shaders.iter().take(1) {
            for p in s {
                println!("{} depth {:?} ref {}", sp.kind, p.state.depth, p.state.stencil_ref);
            }
        }
    }
}
