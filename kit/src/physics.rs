//! Solid things. `Body` makes an object block the way, fall or push. Bodies exist only while the game runs, so the
//! editor can move objects freely. The simulation is done by Avian.
use crate::{KitSystems, block::Block, build::Openings, flat::{FlatView, Picture}};
use avian3d::prelude::*;
use bevy::{
    camera::{primitives::Aabb, visibility::RenderLayers},
    mesh::VertexAttributeValues, platform::collections::HashMap, prelude::*,
};
use stillwood::prelude::*;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[reflect(Default)]
pub enum Motion {
    /// Stands still: walls, rocks, furniture.
    #[default]
    Fixed,
    /// Falls, rolls and can be pushed.
    Loose,
    /// Moved by a `Mover` or by code, and pushes others out of the way.
    Driven,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub enum Form {
    /// The exact shape for things that stand still, a tight wrapping for loose ones.
    #[default]
    Auto,
    /// A box around the whole model.
    Bounds,
    /// A tight wrapping without hollows.
    Hull,
    /// Every triangle. For large, hollow things that stand still, such as houses.
    Exact,
    Box { size: Vec3 },
    Ball { radius: f32 },
    /// Standing on the object's place, as trees and pillars do.
    Pillar { radius: f32, height: f32 },
}

/// Makes an object solid.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Body {
    pub motion: Motion,
    pub form: Form,
    /// Kilograms per cubic metre. Water has 1000, dry wood 500, a cardboard box 60.
    pub density: f32,
    pub friction: f32,
    /// 0 stays down, 1 bounces back to where it fell from.
    pub bounce: f32,
}
impl Default for Body {
    fn default() -> Self { Self { motion: Motion::Fixed, form: Form::Auto, density: 300.0, friction: 0.6, bounce: 0.05 } }
}
impl Body {
    pub fn loose() -> Self { Self { motion: Motion::Loose, ..default() } }
    pub fn driven() -> Self { Self { motion: Motion::Driven, ..default() } }
}

/// Models that always block the way, with the shape they do it with, at scale 1. For things placed by the hundred, such as trees.
#[derive(Resource, Default)]
pub struct Solids(pub HashMap<String, Collider>);

/// This object has been looked at, and has its body if it needs one.
#[derive(Component)]
pub(crate) struct Embodied;

/// The ground, from `BakeScene`.
#[derive(Component)]
pub struct Ground;

#[derive(Resource, Default)]
pub(crate) struct Cache(HashMap<String, Collider>);

/// The parts of a model, below its object.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Parts<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    parts: Query<'w, 's, (&'static Transform, Option<&'static Mesh3d>, Option<&'static Aabb>, Option<&'static RenderLayers>, Option<&'static DetailRange>)>,
    meshes: Res<'w, Assets<Mesh>>,
}
#[derive(Default)]
struct Solid { points: Vec<Vec3>, triangles: Vec<[u32; 3]>, boxes: bool }

impl Parts<'_, '_> {
    /// Everything visible at the closest detail level, seen from the object. None while it is still loading.
    fn collect(&self, root: Entity) -> Option<Solid> {
        let mut out = Solid::default();
        let mut list = vec![(root, Mat4::IDENTITY)];
        while let Some((e, place)) = list.pop() {
            if let Ok(children) = self.children.get(e) {
                list.extend(children.iter().filter_map(|c| Some((c, place * self.parts.get(c).ok()?.0.to_matrix()))));
            }
            let Ok((_, Some(mesh), bounds, layers, range)) = self.parts.get(e) else { continue };
            if range.is_some_and(|r| r.near > 0.0) || layers.is_some_and(|l| !l.intersects(&RenderLayers::default())) { continue; }
            let first = out.points.len() as u32;
            let loaded = self.meshes.get(&mesh.0);
            if let Some(VertexAttributeValues::Float32x3(p)) = loaded.and_then(|m| m.try_attribute_option(Mesh::ATTRIBUTE_POSITION).ok().flatten()) {
                out.points.extend(p.iter().map(|p| place.transform_point3((*p).into())));
                let index: Vec<u32> = match loaded.and_then(|m| m.try_indices_option().ok().flatten()) { Some(i) => i.iter().map(|i| i as u32).collect(), None => (0..p.len() as u32).collect() };
                out.triangles.extend(index.chunks_exact(3).map(|t| [first + t[0], first + t[1], first + t[2]]));
            } else if let Some(b) = bounds {
                // The mesh lives only on the graphics card.
                out.boxes = true;
                out.points.extend((0..8).map(|i| {
                    let corner = Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32) * 2.0 - 1.0;
                    place.transform_point3(Vec3::from(b.center) + Vec3::from(b.half_extents) * corner)
                }));
            } else { return None; }
        }
        (!out.points.is_empty()).then_some(out)
    }
}

fn boxed(points: &[Vec3]) -> Collider {
    let (low, high) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
    let size = (high - low).max(Vec3::splat(0.01));
    Collider::compound(vec![((low + high) * 0.5, Quat::IDENTITY, Collider::cuboid(size.x, size.y, size.z))])
}
pub(crate) fn pillar(radius: f32, height: f32) -> Collider {
    Collider::compound(vec![(Vec3::Y * height * 0.5, Quat::IDENTITY, Collider::cylinder(radius.max(0.01), height.max(0.01)))])
}

impl Solid {
    fn collider(self, exact: bool) -> Collider {
        if !self.boxes {
            let made = if exact { Collider::try_trimesh(self.points.clone(), self.triangles).ok() } else { Collider::convex_hull(&self.points) };
            if let Some(made) = made { return made; }
        }
        boxed(&self.points)
    }
}

type NoBody = (Without<Embodied>, Or<(With<Body>, With<Placed>, With<Block>)>, Without<crate::walker::Walker>, Without<crate::flat::walk::Walk2d>,
    // Pieces that a game builds itself have their own way of being solid.
    Or<(With<Body>, Without<stillwood::native::Native>)>);

pub(crate) fn give_bodies(
    mut commands: Commands,
    changed: Query<Entity, (With<Embodied>, Or<(Changed<Body>, Changed<Placed>, Changed<Block>, Changed<Picture>, Changed<Openings>)>)>, views: Query<&FlatView>,
    (all, mut removed): (Query<Entity, (With<Embodied>, Without<Body>)>, RemovedComponents<Body>),
    new: Query<(Entity, Option<&Body>, Option<&Placed>, Option<&Block>, Option<&Picture>, Option<&Openings>), NoBody>,
    (solids, mut cache, parts): (Res<Solids>, ResMut<Cache>, Parts),
) {
    let again: Vec<Entity> = changed.iter().chain(removed.read()).chain(all.iter().filter(|_| solids.is_changed())).collect();
    for e in again { strip(&mut commands, e); }
    for (e, body, placed, block, picture, openings) in &new {
        let model = placed.map_or("", |p| &p.model);
        let solid = solids.0.get(model).filter(|_| !model.is_empty());
        let Some(body) = body.cloned().or_else(|| solid.map(|_| Body::default())) else { commands.entity(e).try_insert(Embodied); continue };
        let exact = match body.form { Form::Auto => body.motion != Motion::Loose, Form::Exact => true, _ => false };
        let collider = match &body.form {
            Form::Box { size } => Some(Collider::cuboid(size.x.max(0.01), size.y.max(0.01), size.z.max(0.01))),
            Form::Ball { radius } => Some(Collider::sphere(radius.max(0.01))),
            Form::Pillar { radius, height } => Some(pillar(*radius, *height)),
            Form::Auto | Form::Bounds if let Some(p) = picture => Some(if p.round && p.file.is_empty() { Collider::sphere(p.size.x.max(0.01) * 0.5) } else { Collider::cuboid(p.size.x.max(0.01), p.size.y.max(0.01), 1.0) }),
            Form::Auto if solid.is_some() => solid.cloned(),
            Form::Auto if let (Some(b), Some(o)) = (block, openings) && b.shape == crate::block::Shape::Box => Some(Collider::compound(o.boxes(b.size).into_iter().map(|(at, s)| (at, Quat::IDENTITY, Collider::cuboid(s.x.max(0.01), s.y.max(0.01), s.z.max(0.01)))).collect::<Vec<_>>())),
            Form::Auto if let Some(b) = block && matches!(b.shape, crate::block::Shape::Box) => Some(Collider::cuboid(b.size.x.max(0.01), b.size.y.max(0.01), b.size.z.max(0.01))),
            Form::Auto if let Some(b) = block && b.shape == crate::block::Shape::Ball && b.size == Vec3::splat(b.size.x) => Some(Collider::sphere(b.size.x.max(0.01) * 0.5)),
            form => {
                let key = format!("{model}|{block:?}|{exact}|{}", *form == Form::Bounds);
                if let Some(c) = cache.0.get(&key).filter(|_| !model.is_empty() || block.is_some()) { Some(c.clone()) } else {
                    match parts.collect(e) {
                        Some(s) => {
                            let c = if *form == Form::Bounds { boxed(&s.points) } else { s.collider(exact) };
                            if cache.0.len() > 1000 { cache.0.clear(); }
                            cache.0.insert(key, c.clone());
                            Some(c)
                        }
                        // Still loading, so look again next time.
                        None if !model.is_empty() || block.is_some() => continue,
                        None => None,
                    }
                }
            }
        };
        let mut e = commands.entity(e);
        e.try_insert((Embodied, match body.motion { Motion::Fixed => RigidBody::Static, Motion::Loose => RigidBody::Dynamic, Motion::Driven => RigidBody::Kinematic },
            Friction::new(body.friction), Restitution::new(body.bounce), ColliderDensity(body.density.max(0.1))));
        if body.motion != Motion::Fixed { e.try_insert(TransformInterpolation); }
        if let Some(c) = collider { e.try_insert(c); }
        // In a flat level nothing leaves the plane, and seen from above things come to rest by themselves.
        if let Some(v) = views.iter().next() && body.motion == Motion::Loose {
            e.try_insert(LockedAxes::new().lock_translation_z().lock_rotation_x().lock_rotation_y());
            if v.gravity == 0.0 { e.try_insert((LinearDamping(5.0), AngularDamping(5.0))); }
        }
    }
}

/// Take the body off again. It is made anew if the game still runs.
pub(crate) fn strip(commands: &mut Commands, e: Entity) {
    commands.queue(move |world: &mut World| {
        let Ok(mut e) = world.get_entity_mut(e) else { return };
        // What goes away with the body includes the object's place, which has to stay.
        let (place, seen) = (e.get::<Transform>().copied(), e.get::<Visibility>().copied());
        e.remove::<(Embodied, LockedAxes, LinearDamping, AngularDamping)>();
        e.remove_with_requires::<(RigidBody, Collider, TransformInterpolation, CustomPositionIntegration)>();
        if let Some(place) = place { e.insert(place); }
        if let Some(seen) = seen { e.insert(seen); }
    });
}

fn strip_all(mut commands: Commands, bodies: Query<Entity, With<Embodied>>) { for e in &bodies { strip(&mut commands, e); } }

/// A ray that runs exactly along the line between two squares of a height grid hits neither. Things stand on round
/// numbers often, so the grids do not.
pub(crate) const OFF_THE_LINES: Vec3 = Vec3::new(0.00137, 0.0, 0.00091);

/// Without the flag, walkers hop a little at every line between two squares.
pub(crate) fn height_grid(heights: Vec<Vec<f32>>, size: Vec3) -> Collider {
    use avian3d::parry::{shape::{HeightFieldFlags, SharedShape}, utils::Array2};
    let (rows, columns) = (heights.len(), heights[0].len());
    SharedShape::heightfield_with_flags(Array2::new(rows, columns, heights.into_iter().flatten().collect()), size, HeightFieldFlags::FIX_INTERNAL_EDGES).into()
}

/// The ground as a grid of heights, half a metre apart.
fn make_ground(mut commands: Commands, scene: Option<Res<BakeScene>>, old: Query<Entity, With<Ground>>) {
    let Some(scene) = scene.filter(|s| s.is_changed()) else { return };
    old.iter().for_each(|e| commands.entity(e).despawn());
    let count = (scene.size.xz() * 2.0).ceil().clamp(Vec2::splat(2.0), Vec2::splat(1024.0)).as_uvec2();
    let step = scene.size.xz() / count.as_vec2();
    let heights = (0..=count.x).map(|x| (0..=count.y).map(|z| (scene.ground)(scene.corner.x + x as f32 * step.x, scene.corner.z + z as f32 * step.y)).collect()).collect();
    let middle = scene.corner.xz() + scene.size.xz() * 0.5;
    commands.spawn((Ground, Name::new("Ground"), RigidBody::Static, height_grid(heights, Vec3::new(scene.size.x, 1.0, scene.size.z)), Friction::new(0.8), Transform::from_translation(Vec3::new(middle.x, 0.0, middle.y) + OFF_THE_LINES)));
}

pub(crate) struct BodiesPlugin { pub ground: bool }
impl Plugin for BodiesPlugin {
    fn build(&self, app: &mut App) {
        // A game may simulate already.
        if !app.is_plugin_added::<PhysicsSchedulePlugin>() { app.add_plugins(PhysicsPlugins::default()); }
        app.game_component::<Body>().init_resource::<Solids>().init_resource::<Cache>()
            .add_systems(Update, give_bodies.in_set(KitSystems::Prepare))
            .add_systems(OnExit(Mode::Play), strip_all);
        if self.ground { app.add_systems(Update, make_ground.before(KitSystems::Prepare)); }
    }
}
