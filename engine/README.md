# Stillwood

An outdoor rendering engine for Bevy 0.20. It draws a sharp, steady picture at native resolution: no TAA, no
upscaling and no ray tracing by default. Light is baked wherever nothing moves.

It adds to Bevy rather than replacing it. Bevy still provides windows, input, audio, assets and UI. Player, physics, sound and
game logic are in [`stillwood_kit`](../kit/README.md), the editor in `stillwood_editor`.

```rust
use bevy::prelude::*;
use stillwood::prelude::*;

App::new()
    .add_plugins((DefaultPlugins, EnginePlugin {
        settings_file: Some("settings.txt".into()), // remember what the player chose
        cache: Some("light".into()),                // keep baked light between runs
        ..default()
    }))
    .add_systems(Startup, |mut commands: Commands| {
        commands.spawn((EngineCamera::default(), Transform::from_xyz(0.0, 1.7, 8.0)));
        commands.spawn(Sun::default());
        commands.insert_resource(BakeScene::default()); // bounce light and haze
    })
    .run();
```

`cargo run --release -p stillwood --example minimal` shows a whole scene built in code, with trees, grass and wind.

`--example stockings` shows a pair of display legs with ray traced skin, sheer fabric that stretches, and running water. Drag the fabric with
the mouse: gently and it springs back, hard and it tears. M mends it, C changes it, R turns the water on and off, F and V look closely. Run `tools/setup_person.sh` and `tools/setup_legs.sh` once before.

## What is in it

| Module | For |
|---|---|
| `settings` | Every adjustable value, four presets, the settings file |
| `menu` | The settings menu (Escape) and the frame rate display |
| `camera` | `EngineCamera` and `Sun`. Spawn one of each; the engine adds the rest |
| `material` | `leaves`, `solid` and `card`: plants, wood and stone, and distant trees |
| `body` | Skin, eyes, hair, cloth and sheer stockings, on models with a skeleton |
| `model` | `Model` with several levels of detail, simple shadow shapes, `Density` for scattered plants |
| `field` | Distance fields, which shaders trace rays through and water collides with |
| `water` | Running water: particles on the CPU, drawn as one surface that bends and mirrors light |
| `bake` | Bounce light, sun shafts and light in rooms, from a description of your scene |
| `weather` | What weather does to the picture: wet and snowy surfaces, clouds, less sun, more wind |
| `level` | Placed objects, the level file, and components that are saved with it |
| `graph` | Materials made of nodes, and `Look`, which puts one on an object |
| `textures` | Loading with mipmaps that keep leaves from thinning out |
| `capture` | Benchmarks, screenshots, motion sequences and scripted input |

## Tracing through distance fields

`body::traced` adds rays to skin and stockings: soft shadows with red edges, light through thin parts, darkness in hollows, and hiding of
mirror images. The rays run through a `DistanceField` in the ordinary shader, so they need no ray tracing hardware, no noise and
no blending over frames. A field describes one shape that does not move or bend; anything outside it is not seen by the rays.

`body::pores` lays a small repeating picture of fine lines and pores over traced skin. `body::torn` cuts holes and runs into a stocking from a
picture that the game may change at any time; the skin below has to be drawn too, since it shows through.

## Settings

Change the `Settings` resource at any time, in code or in the menu; the picture follows at once.

```rust
fn darker(mut settings: ResMut<Settings>) {
    settings.apply(Preset::Medium);
    settings.exposure = 13.0;
}
```

A preset changes only what trades quality for speed. Exposure, colours, wind and light stay as they are.

| Page | Keys in the settings file |
|---|---|
| Picture | `anti_aliasing` (off, filter, smaa, taa), `samples`, `softness`, `exposure`, `contrast`, `saturation`, `bloom`, `vignette`, `depth_of_field`, `field_of_view`, `vsync`, `show_fps` |
| Shadows | `shadows`, `shadow_map`, `cascades`, `shadow_distance`, `soft_shadows`, `contact_shadows` |
| Detail | `detail_distance`, `fade_length`, `near_fade`, `foliage`, `wind` |
| Light and air | `sun`, `bounce`, `haze`, `haze_steps` |
| Game | `volume`, `effects_volume`, `music_volume`, `look_speed`, `invert_look` |

To add a setting, add a field to `Settings` and a line to `ENTRIES` in `src/settings.rs`. The menu and the file pick it up.
Set `no_menu: true` to use a menu of your own. While the built-in one is open (`Menu::open`), ignore your game's controls.

## Levels and the editor

```rust
app.add_plugins(EnginePlugin { level: Some("assets/levels/one.ron".into()), hot_reload: cfg!(feature = "editor"), ..default() })
    .game_component::<Door>(); // shown in the editor and saved
#[cfg(feature = "editor")]
app.add_plugins(stillwood_editor::EditorPlugin); // needs KitPlugin from stillwood_kit
```

Fill the `Library` resource with named models. Every entity with `Placed` shows the model it names, or a `.glb` file.
Game systems belong in `Mode::Play`; without the editor, the game is always in it. `LevelRefresh` tells you to redo what depends on
the level, such as scattered grass and `BakeScene`.

## Materials

A material is a graph of nodes in `assets/materials/NAME.mat`. It becomes one shader, built once for all materials of the same shape, so changing
a number is instant. It is lit, shadowed and fogged like everything else. Set `EnginePlugin::assets` to the asset folder to use them:

```rust
commands.spawn((Mesh3d(mesh), MeshMaterial3d(any_standard_material), Look { material: "Bricks".into() }, Transform::default()));
```

To add a kind of node, add a line to `SPECS` in `src/graph.rs`: its group, name, inputs and a line of shader code.

## Baked light

`BakeScene` takes the height of the ground, average colours, and trees as soft shapes (`Crown`). Light is traced in the
background and baked again whenever `BakeScene` or `Sun` changes. A 120 m scene takes about a second on a Ryzen 5 1600, a 190 m
forest about eight. So the sun can jump to a new position, but should not move every frame.

`BakeScene` can also hold `walls`, `rooms` and `lamps`. Each room gets light of its own: from the sky through its windows and doors, and from
lamps, thrown back by the walls. The kit fills these in from houses, dungeons and `Room` objects. Without them, walls receive light but do not block it.
Outside the region the `Beyond` resource gives a weak, even light from the sky.

## The patched renderer

One step, blending samples by what the eye sees, needs a line changed in Bevy's renderer. Projects using this engine need
this in their own top-level `Cargo.toml`:

```toml
[patch.crates-io]
bevy_render = { path = "vendor/bevy_render" }
```

Without it everything else works, but bright leaves flicker a little more and ridges have a dark line against the sky.
