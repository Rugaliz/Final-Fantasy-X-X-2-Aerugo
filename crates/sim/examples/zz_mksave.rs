//! Private: a Steam save from another with its room (image +0, +0xba, +0xc0: the original resumes by these)
//! and story (+0xbec) changed.
//! zz_mksave IN OUT EVENT STORY
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = std::fs::read(&a[1]).unwrap();
    let mut s = aerugo_sim::save::SaveGame::import_steam(aerugo_formats::Game::Ffx, &d).unwrap();
    let ev: u16 = a[3].parse().unwrap();
    let story: u16 = a[4].parse().unwrap();
    for at in [0, 0xba, 0xc0] {
        s.image[at..at + 2].copy_from_slice(&ev.to_le_bytes());
    }
    s.image[0xbec..0xbee].copy_from_slice(&story.to_le_bytes());
    std::fs::write(&a[2], s.export_steam(1, 1)).unwrap();
}
