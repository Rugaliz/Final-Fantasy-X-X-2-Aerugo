// Scratch (never commit): import each remaster save, export it again with its counter and language, compare.
fn main() {
    for p in std::env::args().skip(1) {
        let d = std::fs::read(&p).unwrap();
        let s = aerugo_sim::save::SaveGame::import_steam(aerugo_formats::Game::Ffx, &d);
        match s {
            Err(e) => println!("{p}: import failed: {e}"),
            Ok(s) => {
                let out = s.export_steam(u32::from_le_bytes([d[0], d[1], d[2], d[3]]), d[0xc]);
                let diff: Vec<usize> =
                    (0..d.len().max(out.len())).filter(|&k| d.get(k) != out.get(k)).collect();
                println!("{p}: {} bytes, {} differ {:x?}", out.len(), diff.len(), &diff[..diff.len().min(8)]);
            }
        }
    }
}
