//! Movement that is worked out while the game runs, on top of the clips: heads that look at something, feet that stand
//! on uneven ground, hair and tails that swing, and bodies that fall down.
use crate::{KitSystems, flat::walk::Hero, logic::{Died, Signal}, player::Player, walker::{Gait, Walker}};
use avian3d::prelude::*;
use bevy::{app::AnimationSystems, ecs::system::SystemParam, math::Affine3A, platform::collections::HashMap, prelude::*};
use stillwood::prelude::*;

/// Turns a head, or an eye or a gun, toward something.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct LookAt {
    pub bone: String,
    /// The name of an object, or `player`.
    pub at: String,
    /// Degrees. What is farther round is not looked at.
    pub most: f32,
    /// Metres.
    pub range: f32,
    /// How quickly it turns.
    pub speed: f32,
}
impl Default for LookAt { fn default() -> Self { Self { bone: "Head".into(), at: "player".into(), most: 70.0, range: 8.0, speed: 6.0 } } }

/// Puts the feet on steps and slopes. For figures with thigh, shin and foot.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Feet {
    /// The bones of the feet. The two above each are the shin and the thigh.
    pub left: String,
    pub right: String,
    /// How far a foot may be moved up or down, in metres.
    pub reach: f32,
}
impl Default for Feet { fn default() -> Self { Self { left: "Foot.L".into(), right: "Foot.R".into(), reach: 0.35 } } }

/// Hair, tails, ears, coats and antennas that follow late. Each bone in the list swings with all that hang below it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Swing {
    pub bones: Vec<String>,
    /// How strongly it goes back to its shape, from 0 to 1.
    pub stiff: f32,
    /// How soon it comes to rest, from 0 to 1.
    pub calm: f32,
    /// Pulled down, in metres per second squared.
    pub weight: f32,
}
impl Default for Swing { fn default() -> Self { Self { bones: Vec::new(), stiff: 0.25, calm: 0.25, weight: 3.0 } } }

/// Falls down as a loose body at a signal, or when its health is gone.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Ragdoll {
    pub on: String,
    /// Kilograms.
    pub weight: f32,
    /// How thick the limbs are, as a share of their length.
    pub thick: f32,
}
impl Default for Ragdoll { fn default() -> Self { Self { on: String::new(), weight: 70.0, thick: 0.22 } } }

/// Each bone that was moved here: its own pose, and the one it was given.
#[derive(Resource, Default)]
struct Bent(HashMap<Entity, (Transform, Transform)>);
/// Clips move only some bones. The others get their own pose back, or the bending would add up from picture to picture.
fn straighten(mut bent: ResMut<Bent>, mut places: Query<&mut Transform>) {
    for (e, (own, given)) in bent.0.drain() {
        let Ok(mut t) = places.get_mut(e) else { continue };
        if t.rotation == given.rotation { t.rotation = own.rotation; }
        if t.translation == given.translation { t.translation = own.translation; }
        if t.scale == given.scale { t.scale = own.scale; }
    }
}

/// Bones of a model, and where they are after the clips have moved them.
#[derive(SystemParam)]
struct Skeleton<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    parents: Query<'w, 's, &'static ChildOf>,
    names: Query<'w, 's, &'static Name>,
    places: Query<'w, 's, &'static mut Transform>,
    bent: ResMut<'w, Bent>,
}
impl Skeleton<'_, '_> {
    fn find(&self, root: Entity, name: &str) -> Option<Entity> { if name.is_empty() { return None; } self.children.iter_descendants(root).find(|c| self.names.get(*c).is_ok_and(|n| n.as_str() == name)) }
    /// The name of a bone without its numbers.
    fn stem(&self, e: Entity) -> String { self.names.get(e).map(|n| n.as_str().replace(|c: char| c.is_ascii_digit(), "")).unwrap_or_default() }
    /// Where a limb begins that is made of several bones for its twist, such as `lowerleg01` and `lowerleg02`.
    fn whole(&self, mut e: Entity) -> Entity {
        while let Ok(up) = self.parents.get(e) && !self.stem(e).is_empty() && self.stem(e) == self.stem(up.parent()) { e = up.parent(); }
        e
    }
    fn global(&self, e: Entity) -> Affine3A {
        let own = self.places.get(e).map_or(Affine3A::IDENTITY, |t| t.compute_affine());
        self.parents.iter_ancestors(e).fold(own, |a, p| self.places.get(p).map_or(a, |t| t.compute_affine() * a))
    }
    fn above(&self, e: Entity) -> Affine3A { self.parents.get(e).map_or(Affine3A::IDENTITY, |p| self.global(p.parent())) }
    fn at(&self, e: Entity) -> Vec3 { self.global(e).translation.into() }
    fn turn(&self, e: Entity) -> Quat { turn_of(&self.global(e)) }
    /// Turn a bone in the world by this much.
    fn rotate(&mut self, e: Entity, by: Quat) {
        let above = turn_of(&self.above(e));
        self.put(e, |t| t.rotation = (above.inverse() * by * above * t.rotation).normalize());
    }
    fn put(&mut self, e: Entity, change: impl FnOnce(&mut Transform)) {
        let Ok(mut t) = self.places.get_mut(e) else { return };
        let own = *t;
        change(&mut t);
        self.bent.0.entry(e).or_insert((own, *t)).1 = *t;
    }
}
fn turn_of(a: &Affine3A) -> Quat { a.to_scale_rotation_translation().1.normalize() }

/// The way each head looks now, seen from the figure.
#[derive(Component, Default)]
struct Gaze(Vec3);

fn look(mut commands: Commands, mut all: Query<(Entity, &LookAt, Option<&mut Gaze>)>, targets: Query<(&Name, &GlobalTransform), With<Placed>>, players: Query<(Entity, &GlobalTransform), Or<(With<Player>, With<Hero>)>>, mut bones: Skeleton, time: Res<Time>) {
    for (e, l, gaze) in &mut all {
        let Some(bone) = bones.find(e, &l.bone) else { continue };
        let Some(mut gaze) = gaze else { commands.entity(e).try_insert(Gaze(Vec3::Z)); continue };
        let target = if l.at == "player" { players.iter().find(|p| p.0 != e).map(|p| p.1.translation() + Vec3::Y * 1.55) } else { targets.iter().find(|t| t.0.as_str() == l.at).map(|t| t.1.translation()) };
        let body = bones.turn(e);
        let way = target.map(|t| t - bones.at(bone)).filter(|w| w.length() < l.range).map(|w| body.inverse() * w.normalize_or(Vec3::Z)).filter(|w| w.angle_between(Vec3::Z).to_degrees() < l.most * 1.4);
        let want = way.map_or(Vec3::Z, |w| { let a = w.angle_between(Vec3::Z); let most = l.most.to_radians(); if a > most { Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Z, w), most / a) * Vec3::Z } else { w } });
        let new = gaze.0.lerp(want, 1.0 - (-l.speed.max(0.1) * time.delta_secs()).exp()).normalize_or(Vec3::Z);
        gaze.0 = new;
        bones.rotate(bone, body * Quat::from_rotation_arc(Vec3::Z, new) * body.inverse());
    }
}

/// Bends a leg so that its end comes to `goal`. The knee stays on its side.
fn bend(a: Vec3, b: Vec3, c: Vec3, goal: Vec3) -> (Quat, Quat) {
    let (upper, lower) = (a.distance(b), b.distance(c));
    let far = a.distance(goal).clamp((upper - lower).abs() + 1e-3, (upper + lower) * 0.999);
    let angle = |opposite: f32, x: f32, y: f32| ((x * x + y * y - opposite * opposite) / (2.0 * x * y).max(1e-6)).clamp(-1.0, 1.0).acos();
    let old = a.distance(c).max(1e-4);
    let axis = (b - a).cross(c - b).normalize_or(Vec3::X);
    // How much the knee opens or closes, then the thigh turns so that the foot arrives.
    let knee = Quat::from_axis_angle(axis, angle(old, upper, lower) - angle(far, upper, lower));
    let foot = b + knee * (c - b);
    let hip = Quat::from_rotation_arc((foot - a).normalize_or(Vec3::NEG_Y), (goal - a).normalize_or(Vec3::NEG_Y));
    (hip, knee)
}

/// How far each foot and the hips are moved now.
#[derive(Component, Default)]
struct Steps([f32; 3]);

fn feet(mut commands: Commands, mut all: Query<(Entity, &Feet, Option<&Gait>, Option<&mut Steps>)>, query: SpatialQuery, mut bones: Skeleton, time: Res<Time>) {
    let ease = 1.0 - (-14.0 * time.delta_secs()).exp();
    for (e, f, gait, steps) in &mut all {
        let Some(mut steps) = steps else { commands.entity(e).try_insert(Steps::default()); continue };
        let legs = [&f.left, &f.right].map(|n| { let foot = bones.find(e, n)?; let shin = bones.whole(bones.parents.get(foot).ok()?.parent()); let thigh = bones.whole(bones.parents.get(shin).ok()?.parent()); Some((thigh, shin, foot)) });
        let [Some(left), Some(right)] = legs else { continue };
        let floor = bones.at(e).y;
        let hide = SpatialQueryFilter::from_excluded_entities([e]);
        let standing = gait.is_none_or(|g| g.grounded);
        let mut goals = [None; 2];
        for (i, leg) in [left, right].into_iter().enumerate() {
            let at = bones.at(leg.2);
            let hit = query.cast_ray(at.with_y(floor + f.reach + 0.05), Dir3::NEG_Y, f.reach * 2.0 + 0.1, true, &hide).filter(|_| standing);
            let lift = hit.map_or(0.0, |h| floor + f.reach + 0.05 - h.distance - floor);
            steps.0[i] += (lift - steps.0[i]) * ease;
            goals[i] = Some((leg, at, hit.map_or(Vec3::Y, |h| h.normal)));
        }
        // The hips sink until the lower foot reaches the ground.
        let sink = steps.0[0].min(steps.0[1]).min(0.0);
        steps.0[2] += (sink - steps.0[2]) * ease;
        if steps.0.iter().all(|s| s.abs() < 0.002) { continue; }
        if let Some(hips) = bones.parents.iter_ancestors(left.0).find(|a| bones.parents.iter_ancestors(right.0).any(|b| b == *a)) && hips != e {
            let down = bones.above(hips).inverse().transform_vector3(Vec3::Y * steps.0[2]);
            bones.put(hips, |t| t.translation += down);
        }
        for (i, goal) in goals.into_iter().enumerate() {
            let Some(((thigh, shin, foot), at, normal)) = goal else { continue };
            let turned = bones.turn(foot);
            let (hip, knee) = bend(bones.at(thigh), bones.at(shin), bones.at(foot), at + Vec3::Y * steps.0[i]);
            bones.rotate(shin, knee);
            bones.rotate(thigh, hip);
            // The sole lies on the ground, the less the higher the foot is lifted.
            let near = (1.0 - (at.y - floor - 0.1).max(0.0) * 5.0).clamp(0.0, 1.0);
            let want = Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, normal), near) * turned;
            let now = bones.turn(foot);
            bones.rotate(foot, want * now.inverse());
        }
    }
}

/// The ends of swinging bones: bone, its child, where the end is and was.
#[derive(Component, Default)]
struct Tails { list: Vec<(Entity, Entity, Vec3, Vec3)>, of: Vec<String> }

fn swing(mut commands: Commands, mut all: Query<(Entity, &Swing, Option<&mut Tails>)>, mut bones: Skeleton, time: Res<Time>) {
    let dt = time.delta_secs().min(0.033);
    for (e, s, tails) in &mut all {
        let Some(mut tails) = tails.filter(|t| t.of == s.bones && t.list.iter().all(|l| bones.places.contains(l.0) && bones.places.contains(l.1))) else {
            let mut list = Vec::new();
            for name in &s.bones {
                let mut at = bones.find(e, name);
                while let Some(b) = at {
                    let Some(child) = bones.children.get(b).ok().and_then(|c| c.iter().find(|c| bones.names.contains(*c))) else { break };
                    let p = bones.at(child);
                    list.push((b, child, p, p));
                    at = Some(child);
                }
            }
            if !list.is_empty() || s.bones.is_empty() { commands.entity(e).try_insert(Tails { list, of: s.bones.clone() }); }
            continue;
        };
        if dt <= 0.0 { continue; }
        for (bone, child, end, last) in &mut tails.list {
            let (from, rest) = (bones.at(*bone), bones.at(*child));
            let long = from.distance(rest);
            if long < 1e-5 { continue; }
            // Put somewhere else: nothing to swing after.
            if end.distance(rest) > long * 4.0 + 1.0 { (*end, *last) = (rest, rest); }
            let speed = (*end - *last) * (1.0 - s.calm.clamp(0.0, 1.0)).powf(dt * 60.0);
            let pull = 1.0 - (1.0 - s.stiff.clamp(0.0, 1.0)).powf(dt * 60.0);
            let new = *end + speed + (rest - *end) * pull * 0.5 + Vec3::NEG_Y * s.weight * dt * dt;
            let new = from + (new - from).normalize_or(rest - from) * long;
            (*last, *end) = (*end, new);
            bones.rotate(*bone, Quat::from_rotation_arc((rest - from) / long, (new - from) / long));
        }
    }
}

/// One loose body for one bone, which has its place `offset` in it.
#[derive(Component)]
struct Limb;
#[derive(Component)]
pub struct Fallen { limbs: Vec<(Entity, Entity, Affine3A)> }

fn fall(
    mut commands: Commands, all: Query<(Entity, &Ragdoll, Option<&Gait>, Has<Player>), Without<Fallen>>, (mut signals, mut died): (MessageReader<Signal>, MessageReader<Died>), bones: Skeleton, targets: Query<&bevy::animation::AnimatedBy>,
) {
    let heard: Vec<String> = signals.read().map(|s| s.name.clone()).filter(|s| !s.is_empty()).collect();
    let dead: Vec<Entity> = died.read().map(|d| d.who).collect();
    for (e, r, gait, player) in &all {
        if player || !(dead.contains(&e) || heard.contains(&r.on)) { continue; }
        let speed = gait.map_or(Vec3::ZERO, |g| g.velocity);
        // The longest bones are the limbs. Fingers and faces go along with them.
        let mut found: Vec<(Entity, Vec3, Vec3)> = bones.children.iter_descendants(e).filter(|b| targets.contains(*b)).filter_map(|b| {
            let from = bones.at(b);
            let to = bones.children.get(b).ok()?.iter().filter(|c| targets.contains(*c)).map(|c| bones.at(c)).max_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))?;
            Some((b, from, to))
        }).collect();
        let tall = found.iter().map(|f| f.1.distance(f.2)).fold(0.0, f32::max);
        found.retain(|f| f.1.distance(f.2) > (tall * 0.22).max(0.03));
        if found.is_empty() { warn!("this model has no bones to fall down with"); commands.entity(e).try_insert(Fallen { limbs: vec![] }); continue; }
        // Many small ones are too much: the longest stay.
        if found.len() > 24 { let mut long: Vec<f32> = found.iter().map(|f| f.1.distance(f.2)).collect(); long.sort_by(|a, b| b.total_cmp(a)); found.retain(|f| f.1.distance(f.2) > long[24]); }
        let share = r.weight.max(0.1) / found.len() as f32;
        let mut limbs: Vec<(Entity, Entity, Affine3A)> = Vec::new();
        for (bone, from, to) in &found {
            let (long, radius) = (from.distance(*to), (from.distance(*to) * r.thick).clamp(0.015, 0.16));
            let place = Transform::from_translation((from + to) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, (to - from) / long));
            let body = commands.spawn((Limb, DespawnOnExit(Mode::Play), RigidBody::Dynamic, Collider::capsule(radius, (long - radius * 1.6).max(0.01)), Mass(share), place, LinearVelocity(speed), LinearDamping(0.3), AngularDamping(2.5), Friction::new(0.8),
                // They do not touch each other.
                CollisionLayers::new(LayerMask(1 << 7), LayerMask(!(1 << 7))))).id();
            let near = bones.parents.iter_ancestors(*bone).find_map(|p| limbs.iter().find(|l| l.0 == p).copied());
            if let Some((_, above, _)) = near {
                let (_, a, b) = found.iter().find(|f| limbs.iter().any(|l| l.0 == f.0 && l.1 == above)).unwrap();
                let other = Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, (b - a).normalize_or(Vec3::Y)));
                let point = other.to_matrix().inverse().transform_point3(*from);
                // Parts of one limb, and the pieces of a back, bend little. The rest may turn this far from how it stood.
                let above_bone = limbs.iter().find(|l| l.1 == above).unwrap().0;
                let most = if bones.stem(*bone) == bones.stem(above_bone) { 0.2 } else { 0.9 };
                commands.spawn((Limb, DespawnOnExit(Mode::Play), SphericalJoint::new(above, body).with_local_anchor1(point).with_local_anchor2(Vec3::NEG_Y * long * 0.5).with_local_basis1(other.rotation.inverse() * place.rotation).with_swing_limits(0.0, most).with_twist_limits(-most * 0.4, most * 0.4).with_swing_compliance(1e-4).with_twist_compliance(1e-4)));
            }
            limbs.push((*bone, body, place.compute_affine().inverse() * bones.global(*bone)));
        }
        commands.entity(e).try_insert((Fallen { limbs }, ColliderDisabled, RigidBodyDisabled)).try_remove::<Walker>();
    }
}
/// The bones go where the bodies are.
fn lie(all: Query<(Entity, &Fallen)>, mut bones: Skeleton, bodies: Query<&GlobalTransform, With<Limb>>) {
    for (_, f) in &all {
        for (bone, body, offset) in &f.limbs {
            let Ok(at) = bodies.get(*body) else { continue };
            let local = bones.above(*bone).inverse() * (at.affine() * *offset);
            let (scale, turn, place) = local.to_scale_rotation_translation();
            bones.put(*bone, |t| *t = Transform { translation: place, rotation: turn, scale });
        }
    }
}

fn reset(mut commands: Commands, all: Query<Entity, Or<(With<Fallen>, With<Tails>, With<Steps>, With<Gaze>)>>) { for e in &all { commands.entity(e).try_remove::<(Fallen, Tails, Steps, Gaze, ColliderDisabled, RigidBodyDisabled)>(); } }

/// `solid`: there is a ground to stand and fall on.
pub(crate) struct LimbsPlugin { pub solid: bool }
impl Plugin for LimbsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bent>().game_component::<LookAt>().game_component::<Swing>()
            .add_systems(PostUpdate, (straighten, look, swing).chain().after(AnimationSystems).before(TransformSystems::Propagate).run_if(in_state(Mode::Play)))
            .add_systems(OnExit(Mode::Play), (straighten, reset));
        if self.solid {
            app.game_component::<Feet>().game_component::<Ragdoll>().add_systems(Update, fall.in_set(KitSystems::React))
                .add_systems(PostUpdate, (feet.after(straighten).before(look), lie.after(swing)).after(AnimationSystems).before(TransformSystems::Propagate).run_if(in_state(Mode::Play)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legs_reach_their_goal() {
        let (a, b, c) = (Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.55, 0.1), Vec3::new(0.0, 0.1, 0.0));
        for goal in [Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.05, 0.12, 0.2), Vec3::new(0.0, 0.5, -0.1)] {
            let (hip, knee) = bend(a, b, c, goal);
            let b2 = a + hip * (b - a);
            let c2 = b2 + hip * knee * (c - b);
            assert!(c2.distance(goal) < 0.01, "{c2} is not {goal}");
        }
    }
}
