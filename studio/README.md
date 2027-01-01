# Stillwood Studio

Make a 3D or 2D game on the screen: place objects, paint tiles, design menus, shape the land, build materials from nodes, add effects, animate, and say what happens when.
No code is needed. Press **Play** at any time to try it, and export it as a program when it is done.

    cargo studio                      # the start screen: make or open a project
    cargo studio FOLDER               # open that project
    cargo studio FOLDER --play        # only play it
    cargo studio FOLDER --new --kind side   # a new one: 3d, adventure, side or above

A project is a folder. Everything in it is a plain file, so it can be copied, compared and kept in version control:

| | |
|---|---|
| `game.txt` | Title and first level |
| `assets/levels`, `materials`, `prefabs`, `screens` | Made in the studio |
| `assets/objects` | Your own `.glb` models |
| `assets/textures` | Your own `.png` and `.jpg` pictures |
| `assets/sounds` | Your own `.ogg` and `.wav` sounds |
| `assets/fonts` | Your own `.ttf` and `.otf` letters |
| `assets/boxes` | Your own boxes for scripts |
| `assets/languages` | Translations, one table for each language |
| `assets/game.ron` | Items, recipes, quests and the look of the windows |
| `assets/trash` | What you removed in the browser |

## Placing things

The browser at the bottom shows everything with a picture. Click something, then click in the level, or drag it there.
Hold Shift to place several.

| Key | |
|---|---|
| Right mouse + WASD, Q, E | Fly. Shift goes faster |
| Click, Shift+click | Choose an object, choose several |
| W, E, R | Move, rotate or scale |
| F | Go to the chosen object |
| Ctrl+D, Delete | Copy, remove |
| Ctrl+Z, Ctrl+Shift+Z | Undo, redo |
| Ctrl+G, Ctrl+Shift+G | Make a group, take it apart |
| C | Connect the chosen object to another |
| Ctrl+S | Save the level, all materials and all screens |
| F5, F6 | Play and stop, pause |
| Space | Run the open timeline |

- **Prefabs**: choose several objects and press **Make a prefab**. It then appears in the browser like any other object.
  Changing a prefab does not change the copies already placed.
- **Spray** scatters what you are placing instead of putting down one at a time.
- **Levels**: the **Level** menu at the top makes, opens and exports them.
- **Folders** keep the list of objects tidy: choose some and press 🗀 above the list, or drag them into one. A **group** is a folder that is
  chosen and moved as one. Right-click either to rename it, or to let all of it follow another object while playing.
- **Your own files**: drop models, pictures, sounds and fonts on the window, paste them, or press **Bring in…** in the browser. They are copied into the project.

## Nothing gets lost

What is not saved yet is kept aside while you work. After a crash the studio offers it when it starts again.
**Level > Earlier versions** has the versions that were saved before, and undo takes you back from them.
Both lie in the data folder of your user, not in the project.

## Land

Choose a **Ground** object. **Generate a landscape** makes hills, crags, mountains at the edge and a coast from sliders and a seed.
Then change it by hand: raise, lower, smooth, flatten, paint earth, rock, sand, snow or grass, and draw paths.

A **Forest** object plants models over the land. You choose the models, their distance, how much they gather in groves and
how steep the ground may be. Change the seed for another arrangement.

## Materials

Double-click a material, or make one with **+ New material** from a finished example such as lava, glass or bricks.
Each node makes a picture, a pattern or a number. Drag from the dot on its right side to a dot on the left of another.
The preview follows while you work, and so does every object that has the material.

- Pull a wire away from an input to remove it. Right-click the desk for a new node.
- Click or drag a material onto an object to put it on. A picture works too, and becomes a new material.
- One material can use up to 4 pictures.

## Things that build themselves

These follow rules, and change at once when you move a slider or a point. **Another** tries a new seed.

- **Paths**: roads, fences, walls, rails, cables, pipes and rivers. Pull the white dots; a small ring between two makes a new
  point, Delete removes one, Alt pulls it up and down. **Press it into the ground** lays the land under a road or cuts a river bed.
  **Ride** on another object lets it travel along a path.
- **House**: pull its sides, choose floors, roof and windows. You can walk in and up the stairs.
- **Dungeon**: rooms and ways from a seed.
- **Openings** cut doors and windows into any block. Pull the blue squares to move them.
- **Pattern**: your own rules, drawn as boxes. They go from *where* (on the ground, a grid, a ring, along a path, in the rooms of
  a dungeon) through *only* (slope, height, patches, not near something) and *change* (size, turn, lean) to *put* (a model, a block, a prefab, a lamp).
  Examples are under **Start from…**. **Turn into real objects** lets you move each piece by hand; from then on the rules no longer change them.
- **2D tiles**: choose the tiles object and open **Let it paint itself** for caves, rooms, islands, platforms and hills.

## Light indoors

Walls keep the light of the sky out, windows and doors let it in, and lamps are thrown back by what they shine on. Houses and
dungeons with a ceiling know their rooms. Inside walls of your own blocks or models, place a **Room light** as large as the room.
Press **Update plants and light** at the top after moving walls.

## Water and weather

- **Lake** and **Pool** are water to swim in. Loose things float or sink, and boats ride on it. Rivers do the same.
- **Weather** makes clouds, rain, snow, wind, fog and thunderstorms. Rain wets the ground and leaves puddles, snow settles, and both
  go away again. A signal changes from one weather to another. It stays dry under roofs that the light knows about.

## Effects

Smoke, fire, steam, a fountain, rain, snow, dust, fireflies, leaves, embers and magic are ready to place. All their values can be changed
while they run: amount, speed, size, colours, spread and a picture of your own.

- **More moments between start and end** opens a curve for the size and colour of a particle over its life. Double-click it for a new point.
- **Effect** joins several parts, each after its own time: particles, a flash, a shock wave, a mark on the ground, a sound,
  a shaking camera, slow motion, debris, a blast that pushes and hurts, and a signal. **Start from…** has an explosion, a portal and more. **Try** shows it without playing.
- **Lightning** and **Beam** reach from one object to another. **Trail** follows whatever moves.
- **Mood** is a box in which the picture changes: a warm evening, a cold cave, a swamp.

## Sound and music

A **Sound** comes from its place. **Music** plays for the whole level, can change when there is a fight, and fades from one piece to the next.
So that a new game is not silent, the studio makes some sounds itself, such as rain, wind and steps. They are in the list beside your own files.

## Timelines

Add a **Timeline** and press **Open the timeline** to animate anything: place, turn, size, colour, light, visibility, the camera, the speed of the whole game, words and signals.

1. Press **Record** and choose a time in the ruler.
2. Move or turn an object in the level. This sets a key.
3. Press Space to watch.

Double-click a track for a key, drag keys to another time, and choose how it moves between them. A **Cutscene** also holds the
player still and shows black bars. A **Viewpoint** is a camera for it: a camera track says when the game is seen from there.

## Scripts

A **Script** says what an object does, with boxes and wires: *when* something happens, go on through *if*, *wait* or *in turn*, and then move, talk,
create, break, play a sound, open a screen or count. Right-click the desk for a box, or pull a wire into the open and choose the next one there.
While the game plays, open the desk to see the wires light up. **Start from…** has a door that needs coins, a talk, a guard, a quest and waves of enemies.

- **To find a mistake**, right-click a box and choose **Stop here**. The game stands still when it gets there, and the desk shows the numbers
  of that moment. **Go on** (F8) runs to the next stop, **One box** (F10) goes a single step.
- **Boxes of your own**: Shift+click several boxes, right-click, and press **Make one box of these**. The new box can be used in every script, and a change inside changes it everywhere.
  Double-click it to see what it is made of.

Press **ƒ** beside a number to write a sum there instead, such as `coins * 2 + 1`.

## Moving figures

- **Animator** chooses between the clips of a model: *walking* mixes standing, walking and running by speed, wires say when to change,
  and **Upper half** lets the arms wave or aim while the legs walk. **At a moment** sends a signal or plays a sound at an exact time of a clip.
- **Look at** turns the head, **Feet** puts the feet on steps and slopes, **Swing** moves hair, tails and coats, and **Ragdoll** lets a figure fall when it dies or on a signal.

All of these need a model with bones, and clips made in a program such as Blender.

**Figures without a model**: people, skeletons, robots and brutes are built from simple shapes and move by themselves. Good to begin with.

**Faces**: these figures blink, move their lips and show eight feelings. A talk chooses one with **Feels**, a script with the box **Feel**.
For a model of your own, add a **Face**. Its file needs morph targets with the usual names of phones or VRM.

## Getting about

Everyone can walk, climb **ladders** and **vines**, and swim. Add **Skills** to the player start for more: pulling up on ledges, climbing
bare walls, and gliding, which an **Updraft** carries higher. Breath and strength can run out, or not.

A **Car**, a **Boat** and a horse are ready to ride. The button for using things gets on and off. Each can have a model of its own.

## Adventures

**Level > New > 3D, a small adventure** makes a small one to play and to take apart: a village with a trader and a healer, a wood full of enemies, a chest and two quests.

- **Game** at the top opens what belongs to the whole game: **Items** with their look, price and strength, **Recipes**, **Quests**, and the **Look of the windows**.
- **Enemies** walk their rounds, hear, see, search, call each other, guard, shoot and flee. A **Companion** fights on your side.
- **Loot**, **Chest**, **Shop** and **Workbench** are the places where items are found, sold and made.
- **Talks** are boxes and wires like a script: what is said, what can be answered, and what comes of it, such as a quest or a gift.
- Bag, shop, quests and talks have windows already. They take the colours and letters you choose.

| While playing | |
|---|---|
| Left mouse, right mouse | Strike or shoot, guard or aim |
| E | Talk, take, open, get on |
| I, J | Bag, quests |

## Larger worlds

A ground is at most 256 m wide, but a world can have many. Place **Part of the world** and choose another level: its objects appear when
the player comes near and go when they are far away. Until then its ground is seen from afar.

- **Make a new part beside the ground** makes a level whose land fits on without a step.
- **Open this part** goes there to change it. It has a sun, weather and a player start of its own, to work on it and try it alone; the world goes without them. **Fit its edges** bends its land again after you changed either side.
- What the player did in a part is still so when they return, and in saved games.
- **Game > Look of the windows > Levels stay as they were left** does the same for levels that are entered through doors or buttons.

## Languages

**Game > Languages** shows every word of the game in a table. Add a language and write the translation beside each. What the studio's own windows
say is there already in German, Spanish, French and Portuguese. The tables are `.csv` files, so somebody else can fill them in a spreadsheet.

- Players get the language of their computer. The piece **Language button** for screens lets them choose another.
- **Play here in** tries one. Only words are translated, not names that signals and scripts use.
- Chinese, Japanese and Korean need a **Font** that has their letters.

## When it is slow

Click the frame rate in the upper right corner. The window says how long pictures take, whether the graphics card or the processor
is busy, which objects cost the most, and what would help.

## Things to break and hang

**Breakable** shatters blocks, models and 2D pictures after a blow or a signal. **Rope** ties two objects together as a rope or a chain.
**Hinge** makes swinging doors, signs, wheels and windmills. Ropes and hinges move only objects whose **Body** is loose.

## Connections

Choose a button, zone or relay, press **C** and click what it should set off: a door, a lift, a lamp, an effect, a sound or a message.
A line shows every connection. Zones notice when the player enters, and can hurt, teleport or change the level.
Under the surface these are named signals, which you can also type in the properties.

## 2D levels

**Level > New** offers a level seen from the side, one seen from above, and a main menu. The first two are small complete
games to change or to empty. One project can hold 2D and 3D levels together.

A level is flat as soon as it has a **Flat view** object, which says how much is seen, how the view follows the hero, how
strong gravity is, and how bright it is without lamps. Signals, sounds, effects, lamps and zones work as in 3D.

| | |
|---|---|
| Wheel, right mouse | Zoom, move the view |
| Drag | Move an object. It keeps to the chosen steps, except with Ctrl |
| Squares at its edges | Size it. Shift keeps its shape |
| Round knob | Turn it |
| Click again | Choose what lies below |
| Drag over nothing | Choose everything inside |

- **Tiles**: choose the object, then a tile in its sheet, and paint in the level. Drag in the sheet to paint with several at
  once. **Edges** takes the right piece of a 3 by 3 block by itself. Tiles are walls, ledges to jump through, or only to look at.
- **Your own pictures**: put them in `assets/textures` and cut them into frames on the right. **Flipbook** plays frames, and
  **Moves** says which frames a figure shows while standing, walking, jumping and falling.
- **Ready parts** are under **2D** in the browser: heroes, critters, coins, hearts, spikes, crates, moving platforms, gates,
  levers, checkpoints, exits, turrets and backdrops that move more slowly than the front.
- **Light**: make the Flat view darker and tick **Lit by lamps** on pictures and tiles. Then lamps light them.

The starter pictures were made for this studio and may be used in any game.

## Screens

Menus, displays, dialogues and everything else on top of the game are screens. **Screens > New screen** begins with a finished
example: main menu, pause menu, display, game over, dialogue, options, inventory, or nothing.

- Put pieces from the bottom into the screen, drag them, and pull at their edges. Lines show when they are level with others.
- A **box** can place what is inside freely, in a row, a column or a grid. Drag within a row to change the order.
- Parts are tied to the nearest side or corner. Try other windows, from 4:3 to an upright phone, at the top.
- Texts show numbers in braces: `Coins: {coins}`. Bars show a number, sliders and switches change one or a setting of the game.
- Buttons go to a level, open or close screens, save, load, set numbers, quit, or send a signal to the level.
- **Only when** hides a part until something is so, such as `coins >= 10`.
- **Try it** runs the level with the screen open. Mouse, keys and gamepad all work without setting anything up.

A screen appears in a level through a **Screen** object: from the start, with a key, or on a signal.

| Key | |
|---|---|
| Arrows, with Shift | Move by 1 or 10 |
| Ctrl+C, X, V, D | Copy, cut, paste, double |
| Alt+drag | Pull out a copy |
| Escape | Choose what is around it |
| Double-click | Write in it |

## Exporting

**Level > Export the game** puts a folder with the program and its files into `export/`. It runs on the kind of computer
it was made on, and needs nothing else installed. Save first, as the export takes the files.

**Level > Export for Windows** makes one for Windows on a Linux computer. It needs the studio's source, `mingw-w64`, and once
`rustup target add x86_64-pc-windows-gnu`. The first time takes long, as everything is built anew. You can go on working meanwhile.
Instead, a `stillwood-studio.exe` beside the studio is used as it is.

## Limits

- 2D tiles are squares: there are no slopes, and a sheet of tiles cannot move. Use a **Moving platform** for that.
- **Edges** needs places at least two tiles wide, as its block has no pieces for narrow ones.
- Moving parts of screens, set under **Movement**, stand still in the designer. **Try it** shows them.
- A ragdoll knows how far joints bend, but not which way: a knee can bend forward.
- Patterns with thousands of pieces take a moment after each change. Prefer a **Forest** for plants over the whole land.
- A ground is at most 256 m wide. Use **Part of the world** for more.
- The sun stands still. Its light is baked, so there is no change of day and night.
- Light indoors is made for the level that was opened, not for the parts of a larger world. There, rooms are as bright as outside, and it rains in.
- Signals reach only what is there. A part of the world that is far away does not hear them.
- Games are for one player. There is nothing for playing over a network.
- What scripts and ready parts cannot do needs Rust, see [the kit](../kit/README.md).
