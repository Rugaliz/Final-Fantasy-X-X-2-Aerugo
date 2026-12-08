// Scratch (never commit): an event started from an original autosave; Aerugo's autosave compared with it.
use aerugo_sim::field::{Event, FileTable, Input};
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let game = aerugo_formats::Game::Ffx;
    let orig = std::fs::read(&args[1]).unwrap();
    let save = aerugo_sim::save::SaveGame::import_steam(game, &orig).unwrap();
    let map = u16::from_le_bytes([save.image[0], save.image[1]]) as usize;
    let path = FileTable::load(&vfs).unwrap().event_script(map).unwrap();
    let mut ev = Event::load(&vfs, game, &path, aerugo_vfs::Language::English).unwrap();
    let mut sv = ev.save();
    let n = sv.image.len().min(save.image.len());
    sv.image[..n].copy_from_slice(&save.image[..n]);
    for o in [0xa8usize, 0xaa, 0xb8, 0xba] {
        sv.image[o..o + 2].fill(0x55);
    }
    sv.image[0xc0..0xd0].fill(0x55);
    sv.position = None;
    ev.restore(&sv);
    ev.state.sound.music = i32::from(save.image[0xa8]);
    ev.state.sound.music_volume[usize::from(save.image[0xa8])] = save.image[0xa9];
    for f in 0..90 {
        ev.load_motion_frames(&vfs);
        ev.step(Input::default());
        if let Some(file) = ev.state.autosave_file.take() {
            println!("autosave at frame {f}: {} bytes", file.len());
            let diffs: Vec<usize> = (0x40..file.len()).filter(|&i| file[i] != orig[i]).collect();
            println!(
                "image bytes differing: {} {:x?}",
                diffs.len(),
                diffs.iter().take(20).map(|i| i - 0x40).collect::<Vec<_>>()
            );
            let o = &orig;
            for (name, r) in [
                ("header", 0..0x40usize),
                ("a8..d0", 0x40 + 0xa8..0x40 + 0xd0),
                ("e..12", 0x40 + 0xe..0x40 + 0x12),
            ] {
                let same = file[r.clone()] == o[r.clone()];
                println!(
                    "{name}: {} aerugo {:02x?} orig {:02x?}",
                    if same { "same" } else { "DIFF" },
                    &file[r.clone()],
                    &o[r]
                );
            }
        }
    }
}
