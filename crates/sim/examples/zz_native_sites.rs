//! Scratch (not committed): every field native registration in order; for each id the line used (last) and the
//! overridden ones. Output: id \t used file:line \t overridden file:line ...
use aerugo_formats::Game;
use aerugo_script::natives::Natives;
use std::collections::BTreeMap;
fn main() {
    let mut n: Natives<aerugo_sim::field::FieldState> = Natives::new(Game::Ffx);
    aerugo_sim::field::register(&mut n);
    let mut by: BTreeMap<u16, Vec<String>> = BTreeMap::new();
    for (id, l) in n.registration_sites() {
        by.entry(id).or_default().push(format!("{}:{}", l.file(), l.line()));
    }
    for (id, v) in by {
        let (last, rest) = v.split_last().unwrap();
        println!("{id:04x}\t{last}\t{}", rest.join(" "));
    }
}
