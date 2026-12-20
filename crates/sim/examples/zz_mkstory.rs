//! Private: zz_mkstory IN OUT EVENT STORY ENTRANCE: a Steam save from another with its room, story and entrance changed.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let d = std::fs::read(&a[1]).unwrap();
    let mut s = aerugo_sim::save::SaveGame::import_steam(aerugo_formats::Game::Ffx, &d).unwrap();
    let (ev, story): (u16, u16) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    for at in [0, 0xba, 0xc0] {
        s.image[at..at + 2].copy_from_slice(&ev.to_le_bytes());
    }
    s.image[0xbec..0xbee].copy_from_slice(&story.to_le_bytes());
    let e: u8 = a[5].parse().unwrap();
    s.image[0xc] = e;
    s.image[0xb8] = e;
    std::fs::write(&a[2], s.export_steam(1, 1, &[])).unwrap();
}
