// Scratch (never commit): a movie class's labels.
use aerugo_formats::swf::{Character, Swf};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let a: Vec<String> = std::env::args().collect();
    let s = Swf::parse(&vfs.read(&a[1]).unwrap()).unwrap();
    for (name, id) in &s.classes {
        if name.contains(&a[2])
            && let Some(Character::Sprite(t)) = s.characters.get(id)
        {
            println!("{name} {id} frames {} labels {:?}", t.frames.len(), t.labels);
            for (i, f) in t.frames.iter().enumerate() {
                println!("{i}: {f:?}");
            }
        }
    }
}
