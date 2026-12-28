# Modding

Aerugo plays the game's own files and lays mods over them. Nothing in the game's folder is changed, nothing has to be
installed, and a mod is taken away by deleting it.

1. [Using mods](#1-using-mods)
2. [Making one: the short way](#2-making-one-the-short-way)
3. [Which file goes where](#3-which-file-goes-where)
4. [Textures](#4-textures)
5. [Sounds and music](#5-sounds-and-music)
6. [Movies](#6-movies)
7. [Models](#7-models)
8. [Animations](#8-animations)
9. [Balance: numbers in spreadsheets](#9-balance-numbers-in-spreadsheets)
10. [Everything else](#10-everything-else)
11. [When something does not work](#11-when-something-does-not-work)
12. [Sharing mods](#12-sharing-mods)

## 1. Using mods

Make a folder called **`mods`** (or `mod`, in any case) in the game's folder, the one with `data` in it, and put each mod into
it: as a **folder**, or as a **`.zip`** file, just as you downloaded it. If you would rather leave the game's folder alone, a
`mods` folder in Aerugo's own works too (Linux `~/.config/ffx_x-2_aerugo/mods`, Windows `%APPDATA%\ffx_x-2_aerugo\mods`). In the
launcher, **Viewer & Mods → Mods** opens the right folder and shows what was found.

- **Order:** mods apply in the order of their names; where two change the same thing, the later one wins. Put a number before
  the name to set the order: `10-HD textures`, `20-My changes`.
- **Off:** a name that starts with `_` switches the mod off: `_10-HD textures`.
- Changes show the next time you start the game from the launcher.
- **Mods made for the original** with ffgriever's External File Loader work here: those already in `data/mods` are used as they
  are, and others can be put into `mods` in the shape they come in. Mods with `.dll` or `.exe` files do not: they change the original's program.

## 2. Making one: the short way

1. In the launcher, open **Viewer & Mods**, find the thing you want to change, and click **Export**.
2. **Open export folder** shows the file: a picture, a model, a sound or a table, in a folder path the game uses.
3. Change the file with any program and keep its name.
4. Make a folder for your mod in `mods` and put the changed file into it. Start the game.

So a mod that repaints Tidus is one file:

```
mods/
  Red Tidus/
    ffx_data/gamedata/ps3data/chr/pc/c001/tex/d3d11/c001.png
```

The same from a terminal, for many files at once; it writes every file whose path holds all the words:

```sh
final_fantasy_x_x-2_aerugo --export "chr/pc/c001/tex" --to MyFolder
```

## 3. Which file goes where

A file in a mod stands for the game's file **at the same path**. Folders around that path do not matter, and the folders in
front of the name can be left out as long as only one file of the game fits: `c001.png` is enough above. When several
fit, put as many of their folders before the name as it takes; the Mods page says when that is needed. A name both games
have means FINAL FANTASY X's; with `ffx-2_data/…` before it, X-2's.

| To change | Put in the mod | What it changes |
|---|---|---|
| a texture | `<name>.png` or `<name>.dds` | `<name>.dds.phyre` |
| a model | `<name>.glb` | `<name>.dae.phyre` |
| a file of animations | `<name>.glb` | `<name>.mgrp` |
| one sound of a bank | `<bank>.fsb/<sound>.wav` or `.ogg` | that sound |
| a movie | `<name>.webm` | the movie |
| numbers of a table | `<table>.csv` | those numbers, in every language |
| numbers of the monsters | `monsters.csv` | those numbers |
| anything else | the file in the game's own format | the whole file |

## 4. Textures

A **PNG** of any size; it does not need to be the original's. For big packs use **DDS** (BC1, BC3 or best **BC7**, with
mipmaps): it takes a quarter of the memory and loads faster.

The transparency is the game's own: on many textures 128, not 255, is fully solid. Keep the alpha channel's values as the
export has them.

## 5. Sounds and music

**WAV** (8 to 32 bit) or **OGG Vorbis**, mono or stereo, at any rate, in a folder called like the bank:

```
mods/My music/ffx_data/gamedata/ps3data/sound_pc/music/<bank>.fsb/<the piece's name>.ogg
```

(**Export sound** in the viewer makes the folder and the name.) Music that loops in the game loops here too:

- with a loop of its own: a WAV's loop points (`smpl`), or in an OGG the comments `LOOPSTART` and `LOOPLENGTH`, counted in samples;
- without one, at the same time as the game's piece, or as a whole when the new one is shorter.

A line of dialogue may be longer or shorter than the original: its text waits for it.

## 6. Movies

**WebM** (VP8 or VP9 picture, Vorbis sound) under the movie's name. A scene that goes on by the movie's time expects about the
same length.

## 7. Models

**Export model** writes a **`.glb`** (glTF 2.0) with the shape, the skeleton, the textures and the motions as animations. Blender
opens it as it is. Change it, export it as *glTF Binary (.glb)* and put it into your mod.

What to keep:

- **The materials' names.** Every part of a model has a material called `mesh0_part0`, `mesh0_part1`, … That name says which
  part of the game's model your shape becomes, and with it how it is drawn (hair, skin, cloth). Any number of vertices and
  triangles is fine; what carries no such material is left out, and a part without a shape disappears.
- **The skeleton:** the joints' names and where they rest. Do not add joints: the game would not move them.
- **The joints of a part:** a part can only hang on joints it hangs on in the original. The message in the log names them; if
  your shape needs others, give it the material of another part.
- Up to four joints move a vertex; of more, the four strongest count.

The textures inside the file are only there for you to see: a changed picture goes into the mod as a PNG of its own
([4](#4-textures)). Texture points, normals and weights come from your file. Cloth goes on moving, for it is matched to your
shape by where its vertices lie.

## 8. Animations

**Export motion files** writes a `.glb` for each of a character's motion files (`resident0.glb`, …), with the model to look at and
the motions as animations called `group0_motion0`, `group0_motion1`, … Change them, keep those names, and put the file into your
mod under the same name. Animations you delete from the file stay as they were in the game.

- In Blender, set the scene's frame rate to **30 before importing**. At another rate the motions come back slightly off.
- A motion keeps its number of frames: the game's scripts play it by them. A longer one is cut, a shorter one holds its last pose.

## 9. Balance: numbers in spreadsheets

The game keeps its rules' numbers in tables, and a **CSV** file changes them. It needs only the rows and columns you
change. This makes the whole game harder:

```csv
id,hp,strength,magic,ap
*,x1.5,x1.2,x1.2,x2
```

Saved as `monsters.csv` in a mod, it gives every monster half as many HP again, more strength and magic, and twice the AP.

- **`id`** is the row: a number (`12` or `0x0c`), a range (`0x10-0x13`), or `*` for all. Later lines go over earlier ones.
- **A cell** is a number, or a change of the one that is there: `x1.5` (times), `+10`, `-10`. Empty: no change. Numbers stay
  within what the game can hold (0–255 for most, 0–65535 for AP, gil and items).
- A column or a line that starts with `#` is a note. The exports have a `#name` column to read by.
- Commas, semicolons and tabs all work between the cells, so any spreadsheet program can save the file.
- Two mods may change the same table: each changes the numbers it names.

**Export table** and **Export all monsters** write them with all their present numbers.

| File | Rows | Columns |
|---|---|---|
| `monsters.csv` | every monster by its number | `hp` `mp` `overkill` `strength` `defense` `magic` `magic_defense` `agility` `luck` `evasion` `accuracy` `poison_damage`; `absorbs` `immune_to` `resists` `weak_to`; `resist_<status>`; `gil` `ap` `ap_overkill`; what it drops, what can be stolen, its bribe and its equipment |
| `command.csv` | the party's abilities | `mp_cost` `overdrive_cost` `power` `hits` `accuracy` `critical_bonus` `formula` `element` `shatter_chance`; `<status>_chance` and `<status>_turns` |
| `item.csv` | the items used in battle | as `command.csv` |
| `monmagic1.csv` `monmagic2.csv` | the monsters' abilities | as `command.csv` |
| `ply_save.csv` | the party and the aeons as a new game starts | `hp` `mp` `strength` `defense` `magic` `magic_defense` `agility` `luck` `evasion` `accuracy` |
| `weapon.csv` `shop_arms.csv` | the first equipment; the shops' | `owner` `armour` `formula` `power` `critical` `slots` `ability1` … `ability4` |
| `item_rate.csv` `arms_rate.csv` | items; equipment abilities | `price` |
| `item_shop.csv` `arms_shop.csv` | the shops | `entry1` … `entry16` |
| `takara.csv` | treasures | `kind` `amount` `what` |
| `panel.csv` | the Sphere Grid's kinds of nodes | `raises` `command` `amount` |
| `ctb_base.csv` | agility, from 1 | `turn_ticks` `first_turn_range` |

Good to know:

- **Elements** are added together: 1 fire, 2 ice, 4 thunder, 8 water, 16 holy. `weak_to` 5 is fire and thunder.
- **The statuses:** `death` `zombie` `petrify` `poison` `power_break` `magic_break` `armor_break` `mental_break` `confuse` `berserk` `provoke`
  `threaten` `sleep` `silence` `darkness` `shell` `protect` `reflect` `nultide` `nulblaze` `nulshock` `nulfrost` `regen` `haste` `slow`.
  A chance of 254 always works; 254 turns last the whole battle; a resistance of 255 is immunity.
- **A plain attack** takes its strength from the weapon, not from the command *Attack*. Weapons already in a save keep
  their numbers.
- `ply_save.csv` counts for a **new game** only: afterwards the numbers are in the save.
- A field without a name can still be changed: a column `u8@0x15` is the byte at place 0x15 of the record, `u16@0x10` and
  `u32@0x4` are wider ones. In `monsters.csv`, `reward_u8@0x5` means the part with the rewards.
- A save made with a balance mod is an ordinary save.

## 10. Everything else

Any other file can be replaced as a whole, in the game's own format: the battles' and the scenes' scripts, the monsters' behaviour
(both in the monster's `.bin` file, and in `.ebp` files), the Sphere Grid's layout (`menu/abmap`), texts, maps. Aerugo has no tools for
making these yet; [formats/](formats) describes those that are known.

Not possible yet: new characters, monsters or maps beside the game's own, new rules, and changing effects
(those of spells and attacks are drawn by Aerugo's own code; their textures can be changed).

## 11. When something does not work

- **Viewer & Mods → Mods** lists the files of each mod that fit nothing in the game, and why.
- Start Aerugo from a terminal: lines with `mods:` say what was read and what could not be used. A file that cannot be used
  leaves the game's own in its place.
- Look at your model or texture in the viewer first: it shows the game with the mods. (Exports are always the game's own files.)

## 12. Sharing mods

What you made is yours to share. The game's files are not: share a repainted texture or a changed model as you see fit under the laws
where you live, but do not pass on the game's own files, sounds or movies. A balance mod holds only numbers, best of all only
those you changed.
