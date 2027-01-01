//! Saved games, and going from one level to another. A saved game holds every object of the level with its
//! components, how far doors and relays have got, the player, and `Vars`.
use crate::{KitSystems, input::Controls, logic::{Health, Inside, Offset, Progress}, player::Player, region::{self, Left, Snapshot}, script::Memory, timeline::Clock, walker::Gait};
use bevy::{platform::collections::HashMap, prelude::*};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};
use stillwood::{EditorPresent, level::{self, ObjectId}, prelude::*};

/// Whatever your game has to remember: keys found, people met, points. It stays from level to level and is saved.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vars(pub BTreeMap<String, String>);
impl Vars {
    pub fn set(&mut self, name: &str, value: impl ToString) { self.0.insert(name.into(), value.to_string()); }
    pub fn text(&self, name: &str) -> &str { self.0.get(name).map_or("", String::as_str) }
    /// 0 for what has not been set.
    pub fn number(&self, name: &str) -> f64 { self.text(name).parse().unwrap_or(0.0) }
}

#[derive(Resource, Clone)]
pub(crate) struct Folders { pub saves: Option<PathBuf>, pub levels: PathBuf }

#[derive(Serialize, Deserialize)]
struct SavedPlayer { place: Vec3, yaw: f32, pitch: f32, health: Health2 }
#[derive(Serialize, Deserialize)]
struct Health2 { points: f32, most: f32 }

#[derive(Serialize, Deserialize)]
struct SavedGame {
    /// Changes when old files can no longer be read.
    version: u32,
    level: Option<PathBuf>,
    objects: String,
    progress: BTreeMap<u32, Progress>,
    player: Option<SavedPlayer>,
    vars: Vars,
    /// How far timelines and scripts have got.
    #[serde(default)]
    clocks: BTreeMap<u32, Clock>,
    #[serde(default)]
    memories: BTreeMap<u32, Memory>,
    #[serde(default)]
    bag: crate::items::Bag,
    /// How the other parts of the world were left.
    #[serde(default)]
    left: Left,
}
const VERSION: u32 = 1;

fn slot_file(world: &World, slot: &str) -> Result<PathBuf, String> {
    if slot.is_empty() || !slot.chars().all(|c| c.is_alphanumeric() || " -_".contains(c)) { return Err(format!("'{slot}' cannot be the name of a saved game")); }
    Ok(world.resource::<Folders>().saves.clone().ok_or("there is no folder for saved games; set `saves` on the KitPlugin")?.join(format!("{slot}.save")))
}

/// Save the running game under a name. From a system: `commands.queue(|w: &mut World| save_game(w, "one"))`, with the result handled.
pub fn save_game(world: &mut World, slot: &str) -> Result<PathBuf, String> {
    let file = slot_file(world, slot)?;
    region::note_all(world);
    // This also numbers objects that have no number yet.
    let objects = level::to_text(world);
    let progress = world.query::<(&ObjectId, &Progress)>().iter(world).map(|(id, p)| (id.0, p.clone())).collect();
    let clocks = world.query::<(&ObjectId, &Clock)>().iter(world).map(|(id, c)| (id.0, c.clone())).collect();
    let memories = world.query::<(&ObjectId, &Memory)>().iter(world).map(|(id, m)| (id.0, m.clone())).collect();
    let player = world.query::<(&Transform, &Player, &Health)>().iter(world).next()
        .map(|(t, p, h)| SavedPlayer { place: t.translation, yaw: p.yaw, pitch: p.pitch, health: Health2 { points: h.points, most: h.most } });
    let game = SavedGame { version: VERSION, level: world.resource::<Level>().path.clone(), objects, progress, player, vars: world.resource::<Vars>().clone(), clocks, memories, bag: world.get_resource().cloned().unwrap_or_default(), left: world.get_resource().cloned().unwrap_or_default() };
    let text = ron::ser::to_string_pretty(&game, default()).map_err(|e| e.to_string())?;
    if let Some(folder) = file.parent() { std::fs::create_dir_all(folder).map_err(|e| e.to_string())?; }
    let half = file.with_extension("tmp");
    std::fs::write(&half, text).and_then(|_| std::fs::rename(&half, &file)).map_err(|e| format!("could not write {}: {e}", file.display()))?;
    Ok(file)
}

/// Go back to a saved game. On an error the running one goes on unchanged.
pub fn load_game(world: &mut World, slot: &str) -> Result<(), String> {
    let file = slot_file(world, slot)?;
    let text = std::fs::read_to_string(&file).map_err(|e| format!("could not read {}: {e}", file.display()))?;
    let game: SavedGame = ron::from_str(&text).map_err(|e| format!("could not read {}: {e}", file.display()))?;
    if game.version != VERSION { return Err(format!("{} is from another version of the game", file.display())); }
    level::apply_text(world, &game.objects)?;
    region::leave_all(world, false);
    if world.contains_resource::<Left>() { world.insert_resource(game.left); }
    forget(world);
    let objects: HashMap<u32, Entity> = world.query::<(Entity, &ObjectId)>().iter(world).map(|(e, id)| (id.0, e)).collect();
    for (id, progress) in game.progress {
        let Some(e) = objects.get(&id) else { continue };
        world.entity_mut(*e).insert((progress, Inside { quiet: true, ..default() }));
    }
    for (id, clock) in game.clocks { if let Some(e) = objects.get(&id) { world.entity_mut(*e).insert(clock); } }
    for (id, memory) in game.memories { if let Some(e) = objects.get(&id) { world.entity_mut(*e).insert(memory); } }
    follow_level(world, game.level);
    *world.resource_mut::<Vars>() = game.vars;
    if world.contains_resource::<crate::items::Bag>() { world.insert_resource(game.bag); }
    if let Some(saved) = game.player && let Some((mut t, mut p, mut g, mut h)) = world.query::<(&mut Transform, &mut Player, &mut Gait, &mut Health)>().iter_mut(world).next() {
        p.held = None;
        p.put(&mut t, &mut g, Transform::from_translation(saved.place).with_rotation(Quat::from_euler(EulerRot::YXZ, saved.yaw, saved.pitch, 0.0)));
        (h.points, h.most) = (saved.health.points, saved.health.most);
    }
    Ok(())
}

/// Drop everything that only the running game knew about the objects. It is made anew.
fn forget(world: &mut World) {
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Placed>>().iter(world).filter(|e| world.get::<Player>(*e).is_none()).collect();
    for e in all {
        world.entity_mut(e).remove::<(Progress, Inside, Offset, crate::npc::Route, crate::foe::Mind, crate::combat::Fighter, Clock, Memory, crate::timeline::Heading)>();
        crate::physics::strip(&mut world.commands(), e);
    }
    world.flush();
}

/// Plants and light belong to the level, so they are only made again when it is another one.
fn follow_level(world: &mut World, path: Option<PathBuf>) {
    // The editor keeps the level that is open, which it would otherwise write into the wrong file.
    if world.contains_resource::<EditorPresent>() || path.is_none() || world.resource::<Level>().path == path { return; }
    let mut level = world.resource_mut::<Level>();
    level.saved = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
    level.path = path;
    world.write_message(LevelRefresh);
}

/// Leave for another level, by the name of its file in `KitPlugin::levels`. The player begins at its `PlayerStart`.
pub fn go_to(world: &mut World, name: &str) -> Result<(), String> {
    let mut path = world.resource::<Folders>().levels.join(name);
    if path.extension().is_none() { path.set_extension("ron"); }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read the level {}: {e}", path.display()))?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // Nothing of the old level stays, even where the numbers of objects are the same.
    let backup = level::to_text(world);
    let old: Vec<(Option<ObjectId>, Entity)> = world.query_filtered::<(Option<&ObjectId>, Entity), (With<Placed>, Without<Unsaved>)>().iter(world).map(|(i, e)| (i.copied(), e)).collect();
    // Going to where one is already begins it anew.
    let from = region::here(world);
    let remembers = world.get_resource::<crate::items::Book>().is_some_and(|b| b.as_left);
    let as_left = remembers && from != stem;
    let snapshot = as_left.then(|| Snapshot::take(world, backup.clone(), &old.iter().filter_map(|(i, e)| Some((i.as_ref()?.0, *e))).collect::<Vec<_>>()));
    region::leave_all(world, as_left);
    old.into_iter().for_each(|(_, e)| { world.despawn(e); });
    let known = world.get_resource::<Left>().filter(|_| as_left).and_then(|l| l.all.get(&stem).cloned());
    if let Err(e) = level::apply_text(world, known.as_ref().map_or(&text, |k| &k.objects)) {
        level::apply_text(world, &backup)?;
        return Err(format!("could not read the level {}: {e}", path.display()));
    }
    if let Some(k) = &known { let new: Vec<(u32, Entity)> = world.query::<(&ObjectId, Entity)>().iter(world).map(|(i, e)| (i.0, e)).collect(); for (id, e) in new { k.give(world, id, e); } }
    if let Some(mut l) = world.get_resource_mut::<Left>() {
        if let Some(s) = snapshot { l.all.insert(from, s); } else if remembers { l.all.retain(|k, _| k.split('/').next() != Some(&stem)); } else { l.all.clear(); }
        l.level = Some(stem);
    }
    let players: Vec<Entity> = world.query_filtered::<Entity, Or<(With<Player>, With<crate::foe::Fallen>)>>().iter(world).collect();
    players.into_iter().for_each(|e| { world.despawn(e); });
    follow_level(world, Some(path));
    Ok(())
}

fn quick(mut commands: Commands, controls: Controls, folders: Res<Folders>, editor: Option<Res<EditorPresent>>) {
    if folders.saves.is_none() || editor.is_some() { return; }
    fn tell(world: &mut World, result: Result<String, String>) {
        let text = result.unwrap_or_else(|e| { error!("{e}"); e });
        for mut w in world.query::<&mut crate::logic::Words>().iter_mut(world) { *w = crate::logic::Words { text: text.clone(), left: 2.5 }; }
    }
    if controls.just_pressed("quick save") { commands.queue(|w: &mut World| { let r = save_game(w, "quick").map(|_| "Saved".into()); tell(w, r); }); }
    if controls.just_pressed("quick load") { commands.queue(|w: &mut World| { let r = load_game(w, "quick").map(|_| "Loaded".into()); tell(w, r); }); }
}

pub(crate) struct SavePlugin;
impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) { app.init_resource::<Vars>().add_systems(Update, quick.in_set(KitSystems::Think)); }
}
