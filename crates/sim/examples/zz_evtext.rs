// Scratch (never commit): an event's messages: index, word, raw bytes, display text.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let path = std::env::args().nth(1).unwrap();
    let ev =
        aerugo_sim::field::Event::load(&vfs, aerugo_formats::Game::Ffx, &path, aerugo_vfs::Language::English)
            .unwrap();
    for (i, m) in ev
        .state
        .messages
        .iter()
        .enumerate()
        .take(std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(12))
    {
        let hex: String = m.bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
        println!("#{i} word {:#06x}\n  raw: {}\n  bytes: {hex}", m.word, m.raw);
    }
}
