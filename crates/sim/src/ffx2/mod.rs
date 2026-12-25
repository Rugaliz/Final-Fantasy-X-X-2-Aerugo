//! FINAL FANTASY X-2's side of the shared runtime.
//!
//! The two games run the same script machine and largely the same natives, but an id shared by both is no proof: FFX's
//! implementation serves FFX-2 only where the original's code was compared and found equal ([`same_natives`]), or was
//! read and differs in nothing but a rule of certain scenes ([`natives`]). Every other native is missing here, and
//! says so when a script calls it. Values the runtime needs from the game are [`crate::rules::Rules`].

pub mod natives;
mod same_natives;
pub mod start;

#[cfg(test)]
mod tests {
    use aerugo_formats::Game;

    use super::start;
    use crate::field::{Event, FileTable, Input};

    /// Runs an event of FFX-2 for some steps (nothing without the game's files).
    fn run(place: &str, steps: u32) -> Option<Event> {
        let install = aerugo_vfs::install_from_env()?;
        let mut vfs = aerugo_vfs::Vfs::new();
        vfs.mount_install(&install).ok()?;
        let table = FileTable::of(&vfs, Game::Ffx2)?;
        let path = |n: &str| format!("ffx_ps2/ffx2/master/jppc/event/obj/{}/{n}/{n}.ebp", &n[..2]);
        let at = start::parse(place, |n| table.event_number(&path(n))).expect("an event");
        let script = table.event_script(usize::from(at.event)).expect("its script");
        let mut event =
            Event::load(&vfs, Game::Ffx2, &script, aerugo_vfs::Language::English).expect("it opens");
        event.restore(&start::new_game(at));
        for _ in 0..steps {
            event.step(Input::default());
        }
        Some(event)
    }

    /// The first field the player walks: Luca's stadium steps, Rikku (model 0x1a) in the lead, on FFX-2's own mesh.
    #[test]
    fn the_first_field_opens() {
        let Some(e) = run("open0100", 60) else { return };
        assert!(
            e.map_model
                .as_deref()
                .is_some_and(|m| m.starts_with("ffx-2_data/") && m.ends_with("lchb01.dae.phyre"))
        );
        assert!(e.state.walk_mesh.is_some() && e.state.user_control);
        let player = e.state.player.expect("a player");
        assert_eq!(e.state.actors[player].model, Some(0x1a));
        assert_eq!(e.vm.faults, vec![]);
        assert_eq!((e.state.scene, e.state.event_number), (None, Some(0xb9)), "FFX's scene rules stay off");
    }

    /// A map only FFX-2 has (its package is not looked for among FFX's), and Yuna (model 1) on Kilika's path.
    #[test]
    fn maps_are_the_games_own() {
        let Some(e) = run("openbtl", 2) else { return };
        assert!(
            e.map_model.as_deref().is_some_and(|m| m.ends_with("lchb19.dae.phyre"))
                && e.state.walk_mesh.is_some()
        );
        let Some(e) = run("kino0000@0,1200", 30) else { return };
        let player = e.state.player.expect("a player");
        assert_eq!((e.state.actors[player].model, e.state.user_control), (Some(1), true));
        assert_eq!(e.vm.faults, vec![]);
    }
}
