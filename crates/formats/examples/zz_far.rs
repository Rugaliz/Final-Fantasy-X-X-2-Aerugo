// Scratch (never commit): every vertex with game z in a range (all vertex streams named Vertex), by instance.
use aerugo_formats::phyre::Cluster;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&path).unwrap()).unwrap();
    let m = aerugo_formats::mesh::read_model(&c).unwrap();
    let vb = c.vertex_buffer();
    for mesh in &m.meshes {
        for s in &mesh.segments {
            for v in s.streams.iter().filter(|v| v.semantic == "Vertex") {
                let mut n = [0; 3];
                for k in 0..v.count as usize {
                    let at = v.data.start + k * v.stride as usize;
                    let z = f32::from_le_bytes(vb[at + 8..at + 12].try_into().unwrap()) * 10.0;
                    if z > 700.0 {
                        n[0] += 1
                    } else if z < -700.0 {
                        n[1] += 1
                    } else {
                        n[2] += 1
                    }
                }
                if n[0] > 0 {
                    println!(
                        "{} obj {} kind {} sets {} > 700: {}  < -700: {}",
                        mesh.name, mesh.object, mesh.kind, v.set, n[0], n[1]
                    );
                }
            }
        }
    }
    // The whole vertex buffer as floats: how many (x, y, z) triples of any alignment look like the strip.
    println!("vertex buffer {} bytes", vb.len());
}
