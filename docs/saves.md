# Saves

Scripts read and write the game's state by offset in the **save image**: the first global memory block of the
script machine (FFX: 0x68C0 bytes). A save is that image plus where to resume.

## Aerugo's container (`.aesv`)

| Field | Type |
|---|---|
| magic `AERUGOSV` | 8 bytes |
| version (1) | `u16` |
| game (0 FFX, 1 FFX-2) | `u8` |
| has position | `u8` |
| game time in ticks | `u64` |
| player position | 3 × `f32` |
| event script path | `u16` length + UTF-8 |
| save image | `u32` length + bytes |
| CRC-32 (IEEE) of everything before it | `u32` |

Saves are written through a temporary file and renamed, so an interrupted write never replaces a good save.
Loading checks the magic, the version and the checksum.

## The game's own files (`ffx_000` … `ffx_199`)

Aerugo saves FINAL FANTASY X in the original's format: a 0x40-byte header (the save counter, the party, the language, the place, the
play time, the leader's name, a CRC-16) followed by the save image; `ffx_000` is the autosave. The original loads them, and
Aerugo loads the original's.

They are kept in the original's folder, `Documents/SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster/FINAL FANTASY X`:

- Windows: the user's documents, wherever the system has them.
- Linux: the game's Proton prefix, `steamapps/compatdata/359870/pfx/drive_c/users/steamuser/Documents` of the Steam library the game is
  in, or of another; then the user's own documents (plain Wine).

Of several, the one saved into last is used. Before Aerugo writes among them for the first time, they are copied to `backup of the
original's saves` in its own folder. Aerugo's own `saves` folder is used instead when the original's cannot be found or
written, with `--portable`, or when the player asks for it in the launcher. (`crates/aerugo/src/savedir.rs`)
