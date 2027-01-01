//! Levels: objects placed in the world, kept in a text file. A game loads them as they are; the editor changes them.
use crate::{Engine, model::Model, native::{self, Native}};
use bevy::{
    ecs::reflect::ReflectComponent,
    platform::collections::{HashMap, HashSet},
    prelude::*,
    reflect::GetTypeRegistration,
    world_serialization::{DynamicEntity, DynamicWorldBuilder, serde::WorldDeserializer, WorldFilter},
};
use serde::de::DeserializeSeed;
use std::{any::TypeId, collections::BTreeMap, path::PathBuf};

/// Whether the game runs. Without the editor it always does.
/// Run game systems with `.run_if(in_state(Mode::Play))`, and give what they spawn `DespawnOnExit(Mode::Play)`.
/// While the game is paused they still run, but `Time` stands still.
#[derive(States, Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Edit,
    #[default]
    Play,
}

/// An object of the level. Its model hangs below it as children.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Placed {
    /// A name from the `Library`, or a glTF file such as `objects/chair.glb`. Empty for objects without a model.
    pub model: String,
}

/// Where the editor lists an object. It changes nothing in the game.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Folder {
    /// Folders inside of each other have a / between them.
    pub path: String,
    /// All objects of this folder are chosen and moved as one.
    pub together: bool,
}

/// The number an object has in the level file. It stays the same, so that files can be compared.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObjectId(pub u32);

/// Something that belongs to the running game and not to the level. It may show a model with `Placed`, but is never
/// written to the level file.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Unsaved;

/// An object from another level that is part of the world just now. It is `Unsaved` as well, as it belongs to that level.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The object that brought it.
    pub of: Entity,
    /// Its number in the file of its level.
    pub id: u32,
}
/// What stands in the world for real, from this level or another.
pub type InWorld = Or<(Without<Unsaved>, With<Piece>)>;

/// Ready-made objects, offered by the editor under "Add". The function gives a new object its components.
#[derive(Resource, Default, Clone)]
pub struct Templates(pub Vec<(&'static str, fn(&mut EntityWorldMut))>);

/// Models by name. Changing it updates every object.
#[derive(Resource, Default)]
pub struct Library(pub BTreeMap<String, Model>);

/// Asks the game to redo what depends on where objects stand: baked light, plants around them, and so on.
/// Sent when a level is loaded or its file changes, and by the editor's button.
#[derive(Message, Default)]
pub struct LevelRefresh;

/// The level file.
#[derive(Resource, Default)]
pub struct Level {
    pub path: Option<PathBuf>,
    /// Its text as last loaded or saved. None while there is no file.
    pub saved: Option<String>,
    /// The last thing that went wrong or changed, for the editor to show.
    pub note: Option<String>,
}

/// A component that is saved with the level and shown in the editor.
#[derive(Clone)]
pub struct GameComponent {
    pub id: TypeId,
    pub name: String,
}
#[derive(Resource, Default, Clone)]
pub struct GameComponents(pub Vec<GameComponent>);

pub trait GameApp {
    /// Save this component with the level and offer it in the editor. It needs `#[derive(Reflect, Default)]` and
    /// `#[reflect(Component, Default)]`. References to other entities are not kept.
    fn game_component<T: Component + Reflect + TypePath + GetTypeRegistration>(&mut self) -> &mut Self;
}
impl GameApp for App {
    fn game_component<T: Component + Reflect + TypePath + GetTypeRegistration>(&mut self) -> &mut Self {
        self.register_type::<T>().init_resource::<GameComponents>();
        let mut list = self.world_mut().resource_mut::<GameComponents>();
        if !list.0.iter().any(|c| c.id == TypeId::of::<T>()) { list.0.push(GameComponent { id: TypeId::of::<T>(), name: T::short_type_path().into() }); }
        self
    }
}

/// All objects as text.
pub fn to_text(world: &mut World) -> String {
    let mut ids: HashSet<u32> = HashSet::default();
    let (mut objects, mut new) = (Vec::new(), Vec::new());
    for (e, id) in world.query_filtered::<(Entity, Option<&ObjectId>), (With<Placed>, Without<Unsaved>, Without<Native>)>().iter(world) {
        // A copied object may carry the number of its original.
        match id { Some(id) if ids.insert(id.0) => objects.push((id.0, e)), _ => new.push(e) }
    }
    let mut next = ids.iter().max().map_or(1, |m| m + 1);
    new.sort_by_key(|e| e.index_u32());
    for e in new {
        world.entity_mut(e).insert(ObjectId(next));
        objects.push((next, e));
        next += 1;
    }
    objects.sort();
    let natives = native::to_parts(world);
    write(world, &objects, natives, next)
}

/// These objects as text, numbered as given.
fn write(world: &mut World, objects: &[(u32, Entity)], natives: Vec<native::Parts>, first: u32) -> String {
    let filter = world.resource::<GameComponents>().0.iter().fold(WorldFilter::deny_all(), |f, c| f.allow_by_id(c.id));
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut out = DynamicWorldBuilder::from_world(world, &registry).with_component_filter(filter).extract_entities(objects.iter().map(|o| o.1)).build();
    let number: HashMap<Entity, u32> = objects.iter().map(|(id, e)| (*e, *id)).collect();
    out.entities.sort_by_key(|e| number[&e.entity]);
    for e in &mut out.entities {
        e.entity = Entity::from_raw_u32(number[&e.entity]).expect("a small number");
        e.components.sort_by(|a, b| a.reflect_type_path().cmp(b.reflect_type_path()));
    }
    // Pieces the game builds itself have no number of their own: they are known by key.
    for (i, parts) in natives.into_iter().enumerate() {
        // The real types know how they are written.
        let mut components: Vec<_> = parts.into_iter().map(|p| native::own(&registry, p.0, &*p.1).unwrap_or(p.1)).collect();
        components.sort_by(|a, b| a.reflect_type_path().cmp(b.reflect_type_path()));
        out.entities.push(DynamicEntity { entity: Entity::from_raw_u32(first + i as u32).expect("a small number"), components });
    }
    out.serialize(&registry).expect("game components can be written as text")
}

/// Some objects as text, for prefabs and copies. Places are measured from `origin`.
pub fn some_to_text(world: &mut World, objects: &[Entity], origin: Vec3) -> String {
    let list: Vec<(u32, Entity)> = objects.iter().enumerate().map(|(i, e)| (i as u32 + 1, *e)).collect();
    numbered_to_text(world, &list, origin)
}

/// The same with numbers of your own, each of them once.
pub fn numbered_to_text(world: &mut World, list: &[(u32, Entity)], origin: Vec3) -> String {
    let before: Vec<Option<Transform>> = list.iter().map(|e| world.get::<Transform>(e.1).copied()).collect();
    for e in list { if let Some(mut t) = world.get_mut::<Transform>(e.1) { t.bypass_change_detection().translation -= origin; } }
    let text = write(world, list, Vec::new(), 0);
    // Exactly as before, without rounding.
    for (e, old) in list.iter().zip(before) { if let (Some(mut t), Some(old)) = (world.get_mut::<Transform>(e.1), old) { *t.bypass_change_detection() = old; } }
    text
}

/// Read the objects of a text without putting them anywhere. This can be done beside the game, on another thread.
pub fn read_text(registry: &AppTypeRegistry, server: &AssetServer, text: &str) -> Result<Vec<DynamicEntity>, String> {
    let (registry, mut assets) = (registry.read(), server.clone());
    let mut reader = ron::de::Deserializer::from_str(text).map_err(|e| e.to_string())?;
    let new = WorldDeserializer { type_registry: &registry, load_from_path: &mut assets }.deserialize(&mut reader).map_err(|e| reader.span_error(e).to_string())?;
    Ok(new.entities)
}

/// Put an object that was read into the world, as a new one.
pub fn put(world: &mut World, object: &DynamicEntity, origin: Vec3, turn: Quat) -> Option<Entity> {
    let e = if let Some(parts) = as_native(object) { native::from_prefab(world, &parts)? } else {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        let mut e = world.spawn_empty();
        for part in &object.components {
            let Some(access) = part.get_represented_type_info().and_then(|i| registry.get_type_data::<ReflectComponent>(i.type_id())) else { continue };
            access.insert(&mut e, &**part, &registry);
        }
        e.id()
    };
    if let Some(mut t) = world.get_mut::<Transform>(e) { *t = Transform::from_translation(origin).with_rotation(turn) * *t; }
    settle(world, e);
    Some(e)
}

/// Add the objects of a text to the level, as new ones. The first is the first in the text.
pub fn add_text(world: &mut World, text: &str, origin: Vec3, turn: Quat) -> Result<Vec<Entity>, String> {
    let (registry, server) = (world.resource::<AppTypeRegistry>().clone(), world.resource::<AssetServer>().clone());
    let new = read_text(&registry, &server, text)?;
    Ok(new.iter().filter_map(|o| put(world, o, origin, turn)).collect())
}

/// Its components, if it is a piece the game builds itself.
fn as_native(object: &DynamicEntity) -> Option<native::Parts> {
    let parts: native::Parts = object.components.iter().filter_map(|c| Some((c.get_represented_type_info()?.type_id(), c.to_dynamic().ok()?))).collect();
    parts.iter().any(|p| p.0 == TypeId::of::<Native>()).then_some(parts)
}

/// Show another level file, or an empty level if the file does not exist yet.
pub fn open(world: &mut World, path: PathBuf) -> Result<(), String> {
    let text = if path.exists() { Some(std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?) } else { None };
    let backup = to_text(world);
    native::from_parts(world, Vec::new());
    let old: Vec<Entity> = world.query_filtered::<Entity, (With<Placed>, Without<Unsaved>, Without<Native>)>().iter(world).collect();
    for e in old { world.despawn(e); }
    if let Some(text) = &text && let Err(e) = apply_text(world, text) {
        apply_text(world, &backup)?;
        return Err(format!("could not read {}: {e}", path.display()));
    }
    let mut level = world.resource_mut::<Level>();
    (level.path, level.saved) = (Some(path), text);
    world.write_message(LevelRefresh);
    Ok(())
}

/// Bevy works out where things are at the end of a frame, but game systems may look at a new object before that.
fn settle(world: &mut World, e: Entity) {
    if let Some(t) = world.get::<Transform>(e).copied() && !world.entity(e).contains::<ChildOf>() { world.entity_mut(e).insert(GlobalTransform::from(t)); }
}

/// Make the objects match the text. Those that already do are left alone. On an error nothing changes.
pub fn apply_text(world: &mut World, text: &str) -> Result<(), String> {
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut assets = world.resource::<AssetServer>().clone();
    let mut reader = ron::de::Deserializer::from_str(text).map_err(|e| e.to_string())?;
    let new = WorldDeserializer { type_registry: &registry, load_from_path: &mut assets }
        .deserialize(&mut reader).map_err(|e| reader.span_error(e).to_string())?;

    let mut live: HashMap<u32, Entity> = HashMap::default();
    let mut strays = Vec::new();
    for (e, id) in world.query_filtered::<(Entity, Option<&ObjectId>), (With<Placed>, Without<Unsaved>, Without<Native>)>().iter(world) {
        if let Some(id) = id && !live.contains_key(&id.0) { live.insert(id.0, e); } else { strays.push(e); }
    }
    let kinds = world.resource::<GameComponents>().clone();
    let mut natives = Vec::new();
    for object in new.entities {
        if let Some(parts) = as_native(&object) { natives.push(parts); continue; }
        let id = object.entity.index_u32();
        let e = live.remove(&id).unwrap_or_else(|| world.spawn(ObjectId(id)).id());
        for kind in &kinds.0 {
            let Some(access) = registry.get_type_data::<ReflectComponent>(kind.id) else { continue };
            let value = object.components.iter().find(|c| c.get_represented_type_info().is_some_and(|i| i.type_id() == kind.id));
            let mut target = world.entity_mut(e);
            match value {
                None => access.remove(&mut target),
                Some(v) => {
                    let same = access.reflect(&target).is_some_and(|old| old.reflect_partial_eq(&**v) == Some(true));
                    if !same { access.insert(&mut target, &**v, &registry); }
                }
            }
        }
        settle(world, e);
    }
    for e in live.into_values().chain(strays) { world.despawn(e); }
    native::from_parts(world, natives);
    Ok(())
}

/// Write the level to its file.
pub fn save(world: &mut World) -> Result<PathBuf, String> {
    let path = world.resource::<Level>().path.clone().ok_or("there is no level file; set `level` on the EnginePlugin")?;
    let text = to_text(world);
    if let Some(folder) = path.parent() { std::fs::create_dir_all(folder).map_err(|e| e.to_string())?; }
    // Through a second file, so that a crash cannot leave half a level.
    let half = path.with_extension("tmp");
    std::fs::write(&half, &text).and_then(|_| std::fs::rename(&half, &path)).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    world.resource_mut::<Level>().saved = Some(text);
    Ok(path)
}

/// Load the level file at the start, and again whenever something else changes it.
pub(crate) fn follow_file(world: &mut World, mut wait: Local<f32>, mut started: Local<bool>) {
    let first = !std::mem::replace(&mut *started, true);
    *wait -= world.resource::<Time<bevy::time::Real>>().delta_secs();
    if !first && (*wait > 0.0 || !world.resource::<Engine>().hot_reload) { return; }
    *wait = 0.5;
    // Changes that arrive while playing in the editor would be lost when it stops, so they wait.
    let playing = world.contains_resource::<crate::EditorPresent>() && *world.resource::<State<Mode>>().get() == Mode::Play;
    if playing && !first { return; }
    let level = world.resource::<Level>();
    let Some(text) = level.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
    if level.saved.as_ref() == Some(&text) { return; }
    let result = apply_text(world, &text);
    let mut level = world.resource_mut::<Level>();
    // Remembered even when broken, so that it is reported once.
    level.saved = Some(text);
    match result {
        Ok(()) => {
            level.note = Some(if first { "Level loaded".into() } else { "Level file changed: loaded again".into() });
            world.write_message(LevelRefresh);
        }
        Err(e) => {
            error!("could not read the level: {e}");
            level.note = Some(format!("Could not read the level: {e}"));
        }
    }
}

// ---------------------------------------------------------------- models

/// The model an object currently shows.
#[derive(Component)]
pub(crate) struct Shown(String);
#[derive(Component, Clone)]
pub(crate) struct PartOfObject;

pub(crate) fn show_models(
    mut commands: Commands,
    (library, server, characters): (Res<Library>, Res<AssetServer>, Res<crate::body::Characters>),
    changed: Query<Entity, Changed<Placed>>,
    objects: Query<(Entity, &Placed, Option<&Shown>, Option<&Children>)>,
    parts: Query<(), With<PartOfObject>>,
) {
    let all = library.is_changed();
    let list: Vec<Entity> = if all { objects.iter().map(|o| o.0).collect() } else { changed.iter().collect() };
    for (e, placed, shown, children) in objects.iter_many(list).flatten() {
        if !all && shown.is_some_and(|s| s.0 == placed.model) { continue; }
        for child in children.into_iter().flatten().filter(|c| parts.contains(**c)) { commands.entity(*child).despawn(); }
        commands.entity(e).insert(Shown(placed.model.clone()));
        if let Some(model) = library.0.get(&placed.model) {
            model.spawn_with(&mut commands, Transform::IDENTITY, (PartOfObject, ChildOf(e)));
        } else if placed.model.ends_with(".glb") || placed.model.ends_with(".gltf") {
            let file = characters.0.get(&placed.model).and_then(|c| c.file.clone()).unwrap_or_else(|| placed.model.clone());
            commands.spawn((PartOfObject, ChildOf(e), WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(file)))));
        } else if !placed.model.is_empty() && !library.0.is_empty() {
            warn!("the library has no model '{}'", placed.model);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Component, Reflect, Default, Debug, PartialEq, Clone)]
    #[reflect(Component, Default)]
    struct Health { points: f32, tags: Vec<String> }

    fn world() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.game_component::<Placed>().game_component::<Transform>().game_component::<Name>().game_component::<Health>();
        app
    }

    #[test]
    fn a_level_survives_the_trip() {
        let mut app = world();
        let w = app.world_mut();
        let a = w.spawn((Placed { model: "tree".into() }, Name::new("First"), Transform::from_xyz(1.0, 0.1, -3.7).with_rotation(Quat::from_rotation_y(0.7)))).id();
        let b = w.spawn((Placed::default(), Health { points: 5.0, tags: vec!["x".into(), "y".into()] })).id();
        let text = to_text(w);
        assert_eq!(text, to_text(w), "the same level gives the same text");

        // Everything a game may do: change, add, remove, destroy.
        w.entity_mut(a).insert((Transform::default(), Health::default()));
        w.get_mut::<Health>(b).unwrap().tags.push("z".into());
        w.spawn(Placed::default());
        apply_text(w, &text).unwrap();
        assert_eq!(text, to_text(w));
        assert!(w.get::<Health>(a).is_none() && w.get_entity(a).is_ok(), "the object itself is kept");
        let passing = w.spawn((Placed { model: "ghost".into() }, Unsaved)).id();
        w.despawn(a);
        apply_text(w, &text).unwrap();
        assert_eq!(text, to_text(w));

        assert!(w.get_entity(passing).is_ok(), "what the game itself made is neither saved nor removed");

        // And into another world.
        let mut other = world();
        apply_text(other.world_mut(), &text).unwrap();
        assert_eq!(text, to_text(other.world_mut()));
    }

    #[test]
    fn prefabs_are_put_where_they_belong() {
        let mut app = world();
        let w = app.world_mut();
        let a = w.spawn((Placed { model: "tree".into() }, Transform::from_xyz(5.0, 1.0, 2.0))).id();
        let b = w.spawn((Placed::default(), Health { points: 3.0, ..default() }, Transform::from_xyz(6.0, 1.0, 2.0))).id();
        let text = some_to_text(w, &[a, b], Vec3::new(5.0, 1.0, 2.0));
        assert_eq!(w.get::<Transform>(a).unwrap().translation, Vec3::new(5.0, 1.0, 2.0));
        let new = add_text(w, &text, Vec3::new(0.0, 0.0, 10.0), Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)).unwrap();
        assert_eq!(new.len(), 2);
        assert!(w.get::<Transform>(new[0]).unwrap().translation.distance(Vec3::new(0.0, 0.0, 10.0)) < 1e-5);
        assert!(w.get::<Transform>(new[1]).unwrap().translation.distance(Vec3::new(0.0, 0.0, 9.0)) < 1e-5);
        assert_eq!(w.get::<Health>(new[1]).unwrap().points, 3.0);
        assert!(new.iter().all(|e| w.get::<ObjectId>(*e).is_none()));
    }

    #[test]
    fn broken_text_changes_nothing() {
        let mut app = world();
        let w = app.world_mut();
        w.spawn(Placed { model: "tree".into() });
        let text = to_text(w);
        for bad in ["", "(", &text.replace("Placed", "Plaice")] { assert!(apply_text(w, bad).is_err()); }
        assert_eq!(text, to_text(w));
    }
}
