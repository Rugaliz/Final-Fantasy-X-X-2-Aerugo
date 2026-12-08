// Scratch (never commit): every call of native 0253 (0 jp/kr/ch, 1 the others) in the FFX event scripts, the code
// it runs for each answer (walked from the call with the answer 0 and with 1, following jumps whose condition
// comes from the answer, until the two walks meet), and what differs between the two walks.
use aerugo_formats::script::{Instruction, Script};
use std::collections::HashMap;

fn txt(i: &Instruction) -> String {
    format!("{}{}", i.info().mnemonic, i.operand.map(|o| format!(" {o:#x}")).unwrap_or_default())
}

/// The walk for answer `v`: the instructions run, by pc.
fn walk(code: &[Instruction], at: &HashMap<u32, usize>, labels: &[u32], start: usize, v: i32) -> Vec<usize> {
    let (mut i, mut out) = (start, Vec::new());
    let mut stack: Vec<Option<i32>> = vec![Some(v)];
    let mut xr: Option<i32> = None;
    while i < code.len() && out.len() < 400 {
        let ins = &code[i];
        out.push(i);
        let m = ins.info().mnemonic;
        let mut next = i + 1;
        match m {
            "push.imm" => stack.push(ins.operand.map(|o| o as i16 as i32)),
            "pop.xr" => xr = stack.pop().flatten(),
            "push.xr" => stack.push(xr),
            "eq" | "ne" => {
                let (b, a) = (stack.pop().flatten(), stack.pop().flatten());
                stack.push(a.zip(b).map(|(a, b)| i32::from((a == b) == (m == "eq"))));
            }
            "jump" => {
                let to = labels[ins.operand.unwrap() as usize];
                next = at[&to];
            }
            "pop.ar.jump.if" | "pop.ar.jump.unless" => {
                let c = stack.pop().flatten();
                let Some(c) = c else { break };
                if (c != 0) == (m == "pop.ar.jump.if") {
                    next = at[&labels[ins.operand.unwrap() as usize]];
                }
            }
            "end" | "ret" => break,
            _ => stack.clear(),
        }
        i = next;
    }
    out
}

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
            let code = s.walk(w);
            let at: HashMap<u32, usize> = code.iter().enumerate().map(|(k, x)| (x.pc, k)).collect();
            let labels = &s.workers[w].labels;
            for (k, ins) in code.iter().enumerate() {
                if !(ins.operand == Some(0x0253) && ins.info().mnemonic.starts_with("call")) {
                    continue;
                }
                let (a, b) = (walk(&code, &at, labels, k + 1, 0), walk(&code, &at, labels, k + 1, 1));
                // Where the walks meet: the first pc of walk 1 that walk 0 also runs, past their shared start.
                let shared = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
                let meet = b[shared..]
                    .iter()
                    .find_map(|x| a[shared..].iter().position(|y| y == x).map(|pa| (pa, *x)));
                let (ea, eb) = match meet {
                    Some((pa, x)) => {
                        (shared + pa, shared + b[shared..].iter().position(|y| *y == x).unwrap())
                    }
                    None => (a.len(), b.len()),
                };
                let show = |v: &[usize]| {
                    v.iter()
                        .map(|&j| txt(&code[j]))
                        .filter(|t| {
                            !t.starts_with("jump") && !t.starts_with("pop.ar") && t != "push.xr" && t != "eq"
                        })
                        .collect::<Vec<_>>()
                        .join("; ")
                };
                println!("{name} w{w} @{:#x}{}", ins.pc, if meet.is_none() { " (no meet)" } else { "" });
                println!("  0: {}", show(&a[shared..ea]));
                println!("  1: {}", show(&b[shared..eb]));
            }
        }
    }
}
