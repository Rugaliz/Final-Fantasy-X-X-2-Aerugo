//! Private scratch: the characters and timelines of chocobo.swf, its bitmaps written as PPM to the folder given.
use aerugo_formats::swf::{Character, Swf};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let s = Swf::parse(&vfs.read(aerugo_sim::flash::autosave::PATH).unwrap()).unwrap();
    println!("stage {:?} rate {}", s.stage, s.frame_rate);
    let mut ids: Vec<_> = s.characters.keys().copied().collect();
    ids.sort();
    for id in ids {
        let d = format!("{:?}", s.characters[&id]);
        let k = match &s.characters[&id] {
            Character::Bitmap(_) => "bitmap",
            Character::Shape(_) => "shape",
            Character::MorphShape(_) => "morph",
            Character::Sprite(_) => "sprite",
            _ => "other",
        };
        println!("{id} {k} {}", d.chars().take(if k == "bitmap" { 160 } else { 900 }).collect::<String>());
    }
    if let Character::Sprite(t) = &s.characters[&23] {
        for (i, f) in t.frames.iter().enumerate() {
            println!("bird frame {i}");
            for a in f {
                println!(
                    "   {}",
                    format!("{a:?}").replace("label: None", "").chars().take(420).collect::<String>()
                );
            }
        }
    }
    println!("root {}", format!("{:?}", s.root).chars().take(3000).collect::<String>());
}
