//! What the two games' shared runtime takes from the game it runs: folders, numbers and the few engine rules that
//! differ. FFX's values are the ones the runtime was built on; FFX-2's natives are in [`crate::ffx2`].

use aerugo_formats::Game;

/// A game's values.
#[derive(Debug, PartialEq)]
pub struct Rules {
    /// The numbered files' folder (`cdrom.fid`, `cdrom.fnd`).
    pub file_numbers: &'static str,
    /// The original data's folder: `{master}/jppc`, `{master}/new_uspc`, …
    pub master: &'static str,
    /// The remaster's data folder.
    pub remaster: &'static str,
    /// The bit of a map number that marks a map made for battles (FFX-2's numbers use it as any other).
    pub battle_map_bit: u16,
    /// The save image's three party slots.
    pub party_slots: usize,
    /// Player control turned on or off also ends every move and turn of the player's worker, and stands its body
    /// still, facing where the worker does.
    pub control_rests_the_player: bool,
    /// A worker's evenly timed turn over no frames is done at once; otherwise it stays at its start for a frame.
    pub turn_in_no_frames_is_done: bool,
    /// A body turns, stands and looks by FFX-2's rules ([`crate::ffx2::body`]).
    pub second_bodies: bool,
    /// The event a map change without a fade takes 30 frames to leave.
    pub slow_to_leave: u16,
    /// While the save names the title, a map change leaves that name but for these events.
    pub title_keeps_its_name: Option<&'static [i32]>,
    /// The maps with a 3D model whose picture is cropped all the same, as those without one are.
    pub cropped_maps: &'static [u32],
}

const FFX: Rules = Rules {
    file_numbers: "ffx_ps2/ffx/proj/battle/jp/cddata",
    master: "ffx_ps2/ffx/master",
    remaster: "ffx_data",
    battle_map_bit: 0x400,
    party_slots: 0x3d58,
    control_rests_the_player: false,
    turn_in_no_frames_is_done: false,
    second_bodies: false,
    slow_to_leave: 0x109,
    title_keeps_its_name: None,
    cropped_maps: &[
        0x159c, 0x9ce, 0xfd1, 0x37, 0xd88, 0xa5, 0xa3c, 0x2394, 0x16b1, 0x1e63, 0x8d7, 0x15ba, 0x1dfe,
        0x11ee, 0xa27, 0x170a, 0x245b, 0x107, 0x1b3b, 0xe58, 0x2039, 0x605, 0x13c4, 0x20a7, 0x2114, 0x28e,
        0x182b, 0x229d, 0xc58, 0x2470,
    ],
};

const FFX2: Rules = Rules {
    file_numbers: "ffx_ps2/ffx2/proj/battle/jp/cddata",
    master: "ffx_ps2/ffx2/master",
    remaster: "ffx-2_data",
    battle_map_bit: 0,
    party_slots: 0x77e8,
    control_rests_the_player: true,
    turn_in_no_frames_is_done: true,
    second_bodies: true,
    slow_to_leave: 0x17,
    title_keeps_its_name: Some(&[0x11e, 0x164]),
    cropped_maps: &[0x1dfe, 0x229d, 0x245b, 0xa27, 0xe58, 0x1b3b, 0x28e, 0x37, 0x11ee],
};

impl Rules {
    pub fn of(game: Game) -> &'static Rules {
        match game {
            Game::Ffx => &FFX,
            Game::Ffx2 => &FFX2,
        }
    }
}
