//! More ways to get about than walking: ladders and vines, pulling oneself up on ledges, climbing bare walls, swimming
//! and gliding. Everyone can use ladders and swim; the rest is for a player with `Skills`.
use crate::{KitSystems, lake::Waters, mesh::Builder, player::{Player, PlayerStart}, walker::{Gait, Steer, Walker}, wares::ends};
use avian3d::prelude::*;
use bevy::prelude::*;
use std::time::Duration;
use stillwood::prelude::*;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Rungs { #[default] Wood, Metal, Vines, /** Nothing to see: for a model or a wall of your own. */ None }

/// Something to climb. It stands on the object's place and is climbed from its +Z side.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Ladder { pub height: f32, pub width: f32, pub look: Rungs, pub color: Color }
impl Default for Ladder { fn default() -> Self { Self { height: 4.0, width: 0.6, look: Rungs::Wood, color: Color::srgb(0.45, 0.31, 0.18) } } }

/// Air that rises and carries those who glide.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Updraft { pub size: Vec3, /** Metres per second. */ pub speed: f32 }
impl Default for Updraft { fn default() -> Self { Self { size: Vec3::new(5.0, 16.0, 5.0), speed: 5.0 } } }

/// What the player can do besides walking. On the player start.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Skills {
    /// Pull oneself up where the hands reach the top, from a jump.
    pub ledges: bool,
    /// Climb any steep wall.
    pub walls: bool,
    /// Jump again in the air to glide.
    pub glide: bool,
    /// Seconds of climbing walls and gliding before a rest on the ground. 0 has no end.
    pub stamina: f32,
    /// Seconds without air. 0 has no end.
    pub breath: f32,
}
impl Default for Skills { fn default() -> Self { Self { ledges: true, walls: false, glide: true, stamina: 14.0, breath: 25.0 } } }

/// The way someone gets about just now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Going {
    #[default]
    Foot,
    Ladder(Entity),
    /// On a bare wall that faces this way.
    Wall(Vec3),
    Swim,
    Glide,
    /// Onto something, or down onto a ladder: from, to, share of the way, seconds.
    Rise(Vec3, Vec3, f32, f32),
    /// Sits on this.
    Ride(Entity),
}
impl Going {
    /// Hands and feet are busy.
    pub fn busy(self) -> bool { !matches!(self, Self::Foot | Self::Swim | Self::Glide) }
}

/// What there is around those who move.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Around<'w, 's> {
    waters: Waters<'w, 's>,
    ladders: Query<'w, 's, (Entity, &'static Ladder, &'static GlobalTransform)>,
    drafts: Query<'w, 's, (&'static Updraft, &'static GlobalTransform)>,
    skills: Query<'w, 's, &'static Skills>,
}
impl Around<'_, '_> {
    /// How fast the air rises here, where it does.
    fn lift(&self, p: Vec3) -> Option<f32> {
        self.drafts.iter().filter(|(d, t)| { let q = t.affine().inverse().transform_point3(p); q.x.abs() < d.size.x * 0.5 && q.z.abs() < d.size.z * 0.5 && q.y > 0.0 && q.y < d.size.y }).map(|(d, _)| d.speed).reduce(f32::max)
    }
}

fn smooth(x: f32) -> f32 { let x = x.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) }

struct Me<'a, 'w, 's> { slide: &'a MoveAndSlide<'w, 's>, others: SpatialQueryFilter, walker: &'a Walker }
impl Me<'_, '_, '_> {
    fn free(&self, feet: Vec3) -> bool { let w = self.walker; self.slide.spatial_query.shape_intersections(&w.capsule(w.height - 0.04), feet + Vec3::Y * (w.height * 0.5 + 0.03), Quat::IDENTITY, &self.others).is_empty() }
    fn ray(&self, from: Vec3, way: Dir3, far: f32) -> Option<RayHitData> { self.slide.spatial_query.cast_ray(from, way, far, true, &self.others) }
    /// A place to stand between these heights, just ahead.
    fn ledge(&self, feet: Vec3, ahead: Vec3, low: f32, high: f32) -> Option<Vec3> {
        let (w, ahead) = (self.walker, Dir3::new(ahead.with_y(0.0)).ok()?);
        let top = feet + ahead * (w.radius + 0.28) + Vec3::Y * (high + 0.1);
        let hit = self.ray(top, Dir3::NEG_Y, high + 0.1 - low).filter(|h| h.distance > 0.01 && h.normal.y > 0.75)?;
        let to = top - Vec3::Y * (hit.distance - 0.02) + ahead * 0.06;
        // A wall in front, room to stand on it, and nothing over the head on the way up.
        let wall = self.ray(Vec3::new(feet.x, to.y - 0.12, feet.z), ahead, w.radius + 0.4).is_some();
        let over = self.ray(feet + Vec3::Y * w.height * 0.5, Dir3::Y, to.y - feet.y + w.height * 0.45).is_none();
        (wall && over && self.free(to)).then_some(to)
    }
    fn go(&self, feet: Vec3, speed: Vec3, dt: f32) -> (Vec3, Vec3) {
        let (w, up) = (self.walker, Vec3::Y * (self.walker.height * 0.5 + 0.015));
        let out = self.slide.move_and_slide(&w.capsule(w.height), feet + up, Quat::IDENTITY, speed, Duration::from_secs_f32(dt), &MoveAndSlideConfig { skin_width: 0.009, ..default() }, &self.others, |_| MoveAndSlideHitResponse::Accept);
        (out.position - up, out.projected_velocity)
    }
    /// How far down there is ground, up to so many metres.
    fn ground(&self, feet: Vec3, far: f32) -> Option<f32> { self.ray(feet + Vec3::Y * 0.3, Dir3::NEG_Y, far + 0.3).map(|h| h.distance - 0.3) }
}

fn face(place: &mut Transform, way: Vec3, dt: f32) { if way.with_y(0.0).length() > 0.01 { place.rotation = place.rotation.slerp(Quat::from_rotation_y(way.x.atan2(way.z)), 1.0 - (-12.0 * dt).exp()); } }

/// Moves those who do not walk. False when they do.
pub(crate) fn special(around: &Around, slide: &MoveAndSlide, (me, walker): (Entity, &Walker), steer: &mut Steer, gait: &mut Gait, place: &mut Transform, dt: f32) -> bool {
    if matches!(gait.going, Going::Ride(_)) { return true; }
    let skills = around.skills.get(me).ok();
    let who = Me { slide, others: SpatialQueryFilter::from_excluded_entities([me]), walker };
    let (feet, tall) = (place.translation, walker.height);
    let wish = steer.direction.clamp_length_max(1.0);
    let flat = wish.with_y(0.0);
    let leave = |gait: &mut Gait, speed: Vec3| { gait.going = Going::Foot; gait.velocity = speed; gait.air = 1.0; gait.grounded = false; gait.floor = None; };
    let tires = skills.filter(|s| s.stamina > 0.0).map(|s| s.stamina);
    if gait.grounded { gait.tired = (gait.tired - dt * 5.0).max(0.0); }
    let water = around.waters.at(feet + Vec3::Y * tall * 0.5);
    // Air counts from the mouth.
    if water.is_some_and(|w| w.0 > feet.y + tall * 0.9) { gait.under += dt; } else { gait.under = (gait.under - dt * 8.0).max(0.0); }

    match gait.going {
        Going::Rise(from, to, at, long) => {
            let at = at + dt / long.max(0.05);
            // Up before over, or over before down.
            let (up, over) = (smooth(at * 1.6), smooth((at - 0.4) / 0.6));
            let (up, over) = if to.y >= from.y { (up, over) } else { (over, up) };
            place.translation = from.lerp(to, over).with_y(from.y + (to.y - from.y) * up);
            face(place, if to.y >= from.y { to - from } else { from - to }, dt);
            (gait.velocity, gait.grounded, gait.floor) = (Vec3::ZERO, false, None);
            gait.going = Going::Rise(from, to, at, long);
            if at >= 1.0 { gait.going = Going::Foot; gait.air = 0.0; }
            true
        }
        Going::Ladder(e) => {
            let Ok((_, l, t)) = around.ladders.get(e) else { gait.going = Going::Foot; return false };
            let out = (t.rotation() * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
            if std::mem::take(&mut steer.jump) { leave(gait, out * 2.6 + Vec3::Y * 1.8); return true; }
            let q = t.affine().inverse().transform_point3(feet);
            let dy = steer.climb * walker.speed * if steer.run { 1.5 } else { 0.85 };
            let mut y = q.y + dy * dt;
            let want = |y: f32| t.transform_point(Vec3::new(0.0, y, 0.0)) + out * (walker.radius + 0.1);
            if dy > 0.0 {
                if y > l.height - (tall * 0.55).min(l.height * 0.5) {
                    let top = t.transform_point(Vec3::Y * l.height) - out * (walker.radius + 0.25) + Vec3::Y * 0.03;
                    // Down onto the floor behind it, if that is a little lower or higher.
                    let top = who.ray(top + Vec3::Y * 0.6, Dir3::NEG_Y, 1.4).map_or(top, |h| top + Vec3::Y * (0.62 - h.distance));
                    if who.free(top) { gait.going = Going::Rise(feet, top, 0.0, 0.7); return true; }
                    y = q.y.min(l.height - 0.2);
                }
                if who.ray(feet + Vec3::Y * tall * 0.5, Dir3::Y, tall * 0.52 + dy * dt).is_some_and(|h| h.entity != e) { y = q.y; }
            } else if dy < 0.0 && (y < 0.0 || who.ground(feet, 0.06).is_some()) { leave(gait, Vec3::ZERO); return true; }
            place.translation = feet.lerp(want(y), 1.0 - (-14.0 * dt).exp()).with_y(want(y).y);
            face(place, -out, dt);
            gait.walked += (y - q.y).abs();
            (gait.velocity, gait.grounded, gait.floor, gait.crouched) = (Vec3::Y * dy, false, None, false);
            true
        }
        Going::Wall(n) => {
            gait.tired += dt;
            if tires.is_some_and(|t| gait.tired > t) { leave(gait, n * 1.5); return true; }
            if std::mem::take(&mut steer.jump) { leave(gait, n * 3.0 + Vec3::Y * 3.0); return true; }
            let chest = Vec3::Y * tall * 0.6;
            let Some(hit) = Dir3::new(-n).ok().and_then(|d| who.ray(feet + chest, d, walker.radius + 0.6)) else {
                if let Some(to) = who.ledge(feet, -n, 0.0, tall) { gait.going = Going::Rise(feet, to, 0.0, 0.7); } else { leave(gait, Vec3::ZERO); }
                return true;
            };
            let n = hit.normal.with_y(0.0).normalize_or(n);
            if steer.climb > 0.2 && let Some(to) = who.ledge(feet, -n, tall * 0.4, tall * 1.1) { gait.going = Going::Rise(feet, to, 0.0, 0.75); return true; }
            let speed = Vec3::Y * steer.climb * walker.speed * 0.75 + (-n).cross(Vec3::Y) * steer.side * walker.speed * 0.65;
            let at = feet + chest - n * hit.distance;
            let to = at + n * (walker.radius + 0.07) - chest + speed * dt;
            if who.free(to) { gait.walked += speed.length() * dt; place.translation = to; }
            if steer.climb < 0.0 && who.ground(feet, 0.08).is_some() { leave(gait, Vec3::ZERO); return true; }
            face(place, -n, dt);
            (gait.going, gait.velocity, gait.grounded, gait.floor, gait.crouched) = (Going::Wall(n), speed, false, None, false);
            true
        }
        Going::Swim => {
            let ground = who.ground(feet, 0.1);
            let Some((top, current)) = water.filter(|w| w.0 - feet.y > tall * if ground.is_some() { 0.68 } else { 0.4 }) else { gait.going = Going::Foot; gait.air = 0.0; return false };
            let speed = walker.speed * if steer.run { 1.6 } else { 0.95 };
            let mut want = wish * speed + Vec3::Y * steer.lift * speed * 0.8;
            // Without a wish up or down one comes to rest with the head out of the water, unless far below.
            let rest = top - tall * 0.84;
            if want.y.abs() < 0.2 && feet.y > rest - tall * 0.7 { want.y = ((rest - feet.y) * 2.5).clamp(-1.0, 1.0); }
            let mut v = gait.velocity.lerp(want + current, 1.0 - (-dt * 3.5).exp());
            v.y = v.y.min(((rest + 0.06 - feet.y) / dt).max(0.0));
            let (to, after) = who.go(feet, v, dt);
            let jump = std::mem::take(&mut steer.jump);
            let stuck = (to - feet).with_y(0.0).dot(flat) < flat.length() * speed * dt * 0.4;
            if flat.length() > 0.3 && (stuck || jump) && feet.y > rest - 0.5 && let Some(up) = who.ledge(feet, flat, 0.2, tall * 0.84 + 0.75) { gait.going = Going::Rise(feet, up, 0.0, 0.7); return true; }
            place.translation = to;
            gait.walked += (to - feet).length();
            (gait.velocity, gait.grounded, gait.floor, gait.crouched) = (after, false, None, false);
            true
        }
        Going::Glide => {
            gait.tired += dt * 0.6;
            let lift = around.lift(feet).unwrap_or(-1.5);
            if std::mem::take(&mut steer.jump) || tires.is_some_and(|t| gait.tired > t) || water.is_some_and(|w| w.0 > feet.y + 0.2) || who.ground(feet, 0.08).is_some() && lift < 0.0 { gait.going = Going::Foot; gait.air = 1.0; return false; }
            let ahead = place.rotation * Vec3::Z;
            let want = (flat * 6.5 + ahead * 1.5).with_y(lift);
            let v = gait.velocity.lerp(want, 1.0 - (-dt * 1.8).exp());
            let (to, after) = who.go(feet, v, dt);
            place.translation = to;
            (gait.velocity, gait.grounded, gait.floor) = (after, false, None);
            true
        }
        Going::Ride(_) => true,
        Going::Foot => {
            if water.is_some_and(|w| w.0 - feet.y > tall * 0.74) { gait.going = Going::Swim; gait.velocity.y *= 0.35; gait.landed = None; return true; }
            let eager = flat.length() > 0.3;
            for (e, l, t) in &around.ladders {
                let q = t.affine().inverse().transform_point3(feet);
                if q.x.abs() > l.width * 0.5 + 0.2 || !eager { continue; }
                let out = (t.rotation() * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
                let toward = flat.normalize().dot(out);
                if toward < -0.5 && q.y > -0.4 && q.y < l.height - 0.5 && (0.0..walker.radius + 0.55).contains(&q.z) { gait.going = Going::Ladder(e); return true; }
                // From above, backwards onto it.
                if toward > 0.5 && gait.grounded && (q.y - l.height).abs() < 0.45 && (-1.0..0.3).contains(&q.z) && l.height > tall {
                    gait.going = Going::Rise(feet, t.transform_point(Vec3::Y * (l.height - tall * 0.62)) + out * (walker.radius + 0.1), 0.0, 0.8);
                    return true;
                }
            }
            let Some(s) = skills else { return false };
            if gait.grounded { return false; }
            if s.ledges && eager && gait.velocity.y < 2.6 && let Some(to) = who.ledge(feet, flat, 0.3, tall * 1.05) { let far = to.y - feet.y; gait.going = Going::Rise(feet, to, 0.0, 0.3 + far * 0.22); return true; }
            let rested = tires.is_none_or(|t| gait.tired < t * 0.85);
            if s.walls && eager && rested && let Ok(d) = Dir3::new(flat) && let Some(h) = who.ray(feet + Vec3::Y * tall * 0.6, d, walker.radius + 0.25) && h.normal.y.abs() < 0.4 && h.normal.dot(*d) < -0.6 { gait.going = Going::Wall(h.normal.with_y(0.0).normalize()); return true; }
            if s.glide && rested && steer.jump && gait.air > 0.15 && who.ground(feet, if around.lift(feet).is_some() { 0.2 } else { 1.0 }).is_none() { steer.jump = false; gait.going = Going::Glide; return true; }
            false
        }
    }
}

/// Built by this module, and made again with what it belongs to.
#[derive(Component)]
struct Built;

fn build_ladder(l: &Ladder) -> Builder {
    let (mut b, v, w, h) = (Builder::default(), Vec3::new, l.width * 0.5, l.height);
    match l.look {
        Rungs::Wood | Rungs::Metal => {
            let r = if l.look == Rungs::Wood { 0.035 } else { 0.02 };
            for s in [-1.0, 1.0] { b.stick(v(w * s, 0.0, 0.0), v(w * s, h + 0.25, 0.0), Vec2::splat(r * 2.0), Vec3::Z, l.color); }
            let n = (h / 0.3).round().max(1.0);
            for i in 0..n as u32 { let y = (i as f32 + 0.6) * h / n; ends(&mut b, &[v(-w, y, 0.0), v(w, y, 0.0)], &[r * 0.75, r * 0.75], 6, l.color); }
        }
        Rungs::Vines => for i in 0..(l.width / 0.16).ceil().max(2.0) as u32 {
            let r = |k: u32| crate::sheet::chance(i, k, 31);
            let x = (i as f32 + 0.5) / (l.width / 0.16).ceil().max(2.0) * l.width - w;
            let low = h * r(1) * 0.12;
            let line: Vec<Vec3> = (0..=12).map(|k| { let y = low + (h - low) * k as f32 / 12.0; v(x + (y * 2.1 + r(2) * 9.0).sin() * 0.05, y, 0.03 + (y * 1.7 + r(3) * 9.0).cos() * 0.025) }).collect();
            b.tube(&line, |_| 0.014, 5, false, l.color);
            for k in 0..(h * 5.0) as u32 { let y = low + (h - low) * (k as f32 + r(k + 9)) / (h * 5.0); let a = r(k + 40) * 6.3; let at = v(x + a.sin() * 0.07, y, 0.05 + r(k + 70) * 0.05); b.boxed(Transform::from_translation(at).with_rotation(Quat::from_euler(EulerRot::YXZ, a, 0.6, 0.0)), v(0.07, 0.006, 0.1), l.color.mix(&Color::srgb(0.2, 0.42, 0.12), 0.75).lighter(r(k + 5) * 0.06)); }
        },
        Rungs::None => {}
    }
    b
}
fn show(mut commands: Commands, all: Query<(Entity, &Ladder), Changed<Ladder>>, mut gone: RemovedComponents<Ladder>, children: Query<&Children>, built: Query<(), With<Built>>, (mut looks, mut meshes, mut materials): (ResMut<crate::items::Looks>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>)) {
    for e in all.iter().map(|a| a.0).chain(gone.read()) { for c in children.get(e).into_iter().flatten() { if built.contains(*c) { commands.entity(*c).try_despawn(); } } }
    for (e, l) in &all {
        let b = build_ladder(l);
        if !b.is_empty() { commands.spawn((Built, ChildOf(e), Mesh3d(meshes.add(b.mesh())), MeshMaterial3d(crate::items::paint(&mut looks, &mut materials)), Transform::default())); }
    }
}

/// The cloth over those who glide.
#[derive(Component)]
struct Wing;
fn wings(mut commands: Commands, all: Query<(Entity, &Gait, &Walker)>, wings: Query<(Entity, &ChildOf), With<Wing>>, (mut looks, mut meshes, mut materials, mut made): (ResMut<crate::items::Looks>, ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, Local<Option<Handle<Mesh>>>)) {
    for (w, of) in &wings { if all.get(of.0).is_ok_and(|a| a.1.going != Going::Glide) { commands.entity(w).try_despawn(); } }
    for (e, gait, walker) in &all {
        if gait.going != Going::Glide || wings.iter().any(|w| w.1.0 == e) { continue; }
        let mesh = made.get_or_insert_with(|| {
            let (mut b, v) = (Builder::default(), Vec3::new);
            let (red, sand) = (Color::srgb(0.62, 0.2, 0.14), Color::srgb(0.85, 0.74, 0.52));
            // A bent sail, seen from both sides.
            for flip in [false, true] {
                let rows: Vec<Vec<Vec3>> = (0..=4).map(|r| { let z = 0.55 - r as f32 * 0.3; let wide = 1.55 - (r as f32 - 1.0).abs() * 0.16; (0..=10).map(|c| { let x = (c as f32 / 5.0 - 1.0) * if flip { -1.0 } else { 1.0 }; v(-x * wide, 0.42 - x * x * 0.42 - (r as f32 * 0.03), -z + x.abs() * 0.25) }).collect() }).collect();
                b.sheet(&rows, |_, _| Vec2::ZERO, |_, c| if (c + 1) / 2 % 2 == 0 { red } else { sand }, false);
            }
            let wood = Color::srgb(0.35, 0.24, 0.14);
            for s in [-1.0, 1.0] { b.stick(v(0.24 * s, -0.1, 0.0), v(0.7 * s, 0.33, 0.1), Vec2::splat(0.025), Vec3::Z, wood); }
            b.stick(v(-0.32, -0.1, 0.0), v(0.32, -0.1, 0.0), Vec2::splat(0.03), Vec3::Z, wood);
            meshes.add(b.mesh())
        }).clone();
        commands.spawn((Wing, ChildOf(e), Mesh3d(mesh), MeshMaterial3d(crate::items::paint(&mut looks, &mut materials)), Transform::from_xyz(0.0, walker.height * 1.17, 0.05)));
    }
}

fn like_start(mut commands: Commands, players: Query<Entity, Added<Player>>, starts: Query<&Skills, With<PlayerStart>>) { for e in &players { if let Some(s) = starts.iter().next() { commands.entity(e).try_insert(s.clone()); } } }

/// Without air one does not last long.
fn drown(mut all: Query<(&Skills, &Gait, &mut crate::logic::Health)>, time: Res<Time>) { for (s, g, mut h) in &mut all { if s.breath > 0.0 && g.under > s.breath && h.points > 0.0 { h.points -= h.most * 0.15 * time.delta_secs(); } } }

/// How much strength or air is left.
#[derive(Component)]
struct Left;
fn left(mut commands: Commands, players: Query<(&Skills, &Gait), With<Player>>, bars: Query<(Entity, &Children), With<Left>>, mut nodes: Query<(&mut Node, &mut BackgroundColor)>) {
    let shown = players.iter().next().and_then(|(s, g)| if g.under > 0.5 && s.breath > 0.0 { Some((1.0 - g.under / s.breath, Color::srgb(0.35, 0.7, 0.95))) } else if g.tired > 0.1 && s.stamina > 0.0 { Some((1.0 - g.tired / s.stamina, Color::srgb(0.45, 0.8, 0.35))) } else { None });
    match (shown, bars.iter().next()) {
        (Some((part, color)), Some((_, c))) => if let Ok((mut n, mut b)) = nodes.get_mut(c[0]) { n.width = percent(part.clamp(0.0, 1.0) * 100.0); b.set_if_neq(BackgroundColor(color)); },
        (Some(_), None) => { commands.spawn((Left, DespawnOnExit(Mode::Play), Node { position_type: PositionType::Absolute, left: percent(50), margin: UiRect::left(px(-80)), bottom: percent(8), width: px(160), height: px(6), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)), children![(Node { height: percent(100), ..default() }, BackgroundColor(Color::WHITE))])); }
        (None, Some((e, _))) => commands.entity(e).despawn(),
        _ => {}
    }
}

fn marks(mut gizmos: Gizmos, drafts: Query<(&Updraft, &GlobalTransform)>, ladders: Query<(&Ladder, &GlobalTransform)>, time: Res<Time<bevy::time::Real>>) {
    let c = Color::srgba(0.6, 0.9, 1.0, 0.7);
    for (d, t) in &drafts {
        gizmos.cube(t.mul_transform(Transform::from_xyz(0.0, d.size.y * 0.5, 0.0).with_scale(d.size)), c);
        for i in 0..5 { let y = ((time.elapsed_secs() * d.speed / d.size.y.max(0.1) + i as f32 / 5.0).fract()) * d.size.y; let p = t.transform_point(Vec3::new((i as f32 / 4.0 - 0.5) * d.size.x * 0.7, y, 0.0)); gizmos.arrow(p, p + Vec3::Y * 0.8, c); }
    }
    for (l, t) in ladders.iter().filter(|l| l.0.look == Rungs::None) { gizmos.cube(t.mul_transform(Transform::from_xyz(0.0, l.height * 0.5, 0.05).with_scale(Vec3::new(l.width, l.height, 0.1))), c); }
}

pub(crate) struct MovesPlugin { pub game: bool }
impl Plugin for MovesPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Ladder>().add_systems(Update, show);
        if !self.game { return; }
        app.game_component::<Updraft>().game_component::<Skills>()
            .add_systems(Update, (like_start.in_set(KitSystems::Prepare).after(crate::player::arrive), (drown.before(crate::logic::die), wings).in_set(KitSystems::React), left.run_if(in_state(Mode::Play))));
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}
