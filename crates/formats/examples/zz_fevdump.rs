// Scratch (never commit): a sound-effect project's chunks and each event's property words.
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let mut list: Vec<String> = vfs
        .archives()
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
        .filter(|p| p.contains("sound_pc/sfx/") && p.ends_with(".fev"))
        .collect();
    list.sort();
    println!("{} sfx fev, first {:?}", list.len(), &list[..list.len().min(4)]);
    let pick = std::env::args().nth(1).unwrap_or_else(|| list[0].clone());
    let d = vfs.read(&pick).unwrap();
    let mut at = 12;
    while at + 8 <= d.len() {
        let id = String::from_utf8_lossy(&d[at..at + 4]).to_string();
        let len = u32::from_le_bytes(d[at + 4..at + 8].try_into().unwrap()) as usize;
        println!("chunk {id} at {at:#x} len {len:#x} first {:02x?}", &d[at + 8..(at + 8 + 16).min(d.len())]);
        if id == "LIST" {
            at += 12;
            continue;
        }
        at += 8 + len + (len & 1);
    }
    let lgcy = d.windows(4).position(|w| w == b"LGCY").unwrap();
    let w = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
    // Each event: 0x10 kind, name index, GUID, then the properties: find events by their kind word 0x10 followed
    // by a plausible name index and the volume 1.0 eight words later is too loose; print at the known reader offsets.
    let evs = aerugo_formats::fev::simple_events(&d).unwrap();
    let mut hist = std::collections::BTreeMap::new();
    for p in list.iter().filter(|p| p.starts_with("ffx_data/")) {
        let Ok(dd) = vfs.read(p) else { continue };
        let Ok(es) = aerugo_formats::fev::simple_events(&dd) else { continue };
        for e in es {
            *hist.entry((e.priority, e.max_playbacks, format!("{:?}", e.steal))).or_insert(0u32) += 1;
        }
    }
    for (k, v) in &hist {
        println!("{k:?}: {v}");
    }
    println!("{} events; lgcy at {lgcy:#x}", evs.len());
    let _ = w;
}
