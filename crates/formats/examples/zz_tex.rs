// Scratch (never commit): a texture cluster decoded to a PPM (rgb) and a PGM (alpha).
use aerugo_formats::phyre::Cluster;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = Cluster::parse(std::fs::read(&a[1]).unwrap()).unwrap();
    let t = aerugo_formats::texture::read_textures(&c).into_iter().next().unwrap().unwrap();
    let data = c.texture_data();
    let px = aerugo_formats::texture::decode_rgba8(
        t.format.unwrap(),
        t.width,
        t.height,
        &data[t.levels[0].clone()],
    )
    .unwrap();
    let (w, h) = (t.width as usize, t.height as usize);
    let mut rgb = format!("P6 {w} {h} 255\n").into_bytes();
    let mut al = format!("P5 {w} {h} 255\n").into_bytes();
    for p in px.chunks(4).take(w * h) {
        rgb.extend_from_slice(&p[..3]);
        al.push(p[3]);
    }
    std::fs::write(format!("{}.ppm", a[2]), rgb).unwrap();
    std::fs::write(format!("{}.pgm", a[2]), al).unwrap();
    println!("{:?} {}x{} levels {}", t.format, w, h, t.levels.len());
}
