//! Every FFX model: the material parameters that are neither a texture read nor a number, with the shader's unbound textures: zz_cubes
use std::collections::BTreeMap;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let mut all: Vec<String> = vfs
        .archives()
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.to_lowercase()).collect::<Vec<_>>())
        .filter(|p| p.starts_with("ffx_data/") && p.ends_with(".dae.phyre"))
        .collect();
    all.sort();
    all.dedup();
    eprintln!("{} models", all.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let kinds = std::sync::Mutex::new(BTreeMap::<String, (usize, Vec<String>)>::new());
    let imports = std::sync::Mutex::new(BTreeMap::<String, (usize, Vec<String>)>::new());
    let note = |m: &std::sync::Mutex<BTreeMap<String, (usize, Vec<String>)>>, k: String, p: &str| {
        let mut m = m.lock().unwrap();
        let e = m.entry(k).or_default();
        e.0 += 1;
        let n = p.rsplit('/').next().unwrap().replace(".dae.phyre", "");
        if !e.1.contains(&n) {
            e.1.push(n);
        }
    };
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(p) = all.get(i) else { return };
                    let Some(c) =
                        vfs.read(p).ok().and_then(|d| aerugo_formats::phyre::Cluster::parse(d).ok())
                    else {
                        continue;
                    };
                    for u in 0..c.user_fixups.len() {
                        if let Some((id, class)) = c.import(u)
                            && !matches!(&*class, "PTexture2D" | "PEffectVariant")
                        {
                            note(&imports, format!("{class} {id}"), p);
                        }
                    }
                    for cls in ["PShaderParameterDefinition"] {
                        for o in c.objects(cls) {
                            let k =
                                c.u32(o, "m_parameterType").map_or_else(|| "none".into(), |k| k.to_string());
                            note(
                                &kinds,
                                format!(
                                    "type {k} e.g. {}",
                                    if k == "none" {
                                        String::new()
                                    } else {
                                        c.string(o, "m_name").unwrap_or_default()
                                    }
                                ),
                                p,
                            );
                        }
                    }
                }
            });
        }
    });
    for (k, (n, v)) in imports.into_inner().unwrap() {
        println!("IMPORT {k} x{n} <- {} models {:?}", v.len(), &v[..v.len().min(14)]);
    }
    for (k, (n, v)) in kinds.into_inner().unwrap() {
        println!("KIND {k} x{n} <- {} {:?}", v.len(), &v[..v.len().min(5)]);
    }
}
