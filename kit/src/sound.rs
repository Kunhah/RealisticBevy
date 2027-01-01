//! Sounds at places in the world, music, and footsteps. Volumes come from `Settings`.
use crate::{KitSystems, foe::{Foe, Mind, Mood}, logic::Signal, noise::{self, Noise}, timeline::Power, walker::{Gait, Walker}};
use avian3d::prelude::{SpatialQuery, SpatialQueryFilter};
use bevy::{audio::{AddAudioSource, AudioSinkPlayback, ChannelCount, DefaultSpatialScale, Decodable, PlaybackMode, SampleRate, Source, SpatialScale, Volume}, ecs::system::SystemParam, prelude::*};
use std::{sync::{Arc, atomic::{AtomicU32, Ordering}}, time::Duration};
use stillwood::{guest::Frame, prelude::*};

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Channel {
    #[default]
    Effects,
    Music,
}

/// A sound file at the object's place.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Sound {
    /// A `.ogg` or `.wav` file in the asset folder. `.mp3` and `.flac` need those features of Bevy. Names such as `~Rain`
    /// are made by the program, see `noise::MADE`.
    pub file: String,
    /// Played at each such signal. Without a name it plays from the start.
    pub on: String,
    pub channel: Channel,
    pub volume: f32,
    pub looped: bool,
    /// Silent beyond this many metres. 0 is heard everywhere, for music and wind.
    pub range: f32,
}
impl Default for Sound {
    fn default() -> Self { Self { file: String::new(), on: String::new(), channel: Channel::Effects, volume: 1.0, looped: false, range: 20.0 } }
}

/// Music that follows what happens: one piece while all is quiet, another while enemies fight the player.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Music {
    pub calm: String,
    pub danger: String,
    pub volume: f32,
    /// Seconds from one to the other.
    pub fade: f32,
    /// Seconds that it stays tense after a fight.
    pub hold: f32,
}
impl Default for Music { fn default() -> Self { Self { calm: "~Calm music".into(), danger: "~Danger music".into(), volume: 0.6, fade: 1.5, hold: 4.0 } } }

/// One of these files is played at every step of a `Walker`, and at landings.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
pub struct Footsteps {
    pub files: Vec<String>,
    pub volume: f32,
    /// Metres between two steps while walking.
    pub stride: f32,
}
impl Default for Footsteps { fn default() -> Self { Self { files: Vec::new(), volume: 0.4, stride: 0.75 } } }

/// A sound that plays now.
#[derive(Component, Clone, Debug)]
pub struct Playing {
    pub channel: Channel,
    pub volume: f32,
    pub range: f32,
    age: f32,
    /// What stands between it and the ear.
    air: Arc<Air>,
    open: f32,
}
impl Playing {
    /// How freely it reaches the ear: 1 without anything between, 0 behind walls.
    pub fn open(&self) -> f32 { self.open }
}

/// How a sound is bent on its way, while it plays: from 0, dull as behind a wall, to 1, and how much comes back from walls.
#[derive(Debug)]
struct Air { open: AtomicU32, echo: AtomicU32 }
impl Default for Air { fn default() -> Self { Self { open: AtomicU32::new(1f32.to_bits()), echo: AtomicU32::new(0) } } }
impl Air { fn set(&self, open: f32, echo: f32) { self.open.store(open.to_bits(), Ordering::Relaxed); self.echo.store(echo.to_bits(), Ordering::Relaxed); } }

/// A file or a made sound, heard through the `Air`.
#[derive(Asset, TypePath, Clone)]
struct Heard { file: Option<AudioSource>, made: String, looped: bool, seed: u32, air: Arc<Air> }
enum Inner { File(Box<<AudioSource as Decodable>::Decoder>), Made(Noise) }
struct Bent { from: Heard, inner: Inner, low: [f32; 2], past: Vec<f32>, at: usize, count: u32, open: f32, echo: f32 }
impl Decodable for Heard {
    type Decoder = Bent;
    fn decoder(&self) -> Bent {
        let inner = match &self.file { Some(f) => Inner::File(Box::new(f.decoder())), None => Inner::Made(Noise::new(&self.made, self.seed)) };
        let mut b = Bent { from: self.clone(), inner, low: [0.0; 2], past: vec![], at: 0, count: 0, open: 1.0, echo: 0.0 };
        b.past = vec![0.0; (b.sample_rate().get() as f32 * 0.137) as usize * b.channels().get() as usize];
        b
    }
}
impl Iterator for Bent {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let next = |i: &mut Inner| match i { Inner::File(f) => f.next(), Inner::Made(n) => n.next() };
        let mut s = next(&mut self.inner);
        if s.is_none() && self.from.looped { self.inner = self.from.decoder().inner; s = next(&mut self.inner); }
        let mut s = s?;
        let many = self.channels().get() as u32;
        if self.count % 512 == 0 { (self.open, self.echo) = (f32::from_bits(self.from.air.open.load(Ordering::Relaxed)), f32::from_bits(self.from.air.echo.load(Ordering::Relaxed))); }
        if self.open < 0.98 {
            // From 350 vibrations a second behind a wall to all of them.
            let a = 1.0 - (-std::f32::consts::TAU * 350.0 * 50f32.powf(self.open) / self.sample_rate().get() as f32).exp();
            let low = &mut self.low[(self.count % many) as usize % 2];
            *low += (s - *low) * a;
            s = *low;
        }
        self.count = self.count.wrapping_add(1);
        if !self.past.is_empty() {
            let old = self.past[self.at];
            // Each time it comes back it is weaker.
            self.past[self.at] = s + old * 0.52 * (self.echo * 2.0).min(1.0);
            self.at = (self.at + 1) % self.past.len();
            s += old * self.echo;
        }
        Some(s)
    }
}
impl Source for Bent {
    fn current_span_len(&self) -> Option<usize> { None }
    fn channels(&self) -> ChannelCount { match &self.inner { Inner::File(f) => f.channels(), Inner::Made(_) => ChannelCount::MIN } }
    fn sample_rate(&self) -> SampleRate { match &self.inner { Inner::File(f) => f.sample_rate(), Inner::Made(_) => SampleRate::new(noise::RATE).unwrap() } }
    fn total_duration(&self) -> Option<Duration> { None }
}
/// Its file is still being read.
#[derive(Component)]
struct Waiting(Handle<AudioSource>, bool);
fn wake(mut commands: Commands, waiting: Query<(Entity, &Waiting, &Playing)>, files: Res<Assets<AudioSource>>, mut heard: ResMut<Assets<Heard>>) {
    for (e, w, p) in &waiting { if let Some(f) = files.get(&w.0) { commands.entity(e).remove::<Waiting>().insert(AudioPlayer(heard.add(Heard { file: Some(f.clone()), made: String::new(), looped: w.1, seed: 1, air: p.air.clone() }))); } }
}


fn loudness(settings: &Settings, channel: Channel, volume: f32, range: f32, distance: f32) -> f32 {
    let near = if range <= 0.0 { 1.0 } else { (1.0 - distance / range).clamp(0.0, 1.0).powi(2) };
    volume.max(0.0) * near * settings.volume * match channel { Channel::Effects => settings.effects_volume, Channel::Music => settings.music_volume }
}

/// Plays sounds from code: `sounds.at("sounds/bang.ogg", place)`.
#[derive(SystemParam)]
pub struct Sounds<'w, 's> {
    /// The same one must add to what was just played.
    pub(crate) commands: Commands<'w, 's>,
    server: Res<'w, AssetServer>,
    settings: Res<'w, Settings>,
    ears: Query<'w, 's, &'static GlobalTransform, With<EngineCamera>>,
    frame: Res<'w, Frame>,
    made: ResMut<'w, Assets<Heard>>,
}
impl Sounds<'_, '_> {
    /// Once, heard up to 25 m away.
    pub fn at(&mut self, file: &str, place: Vec3) -> Entity { self.play(&Sound { file: file.into(), range: 25.0, ..default() }, place, None) }
    /// Once, at the same loudness everywhere, for menus and the like.
    pub fn everywhere(&mut self, file: &str) -> Entity { self.play(&Sound { file: file.into(), range: 0.0, ..default() }, Vec3::ZERO, None) }
    /// Everything else. With an `owner`, it moves and ends with that entity.
    pub fn play(&mut self, sound: &Sound, place: Vec3, owner: Option<Entity>) -> Entity {
        if noise::known(&sound.file) {
            let air = Arc::new(Air::default());
            let seed = (place.x * 91.7 + place.z * 13.1) as i32 as u32 ^ (self.made.len() as u32).wrapping_mul(7919);
            let player = AudioPlayer(self.made.add(Heard { file: None, made: sound.file.clone(), looped: sound.looped && !noise::endless(&sound.file), seed, air: air.clone() }));
            let e = self.begin(sound, place, owner, air);
            self.commands.entity(e).insert(player);
            return e;
        }
        let handle = self.server.load::<AudioSource>(sound.file.clone());
        self.play_source(handle, sound, place, owner)
    }
    /// The same for a sound made in code; `Sound::file` is not used.
    pub fn play_source(&mut self, source: Handle<AudioSource>, sound: &Sound, place: Vec3, owner: Option<Entity>) -> Entity {
        let e = self.begin(sound, place, owner, Arc::new(Air::default()));
        self.commands.entity(e).insert(Waiting(source, sound.looped));
        e
    }
    fn begin(&mut self, sound: &Sound, place: Vec3, owner: Option<Entity>, air: Arc<Air>) -> Entity {
        let distance = self.ears.iter().next().map_or(0.0, |e| e.translation().distance(place)) / self.frame.unit();
        let settings = PlaybackSettings {
            // Loops begin again by themselves, so that what bends them goes on.
            mode: PlaybackMode::Despawn, spatial: sound.range > 0.0,
            volume: Volume::Linear(loudness(&self.settings, sound.channel, sound.volume, sound.range, distance)), ..default()
        };
        let playing = Playing { channel: sound.channel, volume: sound.volume, range: sound.range, age: 0.0, air, open: 1.0 };
        let mut e = self.commands.spawn((playing, settings, DespawnOnExit(Mode::Play), Transform::from_translation(if owner.is_some() { Vec3::ZERO } else { place })));
        if let Some(o) = owner { e.insert(ChildOf(o)); }
        e.id()
    }
}

/// Its first playing without a signal has begun.
#[derive(Component)]
struct Begun;

fn start(
    mut sounds: Sounds, mut signals: MessageReader<Signal>, all: Query<(Entity, &Sound, &GlobalTransform, Has<Begun>, Option<&Children>)>,
    (changed, playing): (Query<Entity, (Changed<Sound>, With<Begun>)>, Query<&Playing>),
) {
    let heard: Vec<String> = signals.read().map(|s| s.name.clone()).collect();
    for (e, sound, place, begun, children) in &all {
        if sound.file.is_empty() { continue; }
        let old = || children.into_iter().flatten().copied().filter(|c| playing.contains(*c)).collect::<Vec<_>>();
        if sound.on.is_empty() {
            if begun && !changed.contains(e) { continue; }
            old().into_iter().for_each(|c| sounds.commands.entity(c).despawn());
            sounds.commands.entity(e).try_insert(Begun);
        } else {
            if !heard.contains(&sound.on) { continue; }
            // The signal ends a loop that plays.
            if sound.looped && !old().is_empty() { old().into_iter().for_each(|c| sounds.commands.entity(c).despawn()); continue; }
        }
        sounds.play(sound, place.translation(), Some(e));
    }
}

fn steps(mut sounds: Sounds, walkers: Query<(Entity, &Footsteps, &Walker, &Gait, &Transform)>, mut last: Local<bevy::platform::collections::HashMap<Entity, (i64, usize)>>) {
    last.retain(|e, _| walkers.contains(*e));
    for (e, f, walker, gait, place) in &walkers {
        if f.files.is_empty() { continue; }
        // Longer steps at higher speed.
        let stride = f.stride.max(0.1) * (gait.velocity.length() / walker.speed.max(0.1)).clamp(1.0, 2.2).sqrt();
        let count = (gait.walked / stride) as i64;
        let (before, pick) = last.entry(e).or_insert((count, 0));
        // A change of speed moves the count as well, in either direction.
        let step = count != *before && gait.grounded && gait.velocity.length() > 0.3;
        *before = count;
        if !step && gait.landed.is_none() { continue; }
        // Never the same file twice in a row.
        *pick = (*pick + 1 + (count as usize * 7) % f.files.len().saturating_sub(1).max(1)) % f.files.len();
        let volume = f.volume * if gait.crouched { 0.35 } else { gait.landed.map_or(1.0, |v| 1.0 + v * 0.15) };
        sounds.play(&Sound { file: f.files[*pick].clone(), volume, range: 18.0, ..default() }, place.translation, None);
    }
}

fn mix(
    mut commands: Commands, settings: Res<Settings>, (time, real): (Res<Time<Virtual>>, Res<Time<bevy::time::Real>>), ears: Query<&GlobalTransform, With<EngineCamera>>,
    mut playing: Query<(Entity, &mut Playing, Has<Waiting>, &GlobalTransform, Option<&mut AudioSink>, Option<&mut SpatialAudioSink>, Option<&ChildOf>)>, powers: Query<&Power>,
) {
    let Some(ear) = ears.iter().next().map(|t| t.translation()) else { return };
    fn set(sink: &mut impl AudioSinkPlayback, volume: f32, paused: bool) {
        sink.set_volume(Volume::Linear(volume));
        if sink.is_paused() != paused { if paused { sink.pause() } else { sink.play() } }
    }
    for (e, mut p, waits, place, flat, spatial, owner) in &mut playing {
        let volume = loudness(&settings, p.channel, p.volume * owner.and_then(|o| powers.get(o.parent()).ok()).map_or(1.0, |p| p.0), p.range, place.translation().distance(ear)) * (0.45 + 0.55 * p.open);
        match (flat, spatial) {
            (Some(mut s), _) => set(&mut *s, volume, time.is_paused()),
            (_, Some(mut s)) => set(&mut *s, volume, time.is_paused()),
            _ => {
                // The file is missing, or the computer has no sound.
                p.age += real.delta_secs();
                if p.age > if waits { 20.0 } else { 5.0 } { commands.entity(e).try_despawn(); }
            }
        }
    }
}

/// What the ear is surrounded by.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct Around { /** How much comes back from walls, up to 0.6. */ pub echo: f32, /** How much is over one's head, from 0 to 1. */ pub shelter: f32 }

/// Walls dull what is behind them, and large closed rooms answer.
fn surroundings(
    query: SpatialQuery, time: Res<Time>, mut around: ResMut<Around>, ears: Query<&GlobalTransform, With<EngineCamera>>, flat: Query<(), With<crate::flat::FlatView>>, mut playing: Query<(Entity, &mut Playing, &GlobalTransform)>,
    (above, walkers): (Query<&ChildOf>, Query<Entity, With<Walker>>), (mut wait, mut goal): (Local<f32>, Local<Around>), mut blocked: Local<bevy::platform::collections::HashMap<Entity, bool>>,
) {
    let Some(ear) = ears.iter().next().map(|t| t.translation()).filter(|_| flat.is_empty()) else { return };
    let dt = time.delta_secs();
    *wait -= dt;
    let look = *wait <= 0.0;
    // People do not stop sounds.
    let not = SpatialQueryFilter::from_excluded_entities(walkers.iter());
    if look {
        *wait = 0.2;
        let (mut far, mut hits, mut over) = (0.0, 0, 0);
        for i in 0..14 {
            let a = i as f32 * 0.785;
            let way = if i < 8 { Vec3::new(a.sin(), 0.08, a.cos()) } else if i < 13 { Vec3::new(a.sin() * 0.7, 1.0, a.cos() * 0.7) } else { Vec3::Y };
            if let Some(h) = Dir3::new(way).ok().and_then(|d| query.cast_ray(ear, d, 45.0, false, &not)) { hits += 1; far += h.distance; if i >= 8 { over += 1; } }
        }
        let closed = hits as f32 / 14.0;
        let mean = far / hits.max(1) as f32;
        *goal = Around { shelter: over as f32 / 6.0, echo: ((closed - 0.72) / 0.28).clamp(0.0, 1.0) * (over as f32 / 6.0) * ((mean - 1.6) / 14.0).clamp(0.0, 0.6) };
        blocked.retain(|e, _| playing.contains(*e));
        for (e, p, t) in &playing {
            if p.range <= 0.0 { continue; }
            let owners: Vec<Entity> = above.iter_ancestors(e).collect();
            let not = SpatialQueryFilter::from_excluded_entities(walkers.iter().chain(owners));
            let to = t.translation();
            blocked.insert(e, ear.distance(to) < p.range && Dir3::new_and_length(to - ear).is_ok_and(|(d, far)| far > 1.0 && query.cast_ray(ear, d, far - 0.4, false, &not).is_some()));
        }
    }
    let ease = 1.0 - (-6.0 * dt).exp();
    around.echo += (goal.echo - around.echo) * ease;
    around.shelter += (goal.shelter - around.shelter) * ease;
    for (e, mut p, _) in &mut playing {
        let want = if p.range <= 0.0 { p.open } else if blocked.get(&e).copied().unwrap_or(false) { 0.22 } else { 1.0 };
        p.open += (want - p.open) * ease;
        p.air.set(p.open, if p.channel == Channel::Music || p.range <= 0.0 { 0.0 } else { around.echo });
    }
}
impl Playing { /** For sounds without a place, such as rain on a roof. */ pub fn set_open(&mut self, open: f32) { self.open = open; self.air.set(open, 0.0); } }

/// How much the player is in danger, from 0 to 1.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct Danger(pub f32);
#[derive(Component)]
struct Pieces([Option<Entity>; 2], f32);
fn music(mut sounds: Sounds, all: Query<(Entity, &Music, Option<&Pieces>), Without<crate::particles::SeenBy>>, changed: Query<(), Changed<Music>>, foes: Query<(&Foe, &Mind)>, players: Query<(), With<crate::player::Player>>, mut playing: Query<&mut Playing>, mut danger: ResMut<Danger>, time: Res<Time>, mut left: Local<f32>) {
    let fight = foes.iter().any(|(f, m)| !f.friend && matches!(m.mood, Mood::Fights) && m.target.is_some_and(|t| players.contains(t)));
    let hold = all.iter().next().map_or(4.0, |m| m.1.hold);
    if fight { *left = hold; } else { *left = (*left - time.delta_secs()).max(0.0); }
    danger.0 = if *left > 0.0 { 1.0 } else { 0.0 };
    for (e, m, pieces) in &all {
        let Some(p) = pieces.filter(|_| !changed.contains(e)) else {
            for old in pieces.into_iter().flat_map(|p| p.0).flatten() { sounds.commands.entity(old).try_despawn(); }
            let mut begin = |file: &String| (!file.is_empty()).then(|| sounds.play(&Sound { file: file.clone(), channel: Channel::Music, volume: 0.0, looped: true, range: 0.0, ..default() }, Vec3::ZERO, None));
            let both = [begin(&m.calm), begin(&m.danger)];
            sounds.commands.entity(e).try_insert(Pieces(both, danger.0));
            continue;
        };
        let step = time.delta_secs() / m.fade.max(0.05);
        let now = p.1 + (danger.0 - p.1).clamp(-step, step);
        // Without a piece for danger the calm one goes on.
        let share = if m.danger.is_empty() { 0.0 } else { now };
        for (piece, v) in p.0.iter().zip([(1.0 - share).sqrt(), share.sqrt()]) { if let Some(mut s) = piece.and_then(|p| playing.get_mut(p).ok()) { s.volume = v * m.volume; } }
        if now != p.1 { sounds.commands.entity(e).try_insert(Pieces(p.0, now)); }
    }
}

fn listen(mut commands: Commands, cameras: Query<Entity, Added<EngineCamera>>) { for e in &cameras { commands.entity(e).insert(SpatialListener::new(0.2)); } }
fn reset(mut commands: Commands, all: Query<Entity, Or<(With<Begun>, With<Pieces>)>>) { for e in &all { commands.entity(e).try_remove::<(Begun, Pieces)>(); } }

pub(crate) struct SoundPlugin;
impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Frame>().game_component::<Sound>().game_component::<Footsteps>().game_component::<Music>().init_resource::<Around>().init_resource::<Danger>()
            // Bevy's own falloff depends on this and cannot be given a range. Made tiny, it only tells left from right.
            .insert_resource(DefaultSpatialScale(SpatialScale::new(0.0005)))
            .add_systems(Update, ((start, steps, music, wake).chain().after(KitSystems::React).run_if(in_state(Mode::Play)), listen, (surroundings, mix).chain()))
            .add_systems(OnExit(Mode::Play), reset);
        if app.is_plugin_added::<bevy::audio::AudioPlugin>() { app.add_audio_source::<Heard>(); } else { app.init_asset::<AudioSource>().init_asset::<Heard>(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sounds_fade_with_distance_and_settings() {
        let s = Settings { volume: 0.5, effects_volume: 1.0, music_volume: 0.0, ..default() };
        assert_eq!(loudness(&s, Channel::Effects, 1.0, 10.0, 0.0), 0.5);
        assert!(loudness(&s, Channel::Effects, 1.0, 10.0, 5.0) < 0.25);
        assert_eq!(loudness(&s, Channel::Effects, 1.0, 10.0, 11.0), 0.0);
        assert_eq!(loudness(&s, Channel::Effects, 1.0, 0.0, 900.0), 0.5, "no range is heard everywhere");
        assert_eq!(loudness(&s, Channel::Music, 1.0, 0.0, 0.0), 0.0);
    }
}
