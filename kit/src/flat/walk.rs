//! Figures in flat levels: they run and jump when seen from the side, or walk in all directions when seen from above.
//! A `Hero` obeys the player, a `Critter` its instincts.
use super::{FlatView, Picture, Pose, tiles::Ledge};
use crate::{KitSystems, input::Controls, logic::{Died, Health}};
use avian3d::{character_controller::move_and_slide::DepenetrationConfig, prelude::*};
use bevy::prelude::*;
use stillwood::prelude::*;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Seen {
    /// Left, right and jumping.
    #[default]
    Side,
    /// In all directions, without falling.
    Above,
}

/// Moves over solid tiles and bodies. The middle is the object's place.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility, Wish, Stride)]
pub struct Walk2d {
    pub seen: Seen,
    /// Of the body, usually a little smaller than its picture.
    pub size: Vec2,
    /// Tiles per second, if a tile is 1 large.
    pub speed: f32,
    /// How high a jump goes.
    pub jump: f32,
    /// More jumps in the air.
    pub air_jumps: u32,
    /// Steps up to this height are climbed without a jump.
    pub step: f32,
    /// How fast it falls at most.
    pub fall: f32,
}
impl Default for Walk2d { fn default() -> Self { Self { seen: Seen::Side, size: Vec2::new(0.7, 0.9), speed: 6.0, jump: 3.3, air_jumps: 0, step: 0.3, fall: 18.0 } } }

/// Obeys the player: the controls `left`, `right`, `forward`, `back`, `jump` and `use`.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Walk2d, Health)]
pub struct Hero {
    /// How far away things can be used.
    pub reach: f32,
    /// Seconds without harm after being hurt.
    pub safe: f32,
}
impl Default for Hero { fn default() -> Self { Self { reach: 1.3, safe: 1.0 } } }

/// Walks to and fro, or after the hero.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Walk2d, Health)]
pub struct Critter {
    /// Turns around at walls and before it would fall. Seen from above it wanders.
    pub roams: bool,
    /// Goes after the hero from this far. 0 never does.
    pub sight: f32,
    /// Taken from the hero's health by a touch.
    pub harm: f32,
    /// Landing on top of it takes this much of its health. 0 does nothing.
    pub stomp: f32,
}
impl Default for Critter { fn default() -> Self { Self { roams: true, sight: 0.0, harm: 25.0, stomp: 100.0 } } }

/// Pictures from the sheet of the same object, one after another.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct Clip { pub first: u32, /** 0 if there are none. */ pub count: u32, pub speed: f32 }
impl Clip { pub const fn new(first: u32, count: u32, speed: f32) -> Self { Self { first, count, speed } } }

/// Which pictures of its sheet a figure shows while it stands, walks and flies. Those of the side look to the right.
/// The ones for up and down are for games seen from above.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Picture)]
pub struct Moves {
    pub stand: Clip,
    pub walk: Clip,
    pub rise: Clip,
    pub fall: Clip,
    pub stand_up: Clip,
    pub walk_up: Clip,
    pub stand_down: Clip,
    pub walk_down: Clip,
    /// Squash at landings and stretch at jumps.
    pub springy: bool,
}
impl Default for Moves {
    fn default() -> Self { let no = Clip::default(); Self { stand: Clip::new(0, 1, 1.0), walk: Clip::new(1, 4, 10.0), rise: no, fall: no, stand_up: no, walk_up: no, stand_down: no, walk_down: no, springy: true } }
}

/// What a figure wants to do. Write this from your own systems to steer it.
#[derive(Component, Clone, Debug, Default)]
pub struct Wish {
    pub go: Vec2,
    /// Taken back once the jump begins.
    pub jump: bool,
    /// The jump goes higher while this holds.
    pub hold: bool,
    /// Through the ledge below.
    pub drop: bool,
}

/// How a figure is moving right now.
#[derive(Component, Clone, Debug)]
pub struct Stride {
    pub velocity: Vec2,
    pub grounded: bool,
    /// Where it looks, at least 1 long along one axis.
    pub face: Vec2,
    /// Stopped by a wall in this frame.
    pub blocked: bool,
    /// Seconds in which nothing can hurt it.
    pub safe: f32,
    /// Seconds in which it does not obey, after being hurt.
    pub stunned: f32,
    air: f32,
    /// Since jump was pressed, so that pressing it just before landing counts.
    asked: f32,
    left: u32,
    floor: Option<(Entity, GlobalTransform)>,
    /// Squashed since, for `Moves::springy`.
    spring: f32,
    age: f32,
    clip: Clip,
}
impl Default for Stride {
    fn default() -> Self { Self { velocity: Vec2::ZERO, grounded: false, face: Vec2::X, blocked: false, safe: 0.0, stunned: 0.0, air: 1.0, asked: 1.0, left: 0, floor: None, spring: 0.0, age: 0.0, clip: Clip::default() } }
}

/// Where a hero begins again.
#[derive(Component, Clone, Copy, Debug)]
pub struct Home(pub Vec3);

const SKIN: f32 = 0.01;

fn embody(mut commands: Commands, new: Query<(Entity, &Walk2d, &Transform, Has<Hero>), Or<(Without<RigidBody>, Changed<Walk2d>)>>) {
    for (e, w, place, hero) in &new {
        let mut e = commands.entity(e);
        e.try_insert((RigidBody::Kinematic, CustomPositionIntegration, Collider::cuboid(w.size.x.max(0.05), w.size.y.max(0.05), 0.8)));
        if hero { e.insert_if_new(Home(place.translation)); }
    }
}
fn rest(mut commands: Commands, all: Query<Entity, With<Walk2d>>) {
    for e in &all {
        crate::physics::strip(&mut commands, e);
        commands.entity(e).try_remove::<Home>().try_insert((Wish::default(), Stride::default()));
    }
}

fn steer(controls: Controls, director: Res<crate::timeline::Director>, mut heroes: Query<(&Walk2d, &mut Wish), With<Hero>>) {
    for (w, mut wish) in &mut heroes {
        if director.cutscene() { *wish = Wish::default(); continue; }
        let go = controls.walk();
        // A thumb is never quite straight.
        wish.go = if w.seen == Seen::Side { Vec2::new(if go.x.abs() < 0.25 { 0.0 } else { go.x }, go.y) } else { go };
        wish.drop = go.y < -0.5 && controls.just_pressed("jump");
        wish.jump |= !wish.drop && controls.just_pressed("jump");
        wish.hold = controls.pressed("jump");
    }
}

fn instinct(
    mut critters: Query<(Entity, &Critter, &Walk2d, &mut Wish, &Stride, &Transform)>, heroes: Query<&Transform, With<Hero>>, all: Query<Entity, With<Walk2d>>, query: SpatialQuery, time: Res<Time>,
) {
    if critters.is_empty() { return; }
    let hero = heroes.iter().next().map(|h| h.translation.xy());
    let others = SpatialQueryFilter::from_excluded_entities(all.iter());
    for (e, c, w, mut wish, s, place) in &mut critters {
        let at = place.translation;
        let seen = hero.filter(|h| c.sight > 0.0 && h.distance(at.xy()) < c.sight);
        if w.seen == Seen::Above {
            wish.go = match seen {
                Some(h) => (h - at.xy()).normalize_or_zero(),
                None if c.roams => {
                    // A new way now and then, each at its own time.
                    let t = time.elapsed_secs() * 0.4 + e.index_u32() as f32 * 0.37;
                    let turn = (t.floor() * 2.4 + e.index_u32() as f32).sin() * 40.0;
                    if t.fract() < 0.4 { Vec2::ZERO } else { Vec2::from_angle(turn) * 0.5 }
                }
                None => Vec2::ZERO,
            };
            continue;
        }
        let mut way = s.face.x.signum();
        if let Some(h) = seen { if (h.x - at.x).abs() > 0.2 { way = (h.x - at.x).signum(); } } else if !c.roams { wish.go = Vec2::ZERO; continue; }
        // Look before the feet.
        let edge = at + Vec3::new(way * (w.size.x * 0.5 + 0.1), -w.size.y * 0.5 + 0.05, 0.0);
        let safe = !s.grounded || query.cast_ray(edge, Dir3::NEG_Y, w.step + 0.3, true, &others).is_some();
        if seen.is_some() { wish.go.x = if safe { way } else { 0.0 }; if s.blocked && s.grounded { wish.jump = w.jump > 0.0; } } else {
            if s.blocked || !safe { way = -way; }
            wish.go.x = way;
        }
    }
}

fn walk(
    slide: MoveAndSlide, time: Res<Time>, gravity: Res<Gravity>, all: Query<Entity, With<Walk2d>>,
    mut walkers: Query<(&Walk2d, &mut Wish, &mut Stride, &mut Transform)>,
    (places, ledges): (Query<&GlobalTransform, Without<Walk2d>>, Query<&ColliderAabb, With<Ledge>>),
    mut loose: Query<(&mut LinearVelocity, &RigidBody), Without<Walk2d>>,
) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 { return; }
    // Figures pass through each other; touching is for `touch`.
    let others = SpatialQueryFilter::from_excluded_entities(all.iter());
    let query = &slide.spatial_query;
    for (w, mut wish, mut s, mut place) in &mut walkers {
        let size = w.size.max(Vec2::splat(0.05));
        let (shape, z) = (Collider::cuboid(size.x, size.y, 0.8), place.translation.z);
        let mut at = place.translation.xy();
        let cast = |from: Vec2, way: Dir3, far: f32, drop: bool| {
            let feet = from.y - size.y * 0.5;
            query.cast_shape_predicate(&shape, from.extend(0.0), Quat::IDENTITY, way, &ShapeCastConfig { ignore_origin_penetration: true, ..ShapeCastConfig::from_max_distance(far + SKIN) }, &others,
                &|e| ledges.get(e).is_ok_and(|l| *way == Vec3::NEG_Y && !drop && feet > l.max.y - 0.06) || !ledges.contains(e)).map(|h| (h.entity, (h.distance - SKIN).max(0.0), h.normal1))
        };
        // Along with whatever it stands on.
        if let Some((floor, before)) = s.floor && let Ok(now) = places.get(floor) && *now != before {
            at = now.transform_point(before.affine().inverse().transform_point3(at.extend(0.0))).xy();
        }
        s.safe = (s.safe - dt).max(0.0);
        s.stunned = (s.stunned - dt).max(0.0);
        let go = if s.stunned > 0.0 { Vec2::ZERO } else { wish.go.clamp_length_max(1.0) };
        if go.x.abs() > 0.1 || go.y.abs() > 0.1 {
            let face = if w.seen == Seen::Side || go.x.abs() >= go.y.abs() { Vec2::X * go.x.signum() } else { Vec2::Y * go.y.signum() };
            if (w.seen == Seen::Above || go.x.abs() > 0.1) && s.face != face { s.face = face; }
        }

        let above = w.seen == Seen::Above;
        let (mut v, was) = (s.velocity, s.grounded);
        let grip = 1.0 - (-dt * if s.stunned > 0.0 { 3.0 } else if above || was { 16.0 } else { 9.0 }).exp();
        let mut jumped = false;
        if above { v = v.lerp(go * w.speed, grip); } else {
            v.x += (go.x * w.speed - v.x) * grip;
            (s.air, s.asked) = (if was { 0.0 } else { s.air + dt }, if std::mem::take(&mut wish.jump) { 0.0 } else { s.asked + dt });
            if was { s.left = w.air_jumps; }
            let pull = gravity.0.length();
            if s.asked < 0.12 && w.jump > 0.0 && s.stunned <= 0.0 && (s.air < 0.1 || s.left > 0) {
                if s.air >= 0.1 { s.left -= 1; }
                v.y = (2.0 * pull * w.jump).sqrt();
                (s.asked, s.air, jumped) = (1.0, 1.0, true);
                s.spring = 0.5;
            } else if !was || v.y > 0.0 {
                // Shorter when let go early, and down faster than up.
                v.y = (v.y - pull * if v.y > 0.0 && !wish.hold { 2.4 } else if v.y < 0.0 { 1.3 } else { 1.0 } * dt).max(-w.fall);
            } else { v.y = 0.0; }
        }

        // One axis after the other, which leaves no corner to be caught at.
        s.blocked = false;
        let mut push = |hit: Entity, way: Vec3| {
            let Ok((mut speed, RigidBody::Dynamic)) = loose.get_mut(hit) else { return false };
            let along = speed.0.dot(way);
            let want = w.speed * 0.6;
            if along < want { speed.0 += way * (want - along).min(60.0 * dt); }
            true
        };
        let dx = v.x * dt;
        if dx != 0.0 {
            let way = if dx > 0.0 { Dir3::X } else { Dir3::NEG_X };
            match cast(at, way, dx.abs(), false) {
                None => at.x += dx,
                Some((e, far, _)) => {
                    // Try the same from one step higher.
                    let rise = if !above && was && !jumped { cast(at, Dir3::Y, w.step, false).map_or(w.step, |h| h.1) } else { 0.0 };
                    let reach = dx.abs().max(0.03);
                    let up = at + Vec2::Y * rise;
                    let there = up + Vec2::X * dx.signum() * reach;
                    if rise > 0.01 && cast(up, way, reach, false).is_none() && let Some((_, down, normal)) = cast(there, Dir3::NEG_Y, rise, false) && normal.y > 0.5 && down < rise {
                        at = there - Vec2::Y * down;
                    } else {
                        at.x += dx.signum() * far;
                        v.x = if push(e, *way) { v.x * 0.5 } else { 0.0 };
                        s.blocked = true;
                    }
                }
            }
        }
        let dy = v.y * dt;
        s.grounded = false;
        s.floor = None;
        if above {
            if dy != 0.0 {
                let way = if dy > 0.0 { Dir3::Y } else { Dir3::NEG_Y };
                match cast(at, way, dy.abs(), false) {
                    None => at.y += dy,
                    Some((e, far, _)) => {
                        at.y += dy.signum() * far;
                        push(e, *way);
                        (s.blocked, v.y) = (true, 0.0);
                    }
                }
            }
        } else if v.y > 0.0 {
            match cast(at, Dir3::Y, dy, false) { None => at.y += dy, Some((_, far, _)) => { at.y += far; v.y = 0.0; } }
        } else {
            // Down slopes and small steps without leaving the ground.
            let drop = std::mem::take(&mut wish.drop);
            let reach = if was { w.step.max(-dy) } else { -dy };
            match cast(at, Dir3::NEG_Y, reach + 0.01, drop) {
                Some((e, far, _)) => {
                    at.y -= far;
                    if s.velocity.y < -6.0 { s.spring = -((-s.velocity.y) / 40.0).min(0.4); }
                    (v.y, s.grounded, s.floor) = (0.0, true, places.get(e).ok().map(|t| (e, *t)));
                }
                None => { at.y += dy; if drop { v.y = -1.0; } }
            }
        }
        // Something moved into it.
        let out = slide.depenetrate(&shape, at.extend(0.0), Quat::IDENTITY, &DepenetrationConfig::default(), &others).xy();
        if out.length_squared() > 1e-6 && s.floor.is_none_or(|f| !ledges.contains(f.0)) { at += out.clamp_length_max(0.2); }
        s.velocity = v;
        let new = at.extend(z);
        if place.translation != new { place.translation = new; }
    }
}

/// What happens when hero and critter meet.
fn touch(
    mut heroes: Query<(&Hero, &Walk2d, &Transform, &mut Stride, &mut Health, &mut Wish), Without<Critter>>, mut critters: Query<(&Critter, &Walk2d, &Transform, &mut Health, &mut Stride), Without<Hero>>,
) {
    for (hero, hw, ht, mut hs, mut health, mut wish) in &mut heroes {
        for (c, cw, ct, mut points, mut cs) in &mut critters {
            let away = (ht.translation - ct.translation).xy();
            if points.points <= 0.0 || away.abs().cmpge((hw.size + cw.size) * 0.5).any() { continue; }
            if c.stomp > 0.0 && hw.seen == Seen::Side && hs.velocity.y < 0.0 && away.y > cw.size.y * 0.25 {
                points.points -= c.stomp;
                // A little hop, higher with the button held.
                (hs.velocity.y, hs.air, wish.jump) = (if wish.hold { 14.0 } else { 9.0 }, 1.0, false);
                cs.safe = 0.2;
                continue;
            }
            if c.harm > 0.0 && hs.safe <= 0.0 {
                hurt(&mut health, &mut hs, c.harm, hero.safe, away, hw.seen);
            }
        }
    }
}
pub(crate) fn hurt(health: &mut Health, s: &mut Stride, harm: f32, safe: f32, away: Vec2, seen: Seen) {
    health.points -= harm;
    (s.safe, s.stunned) = (safe, 0.2);
    s.velocity = if seen == Seen::Side { Vec2::new(if away.x < 0.0 { -5.0 } else { 5.0 }, 6.0) } else { away.normalize_or(Vec2::Y) * 7.0 };
    s.grounded = false;
}

/// Start over after dying or falling out of the level.
fn begin_again(mut died: MessageReader<Died>, views: Query<(&FlatView, &Transform), Without<Hero>>, mut heroes: Query<(Entity, &Home, &mut Transform, &mut Stride, &mut Health), With<Hero>>) {
    let dead: Vec<Entity> = died.read().map(|d| d.who).collect();
    // Below what can be seen, or far below the start.
    let bottom = views.iter().next().filter(|(v, _)| v.limits.y > 0.0 && v.gravity > 0.0).map(|(v, t)| t.translation.y - v.limits.y * 0.5 - 2.0);
    for (e, home, mut place, mut s, mut health) in &mut heroes {
        if dead.contains(&e) {
            health.points = health.most;
        } else if place.translation.y < bottom.unwrap_or(home.0.y - 60.0) {
            // Falling costs a life, too: `die` sees to it in the next frame.
            health.points = 0.0;
        } else { continue; }
        place.translation = home.0;
        *s = Stride { safe: 0.5, ..default() };
    }
}

fn animate(mut commands: Commands, mut all: Query<(Entity, &Moves, &Walk2d, &mut Stride, Option<&mut Pose>)>, time: Res<Time>) {
    let dt = time.delta_secs();
    for (e, m, w, mut s, pose) in &mut all {
        let moving = if w.seen == Seen::Side { s.velocity.x.abs() > 0.4 } else { s.velocity.length() > 0.4 };
        let or = |c: Clip, other: Clip| if c.count > 0 { c } else { other };
        let clip = if w.seen == Seen::Side {
            if !s.grounded && s.air > 0.06 { if s.velocity.y > 0.0 { or(m.rise, or(m.fall, m.stand)) } else { or(m.fall, or(m.rise, m.stand)) } } else if moving { or(m.walk, m.stand) } else { m.stand }
        } else if s.face.y > 0.5 { if moving { or(m.walk_up, m.walk) } else { or(m.stand_up, m.stand) } } else if s.face.y < -0.5 { if moving { or(m.walk_down, m.walk) } else { or(m.stand_down, m.stand) } }
            else if moving { m.walk } else { m.stand };
        if s.clip != clip { (s.clip, s.age) = (clip, 0.0); } else { s.age += dt; }
        s.spring *= (-10.0 * dt).exp();
        let spring = if m.springy { s.spring } else { 0.0 };
        let new = Pose {
            frame: Some(clip.first + (s.age * clip.speed.max(0.0)) as u32 % clip.count.max(1)), flip: s.face.x < -0.5,
            scale: if spring.abs() < 0.01 { Vec2::ONE } else { Vec2::new(1.0 - spring * 0.5, 1.0 + spring * 0.5) }, hidden: s.safe > 0.0 && (s.safe * 12.0) as u32 % 2 == 1,
        };
        match pose { Some(mut p) => { p.set_if_neq(new); } None => { commands.entity(e).try_insert(new); } }
    }
}

pub(crate) struct WalkPlugin;
impl Plugin for WalkPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Walk2d>().game_component::<Hero>().game_component::<Critter>().game_component::<Moves>()
            .add_systems(Update, (embody.in_set(KitSystems::Prepare), (steer, instinct).in_set(KitSystems::Think), (walk, touch, animate).chain().in_set(KitSystems::Move), begin_again.in_set(KitSystems::React)))
            .add_systems(OnExit(Mode::Play), rest);
    }
}
