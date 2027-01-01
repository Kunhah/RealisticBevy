//! Weather for the whole level: clouds, rain, snow, wind, fog and thunderstorms. Rain makes surfaces wet and leaves
//! puddles, snow settles on what faces up, and both go away again. A signal changes from one weather to another.
use crate::{logic::Signal, particles::Emitter, sound::{Around, Playing, Sound, Sounds}, timeline::Power};
use bevy::prelude::*;
use stillwood::{haze::Air, prelude::*, weather::{Weather as Sky, WeatheredSurfaces}};

/// The one that a signal asked for last is the weather, or else the first with `lit`.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Weather {
    /// The weather changes to this at such a signal.
    pub on: String,
    /// Whether it is there from the start.
    pub lit: bool,
    /// Seconds until it has fully come.
    pub seconds: f32,
    /// All from 0 to 1.
    pub clouds: f32,
    pub rain: f32,
    pub snow: f32,
    pub fog: f32,
    pub storm: f32,
    /// Metres per second, toward the object's -Z.
    pub wind: f32,
    /// Rain, wind and thunder are heard.
    pub heard: bool,
}
impl Default for Weather { fn default() -> Self { Self { on: String::new(), lit: true, seconds: 12.0, clouds: 0.45, rain: 0.0, snow: 0.0, fog: 0.0, storm: 0.0, wind: 4.0, heard: true } } }
impl Weather {
    pub const READY: [(&'static str, fn() -> Weather); 8] = [
        ("Clear", || Weather { clouds: 0.0, wind: 2.0, ..default() }),
        ("Some clouds", Weather::default),
        ("Overcast", || Weather { clouds: 0.95, fog: 0.08, wind: 5.0, ..default() }),
        ("Rain", || Weather { clouds: 0.92, rain: 0.55, fog: 0.15, wind: 5.0, ..default() }),
        ("Thunderstorm", || Weather { clouds: 1.0, rain: 1.0, fog: 0.25, storm: 0.8, wind: 12.0, ..default() }),
        ("Snow", || Weather { clouds: 0.85, snow: 0.5, fog: 0.12, wind: 2.0, ..default() }),
        ("Blizzard", || Weather { clouds: 1.0, snow: 1.0, fog: 0.8, wind: 14.0, ..default() }),
        ("Fog", || Weather { clouds: 0.75, fog: 1.0, wind: 1.0, ..default() }),
    ];
    fn numbers(&self) -> [f32; 6] { [self.clouds, self.rain, self.snow, self.fog, self.storm, self.wind].map(|v| v.max(0.0)) }
}

/// The weather now, somewhere between two of them: clouds, rain, snow, fog, storm and wind.
#[derive(Resource, Clone, Debug, Default)]
pub struct Now { numbers: Option<[f32; 6]>, chosen: Option<Entity>, way: Vec3, air: Option<(f32, f32)>, next: f32, thunder: Vec<f32>, flash: f32, seed: u32 }
impl Now {
    pub fn rain(&self) -> f32 { self.numbers.map_or(0.0, |n| n[1]) }
    pub fn snow(&self) -> f32 { self.numbers.map_or(0.0, |n| n[2]) }
    /// Metres per second and where to.
    pub fn wind(&self) -> Vec3 { self.way * self.numbers.map_or(0.0, |n| n[5]) }
    fn chance(&mut self) -> f32 { self.seed += 1; crate::sheet::chance(self.seed, 5, 77) }
}

fn change(
    mut commands: Commands, all: Query<(Entity, &Weather, &GlobalTransform, Option<&Power>), Without<crate::particles::SeenBy>>, mut signals: MessageReader<Signal>, mut now: ResMut<Now>, mut sky: ResMut<Sky>, air: Option<ResMut<Air>>,
    (time, real, mode): (Res<Time>, Res<Time<bevy::time::Real>>, Res<State<Mode>>), surfaces: Option<Res<WeatheredSurfaces>>,
) {
    for s in signals.read().filter(|s| !s.name.is_empty()) { if let Some((e, ..)) = all.iter().find(|a| a.1.on == s.name) { now.chosen = Some(e); } }
    if all.is_empty() && now.numbers.is_none() { return; }
    if surfaces.is_none() && all.iter().any(|a| a.1.rain > 0.0 || a.1.snow > 0.0) { commands.insert_resource(WeatheredSurfaces); }
    let edit = *mode.get() == Mode::Edit;
    if edit { now.chosen = None; }
    let pick = now.chosen.and_then(|c| all.get(c).ok()).or_else(|| all.iter().find(|a| a.1.lit));
    let (want, seconds) = pick.map_or(([0.0; 6], 2.0), |p| (p.1.numbers().map(|v| v * p.3.map_or(1.0, |p| p.0)), p.1.seconds));
    if let Some(p) = pick { now.way = p.2.forward().with_y(0.0).normalize_or(Vec3::NEG_Z); }
    // While editing one sees at once what a change does.
    let dt = if edit { real.delta_secs().min(0.1) } else { time.delta_secs() };
    let first = now.numbers.is_none();
    let mut n = now.numbers.unwrap_or(want);
    let ease = 1.0 - (-dt * 3.0 / if edit { 0.6 } else { seconds.max(0.1) }).exp();
    for (n, w) in n.iter_mut().zip(want) { *n += (w - *n) * ease; if (*n - w).abs() < 1e-3 { *n = w; } }
    let [clouds, rain, snow, fog, _, wind] = n;
    let mut new = sky.clone();
    let toward = |v: f32, goal: f32, up: f32, down: f32| if first || edit { v + (goal - v) * if first { 1.0 } else { ease } } else if goal > v { (v + dt / up).min(goal) } else { (v - dt / down).max(goal) };
    new.wet = toward(sky.wet, (rain * 2.2).min(1.0).max(if snow > 0.0 { 0.0 } else { sky.snow.min(0.5) }), 25.0, 70.0);
    new.snow = toward(sky.snow, (snow * 2.0).min(1.0) * (1.0 - rain).max(0.0), 45.0, 40.0);
    new.clouds = clouds.min(1.0);
    new.wind = 0.3 + wind * 0.18;
    now.flash = (now.flash - dt * 4.5).max(0.0);
    new.flash = if now.flash > 0.0 { now.flash * (0.6 + 0.4 * (now.flash * 40.0).sin()) } else { 0.0 };
    new.drift += (now.way.xz() * (3.0 + wind * 1.5)) * dt;
    let over = all.is_empty() && n.iter().all(|v| *v == 0.0) && new.wet == 0.0 && new.snow == 0.0;
    if over { new = Sky::default(); }
    if new != *sky { *sky = new; }
    if let Some(mut a) = air {
        // Moods change it too, so only our own part is taken back.
        let ours = now.air.filter(|o| o.1 == a.density);
        let own = ours.map_or(a.density, |o| o.0);
        let d = own * (1.0 + fog * fog * 45.0 + fog * 4.0) + fog * 0.002;
        if fog > 0.0 || ours.is_some() { if a.density != d { a.density = d; } now.air = (fog > 0.0).then_some((own, d)); }
    }
    now.numbers = (!over).then_some(n);
}

/// What falls around the camera, and what is heard of it.
#[derive(Component, Clone, Copy, PartialEq)]
enum Falls { Rain, Snow }
#[derive(Component, Clone, Copy, PartialEq)]
enum Heard { Rain, Wind }
fn fall(
    mut commands: Commands, mut sounds: Sounds, now: Res<Now>, mut drops: Query<(Entity, &Falls, &mut Emitter, &mut Transform)>, cameras: Query<&GlobalTransform, With<EngineCamera>>, scene: Option<Res<BakeScene>>,
    (all, mode, around): (Query<&Weather>, Res<State<Mode>>, Res<Around>), mut playing: Query<(Entity, &Heard, &mut Playing)>,
) {
    let Ok(eye) = cameras.single() else { return };
    // Inside of a room nothing falls.
    let room = scene.as_ref().is_some_and(|s| s.rooms.iter().any(|r| r.holds(eye.translation(), 0.0)));
    let wind = now.wind();
    for (kind, share) in [(Falls::Rain, now.rain()), (Falls::Snow, now.snow())] {
        let old = drops.iter_mut().find(|d| *d.1 == kind);
        if share < 0.01 { if let Some((e, ..)) = old { commands.entity(e).try_despawn(); } continue; }
        let mut m = if kind == Falls::Rain { Emitter { rate: 2600.0 * share, area: Vec3::new(26.0, 1.0, 26.0), ..Emitter::rain() } } else { Emitter { rate: 700.0 * share, area: Vec3::new(26.0, 7.0, 26.0), life: 6.0, swirl: 0.6, speed: -1.3, ..Emitter::snow() } };
        if room { m.rate = 0.0; }
        // They fly along the emitter's axis, so the wind tilts it.
        let speed = m.speed.abs() + if kind == Falls::Rain { 1.5 } else { 0.0 };
        let lean = (Vec3::Y * speed - wind * if kind == Falls::Rain { 0.35 } else { 0.5 }).normalize();
        m.speed = -(Vec3::Y * speed - wind * if kind == Falls::Rain { 0.35 } else { 0.5 }).length();
        let ahead = eye.forward().with_y(0.0).normalize_or_zero() * 6.0;
        let long = if kind == Falls::Rain { 0.4 } else { 2.2 };
        let place = Transform::from_translation(eye.translation() + ahead + Vec3::Y * 6.0 - (wind * long).clamp_length_max(8.0)).with_rotation(Quat::from_rotation_arc(Vec3::Y, lean));
        match old { Some((_, _, mut o, mut t)) => { if *o != m { *o = m; } *t = place; } None => { commands.spawn((kind, m, place, Unsaved)); } }
    }
    let on = *mode.get() == Mode::Play && all.iter().any(|w| w.heard);
    // Under a roof the rain is dull, but heard.
    let open = 1.0 - around.shelter * 0.6 - if room { 0.25 } else { 0.0 };
    for (kind, file, loud) in [(Heard::Rain, "~Rain", now.rain().sqrt() * 0.7), (Heard::Wind, "~Wind", ((wind.length() - 2.5) * 0.07).clamp(0.0, 0.9))] {
        let old = playing.iter_mut().find(|p| *p.1 == kind);
        match old {
            Some((e, _, mut p)) => if on && loud > 0.0 { p.volume = loud; p.set_open(open.clamp(0.2, 1.0)); } else { commands.entity(e).try_despawn(); },
            None if on && loud > 0.0 => { let e = sounds.play(&Sound { file: file.into(), volume: loud, looped: true, range: 0.0, ..default() }, Vec3::ZERO, None); sounds.commands.entity(e).insert(kind); }
            None => {}
        }
    }
}

/// Lightning, and the thunder that comes after it.
fn storm(mut commands: Commands, mut sounds: Sounds, mut now: ResMut<Now>, all: Query<&Weather>, time: Res<Time>, cameras: Query<&GlobalTransform, With<EngineCamera>>) {
    let (dt, much) = (time.delta_secs(), now.numbers.map_or(0.0, |n| n[4]));
    let mut due = 0;
    now.thunder.retain_mut(|t| { *t -= dt; if *t <= 0.0 { due += 1; } *t > 0.0 });
    for _ in 0..due { if all.iter().any(|w| w.heard) { sounds.play(&Sound { file: "~Thunder".into(), volume: 0.9, range: 0.0, ..default() }, Vec3::ZERO, None); } }
    if much <= 0.02 { return; }
    now.next -= dt;
    if now.next > 0.0 { return; }
    now.next = (3.0 + now.chance() * 14.0) / much.max(0.1);
    now.flash = 1.0;
    let far = 90.0 + now.chance() * 260.0;
    now.thunder.push(far / 340.0);
    // One in two is seen itself.
    if let (Some(eye), true) = (cameras.iter().next(), now.chance() < 0.7) {
        let a = eye.forward().x.atan2(eye.forward().z) + (now.chance() - 0.5) * 2.6;
        let at = eye.translation() + Vec3::new(a.sin(), 0.0, a.cos()) * far;
        commands.spawn((crate::effects::Bolt { reach: 130.0, wide: far * 0.009, wild: 0.13, branches: 6, flicker: 14.0, color: Color::srgb(0.75, 0.82, 1.0), seconds: 0.28, harm: 0.0, ..default() }, Brief(0.5), Unsaved, DespawnOnExit(Mode::Play), Transform::from_translation(at.with_y(eye.translation().y + 110.0)).looking_to(Vec3::NEG_Y, Vec3::Z)));
    }
}
/// Gone after so many seconds.
#[derive(Component)]
struct Brief(f32);
fn brief(mut commands: Commands, mut all: Query<(Entity, &mut Brief)>, time: Res<Time>) { for (e, mut b) in &mut all { b.0 -= time.delta_secs(); if b.0 <= 0.0 { commands.entity(e).try_despawn(); } } }
fn reset(mut now: ResMut<Now>, mut sky: ResMut<Sky>) { let (air, way) = (now.air, now.way); *now = Now { air, way, ..default() }; *sky = default(); }

pub(crate) struct WeatherPlugin;
impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.game_component::<Weather>().init_resource::<Now>().init_resource::<Sky>()
            // Before moods, which count from the air they find.
            .add_systems(Update, (change, fall).chain())
            .add_systems(Update, (storm, brief).chain().after(change).run_if(in_state(Mode::Play)))
            .add_systems(OnExit(Mode::Play), reset).add_systems(OnEnter(Mode::Play), reset);
    }
}
