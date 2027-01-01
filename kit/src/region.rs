//! Worlds larger than one level. A `Region` is a place where the objects of another level appear as soon as the player
//! comes near, and go again when they are far away. Each part stays a level of its own that is opened and changed by itself.
//! What happened there is remembered, see `Left`.
use crate::{KitSystems, foe::Fallen, logic::{Inside, Progress}, player::{Player, PlayerStart}, save::Folders, script::Memory, terrain::{Field, Prepared, Terrain}, timeline::Clock};
use bevy::{ecs::system::SystemState, prelude::*, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}, world_serialization::DynamicEntity};
use serde::{Deserialize, Serialize};
use std::{any::TypeId, collections::{BTreeMap, VecDeque}, path::PathBuf, time::{Duration, Instant}};
use stillwood::{graph::Look, level, prelude::*};

/// Another level as a part of this world. The object's place is where the middle of that level comes to lie. Player starts,
/// suns, weathers, music and further regions in there are left out, as this level has its own.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Region {
    /// The name of its file.
    pub level: String,
    /// How much ground it covers, in metres.
    pub size: Vec2,
    /// It is there when the player is this close to its edge.
    pub near: f32,
    /// While it is not there, its ground is still seen from afar.
    pub far: bool,
}
impl Default for Region { fn default() -> Self { Self { level: String::new(), size: Vec2::splat(128.0), near: 60.0, far: true } } }
impl Region {
    /// Metres from its edge, 0 inside.
    pub fn distance(&self, at: Vec3, p: Vec3) -> f32 { ((p - at).xz().abs() - self.size * 0.5).max(Vec2::ZERO).length() }
}

/// Objects as they were left, with how far they had got.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot { pub(crate) objects: String, progress: BTreeMap<u32, Progress>, clocks: BTreeMap<u32, Clock>, memories: BTreeMap<u32, Memory> }
impl Snapshot {
    pub(crate) fn take(world: &World, objects: String, list: &[(u32, Entity)]) -> Self {
        fn all<T: Component + Clone>(world: &World, list: &[(u32, Entity)]) -> BTreeMap<u32, T> { list.iter().filter_map(|(id, e)| Some((*id, world.get::<T>(*e)?.clone()))).collect() }
        Self { objects, progress: all(world, list), clocks: all(world, list), memories: all(world, list) }
    }
    /// Go on from there.
    pub(crate) fn give(&self, world: &mut World, id: u32, e: Entity) {
        let mut e = world.entity_mut(e);
        if let Some(p) = self.progress.get(&id) { e.insert((p.clone(), Inside { quiet: true, ..default() })); }
        if let Some(c) = self.clocks.get(&id) { e.insert(c.clone()); }
        if let Some(m) = self.memories.get(&id) { e.insert(m.clone()); }
    }
}

/// How the player left the parts of the world, and with `Book::as_left` whole levels too. It is saved with the game.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Left {
    /// The level that is played, once it is not the first.
    pub(crate) level: Option<String>,
    pub(crate) all: BTreeMap<String, Snapshot>,
}

/// The name of the level that is played.
pub(crate) fn here(world: &World) -> String {
    world.get_resource::<Left>().and_then(|l| l.level.clone()).or_else(|| world.get_resource::<Level>()?.path.as_ref()?.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default()
}
fn key(world: &World, r: &Region, at: Vec3) -> String { format!("{}/{}/{} {}", here(world), r.level, at.x.round(), at.z.round()) }
fn file(world: &World, level: &str) -> Option<PathBuf> { let mut p = world.get_resource::<Folders>()?.levels.join(level); if p.extension().is_none() { p.set_extension("ron"); } Some(p) }

/// What was read, ready to be put into the world.
struct Parts { objects: VecDeque<(DynamicEntity, Option<Field>)>, snapshot: Option<Snapshot> }
enum Stage { Away, Reading(Task<Result<Parts, String>>), Coming(Parts), Here, /** It could not be read. */ Lost }
/// What the running program knows about a region.
#[derive(Component)]
struct Status { state: Stage, level: String, at: Vec3, distant: Option<Task<Option<Mesh>>>, seen: Option<Entity>, asked: bool }
/// Ground seen from afar.
#[derive(Component)]
struct Distant(Entity);

fn has<T: 'static>(o: &DynamicEntity) -> bool { o.components.iter().any(|c| c.get_represented_type_info().is_some_and(|i| i.type_id() == TypeId::of::<T>())) }
pub(crate) fn part<T: Reflect + FromReflect>(o: &DynamicEntity) -> Option<T> { o.components.iter().find(|c| c.get_represented_type_info().is_some_and(|i| i.type_id() == TypeId::of::<T>())).and_then(|c| T::from_reflect(&**c)) }

fn read(registry: &AppTypeRegistry, server: &AssetServer, path: &PathBuf, snapshot: Option<Snapshot>) -> Result<Parts, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let mut objects: Vec<DynamicEntity> = level::read_text(registry, server, &text).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    // The ground does not change while the game runs, all else does.
    if let Some(s) = &snapshot { objects.retain(has::<Terrain>); objects.extend(level::read_text(registry, server, &s.objects)?); }
    objects.retain(|o| !(has::<PlayerStart>(o) || has::<Sun>(o) || has::<Region>(o) || has::<crate::weather::Weather>(o) || has::<crate::sound::Music>(o)));
    objects.sort_by_key(|o| !has::<Terrain>(o));
    Ok(Parts { objects: objects.into_iter().map(|o| { let f = part::<Terrain>(&o).map(|t| Field::ready(&t, has::<Look>(&o), server)); (o, f) }).collect(), snapshot })
}

/// The size of the ground of a level, if it has any.
pub fn measure(world: &World, level: &str) -> Option<Vec2> {
    let text = std::fs::read_to_string(file(world, level)?).ok()?;
    level::read_text(world.resource::<AppTypeRegistry>(), world.resource::<AssetServer>(), &text).ok()?.iter().find_map(part::<Terrain>).map(|t| Vec2::splat(t.size))
}

fn pieces(world: &mut World, of: Entity) -> Vec<(u32, Entity)> { world.query::<(Entity, &Piece)>().iter(world).filter(|p| p.1.of == of).map(|(e, p)| (p.id, e)).collect() }

/// Take a region out of the world, and remember how it was.
fn leave(world: &mut World, e: Entity, remember: bool) {
    let mut list = pieces(world, e);
    // What the player rides or carries comes along.
    let mut held: Vec<Entity> = world.query::<&Player>().iter(world).filter_map(|p| p.held).collect();
    held.extend(world.query::<(Entity, &crate::vehicle::Drive)>().iter(world).filter(|d| d.1.rider.is_some()).map(|d| d.0));
    if remember { list.retain(|(_, p)| !held.contains(p) || { world.entity_mut(*p).remove::<Piece>(); false }); }
    if remember && let (Some(r), Some(s)) = (world.get::<Region>(e).cloned(), world.get::<Status>(e)) && matches!(s.state, Stage::Here) {
        let at = s.at;
        let mut keep: Vec<(u32, Entity)> = list.iter().copied().filter(|(_, p)| !world.entity(*p).contains::<Terrain>() && !world.entity(*p).contains::<Fallen>()).collect();
        keep.sort();
        let text = level::numbered_to_text(world, &keep, at);
        let (key, snapshot) = (key(world, &r, at), Snapshot::take(world, text, &keep));
        world.resource_mut::<Left>().all.insert(key, snapshot);
    }
    for (_, p) in list { if let Ok(p) = world.get_entity_mut(p) { p.despawn(); } }
    if let Some(mut s) = world.get_mut::<Status>(e) { s.state = Stage::Away; }
}
/// The same for all of them, for saved games and before another level. They come back by themselves.
pub(crate) fn leave_all(world: &mut World, remember: bool) {
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Status>>().iter(world).collect();
    for e in all { leave(world, e, remember); }
}
/// How things are now in the regions that are there, without taking them away.
pub(crate) fn note_all(world: &mut World) {
    let all: Vec<(Entity, Region, Vec3)> = world.query::<(Entity, &Region, &Status)>().iter(world).filter(|r| matches!(r.2.state, Stage::Here)).map(|(e, r, s)| (e, r.clone(), s.at)).collect();
    for (e, r, at) in all {
        let mut keep = pieces(world, e);
        keep.retain(|(_, p)| !world.entity(*p).contains::<Terrain>() && !world.entity(*p).contains::<Fallen>());
        keep.sort();
        let text = level::numbered_to_text(world, &keep, at);
        let (key, snapshot) = (key(world, &r, at), Snapshot::take(world, text, &keep));
        world.resource_mut::<Left>().all.insert(key, snapshot);
    }
}

/// How long putting things into the world may take in one picture.
const SLICE: Duration = Duration::from_millis(3);

fn stream(world: &mut World, looks: &mut SystemState<(Query<&GlobalTransform, With<EngineCamera>>, Query<&Transform, With<Player>>)>) {
    let mut lost: Vec<Entity> = world.query::<(Entity, &Piece)>().iter(world).filter(|p| world.get::<Region>(p.1.of).is_none()).map(|p| p.0).collect();
    lost.extend(world.query::<(Entity, &Distant)>().iter(world).filter(|d| world.get::<Region>(d.1.0).is_none()).map(|d| d.0));
    for e in lost { if let Ok(e) = world.get_entity_mut(e) { e.despawn(); } }
    let all: Vec<(Entity, Region, Vec3)> = world.query::<(Entity, &Region, &Transform)>().iter(world).map(|(e, r, t)| (e, r.clone(), t.translation)).collect();
    if all.is_empty() { world.remove_resource::<stillwood::bake::Beyond>(); return; }
    world.init_resource::<stillwood::bake::Beyond>();
    let playing = *world.resource::<State<Mode>>().get() == Mode::Play;
    let viewer = { let Ok((cameras, players)) = looks.get(world) else { return }; players.iter().next().map(|t| t.translation).filter(|_| playing).or(cameras.iter().next().map(|t| t.translation())) };
    let me = here(world);
    for (e, r, at) in all {
        let fresh = world.get::<Status>(e).is_none_or(|s| s.level != r.level);
        if fresh {
            if let Some(s) = world.get::<Status>(e) { let seen = s.seen; leave(world, e, false); if let Some(d) = seen && let Ok(d) = world.get_entity_mut(d) { d.despawn(); } }
            world.entity_mut(e).insert(Status { state: Stage::Away, level: r.level.clone(), at, distant: None, seen: None, asked: false });
        }
        // Moved in the editor.
        let by = at - world.get::<Status>(e).unwrap().at;
        if by != Vec3::ZERO {
            world.get_mut::<Status>(e).unwrap().at = at;
            let seen = world.get::<Status>(e).unwrap().seen;
            for p in pieces(world, e).into_iter().map(|p| p.1).chain(seen) { if let Some(mut t) = world.get_mut::<Transform>(p) { t.translation += by; } }
        }
        // A level inside of itself would never end.
        if r.level.is_empty() || r.level == me { continue; }
        let Some(path) = file(world, &r.level) else { return };
        let (registry, server) = (world.resource::<AppTypeRegistry>().clone(), world.resource::<AssetServer>().clone());
        let far = viewer.map_or(0.0, |v| r.distance(at, v));
        // Someone who stands there already must not fall.
        let now = far < 1.0 && playing;

        if r.far && !world.get::<Status>(e).unwrap().asked {
            let (path, registry, server) = (path.clone(), registry.clone(), server.clone());
            let task = AsyncComputeTaskPool::get().spawn(async move {
                let ground = level::read_text(&registry, &server, &std::fs::read_to_string(path).ok()?).ok()?.iter().find_map(|o| Some((part::<Terrain>(o)?, part::<Transform>(o).unwrap_or_default())))?;
                Some(Field::read(&Terrain { cells: 40, ..ground.0 }).mesh().translated_by(ground.1.translation))
            });
            let mut s = world.get_mut::<Status>(e).unwrap();
            (s.asked, s.distant) = (true, Some(task));
        }
        if let Some(mut task) = world.get_mut::<Status>(e).unwrap().distant.take() {
            match block_on(poll_once(&mut task)) {
                None => world.get_mut::<Status>(e).unwrap().distant = Some(task),
                Some(Some(mesh)) if world.contains_resource::<Assets<Mesh>>() && world.contains_resource::<Assets<StandardMaterial>>() => {
                    let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
                    let paint = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.3, ..default() });
                    let seen = world.spawn((Distant(e), Unsaved, Mesh3d(mesh), MeshMaterial3d(paint), Transform::from_translation(at), bevy::light::NotShadowCaster)).id();
                    world.get_mut::<Status>(e).unwrap().seen = Some(seen);
                }
                _ => {}
            }
        }

        let state = std::mem::replace(&mut world.get_mut::<Status>(e).unwrap().state, Stage::Away);
        let state = match state {
            Stage::Away if far < r.near.max(1.0) => {
                let snapshot = if playing { let k = key(world, &r, at); world.resource::<Left>().all.get(&k).cloned() } else { None };
                let job = async move { read(&registry, &server, &path, snapshot) };
                if now { came(world, block_on(job)) } else { Stage::Reading(AsyncComputeTaskPool::get().spawn(job)) }
            }
            Stage::Reading(task) if now => { let r = block_on(task); came(world, r) }
            Stage::Reading(mut task) => match block_on(poll_once(&mut task)) { Some(r) => came(world, r), None => Stage::Reading(task) },
            Stage::Here if far > r.near.max(1.0) + 15.0 => { world.get_mut::<Status>(e).unwrap().state = Stage::Here; leave(world, e, playing); Stage::Away }
            s => s,
        };
        let state = if let Stage::Coming(mut parts) = state {
            let start = Instant::now();
            while let Some((object, field)) = parts.objects.pop_front() {
                let ground = field.is_some();
                let id = object.entity.index_u32();
                if let Some(new) = level::put(world, &object, at, Quat::IDENTITY) {
                    world.entity_mut(new).insert((Piece { of: e, id }, Unsaved));
                    if let Some(f) = field { world.entity_mut(new).insert(Prepared(f)); }
                    if let Some(s) = &parts.snapshot { s.give(world, id, new); }
                }
                // What stands on the ground looks for it, so it goes first.
                let more = parts.objects.front().is_some_and(|o| o.1.is_some());
                if ground && !more && !now || playing && !now && start.elapsed() > SLICE { break; }
            }
            if parts.objects.is_empty() { Stage::Here } else { Stage::Coming(parts) }
        } else { state };
        let hide = matches!(state, Stage::Here | Stage::Coming(_)) || !r.far;
        let mut s = world.get_mut::<Status>(e).unwrap();
        s.state = state;
        if let Some(seen) = s.seen && let Some(mut v) = world.get_mut::<Visibility>(seen) { v.set_if_neq(if hide { Visibility::Hidden } else { Visibility::Inherited }); }
    }
}
fn came(world: &mut World, result: Result<Parts, String>) -> Stage {
    match result {
        Ok(parts) => Stage::Coming(parts),
        // Said once; it is tried again when another level is named
        Err(text) => { error!("{text}"); if let Some(mut l) = world.get_resource_mut::<Level>() { l.note = Some(text); } Stage::Lost }
    }
}

// ---------------------------------------------------------------- making parts

/// Bend the edges of a ground so that they meet those around it.
fn meet(field: &mut Field, at: Vec3, others: &[(Field, Vec3)]) {
    const WIDE: f32 = 30.0;
    let half = field.size() * 0.5;
    let beside = |p: Vec3| others.iter().find(|(f, o)| (p - *o).xz().abs().max_element() <= f.size() * 0.5 + 0.01).map(|(f, o)| (o.y + f.height(p.x - o.x, p.z - o.z) - at.y, Vec4::from(f.paint_at((p - *o).xz()))));
    let old = field.clone();
    for i in 0..field.heights.len() {
        let p = field.place(i);
        let (mut sum, mut colors, mut weights, mut most) = (0.0f32, Vec4::ZERO, 0.0f32, 0.0f32);
        for edge in [Vec2::new(-half, p.y), Vec2::new(half, p.y), Vec2::new(p.x, -half), Vec2::new(p.x, half)] {
            let far = edge.distance(p);
            if far > WIDE { continue; }
            let Some((h, paint)) = beside(at + Vec3::new(edge.x, 0.0, edge.y)) else { continue };
            let w = 1.0 / (far * far + 1e-4);
            let near = 1.0 - far / WIDE;
            colors += paint * w;
            (sum, weights, most) = (sum + w * (h - old.height(edge.x, edge.y)), weights + w, most.max(near * near * (3.0 - 2.0 * near)));
        }
        if weights == 0.0 { continue; }
        field.heights[i] += sum / weights * most;
        field.paint[i] = Vec4::from(field.paint[i].map(f32::from)).lerp(colors / weights, most).to_array().map(|v| v.round() as u8);
    }
    field.limit();
}

/// All ground there is now, but not that of this region.
fn grounds(world: &mut World, but: Entity) -> Vec<(Field, Vec3)> {
    world.query_filtered::<(&Field, &Transform, Option<&Piece>), InWorld>().iter(world).filter(|g| g.2.is_none_or(|p| p.of != but)).map(|(f, t, _)| (f.clone(), t.translation)).collect()
}

/// Make a new level with ground that goes on from this one toward `side`, such as (1, 0) for +X, and let this region show it.
pub fn make_beside(world: &mut World, e: Entity, side: IVec2) -> Result<String, String> {
    let (terrain, at, look) = world.query_filtered::<(&Terrain, &Transform, Option<&Look>), Without<Unsaved>>().iter(world).next().map(|(t, p, l)| (t.clone(), p.translation, l.cloned())).ok_or("this level has no ground to go on from")?;
    let size = terrain.size.clamp(2.0, 256.0);
    let step = Vec3::new(side.x as f32, 0.0, side.y as f32) * size;
    let taken: Vec<Vec3> = world.query::<(Entity, &Region, &Transform)>().iter(world).filter(|r| r.0 != e && !r.1.level.is_empty()).map(|r| r.2.translation).collect();
    let place = (1..100).map(|i| at + step * i as f32).find(|p| !taken.iter().any(|t| (*t - *p).xz().length() < size * 0.5)).ok_or("there is no room left on that side")?;
    let stem = here(world);
    let name = (2..).map(|i| format!("{stem} {i}")).find(|n| file(world, n).is_some_and(|f| !f.exists())).unwrap();
    let path = file(world, &name).ok_or("there is no folder for levels")?;
    let mut new = Terrain { heights: String::new(), paint: String::new(), plan: crate::landscape::Landscape { seed: terrain.plan.seed.wrapping_add(name.len() as u32 * 31 + (place.x + place.z * 3.0) as i32 as u32), border: 0.0, clearing: 0.0, coast: false, ..terrain.plan.clone() }, ..terrain };
    let mut field = Field::read(&new);
    field.generate(&new.plan);
    let around = grounds(world, e);
    meet(&mut field, place, &around);
    field.write(&mut new);
    let middle = field.height(0.0, 0.0);
    let mut o = world.spawn((Placed::default(), Name::new("Ground"), Transform::default(), new));
    if let Some(l) = look { o.insert(l); }
    let o = o.id();
    // Its own sun, weather and player, so that it can be worked on and tried alone. As a part of the world it goes without them.
    let mut all = vec![o];
    all.extend(world.query_filtered::<Entity, (Or<(With<Sun>, With<crate::weather::Weather>)>, Without<Unsaved>)>().iter(world));
    let start = world.query_filtered::<(Entity, &Transform), (With<PlayerStart>, Without<Unsaved>)>().iter(world).next().map(|(e, t)| (e, *t));
    if let Some((p, t)) = start { all.push(p); *world.get_mut::<Transform>(p).unwrap().bypass_change_detection() = Transform { translation: Vec3::Y * middle, ..t }; }
    let text = level::some_to_text(world, &all, Vec3::ZERO);
    if let Some((p, t)) = start { *world.get_mut::<Transform>(p).unwrap().bypass_change_detection() = t; }
    world.despawn(o);
    std::fs::write(&path, text).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    let old = world.get::<Region>(e).cloned().unwrap_or_default();
    world.entity_mut(e).insert((Region { level: name.clone(), size: Vec2::splat(size), ..old }, Transform::from_translation(place), Name::new(format!("Part {name}"))));
    Ok(name)
}

/// Bend the edges of a region's ground again, after this or another ground was changed. It is written to its file.
pub fn fit(world: &mut World, e: Entity) -> Result<(), String> {
    let (r, at) = world.query::<(&Region, &Transform)>().get(world, e).map(|(r, t)| (r.clone(), t.translation)).map_err(|_| "this is no part of the world")?;
    let path = file(world, &r.level).ok_or("there is no folder for levels")?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let objects = level::read_text(world.resource::<AppTypeRegistry>(), world.resource::<AssetServer>(), &text)?;
    let (mut terrain, place) = objects.iter().find_map(|o| Some((part::<Terrain>(o)?, part::<Transform>(o).unwrap_or_default().translation))).ok_or("that level has no ground")?;
    let old = format!("heights: \"{}\"", terrain.heights);
    if text.matches(&old).count() != 1 { return Err("the ground in that level could not be found; open it and save it once".into()); }
    let mut field = Field::read(&terrain);
    let around = grounds(world, e);
    if around.is_empty() { return Err("there is no ground beside it".into()); }
    meet(&mut field, at + place, &around);
    field.write(&mut terrain);
    let half = path.with_extension("tmp");
    std::fs::write(&half, text.replacen(&old, &format!("heights: \"{}\"", terrain.heights), 1)).and_then(|_| std::fs::rename(&half, &path)).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    again(world, e);
    Ok(())
}
/// Read the region once more.
pub fn again(world: &mut World, e: Entity) {
    let seen = world.get::<Status>(e).and_then(|s| s.seen);
    leave(world, e, false);
    if let Some(d) = seen && let Ok(d) = world.get_entity_mut(d) { d.despawn(); }
    world.entity_mut(e).remove::<Status>();
}

fn marks(mut gizmos: Gizmos, all: Query<(&Region, &GlobalTransform)>) {
    for (r, t) in &all { gizmos.rect(Isometry3d::new(t.translation() + Vec3::Y * 0.3, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)), r.size, Color::srgb(0.95, 0.6, 1.0)); }
}
/// After playing, everything is as in the files again.
fn reset(world: &mut World) { leave_all(world, false); *world.resource_mut::<Left>() = Left::default(); }

pub(crate) struct RegionPlugin;
impl Plugin for RegionPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Region>().init_resource::<Left>().add_systems(Update, stream.before(KitSystems::Prepare)).add_systems(OnExit(Mode::Play), reset);
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grounds_meet_at_their_edges() {
        let make = |seed: u32| { let t = Terrain { size: 64.0, cells: 64, ..default() }; let mut f = Field::read(&t); f.generate(&crate::landscape::Landscape { seed, ..default() }); f };
        let (a, b, mut c) = (make(1), make(2), make(3));
        let far = c.height(20.0, 20.0);
        let others = [(a, Vec3::new(-64.0, 1.0, 0.0)), (b, Vec3::new(0.0, 0.0, -64.0))];
        meet(&mut c, Vec3::ZERO, &others);
        for i in 0..=64 {
            let v = i as f32 - 32.0;
            if i > 0 { assert!((c.height(-32.0, v) - 1.0 - others[0].0.height(32.0, v)).abs() < 0.05, "{v}"); }
            if i > 1 { assert!((c.height(v, -32.0) - others[1].0.height(v, 32.0)).abs() < 0.05, "{v}"); }
        }
        // Far from those edges nothing changed.
        assert_eq!(c.height(20.0, 20.0), far);
    }
    #[test]
    fn distances_count_from_the_edge() {
        let r = Region { size: Vec2::new(10.0, 20.0), ..default() };
        assert_eq!((r.distance(Vec3::X * 100.0, Vec3::new(97.0, 50.0, 9.0)), r.distance(Vec3::ZERO, Vec3::new(8.0, 0.0, 14.0))), (0.0, 5.0));
    }
}
