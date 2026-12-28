# Aerugo

An open-source, from-scratch engine reimplementation of **FINAL FANTASY X | X-2 HD Remaster**, written in Rust.

Aerugo reads the game data from your own installed copy of the Steam release and runs it with a new engine:
a Vulkan renderer, SDL3 for windowing, input and audio, and a faithful reimplementation of the game logic.

> **Status: in development.** The early part of FINAL FANTASY X can be played, battles included; the game has not
> been played through to the end yet. FINAL FANTASY X-2 is at its very first steps. There are no ready-made builds
> yet: see [Building](#building).

## What works

**FINAL FANTASY X**

- The field: story scenes with voices and movies, walking, talking, treasure, shops, save spheres, the maps' effects.
- Battles: the party's and the enemies' commands, overdrives, aeons and their summonings, results.
- The menus, the Sphere Grid, the tutorials, saving and loading (saves of the original release can be read).
- Smooth motion at the display's rate, wide screens, picture settings, keyboard and gamepads.

Still missing or not tried:

- Some of the later spells' and attacks' effects are not drawn yet (about one effect file in ten is left).
- Every map and battle has been run automatically, but only the early game has been played by hand. Expect faults
  after it. A Blitzball match runs, but nobody has played one yet, and part of its display is drawn wrongly.
- Text and voices: the Western languages come first; Japanese, Korean and Chinese text follow later.

**FINAL FANTASY X-2**: the first fields open, with their scenes, messages and people to talk to. No battles, no sound.

If something looks or behaves differently from the original, please open an issue and say where in the game it was
(a save file helps). The plan is in [docs/ROADMAP.md](docs/ROADMAP.md).

## Goals

- Faithful game logic for FINAL FANTASY X and FINAL FANTASY X-2 (including Last Mission), tick for tick.
- Any resolution up to 8K, aspect ratios from 4:3 to 32:9, display rates of 240 Hz and above
  (the simulation keeps the original tick rate; rendering interpolates between ticks).
- High-quality audio: 32-bit float mixing, high-quality resampling, English or Japanese voices.
- One executable with a launcher that detects which games are installed.
- Built-in developer tools: asset browser, model and map viewers.
- Linux and Windows.

## You need your own copy of the game

Aerugo contains **no game data**. It needs the Steam release of *FINAL FANTASY X/X-2 HD Remaster*
installed on your machine; it finds the installation automatically or you can point it at the folder.
Please do not open issues asking for game files.

## Building

Requirements:

- Rust 1.97 or newer (`rustup` picks the pinned toolchain automatically)
- A Vulkan 1.3 capable GPU and driver
- SDL3 3.2 or newer as a system library (Linux: your distribution's `sdl3` package; Windows: see
  [CONTRIBUTING.md](CONTRIBUTING.md))

```sh
cargo run --release
```

The executable is `final_fantasy_x_x-2_aerugo`. `scripts/package.sh` makes a clean release build of it into
`dist/` (and, given the game folder, copies it there: started from the game folder it finds the game by itself).

In the launcher, **Final Fantasy X** opens the title screen, where you start a new game or load a save (or start a
new game right away with `cargo run --release -- --new-game`). Its picture and logo come from your own copy of the
game. The settings open in the same window; the game's own Esc menu (System setting) has the same ones, and a change
in one is a change in the other. The first start picks settings that suit your graphics card; with **3D resolution**
on Automatic the picture gets as fine as the card can draw 60 times a second.

Keys on the game screen are the original PC version's defaults: **arrows** move (Shift: walk), **C** or
**Enter** confirm and talk, **X** or **Backspace** cancel, **V** the menu (triangle), **Z** square, **S / D**
L1 / R1, **Page Up / Page Down** L2 / R2, **B** start, **N** select; **Escape** skips a movie or opens the pause
menu (resume or quit to the launcher). Button pictures in texts show the keys, or the pad's buttons once the pad
is used.

Useful options:

```sh
cargo run --release -- --game-dir "/path/to/FINAL FANTASY FFX&FFX-2 HD Remaster"
cargo run --release -- --list-games        # print what was detected and exit
cargo run --release -- --portable          # keep settings next to the executable
cargo run --release -- --test-scene        # timing test scene (30 Hz simulation at display rate)
cargo run --release -- --new-game          # start a new game of FFX right away
cargo run --release -- --load-steam FILE   # continue from a save of the original release (only read)
cargo run --release -- --viewer            # asset viewer: tables, textures, models, maps, sounds, movies, scripts
cargo run --release -- --fps-limit 240 --present-mode mailbox
cargo run --release -- --help              # all options
```

The asset viewer shows Japanese, Chinese and Korean text with a system font (Noto Sans CJK on Linux, the
standard CJK fonts on Windows); nothing is bundled.

Keys: **F3** debug panel, **F11** or **Alt+Enter** fullscreen, **Esc** back to the launcher.
Settings and saves are stored in your user folder for them: `~/.config/ffx_x-2_aerugo` on Linux (or under
`$XDG_CONFIG_HOME`), `%APPDATA%\ffx_x-2_aerugo` on Windows. If that cannot be written, or with `--portable`, they go to
`aerugo-portable/` next to the executable. (What an earlier version kept in `aerugo` is copied over the first time; the old
folder is left as it was.) Translated shaders are kept in the folder for caches (`~/.cache/ffx_x-2_aerugo`,
`%LOCALAPPDATA%\ffx_x-2_aerugo`) and may be deleted at any time.

## License

Aerugo's source code is released under the [MIT License](LICENSE). It includes
[dxbc-spirv](https://github.com/doitsujin/dxbc-spirv) (MIT) and two SPIR-V headers from
[SPIRV-Headers](https://github.com/KhronosGroup/SPIRV-Headers) in `third_party/`, under their own licences.

FINAL FANTASY is a registered trademark of Square Enix Holdings Co., Ltd. Aerugo is an independent
fan project and is not affiliated with, endorsed by, or sponsored by Square Enix. All game content
belongs to its respective owners and is not distributed with this project.
