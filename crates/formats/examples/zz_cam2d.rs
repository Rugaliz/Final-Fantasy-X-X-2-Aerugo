// Scratch (never commit): a cluster's cameras (aspect, fov, near/far, view and projection matrices) and its
// mesh instances' names and bounds.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let p = std::env::args().nth(1).unwrap();
    let c = aerugo_formats::phyre::Cluster::parse(vfs.read(&p).unwrap().to_vec()).unwrap();
    for cam in c.objects("PCamera") {
        println!(
            "{} {:?} aspect {:?} fov {:?} near {:?} far {:?}",
            c.class_name(cam),
            c.string(cam, "m_name"),
            c.f32(cam, "m_aspect"),
            c.f32(cam, "m_FOV"),
            c.f32(cam, "m_nearPlane"),
            c.f32(cam, "m_farPlane")
        );
        println!("  view {:?}", c.floats(cam, "m_viewMatrix", 12));
        println!("  proj {:?}", c.floats(cam, "m_projectionMatrix", 16));
    }
    let model = aerugo_formats::mesh::read_model(&c).unwrap();
    for m in &model.meshes {
        println!(
            "mesh {:?} min {:?} size {:?} world t {:?}",
            m.name,
            m.bounds_min,
            m.bounds_size,
            &m.world[12..15]
        );
        for seg in &m.segments {
            let names: Vec<_> = seg.streams.iter().map(|s| format!("{:?}", s.semantic)).collect();
            println!(
                "  streams {names:?} material {:?}",
                m.materials.get(seg.material as usize).map(|x| &x.textures)
            );
            if let Some(p) = seg.positions() {
                println!("  pos {:?}", aerugo_formats::mesh::stream_floats(&c, p));
            }
            if let Some(u) = seg.stream("TEXCOORD0").or_else(|| seg.stream("ST")) {
                println!("  uv {:?}", aerugo_formats::mesh::stream_floats(&c, u));
            }
        }
    }
}
