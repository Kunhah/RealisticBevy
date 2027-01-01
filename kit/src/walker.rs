//! Anyone on two feet: walks, runs, jumps, crouches, climbs steps, slides along walls, rides lifts and pushes loose
//! things. Who decides where to go, a player or `Npc`, writes `Steer`.
use crate::{KitSystems, moves::{Around, Going, special}};
use avian3d::prelude::*;
use bevy::prelude::*;
use std::time::Duration;
use stillwood::prelude::*;

/// The object's place is between the feet.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility, Steer, Gait)]
pub struct Walker {
    /// Metres per second.
    pub speed: f32,
    pub run: f32,
    /// How high a jump goes, in metres.
    pub jump: f32,
    pub height: f32,
    pub radius: f32,
    /// Steps up to this height are climbed without a jump.
    pub step: f32,
    /// Degrees. Steeper ground cannot be walked on.
    pub slope: f32,
    /// How hard loose things are pushed, in newtons.
    pub push: f32,
}
impl Default for Walker {
    fn default() -> Self { Self { speed: 1.8, run: 5.0, jump: 0.7, height: 1.8, radius: 0.3, step: 0.35, slope: 48.0, push: 350.0 } }
}

/// What the walker wants to do.
#[derive(Component, Clone, Debug, Default)]
pub struct Steer {
    /// Across the ground, at most 1 long.
    pub direction: Vec3,
    pub run: bool,
    /// Taken back once the jump begins.
    pub jump: bool,
    pub crouch: bool,
    /// Up and to the right on ladders and walls, from -1 to 1.
    pub climb: f32,
    pub side: f32,
    /// Up or down in water.
    pub lift: f32,
}

/// How the walker is moving right now.
#[derive(Component, Clone, Debug, Default)]
pub struct Gait {
    /// On foot, on a ladder, in the water and so on.
    pub going: Going,
    /// Seconds of climbing and gliding not yet rested from.
    pub tired: f32,
    /// Seconds without air.
    pub under: f32,
    pub velocity: Vec3,
    pub grounded: bool,
    pub crouched: bool,
    /// Metres walked on the ground, for footsteps and swaying.
    pub walked: f32,
    /// Speed of the last landing in metres per second, for one frame.
    pub landed: Option<f32>,
    /// Seconds since the ground was last below, so that a jump just past an edge still counts.
    pub(crate) air: f32,
    /// Which way the ground faces.
    up: Vec3,
    /// What the walker stands on, and where that was.
    pub(crate) floor: Option<(Entity, GlobalTransform)>,
    /// Height the body was last built with.
    body: f32,
}
impl Gait {
    /// Thrown by something.
    pub fn push(&mut self, speed: Vec3) { self.velocity += speed; self.floor = None; self.air = 1.0; self.grounded = false; }
    /// Forget all movement, after being put somewhere else.
    pub fn reset(&mut self) { *self = Self { body: self.body, walked: self.walked, ..default() }; }
}

const SKIN: f32 = 0.015;

impl Walker {
    pub(crate) fn capsule(&self, height: f32) -> Collider { Collider::capsule(self.radius, (height - 2.0 * self.radius).max(0.01)) }
    pub fn height_now(&self, gait: &Gait) -> f32 { if gait.crouched { (self.height * 0.6).max(self.radius * 2.0) } else { self.height } }
}

pub(crate) fn walk(
    mut commands: Commands, time: Res<Time>, gravity: Res<Gravity>, slide: MoveAndSlide,
    mut walkers: Query<(Entity, &Walker, &mut Steer, &mut Gait, &mut Transform)>,
    (places, mut loose): (Query<&GlobalTransform, Without<Walker>>, Query<(&mut LinearVelocity, &mut AngularVelocity, &ComputedMass, &RigidBody), Without<Walker>>),
    mut own: Query<&mut LinearVelocity, With<Walker>>, around: Around,
) {
    let dt = time.delta_secs().min(0.05);
    if dt <= 0.0 { return; }
    let query = &slide.spatial_query;
    for (me, walker, mut steer, mut gait, mut place) in &mut walkers {
        'foot: {
        if special(&around, &slide, (me, walker), &mut steer, &mut gait, &mut place, dt) { break 'foot; }
        let others = SpatialQueryFilter::from_excluded_entities([me]);
        let mut feet = place.translation;
        // Move along with a lift or a turning platform.
        if let Some((floor, before)) = gait.floor && let Ok(now) = places.get(floor) && *now != before {
            feet = now.transform_point(before.affine().inverse().transform_point3(feet));
        }

        // Stand up only where there is room.
        let tall = walker.capsule(walker.height);
        let crouched = steer.crouch || (gait.crouched && {
            let room = walker.capsule(walker.height - 0.04);
            !query.shape_intersections(&room, feet + Vec3::Y * (walker.height * 0.5 + 0.03), Quat::IDENTITY, &others).is_empty()
        });
        if gait.crouched != crouched { gait.crouched = crouched; }
        let height = walker.height_now(&gait);
        let shape = if crouched { walker.capsule(height) } else { tall };
        let up = Vec3::Y * (height * 0.5 + SKIN);
        let steep = walker.slope.to_radians().cos();
        // The distance down to ground that can be stood on.
        let ground = |feet: Vec3, reach: f32| {
            let lift = walker.radius * 0.5;
            query.cast_shape(&shape, feet + up + Vec3::Y * lift, Quat::IDENTITY, Dir3::NEG_Y, &ShapeCastConfig { ignore_origin_penetration: true, ..ShapeCastConfig::from_max_distance(reach + lift + SKIN) }, &others)
                .map(|hit| (hit.entity, hit.distance - lift - SKIN, hit.normal1))
        };
        // The edge of a step touches the round bottom at an angle; what counts is the surface itself.
        let firm = |feet: Vec3, normal: Vec3| normal.y >= steep || {
            query.cast_ray(feet + Vec3::Y * walker.step, Dir3::NEG_Y, walker.step * 2.0, true, &others).is_some_and(|h| h.normal.y >= steep && (h.distance - walker.step).abs() < walker.step)
        };

        let wish = steer.direction.with_y(0.0).clamp_length_max(1.0) * if crouched { walker.speed * 0.55 } else if steer.run { walker.run } else { walker.speed };
        let grounded = gait.grounded;
        gait.air = if grounded { 0.0 } else { gait.air + dt };
        let jump = std::mem::take(&mut steer.jump) && gait.air < 0.12 && gait.velocity.y <= 0.01;
        let mut v = gait.velocity;
        // Quick on the ground, a little control in the air.
        let grip = 1.0 - (-dt * if grounded { 14.0 } else { 2.0 }).exp();
        let across = v.with_y(0.0).lerp(wish, grip);
        v = across.with_y(if jump { (2.0 * gravity.0.length() * walker.jump).sqrt() } else if grounded && gait.up.y > 0.5 { -across.dot(gait.up.with_y(0.0)) / gait.up.y } else { v.y + gravity.0.y * dt });

        let config = MoveAndSlideConfig { skin_width: SKIN * 0.6, ..default() };
        let mut pushed: Vec<(Entity, Vec3)> = Vec::new();
        let start = feet;
        let out = slide.move_and_slide(&shape, feet + up, Quat::IDENTITY, v, Duration::from_secs_f32(dt), &config, &others, |hit| {
            if hit.normal.y.abs() < 0.7 { pushed.push((hit.entity, -**hit.normal)); }
            // Walls too steep to stand on must not lift anyone who walks against them.
            if grounded && !jump && hit.normal.y > 0.0 && hit.normal.y < steep && let Ok(flat) = Dir3::new(hit.normal.with_y(0.0)) { *hit.normal = flat; }
            MoveAndSlideHitResponse::Accept
        });
        feet = out.position - up;
        let mut after = out.projected_velocity;

        // Something is in the way: try the same from one step higher.
        let far = across.length() * dt;
        let along = across.normalize_or_zero();
        if grounded && !jump && far > 1e-4 && (feet - start).dot(along) < far * 0.7 {
            let room = query.cast_shape(&shape, start + up, Quat::IDENTITY, Dir3::Y, &ShapeCastConfig { ignore_origin_penetration: true, ..ShapeCastConfig::from_max_distance(walker.step) }, &others).map_or(walker.step, |h| (h.distance - SKIN).max(0.0));
            let high = start + Vec3::Y * room;
            // Slow walkers move less than a skin per frame, which would never reach the top.
            let reach = far.max(0.04);
            let try_out = slide.move_and_slide(&shape, high + up, Quat::IDENTITY, along * reach / dt, Duration::from_secs_f32(dt), &config, &others, |_| MoveAndSlideHitResponse::Accept);
            let there = try_out.position - up;
            if (there - start).dot(along) > (feet - start).dot(along) + reach * 0.3
                && let Some((onto, down, normal)) = ground(there, room + 0.01) && !loose.get(onto).is_ok_and(|l| *l.3 == RigidBody::Dynamic) && firm(there - Vec3::Y * down, normal) && room - down > 0.01 {
                feet = there - Vec3::Y * down;
                after = across;
                pushed.clear();
            }
        }

        // Stay on the ground downhill and down steps, unless jumping.
        let falling = gait.velocity.y;
        let reach = if grounded && !jump { walker.step } else { 0.02 };
        let below = (after.y <= 0.01 || (grounded && !jump)).then(|| ground(feet, reach)).flatten().filter(|(_, _, n)| firm(feet, *n));
        gait.landed = None;
        match below {
            Some((entity, down, normal)) => {
                if down.abs() > 0.001 { feet.y -= down; }
                if !grounded && falling < -1.0 { gait.landed = Some(-falling); }
                // Along the slope, so that going uphill costs no speed. An edge says nothing about the ground.
                gait.up = if normal.y >= steep { normal } else { Vec3::Y };
                gait.floor = places.get(entity).ok().map(|t| (entity, *t));
                gait.velocity = after.with_y(0.0);
                gait.walked += (feet - start).with_y(0.0).length();
            }
            None => {
                gait.floor = None;
                gait.velocity = if grounded && !jump { after.with_y(0.0) } else { after };
            }
        }
        gait.grounded = below.is_some();
        if feet != place.translation { place.translation = feet; }

        for (e, way) in pushed {
            let Ok((mut speed, mut spin, mass, RigidBody::Dynamic)) = loose.get_mut(e) else { continue };
            // Pushed where the walker goes. Straight away from the contact, a crate would slip off to the side.
            let (away, ahead) = (way.with_y(0.0).normalize_or_zero(), wish.normalize_or_zero());
            let way = if away.dot(ahead) > 0.5 { ahead } else { away };
            let missing = (wish.dot(way) - speed.0.dot(way)).max(0.0);
            // Two hands keep it from turning away.
            spin.0.y *= (-20.0 * dt).exp();
            speed.0 += way * missing.min(walker.push * dt * mass.inverse());
            // Go on at the speed of what is pushed.
            let lost = (speed.0.dot(way) - gait.velocity.dot(way)).clamp(0.0, walker.run);
            if gait.grounded { gait.velocity += way * lost; }
        }
        }
        let height = walker.height_now(&gait);
        // The physics engine learns how fast the walker is, but leaves the moving to this function.
        if let Ok(mut speed) = own.get_mut(me) { speed.0 = gait.velocity; }
        if gait.body != height {
            gait.body = height;
            commands.entity(me).try_insert((RigidBody::Kinematic, CustomPositionIntegration, Collider::compound(vec![(Vec3::Y * height * 0.5, Quat::IDENTITY, walker.capsule(height))])));
        }
    }
}

/// Changed in the editor or taken over from a saved game.
fn rebuild(mut walkers: Query<&mut Gait, Changed<Walker>>) { for mut g in &mut walkers { g.body = 0.0; } }

fn stop(mut commands: Commands, mut walkers: Query<(Entity, &mut Gait, &mut Steer), With<Walker>>) {
    for (e, mut gait, mut steer) in &mut walkers {
        (*gait, *steer) = default();
        crate::physics::strip(&mut commands, e);
    }
}

pub(crate) struct WalkerPlugin;
impl Plugin for WalkerPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Walker>().add_systems(Update, (rebuild, walk).chain().in_set(KitSystems::Move)).add_systems(OnExit(Mode::Play), stop);
    }
}
