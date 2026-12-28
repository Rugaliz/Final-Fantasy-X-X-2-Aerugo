# Changelog

## Unreleased

- **Cutscenes can be skipped:** hold cancel for a moment, or let the setting skip them all. The game's scripts run to the scene's
  end unseen, so items, party and story are as if you had watched. Choices, battles and small games still wait for you.
- **Photo mode** (F10, or both sticks pressed in): the game stands still, the camera flies, Enter saves a picture among your
  pictures.
- **Saves** have a page of their own in the launcher: where, when and with whom each was made; copies, backups, and removing
  them without deleting anything.
- **Sound:** a mix for headphones, surround for six speakers, a night mode, and no sound in the background if you like.
- **Picture, all off by default:** a full ambient occlusion that gives faces, hair and clothes depth without darkening the painted
  scenery (it also works without MSAA); contact shadows of the characters; and lakes and rivers that mirror what stands at them.
- **Message text size** up to 150%, and a choice of button pictures: keyboard, Xbox or PlayStation.

## 0.2.0 (2026-12-28)

- **Mods:** textures (PNG, DDS), models and animations (glTF), sounds and music (WAV, OGG), movies, and the game's balance as
  spreadsheets, from folders or zip files. Mods made for the original's External File Loader work too. See
  [docs/MODDING.md](docs/MODDING.md).
- **Viewer & Mods** in the launcher: the game's models with their animations, textures, music and sounds, movies, maps and tables,
  with buttons to export them.
- **Saves are shared with the original game:** Aerugo uses its save folder (also Steam's on Linux), after making a copy of what is
  in it. The launcher brings earlier Aerugo saves over, without writing over any.
- **Sharp upscaling**, off by default: with a 3D resolution below 100% the picture is enlarged with its edges kept.
- **FreeSync / G-Sync**, a setting for displays with a variable rate: keeps the game just below the display's rate, where such
  displays work best.
- **Movies on Windows:** 0.1.0 needed a video library (libvpx) that Windows does not have, so no movie played there. The
  decoder is now part of the program, on Linux too, and works ahead on a thread of its own.
- **Windows:** no console window opens beside the game any more. What it said is in `log.txt` in Aerugo's settings folder
  (`%APPDATA%\ffx_x-2_aerugo`), and a failed start says why in a window.
- The title screen has its band of fire and water.
- Fixed: leaving the load screen on the title led to an empty map with the menu.
- Fixed: v-sync could hold the game at 15 to 20 pictures a second with a driver that does not tell when a picture was shown.
- Every library in the program is under a permissive licence (one under the MPL is gone).

## 0.1.0 (2026-12-28)

The first release. You need your own copy of the Steam release of *FINAL FANTASY X/X-2 HD Remaster*; Aerugo contains no
game data.

**FINAL FANTASY X** can be started, saved, loaded and played. The part up to the S.S. Winno, on the way to
Luca, has been played by hand. Everything after it (the story, the battles, Blitzball, the trials, many of the late
game's side quests) has only been run and checked by machine, so expect faults there, and keep several saves.

**FINAL FANTASY X-2** is not playable yet: its first fields open, without battles or sound.

What is in it:

- The story's fields and scenes, with voices and movies; shops, save spheres, treasure, the Cloisters of Trials.
- Battles with overdrives, aeons and their summonings; the effects of all the spells and attacks the game can open.
- The menus, the Sphere Grid, the tutorials, Blitzball, the Monster Arena.
- Saves of the original release can be read; they are never changed.
- A launcher with all the settings; the game's own Esc menu has the same ones.
- Motion at the display's rate, wide screens, a 3D resolution that follows what the graphics card can do, keyboard and gamepads.

Known to be missing or untested:

- Japanese, Korean and Chinese text; achievements.
- The Windows build is compiled and tested automatically, but nobody has played with it yet.
- Little after the early game has been compared with the original running.
