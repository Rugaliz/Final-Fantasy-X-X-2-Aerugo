# Aerugo

An open-source engine for **FINAL FANTASY X | X-2 HD Remaster**, written from scratch in Rust. Aerugo reads the game data
from your own copy of the Steam release and plays it with a new Vulkan renderer, on Linux and Windows.

> **FINAL FANTASY X is playable.** The game up to Luca has been played by hand; everything after it has been run and
> checked by machine only, so keep several saves and expect a fault here and there.
> **FINAL FANTASY X-2 is not playable yet.**

## What you get

- **The whole of FINAL FANTASY X:** story and voices, battles with overdrives and aeons, the Sphere Grid, Blitzball, the
  Cloisters of Trials, the Monster Arena.
- **Your saves:** Aerugo uses the original game's save folder, so you can go on from your saves, and back again in the
  original.
- **A smoother, sharper picture:** motion at your display's rate (also with FreeSync and G-Sync), any resolution and
  wide screens, sharper textures, anti-aliasing, and a 3D resolution that follows what your graphics card can do. Optional:
  fuller ambient occlusion, contact shadows, water reflections, and ray tracing on cards that can do it.
- **English or Japanese voices,** the arranged or the original music, texts in English, French, German, Italian and Spanish.
- **Keyboard and gamepads,** with their own button pictures.
- **Comfort:** cutscenes that can be skipped, larger message text, a photo mode, a page for your saves, a night mode and a mix for
  headphones.
- **Mods:** textures, models, animations, sounds, movies and the game's balance, from folders or zip files. See the
  [modding guide](docs/MODDING.md).
- **A viewer** for the game's models, textures, music and movies, which also exports them.

Not there yet: Japanese, Korean and Chinese texts, and achievements.

## Installing

You need the Steam release of *FINAL FANTASY X/X-2 HD Remaster* and a graphics card with Vulkan 1.3.
**Aerugo contains no game data;** please do not ask for game files.

1. Download the archive for your system from [Releases](https://github.com/Rugaliz/Final-Fantasy-X-X-2-Aerugo/releases) and
   unpack it anywhere.
2. Start `final_fantasy_x_x-2_aerugo` (`.exe` on Windows). It finds the game in your Steam libraries; if it does not, choose
   the game's folder under **Settings → Launcher**, or put the executable into that folder.
3. Click **FINAL FANTASY X**.

The Linux build needs glibc 2.39 or newer (Ubuntu 24.04, Fedora 40 or later). The Windows build is new: tell us how it does.

## Playing

The keys are the original PC version's; they can be changed in the settings. A gamepad works as it is.

| Key | |
|---|---|
| Arrows (with Shift: walk) | move |
| C or Enter | confirm, talk |
| X or Backspace | cancel |
| V | menu |
| Escape | pause and settings; skips a movie |
| F11 or Alt+Enter | full screen |
| cancel, held | skips the scene (see Settings → Game) |
| F10 | photo mode |

The settings are the same in the launcher and in the game's own menu.

**Saves** are kept where the original game keeps them: `Documents/SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster/FINAL FANTASY X`
(on Linux inside Steam's `compatdata/359870`). Before Aerugo writes there for the first time it makes a copy of what is in
it. Aerugo has a folder of its own only when that one cannot be found or written, or when you ask for it in the launcher.
Both games write the same autosave.

## Something wrong?

Please open an [issue](https://github.com/Rugaliz/Final-Fantasy-X-X-2-Aerugo/issues) and say where in the game it was and what
differed from the original. A save file from just before helps most; on
Windows also `log.txt` from `%APPDATA%\ffx_x-2_aerugo`.

## More

- [Modding guide](docs/MODDING.md)
- [What is new](CHANGELOG.md) and [the plan](docs/ROADMAP.md)
- [Building from source, options for development](docs/DEVELOPING.md) and [contributing](CONTRIBUTING.md)

## License

Aerugo's source code is released under the [MIT License](LICENSE). It includes
[dxbc-spirv](https://github.com/doitsujin/dxbc-spirv) (MIT) and two SPIR-V headers from
[SPIRV-Headers](https://github.com/KhronosGroup/SPIRV-Headers) in `third_party/`, under their own licences. The optional
upscaling follows AMD's [FidelityFX Super Resolution 1](https://github.com/GPUOpen-Effects/FidelityFX-FSR) (MIT). Every library
in the program is under a permissive licence; a release lists them all in `THIRD_PARTY_LICENSES.txt`.

FINAL FANTASY is a registered trademark of Square Enix Holdings Co., Ltd. Aerugo is an independent
fan project and is not affiliated with, endorsed by, or sponsored by Square Enix. All game content
belongs to its respective owners and is not distributed with this project.
