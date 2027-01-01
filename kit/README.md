# Stillwood kit

What a game needs besides pictures. Almost everything is a component on an object, so it can be set up in the editor and is
saved with the level.

| Module | For |
|---|---|
| `player`, `walker` | First and third person, walking, stairs, jumping, crouching, carrying things |
| `physics` | `Body`: fixed, moved or loose objects. Built on avian, which `stillwood_kit::avian3d` gives access to |
| `block` | Boxes, balls, cylinders and ramps |
| `terrain`, `landscape` | Land shaped by brush or generated, and forests planted on it |
| `region` | Worlds larger than one level: other levels as parts that come and go |
| `rooms` | Light inside of walls |
| `lake`, `weather` | Water to swim in; rain, snow, wind and thunderstorms |
| `moves`, `vehicle` | Ladders, ledges, climbing, swimming, gliding; a car, a boat and a horse |
| `logic` | Signals, zones, doors and lifts, health, messages, teleports, variables |
| `npc` | People who walk around, follow and find their way |
| `combat`, `foe` | Blades, bows, guns and guarding; enemies and companions |
| `items`, `wares` | Bag, loot, chests, shops, workbenches, and how items look without a model |
| `talk` | Conversations and quests |
| `doll`, `face` | Figures that need no model; feelings, blinking and lips |
| `particles`, `lamp`, `sound`, `animation` | Effects, lights, sounds and music, animations of models |
| `noise` | Sounds made by the program itself |
| `script`, `boxes` | What objects do, drawn as boxes and wires; boxes made of boxes |
| `timeline` | Movement by keys over time, cutscenes, viewpoints, slow motion |
| `effects`, `mood` | Chained effects, lightning, trails, marks; places with their own colours |
| `paths`, `pattern`, `build` | Roads and fences along paths, rules that scatter things, houses, dungeons, doors and windows in walls |
| `states`, `limbs` | Which clip a figure plays; looking, feet on steps, swinging hair, ragdolls |
| `breaking` | Things that shatter, ropes, chains and hinges |
| `flat` | 2D levels: pictures, tiles, heroes and critters, things to collect, shooting, generated caves and rooms |
| `screen` | Menus and displays, read from `assets/screens` |
| `input` | Keys, mouse and gamepad, changed in a text file or by the game |
| `language` | The game in several languages, from tables in `assets/languages` |
| `save` | Saved games, and going from one level to the next |

The crate documentation starts with a complete small game. `cargo run --release -p stillwood_kit --example playground` plays a larger one.

A game starts behind a dark screen until its light and shaders are ready, so that nothing happens unseen.

The landscape generator comes from Seirei Kuni: Souls.

## A behaviour of your own

```rust
#[derive(Component, Reflect, Default, Clone)]
#[reflect(Component, Default)]
struct Grow { speed: f32 }

app.game_component::<Grow>() // appears under "Add component" and is saved
    .add_systems(Update, grow.in_set(KitSystems::Think));
```

Put your systems into a `KitSystems` set, so that they run only while playing and in the right order. Send `Signal::new("name")` to set off
doors and effects, and read `MessageReader<Signal>` to hear them.
