//! Doors, lifts, buttons, zones and everything else that makes a level do something, without code. Each part listens
//! for a named `Signal` (its field `on`) or sends one. A `Usable` that sends "door" opens every `Mover` with `on: "door"`.
use crate::{KitSystems, flat::{play::{Count, Pickup, Shooter}, walk::{Hero, Walk2d}}, player::Player, screen::ShowScreen, script::Script, sheet::{Edit, Sheet, Specs}, states::Animator, timeline::{Timeline, Viewpoint}, animation::Animate, effects::{Bolt, Effect, Trail}, walker::{Gait, Walker}};
use avian3d::prelude::*;
use bevy::{platform::collections::HashSet, prelude::*};
use serde::{Deserialize, Serialize};
use stillwood::prelude::*;

/// Something happened. Send and read these in your own systems as well.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct Signal {
    pub name: String,
    /// The object that sent it.
    pub from: Option<Entity>,
    /// The person or thing that caused it.
    pub by: Option<Entity>,
}
impl Signal {
    pub fn new(name: impl Into<String>) -> Self { Self { name: name.into(), from: None, by: None } }
}

/// The player can use this by looking at it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Usable {
    /// Shown next to the button, such as "Open".
    pub prompt: String,
    pub signal: String,
    /// Only the first time.
    pub once: bool,
    pub ready: bool,
}
impl Default for Usable { fn default() -> Self { Self { prompt: "Use".into(), signal: String::new(), once: false, ready: true } } }

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Who {
    #[default]
    Player,
    /// Any `Walker`.
    Anyone,
    /// Loose bodies, such as a crate on a pressure plate.
    Things,
}

/// Notices who comes and goes. The box is around the object's place and turns with it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Zone {
    pub size: Vec3,
    pub who: Who,
    /// Sent when the first one enters.
    pub enter: String,
    /// Sent when the last one has left.
    pub leave: String,
    /// Only the first time.
    pub once: bool,
}
impl Default for Zone {
    fn default() -> Self { Self { size: Vec3::new(3.0, 2.5, 3.0), who: Who::Player, enter: String::new(), leave: String::new(), once: false } }
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Way {
    /// There with one signal, back with the next.
    #[default]
    Toggle,
    /// There, and back again after `wait`.
    Return,
    /// There for good.
    Once,
    /// Back and forth. A signal stops and starts it; without a name in `on` it always runs.
    Loop,
}

/// Moves and turns the object: doors, lifts, drawers. Give it a `Body` with `Motion::Driven` to make it solid.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Mover {
    pub on: String,
    /// Metres, along the object's own axes.
    pub offset: Vec3,
    /// Degrees around the object's own axes, less than 180 each.
    pub turn: Vec3,
    /// The point to turn around, from the object's place. For a door 1 m wide it is (0.5, 0, 0).
    pub hinge: Vec3,
    /// For one way.
    pub seconds: f32,
    /// Seconds to stay at an end, for `Return` and `Loop`.
    pub wait: f32,
    pub way: Way,
}
impl Default for Mover {
    fn default() -> Self { Self { on: String::new(), offset: Vec3::ZERO, turn: Vec3::ZERO, hinge: Vec3::ZERO, seconds: 1.0, wait: 2.0, way: Way::Toggle } }
}
impl Mover {
    /// The place at a point from 0 to 1 along the way.
    pub fn pose(&self, home: &Transform, at: f32) -> Transform {
        let s = at * at * (3.0 - 2.0 * at);
        let r = self.turn * s;
        let turn = Quat::from_euler(EulerRot::YXZ, r.y.to_radians(), r.x.to_radians(), r.z.to_radians());
        Transform { translation: home.translation + home.rotation * (self.offset * s + self.hinge - turn * self.hinge), rotation: home.rotation * turn, scale: home.scale }
    }
}

/// Hides or shows the object on a signal. Hidden things are not solid.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Appear { pub on: String, /** Whether it can be seen at the start. */ pub shown: bool }

/// Sends another signal, later or only after several. Three buttons that all send "lock", and a relay with a count of
/// 3 make a door that needs all of them.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Relay {
    pub on: String,
    pub send: String,
    /// Seconds.
    pub delay: f32,
    /// How many signals it takes.
    pub count: u32,
    pub once: bool,
}
impl Default for Relay { fn default() -> Self { Self { on: String::new(), send: String::new(), delay: 0.0, count: 1, once: false } } }

/// Puts whoever caused the signal at the place of the object with the name `to`.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Teleport { pub on: String, pub to: String }

/// Shows words at the bottom of the screen.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Say { pub on: String, pub text: String, pub seconds: f32 }
impl Default for Say { fn default() -> Self { Self { on: String::new(), text: String::new(), seconds: 5.0 } } }

/// Goes to another level, a file in the folder `KitPlugin::levels`.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
pub struct Goto { pub on: String, pub level: String }

/// Keeps its place relative to the object with this name, such as a lamp on a lift.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Attach { pub to: String }

/// At 0 points an object is gone, and a player starts over.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Health {
    pub points: f32,
    pub most: f32,
    /// Sent at 0.
    pub died: String,
}
impl Default for Health { fn default() -> Self { Self { points: 100.0, most: 100.0, died: String::new() } } }

/// Hurts those inside the `Zone` of the same object. A negative number heals.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Zone)]
pub struct Harm { pub per_second: f32 }
impl Default for Harm { fn default() -> Self { Self { per_second: 20.0 } } }

/// Someone or something has no health left. Objects are removed at the end of the frame.
#[derive(Message, Clone, Debug)]
pub struct Died { pub who: Entity }

/// What has happened to an object since the game began. Part of saved games.
#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// Where a mover started, how far along it is, where it is going, and how long it has waited.
    pub home: Option<Transform>,
    pub at: f32,
    pub goal: f32,
    pub waited: f32,
    pub running: bool,
    /// A zone or relay that works only once, and has.
    pub done: bool,
    pub count: u32,
    /// Signals on their way.
    pub timers: Vec<f32>,
    pub shown: Option<bool>,
    pub lit: Option<bool>,
}

/// Who is in a zone now.
#[derive(Component, Default)]
pub(crate) struct Inside {
    pub who: HashSet<Entity>,
    /// After loading a game, those already inside do not count as entering.
    pub quiet: bool,
}

type Lively = Or<(With<Mover>, With<Zone>, With<Relay>, With<Appear>, With<crate::lamp::Lamp>, With<crate::paths::Ride>)>;

fn begin(mut commands: Commands, new: Query<(Entity, Option<&Transform>, Option<&Mover>, Option<&Appear>), (Lively, Without<Progress>)>, zones: Query<Entity, (With<Zone>, Without<Inside>)>) {
    for (e, place, mover, appear) in &new {
        commands.entity(e).try_insert(Progress { home: mover.and(place).copied(), running: mover.is_some_and(|m| m.on.is_empty()), shown: appear.map(|a| a.shown), ..default() });
    }
    for e in &zones { commands.entity(e).try_insert(Inside::default()); }
}

fn zones(
    mut zones: Query<(Entity, &Zone, &GlobalTransform, &mut Inside, &mut Progress, Option<&Harm>)>,
    walkers: Query<(Entity, &GlobalTransform, Has<Player>), With<Walker>>, things: Query<(Entity, &GlobalTransform, &RigidBody), Without<Walker>>, flat: Query<(Entity, &GlobalTransform, &Walk2d, Has<Hero>)>,
    (mut health, time): (Query<&mut Health>, Res<Time>), mut signals: MessageWriter<Signal>,
) {
    for (e, zone, place, mut inside, mut progress, harm) in &mut zones {
        let back = place.affine().inverse();
        let half = zone.size * 0.5;
        let holds = |p: Vec3| back.transform_point3(p).abs().cmple(half).all();
        // Someone is inside with the feet, or with the middle.
        let stands = |t: &GlobalTransform| holds(t.translation() + Vec3::Y * 0.1) || holds(t.translation() + Vec3::Y * 0.9);
        // Flat figures are inside as soon as they reach in.
        let reaches = |t: &GlobalTransform, w: &Walk2d| back.transform_point3(t.translation()).xy().abs().cmplt(half.xy() + w.size * 0.5).all();
        let now: HashSet<Entity> = match zone.who {
            Who::Things => things.iter().filter(|(_, t, b)| **b == RigidBody::Dynamic && holds(t.translation())).map(|t| t.0).collect(),
            who => walkers.iter().filter(|(_, t, player)| (*player || who == Who::Anyone) && stands(t)).map(|w| w.0)
                .chain(flat.iter().filter(|(_, t, w, hero)| (*hero || who == Who::Anyone) && reaches(t, w)).map(|w| w.0)).collect(),
        };
        if let Some(h) = harm { for w in &now { if let Ok(mut health) = health.get_mut(*w) { health.points = (health.points - h.per_second * time.delta_secs()).min(health.most); } } }
        let (came, left) = (now.iter().find(|w| !inside.who.contains(*w)).copied(), inside.who.iter().find(|w| !now.contains(*w)).copied());
        let (was, is) = (!inside.who.is_empty(), !now.is_empty());
        let quiet = std::mem::take(&mut inside.quiet);
        if was != is && !quiet && !progress.done {
            let (name, by) = if is { (&zone.enter, came) } else { (&zone.leave, left) };
            if !name.is_empty() { signals.write(Signal { name: name.clone(), from: Some(e), by }); }
            // Entering and leaving once each.
            if zone.once && (!is || zone.leave.is_empty()) { progress.done = true; }
        }
        if came.is_some() || left.is_some() { inside.who = now; }
    }
}

fn hear(
    mut commands: Commands, mut signals: MessageReader<Signal>,
    mut parts: Query<(Entity, &mut Progress, Option<&Mover>, Option<&Appear>, Option<&Relay>)>,
    (teleports, places, says): (Query<&Teleport>, Query<(&Name, &GlobalTransform), Without<Walker>>, Query<&Say>),
    mut walkers: Query<(&mut Transform, &mut Gait, Option<&mut Player>), With<Walker>>,
    mut loose: Query<(&mut Transform, &mut LinearVelocity), Without<Walker>>, mut words: Query<&mut Words>, gotos: Query<&Goto>,
) {
    for signal in signals.read().filter(|s| !s.name.is_empty()) {
        for (_, mut p, mover, appear, relay) in &mut parts {
            if let Some(m) = mover.filter(|m| m.on == signal.name) {
                match m.way {
                    Way::Toggle => p.goal = 1.0 - p.goal,
                    Way::Return => (p.goal, p.waited) = (1.0, 0.0),
                    Way::Once => p.goal = 1.0,
                    Way::Loop => p.running = !p.running,
                }
            }
            if let Some(a) = appear.filter(|a| a.on == signal.name) { p.shown = Some(!p.shown.unwrap_or(a.shown)); }
            if let Some(r) = relay.filter(|r| r.on == signal.name && !p.done) {
                p.count += 1;
                if p.count >= r.count.max(1) {
                    p.count = 0;
                    p.done = r.once;
                    p.timers.push(r.delay);
                }
            }
        }
        for t in teleports.iter().filter(|t| t.on == signal.name) {
            let Some((_, place)) = places.iter().find(|(n, _)| n.as_str() == t.to) else { warn!("nothing is called '{}'", t.to); continue };
            let place = place.compute_transform();
            let Some(by) = signal.by else { continue };
            if let Ok((mut at, mut gait, player)) = walkers.get_mut(by) {
                match player { Some(mut p) => p.put(&mut at, &mut gait, place), None => { at.translation = place.translation; gait.reset(); } }
            } else if let Ok((mut at, mut speed)) = loose.get_mut(by) { (at.translation, speed.0) = (place.translation, Vec3::ZERO); }
        }
        for s in says.iter().filter(|s| s.on == signal.name) { for mut w in &mut words { *w = Words { text: s.text.clone(), left: s.seconds }; } }
        if let Some(g) = gotos.iter().find(|g| g.on == signal.name) {
            let level = g.level.clone();
            commands.queue(move |world: &mut World| if let Err(e) = crate::save::go_to(world, &level) { error!("{e}"); });
        }
    }
}

fn relays(mut relays: Query<(Entity, &Relay, &mut Progress)>, time: Res<Time>, mut signals: MessageWriter<Signal>) {
    for (e, relay, mut p) in &mut relays {
        if p.timers.is_empty() { continue; }
        p.timers.iter_mut().for_each(|t| *t -= time.delta_secs());
        let due = p.timers.iter().filter(|t| **t <= 0.0).count();
        p.timers.retain(|t| *t > 0.0);
        for _ in 0..due { signals.write(Signal { name: relay.send.clone(), from: Some(e), by: None }); }
    }
}

/// In step with the physics, which then carries and pushes what is in the way.
fn movers(mut movers: Query<(&Mover, &mut Progress, &mut Transform, Option<(&RigidBody, &Position, &Rotation, &mut LinearVelocity, &mut AngularVelocity)>)>, time: Res<Time>) {
    let dt = time.delta_secs();
    if dt <= 0.0 { return; }
    for (m, mut p, mut place, body) in &mut movers {
        let Some(home) = p.home else { continue };
        if m.way != Way::Loop || p.running {
            if p.at != p.goal {
                let step = dt / m.seconds.max(0.01);
                let at = if p.goal > p.at { (p.at + step).min(p.goal) } else { (p.at - step).max(p.goal) };
                (p.at, p.waited) = (at, 0.0);
            } else if m.way == Way::Loop || (m.way == Way::Return && p.at == 1.0) {
                p.waited += dt;
                if p.waited >= m.wait { (p.goal, p.waited) = (1.0 - p.goal, 0.0); }
            }
        }
        let want = m.pose(&home, p.at);
        match body {
            Some((RigidBody::Kinematic, at, turned, mut speed, mut spin)) => {
                let new = ((want.translation - at.0) / dt, (want.rotation * turned.0.inverse()).normalize());
                let new = (new.0, if new.1.w < 0.0 { -new.1 } else { new.1 }.to_scaled_axis() / dt);
                if speed.0 != new.0 { speed.0 = new.0; }
                if spin.0 != new.1 { spin.0 = new.1; }
            }
            _ => { place.set_if_neq(want); }
        }
    }
}

fn appear(mut commands: Commands, mut parts: Query<(Entity, &Progress, &mut Visibility), (With<Appear>, Changed<Progress>)>) {
    for (e, p, mut seen) in &mut parts {
        let Some(shown) = p.shown else { continue };
        seen.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if shown { commands.entity(e).try_remove::<(RigidBodyDisabled, ColliderDisabled)>(); } else { commands.entity(e).try_insert((RigidBodyDisabled, ColliderDisabled)); }
    }
}

/// Where an attached object sits, seen from the other one.
#[derive(Component)]
pub(crate) struct Offset(Entity, Transform);

/// Let one object keep its present place relative to the other.
pub(crate) fn hold(world: &mut World, e: Entity, to: Entity) {
    let rigid = |t: &Transform| Transform { scale: Vec3::ONE, ..*t };
    let (Some(base), Some(own)) = (world.get::<Transform>(to).map(rigid), world.get::<Transform>(e).map(rigid)) else { return };
    let name = world.get::<Name>(to).map(|n| n.to_string()).unwrap_or_default();
    world.entity_mut(e).insert((Attach { to: name }, Offset(to, Transform::from_matrix(base.to_matrix().inverse() * own.to_matrix()))));
}

fn attach(mut commands: Commands, mut attached: Query<(Entity, &Attach, Option<&Offset>)>, names: Query<(Entity, &Name), With<Transform>>, mut places: Query<&mut Transform>) {
    let rigid = |t: &Transform| Transform { scale: Vec3::ONE, ..*t };
    for (e, a, offset) in &mut attached {
        match offset.filter(|o| places.contains(o.0)) {
            Some(Offset(to, offset)) => {
                let base = rigid(places.get(*to).unwrap());
                let mut own = places.get_mut(e).unwrap();
                let want = Transform { scale: own.scale, ..base * *offset };
                own.set_if_neq(want);
            }
            None => {
                let Some((to, _)) = names.iter().find(|(other, n)| *other != e && n.as_str() == a.to) else { continue };
                let (base, own) = (rigid(places.get(to).unwrap()), *places.get(e).unwrap());
                commands.entity(e).try_insert(Offset(to, Transform::from_matrix(base.to_matrix().inverse() * rigid(&own).to_matrix())));
            }
        }
    }
}

pub(crate) fn die(mut commands: Commands, all: Query<(Entity, &Health, Has<Player>, Has<Hero>, (Has<crate::limbs::Ragdoll>, Has<crate::breaking::Breakable>, Has<crate::foe::Foe>, Has<crate::doll::Doll>)), Changed<Health>>, mut died: MessageWriter<Died>, mut signals: MessageWriter<Signal>) {
    for (e, h, player, hero, (falls, breaks, foe, doll)) in &all {
        if h.points > 0.0 { continue; }
        died.write(Died { who: e });
        if !h.died.is_empty() { signals.write(Signal { name: h.died.clone(), from: Some(e), by: Some(e) }); }
        if !player && !hero && !falls && !breaks && !foe && !doll { commands.entity(e).try_despawn(); }
    }
}

/// The words on the screen now.
#[derive(Component, Default)]
pub struct Words { pub text: String, pub left: f32 }

fn speak(mut words: Query<(&mut Words, &mut Text)>, time: Res<Time>) {
    for (mut w, mut t) in &mut words {
        if w.left > 0.0 { w.left -= time.delta_secs(); }
        let text = if w.left > 0.0 { w.text.as_str() } else { "" };
        if t.0 != text { t.0 = text.into(); }
    }
}

/// Everything back to how the editor left it.
pub(crate) fn reset(mut commands: Commands, all: Query<Entity, Or<(With<Progress>, With<Inside>, With<Offset>)>>, mut hidden: Query<(Entity, &mut Visibility), With<Appear>>) {
    for e in &all { commands.entity(e).try_remove::<(Progress, Inside, Offset)>(); }
    for (e, mut v) in &mut hidden {
        *v = Visibility::Inherited;
        commands.entity(e).try_remove::<(RigidBodyDisabled, ColliderDisabled)>();
    }
}

// ---------------------------------------------------------------- connections, for the editor

/// The names of all signals in the level, for lists to choose from.
pub fn signals(world: &mut World) -> Vec<String> {
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Placed>>().iter(world).collect();
    let mut out = std::collections::BTreeSet::new();
    for e in all { for sent in [true, false] { names(&mut world.entity_mut(e), sent, &mut |n| if !n.is_empty() { out.insert(n.clone()); }); } }
    out.into_iter().collect()
}

/// Every field of an object that names a signal it sends, or one it listens for.
fn names(e: &mut EntityWorldMut, sent: bool, f: &mut dyn FnMut(&mut String)) {
    macro_rules! each { ($($kind:ty, $field:ident;)*) => { $(if e.contains::<$kind>() {
        let mut text = e.get::<$kind>().unwrap().$field.clone();
        f(&mut text);
        if e.get::<$kind>().unwrap().$field != text { e.get_mut::<$kind>().unwrap().$field = text; }
    })* } }
    if sent { each! { Usable, signal; Zone, enter; Zone, leave; Relay, send; Health, died; Pickup, signal; Count, send; } } else {
        each! { Mover, on; Appear, on; Relay, on; Teleport, on; Say, on; Goto, on; crate::lamp::Lamp, on; crate::sound::Sound, on; crate::particles::Emitter, on; Count, on; Shooter, on; ShowScreen, on; Animate, on; Timeline, on; Viewpoint, on; crate::limbs::Ragdoll, on; crate::paths::Ride, on; crate::breaking::Breakable, on; crate::breaking::Rope, cut; crate::mood::Mood, on; Effect, on; Bolt, on; Trail, on; }
    }
    if sent { each! { crate::items::Loot, signal; crate::items::Chest, signal; crate::foe::Foe, alarm; } } else { each! { crate::talk::Talk, on; } }
    if sent { each! { Timeline, done; crate::breaking::Breakable, done; } }
    if sent && let Some(mut effect) = e.get::<Effect>().cloned() {
        for p in &mut effect.parts { if let crate::effects::Part::Signal { name } = &mut p.what { f(name); } }
        if e.get::<Effect>() != Some(&effect) { e.insert(effect); }
    }
    // Inside of timelines, scripts and animations there may be any number.
    if sent && let Some(mut line) = e.get::<Timeline>().cloned() {
        for t in line.tracks.iter_mut().filter(|t| t.what == crate::timeline::What::Signal) { t.keys.iter_mut().for_each(|k| f(&mut k.text)); }
        if e.get::<Timeline>() != Some(&line) { e.insert(line); }
    }
    if let Some(mut s) = e.get::<Script>().cloned() {
        in_sheet(&mut s.sheet, crate::script::SPECS, "Send signal", sent, f);
        if e.get::<Script>() != Some(&s) { e.insert(s); }
    }
    if let Some(mut s) = e.get::<crate::talk::Talk>().cloned() {
        in_sheet(&mut s.sheet, crate::talk::SPECS, "Send signal", sent, f);
        if e.get::<crate::talk::Talk>() != Some(&s) { e.insert(s); }
    }
    if let Some(mut s) = e.get::<Animator>().cloned() {
        in_sheet(&mut s.sheet, crate::states::SPECS, "At a moment", sent, f);
        if e.get::<Animator>() != Some(&s) { e.insert(s); }
    }
}
/// Signals in the boxes of a sheet. Those of the kind `sender` are sent, all others listened for.
fn in_sheet(sheet: &mut Sheet, specs: Specs, sender: &str, sent: bool, f: &mut dyn FnMut(&mut String)) {
    for n in sheet.nodes.iter_mut().filter(|n| (n.kind == sender) == sent) {
        let Some(spec) = crate::sheet::find(specs, &n.kind) else { continue };
        for (i, field) in spec.fields.iter().enumerate() { if field.edit == Edit::Signal && let Some(v) = n.values.get_mut(i) { f(v); } }
    }
}
fn list(world: &mut World, e: Entity, sent: bool) -> Vec<String> {
    let mut out = Vec::new();
    names(&mut world.entity_mut(e), sent, &mut |n| out.push(n.clone()));
    out
}
fn placed(world: &mut World) -> Vec<Entity> { world.query_filtered::<Entity, (With<Placed>, Without<Unsaved>)>().iter(world).collect() }
/// The first name that is still free: "door", "door 2", "door 3" and so on.
fn free(name: &str, taken: &HashSet<String>) -> String {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    let stem = if stem.is_empty() { "signal" } else { stem };
    std::iter::once(stem.to_string()).chain((2..).map(|i| format!("{stem} {i}"))).find(|n| !taken.contains(n)).unwrap()
}

/// Which object makes which other one do something, and by what signal.
pub fn links(world: &mut World) -> Vec<(Entity, Entity, String)> {
    let all: Vec<_> = placed(world).into_iter().map(|e| (e, list(world, e, true), list(world, e, false))).collect();
    let mut heard: bevy::platform::collections::HashMap<&str, Vec<Entity>> = default();
    for (e, _, hears) in &all { for h in hears.iter().filter(|h| !h.is_empty()) { heard.entry(h).or_default().push(*e); } }
    all.iter().flat_map(|(e, sends, _)| sends.iter().filter(|s| !s.is_empty()).flat_map(|s| heard.get(s.as_str()).into_iter().flatten().map(|to| (*e, *to, s.clone())))).filter(|(a, b, _)| a != b).collect()
}

/// Let `from` set off `to`, or no longer if it already does. Returns what to tell the user.
pub fn connect(world: &mut World, from: Entity, to: Entity) -> Result<String, String> {
    let called = |world: &World, e: Entity| world.get::<Name>(e).map_or("the object".into(), |n| format!("'{n}'"));
    let (a, b) = (called(world, from), called(world, to));
    let hears = list(world, to, false);
    if hears.is_empty() { return Err(format!("{b} does nothing on a signal yet. Give it a Mover, Lamp, Sound, Timeline, Script, Emitter, Appear or Say first")); }
    let sends = list(world, from, true);
    let had = sends.iter().find(|s| !s.is_empty() && hears.contains(s)).cloned();
    if let Some(name) = had {
        names(&mut world.entity_mut(to), false, &mut |n| if *n == name { n.clear(); });
        return Ok(format!("{b} no longer reacts to {a}"));
    }
    let mut note = "";
    if sends.is_empty() { world.entity_mut(from).insert(Usable::default()); note = ". The player can now use it"; }
    let (s, h) = (sends.into_iter().find(|s| !s.is_empty()), hears.into_iter().find(|h| !h.is_empty()));
    let all = placed(world);
    let used = |world: &mut World, name: &str, sent: bool, but: Entity| all.iter().any(|e| *e != but && list(world, *e, sent).iter().any(|n| n == name));
    let hear = |world: &mut World, name: &str, old: &str| names(&mut world.entity_mut(to), false, &mut |n| if *n == old { *n = name.into(); });
    // Only the first one that fits: a zone should not also send it when the player leaves.
    let send = |world: &mut World, name: &str, old: &str| { let mut done = false; names(&mut world.entity_mut(from), true, &mut |n| if *n == old && !std::mem::replace(&mut done, true) { *n = name.into(); }); };
    match (s, h) {
        (Some(s), None) => hear(world, &s, ""),
        (None, Some(h)) => send(world, &h, ""),
        (None, None) => {
            let mut taken = HashSet::default();
            for e in &all { taken.extend(list(world, *e, true)); taken.extend(list(world, *e, false)); }
            let name = free(&b.trim_matches('\'').to_lowercase(), &taken);
            hear(world, &name, "");
            send(world, &name, "");
        }
        (Some(s), Some(h)) if !used(world, &h, true, to) => hear(world, &s, &h),
        (Some(s), Some(h)) if !used(world, &s, false, from) => send(world, &h, &s),
        (Some(s), Some(h)) => {
            let place = world.get::<Transform>(to).map_or(Vec3::ZERO, |t| t.translation + Vec3::Y);
            world.spawn((Placed::default(), Name::new(format!("{s} to {h}")), Relay { on: s, send: h, ..default() }, Transform::from_translation(place)));
            note = ", through a new relay";
        }
    }
    Ok(format!("{a} now sets off {b}{note}"))
}

/// Give copied objects names of their own, and signals of their own where these stay among the copies.
pub fn rename_copies(world: &mut World, new: &[Entity]) {
    let (mut signals, mut titles) = (HashSet::default(), HashSet::default());
    for e in placed(world).into_iter().filter(|e| !new.contains(e)) {
        signals.extend(list(world, e, true)); signals.extend(list(world, e, false));
        titles.extend(world.get::<Name>(e).map(|n| n.to_string()));
    }
    let sent: HashSet<String> = new.iter().flat_map(|e| list(world, *e, true)).collect();
    let mut inner: Vec<String> = new.iter().flat_map(|e| list(world, *e, false)).filter(|n| !n.is_empty() && sent.contains(n) && signals.contains(n)).collect();
    inner.sort(); inner.dedup();
    let mut changed: Vec<(String, String)> = Vec::new();
    for n in inner { let f = free(&n, &signals); signals.insert(f.clone()); changed.push((n, f)); }
    for e in new { for sent in [true, false] { names(&mut world.entity_mut(*e), sent, &mut |n| if let Some(c) = changed.iter().find(|c| c.0 == *n) { *n = c.1.clone(); }); } }
    changed.clear();
    for e in new {
        let Some(old) = world.get::<Name>(*e).map(|n| n.to_string()) else { continue };
        if !titles.insert(old.clone()) { let f = free(&old, &titles); titles.insert(f.clone()); world.entity_mut(*e).insert(Name::new(f.clone())); changed.push((old, f)); }
    }
    for e in new {
        let mut e = world.entity_mut(*e);
        let fix = |n: &mut String| if let Some(c) = changed.iter().find(|c| c.0 == *n) { *n = c.1.clone(); };
        if let Some(mut a) = e.get_mut::<Attach>() { fix(&mut a.to); }
        if let Some(mut a) = e.get_mut::<Teleport>() { fix(&mut a.to); }
        if let Some(mut a) = e.get_mut::<crate::npc::Npc>() { a.patrol.iter_mut().for_each(fix); }
        if let Some(mut v) = e.get_mut::<Viewpoint>() { fix(&mut v.look_at); }
        if let Some(mut l) = e.get_mut::<crate::limbs::LookAt>() { fix(&mut l.at); }
        if let Some(mut r) = e.get_mut::<crate::paths::Ride>() { fix(&mut r.path); }
        if let Some(mut r) = e.get_mut::<crate::breaking::Rope>() { fix(&mut r.to); }
        if let Some(mut h) = e.get_mut::<crate::breaking::Hinge>() { fix(&mut h.to); }
        if let Some(mut b) = e.get_mut::<Bolt>() { fix(&mut b.to); }
        if let Some(mut p) = e.get_mut::<crate::pattern::Pattern>() { p.sheet.each(crate::pattern::SPECS, |k| *k == Edit::Object, &mut |n| fix(n)); }
        if let Some(mut l) = e.get_mut::<Timeline>() { l.tracks.iter_mut().for_each(|t| fix(&mut t.target)); }
        if let Some(mut s) = e.get_mut::<Script>() { s.sheet.each(crate::script::SPECS, |k| *k == Edit::Object, &mut |n| fix(n)); }
    }
}

/// Arcs between connected objects.
fn wires(world: &mut World, (mut lines, mut wait): (Local<Vec<(Entity, Entity, String)>>, Local<u32>)) {
    // Looking at every object is not needed for every frame.
    if *wait == 0 { *lines = links(world); *wait = 10; } else { *wait -= 1; }
    let ends: Vec<(Vec3, Vec3)> = lines.iter().filter_map(|(a, b, _)| Some((world.get::<GlobalTransform>(*a)?.translation(), world.get::<GlobalTransform>(*b)?.translation()))).collect();
    let _ = world.run_system_cached_with(|In(ends): In<Vec<(Vec3, Vec3)>>, mut gizmos: Gizmos| for (a, b) in ends {
        let top = Vec3::Y * (a.distance(b) * 0.25).clamp(0.2, 2.0);
        let at = |t: f32| a.lerp(b, t) + top * 4.0 * t * (1.0 - t);
        let color = Color::srgb(1.0, 0.75, 0.2);
        gizmos.linestrip((0..=20).map(|i| at(i as f32 / 20.0)), color);
        gizmos.arrow(at(0.5), at(0.56), color).with_tip_length(0.15);
    }, ends);
}

/// Not in a preview of the editor, nor a passing part of an effect that is tried.
type Real = (Without<crate::particles::SeenBy>, Without<crate::effects::Ends>);

/// In the editor, outlines for what cannot be seen.
fn marks(
    mut gizmos: Gizmos, zones: Query<(&Zone, &GlobalTransform, Has<Harm>), Real>, starts: Query<&GlobalTransform, (With<crate::player::PlayerStart>, Real)>, movers: Query<(&Mover, &Transform), Real>,
    lamps: Query<(&crate::lamp::Lamp, &GlobalTransform), Real>, points: Query<&GlobalTransform, (Real, Or<(With<crate::sound::Sound>, With<crate::particles::Emitter>, With<Teleport>, With<Relay>, With<Say>, With<Goto>)>)>,
) {
    for (z, t, harm) in &zones { gizmos.cube(t.mul_transform(Transform::from_scale(z.size)), if harm { Color::srgb(0.95, 0.25, 0.2) } else { Color::srgb(0.3, 0.8, 0.5) }); }
    for t in &starts {
        let place = t.compute_transform();
        gizmos.cube(Transform::from_translation(place.translation + Vec3::Y * 0.9).with_scale(Vec3::new(0.6, 1.8, 0.6)), Color::srgb(0.4, 0.65, 1.0));
        gizmos.arrow(place.translation + Vec3::Y * 1.6, place.translation + Vec3::Y * 1.6 + place.forward().with_y(0.0).normalize_or_zero(), Color::srgb(0.4, 0.65, 1.0));
    }
    for (m, t) in &movers { gizmos.line(t.translation, m.pose(t, 1.0).translation, Color::srgb(1.0, 0.85, 0.3)); }
    for (l, t) in &lamps { gizmos.sphere(Isometry3d::from_translation(t.translation()), 0.15, l.color); }
    for t in &points { gizmos.sphere(Isometry3d::from_translation(t.translation()), 0.12, Color::srgb(0.85, 0.6, 1.0)); }
}

pub(crate) struct LogicPlugin;
impl Plugin for LogicPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Signal>().add_message::<Died>()
            .game_component::<Usable>().game_component::<Zone>().game_component::<Mover>().game_component::<Appear>().game_component::<Relay>()
            .game_component::<Teleport>().game_component::<Say>().game_component::<Goto>().game_component::<Attach>().game_component::<Health>().game_component::<Harm>()
            .add_systems(Update, (begin.in_set(KitSystems::Prepare), (zones, hear, relays, appear, attach, die, speak).chain().in_set(KitSystems::React)))
            .add_systems(FixedUpdate, movers.run_if(in_state(Mode::Play)))
            .add_systems(OnExit(Mode::Play), reset);
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() {
            app.add_systems(Update, (marks, wires).run_if(in_state(Mode::Edit)));
        }
    }
}
