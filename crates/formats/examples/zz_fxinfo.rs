// Scratch (never commit): an effect cluster's passes with their programs' inputs, constants and textures.
use aerugo_formats::dxbc::read_shader;
use aerugo_formats::effect::read_effect;
use aerugo_formats::phyre::Cluster;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let c = Cluster::parse(vfs.read(&std::env::args().nth(1).unwrap()).unwrap()).unwrap();
    let e = read_effect(&c).unwrap();
    println!("params {:?}\nswitches {:?}", e.parameters, e.switches);
    for p in &e.scene_passes {
        println!("pass {} states {:?}", p.kind, p.passes.first());
        for prog in p.programs.iter().take(1) {
            println!(
                "  inputs {:?}",
                prog.inputs
                    .iter()
                    .map(|i| format!("{}{} s{}", i.semantic, i.index, i.slot))
                    .collect::<Vec<_>>()
            );
            for code in [&prog.vertex, &prog.fragment].into_iter().flatten() {
                if let Ok(sh) = read_shader(code) {
                    for cb in &sh.constant_buffers {
                        println!(
                            "  cb {} {:?}",
                            cb.name,
                            cb.variables.iter().map(|v| v.name.clone()).collect::<Vec<_>>()
                        );
                    }
                    println!("  res {:?}", sh.resources.iter().map(|r| r.name.clone()).collect::<Vec<_>>());
                }
            }
        }
    }
}
