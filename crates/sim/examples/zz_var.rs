// Scratch (never commit): uses of a worker's variable in an event script.
use aerugo_formats::script::Script;
fn main() {
    let mut vfs = aerugo_vfs::Vfs::new();
    vfs.mount_install(&aerugo_vfs::install_from_env().unwrap()).unwrap();
    let a: Vec<String> = std::env::args().collect();
    let (path, w, var) = (&a[1], a[2].parse::<usize>().unwrap(), u16::from_str_radix(&a[3], 16).unwrap());
    let s = Script::parse(&vfs.read(path).unwrap()).unwrap();
    let code = s.walk(w);
    for (k, i) in code.iter().enumerate() {
        if i.operand == Some(var) && i.info().mnemonic.contains("var") {
            let ctx: Vec<String> = code[k.saturating_sub(3)..(k + 8).min(code.len())]
                .iter()
                .map(|x| {
                    format!(
                        "{}{}",
                        x.info().mnemonic,
                        x.operand.map(|o| format!(" {o:#x}")).unwrap_or_default()
                    )
                })
                .collect();
            println!("@{:#x}: {}", i.pc, ctx.join("; "));
        }
    }
}
