//! Figures that need no model: people, skeletons, robots and brutes, built from simple shapes and moved by the program.
//! They walk, run, jump, strike, guard and fall by themselves. Good for beginning a game, and for crowds.
use crate::{combat::{Fighter, Hands, stages}, foe::{Fallen, Foe}, moves::Going, items::{Book, Looks, paint}, mesh::Builder, player::{Player, PlayerStart}, walker::{Gait, Walker}, wares::{ball, egg, ends}};
use bevy::prelude::*;
use std::f32::consts::PI;
use stillwood::prelude::*;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Kind { #[default] Person, Skeleton, Robot, Brute }
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Top { None, #[default] Short, Long, Hat, Hood, Helmet, Crown }

#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Doll {
    pub kind: Kind,
    pub shirt: Color,
    pub legs: Color,
    pub skin: Color,
    /// On the head, and its colour.
    pub top: Top,
    pub hair: Color,
    /// How broad it is, where 1 is usual.
    pub bulk: f32,
    /// A coat down to the knees.
    pub coat: bool,
}
impl Default for Doll { fn default() -> Self { Self { kind: Kind::Person, shirt: Color::srgb(0.3, 0.4, 0.55), legs: Color::srgb(0.22, 0.2, 0.2), skin: Color::srgb(0.82, 0.62, 0.48), top: Top::Short, hair: Color::srgb(0.2, 0.12, 0.07), bulk: 1.0, coat: false } } }
impl Doll {
    pub fn skeleton() -> Self { Self { kind: Kind::Skeleton, skin: Color::srgb(0.85, 0.82, 0.72), shirt: Color::srgb(0.25, 0.2, 0.18), top: Top::None, ..default() } }
    pub fn robot() -> Self { Self { kind: Kind::Robot, shirt: Color::srgb(0.75, 0.45, 0.12), legs: Color::srgb(0.3, 0.32, 0.35), skin: Color::srgb(0.55, 0.57, 0.6), top: Top::None, hair: Color::srgb(0.3, 0.9, 1.0), ..default() } }
    pub fn brute() -> Self { Self { kind: Kind::Brute, shirt: Color::srgb(0.35, 0.24, 0.15), legs: Color::srgb(0.25, 0.17, 0.1), skin: Color::srgb(0.42, 0.52, 0.28), top: Top::None, bulk: 1.45, ..default() } }
    /// Some that differ, for crowds.
    pub fn someone(seed: u32) -> Self {
        let r = |k| crate::sheet::chance(seed, k, 17);
        let pick = |list: &[Color], k: u32| list[(r(k) * list.len() as f32) as usize % list.len()];
        let c = Color::srgb;
        Self { shirt: pick(&[c(0.5, 0.2, 0.16), c(0.2, 0.35, 0.5), c(0.3, 0.42, 0.24), c(0.6, 0.5, 0.3), c(0.42, 0.28, 0.45), c(0.7, 0.66, 0.58)], 1), legs: pick(&[c(0.2, 0.18, 0.18), c(0.3, 0.24, 0.18), c(0.18, 0.22, 0.3)], 2), skin: pick(&[c(0.86, 0.67, 0.53), c(0.72, 0.5, 0.36), c(0.5, 0.33, 0.22), c(0.33, 0.21, 0.14)], 3), hair: pick(&[c(0.1, 0.07, 0.05), c(0.3, 0.17, 0.08), c(0.55, 0.36, 0.16), c(0.5, 0.5, 0.5)], 4), top: [Top::Short, Top::Long, Top::Hat, Top::Hood, Top::Short, Top::None][(r(5) * 6.0) as usize % 6], bulk: 0.92 + r(6) * 0.2, coat: r(7) < 0.4, ..default() }
    }
}

/// The joints, in the order of `PARTS`.
#[derive(Component)]
struct Joints([Entity; 13]);
/// The parts of its face that move, see `face`.
#[derive(Component)]
pub(crate) struct Visage { pub eyes: Entity, pub brows: [Entity; 2], pub mouth: Entity, pub shown: (i32, i32), pub skin: Color, pub heavy: bool }
/// Belongs to a figure and is built again with it.
#[derive(Component)]
struct Limb;
const HIPS: usize = 0; const CHEST: usize = 1; const HEAD: usize = 2; const ARM: [usize; 2] = [3, 6]; const FORE: [usize; 2] = [4, 7]; const HAND: [usize; 2] = [5, 8]; const THIGH: [usize; 2] = [9, 11]; const SHIN: [usize; 2] = [10, 12];
/// Which joint each hangs on, and where, for someone 1.75 m tall. Right is -X, as they look along +Z.
fn joint(i: usize, kind: Kind) -> (Option<usize>, Vec3) {
    let wide = if kind == Kind::Brute { 1.15 } else { 1.0 };
    match i {
        0 => (None, Vec3::Y * 0.93), 1 => (Some(0), Vec3::Y * 0.12), 2 => (Some(1), Vec3::Y * 0.43),
        3 => (Some(1), Vec3::new(-0.21 * wide, 0.34, 0.0)), 4 => (Some(3), Vec3::Y * -0.28), 5 => (Some(4), Vec3::Y * -0.27),
        6 => (Some(1), Vec3::new(0.21 * wide, 0.34, 0.0)), 7 => (Some(6), Vec3::Y * -0.28), 8 => (Some(7), Vec3::Y * -0.27),
        9 => (Some(0), Vec3::new(-0.095, -0.04, 0.0)), 10 => (Some(9), Vec3::Y * -0.43), 11 => (Some(0), Vec3::new(0.095, -0.04, 0.0)), _ => (Some(11), Vec3::Y * -0.43),
    }
}

fn limb(i: usize, d: &Doll) -> Builder {
    let mut b = Builder::default();
    let v = Vec3::new;
    let k = d.bulk.clamp(0.5, 2.5);
    let (skin, shirt, legs) = (d.skin, d.shirt, d.legs);
    let dark = Color::srgb(0.06, 0.05, 0.05);
    let shoe = legs.mix(&Color::BLACK, 0.55);
    let taper = |b: &mut Builder, pts: &[(f32, f32)], c: Color| ends(b, &pts.iter().map(|p| Vec3::Y * p.0).collect::<Vec<_>>(), &pts.iter().map(|p| p.1 * k).collect::<Vec<_>>(), 12, c);
    let robot = d.kind == Kind::Robot;
    let bones = d.kind == Kind::Skeleton;
    let side = if matches!(i, 3..=5 | 9 | 10) { -1.0 } else { 1.0 };
    match i {
        HIPS => if bones { egg(&mut b, v(0.0, 0.0, 0.0), v(0.13, 0.07, 0.07), skin); ends(&mut b, &[v(0.0, 0.0, -0.02), v(0.0, 0.14, -0.02)], &[0.025, 0.025], 8, skin); b.boxed(Transform::from_xyz(0.0, -0.08, 0.0), v(0.26, 0.16, 0.14), shirt); }
            else if robot { b.block(v(-0.13 * k, -0.08, -0.09), v(0.13 * k, 0.08, 0.09), legs); }
            else { egg(&mut b, v(0.0, 0.0, 0.0), v(0.15 * k, 0.13, 0.105 * k), legs); ends(&mut b, &[v(0.0, 0.05, 0.0), v(0.0, 0.1, 0.0)], &[0.137 * k, 0.137 * k], 14, shoe); if d.coat { skirt(&mut b, k, shirt); } },
        CHEST => if bones { ends(&mut b, &[v(0.0, 0.0, -0.02), v(0.0, 0.42, -0.02)], &[0.022, 0.022], 8, skin); for n in 0..5 { let y = 0.12 + n as f32 * 0.055; let r = 0.1 + 0.035 * (1.0 - (n as f32 - 2.6).abs() / 3.0); let ring: Vec<Vec3> = (0..12).map(|a| { let a = a as f32 / 12.0 * PI * 2.0; v(a.sin() * r * 1.15, y - a.cos() * 0.02, a.cos() * r * 0.8) }).collect(); b.tube(&ring, |_| 0.011, 6, true, skin); } b.stick(v(-0.2, 0.36, 0.0), v(0.2, 0.36, 0.0), Vec2::splat(0.022), Vec3::Y, skin); }
            else if robot { b.block(v(-0.19 * k, 0.0, -0.12), v(0.19 * k, 0.4, 0.12), shirt); b.block(v(-0.1, 0.2, 0.12), v(0.1, 0.32, 0.13), dark); b.block(v(-0.08, 0.24, 0.128), v(0.02, 0.27, 0.135), d.hair); ends(&mut b, &[v(0.0, 0.4, 0.0), v(0.0, 0.44, 0.0)], &[0.05, 0.05], 10, legs); }
            else {
                // Waist, chest and shoulders, wider than deep.
                let first = b.pos.len();
                taper(&mut b, &[(-0.08, 0.135), (0.05, 0.13), (0.2, 0.158), (0.32, 0.168), (0.385, 0.12), (0.41, 0.06)], shirt);
                for p in &mut b.pos[first..] { p[0] *= 1.16; p[2] *= 0.78; }
                ends(&mut b, &[v(0.0, 0.38, 0.0), v(0.0, 0.46, 0.0)], &[0.048 * k.sqrt(), 0.045 * k.sqrt()], 10, skin);
            },
        HEAD => {
            let eye = |b: &mut Builder, r: f32, c: Color| for s in [-1.0, 1.0] { ball(b, v(0.036 * s, 0.115, 0.093), r, c); };
            if robot { b.block(v(-0.09, 0.02, -0.09), v(0.09, 0.2, 0.09), skin); b.block(v(-0.075, 0.1, 0.085), v(0.075, 0.14, 0.095), d.hair); b.stick(v(0.05, 0.2, 0.0), v(0.05, 0.3, 0.0), Vec2::splat(0.008), Vec3::Z, legs); ball(&mut b, v(0.05, 0.3, 0.0), 0.015, d.hair); return b; }
            egg(&mut b, v(0.0, 0.12, 0.0), v(0.088, 0.115, 0.1), skin);
            if bones { eye(&mut b, 0.024, dark); b.block(v(-0.01, 0.07, 0.085), v(0.01, 0.09, 0.103), dark); b.boxed(Transform::from_xyz(0.0, 0.022, 0.03), v(0.09, 0.03, 0.09), skin); for n in 0..5 { b.block(v(-0.034 + n as f32 * 0.016, 0.034, 0.07), v(-0.03 + n as f32 * 0.016, 0.052, 0.09), dark); } }
            else { egg(&mut b, v(0.0, 0.09, 0.1), v(0.013, 0.02, 0.016), skin); for s in [-1.0, 1.0] { egg(&mut b, v(0.088 * s, 0.105, 0.0), v(0.012, 0.025, 0.018), skin); } }
            if d.kind == Kind::Brute { for s in [-1.0, 1.0] { ends(&mut b, &[v(0.03 * s, 0.045, 0.09), v(0.034 * s, 0.085, 0.105)], &[0.009, 0.001], 6, Color::srgb(0.9, 0.87, 0.75)); } egg(&mut b, v(0.0, 0.035, 0.03), v(0.075, 0.04, 0.07), skin); }
            let h = d.hair;
            // A shell over the head from the forehead back.
            let cap = |b: &mut Builder, low: f32, r: Vec3, c: Color| { let first = b.pos.len(); egg(b, Vec3::ZERO, r, c); for p in &mut b.pos[first..] { if p[1] < low { p[1] = low; } let back = p[2] < 0.03; let q = v(p[0], p[1] - if back { 0.055 } else { 0.0 } * (1.0 - (p[1] / r.y).max(0.0)), p[2]); *p = (q + v(0.0, 0.135, -0.008)).to_array(); } };
            match d.top {
                Top::None => {}
                Top::Short => cap(&mut b, 0.025, v(0.096, 0.112, 0.106), h),
                Top::Long => { cap(&mut b, 0.02, v(0.098, 0.113, 0.107), h); egg(&mut b, v(0.0, 0.05, -0.055), v(0.092, 0.15, 0.055), h); }
                Top::Hat => { ends(&mut b, &[v(0.0, 0.185, 0.0), v(0.0, 0.195, 0.0)], &[0.19, 0.185], 20, h); ends(&mut b, &[v(0.0, 0.19, 0.0), v(0.0, 0.27, 0.0), v(0.0, 0.29, 0.0)], &[0.102, 0.09, 0.05], 16, h); ends(&mut b, &[v(0.0, 0.195, 0.0), v(0.0, 0.215, 0.0)], &[0.105, 0.103], 16, dark); }
                Top::Hood => { cap(&mut b, -0.02, v(0.112, 0.13, 0.115), shirt); egg(&mut b, v(0.0, 0.03, -0.04), v(0.115, 0.09, 0.085), shirt); }
                Top::Helmet => { cap(&mut b, 0.005, v(0.108, 0.125, 0.118), h); b.block(v(-0.008, 0.06, 0.103), v(0.008, 0.24, 0.114), h); }
                Top::Crown => { cap(&mut b, 0.025, v(0.096, 0.112, 0.106), Color::srgb(0.25, 0.15, 0.08)); let g = Color::srgb(0.95, 0.75, 0.25); let ring: Vec<Vec3> = (0..16).map(|a| { let a = a as f32 / 16.0 * PI * 2.0; v(a.sin() * 0.1, 0.19, a.cos() * 0.108) }).collect(); b.tube(&ring, |_| 0.013, 6, true, g); for (n, p) in ring.iter().enumerate().step_by(2) { let _ = n; ends(&mut b, &[*p, *p + Vec3::Y * 0.05], &[0.012, 0.002], 5, g); } }
            }
        }
        3 | 6 => if bones { taper(&mut b, &[(0.0, 0.022), (-0.03, 0.014), (-0.25, 0.013), (-0.28, 0.02)], skin); } else if robot { ball(&mut b, Vec3::ZERO, 0.06 * k, legs); taper(&mut b, &[(-0.03, 0.035), (-0.28, 0.035)], skin); } else { let arm = if d.kind == Kind::Brute { 1.25 } else { 1.0 }; taper(&mut b, &[(0.045, 0.03), (0.02, 0.055 * arm), (-0.08, 0.052 * arm), (-0.28, 0.04 * arm), (-0.3, 0.03)], if d.kind == Kind::Brute { skin } else { shirt }); },
        4 | 7 => if bones { taper(&mut b, &[(0.0, 0.016), (-0.26, 0.012)], skin); } else if robot { ball(&mut b, Vec3::ZERO, 0.042 * k, legs); taper(&mut b, &[(-0.02, 0.045), (-0.24, 0.05)], shirt); } else { let arm = if d.kind == Kind::Brute { 1.3 } else { 1.0 }; taper(&mut b, &[(0.01, 0.036), (-0.05, 0.041 * arm), (-0.2, 0.031 * arm), (-0.245, 0.029 * arm)], if d.kind == Kind::Brute { skin } else { shirt }); if d.kind != Kind::Brute { taper(&mut b, &[(-0.24, 0.026), (-0.27, 0.025)], skin); } },
        5 | 8 => if robot { b.block(v(-0.035, -0.08, -0.035), v(0.035, 0.0, 0.035), legs); } else { let s = if bones { 0.7 } else { k.sqrt() }; egg(&mut b, v(0.0, -0.045, 0.0), v(0.024, 0.052, 0.036) * s, skin); egg(&mut b, v(-0.006 * side, -0.03, 0.035 * s), v(0.012, 0.026, 0.012) * s, skin); },
        9 | 11 => if bones { taper(&mut b, &[(0.0, 0.026), (-0.04, 0.017), (-0.4, 0.016), (-0.43, 0.026)], skin); } else if robot { ball(&mut b, Vec3::ZERO, 0.06 * k, shirt); taper(&mut b, &[(-0.03, 0.04), (-0.42, 0.04)], skin); } else { taper(&mut b, &[(0.03, 0.05), (-0.03, 0.078), (-0.2, 0.069), (-0.42, 0.05), (-0.45, 0.04)], legs); },
        _ => { let foot = |b: &mut Builder, c: Color, s: f32| { egg(b, v(0.0, -0.425, 0.05), v(0.045 * s, 0.035, 0.12), c); b.block(v(-0.04 * s, -0.45, -0.045), v(0.04 * s, -0.435, 0.15), c); };
            if bones { taper(&mut b, &[(0.0, 0.02), (-0.4, 0.013)], skin); egg(&mut b, v(0.0, -0.43, 0.045), v(0.03, 0.018, 0.1), skin); } else if robot { ball(&mut b, Vec3::ZERO, 0.05 * k, legs); taper(&mut b, &[(-0.02, 0.048), (-0.36, 0.06)], shirt); b.block(v(-0.06, -0.45, -0.06), v(0.06, -0.37, 0.15), legs); } else { taper(&mut b, &[(0.02, 0.044), (-0.08, 0.052), (-0.2, 0.046), (-0.3, 0.038)], legs); taper(&mut b, &[(-0.24, 0.052), (-0.41, 0.044)], shoe); foot(&mut b, shoe, k.sqrt()); }
        }
    }
    b
}
fn skirt(b: &mut Builder, k: f32, c: Color) {
    let row = |y: f32, r: f32| -> Vec<Vec3> { (0..=16).map(|i| { let a = i as f32 / 16.0 * PI * 2.0; Vec3::new(a.sin() * r * 1.12, y, a.cos() * r * 0.86) }).collect() };
    let rows = [row(0.08, 0.14 * k), row(-0.12, 0.17 * k), row(-0.38, 0.215 * k)];
    b.sheet(&rows, |r, c| Vec2::new(c as f32 / 16.0, r as f32 * 0.2), |_, _| c, false);
    // Its inside is seen from below.
    let inner: Vec<Vec<Vec3>> = rows.iter().rev().map(|r| r.iter().map(|p| Vec3::new(p.x * 0.985, p.y, p.z * 0.985)).collect()).collect();
    b.sheet(&inner, |r, c| Vec2::new(c as f32 / 16.0, r as f32 * 0.2), |_, _| c.mix(&Color::BLACK, 0.4), false);
}

fn build(
    mut commands: Commands, changed: Query<(Entity, &Doll), Changed<Doll>>, children: Query<&Children>, limbs: Query<(), With<Limb>>, mut removed: RemovedComponents<Doll>,
    (mut looks, mut meshes, mut materials): (ResMut<Looks>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>), mut made: Local<Vec<(usize, Doll, Handle<Mesh>)>>,
) {
    for e in changed.iter().map(|c| c.0).chain(removed.read()) {
        for c in children.get(e).into_iter().flatten() { if limbs.contains(*c) { commands.entity(*c).try_despawn(); } }
        if let Ok(mut e) = commands.get_entity(e) { e.try_remove::<(Joints, Hands, Visage)>(); }
    }
    if made.len() > 1500 { made.clear(); }
    for (e, d) in &changed {
        let material = paint(&mut looks, &mut materials);
        let mut list: Vec<Entity> = Vec::new();
        for i in 0..13 {
            let (on, at) = joint(i, d.kind);
            let mesh = match made.iter().find(|m| m.0 == i && m.1 == *d) { Some(m) => m.2.clone(), None => { let m = meshes.add(limb(i, d).mesh()); made.push((i, d.clone(), m.clone())); m } };
            list.push(commands.spawn((ChildOf(on.map_or(e, |o| list[o])), Mesh3d(mesh), MeshMaterial3d(material.clone()), Transform::from_translation(at))).id());
        }
        commands.entity(list[0]).insert(Limb);
        if matches!(d.kind, Kind::Person | Kind::Brute) { let v = crate::face::parts(&mut commands, list[HEAD], d.kind, d.skin, d.hair, (&mut looks, &mut meshes, &mut materials)); commands.entity(e).try_insert(v); }
        // What is held sits in the palm.
        let grip = |commands: &mut Commands, hand: Entity| commands.spawn((ChildOf(hand), Transform::from_xyz(0.0, -0.05, 0.02), Visibility::Inherited)).id();
        let hands = Hands(grip(&mut commands, list[HAND[0]]), Some(grip(&mut commands, list[HAND[1]])));
        commands.entity(e).try_insert((Joints(list.try_into().unwrap()), hands));
    }
}

/// Speaks just now, for a gesture.
#[derive(Component)]
pub struct Speaking;

fn turn(x: f32, y: f32, z: f32) -> Quat { Quat::from_euler(EulerRot::YXZ, y, x, z) }

fn pose(
    all: Query<(Entity, &Joints, &Doll, Option<&Walker>, Option<&Gait>, Option<&Fighter>, Option<&Fallen>, Has<Speaking>, &GlobalTransform)>, mut parts: Query<&mut Transform>, book: Res<Book>, time: Res<Time>, cameras: Query<&GlobalTransform, With<EngineCamera>>,
    (mut last, foes): (Local<bevy::platform::collections::HashMap<Entity, [Quat; 13]>>, Query<(), With<Foe>>), players: Query<&Player>,
) {
    let (now, dt) = (time.elapsed_secs(), time.delta_secs());
    let eye = cameras.iter().next().map(|c| c.translation());
    last.retain(|e, _| all.contains(*e));
    for (e, j, d, walker, gait, fighter, fallen, speaks, at) in &all {
        // Far away nobody sees a joint bend, except those who fight.
        if eye.is_some_and(|p| p.distance(at.translation()) > 70.0) && foes.get(e).is_err() { continue; }
        let mut r = [Quat::IDENTITY; 13];
        let mut lift = 0.0;
        let own = e.index_u32() as f32 * 1.7;
        let speed = gait.map_or(0.0, |g| g.velocity.with_y(0.0).length());
        let breath = (now * 1.6 + own).sin();
        r[CHEST] = turn(0.02 * breath, 0.0, 0.0);
        r[HEAD] = turn(-0.02 * breath, 0.12 * (now * 0.37 + own).sin(), 0.0);
        for (k, s) in [(0, -1.0), (1, 1.0)] { r[ARM[k]] = turn(0.03 * breath, 0.0, 0.09 * s); r[FORE[k]] = turn(-0.18, 0.0, 0.0); }
        let grounded = gait.is_none_or(|g| g.grounded);
        if let Some(g) = gait && speed > 0.15 && grounded {
            // One step for about this many metres, longer when faster.
            let long = (0.55 + speed * 0.13).min(1.25);
            let p = g.walked / long * PI;
            let much = (0.3 + speed * 0.13).min(0.95);
            for (k, side) in [(0, 0.0), (1, PI)] {
                let s = (p + side).sin();
                let c = (p + side).cos();
                r[THIGH[k]] = turn(-s * much, 0.0, 0.0);
                r[SHIN[k]] = turn((c.max(0.0) * 1.2 + 0.12) * much * 1.25, 0.0, 0.0);
                r[ARM[k]] = turn(s * much * 0.85, 0.0, if k == 0 { -0.1 } else { 0.1 });
                r[FORE[k]] = turn(-0.25 - (speed * 0.22).min(1.2), 0.0, 0.0);
            }
            lift = -(p * 2.0).cos() * 0.012 * speed.min(4.0) - 0.02 * much;
            r[HIPS] = turn((speed * 0.03).min(0.2), p.sin() * 0.06, 0.0);
            r[CHEST] = turn(0.0, -p.sin() * 0.14, 0.0);
        } else if !grounded {
            r[THIGH[0]] = turn(-0.7, 0.0, 0.0); r[SHIN[0]] = turn(1.0, 0.0, 0.0); r[THIGH[1]] = turn(-0.15, 0.0, 0.0); r[SHIN[1]] = turn(0.5, 0.0, 0.0);
            r[ARM[0]] = turn(-0.4, 0.0, -0.7); r[ARM[1]] = turn(-0.4, 0.0, 0.7);
        }
        if let Some(g) = gait { match g.going {
            Going::Foot => {}
            Going::Ladder(_) | Going::Wall(_) => {
                let p = g.walked * 5.2;
                for (k, side) in [(0, 0.0), (1, PI)] { let s = (p + side).sin(); r[ARM[k]] = turn(-2.35 - s * 0.45, 0.0, if k == 0 { 0.12 } else { -0.12 }); r[FORE[k]] = turn(-0.75 + s * 0.45, 0.0, 0.0); r[THIGH[k]] = turn(-0.85 + s * 0.5, 0.0, 0.0); r[SHIN[k]] = turn(1.35 - s * 0.45, 0.0, 0.0); }
                r[HEAD] = turn(-0.35, 0.0, 0.0);
            }
            Going::Rise(_, _, at, _) => { for k in 0..2 { let s = if k == 0 { 1.0 } else { -1.0 }; r[ARM[k]] = turn(-2.7 + at * 2.6, 0.0, 0.15 * s); r[FORE[k]] = turn(-0.2 - at * 0.5, 0.0, 0.0); } r[THIGH[0]] = turn(-1.3 * at, 0.0, 0.0); r[SHIN[0]] = turn(1.6 * at, 0.0, 0.0); r[CHEST] = turn(0.35, 0.0, 0.0); }
            Going::Swim => {
                let fast = (g.velocity.length() / 1.5).min(1.0);
                let p = now * 2.0 + g.walked * 2.2 + own;
                let dive = (g.velocity.y / g.velocity.length().max(0.5)).clamp(-1.0, 1.0);
                // Flat in the water when moving, upright when resting.
                r[HIPS] = turn((1.25 - dive * 0.9) * fast, 0.0, 0.0); lift = -0.25 * fast + 0.03 * (now * 1.4 + own).sin();
                let (reach, out) = (0.5 + 0.5 * p.sin(), 0.5 - 0.5 * p.cos());
                for (k, s) in [(0, -1.0), (1, 1.0)] {
                    r[ARM[k]] = turn(-2.9 + reach * 1.7 * fast + (1.0 - fast) * 1.6, 0.0, s * (0.2 + out * 0.9)); r[FORE[k]] = turn(-0.3 - reach * 0.7, 0.0, 0.0);
                    let kick = (p + if k == 0 { 0.0 } else { PI * (1.0 - fast * 0.8) }).sin(); r[THIGH[k]] = turn(-0.35 - 0.3 * kick, 0.0, s * 0.15); r[SHIN[k]] = turn(0.75 + 0.55 * kick, 0.0, 0.0);
                }
                r[HEAD] = turn(-0.8 * fast, 0.0, 0.0);
            }
            Going::Glide => { for (k, s) in [(0, 1.0), (1, -1.0)] { r[ARM[k]] = turn(-3.0, 0.0, 0.12 * s); r[FORE[k]] = turn(-0.12, 0.0, 0.0); r[THIGH[k]] = turn(0.3 + 0.06 * (now * 2.0 + k as f32).sin(), 0.0, 0.0); r[SHIN[k]] = turn(0.45, 0.0, 0.0); } r[CHEST] = turn(0.12, 0.0, 0.0); }
            Going::Ride(_) => { for (k, s) in [(0, -1.0), (1, 1.0)] { r[THIGH[k]] = turn(-1.25, 0.0, 0.32 * s); r[SHIN[k]] = turn(1.2, 0.0, 0.0); r[ARM[k]] = turn(-0.85, 0.0, 0.0); r[FORE[k]] = turn(-0.55, 0.0, 0.0); } }
        } }
        if gait.is_some_and(|g| g.crouched) {
            for k in 0..2 { r[THIGH[k]] = turn(-1.25, 0.0, 0.0) * r[THIGH[k]]; r[SHIN[k]] = turn(1.75, 0.0, 0.0); }
            lift -= 0.33; r[CHEST] = turn(0.5, 0.0, 0.0) * r[CHEST]; r[HEAD] = turn(-0.4, 0.0, 0.0);
        }
        if d.kind == Kind::Brute { r[CHEST] = r[CHEST] * turn(0.22, 0.0, 0.0); r[HEAD] = r[HEAD] * turn(-0.2, 0.0, 0.0); }
        if speaks { let s = (now * 3.1 + own).sin(); r[ARM[0]] = turn(-0.5 - 0.2 * s, 0.0, -0.2); r[FORE[0]] = turn(-1.2 + 0.25 * (now * 4.3).sin(), 0.3 * s, 0.0); r[HEAD] = turn(0.06 * (now * 5.0).sin(), 0.05 * s, 0.0); }
        let mut quick = false;
        if let Some(f) = fighter.filter(|_| fallen.is_none()) {
            let w = f.with(&book);
            let item = book.item(&f.weapon);
            let up = f.aim.y.clamp(-1.0, 1.0).asin();
            let ready = item.is_some() && (f.rest < 4.0 || f.guard || foes.get(e).is_ok() && f.rest < 6.0) || players.get(e).is_ok_and(|p| p.near);
            if item.is_some_and(|i| i.shape.aims()) {
                if ready || f.reloading > 0.0 {
                    let kick = (-f.kick * 10.0).exp() * 0.25;
                    let low = if f.reloading > 0.0 { 0.5 } else { 0.0 };
                    r[ARM[0]] = turn(-1.45 - up - kick + low, 0.0, 0.12); r[FORE[0]] = turn(-0.12 - kick, 0.0, 0.0); r[HAND[0]] = Quat::IDENTITY;
                    if item.is_some_and(|i| i.shape != crate::wares::Ware::Pistol) { r[ARM[1]] = turn(-1.25 - up + low, -0.45, -0.3); r[FORE[1]] = turn(-0.5, 0.0, 0.0); }
                    r[HEAD] = turn(-up * 0.6, 0.0, 0.0);
                }
            } else {
                if ready && f.swing.is_none() { r[ARM[0]] = turn(-0.45, 0.0, -0.2); r[FORE[0]] = turn(-1.1, 0.0, 0.0); }
                if f.guard { r[ARM[1]] = turn(-0.95, -0.35, -0.1); r[FORE[1]] = turn(-1.15, 0.0, -0.3); if f.shield <= 0.0 { r[ARM[0]] = turn(-1.1, 0.0, 0.5); r[FORE[0]] = turn(-1.2, 0.0, 0.0); } }
                if f.swing.is_some() {
                    quick = true;
                    let (back, cut, rest) = stages(f, &w);
                    let stab = w.angle < 45.0 || item.is_none();
                    let over = f.blow % 3 == 2;
                    let arm = if item.is_none() && f.blow % 2 == 1 { 1 } else { 0 };
                    let m = if arm == 0 { 1.0 } else { -1.0 };
                    let (a0, a1, f0, f1, t0, t1) = if stab { (turn(0.5, 0.0, -0.2 * m), turn(-1.5 - up, 0.0, 0.15 * m), turn(-1.9, 0.0, 0.0), turn(-0.05, 0.0, 0.0), 0.4 * m, -0.35 * m) } else if over { (turn(-2.9, 0.0, -0.1), turn(-0.7 - up * 0.5, 0.0, 0.1), turn(-1.0, 0.0, 0.0), turn(-0.15, 0.0, 0.0), 0.15, -0.1) } else if f.blow % 2 == 0 { (turn(-1.5, 0.0, -1.5), turn(-1.2 - up * 0.5, 0.0, 0.75), turn(-1.2, 0.0, 0.0), turn(-0.2, 0.0, 0.0), 0.6, -0.6) } else { (turn(-1.3, 0.0, 0.9), turn(-1.3 - up * 0.5, 0.0, -1.1), turn(-1.4, 0.0, 0.0), turn(-0.2, 0.0, 0.0), -0.6, 0.5) };
                    let mix = |q: Quat, a: Quat, b: Quat| q.slerp(a, back).slerp(b, cut).slerp(q, rest);
                    r[ARM[arm]] = mix(r[ARM[arm]], a0, a1);
                    r[FORE[arm]] = mix(r[FORE[arm]], f0, f1);
                    r[CHEST] = mix(r[CHEST], turn(-0.12, -t0, 0.0), turn(0.28, -t1, 0.0));
                }
            }
            if f.stun > 0.0 { let s = (f.stun * 3.0).min(1.0); r[CHEST] = r[CHEST].slerp(turn(-0.45, 0.25, 0.0), s); r[HEAD] = r[HEAD].slerp(turn(-0.35, 0.0, 0.2), s); quick = true; }
        }
        if let Some(f) = fallen {
            let t = (f.age / 0.7).min(1.0);
            let s = t * t;
            for q in &mut r { *q = Quat::IDENTITY; }
            r[THIGH[0]] = turn(-0.5 * (1.0 - (t - 0.5).abs() * 2.0) - 0.1, 0.0, -0.12); r[SHIN[0]] = turn(0.5, 0.0, 0.0); r[THIGH[1]] = turn(0.05, 0.0, 0.2); r[SHIN[1]] = turn(0.15, 0.0, 0.0);
            r[ARM[0]] = turn(-0.4 * s, 0.0, -1.2 * s); r[ARM[1]] = turn(0.2 * s, 0.0, 0.8 * s); r[FORE[0]] = turn(-0.4, 0.0, 0.0); r[FORE[1]] = turn(-0.7, 0.0, 0.0); r[HEAD] = turn(-0.1, 0.4 * s, 0.0);
            // Away from the blow, whichever way it looked.
            let local = at.rotation().inverse() * f.away;
            r[HIPS] = Quat::from_axis_angle(Vec3::Y.cross(local).normalize_or(Vec3::NEG_X), s * PI * 0.48);
            lift = -0.8 * s;
            quick = true;
        }
        let ease = if dt <= 0.0 { 1.0 } else { 1.0 - (-dt * if quick { 32.0 } else { 14.0 }).exp() };
        let old = last.entry(e).or_insert(r);
        let tall = walker.map_or(1.75, |w| w.height) / 1.75;
        for i in 0..13 {
            old[i] = old[i].slerp(r[i], ease);
            let Ok(mut t) = parts.get_mut(j.0[i]) else { continue };
            let (_, at) = joint(i, d.kind);
            let want = Transform { translation: if i == HIPS { (at + Vec3::Y * lift) * tall } else { at }, rotation: old[i], scale: if i == HIPS { Vec3::splat(tall) } else { Vec3::ONE } };
            t.set_if_neq(want);
        }
    }
}
/// The player looks like the start, also in the first person's shadow.
fn like_start(mut commands: Commands, players: Query<Entity, Added<Player>>, starts: Query<&Doll, With<PlayerStart>>) { for e in &players { if let Some(d) = starts.iter().next() { commands.entity(e).try_insert(d.clone()); } } }

/// The start shows in the editor who will stand there. In the game it is the player who does.
fn hide_start<const HIDE: bool>(mut starts: Query<&mut Visibility, (With<PlayerStart>, With<Doll>)>) { for mut v in &mut starts { v.set_if_neq(if HIDE { Visibility::Hidden } else { Visibility::Inherited }); } }

pub(crate) struct DollPlugin;
impl Plugin for DollPlugin {
    fn build(&self, app: &mut App) { app.game_component::<Doll>().init_resource::<Book>().init_resource::<Looks>().add_systems(Update, ((like_start, build, pose).chain().after(crate::KitSystems::React), hide_start::<true>.run_if(in_state(Mode::Play)))).add_systems(OnExit(Mode::Play), hide_start::<false>); }
}
