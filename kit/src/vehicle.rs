//! Things to ride: a car, a boat and a horse. The player gets on with the button for using things and off with the same.
//! Without a model of its own the object shows a simple one.
use crate::{KitSystems, input::Controls, lake::Waters, mesh::Builder, moves::Going, physics::Embodied, player::{Player, Used, View}, walker::{Gait, Steer, Walker}, wares::{ball, egg, ends}};
use avian3d::prelude::*;
use bevy::prelude::*;
use std::f32::consts::{PI, TAU};
use stillwood::prelude::*;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Sort { #[default] Car, Boat, /** Moved by its `Walker`. With an `Npc` it wanders while nobody sits on it. */ Horse }

/// Looks toward +Z and stands on the object's place; a boat floats there.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Vehicle {
    pub sort: Sort,
    /// Metres per second at most. For a horse, its `Walker` says that.
    pub speed: f32,
    /// How quickly it gets faster, in metres per second each second.
    pub power: f32,
    /// Degrees: how far the wheels turn, or how far a boat or a horse turns in a second.
    pub turn: f32,
    /// Where one sits, from the object's place.
    pub seat: Vec3,
    pub color: Color,
    pub second: Color,
}
impl Default for Vehicle { fn default() -> Self { Self::car() } }
impl Vehicle {
    pub fn car() -> Self { Self { sort: Sort::Car, speed: 22.0, power: 7.0, turn: 32.0, seat: Vec3::new(0.38, 0.78, -0.25), color: Color::srgb(0.62, 0.16, 0.12), second: Color::srgb(0.16, 0.15, 0.15) } }
    pub fn boat() -> Self { Self { sort: Sort::Boat, speed: 7.0, power: 2.6, turn: 50.0, seat: Vec3::new(0.0, 0.42, -0.9), color: Color::srgb(0.5, 0.33, 0.19), second: Color::srgb(0.75, 0.7, 0.6) } }
    pub fn horse() -> Self { Self { sort: Sort::Horse, speed: 10.0, power: 6.0, turn: 130.0, seat: Vec3::new(0.0, 1.52, -0.05), color: Color::srgb(0.4, 0.24, 0.13), second: Color::srgb(0.1, 0.07, 0.05) } }
    /// Half of its size, and its middle.
    fn hull(&self) -> (Vec3, Vec3) { match self.sort { Sort::Car => (Vec3::new(0.85, 0.36, 1.85), Vec3::Y * 0.76), Sort::Boat => (Vec3::new(0.75, 0.36, 2.1), Vec3::Y * 0.2), Sort::Horse => (Vec3::new(0.4, 0.8, 1.1), Vec3::Y * 0.8) } }
}
/// The gait that suits a horse.
pub fn trot() -> Walker { Walker { speed: 3.0, run: 10.5, jump: 1.1, height: 1.7, radius: 0.42, step: 0.5, slope: 50.0, push: 1500.0 } }

/// Who sits on it, and how it is steered: ahead and to the right, from -1 to 1, and the brake.
#[derive(Component, Clone, Debug, Default)]
pub struct Drive { pub rider: Option<Entity>, pub ahead: f32, pub right: f32, pub brake: bool, yaw: Option<f32>, steer: f32, spin: f32 }

const WHEEL: f32 = 0.35;
/// From the middle of the axle to where its spring begins.
const SPRING: f32 = 0.45;
const WHEELS: [Vec3; 4] = [Vec3::new(0.72, WHEEL, 1.2), Vec3::new(-0.72, WHEEL, 1.2), Vec3::new(0.72, WHEEL, -1.2), Vec3::new(-0.72, WHEEL, -1.2)];

/// Belongs to the simple look: which part it is.
#[derive(Component, Clone, Copy)]
enum Bit { Body, Wheel(usize), Leg(usize), Shin(usize), Neck, Tail }

fn car(v: &Vehicle) -> Builder {
    let (mut b, p) = (Builder::default(), Vec3::new);
    let glass = Color::srgb(0.55, 0.68, 0.72);
    b.block(p(-0.82, 0.42, -1.8), p(0.82, 0.62, 1.8), v.second);
    b.block(p(-0.8, 0.62, 0.75), p(0.8, 0.98, 1.78), v.color); b.block(p(-0.8, 0.62, -1.78), p(0.8, 0.98, -0.95), v.color);
    for s in [-1.0, 1.0] {
        b.block(p(0.74 * s - 0.06, 0.62, -0.95), p(0.74 * s + 0.06, 0.94, 0.75), v.color);
        for z in [1.2, -1.2] { b.block(p(0.8 * s - 0.1, 0.72, z - 0.45), p(0.8 * s + 0.1, 0.8, z + 0.45), v.color); }
        ball(&mut b, p(0.58 * s, 0.82, 1.77), 0.1, Color::srgb(0.95, 0.92, 0.75)); b.block(p(0.58 * s - 0.1, 0.78, -1.81), p(0.58 * s + 0.1, 0.88, -1.77), Color::srgb(0.75, 0.08, 0.06));
        b.block(p(0.38 * s - 0.25, 0.62, -0.55), p(0.38 * s + 0.25, 0.76, -0.02), v.second.lighter(0.12)); b.boxed(Transform::from_xyz(0.38 * s, 1.0, -0.6).with_rotation(Quat::from_rotation_x(-0.15)), p(0.5, 0.6, 0.1), v.second.lighter(0.12));
        b.stick(p(0.72 * s, 0.96, 0.72), p(0.68 * s, 1.38, 0.48), Vec2::splat(0.04), Vec3::X, v.second);
    }
    b.stick(p(-0.7, 1.38, 0.48), p(0.7, 1.38, 0.48), Vec2::splat(0.04), Vec3::Y, v.second);
    b.block(p(-0.66, 0.96, 0.7), p(0.66, 1.0, 0.72), glass);
    let ring: Vec<Vec3> = (0..14).map(|i| { let a = i as f32 / 14.0 * TAU; p(0.38 + a.cos() * 0.17, 1.02 + a.sin() * 0.15, 0.42 - a.sin() * 0.08) }).collect();
    b.tube(&ring, |_| 0.017, 6, true, v.second); b.stick(p(0.38, 1.02, 0.42), p(0.38, 0.9, 0.72), Vec2::splat(0.03), Vec3::X, v.second);
    b
}
fn wheel() -> Builder {
    let (mut b, x) = (Builder::default(), Vec3::X);
    ends(&mut b, &[x * -0.11, x * 0.11], &[WHEEL, WHEEL], 20, Color::srgb(0.07, 0.07, 0.07));
    ends(&mut b, &[x * -0.115, x * 0.115], &[0.2, 0.2], 14, Color::srgb(0.62, 0.62, 0.6));
    for i in 0..5 { let a = i as f32 / 5.0 * TAU; b.boxed(Transform::from_xyz(0.0, a.sin() * 0.12, a.cos() * 0.12).with_rotation(Quat::from_rotation_x(-a)), Vec3::new(0.245, 0.03, 0.12), Color::srgb(0.3, 0.3, 0.3)); }
    b
}
fn boat(v: &Vehicle) -> Builder {
    let (mut b, p) = (Builder::default(), Vec3::new);
    // Planks around a hull that comes to a point in front.
    let wide = |t: f32| 0.78 * (1.0 - ((t - 0.35) / 0.65).max(0.0).powf(2.2)).max(0.02) * (0.82 + 0.18 * (t / 0.35).min(1.0));
    let side = |t: f32, s: f32, k: f32| p(wide(t) * s * (0.55 + 0.45 * k), -0.16 + 0.72 * k + (t - 0.4).max(0.0) * 0.32 * k, -2.1 + 4.3 * t);
    for (inner, c) in [(false, v.color), (true, v.color.darker(0.05))] {
        for s in [-1.0f32, 1.0] {
            let rows: Vec<Vec<Vec3>> = (0..=14).map(|r| (0..=3).map(|k| { let mut q = side(r as f32 / 14.0, s, k as f32 / 3.0); if inner { q.x -= 0.05 * s * q.x.abs().min(1.0); q.y += 0.02; } q }).collect()).collect();
            let rows = if (s > 0.0) != inner { rows } else { rows.into_iter().rev().collect() };
            b.sheet(&rows, |r, k| Vec2::new(k as f32, r as f32) * 0.3, |_, k| if k == 3 { v.second } else { c }, false);
        }
        // Its floor, seen from above and from below.
        let rows: Vec<Vec<Vec3>> = (0..=14).map(|r| { let (l, r) = (side(r as f32 / 14.0, -1.0, 0.0), side(r as f32 / 14.0, 1.0, 0.0)); let up = Vec3::Y * if inner { 0.05 } else { 0.0 }; if inner { vec![l + up, r + up] } else { vec![r, l] } }).collect();
        b.sheet(&rows, |r, k| Vec2::new(k as f32, r as f32) * 0.3, |_, _| c, false);
    }
    b.block(p(-0.66, -0.12, -2.12), p(0.66, 0.54, -2.06), v.color);
    for z in [-0.95, 0.35] { b.block(p(-0.7, 0.34, z - 0.14), p(0.7, 0.39, z + 0.14), v.second); }
    b.stick(p(0.0, 0.5, -2.0), p(0.0, -0.3, -2.3), Vec2::new(0.05, 0.3), Vec3::X, v.second); b.stick(p(0.0, 0.62, -2.05), p(0.0, 0.66, -1.4), Vec2::splat(0.04), Vec3::Y, v.second);
    b
}
fn horse(v: &Vehicle, bit: Bit) -> Builder {
    let (mut b, p, c, d) = (Builder::default(), Vec3::new, v.color, v.second);
    match bit {
        Bit::Neck => {
            ends(&mut b, &[p(0.0, -0.12, -0.1), p(0.0, 0.2, 0.12), p(0.0, 0.55, 0.32), p(0.0, 0.68, 0.38)], &[0.2, 0.15, 0.1, 0.08], 12, c);
            ends(&mut b, &[p(0.0, 0.72, 0.3), p(0.0, 0.62, 0.52), p(0.0, 0.46, 0.76), p(0.0, 0.42, 0.82)], &[0.09, 0.105, 0.065, 0.05], 12, c);
            for s in [-1.0, 1.0] { ends(&mut b, &[p(0.06 * s, 0.76, 0.3), p(0.075 * s, 0.9, 0.31)], &[0.035, 0.002], 6, c); ball(&mut b, p(0.085 * s, 0.63, 0.5), 0.02, Color::srgb(0.03, 0.03, 0.03)); }
            for i in 0..9 { let t = i as f32 / 8.0; b.boxed(Transform::from_xyz(0.0, 0.1 + 0.68 * t, -0.1 + 0.37 * t).with_rotation(Quat::from_rotation_x(0.55)), p(0.04, 0.16, 0.14), d); }
        }
        Bit::Leg(i) => { let hind = i >= 2; ends(&mut b, &[p(0.0, 0.08, 0.0), p(0.0, -0.15, 0.0), p(0.0, -0.46, 0.0)], if hind { &[0.12, 0.115, 0.05] } else { &[0.1, 0.085, 0.045] }, 10, c); }
        Bit::Shin(_) => { ends(&mut b, &[p(0.0, 0.02, 0.0), p(0.0, -0.4, 0.0)], &[0.045, 0.032], 8, c); ends(&mut b, &[p(0.0, -0.38, 0.0), p(0.0, -0.48, 0.02)], &[0.045, 0.06], 8, d); }
        Bit::Tail => ends(&mut b, &[p(0.0, 0.0, 0.0), p(0.0, -0.12, -0.12), p(0.0, -0.45, -0.17), p(0.0, -0.75, -0.12)], &[0.03, 0.06, 0.07, 0.01], 8, d),
        _ => {
            egg(&mut b, p(0.0, 1.16, 0.0), p(0.27, 0.29, 0.62), c); egg(&mut b, p(0.0, 1.17, 0.42), p(0.24, 0.29, 0.3), c); egg(&mut b, p(0.0, 1.2, -0.48), p(0.26, 0.28, 0.32), c);
            // A saddle on a cloth.
            b.boxed(Transform::from_xyz(0.0, 1.44, -0.05), p(0.36, 0.05, 0.5), d.lighter(0.15)); b.boxed(Transform::from_xyz(0.0, 1.49, -0.27).with_rotation(Quat::from_rotation_x(0.4)), p(0.3, 0.12, 0.05), d.lighter(0.1)); b.boxed(Transform::from_xyz(0.0, 1.5, 0.17), p(0.08, 0.12, 0.06), d.lighter(0.1));
            for s in [-1.0, 1.0] { b.boxed(Transform::from_xyz(0.275 * s, 1.18, 0.0), p(0.025, 0.46, 0.36), v.second.lighter(0.08)); }
        }
    }
    b
}
/// Where the legs hang.
const LEGS: [Vec3; 4] = [Vec3::new(0.14, 0.95, 0.42), Vec3::new(-0.14, 0.95, 0.42), Vec3::new(0.14, 0.95, -0.52), Vec3::new(-0.14, 0.95, -0.52)];

fn show(
    mut commands: Commands, all: Query<(Entity, &Vehicle, Option<&Placed>, Has<crate::block::Block>), Or<(Changed<Vehicle>, Changed<Placed>)>>, mut gone: RemovedComponents<Vehicle>, children: Query<&Children>, bits: Query<(), With<Bit>>,
    (mut looks, mut meshes, mut materials): (ResMut<crate::items::Looks>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    for e in all.iter().map(|a| a.0).chain(gone.read()) { for c in children.get(e).into_iter().flatten() { if bits.contains(*c) { commands.entity(*c).try_despawn(); } } }
    for (e, v, placed, block) in &all {
        if block || placed.is_some_and(|p| !p.model.is_empty()) { continue; }
        let material = crate::items::paint(&mut looks, &mut materials);
        let mut part = |on: Entity, bit: Bit, b: Builder, at: Vec3| commands.spawn((bit, ChildOf(on), Mesh3d(meshes.add(b.mesh())), MeshMaterial3d(material.clone()), Transform::from_translation(at))).id();
        match v.sort {
            Sort::Car => { part(e, Bit::Body, car(v), Vec3::ZERO); for (i, at) in WHEELS.iter().enumerate() { part(e, Bit::Wheel(i), wheel(), *at); } }
            Sort::Boat => { part(e, Bit::Body, boat(v), Vec3::ZERO); }
            Sort::Horse => {
                part(e, Bit::Body, horse(v, Bit::Body), Vec3::ZERO); part(e, Bit::Neck, horse(v, Bit::Neck), Vec3::new(0.0, 1.25, 0.55)); part(e, Bit::Tail, horse(v, Bit::Tail), Vec3::new(0.0, 1.3, -0.76));
                for (i, at) in LEGS.iter().enumerate() { let leg = part(e, Bit::Leg(i), horse(v, Bit::Leg(i)), *at); part(leg, Bit::Shin(i), horse(v, Bit::Shin(i)), Vec3::Y * -0.47); }
            }
        }
    }
}

/// Bodies of their own, as a car does not lie on the ground but stands on its springs.
fn begin(mut commands: Commands, new: Query<(Entity, &Vehicle, Has<crate::logic::Usable>, Has<Walker>), Or<(Without<Drive>, Without<RigidBody>)>>) {
    for (e, v, usable, walks) in &new {
        let mut e = commands.entity(e);
        e.try_insert(Drive::default());
        if !usable { e.try_insert(crate::logic::Usable { prompt: "Get on".into(), ..default() }); }
        if v.sort == Sort::Horse { if !walks { e.try_insert(trot()); } continue; }
        // Also anew when all bodies were taken off.
        let (half, middle) = v.hull();
        e.try_insert((Embodied, RigidBody::Dynamic, Collider::compound(vec![(middle, Quat::IDENTITY, Collider::cuboid(half.x * 2.0, half.y * 2.0, half.z * 2.0))]), ColliderDensity(if v.sort == Sort::Car { 160.0 } else { 260.0 }),
            Friction::new(0.3), TransformInterpolation, SleepingDisabled));
    }
}
fn end(mut commands: Commands, all: Query<Entity, With<Drive>>) { for e in &all { commands.entity(e).try_remove::<Drive>(); crate::physics::strip(&mut commands, e); } }

/// Getting on and off, and passing on what the player wants.
fn mount(
    mut commands: Commands, controls: Controls, mut used: MessageReader<Used>, query: SpatialQuery,
    mut vehicles: Query<(&Vehicle, &mut Drive, &GlobalTransform, Option<&mut Steer>, Option<&mut crate::logic::Usable>, Option<&LinearVelocity>), Without<Player>>,
    mut players: Query<(Entity, &mut Player, &mut Gait, &mut Transform, &Walker)>, disabled: Query<(), With<ColliderDisabled>>,
) {
    let mut fresh = false;
    for u in used.read() {
        let (Ok((_, mut d, _, _, usable, _)), Ok((me, mut p, mut gait, ..))) = (vehicles.get_mut(u.what), players.get_mut(u.by)) else { continue };
        if d.rider.is_some() || matches!(gait.going, Going::Ride(_)) { continue; }
        (d.rider, d.yaw, fresh) = (Some(me), None, true);
        gait.reset();
        gait.going = Going::Ride(u.what);
        p.held = None;
        if let Some(mut u) = usable { u.ready = false; }
        commands.entity(me).try_insert(ColliderDisabled);
    }
    for (me, mut p, mut gait, mut place, walker) in &mut players {
        let Going::Ride(on) = gait.going else { if disabled.contains(me) { commands.entity(me).try_remove::<ColliderDisabled>(); p.far = 1.0; } continue };
        let Ok((v, mut d, at, mut steer, usable, speed)) = vehicles.get_mut(on) else { gait.reset(); continue };
        let walk = if p.active { controls.walk() } else { Vec2::ZERO };
        (d.ahead, d.right, d.brake) = (walk.y, walk.x, controls.pressed("jump"));
        p.far = match v.sort { Sort::Car => 2.1, Sort::Boat => 1.9, Sort::Horse => 1.5 };
        if v.sort == Sort::Horse {
            if let Some(s) = &mut steer {
                // Where the rider looks is where it goes.
                s.direction = Quat::from_rotation_y(p.yaw) * Vec3::new(walk.x, 0.0, -walk.y);
                (s.run, s.jump) = (controls.pressed("run"), s.jump || controls.just_pressed("jump"));
            }
        } else {
            // The view turns along.
            let ahead = at.rotation() * Vec3::Z;
            let yaw = (-ahead.x).atan2(-ahead.z);
            if let Some(old) = d.yaw { p.yaw += (yaw - old + PI).rem_euclid(TAU) - PI; }
            d.yaw = Some(yaw);
        }
        if p.active && controls.just_pressed("use") && !fresh {
            let half = v.hull().0;
            let others = SpatialQueryFilter::from_excluded_entities([me, on]);
            let shape = walker.capsule(walker.height - 0.04);
            // Beside it, behind it, or on top.
            let to = [Vec3::X, Vec3::NEG_X, Vec3::NEG_Z, Vec3::Z].into_iter().filter_map(|w| {
                let from = at.transform_point(w * (half.x.max(if w.x == 0.0 { half.z } else { 0.0 }) + walker.radius + 0.25)) + Vec3::Y * 1.6;
                let far = query.cast_ray(from, Dir3::NEG_Y, 4.0, true, &others).map_or(1.6, |h| h.distance);
                let feet = from - Vec3::Y * (far - 0.03);
                query.shape_intersections(&shape, feet + Vec3::Y * (walker.height * 0.5 + 0.03), Quat::IDENTITY, &others).is_empty().then_some(feet)
            }).next().unwrap_or(at.transform_point(Vec3::Y * (half.y * 2.0 + 0.6)));
            place.translation = to;
            gait.reset();
            gait.push(speed.map_or(Vec3::ZERO, |s| s.0 * 0.5));
            (d.rider, d.ahead, d.right, p.far) = (None, 0.0, 0.0, 1.0);
            if let Some(mut s) = steer { *s = Steer::default(); }
            if let Some(mut u) = usable { u.ready = true; }
            commands.entity(me).try_remove::<ColliderDisabled>();
        }
    }
    // Whoever was put elsewhere no longer sits on it.
    for (_, mut d, _, steer, usable, _) in &mut vehicles {
        let Some(r) = d.rider else { continue };
        if players.get(r).is_ok_and(|p| matches!(p.2.going, Going::Ride(_))) { continue; }
        (d.rider, d.ahead, d.right) = (None, 0.0, 0.0);
        if let Some(mut s) = steer { *s = Steer::default(); }
        if let Some(mut u) = usable { u.ready = true; }
    }
}

/// Springs, grip and power of cars, and the thrust of boats.
fn drive(mut all: Query<(Entity, &Vehicle, &mut Drive, &Transform, &mut LinearVelocity, &mut AngularVelocity)>, query: SpatialQuery, waters: Waters, time: Res<Time>, gravity: Res<Gravity>) {
    let (whole, g) = (time.delta_secs().min(0.05), gravity.0.length());
    if whole <= 0.0 { return; }
    // Springs are stiff: small steps keep them calm.
    let steps = (whole / 0.006).ceil().max(1.0);
    let dt = whole / steps;
    for (e, v, mut d, t, mut speed, mut spin) in &mut all {
        let (fwd, up) = (t.rotation * Vec3::Z, t.rotation * Vec3::Y);
        let (half, middle) = v.hull();
        let mut ahead = speed.0.dot(fwd);
        match v.sort {
            Sort::Car => {
                let limit = v.turn.to_radians() * (1.0 / (1.0 + ahead.abs() * 0.055));
                d.steer += (-d.right * limit - d.steer) * (1.0 - (-8.0 * whole).exp());
                d.spin += ahead / WHEEL * whole;
                let others = SpatialQueryFilter::from_excluded_entities(std::iter::once(e).chain(d.rider));
                let full = half * 2.0;
                // Per kilogram, around each axis of the car.
                let turn = Vec3::new(full.y * full.y + full.z * full.z, full.x * full.x + full.z * full.z, full.x * full.x + full.y * full.y) / 12.0;
                let feet: Vec<Option<(Vec3, f32, Vec3, usize)>> = WHEELS.iter().enumerate().map(|(i, w)| {
                    let from = t.transform_point(*w + Vec3::Y * SPRING);
                    let h = query.cast_ray(from, Dir3::new(-up).ok()?, SPRING + WHEEL + 0.12, true, &others)?;
                    Some((from - up * h.distance - t.transform_point(middle), h.distance, h.normal, i))
                }).collect();
                let (mut vel, mut rot) = (speed.0, spin.0);
                for _ in 0..steps as u32 {
                    for (r, far, normal, i) in feet.iter().flatten() {
                        let push = |vel: &mut Vec3, rot: &mut Vec3, j: Vec3, r: Vec3| { *vel += j; let l = t.rotation.inverse() * r.cross(j); *rot += t.rotation * (l / turn); };
                        let at = vel_at(vel, rot, *r);
                        let squeeze = SPRING + WHEEL + 0.06 - far;
                        let a = (squeeze * g * 0.25 / 0.06 - at.dot(up) * 2.6).clamp(0.0, g * 2.0);
                        push(&mut vel, &mut rot, up * a * dt, *r);
                        let load = (a / (g * 0.25)).min(2.0);
                        // Tires push along the ground, at half the height of the middle, so that it leans without falling over.
                        let low = *r + up * -r.dot(up) * 0.55;
                        let w = Quat::from_axis_angle(up, if *i < 2 { d.steer } else { 0.0 }) * fwd;
                        let w = (w - *normal * w.dot(*normal)).normalize_or(fwd);
                        let side = normal.cross(w);
                        let at = vel_at(vel, rot, *r);
                        let grip = 1.05 * g * 0.25 * load * dt * if d.brake && *i > 1 { 0.35 } else { 1.0 };
                        let across = (-at.dot(side) * 0.25).clamp(-grip, grip);
                        let wish = if d.rider.is_none() || d.brake { (-at.dot(w) * 0.2).clamp(-grip * 0.8, grip * 0.8) }
                            else if d.ahead.abs() < 0.05 { (-at.dot(w)).clamp(-0.35 * dt, 0.35 * dt) }
                            else if d.ahead * ahead < -0.5 { (d.ahead * 11.0 * 0.25 * dt).clamp(-grip, grip) }
                            else { let top = if d.ahead > 0.0 { v.speed } else { v.speed * 0.3 }; (d.ahead * v.power * 0.25 * dt * (1.0 - (ahead.abs() / top.max(0.5)).powi(3)).max(0.0) * load.min(1.0)).clamp(-grip, grip) };
                        push(&mut vel, &mut rot, side * across + w * wish, low);
                    }
                    ahead = vel.dot(fwd);
                }
                // In the air and on its back it turns upright slowly.
                if feet.iter().flatten().count() < 2 { rot += up.cross(Vec3::Y) * 2.4 * whole; rot *= (-0.8 * whole).exp(); }
                // Parked, it does not creep.
                if d.rider.is_none() && feet.iter().flatten().count() > 2 && vel.length() < 0.2 && rot.length() < 0.2 { (vel.x, vel.z, rot) = (0.0, 0.0, Vec3::ZERO); }
                (speed.0, spin.0) = (vel, rot);
            }
            Sort::Boat => {
                let at = t.transform_point(middle);
                let Some((_, current)) = waters.at(at).filter(|w| w.0 > at.y - half.y) else { continue };
                let along = fwd.with_y(0.0).normalize_or(Vec3::Z);
                let flow = speed.0 - current;
                let far = flow.dot(along);
                let side = flow.with_y(0.0) - along * far;
                // The water around slows it already, so power makes up for that.
                let top = if d.ahead > 0.0 { v.speed } else { v.speed * 0.4 };
                speed.0 += along * d.ahead * (v.power + 2.2 * 0.3 * far.abs()) * (1.0 - (far.abs() / top.max(0.5)).powi(3)).max(0.0) * whole - side * (1.0 - (-2.0 * whole).exp());
                let want = -d.right * v.turn.to_radians() * (0.35 + 0.65 * (far.abs() / (v.speed * 0.4).max(0.1)).min(1.0)) * if far < -0.3 { -1.0 } else { 1.0 };
                spin.0.y += (want - spin.0.y) * (1.0 - (-3.0 * whole).exp());
                // Upright, bow up when fast, leaning in curves, and never quite still.
                let now = time.elapsed_secs() + e.index_u32() as f32;
                let level = Vec3::Y - along * (far / v.speed.max(0.1) * 0.06 + (now * 1.1).sin() * 0.012) + along.cross(Vec3::Y) * ((now * 0.8).sin() * 0.018 - want * 0.05);
                spin.0 += up.cross(level.normalize()) * 14.0 * whole;
                let calm = (-3.0 * whole).exp();
                (spin.0.x, spin.0.z) = (spin.0.x * calm, spin.0.z * calm);
            }
            Sort::Horse => {}
        }
    }
}
fn vel_at(v: Vec3, w: Vec3, r: Vec3) -> Vec3 { v + w.cross(r) }

/// A ridden horse turns in a bow, not on the spot.
fn rein(mut all: Query<(&Vehicle, &Drive, &mut Transform, &mut Steer, &Gait)>, time: Res<Time>) {
    for (v, d, mut t, mut s, gait) in &mut all {
        if v.sort != Sort::Horse || d.rider.is_none() { continue; }
        let wish = s.direction.with_y(0.0);
        if wish.length() < 0.1 { continue; }
        let ahead = t.rotation * Vec3::Z;
        let off = (wish.x.atan2(wish.z) - ahead.x.atan2(ahead.z) + PI).rem_euclid(TAU) - PI;
        let most = v.turn.to_radians() * time.delta_secs() * if gait.velocity.length() < 1.0 { 1.4 } else { 1.0 };
        t.rotate_y(off.clamp(-most, most));
        s.direction = t.rotation * Vec3::Z * wish.length() * (1.0 - off.abs() / PI).max(0.15);
    }
}

/// The rider stays in the seat.
fn sit(vehicles: Query<(&Vehicle, &Transform), Without<Player>>, mut players: Query<(&mut Player, &mut Gait, &mut Transform, &Walker)>) {
    for (p, mut gait, mut place, walker) in &mut players {
        let Going::Ride(on) = gait.going else { continue };
        let Ok((v, t)) = vehicles.get(on) else { continue };
        place.translation = t.transform_point(v.seat) - t.rotation * Vec3::Y * walker.height * 0.53;
        // In a fight on horseback one turns to where one looks.
        place.rotation = if v.sort == Sort::Horse && p.view == View::First { Quat::from_rotation_y(p.yaw + PI) } else { t.rotation };
        (gait.velocity, gait.grounded, gait.crouched) = (Vec3::ZERO, false, false);
    }
}

fn animate(all: Query<(&Drive, Option<&Gait>, &Children)>, mut bits: Query<(&Bit, &mut Transform, Option<&Children>)>, time: Res<Time>) {
    let turn = Quat::from_rotation_x;
    for (d, gait, children) in &all {
        let speed = gait.map_or(0.0, |g| g.velocity.with_y(0.0).length());
        let gallop = ((speed - 4.5) / 2.5).clamp(0.0, 1.0);
        let p = gait.map_or(0.0, |g| g.walked) / (1.1 + speed * 0.17) * PI;
        let air = gait.is_some_and(|g| !g.grounded);
        // Diagonal pairs in a trot, front and back in a gallop.
        let swing = |i: usize| { let trot = if i == 0 || i == 3 { 0.0 } else { PI }; let run = [0.0, 0.5, PI, PI + 0.5][i]; p + trot + (run - trot) * gallop };
        let much = (speed * 0.2).min(0.35 + 0.35 * gallop);
        let set = |bit: Bit, t: &mut Transform| match bit {
            Bit::Wheel(i) => t.rotation = Quat::from_rotation_y(if i < 2 { d.steer } else { 0.0 }) * turn(d.spin),
            Bit::Body if gait.is_some() => { t.translation.y = -(p * (2.0 - gallop)).cos() * 0.02 * speed.min(5.0) * 0.5; t.rotation = turn((p + 0.6).sin() * 0.07 * gallop); }
            Bit::Leg(i) => t.rotation = if air { turn(if i < 2 { -0.9 } else { 0.7 }) } else { turn(-swing(i).sin() * much) },
            Bit::Shin(i) => t.rotation = if air { turn(if i < 2 { 1.3 } else { 0.3 }) } else { turn((swing(i).cos().max(0.0) * 1.5 * much + 0.03) * if i < 2 { 1.0 } else { 0.9 }) },
            Bit::Neck => t.rotation = turn(0.04 * (time.elapsed_secs() * 0.9).sin() + (p * (2.0 - gallop)).sin() * 0.05 * speed.min(4.0) * 0.4 + gallop * 0.28),
            Bit::Tail => t.rotation = turn(gallop * 0.8) * Quat::from_rotation_z((time.elapsed_secs() * 1.7).sin() * 0.12),
            _ => {}
        };
        let mut shins = Vec::new();
        for c in children { let Ok((bit, mut t, below)) = bits.get_mut(*c) else { continue }; set(*bit, &mut t); shins.extend(below.into_iter().flatten().copied()); }
        for c in shins { if let Ok((bit, mut t, _)) = bits.get_mut(c) { set(*bit, &mut t); } }
    }
}

pub(crate) struct VehiclePlugin;
impl Plugin for VehiclePlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Vehicle>().add_systems(Update, show).add_systems(OnExit(Mode::Play), end)
            .add_systems(Update, (
                begin.in_set(KitSystems::Prepare).before(crate::physics::give_bodies),
                (mount, rein, drive).chain().after(KitSystems::Think).before(KitSystems::Move).run_if(in_state(Mode::Play)),
                (sit.after(crate::walker::walk).in_set(KitSystems::Move), animate.in_set(KitSystems::React)),
            ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_has_a_shape() {
        for v in [Vehicle::car(), Vehicle::boat(), Vehicle::horse()] {
            for b in match v.sort { Sort::Car => vec![car(&v), wheel()], Sort::Boat => vec![boat(&v)], Sort::Horse => [Bit::Body, Bit::Neck, Bit::Tail, Bit::Leg(0), Bit::Leg(3), Bit::Shin(1)].map(|b| horse(&v, b)).into() } { assert!(!b.is_empty() && b.pos.iter().chain(&b.nor).flatten().all(|n| n.is_finite())); }
        }
    }
}
