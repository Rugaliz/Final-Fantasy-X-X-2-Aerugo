//! Private scratch: which character models' animated materials take AnimTranslate_GAME / AnimScale_GAME (by effect), and which have scrolling groups.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let (mut game, mut without) = (Vec::new(), 0);
    for m in
        (0u16..0x200).chain(0x1000..0x1200).chain(0x2000..0x2200).chain(0x3000..0x3030).chain(0x5000..0x5100)
    {
        let Some(path) = aerugo_sim::field::model_path(aerugo_formats::Game::Ffx, m) else { continue };
        let Ok(d) = vfs.read(&path) else { continue };
        let text = String::from_utf8_lossy(&d);
        if !text.contains("Mat_CTA") {
            continue;
        }
        let rel = path.split("/chr/").nth(1).unwrap().split("/mdl/").next().unwrap().to_owned();
        let name = rel.rsplit('/').next().unwrap().to_owned();
        let data = vfs
            .read(&format!("ffx_ps2/ffx/master/jppc/chr/{rel}/mdl/{name}.chr"))
            .ok()
            .and_then(|d| aerugo_sim::field::face::FaceData::from_chr(&d));
        let scroll = data.map_or(0, |d| d.groups.iter().filter(|g| g.mode == 2).count());
        if text.contains("AnimTranslate_GAME") {
            game.push(format!("{m:x}{}", if scroll > 0 { "*" } else { "" }));
        } else {
            without += 1;
            if scroll > 0 {
                println!("{m:x}: scrolling groups {scroll}, no _GAME name in the model")
            }
        }
    }
    println!("{} models with AnimTranslate_GAME ({} without): {}", game.len(), without, game.join(" "));
}
