// Scratch (never commit; the audit's): every scene pass of every effect cluster under the FFX paths given.
use aerugo_formats::phyre::Cluster;
use std::collections::BTreeMap;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let want: Vec<String> = std::env::args().skip(1).collect();
    let paths: Vec<String> = vfs
        .archives()
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
        .filter(|p| want.iter().any(|w| p.contains(w.as_str())))
        .collect();
    let mut kinds: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in &paths {
        let Some(e) = vfs
            .read(p)
            .ok()
            .and_then(|d| Cluster::parse(d).ok())
            .and_then(|c| aerugo_formats::effect::read_effect(&c))
        else {
            continue;
        };
        for sp in &e.scene_passes {
            kinds.entry(sp.kind.clone()).or_default().push(p.clone());
        }
    }
    println!("{} files", paths.len());
    for (k, v) in kinds {
        println!("{k}\t{}\t{}", v.len(), v[0]);
    }
}
