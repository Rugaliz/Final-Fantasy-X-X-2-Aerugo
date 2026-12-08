// Scratch (never commit): the music project's simple events.
fn main() {
    let d = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    match aerugo_formats::fev::simple_events(&d) {
        Ok(ev) => {
            println!("{} events", ev.len());
            for e in ev.iter().take(12) {
                println!("{} {} loop {} vol {:.3}", e.name, e.group, e.looping, e.volume);
            }
        }
        Err(e) => println!("error {e:?}"),
    }
}
