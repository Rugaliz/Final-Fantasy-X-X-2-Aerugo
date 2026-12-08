//! Scratch: read an effect DLL's OEF2 data.
use aerugo_formats::magic::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let file = std::fs::read(&path).unwrap();
    let dll = DllData::read(&file).unwrap();
    println!("base {:#x} data va {:#x} len {:#x}", dll.base, dll.va, dll.bytes.len());
    println!("candidates {:x?}", dll.oef2_candidates());
    let at = dll.offset(0x1000_4020).unwrap();
    let o = Oef2::at(&dll.bytes, at).unwrap();
    for k in [KIND_IMAGE, KIND_PALETTE, KIND_PARTICLE] {
        println!("kind {k:#x}: {} entries, first {:x?}", o.count(&dll.bytes, k), o.entry(&dll.bytes, k, 0));
    }
    let p = o.particle(&dll.bytes, 0).unwrap();
    println!("ppp at {:#x} parts {}", p.head, p.part_count(&dll.bytes));
    let part = p.part(&dll.bytes, 0).unwrap();
    println!(
        "part: record {:#x} length {:#x} until_empty {} defs {} first {:x?}",
        part.record,
        part.length,
        part.until_empty,
        part.defs.len(),
        &part.defs[..part.defs.len().min(6)]
    );
}
