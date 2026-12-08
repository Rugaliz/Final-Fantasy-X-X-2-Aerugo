// Scratch (never commit): float triples anywhere in a cluster's vertex buffer inside a box (HD units).
use aerugo_formats::phyre::Cluster;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b: Vec<f32> = a[2..8].iter().map(|s| s.parse().unwrap()).collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&a[1]).unwrap()).unwrap();
    let vb = c.vertex_buffer();
    let mut n = 0;
    let mut at = 0;
    while at + 12 <= vb.len() {
        let p: [f32; 3] =
            std::array::from_fn(|i| f32::from_le_bytes(vb[at + i * 4..at + i * 4 + 4].try_into().unwrap()));
        if (0..3).all(|i| p[i] > b[i * 2] && p[i] < b[i * 2 + 1]) {
            n += 1;
            if n < 6 {
                println!("{at:#x} {p:?}");
            }
        }
        at += 4;
    }
    println!("{n} in {} bytes", vb.len());
}
