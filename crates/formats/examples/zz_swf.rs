// Scratch (never commit): parse a SWF from the game data, count its characters, decode some bitmaps.
use aerugo_formats::swf::{Character, Swf};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let path = std::env::args().nth(1).unwrap();
    let d = vfs.read(&path).unwrap();
    let t = std::time::Instant::now();
    let s = Swf::parse(&d).unwrap();
    println!("parsed in {:?}: version {} stage {:?} rate {}", t.elapsed(), s.version, s.stage, s.frame_rate);
    let mut counts = std::collections::BTreeMap::new();
    for c in s.characters.values() {
        let k = match c {
            Character::Bitmap(_) => "bitmap".to_string(),
            Character::Shape(_) => "shape".into(),
            Character::Sprite(_) => "sprite".into(),
            Character::MorphShape(_) => "morph shape".into(),
            Character::Other(c) => format!("other {c}"),
        };
        *counts.entry(k).or_insert(0) += 1;
    }
    println!(
        "{counts:?} classes {} grids {} root frames {}",
        s.classes.len(),
        s.scaling_grids.len(),
        s.root.frames.len()
    );
    let polys: usize =
        s.characters.values().map(|c| if let Character::Shape(sh) = c { sh.polygons.len() } else { 0 }).sum();
    println!("polygons {polys}");
    let t = std::time::Instant::now();
    let (mut ok, mut bad) = (0, 0);
    for (&id, c) in &s.characters {
        if let Character::Bitmap(_) = c {
            if s.decode_bitmap(id).is_some() {
                ok += 1
            } else {
                bad += 1;
                println!("bad bitmap {id}")
            }
        }
    }
    println!("bitmaps ok {ok} bad {bad} in {:?}", t.elapsed());
    if let Some(t) = &s.jpeg_tables {
        println!(
            "tables {} bytes: {:02x?}..{:02x?}",
            t.len(),
            &t[..8.min(t.len())],
            &t[t.len().saturating_sub(4)..]
        );
    } else {
        println!("no tables");
    }
    if let Some(Character::Bitmap(aerugo_formats::swf::BitmapData::Jpeg { data, .. })) =
        s.characters.get(&322)
    {
        println!("322: {} bytes {:02x?}", data.len(), &data[..12.min(data.len())]);
    }
    for name in ["m0", "saveLoadItem", "Main"] {
        println!("{name}: {:?}", s.class(name));
    }
    if let Some(dir) = std::env::args().nth(2) {
        for id in std::env::args().skip(3).map(|a| a.parse::<u16>().unwrap()) {
            let p = s.decode_bitmap(id).unwrap();
            let mut out = format!(
                "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
                p.width, p.height
            )
            .into_bytes();
            out.extend_from_slice(&p.rgba);
            std::fs::write(format!("{dir}/{id}.pam"), out).unwrap();
        }
    }
}
#[allow(dead_code)]
fn dbg_jpeg() {}
