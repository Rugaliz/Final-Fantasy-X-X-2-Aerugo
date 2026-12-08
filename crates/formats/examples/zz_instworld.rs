//! Scratch (never commit): a cluster's mesh instances' stored world matrices (m_localToWorldMatrix) next to the
//! node world Aerugo computes.
use aerugo_formats::phyre::Cluster;
fn main() {
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    for path in std::env::args().skip(1) {
        let c = Cluster::parse(vfs.read(&path).unwrap()).unwrap();
        let insts = c.objects("PMeshInstance");
        println!("{path}: {} instances", insts.len());
        for i in insts.iter() {
            println!("  objID {:?}", c.u32(*i, "m_objID").map(|v| v as i32));
            let wm = c.target(*i, "m_localToWorldMatrix");
            let stored = wm.map(|m| {
                c.object_bytes(m)
                    .chunks_exact(4)
                    .take(16)
                    .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                    .collect::<Vec<_>>()
            });
            println!("  stored {:?} class {:?}", stored, wm.map(|m| c.class_name(m).to_owned()));
            for n in c.objects("PNode") {
                if c.target(n, "m_worldMatrix") == wm {
                    println!("  node world {:?}", aerugo_formats::mesh::node_world(&c, n));
                }
            }
        }
    }
}
