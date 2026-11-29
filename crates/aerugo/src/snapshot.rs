//! A frame snapshot: what the game screen's draw reads of the game's state, copied out after a step. The draw
//! path is being moved onto it group by group, so that the game's steps can run on a thread of their own while
//! the screen draws from the newest snapshots; a group that has moved no longer reads the state itself.
//!
//! Moved so far: the scene's settings (the camera's lens and roll, the fog and background the scripts set, the
//! lights, the screen's fade passes, the map groups hidden, the scene's identity and time).

use aerugo_sim::field::{Event, FieldLights, FogOverride};

/// The scene's settings of a step.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneSnapshot {
    /// The event's steps so far (30 a second: the scene's clock).
    pub tick: u64,
    /// The camera's distance to the screen plane (its field of view; 0 until a script sets it) and its roll.
    pub screen_distance: f32,
    pub roll: f32,
    /// What the scripts set over the map's fog, and the background colour they set (none: the map's).
    pub fog: FogOverride,
    pub background: Option<[f32; 3]>,
    pub lights: FieldLights,
    /// The screen's fade passes this step: colour and alpha, and the blend flags.
    pub fades: Vec<([f32; 4], u32)>,
    /// Map groups not drawn (bit per mesh instance group).
    pub hidden_map_groups: u32,
    /// The scene's map id and event number, and the story progress (the save image's u16 at 0xbec).
    pub map_id: u32,
    pub event: u32,
    pub progress: u32,
}

impl SceneSnapshot {
    pub fn of(event: &Event) -> SceneSnapshot {
        let st = &event.state;
        SceneSnapshot {
            tick: event.tick,
            screen_distance: st.camera.screen_distance,
            roll: st.camera.roll,
            fog: st.fog,
            background: st.background,
            lights: st.lights,
            fades: st
                .screen
                .passes
                .iter()
                .map(|p| ([p.rgb[0], p.rgb[1], p.rgb[2], p.alpha], p.flags))
                .collect(),
            hidden_map_groups: st.hidden_map_groups,
            map_id: st.map_id,
            event: u32::from(st.scene.unwrap_or(0)),
            // (Global area 0 is the save image.)
            progress: event.vm.memory.global[0]
                .get(0xbec..0xbee)
                .map_or(0, |b| u32::from(u16::from_le_bytes([b[0], b[1]]))),
        }
    }
}
