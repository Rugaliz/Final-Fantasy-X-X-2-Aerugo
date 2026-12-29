# Changelog

## 0.2.1 (2026-12-29)

**Fixed**

- **"The logical device has been lost"** after New Game or loading a save, reported on Windows with an NVIDIA card. The first
  pictures of a new place could be drawn before its models had fully arrived on the graphics card, and a place's textures were
  enlarged in one long job, which Windows stops after two seconds. Both are put right. We have no such computer to try it on: if it
  still happens, please send `log.txt` from Aerugo's settings folder (`%APPDATA%\ffx_x-2_aerugo`), which now says what the driver
  knows about it.

**New and better**

- **Ray tracing,** four settings, all off by default, for graphics cards that can do it. The scenery keeps its painted look:
  - *Shadows:* characters throw the shadow of their whole body along the ground, away from the scene's light, and shade
    themselves and each other. Where the painting is in shade already, nothing is darkened twice. The full ambient occlusion
    comes with it.
  - *Surroundings:* the colours around a character tint it; how bright it is does not change.
  - *Magic light:* spells and other magic light up what is around them, and characters stand in the way of that light.
  - *Reflections:* water also mirrors what is off the screen, and shiny metal shows the room it is in.
- **Foreign pictures now and then,** most of all in Blitzball, are gone: with smooth motion the haze before the camera stood still for
  a moment every two seconds and swept through the picture, and a camera swinging close round a player jerked.
- **Full ambient occlusion and contact shadows** cost about a third of what they did, and every picture a little less.
- **FreeSync / G-Sync** comes on where it did not: the full-screen window could be left a little shorter than the display. With it the
  game no longer waits for the display while the display waits for the game, which made pictures late, the more so the busier the
  card was.
- **Contact shadows** have soft edges, and the **full ambient occlusion** no longer shows triangles on clothes and skin, dotted
  lines where two pieces of the scenery meet, nor specks along hair, ribbons, chains and other thin things.
- Weapons held in scenes move as in battle: the Brotherhood's tassels hang instead of standing out stiffly.
- Lulu puts her doll away after the fight on the Al Bhed's ship.
- The line about holding cancel to skip a scene stays away until cancel is pressed. Cancel held from before the scene does not
  count.

## 0.2.0 (2026-12-28)

**New**

- **Cutscenes can be skipped:** hold cancel for a moment, or let the setting skip them all. The game's scripts run to the scene's
  end unseen, so items, party and story are as if you had watched. Choices, battles and small games still wait for you.
- **Saves are shared with the original game:** Aerugo uses its save folder (also Steam's on Linux), after making a copy of what is
  in it. The launcher brings earlier Aerugo saves over, without writing over any.
- **Mods:** textures (PNG, DDS), models and animations (glTF), sounds and music (WAV, OGG), movies, and the game's balance as
  spreadsheets, from folders or zip files. Mods made for the original's External File Loader work too. See
  [docs/MODDING.md](docs/MODDING.md).
- **Viewer & Mods** in the launcher: the game's models with their animations, textures, music and sounds, movies, maps and tables,
  with buttons to export them.
- **Saves page** in the launcher: where, when and with whom each was made; copies, backups, and removing them without deleting
  anything.
- **Photo mode** (F10, or both sticks pressed in): the game stands still, the camera flies, Enter saves a picture among your
  pictures.
- **The launcher says what the remaster has** for each setting, in orange where yours is another, and sets a page back to it.
- **FreeSync / G-Sync**, a setting for displays with a variable rate.
- **Picture, all off by default:** a full ambient occlusion that gives faces, hair and clothes depth (it also works without MSAA),
  contact shadows, water reflections, and sharp upscaling for a 3D resolution below 100%.
- **Sound:** a mix for headphones, surround for six speakers, a night mode, and no sound in the background if you like.
- **Message text size** up to 150%, and a choice of button pictures: keyboard, Xbox or PlayStation.
- The title screen has its band of fire and water.

**Fixed**

- **Movies on Windows:** 0.1.0 needed a video library that Windows does not have, so no movie played there. The decoder is now part
  of the program.
- **Shadows** no longer stand out into the air over steps and slopes, or float with a character who is lifted: they lie on what is
  drawn beneath.
- **Windows:** no console window opens beside the game any more. What it said is in `log.txt` in Aerugo's settings folder
  (`%APPDATA%\ffx_x-2_aerugo`), and a failed start says why in a window.
- Leaving the load screen on the title led to an empty map with the menu.
- V-sync could hold the game at 15 to 20 pictures a second with a driver that does not tell when a picture was shown.
- Every library in the program is under a permissive licence.

**Good to know**

- The story up to Luca has been played by hand; everything after it has only been run and checked by machine. Keep several saves.
- The Windows build has been tried under Wine only. Tell us how it does on a real one.
- *FINAL FANTASY X-2* is not playable yet.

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
