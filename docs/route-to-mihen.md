# Route audit: New Game to the Mi'ihen Highroad

Checked 2026-12-14 against the code after slices 46–68. The 2026-12-08 worklist was the starting list. Each line below was looked up in the current source. The recorder was not run again, so the count of original functions that ran and nobody opened is still that sweep’s list, not a new measurement.

## Still blocks a scene or a fight

These run on the route and stop the picture or the script from matching.

- Zanarkand tanker. Stat 0x57 stores the body’s effect level. The mesh hides a part only after the model’s effect script sets that part’s alpha to 0. A level that hid nothing past allocation is a GAP. Hit entries 3–6 read record byte +0x420 before the same script stores the next phase, so the first hits see 0.
- S.S. Liki after the battle, effect 267. The bubble’s turns and frame count run. The mesh of model 0x10b over the frame behind is not built.
- Kilika after the battle, effect 249. Six shell bones count down after part 2’s delay. A countdown that hits 0 needs a random range that is not ported. The bone write is not in the effect calls. Motes on element 0x45 are not drawn.
- Salvage ship after the battle, effect 303. A pool of 0x200 sprites is counted. They are not drawn. The further parts need an effect camera whose API slots are not in the effect calls.
- Effect 266. The spin is not drawn. The sequence walker is ported for kinds 0, 2, 3 and 5, but the effect’s command list is not bound, so the end does not wait. That end is approximate.
- Baaj after `bjyt04_00`. Natives 5003 and 501e wait until the body exists and its motion marker is 0. No body waits forever, as the original does. A hang there is the marker staying set. The battles were not watched in the app.
- Save spheres, model 0x5001. A bump starts the script entry. Whether the original opens the save on that touch was not compared in the app.
- Effect 370, the brown cloud on Baaj. The spray is a sprite turned on one axis, size 0.1875. No volume for the cloud was found.

## Still a GAP the route can run

Checked still present.

- An event effect whose file has no driver signals at once and never ends (`crates/sim/src/field/effects.rs`). Effects that now have a driver, so they are not this line: 208 (effect-script overlay), 244, 249, 267, 303, 318, 370, 371, 374, 376, 477, 479, 481, 483, 489, 505, 641, 672. An overlay’s own gaps stay loud, and its draw is not the full original.
- A map effect whose particle program is not ported logs the program name (`crates/sim/src/field/map_fx.rs`). `pppDrawMdlPSim` is the one the old list named; the sea ropes now have that program. Any other name in that log is still open.
- A shape whose sorting piece was dropped has no depth of its own (`crates/sim/src/ppp/vfx.rs`).
- A camera-bound effect that steps a map texture animation does not, because those animation objects are not ported (`crates/sim/src/ppp/programs/more.rs`).
- A depth-faded shape fades from the uncorrected corner (`crates/sim/src/ppp/vfx.rs`).
- Map 0x17’s scene release on a map change is not ported (`crates/sim/src/field/map_change.rs`).
- A long open fades the loading screen in after 1.5 seconds in the original. The screen is not drawn (`crates/aerugo/src/viewer/field.rs`).
- Cloth: a model with cloth groups and no remaster cloth segment (`crates/sim/src/chr/cloth.rs`). A model with no character data block (`crates/sim/src/field.rs`).
- Some message values are not ported (`crates/sim/src/field/msg_to.rs`).
- Effect 672’s shell texture entry can be empty, and one weapon’s HSV is not ported (`crates/sim/src/ppp/overdrives.rs`).
- A battle weapon whose model file was not read is a GAP (`crates/sim/src/battle/bodies.rs`). The fade-in of a weapon that did read is ported.

## What the 2026-12-08 list called a hole, and the code no longer does

- The S.S. Liki special battle’s sea and ropes (`crates/sim/src/battle/special.rs`). The old lines that said the simulation was not ported are stale.
- Character light is the remaster’s object, not a fitted stand-in.
- HSV on a body an effect asks for is drawn (`crates/aerugo/src/phyre/model.rs`). The other character passes (specular variants, clip, stencil, the no-MSAA pair) are still not chosen when the original would pick them.
- Battle body normals are stored. The remaster’s draw does not read that flag (`crates/sim/src/battle/bodies.rs`). That is not a missing port.
- A specular slot is drawn when its texture file is found (`crates/sim/src/field/effects.rs`).

## Not re-measured

The sweep of 2026-12-08 listed 1090 original functions that ran on this route and nobody opened, and 839 that were opened and written down nowhere. This audit did not run the recorder again, so those two lists are not refreshed.
