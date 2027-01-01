//! The player: a `Walker` steered by the controls, with the camera behind the eyes or over the shoulder. Uses things,
//! and picks up, carries and throws what is loose and light.
use crate::{KitSystems, animation::WalkClips, input::Controls, logic::{Died, Health, Signal, Usable}, moves::Going, sound::Footsteps, walker::{Gait, Steer, Walker}};
use avian3d::prelude::*;
use bevy::{prelude::*, window::{CursorGrabMode, CursorOptions, PrimaryWindow}};
use stillwood::{menu::Menu, prelude::*};

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum View {
    #[default]
    First,
    /// Over the shoulder.
    Third,
}

/// Where the player appears when the game starts. Its `Walker`, `Health`, `Footsteps` and `WalkClips`, if it has
/// them, become the player's own.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct PlayerStart {
    pub view: View,
    /// Shown in the third person: a model as in `Placed`. It should look toward +Z, as glTF files do.
    pub model: String,
    /// How far things can be used from, in metres.
    pub reach: f32,
}
impl Default for PlayerStart {
    fn default() -> Self { Self { view: View::First, model: String::new(), reach: 2.2 } }
}

#[derive(Component, Clone, Debug)]
#[require(Walker, Health, Unsaved)]
pub struct Player {
    /// Radians. 0 looks toward -Z.
    pub yaw: f32,
    pub pitch: f32,
    pub view: View,
    pub reach: f32,
    /// While false, neither the controls nor the camera are touched and the cursor is free, for cutscenes, flying and the like.
    pub active: bool,
    /// Distance of the camera in the third person.
    pub distance: f32,
    /// What the player carries.
    pub held: Option<Entity>,
    /// Where to begin again.
    pub start: Transform,
    /// Whom the camera stays on in a fight, and where that one was last.
    pub lock: Option<Entity>,
    pub lock_at: Option<Vec3>,
    /// Aims: the camera comes closer.
    pub near: bool,
    /// Times as far away as usual, as when riding.
    pub far: f32,
    /// Height of the eyes, following steps and crouching softly.
    eye: Option<f32>,
    /// Current distance of the camera, shorter near walls.
    back: f32,
}
impl Player {
    pub fn new(start: &PlayerStart, place: Transform) -> Self {
        // A start looks along its -Z, like cameras and lights.
        let (yaw, pitch, _) = place.rotation.to_euler(EulerRot::YXZ);
        Self { yaw, pitch, view: start.view, reach: start.reach, active: true, distance: 3.0, held: None, start: place, lock: None, lock_at: None, near: false, far: 1.0, eye: None, back: 3.0 }
    }
    pub fn looking(&self) -> Quat { Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0) }
    /// Look more toward there, by this share.
    pub fn turn_to(&mut self, way: Vec3, share: f32) {
        let (yaw, pitch) = ((-way.x).atan2(-way.z), (way.y / way.length().max(0.01)).clamp(-1.0, 1.0).asin() * 0.8 - if self.view == View::Third { 0.12 } else { 0.0 });
        let off = (yaw - self.yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        self.yaw += off * share;
        self.pitch += (pitch - self.pitch) * share;
    }
    /// How far behind the shoulder the camera is now.
    pub fn back(&self) -> f32 { if self.view == View::First { 0.0 } else { self.back } }
    /// Stand somewhere else at once, looking the way of `place`.
    pub fn put(&mut self, at: &mut Transform, gait: &mut Gait, place: Transform) {
        (at.translation, self.eye) = (place.translation, None);
        (self.yaw, self.pitch, _) = place.rotation.to_euler(EulerRot::YXZ);
        gait.reset();
    }
}

/// Bring the player into the world. Done by itself where the level has a `PlayerStart`.
pub fn spawn_player(commands: &mut Commands, start: &PlayerStart, place: Transform) -> Entity {
    // Figures look toward +Z, and places the other way.
    let feet = Transform::from_translation(place.translation).with_rotation(Quat::from_rotation_y(place.rotation.to_euler(EulerRot::YXZ).0 + std::f32::consts::PI));
    commands.spawn((Name::new("Player"), Player::new(start, place), Placed { model: start.model.clone() }, feet, DespawnOnExit(Mode::Play))).id()
}

type StartParts = (&'static PlayerStart, &'static GlobalTransform, Option<&'static Walker>, Option<&'static Health>, Option<&'static Footsteps>, Option<&'static WalkClips>, (Option<&'static crate::states::Animator>, Option<&'static crate::limbs::LookAt>, Option<&'static crate::limbs::Feet>, Option<&'static crate::limbs::Swing>));

pub(crate) fn arrive(mut commands: Commands, players: Query<(), With<Player>>, starts: Query<StartParts>) {
    if !players.is_empty() { return; }
    let Some((start, place, walker, health, steps, clips, (animator, look, feet, swing))) = starts.iter().next() else { return };
    let player = spawn_player(&mut commands, start, place.compute_transform());
    let mut e = commands.entity(player);
    if let Some(w) = walker { e.insert(w.clone()); }
    if let Some(h) = health { e.insert(h.clone()); }
    if let Some(s) = steps { e.insert(s.clone()); }
    if let Some(c) = clips { e.insert(c.clone()); }
    if let Some(a) = animator { e.insert(a.clone()); }
    if let Some(l) = look { e.insert(l.clone()); }
    if let Some(f) = feet { e.insert(f.clone()); }
    if let Some(s) = swing { e.insert(s.clone()); }
}

/// Hold the cursor while playing, and let go of it in the menu and while paused.
fn cursor(mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>, players: Query<&Player>, menu: Option<Res<Menu>>, screens: Option<Res<crate::screen::Screens>>, time: Res<Time<Virtual>>) {
    let Some(player) = players.iter().next() else { return };
    let hold = player.active && !menu.is_some_and(|m| m.open) && !screens.is_some_and(|s| s.busy()) && !time.is_paused();
    if hold != cursor.visible { return; }
    cursor.visible = !hold;
    cursor.grab_mode = if hold { CursorGrabMode::Locked } else { CursorGrabMode::None };
}
fn release(mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>) {
    cursor.visible = true;
    cursor.grab_mode = CursorGrabMode::None;
}

pub(crate) fn steer(controls: Controls, mut players: Query<(&mut Player, &mut Steer, &mut Transform, Option<&crate::combat::Fighter>, &Gait)>, time: Res<Time>) {
    for (mut p, mut steer, mut place, fighter, gait) in &mut players {
        if !p.active { *steer = Steer::default(); continue; }
        let look = controls.look();
        p.yaw -= look.x;
        p.pitch = (p.pitch + look.y).clamp(-1.5, 1.5);
        if controls.just_pressed("view") { p.view = if p.view == View::First { View::Third } else { View::First }; }
        let walk = controls.walk();
        steer.direction = Quat::from_rotation_y(p.yaw) * Vec3::new(walk.x, 0.0, -walk.y);
        // Blows and a raised guard take one's strength.
        let slow = fighter.is_some_and(|f| f.guard || p.near || f.swing.is_some_and(|s| s.0 < 0.35) || f.stun > 0.0);
        steer.direction *= if fighter.is_some_and(|f| f.stun > 0.0) { 0.25 } else if slow { 0.7 } else { 1.0 };
        steer.run = controls.pressed("run") && !slow;
        steer.crouch = controls.pressed("crouch");
        steer.jump |= controls.just_pressed("jump");
        (steer.climb, steer.side, steer.lift) = (walk.y * if p.pitch < -0.8 { -1.0 } else { 1.0 }, walk.x, controls.pressed("jump") as i32 as f32 - controls.pressed("crouch") as i32 as f32);
        // Under water one goes where one looks.
        if gait.going == Going::Swim && (gait.under > 0.0 || p.pitch < -0.45) { steer.direction = p.looking() * Vec3::new(walk.x, 0.0, -walk.y); }
        if gait.going.busy() { continue; }
        // The body turns to where it goes, or in the first person to where it looks.
        let toward = if p.view == View::First || p.lock.is_some() || p.near || fighter.is_some_and(|f| f.swing.is_some() || f.guard) { Some(p.yaw + std::f32::consts::PI) } else { (walk != Vec2::ZERO).then(|| steer.direction.x.atan2(steer.direction.z)) };
        if let Some(yaw) = toward { place.rotation = place.rotation.slerp(Quat::from_rotation_y(yaw), 1.0 - (-12.0 * time.delta_secs()).exp()); }
    }
}

pub(crate) fn camera(
    mut cameras: Query<&mut Transform, (With<EngineCamera>, Without<Player>)>, query: SpatialQuery, time: Res<Time>,
    mut players: Query<(Entity, &mut Player, &Transform, &Walker, &Gait, &mut Visibility)>,
) {
    let (Ok(mut camera), Some((me, mut p, place, walker, gait, mut shown))) = (cameras.single_mut(), players.iter_mut().next()) else { return };
    if !p.active { return; }
    let ease = 1.0 - (-18.0 * time.delta_secs()).exp();
    let want = place.translation.y + walker.height_now(gait) * 0.92;
    // In the air the camera follows exactly; only steps and crouching are smoothed.
    let eye = match p.eye { Some(old) if gait.grounded && (want - old).abs() < 1.5 => old + (want - old) * ease, _ => want };
    p.eye = Some(eye);
    let eye = place.translation.with_y(eye);
    let looking = p.looking();
    shown.set_if_neq(if p.view == View::First { Visibility::Hidden } else { Visibility::Inherited });
    camera.rotation = looking;
    camera.translation = eye;
    if p.view == View::First { return; }
    let on = if let Going::Ride(on) = gait.going { Some(on) } else { None };
    let hide = SpatialQueryFilter::from_excluded_entities([Some(me), p.held, on].into_iter().flatten());
    let ball = Collider::sphere(0.15);
    let free = |from: Vec3, way: Vec3| match Dir3::new_and_length(way) {
        Ok((d, far)) => query.cast_shape(&ball, from, Quat::IDENTITY, d, &ShapeCastConfig::from_max_distance(far), &hide).map_or(far, |h| h.distance) / far,
        Err(_) => 1.0,
    };
    let side = looking * Vec3::X * 0.4;
    let shoulder = eye + side * free(eye, side);
    let distance = p.distance * p.far * if p.near { 0.5 } else { 1.0 };
    let back = looking * Vec3::Z * distance;
    let room = distance * free(shoulder, back);
    // In at once, so that no wall gets between; out again slowly.
    p.back = if room < p.back { room } else { p.back + (room - p.back) * (1.0 - (-5.0 * time.delta_secs()).exp()) };
    camera.translation = shoulder + looking * Vec3::Z * p.back;
}

/// The player used this.
#[derive(Message, Clone, Copy, Debug)]
pub struct Used { pub what: Entity, pub by: Entity }

/// What the player would use now.
#[derive(Resource, Default)]
pub struct Focus {
    pub target: Option<Entity>,
    /// Loose and light enough to pick up.
    pub portable: Option<Entity>,
}

/// Heavier things stay where they are. Kilograms.
const LIFT: f32 = 45.0;

fn focus(
    mut focus: ResMut<Focus>, query: SpatialQuery, cameras: Query<&Transform, With<EngineCamera>>, players: Query<(Entity, &Player, &Transform, &Walker, &Gait), Without<EngineCamera>>,
    usables: Query<(Entity, &Usable, &GlobalTransform, Option<&Walker>)>, bodies: Query<(&RigidBody, &ComputedMass)>,
    shapes: Query<(&Collider, &Position, &Rotation)>,
) {
    let mut new = Focus::default();
    if let (Ok(camera), Some((me, p, place, walker, gait))) = (cameras.single(), players.iter().next()) && p.active && !gait.going.busy() {
        let eye = place.translation + Vec3::Y * walker.height_now(gait) * 0.92;
        let ahead = camera.forward();
        let not_me = SpatialQueryFilter::from_excluded_entities([Some(me), p.held].into_iter().flatten());
        // From the camera, but the reach counts from the eyes.
        let offset = camera.translation.distance(eye);
        let hit = query.cast_ray(camera.translation, ahead, p.reach + offset, true, &not_me).filter(|h| (camera.translation + *ahead * h.distance).distance(eye) <= p.reach);
        if let Some(h) = &hit {
            if usables.get(h.entity).is_ok_and(|u| u.1.ready) { new.target = Some(h.entity); }
            if bodies.get(h.entity).is_ok_and(|(b, m)| *b == RigidBody::Dynamic && m.value() <= LIFT) { new.portable = Some(h.entity); }
        }
        if new.target.is_none() {
            // Things without a body, or only nearly looked at.
            new.target = usables.iter().filter(|u| u.1.ready).filter_map(|(e, _, at, walker)| {
                // People are spoken to in the face, and their place is at their feet.
                let (way, far) = Dir3::new_and_length(at.translation() + Vec3::Y * walker.map_or(0.0, |w| w.height * 0.8) - eye).ok()?;
                let aim = way.dot(*ahead);
                // Over the shoulder it is harder to look straight at something.
                // The middle of a car is far away even beside it.
                let near = shapes.get(e).map_or(far, |(c, at, turn)| c.project_point(at.0, *turn, eye, true).0.distance(eye).min(far));
                (near <= p.reach && aim > if p.view == View::First { 0.94 } else { 0.72 } && query.cast_ray(eye, way, far, true, &not_me).is_none_or(|h| h.entity == e || h.distance > far - 0.3)).then_some((e, aim))
            }).max_by(|a, b| a.1.total_cmp(&b.1)).map(|u| u.0);
        }
    }
    if (focus.target, focus.portable) != (new.target, new.portable) { *focus = new; }
}

fn use_things(
    controls: Controls, focus: Res<Focus>, mut usables: Query<&mut Usable>, (mut signals, mut used): (MessageWriter<Signal>, MessageWriter<Used>), time: Res<Time>,
    mut players: Query<(Entity, &mut Player)>, cameras: Query<&Transform, With<EngineCamera>>,
    mut bodies: Query<(&GlobalTransform, &mut LinearVelocity, &mut AngularVelocity), (With<RigidBody>, Without<Walker>)>,
) {
    let (Some((me, mut p)), Ok(camera)) = (players.iter_mut().next(), cameras.single()) else { return };
    let pressed = p.active && controls.just_pressed("use");
    if let Some(e) = p.held {
        let throw = p.active && controls.just_pressed("throw");
        let Ok((place, mut speed, mut turn)) = bodies.get_mut(e) else { p.held = None; return };
        let eye = camera.translation + camera.forward() * if p.view == View::First { 0.0 } else { p.back };
        let way = eye + camera.forward() * 1.35 - Vec3::Y * 0.15 - place.translation();
        if throw { speed.0 = camera.forward() * 9.0 + Vec3::Y; }
        // Dropped, thrown, or stuck behind something.
        if throw || pressed || way.length() > 2.5 { p.held = None; return; }
        speed.0 = (way * 12.0).clamp_length_max(8.0);
        turn.0 *= (-10.0 * time.delta_secs()).exp();
        return;
    }
    if !pressed { return; }
    if let Some(e) = focus.target && let Ok(mut u) = usables.get_mut(e) {
        signals.write(Signal { name: u.signal.clone(), from: Some(e), by: Some(me) });
        used.write(Used { what: e, by: me });
        if u.once { u.ready = false; }
    } else { p.held = focus.portable; }
}

/// Start over after dying, or after falling out of the world.
pub(crate) fn begin_again(mut died: MessageReader<Died>, mut players: Query<(Entity, &mut Player, &mut Transform, &mut Gait, &mut Health)>) {
    let dead: Vec<Entity> = died.read().map(|d| d.who).collect();
    for (e, mut p, mut place, mut gait, mut health) in &mut players {
        if !dead.contains(&e) && place.translation.y > p.start.translation.y - 150.0 { continue; }
        let start = p.start;
        (p.held, p.lock) = (None, None);
        p.put(&mut place, &mut gait, start);
        health.points = health.most;
    }
}

// ---------------------------------------------------------------- on the screen

/// The hint and message texts. Hide or restyle them as you like.
#[derive(Component)]
pub struct Hint;
#[derive(Component)]
pub struct HealthBar;

fn draw_hud(mut commands: Commands) {
    let line = |size: f32| (Text::default(), TextFont { font_size: FontSize::Px(size), ..default() }, TextShadow { offset: Vec2::splat(1.0), color: Color::BLACK }, TextLayout::justify(Justify::Center));
    commands.spawn((DespawnOnExit(Mode::Play), Node { position_type: PositionType::Absolute, width: percent(100), bottom: percent(12), flex_direction: FlexDirection::Column, row_gap: px(10), align_items: AlignItems::Center, ..default() }, children![
        (crate::logic::Words::default(), line(20.0), Node { max_width: px(760), ..default() }),
        (Hint, line(16.0)),
        (HealthBar, Visibility::Hidden, Node { width: px(220), height: px(6), ..default() }, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)), children![(Node { height: percent(100), ..default() }, BackgroundColor(Color::srgb(0.75, 0.22, 0.16)))]),
    ]));
}

fn hints(
    mut hint: Query<&mut Text, With<Hint>>, focus: Res<Focus>, controls: Controls, usables: Query<&Usable>, players: Query<(&Player, &Health, Option<&crate::combat::Fighter>, &Gait)>,
    mut bars: Query<(&mut Visibility, &Children), With<HealthBar>>, mut nodes: Query<&mut Node>,
) {
    let Some((player, health, fighter, gait)) = players.iter().next() else { return };
    let text = if controls.blocked() || !player.active { String::new() }
        else if matches!(gait.going, Going::Ride(_)) { format!("[{}]  Get off", controls.hint("use")) }
        else if player.held.is_some() { format!("[{}]  Put down     [{}]  Throw", controls.hint("use"), controls.hint("throw")) }
        else if let Some(u) = focus.target.and_then(|e| usables.get(e).ok()) { format!("[{}]  {}", controls.hint("use"), u.prompt) }
        else if focus.portable.is_some() { format!("[{}]  Pick up", controls.hint("use")) } else { String::new() };
    for mut t in &mut hint { if t.0 != text { t.0 = text.clone(); } }
    let part = (health.points / health.most.max(0.001)).clamp(0.0, 1.0);
    for (mut shown, children) in &mut bars {
        // Only while there is something to worry about. Who carries a weapon has a larger one.
        shown.set_if_neq(if part < 1.0 && fighter.is_none_or(|f| f.weapon.is_empty()) { Visibility::Inherited } else { Visibility::Hidden });
        for c in children { if let Ok(mut n) = nodes.get_mut(*c) && n.width != percent(part * 100.0) { n.width = percent(part * 100.0); } }
    }
}

pub(crate) struct PlayerPlugin;
impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<PlayerStart>().init_resource::<Focus>().add_message::<Used>()
            .add_systems(Update, (
                arrive.in_set(KitSystems::Prepare), steer.in_set(KitSystems::Think),
                (camera, focus, use_things, hints).chain().after(KitSystems::Move).before(KitSystems::React).run_if(in_state(Mode::Play)),
                (begin_again.in_set(KitSystems::React), cursor.run_if(in_state(Mode::Play))),
            ))
            .add_systems(OnEnter(Mode::Play), draw_hud)
            .add_systems(OnExit(Mode::Play), release);
    }
}
