//! Simulation runtime shared by both games.
//!
//! Game logic runs at a fixed tick ([`tick::GAME_TICK_HZ`]) and publishes a [`snapshot::Snapshot`] per tick.
//! Rendering interpolates between snapshots, so any display rate shows smooth motion while the logic keeps
//! the original timing. This crate has no graphics, audio or window dependencies.

pub mod auto_abilities;
pub mod battle;
pub mod button_icons;
pub mod camera_move;
pub mod chr;
pub mod control;
pub mod encounter;
pub mod escmenu;
pub mod et;
pub mod event_camera;
pub mod ffx2;
pub mod field;
pub mod flash;
pub mod follow_camera;
pub mod items;
pub mod main_menu;
pub mod menu_seq;
pub mod menu_text;
pub mod msgwin;
pub mod new_game;
pub mod ppp;
pub mod results;
pub mod rules;
pub mod save;
pub mod saveload;
pub mod smonitor;
pub mod snapshot;
pub mod special_features;
pub mod stats;
pub mod test_scene;
pub mod tick;
pub mod traced_tables;
pub mod trigger;
pub mod ui2d;
pub mod workers;

pub use snapshot::{Item, Snapshot, Transform, interpolate};
pub use tick::{FixedTimestep, GAME_TICK_HZ, Steps};

/// Keeps the last two snapshots of a simulation.
#[derive(Debug, Clone, Default)]
pub struct SnapshotPair {
    pub prev: Snapshot,
    pub cur: Snapshot,
}

impl SnapshotPair {
    pub fn push(&mut self, snapshot: Snapshot) {
        self.prev = std::mem::replace(&mut self.cur, snapshot);
    }

    /// Items to draw: interpolated, or the current snapshot when interpolation is off.
    pub fn frame(&self, alpha: f32, interpolate_on: bool, out: &mut Vec<Item>) {
        if interpolate_on {
            interpolate(&self.prev, &self.cur, alpha, out);
        } else {
            out.clear();
            out.extend_from_slice(&self.cur.items);
        }
    }
}
