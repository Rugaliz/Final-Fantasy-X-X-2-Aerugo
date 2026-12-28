//! Mods in common formats over a real installation (runs only when `AERUGO_GAME_DIR` is set).

use std::sync::Arc;

use aerugo_formats::change::{Converter, picture, table};
use aerugo_formats::fsb::{Bank, wav_pcm16};
use aerugo_formats::phyre::Cluster;
use aerugo_formats::texture::{PixelFormat, read_textures};
use aerugo_vfs::{GAME_DIR_ENV, Vfs, install_from_env};

#[test]
fn a_mod_of_every_kind() {
    let Some(inst) = install_from_env() else {
        eprintln!("skipped: set {GAME_DIR_ENV} to a game installation to run this test");
        return;
    };
    let mut plain = Vfs::new();
    plain.mount_install(&inst).unwrap();
    let texture = "ffx_data/gamedata/ps3data/chr/pc/c001/tex/d3d11/c001.dds.phyre";
    let entries = plain.archives().flat_map(|(_, a)| a.entries());
    let bank = entries
        .filter(|e| e.path.ends_with(".fsb") && e.path.contains("/sfx/") && e.size < 4 << 20)
        .map(|e| e.path.clone())
        .find(|p| Bank::open(&plain, p).is_ok_and(|b| b.samples.len() > 2))
        .expect("a bank of sounds");
    let before = Bank::open(&plain, &bank).unwrap();
    let name = before.samples[1].name.clone();

    let dir = std::env::temp_dir().join(format!("aerugo-mod-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let put = |p: &str, d: &[u8]| {
        let p = dir.join("Mods/mine").join(p);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, d).unwrap();
    };
    put("textures/c001.png", &picture::png(8, 4, &[9; 8 * 4 * 4]).unwrap());
    let short = bank.rsplit('/').take(2).collect::<Vec<_>>();
    put(&format!("{}/{}/{name}.wav", short[1], short[0]), &wav_pcm16(22050, 1, &[1, 2, 3, 4, 5]));
    put("monsters.csv", b"id,hp,gil\n1,x2,77\n");
    put("command.csv", b"id,mp_cost\n0x30-0x33,+1\n");
    put("notes.txt", b"what this is");

    let mut vfs = plain.clone();
    vfs.mount_mods(&aerugo_vfs::mods::folders_in(&dir), Arc::new(Converter));
    let m = &vfs.mods().list[0];
    assert_eq!((m.used, &m.unused[..]), (4, &["notes.txt".to_owned()][..]), "{bank}: {m:?}");

    let c = Cluster::parse(vfs.read(texture).unwrap()).unwrap();
    let t = read_textures(&c).remove(0).unwrap();
    assert_eq!((t.format, t.width, t.height, t.levels.len()), (Some(PixelFormat::Rgba8), 8, 4, 4));
    assert_eq!(&c.texture_data()[t.levels[3].clone()], [9; 4]);

    let after = Bank::open(&vfs, &bank).unwrap();
    let s = &after.samples[1];
    assert_eq!((s.rate, s.channels, s.frames), (22050, 1, 5));
    assert_eq!(after.read(&vfs, &bank, s).unwrap(), [1, 2, 3, 4, 5]);
    let other = &after.samples[0];
    assert_eq!(after.read(&vfs, &bank, other).unwrap(), before.read(&plain, &bank, other).unwrap());

    let hp = |v: &Vfs| {
        let file = v.read("ffx_ps2/ffx/master/jppc/battle/mon/_m001/m001.bin").unwrap();
        let sheet = table::monster_sheet(&[(1, String::new(), file)]);
        sheet.lines().nth(1).unwrap().split(',').nth(2).unwrap().parse::<u32>().unwrap()
    };
    assert_eq!(hp(&vfs), 2 * hp(&plain));
    // The table changes in every language.
    for l in ["jppc", "new_uspc", "new_depc"] {
        let path = format!("ffx_ps2/ffx/master/{l}/battle/kernel/command.bin");
        let cost = |v: &Vfs| {
            let t = aerugo_formats::KernelTable::parse(v.read(&path).unwrap()).unwrap();
            t.record(0x32).unwrap().bytes[0x25]
        };
        assert_eq!(cost(&vfs), cost(&plain) + 1);
    }
    std::fs::remove_dir_all(dir).ok();
}
