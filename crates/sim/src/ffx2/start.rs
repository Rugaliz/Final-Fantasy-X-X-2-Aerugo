//! Where FFX-2 begins, and starting it at an event from the command line.
//!
//! New Game on the title (event 0x17) clears the story and goes to the film player (event 0x11e, film 10), that to the
//! first battle's scene (0x137), that to Luca's square (0xb8), whose scene sets story 510, and that to the stadium's
//! steps (0xb9): the first place the player walks.

use aerugo_formats::Game;
use aerugo_vfs::{Language, Vfs};

use super::kernel::Table;
use super::window::SETTINGS;
use super::window::text::{NAME_COUNT, NAME_ROOM, NAMES};
use crate::save::SaveGame;

/// The story value's place in the save image, and the size kept of the image (the global block's).
const STORY: usize = 0xbec;
const IMAGE: usize = aerugo_script::memory::GLOBAL_SIZE;

/// An event as the game arrives at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrival {
    pub event: u16,
    pub entrance: u8,
    /// The event the player comes from.
    pub from: u16,
    pub story: u16,
}

/// The way of a new game up to Luca's stadium and out of it, as its scripts set it.
pub const NEW_GAME: [Arrival; 6] = [
    Arrival { event: 0x11e, entrance: 0, from: 0x17, story: 0 },
    Arrival { event: 0x137, entrance: 0, from: 0x11e, story: 0 },
    Arrival { event: 0xb8, entrance: 0, from: 0x137, story: 0 },
    Arrival { event: 0xb9, entrance: 0, from: 0xb8, story: 510 },
    Arrival { event: 0xba, entrance: 0, from: 0xb9, story: 520 },
    Arrival { event: 0xbb, entrance: 0, from: 0xba, story: 530 },
];

/// How a new game arrives at an event; any other event by its first entrance with nothing done yet.
pub fn arrival(event: u16) -> Arrival {
    NEW_GAME.into_iter().find(|a| a.event == event).unwrap_or(Arrival {
        event,
        entrance: 0,
        from: 0,
        story: 0,
    })
}

/// The save image a new game has at an arrival: what the title's New Game writes (the shared variables' word 0xf6c
/// 1, float 0xf68 100000), the settings and the party's start (the kernel's one record of them), the characters'
/// names, and the place.
pub fn new_game(a: Arrival, vfs: &Vfs, lang: Language) -> SaveGame {
    let mut image = vec![0; IMAGE];
    start_kernel(&mut image, vfs, lang);
    let mut put = |at: usize, v: &[u8]| image[at..at + v.len()].copy_from_slice(v);
    let shared = aerugo_script::memory::AREA0_OFFSET;
    put(0, &a.event.to_le_bytes());
    put(2, &a.from.to_le_bytes());
    put(0xc, &[a.entrance]);
    put(STORY, &a.story.to_le_bytes());
    put(shared + 0xf68, &100_000.0f32.to_le_bytes());
    put(shared + 0xf6c, &1u16.to_le_bytes());
    SaveGame { game: Game::Ffx2, event: None, position: None, ticks: 0, image }
}

/// What New Game takes from the kernel into the save.
fn start_kernel(image: &mut [u8], vfs: &Vfs, lang: Language) {
    if let Some(party) = Table::read(vfs, lang, "party").as_ref().and_then(|t| t.record(0)) {
        image[SETTINGS..SETTINGS + party.len()].copy_from_slice(party);
        image[SETTINGS + 1] &= 0x7f;
    }
    if let Some(characters) = Table::read(vfs, lang, "ply_save") {
        for i in 0..characters.count().min(NAME_COUNT) {
            let Some(name) = characters.name(i) else { continue };
            let room = &mut image[NAMES + i * NAME_ROOM..][..NAME_ROOM - 2];
            let n = name.len().min(room.len());
            room[..n].copy_from_slice(&name[..n]);
        }
    }
    log::error!("GAP: a new game starts without its characters' values and its items");
}

/// `NAME[@ENTRANCE[,STORY]]`: an event's name and how to arrive at it (what is left out: as a new game does).
pub fn parse(text: &str, number: impl Fn(&str) -> Option<u16>) -> Option<Arrival> {
    let (name, place) = text.split_once('@').map_or((text, None), |(n, p)| (n, Some(p)));
    let mut a = arrival(number(name)?);
    if let Some(place) = place {
        let (entrance, story) = place.split_once(',').map_or((place, None), |(e, s)| (e, Some(s)));
        a.entrance = entrance.parse().ok()?;
        if let Some(s) = story {
            a.story = s.parse().ok()?;
        }
    }
    Some(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_game_arrives_at_the_steps() {
        let s = new_game(arrival(0xb9), &Vfs::new(), Language::English);
        assert_eq!((s.image[0], s.image[2], s.image[0xc]), (0xb9, 0xb8, 0));
        assert_eq!(s.image[STORY..STORY + 2], 510u16.to_le_bytes());
    }

    #[test]
    fn places_on_the_command_line() {
        let number = |n: &str| (n == "bsil0000").then_some(120);
        assert_eq!(parse("bsil0000", number), Some(Arrival { event: 120, entrance: 0, from: 0, story: 0 }));
        assert_eq!(
            parse("bsil0000@2,900", number),
            Some(Arrival { event: 120, entrance: 2, from: 0, story: 900 })
        );
        assert_eq!(parse("nowhere", number), None);
        assert_eq!(parse("bsil0000@x", number), None);
    }
}
