//! Timelines: objects, lights, effects, cameras and signals that follow keys over time. For cutscenes, machines,
//! moving platforms and everything that should change its look while the game runs.
use crate::{KitSystems, flat::{Pose, Picture, walk::Hero}, lamp::Lamp, logic::{Say, Signal, Words}, player::Player};
use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, RigidBody, Rotation};
use bevy::{ecs::entity::EntityHashMap, platform::collections::HashMap, prelude::*};
use serde::{Deserialize, Serialize};
use stillwood::{prelude::*, settings::Settings};

/// How a value gets from one key to the next.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Ease {
    /// Starts and stops softly.
    #[default]
    Smooth,
    Line,
    /// Stays, and jumps at the next key.
    Hold,
    /// Slowly at first.
    In,
    /// Slowly at the end.
    Out,
    /// Hops at the end like a ball.
    Bounce,
    /// Goes a little too far and comes back.
    Spring,
}
impl Ease {
    pub const ALL: [(Self, &str); 7] = [(Self::Smooth, "Smooth"), (Self::Line, "Even"), (Self::Hold, "Jump"), (Self::In, "Slow start"), (Self::Out, "Slow end"), (Self::Bounce, "Bounce"), (Self::Spring, "Spring")];
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Smooth => t * t * (3.0 - 2.0 * t),
            Self::Line => t,
            Self::Hold => if t >= 1.0 { 1.0 } else { 0.0 },
            Self::In => t * t * t,
            Self::Out => 1.0 - (1.0 - t).powi(3),
            Self::Bounce => {
                let (n, d) = (7.5625, 2.75);
                if t < 1.0 / d { n * t * t } else if t < 2.0 / d { let t = t - 1.5 / d; n * t * t + 0.75 } else if t < 2.5 / d { let t = t - 2.25 / d; n * t * t + 0.9375 } else { let t = t - 2.625 / d; n * t * t + 0.984375 }
            }
            Self::Spring => if t >= 1.0 { 1.0 } else { 1.0 - (-6.0 * t).exp() * (t * 14.0).cos() * (1.0 - t * t) },
        }
    }
}

/// What a track changes.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[reflect(Default)]
pub enum What {
    /// Metres from where the object stands, along its own axes.
    #[default]
    Place,
    /// Degrees around its own axes.
    Turn,
    /// Times its own size.
    Size,
    /// Of blocks, pictures and lamps. The last number is how solid it is, for fading.
    Color,
    /// Times the strength of a lamp, the amount of an effect or the loudness of a sound.
    Strength,
    /// Seen at 1, hidden at 0.
    Show,
    /// Which frame of a sheet a picture shows.
    Frame,
    /// At 1 the game is seen from this object.
    Camera,
    /// How fast the whole game runs.
    Speed,
    /// Sends the text as a signal.
    Signal,
    /// Shows the text for as many seconds as the number says.
    Say,
}
impl What {
    pub const ALL: [(Self, &str); 11] = [(Self::Place, "Place"), (Self::Turn, "Turn"), (Self::Size, "Size"), (Self::Color, "Color"), (Self::Strength, "Strength"), (Self::Show, "Show"), (Self::Frame, "Frame"), (Self::Camera, "Camera"), (Self::Speed, "Speed of the game"), (Self::Signal, "Signal"), (Self::Say, "Words")];
    /// Without any change.
    pub fn rest(self) -> Vec4 { match self { Self::Place | Self::Turn | Self::Frame | Self::Signal => Vec4::ZERO, Self::Say => Vec4::splat(3.0), _ => Vec4::ONE } }
    /// How many numbers a key has.
    pub fn count(self) -> usize { match self { Self::Place | Self::Turn | Self::Size => 3, Self::Color => 4, Self::Signal => 0, _ => 1 } }
    /// Something that happens at a moment, and not a value in between.
    pub fn event(self) -> bool { matches!(self, Self::Signal | Self::Say) }
    /// Belongs to an object, and not to the whole game.
    pub fn of_object(self) -> bool { !matches!(self, Self::Speed | Self::Signal | Self::Say) }
}

#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
pub struct Key {
    /// Seconds.
    pub time: f32,
    pub value: Vec4,
    pub text: String,
    /// The way to the next key.
    pub ease: Ease,
}
impl Default for Key { fn default() -> Self { Self { time: 0.0, value: Vec4::ZERO, text: String::new(), ease: Ease::Smooth } } }

#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct Track {
    /// The name of an object. Empty is the one with the timeline.
    pub target: String,
    pub what: What,
    pub keys: Vec<Key>,
}
impl Track {
    pub fn at(&self, time: f32) -> Option<Vec4> { curve(&self.keys, time) }
    /// Puts a key here, or changes the one that is here already. Returns its number.
    pub fn put(&mut self, time: f32, value: Vec4) -> usize {
        if let Some(i) = self.keys.iter().position(|k| (k.time - time).abs() < 0.02) { self.keys[i].value = value; return i; }
        let i = self.keys.iter().position(|k| k.time > time).unwrap_or(self.keys.len());
        let ease = if i > 0 { self.keys[i - 1].ease } else { Ease::Smooth };
        self.keys.insert(i, Key { time, value, text: String::new(), ease });
        i
    }
    pub fn sort(&mut self) { self.keys.sort_by(|a, b| a.time.total_cmp(&b.time)); }
}
/// The value between keys, which are in order.
pub fn curve(keys: &[Key], time: f32) -> Option<Vec4> {
    let after = keys.iter().position(|k| k.time > time);
    Some(match after {
        Some(0) => keys[0].value,
        None => keys.last()?.value,
        Some(i) => { let (a, b) = (&keys[i - 1], &keys[i]); a.value + (b.value - a.value) * a.ease.at((time - a.time) / (b.time - a.time).max(1e-5)) }
    })
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Again {
    /// Once, and everything stays as it is at the end.
    #[default]
    Once,
    /// From the start again. A signal stops and starts it.
    Loop,
    /// Forwards with one signal and backwards with the next: gates, drawers. Without a signal, to and fro.
    Turns,
}

/// Plays its tracks from the start of the game, or at a signal.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Timeline {
    pub on: String,
    /// Seconds.
    pub length: f32,
    pub again: Again,
    /// Times as fast.
    pub speed: f32,
    /// The player stands still until it is over, with black bars above and below.
    pub cutscene: bool,
    /// Sent at the end.
    pub done: String,
    pub tracks: Vec<Track>,
}
impl Default for Timeline { fn default() -> Self { Self { on: String::new(), length: 4.0, again: Again::Once, speed: 1.0, cutscene: false, done: String::new(), tracks: Vec::new() } } }
impl Timeline {
    /// A small show to begin with.
    pub fn bob() -> Self { Self { length: 3.0, again: Again::Loop, tracks: vec![Track { keys: vec![Key::default(), Key { time: 1.5, value: Vec4::Y * 0.4, ..default() }, Key { time: 3.0, ..default() }], ..default() }], ..default() } }
}

/// How far a timeline has got. Part of saved games.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Clock {
    pub time: f32,
    pub playing: bool,
    pub back: bool,
    /// Where the objects of its tracks stood.
    pub homes: Vec<Option<Transform>>,
    /// Has ever played. Until then nothing is touched.
    pub begun: bool,
}

/// A colour in place of the object's own, until the game stops.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Tint(pub Color);
/// Times the strength of a lamp, effect or sound.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Power(pub f32);
/// Was hidden or shown by the game, and has to be seen again in the editor.
#[derive(Component)]
pub(crate) struct Veiled;
/// Where a solid object that pushes others should be. It gets there in step with the physics.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Heading(pub Transform);

/// The place of an object at one moment, from where it stands by itself.
pub fn pose(home: &Transform, place: Option<Vec4>, turn: Option<Vec4>, size: Option<Vec4>) -> Transform {
    let r = turn.unwrap_or(Vec4::ZERO).truncate() * (std::f32::consts::PI / 180.0);
    Transform {
        translation: home.translation + home.rotation * place.unwrap_or(Vec4::ZERO).truncate(),
        rotation: home.rotation * Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z),
        scale: home.scale * size.unwrap_or(Vec4::ONE).truncate(),
    }
}
/// The other way: how far an object is from home, in the numbers of keys. Turns are given close to `near`, since a whole turn looks like none.
pub fn unpose(home: &Transform, now: &Transform, near: Vec3) -> (Vec3, Vec3, Vec3) {
    let back = home.rotation.inverse();
    let (y, x, z) = (back * now.rotation).normalize().to_euler(EulerRot::YXZ);
    let turn = Vec3::new(x, y, z) * (180.0 / std::f32::consts::PI);
    let turn = Vec3::from_array(std::array::from_fn(|i| turn[i] + ((near[i] - turn[i]) / 360.0).round() * 360.0));
    (back * (now.translation - home.translation), turn, now.scale / home.scale.max(Vec3::splat(1e-6)))
}

/// Objects by name.
pub fn by_name(world: &mut World) -> HashMap<String, Entity> {
    // This level counts before those around it.
    let mut all: Vec<(bool, String, Entity)> = world.query_filtered::<(Entity, &Name, Has<Piece>), (With<Placed>, InWorld)>().iter(world).map(|(e, n, p)| (!p, n.to_string(), e)).collect();
    all.sort_by_key(|n| n.0);
    all.into_iter().map(|(_, n, e)| (n, e)).collect()
}
/// The object of a track.
pub fn target(e: Entity, track: &Track, names: &HashMap<String, Entity>) -> Option<Entity> { if track.target.is_empty() { Some(e) } else { names.get(&track.target).copied() } }

/// Give every object of the timeline the look it has at `time`. Returns where each is put, and the object the game is seen from.
pub fn show(world: &mut World, e: Entity, line: &Timeline, time: f32, homes: &[Option<Transform>], names: &HashMap<String, Entity>) -> (EntityHashMap<Transform>, Option<Entity>) {
    let mut places: EntityHashMap<(Transform, [Option<Vec4>; 3])> = default();
    let mut camera = None;
    for (i, track) in line.tracks.iter().enumerate() {
        let (Some(value), Some(on)) = (track.at(time), target(e, track, names)) else { continue };
        if track.what.event() || world.get_entity(on).is_err() { continue; }
        match track.what {
            What::Place | What::Turn | What::Size => if let Some(home) = homes.get(i).copied().flatten() { places.entry(on).or_insert((home, [None; 3])).1[match track.what { What::Place => 0, What::Turn => 1, _ => 2 }] = Some(value); },
            What::Color => { let v = (value.clamp(Vec4::ZERO, Vec4::splat(8.0)) * 128.0).round() / 128.0; let t = Tint(Color::srgba(v.x, v.y, v.z, v.w)); if world.get::<Tint>(on) != Some(&t) { world.entity_mut(on).insert(t); } }
            What::Strength => { let p = Power(value.x.max(0.0)); if world.get::<Power>(on) != Some(&p) { world.entity_mut(on).insert(p); } }
            What::Show => { let v = if value.x >= 0.5 { Visibility::Inherited } else { Visibility::Hidden }; if world.get::<Visibility>(on).is_some_and(|o| *o != v) { world.entity_mut(on).insert((v, Veiled)); } }
            What::Frame => { let frame = Some(value.x.max(0.0) as u32); if world.get::<Picture>(on).is_some() { let mut p = world.get::<Pose>(on).copied().unwrap_or(Pose { scale: Vec2::ONE, ..default() }); if p.frame != frame { p.frame = frame; world.entity_mut(on).insert(p); } } }
            What::Camera => if value.x >= 0.5 { camera = Some(on); },
            _ => {}
        }
    }
    (places.into_iter().map(|(e, (home, [p, t, s]))| (e, pose(&home, p, t, s))).collect(), camera)
}
/// Where the objects of all tracks stand now.
pub fn homes(world: &World, e: Entity, line: &Timeline, names: &HashMap<String, Entity>) -> Vec<Option<Transform>> { line.tracks.iter().map(|t| world.get::<Transform>(target(e, t, names)?).copied()).collect() }

fn play(world: &mut World, mut reader: Local<bevy::ecs::message::MessageCursor<Signal>>) {
    let heard: Vec<String> = reader.read(world.resource::<Messages<Signal>>()).map(|s| s.name.clone()).filter(|n| !n.is_empty()).collect();
    let new: Vec<(Entity, bool)> = world.query_filtered::<(Entity, &Timeline), Without<Clock>>().iter(world).map(|(e, t)| (e, t.on.is_empty())).collect();
    for (e, playing) in new { world.entity_mut(e).insert(Clock { playing, begun: playing, ..default() }); }
    let all: Vec<Entity> = world.query::<(Entity, &Timeline, &Clock)>().iter(world).filter(|(_, l, c)| c.playing || !l.on.is_empty() && heard.contains(&l.on)).map(|t| t.0).collect();
    let (mut seen, mut scene, mut speed) = (None, false, None);
    if !all.is_empty() {
        let (names, dt) = (by_name(world), world.resource::<Time>().delta_secs());
        for e in all {
            let (Some(line), Some(mut clock)) = (world.get::<Timeline>(e).cloned(), world.get::<Clock>(e).cloned()) else { continue };
            let length = line.length.max(0.01);
            let mut before = clock.time;
            for _ in heard.iter().filter(|h| **h == line.on) {
                match line.again {
                    Again::Once => { (clock.time, clock.playing, clock.back) = (0.0, true, false); before = -1.0; }
                    Again::Loop => { clock.playing = !clock.playing; if !clock.begun { before = -1.0; } }
                    Again::Turns => { if clock.begun { clock.back = !clock.back; } else { before = -1.0; } clock.playing = true; }
                }
                clock.begun = true;
            }
            if !clock.playing { world.entity_mut(e).insert(clock); continue; }
            if clock.homes.len() != line.tracks.len() { clock.homes = homes(world, e, &line, &names); before = -1.0; }
            let step = dt * line.speed.max(0.0);
            let mut spans = Vec::new();
            let mut over = false;
            if clock.back { clock.time -= step; } else { clock.time += step; }
            if clock.time >= length && !clock.back {
                match line.again {
                    Again::Loop => { spans.push((before, length)); clock.time %= length; spans.push((-1.0, clock.time)); }
                    Again::Turns if line.on.is_empty() => { spans.push((before, length)); (clock.time, clock.back) = (length, true); }
                    _ => { spans.push((before, length)); clock.time = length; over = true; }
                }
            } else if clock.time <= 0.0 && clock.back { clock.time = 0.0; if line.on.is_empty() { clock.back = false; } else { over = true; } } else if !clock.back { spans.push((before, clock.time)); }
            if over { clock.playing = false; }
            // What happens at a moment, and only on the way forwards.
            for (from, to) in spans { for t in line.tracks.iter().filter(|t| t.what.event()) { for k in t.keys.iter().filter(|k| k.time > from && k.time <= to) {
                if t.what == What::Signal { if !k.text.is_empty() { world.write_message(Signal { name: k.text.clone(), from: Some(e), by: None }); } } else { say(world, &k.text, k.value.x); }
            } } }
            let (places, camera) = show(world, e, &line, clock.time, &clock.homes, &names);
            for (on, place) in places { put(world, on, place); }
            if !over { if camera.is_some() { seen = camera; } scene |= line.cutscene; if let Some(v) = line.tracks.iter().find(|t| t.what == What::Speed).and_then(|t| t.at(clock.time)) { speed = Some(v.x); } }
            if over && !line.done.is_empty() { world.write_message(Signal { name: line.done.clone(), from: Some(e), by: None }); }
            world.entity_mut(e).insert(clock);
        }
    }
    let mut d = world.resource_mut::<Director>();
    if d.line != seen { d.line = seen; }
    if d.scene != scene { d.scene = scene; }
    d.speed = speed;
}

pub fn say(world: &mut World, text: &str, seconds: f32) {
    let words = crate::script::fill(world, text);
    for mut w in world.query::<&mut Words>().iter_mut(world) { *w = Words { text: words.clone(), left: if seconds > 0.0 { seconds } else { Say::default().seconds } }; }
}
/// Move an object, in step with the physics if it pushes others.
pub fn put(world: &mut World, e: Entity, place: Transform) {
    let Ok(mut e) = world.get_entity_mut(e) else { return };
    if e.get::<RigidBody>() == Some(&RigidBody::Kinematic) { e.insert(Heading(place)); return; }
    if let Some(mut t) = e.get_mut::<Transform>() { t.set_if_neq(place); }
}

/// The speed that brings a body there within one step.
pub(crate) fn toward(want: &Transform, at: &Position, turned: &Rotation, dt: f32) -> (Vec3, Vec3) {
    let turn = (want.rotation * turned.0.inverse()).normalize();
    ((want.translation - at.0) / dt, if turn.w < 0.0 { -turn } else { turn }.to_scaled_axis() / dt)
}
fn drive(mut bodies: Query<(&Heading, &RigidBody, &Position, &Rotation, &mut LinearVelocity, &mut AngularVelocity, &mut Transform)>, time: Res<Time>) {
    let dt = time.delta_secs();
    if dt <= 0.0 { return; }
    for (h, body, at, turned, mut speed, mut spin, mut place) in &mut bodies {
        if *body != RigidBody::Kinematic { continue; }
        let new = toward(&h.0, at, turned, dt);
        if speed.0 != new.0 { speed.0 = new.0; }
        if spin.0 != new.1 { spin.0 = new.1; }
        if place.scale != h.0.scale { place.scale = h.0.scale; }
    }
}

// ---------------------------------------------------------------- the camera

/// A place to see the game from. It looks along its -Z, or at an object.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Viewpoint {
    /// Seen from here after this signal, until the next.
    pub on: String,
    /// The name of an object, or `player`.
    pub look_at: String,
    /// Degrees from top to bottom.
    pub angle: f32,
    /// Seconds to glide here. 0 cuts.
    pub glide: f32,
}
impl Default for Viewpoint { fn default() -> Self { Self { on: String::new(), look_at: String::new(), angle: 40.0, glide: 0.0 } } }

/// Who holds the camera, how it shakes, and how fast time goes.
#[derive(Resource, Default)]
pub struct Director {
    /// Chosen by a timeline, and by a signal or script.
    line: Option<Entity>,
    pub held: Option<Entity>,
    scene: bool,
    speed: Option<f32>,
    /// How fast time goes, and for how many seconds.
    pub slow: Option<(f32, f32)>,
    /// Metres and seconds left, of how many.
    shake: Vec<(f32, f32, f32)>,
    now: Option<Entity>,
    /// What the camera leaves, how much of the new view there is, and how long that takes.
    from: Transform,
    share: f32,
    glide: f32,
    /// The camera of the game itself, and what was made of it last.
    base: Transform,
    last: Option<Transform>,
    fov: Option<f32>,
    stilled: bool,
    slowed: bool,
    age: f32,
}
impl Director {
    /// A cutscene runs, in which nobody obeys the player.
    pub fn cutscene(&self) -> bool { self.scene }
    /// `power` in metres, about 0.05 for a step of a giant and 0.4 for an explosion next to the player.
    pub fn shake(&mut self, power: f32, seconds: f32) { if power > 0.0 && seconds > 0.0 { self.shake.push((power.min(3.0), seconds, seconds)); } }
}

fn hear(mut signals: MessageReader<Signal>, points: Query<(Entity, &Viewpoint)>, mut director: ResMut<Director>) {
    for s in signals.read().filter(|s| !s.name.is_empty()) { for (e, v) in &points { if v.on == s.name { director.held = if director.held == Some(e) { None } else { Some(e) }; } } }
}

#[derive(Component)]
struct Bar;

fn direct(
    mut d: ResMut<Director>, (real, mut clock, mode, settings): (Res<Time<bevy::time::Real>>, ResMut<Time<Virtual>>, Res<State<Mode>>, Res<Settings>), mut commands: Commands,
    mut cameras: Query<(&mut Transform, Option<&mut Projection>, Has<Flat>), With<EngineCamera>>, places: Query<(&Transform, Option<&Viewpoint>), Without<EngineCamera>>, names: Query<(&Name, &GlobalTransform), With<Placed>>,
    mut player: Query<(&mut Player, &GlobalTransform)>, heroes: Query<(&GlobalTransform, Entity), With<Hero>>, (bars, mut nodes): (Query<Entity, With<Bar>>, Query<&mut Node, With<Bar>>),
) {
    let playing = *mode.get() == Mode::Play;
    let (paused, dt) = (clock.is_paused(), if clock.is_paused() { 0.0 } else { real.delta_secs().min(0.1) });
    d.age += dt;
    // Time.
    if let Some((_, left)) = &mut d.slow { *left -= dt; if *left <= 0.0 { d.slow = None; } }
    let speed = d.slow.map(|s| s.0).or(d.speed).filter(|_| playing);
    if let Some(s) = speed { clock.set_relative_speed(s.clamp(0.01, 10.0)); d.slowed = true; } else if std::mem::take(&mut d.slowed) { clock.set_relative_speed(1.0); }
    // The player.
    let still = d.scene && playing;
    if still != d.stilled { d.stilled = still; for (mut p, _) in &mut player { p.active = !still; } }
    let wide = if still { 9.0 } else { 0.0 };
    if still && bars.is_empty() { for top in [true, false] { commands.spawn((Bar, Node { position_type: PositionType::Absolute, width: percent(100), height: percent(0), top: if top { px(0) } else { Val::Auto }, bottom: if top { Val::Auto } else { px(0) }, ..default() }, BackgroundColor(Color::BLACK), GlobalZIndex(40))); } }
    for mut n in &mut nodes { let now = match n.height { Val::Percent(p) => p, _ => 0.0 }; let new = now + (wide - now) * (1.0 - (-8.0 * dt).exp()); if (new - now).abs() > 0.001 { n.height = percent(new); } }
    if !playing || !still && nodes.iter().all(|n| matches!(n.height, Val::Percent(p) if p < 0.05)) { for b in &bars { commands.entity(b).despawn(); } }

    let Ok((mut camera, projection, flat)) = cameras.single_mut() else { return };
    if !playing { *d = Director { stilled: d.stilled, age: d.age, fov: d.fov, ..default() }; if let (Some(old), Some(mut p)) = (d.fov.take(), projection) && let Projection::Perspective(p) = &mut *p { p.fov = old; } return; }
    // Something else has moved it: that is the game's own view.
    if d.last != Some(*camera) { d.base = *camera; }
    let want = d.line.or(d.held).filter(|e| places.contains(*e));
    let point = want.and_then(|e| places.get(e).ok()?.1.cloned());
    if want != d.now {
        let glide = point.as_ref().or(d.now.and_then(|e| places.get(e).ok()?.1.cloned()).as_ref()).map_or(0.0, |p| p.glide);
        (d.from, d.share, d.glide, d.now) = (d.last.unwrap_or(d.base), 0.0, glide, want);
    }
    d.share = if d.glide > 0.0 { (d.share + dt / d.glide).min(1.0) } else { 1.0 };
    let mut goal = d.base;
    if let Some((place, _)) = want.and_then(|e| places.get(e).ok()) {
        goal = Transform { scale: Vec3::ONE, ..*place };
        if let Some(p) = point.as_ref().filter(|p| !p.look_at.is_empty()) {
            let at = if p.look_at == "player" { player.iter().next().map(|p| p.1.translation() + Vec3::Y * 1.3).or(heroes.iter().next().map(|h| h.0.translation())) } else { names.iter().find(|n| n.0.as_str() == p.look_at).map(|n| n.1.translation()) };
            if let Some(at) = at { goal.look_at(at, Vec3::Y); }
        }
        if flat { goal = Transform::from_translation(goal.translation.with_z(d.base.translation.z)); }
    }
    let s = Ease::Smooth.at(d.share);
    let mut new = if s >= 1.0 { goal } else { Transform { translation: d.from.translation.lerp(goal.translation, s), rotation: d.from.rotation.slerp(goal.rotation, s), scale: Vec3::ONE } };
    if !paused {
        let mut power = 0.0;
        for s in &mut d.shake { power += s.0 * (s.1 / s.2).powi(2); s.1 -= dt; }
        d.shake.retain(|s| s.1 > 0.0);
        if power > 0.0 {
            let t = d.age * 26.0;
            let wave = |k: f32| (t * k).sin() * 0.6 + (t * k * 1.93 + k * 7.0).sin() * 0.4;
            let off = Vec3::new(wave(1.0), wave(1.31), 0.0) * power;
            new.translation += new.rotation * off;
            if !flat { new.rotation *= Quat::from_rotation_z(wave(0.83) * power * 0.08) * Quat::from_rotation_x(wave(1.17) * power * 0.05); }
        }
    }
    camera.set_if_neq(new);
    d.last = Some(new);
    // The lens.
    if let Some(mut p) = projection && let Projection::Perspective(lens) = &mut *p.bypass_change_detection() {
        let own = settings.field_of_view.to_radians();
        let to = point.map_or(own, |p| p.angle.clamp(3.0, 150.0).to_radians());
        if want.is_some() || d.fov.is_some() {
            if d.fov.is_none() { d.fov = Some(lens.fov); }
            let new = lens.fov + (to - lens.fov) * if s >= 1.0 { 1.0 } else { (dt / (d.glide * (1.0 - d.share)).max(dt).max(1e-3)).min(1.0) };
            if want.is_none() && s >= 1.0 { lens.fov = d.fov.take().unwrap_or(own); p.set_changed(); } else if lens.fov != new { lens.fov = new; p.set_changed(); }
        }
    }
}

/// Everything back to how the editor left it.
fn reset(mut commands: Commands, all: Query<Entity, Or<(With<Clock>, With<Tint>, With<Power>, With<Heading>)>>, mut seen: Query<(Entity, &mut Visibility), With<Veiled>>) {
    for e in &all { commands.entity(e).try_remove::<(Clock, Tint, Power, Heading)>(); }
    for (e, mut v) in &mut seen { v.set_if_neq(Visibility::Inherited); commands.entity(e).try_remove::<Veiled>(); }
}

/// The same at once, for the editor after it has shown a timeline.
pub fn clear(world: &mut World) { let _ = world.run_system_cached(reset); }

/// In the editor, a small camera with its field of view.
fn marks(mut gizmos: Gizmos, points: Query<(&Viewpoint, &GlobalTransform), Without<crate::particles::SeenBy>>) {
    let color = Color::srgb(0.55, 0.8, 1.0);
    for (v, t) in &points {
        let (h, far) = ((v.angle.clamp(3.0, 150.0) * 0.5).to_radians().tan() * 0.9, 0.9);
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| t.transform_point(Vec3::new(x * h * 1.78, y * h, -far)));
        for i in 0..4 { gizmos.line(t.translation(), corners[i], color); gizmos.line(corners[i], corners[(i + 1) % 4], color); }
    }
}

pub(crate) struct TimelinePlugin;
impl Plugin for TimelinePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Director>().game_component::<Timeline>().game_component::<Viewpoint>()
            .add_systems(Update, ((hear, play).chain().in_set(KitSystems::React),))
            .add_systems(FixedUpdate, drive.run_if(in_state(Mode::Play)))
            .add_systems(PostUpdate, direct.before(bevy::transform::TransformSystems::Propagate).before(bevy::camera::CameraUpdateSystems))
            .add_systems(OnExit(Mode::Play), reset);
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() { app.add_systems(Update, marks.run_if(in_state(Mode::Edit))); }
    }
}
/// A lamp's own colour, or that of a timeline.
pub(crate) fn color_of(lamp: &Lamp, tint: Option<&Tint>) -> Color { tint.map_or(lamp.color, |t| t.0) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_are_followed_and_recorded() {
        let mut t = Track::default();
        t.put(2.0, Vec4::X * 4.0); t.put(0.0, Vec4::ZERO); t.put(1.0, Vec4::X);
        assert_eq!(t.keys.iter().map(|k| k.time).collect::<Vec<_>>(), [0.0, 1.0, 2.0]);
        t.keys[1].ease = Ease::Line;
        assert_eq!(t.at(1.5).unwrap().x, 2.5);
        assert_eq!((t.at(-1.0).unwrap().x, t.at(9.0).unwrap().x), (0.0, 4.0));
        t.keys[1].ease = Ease::Hold;
        assert_eq!(t.at(1.9).unwrap().x, 1.0);
        assert_eq!(t.put(1.01, Vec4::ZERO), 1, "a key that is there already is changed");
        for (e, _) in Ease::ALL { assert!(e.at(0.0).abs() < 1e-3 && (e.at(1.0) - 1.0).abs() < 1e-3, "{e:?}"); }
    }
    #[test]
    fn places_survive_the_way_there_and_back() {
        let home = Transform::from_xyz(3.0, 1.0, -2.0).with_rotation(Quat::from_rotation_y(0.7)).with_scale(Vec3::splat(2.0));
        let now = pose(&home, Some(Vec4::new(1.0, 2.0, 3.0, 0.0)), Some(Vec4::new(20.0, 370.0, 5.0, 0.0)), Some(Vec4::new(1.0, 1.5, 1.0, 0.0)));
        let (p, t, s) = unpose(&home, &now, Vec3::new(0.0, 350.0, 0.0));
        assert!(p.abs_diff_eq(Vec3::new(1.0, 2.0, 3.0), 1e-4) && t.abs_diff_eq(Vec3::new(20.0, 370.0, 5.0), 1e-2) && s.abs_diff_eq(Vec3::new(1.0, 1.5, 1.0), 1e-4), "{p} {t} {s}");
    }
}
