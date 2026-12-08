//! Scratch inspection tool (not committed): ls <substr> | classes <path> | desc <path> <class> | ids <path> <class>
use aerugo_formats::phyre::{Cluster, Pointer};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let inst = aerugo_vfs::install_from_env().unwrap();
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&inst).unwrap();
    match a[1].as_str() {
        "ls" => {
            for (_, ar) in vfs.archives() {
                for e in ar.entries() {
                    if e.path.contains(&a[2]) {
                        println!("{} {}", e.path, e.size);
                    }
                }
            }
        }
        "hgrep" => {
            let h = &a[3];
            let needle: Vec<u8> =
                (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect();
            for (_, ar) in vfs.archives() {
                for e in ar.entries() {
                    if !e.path.contains(&a[2]) {
                        continue;
                    }
                    if let Ok(d) = vfs.read(&e.path)
                        && let Some(p) = d.windows(needle.len()).position(|w| w == needle.as_slice())
                    {
                        println!("{} @{:#x}", e.path, p);
                    }
                }
            }
        }
        "grep" => {
            let needle = a[3].as_bytes();
            for (_, ar) in vfs.archives() {
                for e in ar.entries() {
                    if !e.path.contains(&a[2]) {
                        continue;
                    }
                    if let Ok(d) = vfs.read(&e.path)
                        && d.windows(needle.len()).any(|w| w == needle)
                    {
                        println!("{}", e.path);
                    }
                }
            }
        }
        "chrscale" => {
            for (_, ar) in vfs.archives() {
                for e in ar.entries() {
                    if !e.path.ends_with(".chr") || !e.path.contains(&a[2]) {
                        continue;
                    }
                    let Ok(d) = vfs.read(&e.path) else { continue };
                    let u = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                    let v = u(4).unwrap_or(0);
                    let s = if v < 10 {
                        1.0
                    } else {
                        u(0x58).and_then(|i| u(i as usize + 0x20)).map_or(f32::NAN, f32::from_bits)
                    };
                    println!("{} v{} {}", e.path, v, s);
                }
            }
        }
        "mdups" => {
            // Duplicate (group chr id, entry number) pairs across the .mgrp files under a prefix.
            let mut seen: std::collections::HashMap<(u16, u16), Vec<String>> = Default::default();
            for (_, ar) in vfs.archives() {
                for e in ar.entries() {
                    if !e.path.ends_with(".mgrp") || !e.path.contains(&a[2]) || e.size <= 16 {
                        continue;
                    }
                    let Ok(d) = vfs.read(&e.path) else { continue };
                    let Ok(gs) = aerugo_formats::motion::MotionGroup::parse_all(&d) else { continue };
                    for g in gs {
                        for (n, _) in &g.entries {
                            seen.entry((g.chr_id, *n)).or_default().push(e.path.clone());
                        }
                    }
                }
            }
            let mut dups: Vec<_> = seen.into_iter().filter(|(_, v)| v.len() > 1).collect();
            dups.sort();
            println!("{} duplicates", dups.len());
            for ((c, n), v) in dups.iter().take(40) {
                println!("{c:#x} {n:#x}: {v:?}");
            }
        }
        "mdupsf" => {
            // Duplicate (group chr id, entry number) pairs across the listed .mgrp files.
            let mut seen: std::collections::HashMap<(u16, u16), Vec<String>> = Default::default();
            for path in &a[2..] {
                let Ok(d) = vfs.read(path) else {
                    println!("missing {path}");
                    continue;
                };
                let Ok(gs) = aerugo_formats::motion::MotionGroup::parse_all(&d) else { continue };
                for (gi, g) in gs.iter().enumerate() {
                    for (n, _) in &g.entries {
                        seen.entry((g.chr_id, *n)).or_default().push(format!("{path}#{gi}"));
                    }
                }
            }
            let mut dups: Vec<_> = seen.into_iter().filter(|(_, v)| v.len() > 1).collect();
            dups.sort();
            println!("{} duplicates", dups.len());
            for ((c, n), v) in dups.iter().take(60) {
                println!("{c:#x} {n:#x}: {v:?}");
            }
        }
        "mgroups" => {
            let d = vfs.read(&a[2]).unwrap();
            for (i, g) in aerugo_formats::motion::MotionGroup::parse_all(&d).unwrap().iter().enumerate() {
                let nums: Vec<String> = g.entries.iter().take(8).map(|(n, _)| format!("{n:x}")).collect();
                println!(
                    "#{i} chr {:#x} entries {} motions {} [{}]",
                    g.chr_id,
                    g.entries.len(),
                    g.motions.len(),
                    nums.join(" ")
                );
            }
        }
        "texinfo" => {
            for path in &a[2..] {
                let Ok(d) = vfs.read(path) else {
                    println!("missing {path}");
                    continue;
                };
                let Ok(c) = Cluster::parse(d) else { continue };
                for t in aerugo_formats::texture::read_textures(&c).into_iter().flatten() {
                    println!("{path}: {}x{} {} levels {}", t.width, t.height, t.format_name, t.levels.len());
                }
            }
        }
        "texpng" => {
            let d = vfs.read(&a[2]).unwrap();
            let c = Cluster::parse(d).unwrap();
            let t = aerugo_formats::texture::read_textures(&c).into_iter().flatten().next().unwrap();
            let data = &c.texture_data()[t.levels[0].clone()];
            let px =
                aerugo_formats::texture::decode_rgba8(t.format.unwrap(), t.width, t.height, data).unwrap();
            let mut out = format!(
                "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
                t.width, t.height
            )
            .into_bytes();
            out.extend_from_slice(&px);
            std::fs::write(&a[3], out).unwrap();
        }
        "raw" => {
            let d = vfs.read(&a[2]).unwrap();
            std::fs::write(&a[3], d).unwrap();
        }
        _ => {
            let c = Cluster::parse(vfs.read(&a[2]).unwrap()).unwrap();
            match a[1].as_str() {
                "classes" => {
                    for l in &c.lists {
                        println!("{} x{}", c.namespace.classes[l.class].name, l.count);
                    }
                }
                "desc" => {
                    for o in c.objects(&a[3]) {
                        println!("== {o:?}");
                        for f in c.describe(o) {
                            println!("  {} {} +{} = {}", f.name, f.type_name, f.offset, f.value);
                        }
                        for (off, el, p) in c.pointers_of(o) {
                            println!(
                                "  ptr +{off}[{el}] {}",
                                match p {
                                    Pointer::Object { target, .. } =>
                                        format!("{} {:?}", c.class_name(target), target),
                                    Pointer::User(u) => format!("user {}", c.user_string(u)),
                                }
                            );
                        }
                    }
                }
                "joints" => {
                    for m in c.objects("PMesh") {
                        if let Some(sk) = aerugo_formats::skeleton::read_skeleton(&c, m) {
                            for (i, n) in sk.names.iter().enumerate() {
                                let t = sk.default_pose[i];
                                println!("{i} {n} t=({:.3},{:.3},{:.3})", t[12], t[13], t[14]);
                            }
                            break;
                        }
                    }
                }
                "names" => {
                    for o in c.objects(&a[3]) {
                        println!(
                            "{o:?} {} {}",
                            c.string(o, "m_name").unwrap_or_default(),
                            c.string(o, "m_name.m_buffer").unwrap_or_default()
                        );
                    }
                }
                "imports" => {
                    for u in 0..c.user_fixups.len() {
                        if let Some((id, cls)) = c.import(u) {
                            println!("{u} {cls} {id}");
                        }
                    }
                }
                "floats" => {
                    for o in c.objects(&a[3]).into_iter().take(a[4].parse().unwrap()) {
                        let b = c.object_bytes(o);
                        let f: Vec<String> = b
                            .chunks_exact(4)
                            .map(|x| format!("{:.4}", f32::from_le_bytes([x[0], x[1], x[2], x[3]])))
                            .collect();
                        println!("{o:?} {}", f.join(" "));
                    }
                }
                _ => panic!("unknown mode"),
            }
        }
    }
}
