// Scratch (never commit): FNV-1a 64 of a texture cluster's first level (the oracle's texture hash).
use aerugo_formats::phyre::Cluster;
fn main() {
    for p in std::env::args().skip(1) {
        let c = Cluster::parse(std::fs::read(&p).unwrap()).unwrap();
        let t = aerugo_formats::texture::read_textures(&c).into_iter().next().unwrap().unwrap();
        let data = c.texture_data();
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for &b in &data[t.levels[0].clone()] {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        println!("{h:016x} {}x{} {:?} {p}", t.width, t.height, t.format);
    }
}
