// Scratch (never commit): scripts calling the effect natives (00db/00dc/00de), with the preceding instructions.
use aerugo_formats::script::{Operand, Script};
use aerugo_vfs::{Vfs, install_from_env};
fn main() {
    let mut vfs = Vfs::new();
    vfs.mount_install(&install_from_env().unwrap()).unwrap();
    for p in std::env::args().skip(1) {
        let d = vfs.read(&p).unwrap();
        let s = Script::parse(&d).unwrap();
        for w in 0..s.workers.len() {
            let v = s.walk(w);
            for (i, insn) in v.iter().enumerate() {
                if insn.info().operand == Operand::Native && matches!(insn.operand, Some(0xdb | 0xdc | 0xde))
                {
                    let prev: Vec<String> =
                        v[i.saturating_sub(3)..i].iter().map(|x| format!("{:?}", x)).collect();
                    println!("{p} w{w} {:04x} after {:?}", insn.operand.unwrap(), prev);
                }
            }
        }
    }
}
