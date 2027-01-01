# Stillwood for games you already have

This crate opens an existing Bevy 0.20 game in the Stillwood editor. The game keeps its own look, player and rules, and
goes on building its world in code. In the editor you can then move, turn, copy, remove and re-cover those pieces, and add
lamps, blocks, models, particles, prefabs, sounds and materials. The keys and tools are [those of the studio](../studio/README.md#placing-things).

## Connecting a game

`Cargo.toml`:

```toml
[dependencies]
stillwood_guest = { path = "../RealisticBevy/guest" }

[features]
editor = ["stillwood_guest/editor"]
```

`.cargo/config.toml`, so that `cargo editor` opens it:

```toml
[alias]
editor = "run --release --features editor"
```

Then, in the code:

1. Add `GuestPlugin::new(env!("CARGO_MANIFEST_DIR"))` after `DefaultPlugins`.
2. Give the game's camera an `EngineCamera`.
3. Wrap each piece of scenery in `begin(&mut commands)` and `end(&mut commands, "Lantern")`, or insert `Native::new("Lantern")`
   on something that is a single entity. The second lantern becomes "Lantern 2", so build them in the same order every time.
4. Let input and camera systems rest while editing: `.run_if(playing)`.

What you arrange is saved to `assets/levels/<scene>.ron`. Only the differences from the code are in there. The finished game
loads that file and does not contain the editor.

## Options

| Call | For |
|---|---|
| `.scene("garden")` | The name of the first scene. Set the resource `Scene` when the game shows another |
| `.scenes(names, go)` | A list of scenes to choose from in the editor, and how to get to one |
| `.measured(Dir3::Z, 100.0)` | Games where Z is up, or a metre is 100 units |
| `.solid()` | Games with Avian: placed blocks and models can be solid. Add it after `PhysicsPlugins` |
| `.built_in("garden", include_str!(…))` | A game that is a single file, without an asset folder |
| `.keep_time()` | Keeps the game's clock running while editing |

## When the rules need to know

Moving a piece only moves what is seen. If the game keeps its own list of walls, or remembers where a door is, let it follow:

- `Changed<Transform>` on a piece tells you that it moved, and `Native::hidden` that it was removed.
- `Start` holds the place where the code put it. `start.to_now(&transform)` turns places known from the code into those of now.
- A copy has the same components as its original, including `Start`.

Things that are animated by setting their `Transform` should be a child of the piece, or the animation undoes the move.

## Good to know

- With an editor, there is more than one camera. Queries such as `Single<&mut Projection>` need a marker of your own camera.
- A piece of several entities gets a parent, so their `Transform` is no longer the place in the world. Read `GlobalTransform`.
- Components of your game appear under "Add component" after `app.game_component::<Yours>()`, and under "Objects" when you
  add them to the resource `Templates`.
- For tests, `STILLWOOD_SCRIPT="wait 2;F5;wait 3;shot /tmp/a.png"` plays input and takes pictures, then ends the game.
