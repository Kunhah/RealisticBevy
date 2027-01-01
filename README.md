# Realistic Bevy

Two things live here: **Stillwood**, a game engine on top of Bevy 0.20 with a visual editor for 3D, 2D and menus, and a forest that shows it off.

To make a game without writing code, start the studio and see [its guide](studio/README.md):

    cargo studio

## The forest

A photoscanned forest clearing that tests how realistic Bevy 0.20 can look, and what it costs.

The renderer follows the approach of games like Metal Gear Solid V and Days Gone: bake what does not move,
keep foliage cheap, and draw a sharp image at native resolution. No upscaling, no TAA, no frame blending,
no ray tracing and no virtual geometry.

    cargo run --release                                  # walk around, Escape opens the settings
    cargo run --release -- --style anime                 # the same forest, drawn like anime
    cargo editor                                         # the level editor, with a Play button
    tools/hot.sh                                         # the editor, with Rust code swapped in as you save
    cargo run --release -- --quality low                 # low, medium, high (default), ultra
    cargo run --release -- --set samples=4 --set haze=0  # any setting, --help lists them
    cargo run --release -- --bench                       # 30 s flythrough, prints fps and GPU time per pass
    cargo run --release -- --shot out.png --view 2       # save one of the viewpoints, 0-5; 4 and 5 show the hiker
    cargo run --release -p stillwood --example minimal   # another scene, made in code, needs no downloads

Controls: WASD to walk, Shift to run, Space to jump, C to crouch, E to use, T to see yourself from behind, V to switch to flying and back, F1-F6 for viewpoints (F5 and F6 show the hiker).
In the menu, use the mouse, or arrow keys and Tab. Choices are kept in `settings.txt` and keys in `controls.txt`; benchmarks and screenshots ignore it.

## Layout

- `engine/`: Stillwood, the engine. A crate of its own for use in other projects, see [its README](engine/README.md).
- `kit/`: player, physics, land, weather, enemies, items, talks, effects, sound and logic, see [its README](kit/README.md).
- `editor/`: the visual editor, also a crate of its own.
- `studio/`: the program that opens any project with the editor, and exports games, see [its README](studio/README.md).
- `guest/`: connects games that were not made with the engine to the editor, see [its README](guest/README.md).
- `src/`: this forest. `forest.rs` provides the models and plants, `game.rs` is the player and the behaviours of objects,
  `main.rs` sets up camera and controls, `options.rs` reads the command line.
- `vendor/`: Bevy's renderer with one line changed. `tools/`: asset building and flicker measurement.

## Editor

`cargo editor` opens the forest in the same editor as the studio, with the [same keys and tools](studio/README.md#placing-things).
Ctrl+S saves to `assets/levels/forest.ron`.

After moving trees or rocks, press **Update plants and light**: grass grows around objects and the light is baked again.
Until the level is saved for the first time, the game grows its built-in forest. Delete the file to return to that.

### Your own models and behaviours

Put `.glb` files into `assets/objects/`; they appear in the model list. They cast shadows, but do not block
the baked light. Give them a `Body` to make them solid.

A behaviour is a component and a system. `Spin` and `Bob` in `src/game.rs` are examples. This is all a new one needs to
appear under "Add component" and be saved with the level:

```rust
#[derive(Component, Reflect, Default, Clone)]
#[reflect(Component, Default)]
struct Grow { speed: f32 }

app.game_component::<Grow>()
    .add_systems(Update, grow.run_if(in_state(Mode::Play)));
```

Numbers, text, colours and the like are saved. References to other objects are not, and objects cannot have a parent.

### Hot reload

While the editor runs, these take effect when their file is saved: the level, `settings.txt`, textures, models and
`assets/shaders/`. The engine's own shaders are part of the program and need a rebuild. A level changed on disk while
playing is loaded after Stop.

Rust code needs `tools/hot.sh` and the Dioxus command line tool (`cargo install dioxus-cli --version 0.7.3 --locked`).
Saving a file in `src/` then swaps the changed systems into the running editor, in 4 to 6 seconds here. Limits:

- Only code in `src/` is swapped. For changes in `engine/` or `editor/`, restart it.
- New components, new systems and changed fields also need a restart. Changing what a system does is the use for this.
- The first build compiles all of Bevy again: 27 minutes here on a busy computer. Later starts take under a minute.
- The tool calls this experimental, so save your level before you change code.

## Results

GTX 1060 6GB, driver 580.178.04, 1920x1080, 12 s flythrough, desktop apps open.

| Preset | Average fps | 1% low |
|---|---|---|
| low | 106.4 | 65.0 |
| medium | 76.0 | 52.8 |
| high | 64.2 | 49 to 51 |
| high, `--set samples=4` | 51.0 | 38.7 |
| ultra | 33.4 | 19.0 |

`samples=4` was measured before the code was split into engine and forest; the others after.

The flythrough also reports stutters: frames that take over 1.5 times the median. For a CPU trace, run with
`--features trace` and open the resulting file in https://ui.perfetto.dev.

### Flicker and popping

`--motion DIR` walks in tiny steps with the wind stopped and saves every picture; `tools/motion.py` scores them
(needs NumPy). The reference averages 16 shifted renders per step.

    realistic_bevy --motion ideal --samples 16 --set anti_aliasing=off --set samples=1 --stride 0.003 --steps 8
    realistic_bevy --motion now --stride 0.003 --steps 8
    python3 tools/motion.py ideal now

| Samples per pixel | Flicker with SMAA | Flicker with the filter |
|---|---|---|
| 1 (low) | 4.28 | 3.82 |
| 2 (medium, high) | 3.78 | 3.20 |
| 4 (ultra) | not measured | 2.77 |

0 is ideal. Measured with the settings of high.

## How it works

- **Bounce light** is ray traced on the CPU at first start and stored as an irradiance volume (`engine/src/bounce.rs`).
- **Haze and sun shafts** read a baked 3D texture of sunlight at half-metre detail (`engine/src/haze.rs`).
- **Shadows** of trees, ferns, rocks and logs are cast by simplified shapes that only the sun sees. A tree casts
  the same shadow at any distance, so shadows never rearrange as you walk.
- **Leaves** have their own lighting (`engine/src/shaders/leaf.wesl`): sun on either side, one shadow lookup, baked bounce light.
- **Grass and flowers** are placed as small patches, so the CPU manages far fewer objects.
- **Sky reflections** are generated once at the start, since the sun does not move.
- **Foliage** is drawn to depth first, then each pixel is shaded once. Skipping this is 17% slower here. Cards are cut to the outline of the leaves.
- **Leaf edges** are tested per sample (`leaf_prepass.wesl`), so multisampling smooths them. A small filter
  (`engine/src/steady.rs`) then shares a little light between neighbouring pixels, tuned to the detail of the ideal picture.
- **Samples are blended** by what the eye will see instead of raw light (`engine/src/resolve.rs`), so bright leaves blink less.
  It also gives ridges against the sky their proper edge, where Bevy leaves a dark line. This needs `vendor/bevy_render`, a copy of Bevy's renderer with one line changed. See `vendor/README.md` before updating Bevy.
- **Detail levels** change over in small blocks fixed in space, along up to 2.4 m of walking. This covers plants, wood and stone.
- **Leaves at the camera** thin out within 0.9 m instead of filling the screen.
- **The hiker** is illustrated rather than photoreal, with large eyes, sculpted locks of hair and plain colours. Skin, eyes,
  hair and cloth each have their own light response (`engine/src/shaders/body.wesl`), helped by shade baked into the vertices.
  A 14 s idle loop breathes, looks around and blinks. There are no detail levels, so many people at once would be costly.
- **Distant firs** (36 m on high) are one flat shape showing a blend of the nearest two of 16 pre-rendered views.
- **Shade around objects** is baked into the ground. Only ultra uses contact shadows and depth of field.

Both bakes take about 8 s together and are saved in `assets/baked/`. They are redone when the trees or sun
direction change. Old files stay behind and can be deleted. The baked light does not follow moving objects.

## Anime style

`--style anime` draws the same forest and the same hiker as an anime film would. It is chosen at the start, because it
loads another character. Placement, wind, detail levels, shadows and sun shafts are shared with the realistic look.

- **Plants, wood and stone** get three flat tones each (`Paint` in `engine/src/toon.rs`, colours in `paint` in `src/forest.rs`).
- **The hiker** has a new head, hair and a drawn face with four frames for blinking and glancing (`tools/build_anime.py`).
  Trees put the whole person in light or shade, and the light always reaches the face.
- **Ink lines** are the model once more, inside out and slightly larger. No screen filter, so they do not shimmer.
- **Sky and ground** are painted by `engine/src/shaders/toon.wesl`.

On the GTX 1060 with high settings the GPU passes add up to about 11 ms a frame, against about 13 ms for the realistic look.

## Assets

`tools/setup_assets.sh` downloads the source scans and rebuilds `assets/` (needs Python 3 and Blender, takes a few minutes).
These models and textures are CC0, from [Poly Haven](https://polyhaven.com).

`tools/setup_person.sh` rebuilds the hiker. Body, clothes and skin start from the CC0
[MakeHuman system assets](https://static.makehumancommunity.org/assets/assetpacks/makehuman_system_assets.html), put together with
[MPFB](https://extensions.blender.org/add-ons/mpfb/); face, hair, pose, motion and colours are made by `tools/build_person.py`.
