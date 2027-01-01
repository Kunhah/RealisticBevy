//! Scenery that a game builds in code, made editable. A game wraps each piece in `begin` and `end`; the piece is then an
//! object of the level. Only what the editor changed is written to the level file, so the code stays in charge of the rest.
use crate::level::{GameComponents, ObjectId, Placed};
use bevy::{
    math::Affine3A,
    ecs::{entity::EntityCloner, reflect::ReflectComponent},
    platform::collections::HashMap,
    prelude::*,
    reflect::{ReflectFromReflect, TypeRegistry},
};
use std::{any::TypeId, collections::BTreeMap};

/// A piece of scenery made by the game's own code.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Native {
    /// Stays the same from one start to the next. A second "Tree" becomes "Tree 2".
    pub key: String,
    /// The key of the piece this one was copied from. Empty for those the game makes.
    pub copy_of: String,
    pub hidden: bool,
}
impl Native {
    pub fn new(key: impl Into<String>) -> Self { Self { key: key.into(), ..default() } }
}

pub(crate) type Parts = Vec<(TypeId, Box<dyn PartialReflect>)>;

/// Where the game put it. A copy has that of its original.
#[derive(Component, Clone, Copy, Debug)]
pub struct Start(pub Transform);
impl Start {
    /// From places as the game knew them when it built the piece, to where they are now.
    pub fn to_now(&self, now: &Transform) -> Affine3A { now.compute_affine() * self.0.compute_affine().inverse() }
}

/// How the game made it.
#[derive(Component)]
pub(crate) struct Home(Parts);

/// What the level file says about pieces, by key. Kept for those the game has not built yet, or builds again.
#[derive(Resource, Default)]
pub(crate) struct Edits(pub BTreeMap<String, Parts>);

/// Pieces being built, innermost last.
#[derive(Resource, Default)]
struct Recording(Vec<Vec<Entity>>);

/// Everything spawned until `end` belongs to one piece. Does nothing in a program without the engine, such as a test.
pub fn begin(commands: &mut Commands) {
    commands.queue(|world: &mut World| if let Some(mut r) = world.get_resource_mut::<Recording>() { r.0.push(Vec::new()); });
}
/// The piece since `begin` is complete. Its place is the middle of its parts, on the height of the lowest.
pub fn end(commands: &mut Commands, key: impl Into<String>) {
    let key = key.into();
    commands.queue(move |world: &mut World| { finish(world, key, None); });
}
/// As `end`, with a place of your choosing, around which it turns, and more components for the piece: what the game needs
/// to know about it, such as how it blocks the way. Copies made in the editor get them as well.
pub fn end_with(commands: &mut Commands, key: impl Into<String>, at: Option<Vec3>, more: impl Bundle) {
    let key = key.into();
    commands.queue(move |world: &mut World| if let Some(e) = finish(world, key, at) { world.entity_mut(e).insert(more); });
}

fn finish(world: &mut World, key: String, at: Option<Vec3>) -> Option<Entity> {
    let parts = world.get_resource_mut::<Recording>()?.0.pop()?;
    // An inner piece is an object of its own.
    let parts: Vec<Entity> = parts.into_iter().filter(|e| world.get_entity(*e).is_ok_and(|e| e.contains::<Transform>() && !e.contains::<ChildOf>() && !e.contains::<Native>())).collect();
    if parts.is_empty() { return None; }
    // One thing with everything below it is a piece already, and stays where the game expects it.
    if let [e] = parts[..] && at.is_none() { world.entity_mut(e).insert_if_new(Visibility::default()).insert(Native::new(key)); return Some(e); }
    let places: Vec<Vec3> = parts.iter().map(|e| world.get::<Transform>(*e).unwrap().translation).collect();
    let at = at.unwrap_or_else(|| (places.iter().sum::<Vec3>() / places.len() as f32).with_y(places.iter().map(|p| p.y).fold(f32::MAX, f32::min)));
    let root = world.spawn((Native::new(key), Transform::from_translation(at), GlobalTransform::from_translation(at))).id();
    for e in parts {
        world.get_mut::<Transform>(e).unwrap().translation -= at;
        world.entity_mut(e).insert(ChildOf(root));
    }
    Some(root)
}

fn record(add: On<Add<Transform>>, mut recording: ResMut<Recording>) { if let Some(list) = recording.0.last_mut() { list.push(add.entity); } }

/// A copy with its real type, which knows how to compare and write itself.
pub(crate) fn own(registry: &TypeRegistry, id: TypeId, value: &dyn PartialReflect) -> Option<Box<dyn PartialReflect>> {
    registry.get_type_data::<ReflectFromReflect>(id).and_then(|r| r.from_reflect(value)).map(|v| v.into_partial_reflect()).or_else(|| value.to_dynamic().ok())
}

fn parts_of(world: &World, registry: &TypeRegistry, e: Entity) -> Parts {
    let kinds = &world.resource::<GameComponents>().0;
    kinds.iter().filter(|k| k.id != TypeId::of::<Native>()).filter_map(|k| Some((k.id, own(registry, k.id, registry.get_type_data::<ReflectComponent>(k.id)?.reflect(world.entity(e))?.as_partial_reflect())?))).collect()
}

/// Make the registered components of an object exactly these.
fn apply(world: &mut World, registry: &TypeRegistry, e: Entity, parts: &Parts) {
    for kind in world.resource::<GameComponents>().0.clone() {
        let Some(access) = registry.get_type_data::<ReflectComponent>(kind.id) else { continue };
        let value = parts.iter().find(|p| p.0 == kind.id);
        // Its own card is only changed, never taken away.
        if value.is_none() && kind.id == TypeId::of::<Native>() { continue; }
        let mut target = world.entity_mut(e);
        match value {
            None => access.remove(&mut target),
            Some((_, v)) => if !access.reflect(&target).is_some_and(|old| old.reflect_partial_eq(&**v) == Some(true)) { access.insert(&mut target, &**v, registry); }
        }
    }
    // Parts hang below it, so without a parent its own place is the global one.
    if let Some(t) = world.get::<Transform>(e).copied() && !world.entity(e).contains::<ChildOf>() { world.entity_mut(e).insert(GlobalTransform::from(t)); }
}

fn all(world: &mut World) -> BTreeMap<String, Entity> {
    world.query_filtered::<(Entity, &Native), With<Home>>().iter(world).map(|(e, n)| (n.key.clone(), e)).collect()
}

fn free_key(taken: impl Fn(&str) -> bool, key: &str) -> String {
    if !key.is_empty() && !taken(key) { return key.into(); }
    let base = key.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    let base = if base.is_empty() { "Piece" } else { base };
    (2..).map(|i| format!("{base} {i}")).find(|k| !taken(k)).unwrap()
}

/// Another one of the same, with everything below it. The new piece is where the old one is.
pub fn copy(world: &mut World, from: Entity, key: Option<String>) -> Option<Entity> {
    let native = world.get::<Native>(from)?.clone();
    let (live, edits) = (all(world), &world.resource::<Edits>().0);
    let key = key.unwrap_or_else(|| free_key(|k| live.contains_key(k) || edits.contains_key(k), &native.key));
    let origin = if native.copy_of.is_empty() { native.key } else { native.copy_of };
    let to = world.spawn_empty().id();
    let mut builder = EntityCloner::build_opt_out(world);
    builder.linked_cloning(true).deny::<(Home, ObjectId, Native)>();
    builder.finish().clone_entity(world, from, to);
    let registry = world.resource::<AppTypeRegistry>().clone();
    let home = parts_of(world, &registry.read(), to);
    world.entity_mut(to).insert((Native { key: key.clone(), copy_of: origin, hidden: false }, Name::new(key), Home(home), Placed::default()));
    Some(to)
}

/// New pieces join the level, and get what its file says about them.
pub(crate) fn adopt(world: &mut World, mut order: Local<u32>) {
    let new: Vec<Entity> = world.query_filtered::<Entity, (With<Native>, Without<Home>)>().iter(world).collect();
    if new.is_empty() { return; }
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let mut live = all(world);
    for e in new {
        *order += 1;
        let key = free_key(|k| live.contains_key(k), &world.get::<Native>(e).unwrap().key);
        world.get_mut::<Native>(e).unwrap().key = key.clone();
        let mut target = world.entity_mut(e);
        let start = Start(*target.get::<Transform>().unwrap());
        target.insert_if_new((Placed::default(), Name::new(key.clone()), start));
        let home = parts_of(world, &registry, e);
        world.entity_mut(e).insert(Home(home));
        live.insert(key, e);
    }
    refresh(world, &registry);
}

/// Bring every piece in line with `Edits`.
fn refresh(world: &mut World, registry: &TypeRegistry) {
    let edits = std::mem::take(&mut world.resource_mut::<Edits>().0);
    let mut live = all(world);
    let card = |parts: &Parts| parts.iter().find(|p| p.0 == TypeId::of::<Native>()).and_then(|p| Native::from_reflect(&*p.1));
    for (key, e) in live.clone() {
        if edits.contains_key(&key) { continue; }
        let native = world.get::<Native>(e).unwrap().clone();
        if !native.copy_of.is_empty() { world.despawn(e); live.remove(&key); continue; }
        // Back to how the game made it.
        let home = world.entity_mut(e).take::<Home>().unwrap();
        apply(world, registry, e, &home.0);
        world.entity_mut(e).insert(home);
        if native.hidden { world.get_mut::<Native>(e).unwrap().hidden = false; }
    }
    for (key, parts) in &edits {
        if !live.contains_key(key) {
            let Some(from) = card(parts).filter(|n| !n.copy_of.is_empty()).and_then(|n| live.get(&n.copy_of).copied()) else { continue };
            // A copy is of the piece as the game made it.
            let Some(new) = copy(world, from, Some(key.clone())) else { continue };
            live.insert(key.clone(), new);
        }
        apply(world, registry, live[key], parts);
    }
    world.resource_mut::<Edits>().0 = edits;
}

/// Whether the editor changed it.
fn changed(world: &World, registry: &TypeRegistry, e: Entity) -> bool {
    let (Some(native), Some(home)) = (world.get::<Native>(e), world.get::<Home>(e)) else { return false };
    if native.hidden || !native.copy_of.is_empty() { return true; }
    let now = parts_of(world, registry, e);
    now.len() != home.0.len() || now.iter().zip(&home.0).any(|(a, b)| a.0 != b.0 || a.1.reflect_partial_eq(&*b.1) != Some(true))
}

/// The changed pieces as the level file has them, after bringing `Edits` up to date.
pub(crate) fn to_parts(world: &mut World) -> Vec<Parts> {
    if !world.contains_resource::<Edits>() { return Vec::new(); }
    let registry = world.resource::<AppTypeRegistry>().clone();
    let registry = registry.read();
    let live = all(world);
    let mut edits = std::mem::take(&mut world.resource_mut::<Edits>().0);
    // A copy that is gone was removed in the editor, unless its original is gone too.
    let card = |parts: &Parts| parts.iter().find(|p| p.0 == TypeId::of::<Native>()).and_then(|p| Native::from_reflect(&*p.1));
    edits.retain(|key, parts| live.contains_key(key) || card(parts).is_none_or(|n| n.copy_of.is_empty() || !live.contains_key(&n.copy_of)));
    for (key, e) in &live {
        if !changed(world, &registry, *e) { edits.remove(key); continue; }
        let mut parts = parts_of(world, &registry, *e);
        parts.extend(world.get::<Native>(*e).unwrap().to_dynamic().ok().map(|v| (TypeId::of::<Native>(), v)));
        edits.insert(key.clone(), parts);
    }
    let out = edits.values().map(|p| p.iter().filter_map(|(id, v)| Some((*id, v.to_dynamic().ok()?))).collect()).collect();
    world.resource_mut::<Edits>().0 = edits;
    out
}

/// What a level file says about pieces: replaces all that was known.
pub(crate) fn from_parts(world: &mut World, list: Vec<Parts>) {
    if !world.contains_resource::<Edits>() { return; }
    let edits = list.into_iter().filter_map(|parts| Some((Native::from_reflect(&*parts.iter().find(|p| p.0 == TypeId::of::<Native>())?.1)?.key, parts))).collect();
    world.resource_mut::<Edits>().0 = edits;
    let registry = world.resource::<AppTypeRegistry>().clone();
    refresh(world, &registry.read());
}

/// A piece out of a prefab: always a copy.
pub(crate) fn from_prefab(world: &mut World, parts: &Parts) -> Option<Entity> {
    let native = Native::from_reflect(&*parts.iter().find(|p| p.0 == TypeId::of::<Native>())?.1)?;
    let origin = if native.copy_of.is_empty() { native.key } else { native.copy_of };
    let from = *all(world).get(&origin)?;
    let new = copy(world, from, None)?;
    let registry = world.resource::<AppTypeRegistry>().clone();
    let rest: Parts = parts.iter().filter(|p| p.0 != TypeId::of::<Native>() && p.0 != TypeId::of::<Name>()).filter_map(|(id, v)| Some((*id, v.to_dynamic().ok()?))).collect();
    let name = world.get::<Name>(new).cloned();
    apply(world, &registry.read(), new, &rest);
    if let Some(name) = name { world.entity_mut(new).insert(name); }
    Some(new)
}

/// Also against the game, which may show and hide pieces by itself.
fn hide(mut pieces: Query<(Entity, &Native, &mut Visibility)>, mut before: Local<HashMap<Entity, Visibility>>) {
    for (e, native, mut seen) in &mut pieces {
        if native.hidden { if *seen != Visibility::Hidden { before.insert(e, *seen); *seen = Visibility::Hidden; } } else if let Some(old) = before.remove(&e) { *seen = old; }
    }
}

pub(crate) struct NativePlugin;
impl Plugin for NativePlugin {
    fn build(&self, app: &mut App) {
        use crate::level::GameApp;
        app.init_resource::<crate::guest::Frame>().init_resource::<Recording>().init_resource::<Edits>().add_observer(record).game_component::<Native>()
            // Before anything of the game looks at them, and again after states have changed.
            .add_systems(PreUpdate, adopt).add_systems(Update, adopt.after(crate::level::follow_file))
            .add_systems(PostUpdate, hide.before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{self, GameApp};

    fn world() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), NativePlugin));
        app.game_component::<Placed>().game_component::<Transform>().game_component::<Name>();
        app.init_resource::<level::Level>().add_message::<level::LevelRefresh>().insert_resource(crate::Engine { cache: None, hot_reload: false, assets: "assets".into() }).init_state_for_test();
        app
    }
    trait Setup { fn init_state_for_test(&mut self); fn build_garden(&mut self); fn piece(&mut self, key: &str) -> Entity; }
    impl Setup for App {
        fn init_state_for_test(&mut self) { self.add_plugins(bevy::state::app::StatesPlugin).init_state::<level::Mode>(); }
        fn build_garden(&mut self) {
            self.world_mut().run_system_cached(|mut commands: Commands| for x in [0.0, 10.0] {
                begin(&mut commands);
                let trunk = commands.spawn(Transform::from_xyz(x, 1.0, 0.0)).id();
                commands.spawn((Transform::from_xyz(0.0, 1.0, 0.0), ChildOf(trunk)));
                commands.spawn(Transform::from_xyz(x + 2.0, 3.0, 0.0));
                end(&mut commands, "Tree");
            }).unwrap();
            self.update();
        }
        fn piece(&mut self, key: &str) -> Entity { all(self.world_mut())[key] }
    }
    fn at(app: &App, e: Entity) -> Vec3 { app.world().get::<Transform>(e).unwrap().translation }

    #[test]
    fn only_changes_are_written_and_they_come_back() {
        let mut app = world();
        app.build_garden();
        let empty = level::to_text(app.world_mut());
        assert!(!empty.contains("Tree"), "nothing was changed: {empty}");
        let (a, b) = (app.piece("Tree"), app.piece("Tree 2"));
        assert_eq!(at(&app, a), Vec3::new(1.0, 1.0, 0.0), "the middle, at the lowest part");
        app.world_mut().get_mut::<Transform>(a).unwrap().translation.x = 5.0;
        app.world_mut().get_mut::<Native>(b).unwrap().hidden = true;
        let c = copy(app.world_mut(), a, None).unwrap();
        app.world_mut().get_mut::<Transform>(c).unwrap().translation.z = 7.0;
        let text = level::to_text(app.world_mut());

        // The file may be read before the game builds anything.
        let mut other = world();
        level::apply_text(other.world_mut(), &text).unwrap();
        assert_eq!(text, level::to_text(other.world_mut()), "kept while waiting");
        other.build_garden();
        other.update();
        let (a, b, c) = (other.piece("Tree"), other.piece("Tree 2"), other.piece("Tree 3"));
        assert_eq!(at(&other, a).x, 5.0);
        assert_eq!(*other.world().get::<Visibility>(b).unwrap(), Visibility::Hidden);
        assert_eq!(at(&other, c), Vec3::new(5.0, 1.0, 7.0));
        assert_eq!(other.world().get::<Children>(c).unwrap().len(), 2);
        assert_eq!(text, level::to_text(other.world_mut()));

        // Undoing everything.
        level::apply_text(other.world_mut(), &empty).unwrap();
        other.update();
        assert_eq!((at(&other, a).x, all(other.world_mut()).len()), (1.0, 2));
        assert_eq!(*other.world().get::<Visibility>(b).unwrap(), Visibility::Inherited);
    }

    #[test]
    fn a_single_thing_stays_as_the_game_made_it() {
        let mut app = world();
        let e = app.world_mut().run_system_cached(|mut commands: Commands| {
            begin(&mut commands);
            let e = commands.spawn(Transform::from_xyz(3.0, 2.0, 1.0)).id();
            commands.spawn((Transform::default(), ChildOf(e)));
            end_with(&mut commands, "Shrine", None, Visibility::Visible);
            e
        }).unwrap();
        app.update();
        assert_eq!(app.piece("Shrine"), e);
        assert_eq!(at(&app, e), Vec3::new(3.0, 2.0, 1.0));
        assert_eq!(*app.world().get::<Visibility>(e).unwrap(), Visibility::Visible);
    }

    #[test]
    fn changes_outlive_a_piece_that_is_built_again() {
        let mut app = world();
        app.build_garden();
        let a = app.piece("Tree");
        app.world_mut().get_mut::<Transform>(a).unwrap().translation.x = 5.0;
        let text = level::to_text(app.world_mut());
        for key in ["Tree", "Tree 2"] { let e = app.piece(key); app.world_mut().despawn(e); }
        assert_eq!(text, level::to_text(app.world_mut()));
        app.build_garden();
        let a = app.piece("Tree");
        assert_eq!(at(&app, a).x, 5.0);
    }
}
