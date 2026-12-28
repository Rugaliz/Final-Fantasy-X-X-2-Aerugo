# Building and developing

## Building

- Rust 1.97 or newer (`rustup` picks the pinned toolchain by itself)
- A Vulkan 1.3 capable GPU and driver
- SDL3 3.2 or newer as a system library (Linux: your distribution's `sdl3` package), or CMake to build it in (Windows)

```sh
cargo run --release                                # Linux
cargo run --release --features sdl-from-source     # Windows, or without a system SDL3
```

`scripts/package.sh` makes a clean release build into `dist/` (and, given the game folder, copies it there: started from the
game folder it finds the game by itself).

A release is made by a tag `vX.Y.Z` (the version in `Cargo.toml`, with a section in `CHANGELOG.md`): the workflow
`release.yml` builds both systems' archives into a draft release.

## Options

```sh
final_fantasy_x_x-2_aerugo --game-dir "/path/to/FINAL FANTASY FFX&FFX-2 HD Remaster"
final_fantasy_x_x-2_aerugo --list-games        # print what was detected and exit
final_fantasy_x_x-2_aerugo --portable          # keep settings and saves next to the executable
final_fantasy_x_x-2_aerugo --new-game          # start a new game of FFX right away
final_fantasy_x_x-2_aerugo --load-steam FILE   # continue from a save file (only read)
final_fantasy_x_x-2_aerugo --export WORDS      # write game files in common formats (see MODDING.md)
final_fantasy_x_x-2_aerugo --viewer            # the viewer, with the pages for scripts and the field runner
final_fantasy_x_x-2_aerugo --test-scene        # timing test scene (30 Hz simulation at display rate)
final_fantasy_x_x-2_aerugo --fps-limit 240 --present-mode mailbox
final_fantasy_x_x-2_aerugo --help              # all options
```

In the game, **F3** shows frame times. `RUST_LOG=debug` makes the log on the terminal say more; `AERUGO_NO_MODS=1` starts
without the mods.

## Folders

| | Linux | Windows |
|---|---|---|
| Settings, Aerugo's own saves, exports, mods | `~/.config/ffx_x-2_aerugo` (or `$XDG_CONFIG_HOME`) | `%APPDATA%\ffx_x-2_aerugo` |
| Translated shaders (may be deleted) | `~/.cache/ffx_x-2_aerugo` | `%LOCALAPPDATA%\ffx_x-2_aerugo` |

When the first cannot be written, or with `--portable`, it is `aerugo-portable/` next to the executable.

## Where to read on

[ARCHITECTURE.md](ARCHITECTURE.md) for how the crates fit together, [formats/](formats) for the game's file formats,
[saves.md](saves.md), [script-vm.md](script-vm.md), and [CONTRIBUTING.md](../CONTRIBUTING.md) for the rules and the tests.
