//! What makes a flat level a game: things to collect, numbers that count, shots, checkpoints, and using things.
use super::{FlatView, LAYER, Picture, walk::{Critter, Hero, Home, Stride, Walk2d, hurt}};
use crate::{KitSystems, input::Controls, logic::{Health, Inside, Signal, Usable, Zone}, player::Hint, save::Vars, sound::{Sound, Sounds}};
use avian3d::prelude::*;
use bevy::{prelude::*, window::PrimaryWindow};
use stillwood::{EditorPresent, prelude::*};

/// Is gone once the hero touches it, and counts.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Pickup {
    /// The number that grows, such as "coins". A screen shows it with `{coins}`.
    pub number: String,
    pub add: f32,
    pub heal: f32,
    pub signal: String,
    /// A sound file.
    pub sound: String,
    /// How close the hero must come.
    pub reach: f32,
}
impl Default for Pickup { fn default() -> Self { Self { number: "coins".into(), add: 1.0, heal: 0.0, signal: String::new(), sound: String::new(), reach: 0.7 } } }

/// Changes a number on a signal, and sends another signal when it gets somewhere: all coins found, no lives left.
/// Numbers go along from level to level and are part of saved games.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Count {
    pub number: String,
    /// Given to it when the level begins, unless it has a value already.
    pub start: f32,
    pub on: String,
    pub add: f32,
    /// Sends `send` once the number is here, or beyond.
    pub goal: f32,
    pub send: String,
}
impl Default for Count { fn default() -> Self { Self { number: "coins".into(), start: 0.0, on: String::new(), add: 1.0, goal: 10.0, send: String::new() } } }

/// The hero begins again here after touching the `Zone` of this object.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[require(Zone)]
pub struct Checkpoint;

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Aim {
    /// Where the figure looks, or the object's own right side.
    #[default]
    Ahead,
    Cursor,
    /// At the hero, when close enough to be hit.
    Hero,
    /// At the nearest critter, for towers and other friends.
    Critter,
}

/// Shoots. The shots of a hero and its friends hit everything with `Health` and a body, all others only the hero.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Shooter {
    /// A control such as "throw", for a hero. Empty for things that shoot by themselves.
    pub button: String,
    /// Or at this signal.
    pub on: String,
    /// Seconds between shots.
    pub every: f32,
    pub aim: Aim,
    pub speed: f32,
    pub reach: f32,
    pub harm: f32,
    /// How much shots are pulled down, as a share of the level's gravity.
    pub drop: f32,
    pub file: String,
    pub size: f32,
    pub color: Color,
    pub sound: String,
    /// On the side of the hero.
    pub friendly: bool,
}
impl Default for Shooter {
    fn default() -> Self { Self { button: String::new(), on: String::new(), every: 0.4, aim: Aim::Ahead, speed: 12.0, reach: 12.0, harm: 34.0, drop: 0.0, file: String::new(), size: 0.3, color: Color::srgb(1.0, 0.85, 0.3), sound: String::new(), friendly: false } }
}

#[derive(Component)]
struct Waiting(f32);
#[derive(Component)]
pub struct Shot { velocity: Vec2, left: f32, harm: f32, drop: f32, from: Entity, friendly: bool }

fn collect(
    mut commands: Commands, mut heroes: Query<(Entity, &Transform, &Walk2d, &mut Health), With<Hero>>, things: Query<(Entity, &Pickup, &GlobalTransform, &InheritedVisibility)>,
    mut vars: ResMut<Vars>, mut signals: MessageWriter<Signal>, mut sounds: Sounds,
) {
    for (hero, at, w, mut health) in &mut heroes {
        for (e, p, place, seen) in &things {
            let far = ((place.translation() - at.translation).xy().abs() - w.size * 0.5).max(Vec2::ZERO).length();
            if far > (p.reach - 0.35).max(0.05) || !seen.get() { continue; }
            // Nothing is wasted on the healthy.
            if p.heal > 0.0 && p.number.is_empty() && health.points >= health.most { continue; }
            if !p.number.is_empty() { let new = vars.number(&p.number) + p.add as f64; vars.set(&p.number, new); }
            if p.heal != 0.0 { health.points = (health.points + p.heal).min(health.most); }
            if !p.signal.is_empty() { signals.write(Signal { name: p.signal.clone(), from: Some(e), by: Some(hero) }); }
            if !p.sound.is_empty() { sounds.play(&Sound { file: p.sound.clone(), range: 0.0, ..default() }, place.translation(), None); }
            commands.entity(e).try_despawn();
        }
    }
}

/// The value a number had when it was last looked at.
#[derive(Component)]
struct Last(f64);
fn count(mut commands: Commands, mut counts: Query<(Entity, &Count, Option<&mut Last>)>, mut vars: ResMut<Vars>, mut heard: MessageReader<Signal>, mut commands_out: Local<Vec<Signal>>) {
    let heard: Vec<String> = heard.read().map(|s| s.name.clone()).collect();
    for (_, c, _) in &counts {
        if c.number.is_empty() { continue; }
        if vars.text(&c.number).is_empty() { vars.set(&c.number, c.start); }
        let times = heard.iter().filter(|h| !h.is_empty() && **h == c.on).count();
        if times > 0 { let new = vars.number(&c.number) + (c.add * times as f32) as f64; vars.set(&c.number, new); }
    }
    for (e, c, last) in &mut counts {
        let now = vars.number(&c.number);
        // Counting down reaches a goal from above. A goal that is reached already says nothing.
        let there = |v: f64| if c.add < 0.0 { v <= c.goal as f64 } else { v >= c.goal as f64 };
        let before = last.as_ref().map_or(now, |l| l.0);
        if there(now) && !there(before) && !c.send.is_empty() { commands_out.push(Signal { name: c.send.clone(), from: Some(e), by: None }); }
        match last { Some(mut l) => if l.0 != now { l.0 = now; }, None => { commands.entity(e).try_insert(Last(now)); } }
    }
    for s in commands_out.drain(..) { commands.write_message(s); }
}

fn checkpoint(points: Query<(&GlobalTransform, &Inside), With<Checkpoint>>, mut heroes: Query<(Entity, &mut Home)>) {
    for (at, inside) in &points { for (e, mut home) in &mut heroes { if inside.who.contains(&e) && home.0.xy() != at.translation().xy() { home.0 = at.translation().xy().extend(home.0.z); } } }
}

/// The point of the level below the cursor.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Cursor<'w, 's> { window: Query<'w, 's, &'static Window, With<PrimaryWindow>>, camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<EngineCamera>> }
impl Cursor<'_, '_> {
    pub fn place(&self) -> Option<Vec2> {
        let (camera, eye) = self.camera.single().ok()?;
        camera.viewport_to_world(eye, self.window.single().ok()?.cursor_position()?).ok().map(|r| r.origin.xy())
    }
}

fn shoot(
    mut commands: Commands, mut all: Query<(Entity, &Shooter, &GlobalTransform, Option<&Stride>, Option<&Walk2d>, Has<Hero>, Option<&mut Waiting>)>, (heroes, critters): (Query<&Transform, With<Hero>>, Query<&Transform, With<Critter>>),
    (controls, cursor, time): (Controls, Cursor, Res<Time>), mut heard: MessageReader<Signal>, mut sounds: Sounds,
) {
    let heard: Vec<String> = heard.read().map(|s| s.name.clone()).filter(|s| !s.is_empty()).collect();
    for (e, g, place, stride, body, hero, waiting) in &mut all {
        let Some(mut waiting) = waiting else { commands.entity(e).try_insert(Waiting(if hero { 0.0 } else { g.every })); continue };
        waiting.0 -= time.delta_secs();
        let asked = heard.contains(&g.on);
        let wants = asked || (waiting.0 <= 0.0 && if g.button.is_empty() { g.on.is_empty() && !hero } else { controls.pressed(&g.button) });
        if !wants { continue; }
        let at = place.translation().xy();
        let ahead = stride.map_or(place.rotation().mul_vec3(Vec3::X).xy(), |s| s.face).normalize_or(Vec2::X);
        let way = match g.aim {
            Aim::Ahead => Some(ahead),
            Aim::Cursor => cursor.place().map(|c| (c - at).normalize_or(ahead)),
            Aim::Critter => critters.iter().map(|h| h.translation.xy() - at).filter(|d| d.length() < g.reach).min_by(|a, b| a.length().total_cmp(&b.length())).map(|d| d.normalize_or(ahead)),
            Aim::Hero => heroes.iter().map(|h| h.translation.xy() - at).find(|d| d.length() < g.reach).map(|d| d.normalize_or(ahead)),
        };
        let Some(way) = way else { continue };
        waiting.0 = g.every.max(0.02);
        let start = at + way * body.map_or(0.3, |b| b.size.min_element() * 0.5);
        commands.spawn((
            Shot { velocity: way * g.speed, left: g.reach / g.speed.max(0.1), harm: g.harm, drop: g.drop, from: e, friendly: hero || g.friendly }, DespawnOnExit(Mode::Play), Unsaved,
            Picture { file: g.file.clone(), size: Vec2::splat(g.size), color: g.color, round: true, layer: 5, ..default() }, Transform::from_translation(start.extend(0.0)).with_rotation(Quat::from_rotation_z(way.to_angle())),
        ));
        if !g.sound.is_empty() { sounds.play(&Sound { file: g.sound.clone(), range: 30.0, ..default() }, place.translation(), None); }
    }
}

fn fly(
    mut commands: Commands, mut shots: Query<(Entity, &mut Shot, &mut Transform)>, query: SpatialQuery, (time, gravity): (Res<Time>, Res<Gravity>), walkers: Query<Entity, (With<Walk2d>, Without<Hero>)>, heroes: Query<Entity, With<Hero>>,
    mut bodies: Query<(&mut Health, Option<&mut Stride>, Option<(&Hero, &Walk2d)>), Without<Shot>>,
) {
    let dt = time.delta_secs();
    for (e, mut shot, mut place) in &mut shots {
        shot.left -= dt;
        let pull = gravity.0.xy() * shot.drop;
        shot.velocity += pull * dt;
        let step = shot.velocity * dt;
        let mut ignored = vec![shot.from];
        if shot.friendly { ignored.extend(heroes.iter()); } else { ignored.extend(walkers.iter()); }
        let hit = Dir3::new(step.extend(0.0)).ok().and_then(|d| query.cast_ray(place.translation.with_z(0.0), d, step.length(), true, &SpatialQueryFilter::from_excluded_entities(ignored)));
        if let Some(h) = &hit && let Ok((mut health, stride, hero)) = bodies.get_mut(h.entity) {
            match (stride, hero) {
                (Some(mut s), Some((hero, w))) => if s.safe <= 0.0 { hurt(&mut health, &mut s, shot.harm, hero.safe, shot.velocity, w.seen); },
                _ => health.points -= shot.harm,
            }
        }
        if hit.is_some() || shot.left <= 0.0 { commands.entity(e).try_despawn(); continue; }
        place.translation += step.extend(0.0);
        if shot.drop != 0.0 { place.rotation = Quat::from_rotation_z(shot.velocity.to_angle()); }
    }
}

/// The nearest thing within reach is used by the button. Things are also used by clicking on them, for games without a hero.
fn use_things(
    controls: Controls, cursor: Cursor, buttons: Res<ButtonInput<MouseButton>>, heroes: Query<(Entity, &Hero, &Transform)>, views: Query<(), With<FlatView>>,
    mut things: Query<(Entity, &mut Usable, &GlobalTransform, Option<&Picture>, Option<&crate::block::Block>, &InheritedVisibility)>, mut hint: Query<&mut Text, With<Hint>>, mut signals: MessageWriter<Signal>,
) {
    if views.is_empty() { return; }
    let hero = heroes.iter().next();
    let half = |p: Option<&Picture>, b: Option<&crate::block::Block>| p.map(|p| p.size).or(b.map(|b| b.size.xy())).unwrap_or(Vec2::ONE) * 0.5;
    let mut near = None;
    if let Some((_, h, at)) = hero {
        near = things.iter().filter(|t| t.1.ready && t.5.get()).map(|(e, u, t, p, b, _)| (e, u.prompt.clone(), ((t.translation() - at.translation).xy().abs() - half(p, b)).max(Vec2::ZERO).length())).filter(|t| t.2 <= h.reach).min_by(|a, b| a.2.total_cmp(&b.2));
    }
    let clicked = if buttons.just_pressed(MouseButton::Left) && !controls.blocked() { cursor.place().and_then(|c| things.iter()
        .filter(|(_, u, t, p, b, seen)| u.ready && seen.get() && (t.affine().inverse().transform_point3(c.extend(t.translation().z)).xy().abs().cmple(half(*p, *b)).all()) && hero.is_none_or(|(_, h, at)| at.translation.xy().distance(t.translation().xy()) <= h.reach + half(*p, *b).length()))
        .max_by(|a, b| a.3.map_or(0, |p| p.layer).cmp(&b.3.map_or(0, |p| p.layer))).map(|t| t.0)) } else { None };
    let text = near.as_ref().filter(|n| !n.1.is_empty() && !controls.blocked()).map_or(String::new(), |n| format!("[{}]  {}", controls.hint("use"), n.1));
    for mut t in &mut hint { if t.0 != text { t.0 = text.clone(); } }
    let chosen = clicked.or(near.filter(|_| controls.just_pressed("use")).map(|n| n.0));
    let Some((e, mut u, ..)) = chosen.and_then(|e| things.get_mut(e).ok()) else { return };
    signals.write(Signal { name: u.signal.clone(), from: Some(e), by: hero.map(|h| h.0) });
    if u.once { u.ready = false; }
}

/// Numbers belong to one run of the game. The editor begins a new one each time.
fn forget(mut commands: Commands, mut vars: ResMut<Vars>, editor: Option<Res<EditorPresent>>, all: Query<Entity, Or<(With<Last>, With<Waiting>)>>) {
    if editor.is_some() { vars.0.clear(); }
    for e in &all { commands.entity(e).try_remove::<(Last, Waiting)>(); }
}

/// In the editor, outlines for what cannot be seen in a flat level.
fn marks(mut gizmos: Gizmos, views: Query<(&FlatView, &GlobalTransform), With<Placed>>, walkers: Query<(&Walk2d, &GlobalTransform, Has<Hero>, Option<&Critter>), (With<Placed>, Without<crate::particles::SeenBy>)>, shooters: Query<(&Shooter, &GlobalTransform), With<Placed>>) {
    let Some((v, at)) = views.iter().next() else { return };
    let z = LAYER * 60.0;
    let mut frame = |at: Vec2, size: Vec2, color: Color| gizmos.rect(Isometry3d::from_translation(at.extend(z)), size, color);
    let middle = at.translation().xy();
    frame(middle, Vec2::new(v.height * 16.0 / 9.0, v.height), Color::srgba(1.0, 1.0, 1.0, 0.35));
    if v.limits != Vec2::ZERO { frame(middle, v.limits, Color::srgba(1.0, 0.8, 0.3, 0.6)); }
    for (w, t, hero, _) in &walkers { frame(t.translation().xy(), w.size, if hero { Color::srgb(0.4, 0.75, 1.0) } else { Color::srgb(1.0, 0.45, 0.35) }); }
    for (_, t, _, c) in &walkers { if let Some(c) = c.filter(|c| c.sight > 0.0) { gizmos.circle(Isometry3d::from_translation(t.translation().with_z(z)), c.sight, Color::srgba(1.0, 0.45, 0.35, 0.3)); } }
    for (s, t) in &shooters { if matches!(s.aim, Aim::Hero | Aim::Critter) { gizmos.circle(Isometry3d::from_translation(t.translation().with_z(z)), s.reach, Color::srgba(1.0, 0.8, 0.3, 0.3)); } }
}

pub(crate) struct PlayPlugin;
impl Plugin for PlayPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Pickup>().game_component::<Count>().game_component::<Checkpoint>().game_component::<Shooter>()
            .add_systems(Update, ((collect, count, checkpoint, shoot, fly).chain().in_set(KitSystems::React), use_things.after(KitSystems::Move).before(KitSystems::React).run_if(in_state(Mode::Play))))
            .add_systems(OnExit(Mode::Play), forget);
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}
