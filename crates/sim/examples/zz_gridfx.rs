// Scratch (never commit): run the sphere grid's dna.pdt effect parts headless and list what they draw.
use aerugo_sim::main_menu::sphere_grid::{Data, effects};

fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let data = Data::load(&vfs, aerugo_vfs::Language::English);
    let dna = data.files[0].as_deref().expect("dna.pdt");
    let kind: u8 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(0);
    let mut fx = effects::GridEffects::new(dna).unwrap();
    fx.start(kind, 100.0, 50.0);
    let id = aerugo_sim::chr::elements::IDENTITY;
    let mut e = effects::Engine {
        vu: Default::default(),
        crt: Default::default(),
        paused: false,
        scene: aerugo_sim::ppp::vfx::Scene {
            screen: id,
            view: id,
            inverse_view: id,
            magic: u32::MAX,
            map_id: 0,
            event: 0,
            map_part: None,
            shake: [0.0; 2],
            screen_offset: [0.0; 2],
        },
        textures: aerugo_sim::ppp::textures::Lookup { grid: true, ..Default::default() },
        alpha_scale: 256.0,
    };
    let world = effects::world_matrix(0, 1.0, [100.0, 50.0, 0.0, 1.0]);
    let screen = effects::screen_matrix();
    let mut seen = std::collections::BTreeSet::new();
    for frame in 0..400 {
        fx.step(&world, &screen, &mut e);
        let segs: usize = fx.meshes.iter().map(|m| m.segments.len()).sum();
        for m in &fx.meshes {
            for s in &m.segments {
                seen.insert((format!("{:?}", s.texture), format!("{:?}", s.file), m.properties));
            }
        }
        let desc: Vec<String> = fx
            .meshes
            .iter()
            .map(|m| {
                format!(
                    "{:x}:{}",
                    m.properties,
                    m.segments
                        .iter()
                        .map(|s| format!(
                            "{}{}",
                            s.indices.len(),
                            s.file.as_deref().map_or("", |f| &f[f.len() - 16..f.len() - 11])
                        ))
                        .collect::<Vec<_>>()
                        .join("+")
                )
            })
            .collect();
        println!("  {frame}: {}", desc.join(" "));
        if frame == 7 {
            for m in &fx.meshes {
                let s = &m.segments[0];
                println!(
                    "    m7 props {:#x} world {:?} pos {:?}",
                    m.properties,
                    m.world,
                    &s.positions[..s.positions.len().min(4)]
                );
            }
        }
        for m in fx.meshes.iter().filter(|m| m.properties == 0x1000) {
            let s = &m.segments[0];
            println!(
                "    dtt obj {:#x} ref {} idx {} first {:?}",
                m.object,
                m.ref_index,
                s.indices.len(),
                s.positions.first()
            );
        }
        if frame % 10 == 0 || !fx.running {
            println!(
                "frame {frame}: running {} meshes {} segments {segs} first world t {:?}",
                fx.running,
                fx.meshes.len(),
                fx.meshes.first().map(|m| [m.world[12], m.world[13], m.world[14]])
            );
        }
        if !fx.running {
            break;
        }
    }
    for s in seen {
        println!("{s:?}");
    }
}
