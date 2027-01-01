//! Water to swim in: a lake, a pond, a pool or the sea. Loose things float or sink in it, those who walk in swim, and
//! boats ride on it. Rivers do the same, see `paths`.
use crate::{KitSystems, effects::{self, Effect}, mesh::Builder, paths::{Along, Kind, Line}, walker::{Gait, Walker}};
use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, platform::collections::HashSet, prelude::*};
use std::f32::consts::TAU;
use stillwood::prelude::*;

/// A level surface of water. The object's place is in the middle of the surface.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Lake {
    pub size: Vec2,
    /// How far down there is water. The ground may be higher.
    pub depth: f32,
    pub round: bool,
    /// Metres per second that it carries things along, toward the object's -Z.
    pub current: f32,
    pub color: Color,
}
impl Default for Lake { fn default() -> Self { Self { size: Vec2::splat(20.0), depth: 8.0, round: true, current: 0.0, color: Color::srgba(0.07, 0.2, 0.24, 0.82) } } }

/// How fast rivers carry things along.
const RIVER: f32 = 0.9;

/// All water of the level: `waters.at(place)`.
#[derive(SystemParam)]
pub struct Waters<'w, 's> { lakes: Query<'w, 's, (&'static Lake, &'static GlobalTransform)>, rivers: Query<'w, 's, (&'static Along, &'static Line)> }
impl Waters<'_, '_> {
    /// The height of the surface above or below this place, and the current. None where there is no water.
    pub fn at(&self, p: Vec3) -> Option<(f32, Vec3)> {
        for (l, t) in &self.lakes {
            let q = t.affine().inverse().transform_point3(p);
            let (x, z) = (q.x / (l.size.x * 0.5).max(0.01), q.z / (l.size.y * 0.5).max(0.01));
            let top = t.translation().y;
            if (if l.round { x * x + z * z < 1.0 } else { x.abs() < 1.0 && z.abs() < 1.0 }) && p.y > top - l.depth && p.y < top + 6.0 { return Some((top, t.forward() * l.current)); }
        }
        for (a, line) in self.rivers.iter().filter(|r| r.0.kind == Kind::River) {
            let (off, far) = line.near(p, false);
            if off > a.width * 0.5 { continue; }
            let (at, way) = line.at(far);
            if p.y > at.y - 6.0 && p.y < at.y + 6.0 { return Some((at.y + a.height, way.normalize_or_zero() * RIVER)); }
        }
        None
    }
    pub fn is_empty(&self) -> bool { self.lakes.is_empty() && self.rivers.is_empty() }
}

fn build(l: &Lake) -> Builder {
    let mut b = Builder::default();
    // Fine enough for materials that move their corners.
    let rows: Vec<Vec<Vec3>> = if l.round { (0..=10).map(|r| (0..=48).map(|a| { let (s, c) = (a as f32 / 48.0 * TAU).sin_cos(); Vec3::new(s * l.size.x, 0.0, c * l.size.y) * 0.5 * (r as f32 / 10.0) }).collect()).collect() }
        else { let n = (l.size / 2.0).ceil().clamp(Vec2::ONE, Vec2::splat(60.0)).as_uvec2(); (0..=n.y).map(|z| (0..=n.x).map(|x| Vec3::new((x as f32 / n.x as f32 - 0.5) * l.size.x, 0.0, (0.5 - z as f32 / n.y as f32) * l.size.y)).collect()).collect() };
    b.sheet(&rows, |r, c| rows[r][c].xz(), |_, _| l.color, false);
    if b.nor.iter().map(|n| n[1]).sum::<f32>() < 0.0 { for t in b.index.chunks_exact_mut(3) { t.swap(1, 2); } }
    b.nor.fill([0.0, 1.0, 0.0]);
    b
}

fn show(mut commands: Commands, all: Query<(Entity, &Lake, Option<&Mesh3d>), Changed<Lake>>, mut gone: RemovedComponents<Lake>, (mut meshes, mut materials, mut plain): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, Local<Option<Handle<StandardMaterial>>>)) {
    for e in gone.read() { if let Ok(mut e) = commands.get_entity(e) { e.try_remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>, bevy::camera::primitives::Aabb)>(); } }
    for (e, l, old) in &all {
        let material = plain.get_or_insert_with(|| materials.add(StandardMaterial { perceptual_roughness: 0.08, reflectance: 0.35, double_sided: true, cull_mode: None, alpha_mode: AlphaMode::Blend, ..default() })).clone();
        if let Some(old) = old { meshes.remove(&old.0); }
        commands.entity(e).try_insert((Mesh3d(meshes.add(build(l).mesh())), MeshMaterial3d(material), bevy::light::NotShadowCaster)).try_remove::<bevy::camera::primitives::Aabb>();
    }
}

fn splash(commands: &mut Commands, at: Vec3) { commands.queue(move |world: &mut World| effects::play(world, &Effect::splash(), Transform::from_translation(at), None)); }

/// Loose things float by their weight, as Archimedes says.
fn float(
    mut commands: Commands, waters: Waters, time: Res<Time>, gravity: Res<Gravity>, mut wet: Local<HashSet<Entity>>,
    mut bodies: Query<(Entity, &RigidBody, (&Collider, &Position, &Rotation), &ColliderDensity, &mut LinearVelocity, &mut AngularVelocity), Without<Walker>>,
) {
    let dt = time.delta_secs().min(0.05);
    if waters.is_empty() || dt <= 0.0 { return; }
    for (e, kind, (shape, at, turn), density, mut speed, mut spin) in &mut bodies {
        if *kind != RigidBody::Dynamic { continue; }
        // The box that is kept for collisions is larger.
        let area = shape.aabb(at.0, *turn, 0.0);
        let share = waters.at(area.center()).map(|(top, current)| (((top - area.min.y) / (area.max.y - area.min.y).max(0.01)).clamp(0.0, 1.0), current, top)).filter(|s| s.0 > 0.0);
        let Some((share, current, top)) = share else { wet.remove(&e); continue };
        if wet.insert(e) && speed.y < -2.0 { splash(&mut commands, area.center().with_y(top)); }
        // What is lighter than a third of water shoots up no faster than that.
        speed.0 -= gravity.0 * (share * (1000.0 / density.0.max(1.0)).min(8.0) * dt).min(0.5);
        let slow = 1.0 - (-2.2 * share * dt).exp();
        let old = speed.0;
        // It comes to rest sooner than it stops drifting.
        speed.0 += (current - old) * Vec3::new(slow, 1.0 - (-7.0 * share * dt).exp(), slow);
        spin.0 *= 1.0 - slow;
    }
}

fn wade(mut commands: Commands, waters: Waters, walkers: Query<(Entity, &Gait, &Transform)>, mut wet: Local<HashSet<Entity>>) {
    if waters.is_empty() { return; }
    for (e, gait, t) in &walkers {
        let Some((top, _)) = waters.at(t.translation).filter(|w| w.0 > t.translation.y + 0.15) else { wet.remove(&e); continue };
        if wet.insert(e) && gait.velocity.y < -2.0 { splash(&mut commands, t.translation.with_y(top)); }
    }
}

/// Everything looks darker and bluer below the surface.
#[derive(Component)]
struct Under;
fn under(mut commands: Commands, waters: Waters, cameras: Query<&GlobalTransform, With<EngineCamera>>, mut shades: Query<(Entity, &mut BackgroundColor), With<Under>>, lakes: Query<&Lake>) {
    let below = cameras.iter().next().and_then(|c| waters.at(c.translation()).map(|w| w.0 - c.translation().y)).filter(|d| *d > 0.0);
    match (below, shades.iter_mut().next()) {
        (Some(d), shade) => {
            let c = lakes.iter().next().map_or(Color::srgb(0.05, 0.2, 0.25), |l| l.color).to_srgba();
            let new = BackgroundColor(Color::srgba(c.red * 0.9, c.green * 1.1, c.blue * 1.2, (0.45 + d * 0.05).min(0.85)));
            if let Some((_, mut old)) = shade { old.set_if_neq(new); } else { commands.spawn((Under, new, GlobalZIndex(-20), Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() }, Pickable::IGNORE, DespawnOnExit(Mode::Play))); }
        }
        (None, Some((e, _))) => commands.entity(e).despawn(),
        _ => {}
    }
}

fn marks(mut gizmos: Gizmos, all: Query<(&Lake, &GlobalTransform)>) { for (l, t) in &all { gizmos.cube(t.mul_transform(Transform::from_xyz(0.0, -l.depth * 0.5, 0.0).with_scale(Vec3::new(l.size.x, l.depth, l.size.y))), Color::srgba(0.3, 0.7, 0.9, 0.5)); } }

pub(crate) struct LakePlugin { pub game: bool }
impl Plugin for LakePlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Lake>().add_systems(Update, show);
        if self.game { app.add_systems(Update, ((float, wade).in_set(KitSystems::React), under.run_if(in_state(Mode::Play)))); }
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}

/// Digs a bed for the water into the ground, with gentle banks. Where the ground is lower than the water, it is raised around it.
pub fn dig(field: &mut crate::terrain::Field, at: Vec3, lake: &Lake, place: &Transform) {
    let half = lake.size * 0.5;
    let bank = (half.min_element() * 0.35).clamp(1.5, 8.0);
    let back = place.to_matrix().inverse();
    for i in 0..field.heights.len() {
        let p = field.place(i);
        let q = back.transform_point3(Vec3::new(p.x + at.x, place.translation.y, p.y + at.z));
        // Metres inside of the edge.
        let inside = if lake.round { (1.0 - Vec2::new(q.x / half.x, q.z / half.y).length()) * half.min_element() } else { (half.x - q.x.abs()).min(half.y - q.z.abs()) };
        if inside < -bank { continue; }
        let top = place.translation.y - at.y;
        let smooth = |x: f32| { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
        if inside > 0.0 {
            // The deepest part leaves a little water below it that is never seen.
            let want = top + 0.12 - smooth(inside / bank) * (lake.depth - 0.5).max(0.3);
            field.heights[i] = want.min(field.heights[i].max(want));
            for (k, v) in field.paint[i].iter_mut().enumerate() { *v = if k == 2 { 230 } else { 0 }; }
        } else {
            let share = smooth(1.0 + inside / bank);
            let rim = top + 0.25;
            field.heights[i] += (rim - field.heights[i]) * share;
        }
    }
    field.limit();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_surface_faces_up() {
        for round in [true, false] {
            let b = build(&Lake { round, ..default() });
            let p = |i: u32| Vec3::from(b.pos[i as usize]);
            let up = b.index.chunks_exact(3).map(|t| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).y).fold((0.0f32, 0.0f32), |a, y| (a.0.min(y), a.1.max(y)));
            assert!(up.0 > -1e-4 && up.1 > 0.0, "round {round}: {up:?}");
            assert!(b.nor.iter().all(|n| n[1] > 0.5), "round {round}: {:?}", b.nor.iter().find(|n| n[1] <= 0.5));
        }
    }
}
