//! The fights that may start where the player walks, looked up before one does: the files their set-up reads and the
//! models they show, so that the host has them at hand and the picture does not stop when one starts. (Aerugo's own: the
//! original reads them behind its breaking screen, whose first frame waits.) Nothing of the game's state changes: the set-ups
//! are tried on copies.

use std::sync::Arc;

use aerugo_formats::Game;
use aerugo_vfs::Vfs;

use super::rng_streams::RngStreams;
use super::{Event, FileTable, chr_path_of_model, map_paths_by_number, model_path};
use crate::battle::records::{self as r, Fields};
use crate::battle::{BattleTables, Encounter, bodies, setup};
use crate::encounter::{Battle, EncounterTable};

/// The place's fights: which ones they are ([`Place`]) and what a set-up reads of the game.
#[derive(Debug, Clone)]
pub struct BattlesAhead {
    pub place: Place,
    encounters: Arc<EncounterTable>,
    tables: Arc<BattleTables>,
    save: Vec<u8>,
    random: RngStreams,
    field_map: Option<u16>,
}

/// An encounter area's group, and who fights there (the front three and what they hold).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub area: usize,
    pub group: usize,
    party: [u8; 3],
}

/// The save image's front line (setup.rs).
const FRONT_LINE: usize = 0x3d58;

impl Event {
    /// Where fights may start now: none while the walk is not counted at all.
    pub fn battle_place(&self) -> Option<Place> {
        let s = &self.state;
        let image = &self.vm.memory.global[0];
        if s.battle.is_some() || s.encounters_off || image.len() < 0x14 || image[0x13] & 6 == 0 {
            return None;
        }
        let area = s.encounters.as_ref()?.area(self.encounter_area_id())?;
        let front = image.get(FRONT_LINE..FRONT_LINE + 3)?;
        Some(Place { area, group: usize::from(image[0x10]), party: [front[0], front[1], front[2]] })
    }

    /// The encounter area in force: the one scripts set, else the save image's.
    pub(super) fn encounter_area_id(&self) -> i32 {
        let image = &self.vm.memory.global[0];
        if self.state.encounter_area > 0 {
            self.state.encounter_area
        } else {
            i32::from(u16::from_le_bytes([image[4], image[5]]))
        }
    }

    pub fn battles_ahead(&self) -> Option<BattlesAhead> {
        if self.game != Game::Ffx {
            return None;
        }
        Some(BattlesAhead {
            place: self.battle_place()?,
            encounters: self.state.encounters.clone()?,
            tables: self.state.battle_tables.clone()?,
            save: self.vm.memory.global[0].to_vec(),
            random: self.state.rng_streams.clone(),
            field_map: self.map_number().and_then(|n| u16::try_from(n).ok()),
        })
    }
}

impl BattlesAhead {
    /// The HD models the fights show, the likeliest needed first (the ground, the party with its weapons, the monsters); the
    /// files their set-ups read are kept in `vfs`. Any thread.
    pub fn read(&self, vfs: &Vfs) -> Vec<String> {
        let mut models = Vec::new();
        let Some(files) = FileTable::load(vfs) else { return models };
        let Some(group) =
            self.encounters.areas.get(self.place.area).and_then(|a| a.groups.get(self.place.group))
        else {
            return models;
        };
        if Some(group.map) != self.field_map {
            let (model, layers) = map_paths_by_number(vfs, &files, group.map);
            models.extend(model.into_iter().chain(layers));
        }
        let started = std::time::Instant::now();
        let mut bodies = Vec::new();
        vfs.reading_ahead(|| {
            if let Some(system) = files.path(crate::battle::BATTLE_SET, 1) {
                let _ = vfs.read(&system);
            }
            for (formation, &(id, _)) in group.formations.iter().enumerate() {
                let battle = Battle {
                    area: self.place.area,
                    group: self.place.group,
                    formation,
                    formation_id: id,
                    scripted: false,
                };
                self.try_out(vfs, &files, battle, &mut bodies);
            }
            for path in &bodies {
                body_files(vfs, path);
            }
        });
        log::debug!(
            "the fights of {} ({:?}) looked at in {:.0} ms",
            self.encounters.areas[self.place.area].name,
            group.formations.iter().map(|f| f.0).collect::<Vec<_>>(),
            started.elapsed().as_secs_f32() * 1000.0
        );
        models.extend(bodies);
        models
    }

    /// A fight's set-up on copies: the models of everyone in it, the party's before the monsters'.
    fn try_out(&self, vfs: &Vfs, files: &FileTable, battle: Battle, models: &mut Vec<String>) {
        let Some(encounter) = Encounter::new(&self.encounters, battle) else { return };
        let inputs = setup::Inputs { vfs, files, tables: &self.tables };
        let (mut save, mut random) = (self.save.clone(), self.random.clone());
        let mut b = match setup::start(&inputs, encounter, &mut save, &mut random) {
            Ok(b) => b,
            // (Said when it is fought.)
            Err(_) => return,
        };
        let mut add = |id: u16| {
            if let Some(p) = model_path(Game::Ffx, id).filter(|p| vfs.exists(p) && !models.contains(p)) {
                models.push(p);
            }
        };
        for slot in 0..r::PARTY_SLOTS {
            if b.records.get(slot).u8_at(r::ACTIVE) != 0 {
                add(b.records.get(slot).u32_at(r::MODEL) as u16);
                bodies::cue_weapons(&mut b, &save, slot, 3);
                for e in std::mem::take(&mut b.read_cue) {
                    add(e.file);
                }
            }
        }
        for slot in r::FIRST_MONSTER..r::FIRST_MONSTER + r::MONSTERS {
            let rec = b.records.get(slot);
            if rec.u16_at(r::CHARACTER) != 0xffff && rec.u8_at(r::PRESENT) != 0 {
                add(rec.u32_at(r::MODEL) as u16);
            }
        }
        // Those who may be called in.
        for slot in 0..r::PARTY_SLOTS {
            let rec = b.records.get(slot);
            if rec.u8_at(r::ACTIVE) == 0 && rec.u8_at(r::PRESENT) != 0 {
                add(rec.u32_at(r::MODEL) as u16);
            }
        }
    }
}

/// The files the engine reads of a body, besides its HD model: its character data, its cloth and its battle motions.
fn body_files(vfs: &Vfs, model: &str) {
    if let Some(chr) = chr_path_of_model(model) {
        let _ = vfs.read(&chr);
        if let Some((dir, _)) = chr.split_once("/mdl/") {
            for set in 0..2 {
                let _ = vfs.read(&format!("{dir}/mot/resident{set}.mgrp"));
            }
        }
    }
    if let Some((dir, _)) = model.split_once("/mdl/")
        && let Some(name) = dir.rsplit('/').next()
    {
        for kind in ["cdf", "ahwin32"] {
            let _ = vfs.read(&format!("{dir}/{name}.{kind}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fights of the road to Kilika's temple: their ground, their monsters and the party, and the files they read at
    /// hand; the game as it was.
    #[test]
    fn the_woods_fights_are_known_before_they_start() {
        let Some(install) = aerugo_vfs::install_from_env() else { return };
        let mut vfs = Vfs::new();
        vfs.mount_install(&install).unwrap();
        let path = "ffx_ps2/ffx/master/jppc/event/obj/kl/klyt0000/klyt0000.ebp";
        let mut e = Event::load(&vfs, Game::Ffx, path, aerugo_vfs::Language::English).unwrap();
        let table = e.state.encounters.clone().unwrap();
        let area = table.areas.iter().find(|a| a.name == "klyt00").expect("the woods' area");
        e.state.encounter_area = i32::from(area.id);
        e.vm.memory.global[0][0x13] |= 2;
        e.vm.memory.global[0][0x10] = 0;
        let before = (e.vm.memory.global[0].to_vec(), e.state.rng_streams.clone());
        let ahead = e.battles_ahead().expect("fights here");
        let models = ahead.read(&vfs);
        assert!(models.iter().any(|m| m.contains("/btlmap/klyt/")), "{models:?}");
        assert!(models.iter().any(|m| m.contains("/chr/mon/")), "{models:?}");
        assert_eq!((e.vm.memory.global[0].to_vec(), e.state.rng_streams.clone()), before);
        // (A place without counted walks has none.)
        e.vm.memory.global[0][0x13] &= !6;
        assert!(e.battle_place().is_none());
    }
}
