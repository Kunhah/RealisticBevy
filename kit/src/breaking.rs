//! Things that give way: objects that break into pieces, ropes and chains, and hinges.
use crate::{KitSystems, block::Block, logic::{Died, Signal}, mesh::Builder, physics::Embodied, sheet::chance, sound::{Sound, Sounds}};
use avian3d::prelude::*;
use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology, VertexAttributeValues}, platform::collections::HashMap, prelude::*};
use stillwood::prelude::*;

/// Falls into pieces at a signal, at a hard blow, or when its `Health` is gone.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Breakable {
    pub on: String,
    /// The blow it takes, as kilograms times metres per second: a crate of 20 kg that falls 3 m strikes with 150.
    /// 0 is never broken that way.
    pub strength: f32,
    pub pieces: u32,
    /// How fast the pieces fly apart, in metres per second.
    pub burst: f32,
    /// Seconds until the pieces are gone. 0 keeps them.
    pub keep: f32,
    pub sound: String,
    /// Sent when it breaks.
    pub done: String,
}
impl Default for Breakable { fn default() -> Self { Self { on: String::new(), strength: 60.0, pieces: 14, burst: 1.5, keep: 6.0, sound: String::new(), done: String::new() } } }

/// A piece of something broken, and the seconds it still has.
#[derive(Component)]
pub struct Piece(f32, Vec3);

/// Cut a box into smaller ones, each time across its longest side.
fn split(size: Vec3, count: u32, seed: u32) -> Vec<(Vec3, Vec3)> {
    let mut list = vec![(Vec3::ZERO, size)];
    for i in 1..count.clamp(1, 80) {
        let k = (0..list.len()).max_by(|a, b| list[*a].1.element_product().total_cmp(&list[*b].1.element_product())).unwrap();
        let (at, s) = list.swap_remove(k);
        let axis = s.max_position();
        let share = 0.32 + 0.36 * chance(seed, i, 3);
        let (mut a, mut b, mut p, mut q) = (s, s, at, at);
        a[axis] *= share; b[axis] *= 1.0 - share;
        p[axis] -= b[axis] * 0.5; q[axis] += a[axis] * 0.5;
        list.extend([(p, a), (q, b)]);
    }
    list
}

type Shard = (Mesh, Handle<StandardMaterial>, Vec<Vec3>);
/// The triangles of a mesh, each with the nearest of the seeds.
fn shatter(mesh: &Mesh, place: Mat4, seeds: &[Vec3], back: &[Transform]) -> Option<Vec<(usize, Mesh, Vec<Vec3>)>> {
    let VertexAttributeValues::Float32x3(pos) = mesh.try_attribute_option(Mesh::ATTRIBUTE_POSITION).ok()?? else { return None };
    let index: Vec<usize> = match mesh.try_indices_option().ok()? { Some(i) => i.iter().collect(), None => (0..pos.len()).collect() };
    let normals = match mesh.try_attribute_option(Mesh::ATTRIBUTE_NORMAL).ok()? { Some(VertexAttributeValues::Float32x3(n)) => Some(n), _ => None };
    let uvs = match mesh.try_attribute_option(Mesh::ATTRIBUTE_UV_0).ok()? { Some(VertexAttributeValues::Float32x2(n)) => Some(n), _ => None };
    let colors = match mesh.try_attribute_option(Mesh::ATTRIBUTE_COLOR).ok()? { Some(VertexAttributeValues::Float32x4(n)) => Some(n), _ => None };
    let mut parts: HashMap<usize, Vec<usize>> = default();
    for t in index.chunks_exact(3) {
        let m = place.transform_point3((Vec3::from(pos[t[0]]) + Vec3::from(pos[t[1]]) + Vec3::from(pos[t[2]])) / 3.0);
        let k = (0..seeds.len()).min_by(|a, b| seeds[*a].distance_squared(m).total_cmp(&seeds[*b].distance_squared(m)))?;
        parts.entry(k).or_default().extend(t);
    }
    Some(parts.into_iter().map(|(k, list)| {
        let to = back[k].to_matrix().inverse() * place;
        let p: Vec<Vec3> = list.iter().map(|i| to.transform_point3(pos[*i].into())).collect();
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p.iter().map(|p| p.to_array()).collect::<Vec<_>>());
        if let Some(n) = normals { m.insert_attribute(Mesh::ATTRIBUTE_NORMAL, list.iter().map(|i| to.transform_vector3(n[*i].into()).normalize_or(Vec3::Y).to_array()).collect::<Vec<_>>()); }
        if let Some(u) = uvs { m.insert_attribute(Mesh::ATTRIBUTE_UV_0, list.iter().map(|i| u[*i]).collect::<Vec<_>>()); }
        if let Some(c) = colors { m.insert_attribute(Mesh::ATTRIBUTE_COLOR, list.iter().map(|i| c[*i]).collect::<Vec<_>>()); }
        m.insert_indices(Indices::U32((0..list.len() as u32).collect()));
        (k, m, p)
    }).collect())
}

/// Break it now, away from `from` if that is known.
pub fn smash(world: &mut World, e: Entity, from: Option<Vec3>) {
    let Some(b) = world.get::<Breakable>(e).cloned() else { return };
    let place = world.get::<GlobalTransform>(e).map(|t| t.compute_transform()).unwrap_or_default();
    let (speed, spin) = (world.get::<LinearVelocity>(e).map_or(Vec3::ZERO, |v| v.0), world.get::<AngularVelocity>(e).map_or(Vec3::ZERO, |v| v.0));
    let (density, friction) = (world.get::<crate::physics::Body>(e).map_or(300.0, |b| b.density), 0.6);
    let seed = e.index_u32().wrapping_mul(31) ^ place.translation.x.to_bits();
    let flat = world.query_filtered::<(), With<crate::flat::FlatView>>().iter(world).next().is_some();
    let spawn = |world: &mut World, i: usize, at: Transform, collider: Collider| {
        let away = (at.translation - from.unwrap_or(place.translation)).normalize_or(Vec3::Y);
        let r = |k: u32| chance(seed, i as u32, k) * 2.0 - 1.0;
        let mut fly = speed + spin.cross(at.translation - place.translation) + (away + Vec3::new(r(1), r(2) + 0.6, r(3)) * 0.6) * b.burst;
        if flat { fly.z = 0.0; }
        let mut o = world.spawn((Piece(if b.keep > 0.0 { b.keep * (1.0 + 0.4 * r(4)) } else { f32::MAX }, at.scale), DespawnOnExit(Mode::Play), Visibility::default(), at, RigidBody::Dynamic, collider, ColliderDensity(density.max(1.0)), Friction::new(friction),
            LinearVelocity(fly), AngularVelocity(if flat { Vec3::Z * r(5) } else { Vec3::new(r(5), r(6), r(7)) } * b.burst * 2.0), TransformInterpolation));
        if flat { o.insert(LockedAxes::new().lock_translation_z().lock_rotation_x().lock_rotation_y()); }
        o.id()
    };
    let block = world.get::<Block>(e).filter(|b| b.shape == crate::block::Shape::Box && world.get::<crate::build::Openings>(e).is_none()).cloned();
    if let Some(block) = block {
        for (i, (at, size)) in split(block.size * place.scale, b.pieces, seed).into_iter().enumerate() {
            let o = spawn(world, i, Transform::from_translation(place.translation + place.rotation * at).with_rotation(place.rotation), Collider::cuboid(size.x, size.y, size.z));
            let look = (world.get::<crate::timeline::Tint>(e).copied(), world.get::<Look>(e).cloned());
            let mut o = world.entity_mut(o);
            o.insert(Block { size, ..block.clone() });
            if let Some(t) = look.0 { o.insert(t); }
            if let Some(l) = look.1 { o.insert(l); }
        }
    } else if let Some(p) = world.get::<crate::flat::Picture>(e).cloned() {
        // The picture itself is cut, each piece showing its part.
        let n = (b.pieces as f32).sqrt().ceil().clamp(1.0, 8.0) as u32;
        for i in 0..n * n {
            let share = (Vec2::new((i % n) as f32, (i / n) as f32) + 0.5) / n as f32;
            let at = place.translation + place.rotation * ((share - 0.5) * p.size * Vec2::new(1.0, -1.0) * place.scale.xy()).extend(0.0);
            let size = p.size / n as f32 * place.scale.xy();
            let o = spawn(world, i as usize, Transform::from_translation(at).with_rotation(place.rotation), Collider::cuboid(size.x, size.y, 1.0));
            let frame = (p.frame / p.columns.max(1) * n + i / n) * p.columns.max(1) * n + p.frame % p.columns.max(1) * n + i % n;
            world.entity_mut(o).insert(crate::flat::Picture { size, columns: p.columns.max(1) * n, rows: p.rows.max(1) * n, frame, standing: false, ..p.clone() });
        }
    } else {
        // Everything of a model that can be seen up close.
        let (mut parts, mut list) = (Vec::new(), vec![(e, Mat4::IDENTITY)]);
        while let Some((c, at)) = list.pop() {
            for k in world.get::<Children>(c).into_iter().flatten() { if let Some(t) = world.get::<Transform>(*k) { list.push((*k, at * t.to_matrix())); } }
            if world.get::<DetailRange>(c).is_some_and(|r| r.near > 0.0) { continue; }
            if let (Some(m), Some(s)) = (world.get::<Mesh3d>(c), world.get::<MeshMaterial3d<StandardMaterial>>(c)) { parts.push((m.0.clone(), s.0.clone(), at)); }
        }
        let whole = place.to_matrix();
        let points: Vec<Vec3> = parts.iter().filter_map(|(m, _, at)| match world.resource::<Assets<Mesh>>().get(m)?.try_attribute_option(Mesh::ATTRIBUTE_POSITION).ok()?? { VertexAttributeValues::Float32x3(p) => Some(p.iter().step_by((p.len() / 400).max(1)).map(|p| (whole * *at).transform_point3((*p).into())).collect::<Vec<_>>()), _ => None }).flatten().collect();
        if points.is_empty() { warn!("this model cannot be broken: its shape is only known to the graphics card"); return; }
        let seeds: Vec<Vec3> = (0..b.pieces.clamp(2, 60)).map(|i| points[(chance(seed, i, 8) * points.len() as f32) as usize % points.len()]).collect();
        let back: Vec<Transform> = seeds.iter().map(|s| Transform::from_translation(*s).with_rotation(place.rotation)).collect();
        let mut shards: HashMap<usize, Vec<Shard>> = default();
        for (m, s, at) in parts {
            let made = world.resource::<Assets<Mesh>>().get(&m).and_then(|m| shatter(m, whole * at, &seeds, &back));
            for (k, mesh, points) in made.into_iter().flatten() { shards.entry(k).or_default().push((mesh, s.clone(), points)); }
        }
        for (k, list) in shards {
            let all: Vec<Vec3> = list.iter().flat_map(|l| l.2.iter().copied()).collect();
            let collider = Collider::convex_hull(&all).unwrap_or_else(|| Collider::sphere(0.05));
            let o = spawn(world, k, back[k], collider);
            for (mesh, material, _) in list {
                let mesh = world.resource_mut::<Assets<Mesh>>().add(mesh);
                world.spawn((ChildOf(o), Transform::default(), Mesh3d(mesh), MeshMaterial3d(material)));
            }
        }
    }
    if !b.sound.is_empty() { let _ = world.run_system_cached_with(|In((s, at)): In<(Sound, Vec3)>, mut sounds: Sounds| { sounds.play(&s, at, None); }, (Sound { file: b.sound.clone(), ..default() }, place.translation)); }
    if !b.done.is_empty() { world.write_message(Signal { name: b.done.clone(), from: Some(e), by: None }); }
    world.despawn(e);
}

fn strike(mut commands: Commands, all: Query<(Entity, &Breakable, Option<&GlobalTransform>)>, mut blows: ResMut<Blows>, (mut signals, mut died): (MessageReader<Signal>, MessageReader<Died>), time: Res<Time>, mut age: Local<HashMap<Entity, f32>>, bodies: Query<(), With<Embodied>>) {
    let heard: Vec<String> = signals.read().map(|s| s.name.clone()).filter(|s| !s.is_empty()).collect();
    let dead: Vec<Entity> = died.read().map(|d| d.who).collect();
    age.retain(|e, _| all.contains(*e));
    for (e, b, place) in &all {
        let old = age.entry(e).or_insert(0.0);
        *old += time.delta_secs();
        let mut from = None;
        let mut goes = heard.contains(&b.on) || dead.contains(&e);
        // What stands on something at the start sinks in a little, which is no blow.
        if !goes && b.strength > 0.0 && *old > 0.4 && bodies.contains(e) && let Some((_, at)) = blows.0.get(&e).filter(|h| h.0 >= b.strength) {
            goes = true;
            from = place.zip(*at).map(|(t, at)| t.translation() + at * 1.5);
        }
        if goes { commands.queue(move |world: &mut World| smash(world, e, from)); }
    }
    blows.0.clear();
}

/// The hardest blow each breakable thing got since the last frame, and where, from its middle.
#[derive(Resource, Default)]
struct Blows(HashMap<Entity, (f32, Option<Vec3>)>);
/// After every step of the physics: a slow frame has several, and only the first of them may be the blow.
fn feel(all: Query<(Entity, &Breakable), With<Embodied>>, hits: Option<Collisions>, mut blows: ResMut<Blows>) {
    let Some(hits) = hits else { return };
    for (e, _) in all.iter().filter(|b| b.1.strength > 0.0) {
        for pair in hits.collisions_with(e) {
            let hard = pair.max_normal_impulse_magnitude();
            if blows.0.get(&e).is_some_and(|b| b.0 >= hard) { continue; }
            blows.0.insert(e, (hard, pair.manifolds.first().and_then(|m| m.points.first()).map(|p| if pair.collider1 == e { p.anchor1 } else { p.anchor2 })));
        }
    }
}
fn vanish(mut commands: Commands, mut pieces: Query<(Entity, &mut Piece, &mut Transform)>, time: Res<Time>) {
    for (e, mut p, mut t) in &mut pieces {
        if p.0 == f32::MAX { continue; }
        p.0 -= time.delta_secs();
        if p.0 <= 0.0 { commands.entity(e).try_despawn(); } else if p.0 < 0.5 { t.scale = p.1 * (p.0 * 2.0).max(0.02); }
    }
}

// ---------------------------------------------------------------- ropes

/// A rope or chain from this object to another. It holds loose things, and hangs between fixed ones.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Rope {
    /// The name of the other object.
    pub to: String,
    /// Where it is tied to this object, and to the other, from their places.
    pub here: Vec3,
    pub there: Vec3,
    /// Metres. 0 is as long as the way, and a little more.
    pub length: f32,
    pub thick: f32,
    pub color: Color,
    /// Rings instead of a rope.
    pub chain: bool,
    /// Lets go at this signal.
    pub cut: String,
}
impl Default for Rope { fn default() -> Self { Self { to: String::new(), here: Vec3::ZERO, there: Vec3::ZERO, length: 0.0, thick: 0.04, color: Color::srgb(0.5, 0.38, 0.24), chain: false, cut: String::new() } } }

const LINKS: usize = 18;
#[derive(Component)]
pub(crate) struct Tied { other: Entity, long: f32, points: Vec<Vec3>, last: Vec<Vec3>, joint: Vec<Entity>, drawn: Entity, mesh: Handle<Mesh>, cut: bool, look: Rope }

fn tie(
    mut commands: Commands, ropes: Query<(Entity, &Rope, &GlobalTransform, Option<&Tied>)>, names: Query<(Entity, &Name, &GlobalTransform), With<Placed>>, drawn: Query<Entity, With<Strand>>,
    (mode, bodies): (Res<State<Mode>>, Query<Option<&RigidBody>>), (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    let playing = *mode.get() == Mode::Play;
    let mut used: Vec<Entity> = Vec::new();
    for (e, r, place, tied) in &ropes {
        let other = names.iter().find(|n| n.1.as_str() == r.to && n.0 != e);
        if let Some(t) = tied {
            // Made anew when something about it changes, and with every start of the game.
            if t.look == *r && names.contains(t.other) && !(playing && !t.cut && t.joint.is_empty()) { used.push(t.drawn); continue; }
            for j in &t.joint { commands.entity(*j).try_despawn(); }
            commands.entity(e).try_remove::<Tied>();
        }
        let Some((other, _, there)) = other else { continue };
        let (a, b) = (place.transform_point(r.here), there.transform_point(r.there));
        let long = if r.length > 0.0 { r.length } else { a.distance(b) * 1.04 };
        let mesh = meshes.add(Builder::default().mesh());
        let points: Vec<Vec3> = (0..=LINKS).map(|i| hang(a, b, long, i as f32 / LINKS as f32)).collect();
        let strand = commands.spawn((Strand, Mesh3d(mesh.clone()), MeshMaterial3d(materials.add(StandardMaterial { base_color: r.color, perceptual_roughness: if r.chain { 0.4 } else { 0.95 }, metallic: r.chain as u32 as f32 * 0.8, ..default() })), bevy::camera::visibility::NoFrustumCulling)).id();
        used.push(strand);
        let mut joint = Vec::new();
        if playing {
            // Whatever has no body is fixed in the air.
            let mut hold = |x: Entity, at: Vec3, anchor: Vec3, commands: &mut Commands| if bodies.get(x).ok().flatten().is_some() { (x, anchor) } else { let f = commands.spawn((RigidBody::Static, Transform::from_translation(at), DespawnOnExit(Mode::Play))).id(); joint.push(f); (f, Vec3::ZERO) };
            let (x, p) = hold(e, a, r.here, &mut commands);
            let (y, q) = hold(other, b, r.there, &mut commands);
            joint.push(commands.spawn((DistanceJoint::new(x, y).with_local_anchor1(p).with_local_anchor2(q).with_limits(0.0, long), DespawnOnExit(Mode::Play))).id());
        }
        commands.entity(e).try_insert(Tied { other, long, last: points.clone(), points, joint, drawn: strand, mesh, cut: false, look: r.clone() });
    }
    for d in &drawn { if !used.contains(&d) { commands.entity(d).try_despawn(); } }
}
#[derive(Component)]
struct Strand;
/// Hangs down by as much as it is longer than the way.
fn hang(a: Vec3, b: Vec3, long: f32, t: f32) -> Vec3 { let far = a.distance(b); let deep = ((long * long - far * far).max(0.0) * 3.0 / 16.0).sqrt(); a.lerp(b, t) - Vec3::Y * deep * 4.0 * t * (1.0 - t) }

fn swing(
    mut commands: Commands, mut ropes: Query<(Entity, &Rope, &GlobalTransform, &mut Tied)>, places: Query<&GlobalTransform>, mut signals: MessageReader<Signal>, (time, mode): (Res<Time>, Res<State<Mode>>), mut meshes: ResMut<Assets<Mesh>>, moved: Query<(), Changed<GlobalTransform>>,
) {
    let heard: Vec<String> = signals.read().map(|s| s.name.clone()).filter(|s| !s.is_empty()).collect();
    let playing = *mode.get() == Mode::Play;
    let dt = time.delta_secs().min(0.03);
    for (e, r, place, mut t) in &mut ropes {
        if heard.contains(&r.cut) && !t.cut { t.cut = true; for j in t.joint.drain(..) { commands.entity(j).try_despawn(); } }
        let Ok(there) = places.get(t.other) else { continue };
        let (a, b) = (place.transform_point(r.here), there.transform_point(r.there));
        let t = &mut *t;
        if !playing {
            if !moved.contains(e) && !moved.contains(t.other) && t.points[0] == a && t.points[LINKS] == b && t.last.is_empty() { continue; }
            if r.length <= 0.0 { t.long = a.distance(b) * 1.04; }
            for i in 0..=LINKS { t.points[i] = hang(a, b, t.long, i as f32 / LINKS as f32); }
            t.last.clear();
        } else {
            if t.last.len() != t.points.len() { t.last = t.points.clone(); }
            if dt <= 0.0 { continue; }
            let long = t.long / LINKS as f32;
            for i in 0..=LINKS { let p = t.points[i]; t.points[i] += (p - t.last[i]) * (1.0 - 1.2 * dt) + Vec3::NEG_Y * 9.8 * dt * dt; t.last[i] = p; }
            for _ in 0..14 {
                t.points[0] = a;
                if !t.cut { t.points[LINKS] = b; }
                for i in 0..LINKS {
                    let d = t.points[i + 1] - t.points[i];
                    let too = d.length() - long;
                    if too <= 0.0 { continue; }
                    let fix = d.normalize_or(Vec3::Y) * too;
                    let (x, y) = if i == 0 { (0.0, 1.0) } else if i == LINKS - 1 && !t.cut { (1.0, 0.0) } else { (0.5, 0.5) };
                    t.points[i] += fix * x; t.points[i + 1] -= fix * y;
                }
            }
            t.points[0] = a;
            if !t.cut { t.points[LINKS] = b; }
        }
        let mut shape = Builder::default();
        if r.chain {
            // Each ring stands across the one before it.
            let ring = r.thick.max(0.005) * 3.2;
            let count = (t.long / (ring * 1.5)).clamp(2.0, 160.0) as usize;
            for i in 0..count {
                let f = (i as f32 + 0.5) / count as f32 * LINKS as f32;
                let k = (f as usize).min(LINKS - 1);
                let (at, way) = (t.points[k].lerp(t.points[k + 1], f - k as f32), (t.points[k + 1] - t.points[k]).normalize_or(Vec3::Y));
                let side = way.any_orthonormal_vector();
                let side = if i % 2 == 0 { side } else { way.cross(side) };
                let points: Vec<Vec3> = (0..8).map(|j| { let (s, c) = (j as f32 / 8.0 * std::f32::consts::TAU).sin_cos(); at + way * c * ring + side * s * ring * 0.6 }).collect();
                shape.tube(&points, |_| r.thick * 0.45, 5, true, Color::WHITE);
            }
        } else { shape.tube(&t.points, |_| r.thick.max(0.002) * 0.5, 7, false, Color::WHITE); }
        if let Some(mut m) = meshes.get_mut(&t.mesh) { *m = shape.mesh(); }
    }
}

// ---------------------------------------------------------------- hinges

/// Hangs a loose body so that it can only turn around one line: saloon doors, signs, wheels, windmills, seesaws.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Hinge {
    /// The name of the object it hangs on. Without one, the world.
    pub to: String,
    /// Where the line is, from the object's place.
    pub point: Vec3,
    /// Which way the line runs, along the object's own axes.
    pub axis: Vec3,
    /// The farthest it turns each way, in degrees. Both 0 turns all the way round.
    pub limits: Vec2,
    /// Turns by itself, in degrees per second.
    pub drive: f32,
    /// How strongly it goes back to where it was. 0 does not.
    pub spring: f32,
}
impl Default for Hinge { fn default() -> Self { Self { to: String::new(), point: Vec3::new(-0.5, 0.0, 0.0), axis: Vec3::Y, limits: Vec2::new(-110.0, 110.0), drive: 0.0, spring: 0.0 } } }
#[derive(Component)]
pub(crate) struct Hung(Vec<Entity>);

fn hinge(mut commands: Commands, all: Query<(Entity, &Hinge, &GlobalTransform, Option<&ComputedMass>), (With<RigidBody>, With<Collider>, Without<Hung>)>, names: Query<(Entity, &Name, &GlobalTransform), With<Placed>>, bodies: Query<(), With<RigidBody>>) {
    for (e, h, place, mass) in &all {
        let place = place.compute_transform();
        let line = place.transform_point(h.point);
        let other = names.iter().find(|n| !h.to.is_empty() && n.1.as_str() == h.to && n.0 != e && bodies.contains(n.0));
        let mut made = Vec::new();
        let (base, frame) = match other {
            Some((o, _, t)) => { let t = t.compute_transform(); (o, Isometry3d::new(t.rotation.inverse() * (line - t.translation), t.rotation.inverse() * place.rotation)) }
            None => { let b = commands.spawn((RigidBody::Static, Transform::from_translation(line).with_rotation(place.rotation), DespawnOnExit(Mode::Play))).id(); made.push(b); (b, Isometry3d::IDENTITY) }
        };
        let axis = h.axis.normalize_or(Vec3::Y);
        let mut joint = RevoluteJoint::new(base, e).with_hinge_axis(axis).with_local_frame1(frame).with_local_frame2(Isometry3d::from_translation(h.point * place.scale));
        if h.limits != Vec2::ZERO { joint = joint.with_angle_limits(h.limits.x.min(h.limits.y).to_radians(), h.limits.x.max(h.limits.y).to_radians()); }
        let heavy = mass.map_or(20.0, |m| m.value()).max(0.1);
        if h.drive != 0.0 { joint = joint.with_motor(AngularMotor { enabled: true, target_velocity: h.drive.to_radians(), target_position: 0.0, max_torque: heavy * 60.0, motor_model: MotorModel::AccelerationBased { stiffness: 0.0, damping: 20.0 } }); }
        else if h.spring > 0.0 { joint = joint.with_motor(AngularMotor { enabled: true, target_velocity: 0.0, target_position: 0.0, max_torque: heavy * 200.0, motor_model: MotorModel::SpringDamper { frequency: h.spring.sqrt().max(0.1), damping_ratio: 0.25 } }); }
        made.push(commands.spawn((joint, JointCollisionDisabled, DespawnOnExit(Mode::Play))).id());
        commands.entity(e).try_insert(Hung(made));
    }
}

fn reset(mut commands: Commands, hung: Query<Entity, With<Hung>>, tied: Query<(Entity, &Tied)>) {
    for e in &hung { commands.entity(e).try_remove::<Hung>(); }
    for (e, t) in &tied { commands.entity(t.drawn).try_despawn(); commands.entity(e).try_remove::<Tied>(); }
}
fn unhang(mut commands: Commands, mut gone: RemovedComponents<Hinge>, hung: Query<(Entity, &Hung), Or<(Changed<Hinge>, Without<Embodied>)>>, all: Query<&Hung>) {
    for e in gone.read() { if let Ok(h) = all.get(e) { for j in &h.0 { commands.entity(*j).try_despawn(); } commands.entity(e).try_remove::<Hung>(); } }
    for (e, h) in &hung { for j in &h.0 { commands.entity(*j).try_despawn(); } commands.entity(e).try_remove::<Hung>(); }
}
fn marks(mut gizmos: Gizmos, hinges: Query<(&Hinge, &GlobalTransform), Without<crate::particles::SeenBy>>) { for (h, t) in &hinges { let (p, a) = (t.transform_point(h.point), t.rotation() * h.axis.normalize_or(Vec3::Y)); gizmos.line(p - a, p + a, Color::srgb(1.0, 0.5, 0.8)); gizmos.sphere(Isometry3d::from_translation(p), 0.06, Color::srgb(1.0, 0.5, 0.8)); } }

pub(crate) struct BreakPlugin;
impl Plugin for BreakPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Breakable>().game_component::<Rope>().game_component::<Hinge>()
            .add_systems(Update, ((unhang, hinge).chain().after(crate::physics::give_bodies).in_set(KitSystems::Prepare), (strike, vanish).in_set(KitSystems::React)))
            .add_systems(Update, tie.after(KitSystems::Prepare).before(KitSystems::Think))
            .init_resource::<Blows>().add_systems(FixedPostUpdate, feel.after(PhysicsSystems::Last))
            .add_systems(PostUpdate, swing.after(TransformSystems::Propagate))
            .add_systems(OnExit(Mode::Play), reset);
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pieces_fill_the_whole() {
        let size = Vec3::new(2.0, 1.0, 0.3);
        let list = split(size, 20, 5);
        assert_eq!(list.len(), 20);
        assert!((list.iter().map(|p| p.1.element_product()).sum::<f32>() - size.element_product()).abs() < 1e-4);
        for (at, s) in list { assert!(((at.abs() + s * 0.5) - size * 0.5).max_element() < 1e-4 && s.min_element() > 0.05); }
    }
    #[test]
    fn ropes_hang_as_long_as_they_are() {
        let (a, b) = (Vec3::ZERO, Vec3::X * 4.0);
        let long = |l: f32| (0..200).map(|i| hang(a, b, l, i as f32 / 200.0).distance(hang(a, b, l, (i + 1) as f32 / 200.0))).sum::<f32>();
        assert!((long(4.0) - 4.0).abs() < 1e-3 && (long(4.4) - 4.4).abs() < 0.1, "{}", long(4.4));
    }
}
