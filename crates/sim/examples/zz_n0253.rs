// Scratch (never commit): every call of native 0253 (language: 0 jp/kr/ch, else 1) in the FFX event scripts, with
// the instructions after it.
use aerugo_formats::script::{Operand, Script};
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let mut paths: Vec<String> = vfs
        .archives()
        .flat_map(|(_, a)| a.entries().iter().map(|e| e.path.clone()))
        .filter(|p| p.starts_with("ffx_ps2/ffx/master/jppc/event/") && p.ends_with(".ebp"))
        .collect();
    paths.sort();
    for p in &paths {
        let Ok(d) = vfs.read(p) else { continue };
        let Ok(s) = Script::parse(&d) else { continue };
        let name = p.rsplit('/').next().unwrap().trim_end_matches(".ebp");
        for w in 0..s.workers.len() {
            let v = s.walk(w);
            for (i, insn) in v.iter().enumerate() {
                if insn.info().operand == Operand::Native && insn.operand == Some(0x0253) {
                    let tail: Vec<String> = v[i + 1..(i + 14).min(v.len())]
                        .iter()
                        .map(|x| {
                            format!(
                                "{}{}",
                                x.info().mnemonic,
                                x.operand.map(|o| format!(" {o:#x}")).unwrap_or_default()
                            )
                        })
                        .collect();
                    println!("{name} w{w} @{:#x}: {}", insn.pc, tail.join("; "));
                }
            }
        }
    }
}
