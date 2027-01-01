//! Effects made of several things at once: an explosion is a flash, sparks, smoke, a ring, a mark on the ground, a
//! shaking picture and a sound. And lines that shine: trails behind things, lightning and beams.
use crate::{KitSystems, lamp::Lamp, logic::{Health, Signal}, mesh::Builder, particles::{Dot, Emitter, Now, SeenBy, Stop}, paths::Land, sheet::chance, sound::{Sound, Sounds}, timeline::{Director, Ease, Power}, walker::Gait};
use avian3d::prelude::{ColliderDensity, Collider, LinearVelocity, RigidBody, SpatialQuery, SpatialQueryFilter};
use bevy::{camera::visibility::{NoFrustumCulling, RenderLayers}, light::{NotShadowCaster, NotShadowReceiver}, prelude::*};
use stillwood::prelude::*;

// ---------------------------------------------------------------- one after another

#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
pub enum Part {
    /// `burst` at once, and `rate` for so many seconds.
    Particles { emitter: Emitter, seconds: f32 },
    /// Light all around.
    Flash { color: Color, lumens: f32, range: f32, seconds: f32 },
    /// Spreads along the ground.
    Ring { color: Color, size: f32, seconds: f32, upright: bool },
    /// Stays on the ground for a while.
    Mark { picture: String, color: Color, size: f32, seconds: f32 },
    Sound { file: String, volume: f32 },
    Shake { metres: f32, seconds: f32 },
    /// The whole game.
    Slow { speed: f32, seconds: f32 },
    /// Solid pieces that fly around.
    Debris { count: u32, size: f32, speed: f32, color: Color, seconds: f32 },
    /// Pushes loose things and people away, and takes points of health.
    Blast { radius: f32, speed: f32, harm: f32 },
    Signal { name: String },
}
impl Default for Part { fn default() -> Self { Self::Particles { emitter: Emitter::sparks(""), seconds: 0.0 } } }
impl Part {
    pub const ALL: [(&'static str, fn() -> Part); 10] = [
        ("Particles", Part::default), ("Flash", || Part::Flash { color: Color::srgb(1.0, 0.75, 0.4), lumens: 400_000.0, range: 15.0, seconds: 0.3 }),
        ("Ring", || Part::Ring { color: Color::srgba(1.0, 0.85, 0.6, 0.8), size: 6.0, seconds: 0.5, upright: false }), ("Mark on the ground", || Part::Mark { picture: String::new(), color: Color::srgba(0.03, 0.025, 0.02, 0.85), size: 3.0, seconds: 20.0 }),
        ("Sound", || Part::Sound { file: String::new(), volume: 1.0 }), ("Shake", || Part::Shake { metres: 0.2, seconds: 0.5 }), ("Slow motion", || Part::Slow { speed: 0.3, seconds: 0.4 }),
        ("Debris", || Part::Debris { count: 10, size: 0.16, speed: 6.0, color: Color::srgb(0.35, 0.32, 0.28), seconds: 5.0 }), ("Blast", || Part::Blast { radius: 5.0, speed: 9.0, harm: 40.0 }), ("Signal", || Part::Signal { name: String::new() }),
    ];
    pub fn title(&self) -> &'static str { match self { Self::Particles { .. } => "Particles", Self::Flash { .. } => "Flash", Self::Ring { .. } => "Ring", Self::Mark { .. } => "Mark on the ground", Self::Sound { .. } => "Sound", Self::Shake { .. } => "Shake", Self::Slow { .. } => "Slow motion", Self::Debris { .. } => "Debris", Self::Blast { .. } => "Blast", Self::Signal { .. } => "Signal" } }
}
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct Piece { /** Seconds after the start. */ pub after: f32, /** Metres from the object. */ pub at: Vec3, pub what: Part }

/// Plays its parts at a signal, or from the start of the game.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Effect {
    pub on: String,
    /// Plays again after so many seconds. 0 does not.
    pub every: f32,
    pub parts: Vec<Piece>,
}
impl Effect {
    /// Seconds until the last part begins.
    pub fn length(&self) -> f32 { self.parts.iter().map(|p| p.after).fold(0.0, f32::max) }
    pub const READY: [(&'static str, fn() -> Effect); 8] = [("Explosion", Effect::explosion), ("Hit", Effect::hit), ("Magic burst", Effect::magic), ("Heal", Effect::heal), ("Landing", Effect::landing), ("Found something", Effect::found), ("Portal", Effect::portal), ("Splash", Effect::splash)];
    fn of(parts: Vec<(f32, Part)>) -> Self { Self { on: "effect".into(), every: 0.0, parts: parts.into_iter().map(|(after, what)| Piece { after, at: Vec3::ZERO, what }).collect() } }
    pub fn explosion() -> Self {
        let s = |at, size, r, g, b, a| Stop { at, size, color: Color::srgba(r, g, b, a) };
        let fire = Emitter { rate: 0.0, burst: 26, life: 0.9, area: Vec3::splat(0.8), round: true, speed: 3.5, spread: 180.0, lift: 1.5, drag: 3.5, spin: 120.0, life_line: vec![s(0.0, 0.6, 1.0, 0.95, 0.7, 1.0), s(0.2, 1.6, 1.0, 0.55, 0.12, 0.9), s(0.5, 1.9, 0.5, 0.12, 0.03, 0.6), s(1.0, 2.2, 0.08, 0.07, 0.07, 0.0)], ..default() };
        let smoke = Emitter { rate: 0.0, burst: 22, life: 3.2, area: Vec3::splat(1.4), round: true, speed: 1.6, spread: 180.0, lift: 0.9, drag: 1.6, swirl: 0.8, spin: 40.0, size: Vec2::new(1.0, 3.4), color: Color::srgba(0.13, 0.12, 0.12, 0.55), end_color: Color::srgba(0.3, 0.3, 0.3, 0.0), ..default() };
        let sparks = Emitter { burst: 60, rate: 0.0, life: 1.4, speed: 11.0, spread: 85.0, lift: -9.8, drag: 0.6, bounce: 0.4, stretch: 4.0, size: Vec2::new(0.05, 0.02), color: Color::srgb(1.0, 0.85, 0.5), end_color: Color::srgba(1.0, 0.25, 0.05, 0.0), glowing: true, ..default() };
        Self::of(vec![(0.0, Part::Flash { color: Color::srgb(1.0, 0.7, 0.35), lumens: 1_500_000.0, range: 22.0, seconds: 0.5 }), (0.0, Part::Particles { emitter: fire, seconds: 0.0 }), (0.0, Part::Particles { emitter: sparks, seconds: 0.0 }), (0.06, Part::Particles { emitter: smoke, seconds: 0.0 }), (0.0, Part::Ring { color: Color::srgba(1.0, 0.8, 0.5, 0.7), size: 9.0, seconds: 0.45, upright: false }), (0.0, Part::Mark { picture: String::new(), color: Color::srgba(0.02, 0.017, 0.015, 0.9), size: 4.0, seconds: 25.0 }), (0.0, Part::Shake { metres: 0.28, seconds: 0.7 }), (0.0, Part::Debris { count: 12, size: 0.18, speed: 8.0, color: Color::srgb(0.3, 0.27, 0.24), seconds: 6.0 }), (0.0, Part::Blast { radius: 5.0, speed: 9.0, harm: 40.0 })])
    }
    pub fn hit() -> Self { Self::of(vec![(0.0, Part::Flash { color: Color::srgb(1.0, 0.9, 0.7), lumens: 120_000.0, range: 5.0, seconds: 0.12 }), (0.0, Part::Particles { emitter: Emitter { burst: 18, life: 0.35, speed: 6.0, spread: 180.0, stretch: 5.0, ..Emitter::sparks("") }, seconds: 0.0 }), (0.0, Part::Slow { speed: 0.12, seconds: 0.07 }), (0.0, Part::Shake { metres: 0.05, seconds: 0.18 })]) }
    pub fn magic() -> Self { Self::of(vec![(0.0, Part::Particles { emitter: Emitter { rate: 120.0, life: 0.7, area: Vec3::new(1.8, 0.05, 1.8), ..Emitter::magic() }, seconds: 0.6 }), (0.5, Part::Flash { color: Color::srgb(0.5, 0.6, 1.0), lumens: 500_000.0, range: 12.0, seconds: 0.5 }), (0.5, Part::Ring { color: Color::srgba(0.4, 0.6, 1.0, 0.9), size: 7.0, seconds: 0.6, upright: false }), (0.5, Part::Particles { emitter: Emitter { rate: 0.0, burst: 90, life: 1.1, speed: 5.0, spread: 180.0, lift: 1.0, drag: 2.0, ..Emitter::magic() }, seconds: 0.0 })]) }
    pub fn heal() -> Self { Self::of(vec![(0.0, Part::Particles { emitter: Emitter { rate: 45.0, life: 1.2, area: Vec3::new(1.0, 0.1, 1.0), round: true, color: Color::srgb(0.4, 1.0, 0.5), end_color: Color::srgba(0.9, 1.0, 0.4, 0.0), ..Emitter::magic() }, seconds: 1.2 }), (0.0, Part::Flash { color: Color::srgb(0.5, 1.0, 0.6), lumens: 90_000.0, range: 6.0, seconds: 1.4 }), (0.1, Part::Ring { color: Color::srgba(0.5, 1.0, 0.6, 0.6), size: 2.6, seconds: 0.9, upright: false })]) }
    pub fn landing() -> Self { Self::of(vec![(0.0, Part::Particles { emitter: Emitter { rate: 0.0, burst: 20, life: 0.9, area: Vec3::new(0.6, 0.05, 0.6), speed: 1.8, spread: 88.0, drag: 3.0, size: Vec2::new(0.15, 0.6), color: Color::srgba(0.65, 0.6, 0.5, 0.45), end_color: Color::srgba(0.7, 0.65, 0.55, 0.0), ..default() }, seconds: 0.0 }), (0.0, Part::Shake { metres: 0.04, seconds: 0.2 })]) }
    pub fn found() -> Self { Self::of(vec![(0.0, Part::Particles { emitter: Emitter { burst: 26, rate: 0.0, life: 0.8, speed: 2.4, spread: 180.0, lift: 0.8, drag: 2.0, size: Vec2::new(0.09, 0.0), color: Color::srgb(1.0, 0.9, 0.4), end_color: Color::srgba(1.0, 0.7, 0.2, 0.0), glowing: true, ..default() }, seconds: 0.0 }), (0.0, Part::Flash { color: Color::srgb(1.0, 0.85, 0.4), lumens: 60_000.0, range: 5.0, seconds: 0.4 })]) }
    pub fn portal() -> Self { let mut e = Self::of(vec![(0.0, Part::Ring { color: Color::srgba(0.7, 0.35, 1.0, 0.8), size: 3.0, seconds: 1.0, upright: true }), (0.0, Part::Particles { emitter: Emitter { rate: 60.0, life: 1.0, area: Vec3::new(1.6, 2.2, 0.1), round: true, speed: 0.4, spread: 180.0, swirl: 3.0, ..Emitter::magic() }, seconds: 1.0 })]); e.on.clear(); e.every = 1.0; e }
    pub fn splash() -> Self { Self::of(vec![(0.0, Part::Particles { emitter: Emitter { rate: 0.0, burst: 60, life: 0.9, speed: 4.5, spread: 28.0, ..Emitter::fountain() }, seconds: 0.0 }), (0.0, Part::Ring { color: Color::srgba(0.85, 0.95, 1.0, 0.5), size: 2.4, seconds: 0.8, upright: false })]) }
}

/// Where an effect is played: at a place of its own, so that its object may be gone by then.
#[derive(Component)]
struct Play { effect: Effect, age: f32, next: Vec<bool>, by: Option<Entity>, seen: Option<(SeenBy, RenderLayers)> }
/// Ends by itself.
#[derive(Component)]
pub(crate) struct Ends(f32);
#[derive(Component)]
struct Fades { age: f32, seconds: f32 }
/// Begun already, and the seconds since then.
#[derive(Component)]
struct Started(f32);

/// Play an effect at a place, whether or not any object has it. Works while editing as well.
pub fn play(world: &mut World, effect: &Effect, place: Transform, by: Option<Entity>) { let seen = by.and_then(|b| Some((*world.get::<SeenBy>(b)?, world.get::<RenderLayers>(b)?.clone()))); world.spawn((Play { effect: effect.clone(), age: 0.0, next: vec![true; effect.parts.len()], by, seen }, Unsaved, Transform { scale: Vec3::ONE, ..place })); }

fn start(mut commands: Commands, all: Query<(Entity, &Effect, &GlobalTransform, Option<&Started>)>, mut signals: MessageReader<Signal>, time: Res<Time>) {
    let heard: Vec<(String, Option<Entity>)> = signals.read().map(|s| (s.name.clone(), s.from)).filter(|s| !s.0.is_empty()).collect();
    for (e, f, place, started) in &all {
        let age = started.map_or(0.0, |s| s.0) + time.delta_secs();
        let first = f.on.is_empty() && started.is_none();
        let again = f.on.is_empty() && f.every > 0.0 && age >= f.every;
        commands.entity(e).try_insert(Started(if first || again { 0.0 } else { age }));
        if first || again || heard.iter().any(|h| h.0 == f.on) { let (f, place) = (f.clone(), place.compute_transform()); commands.queue(move |world: &mut World| play(world, &f, place, Some(e))); }
    }
}

fn run(world: &mut World) {
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Play>>().iter(world).collect();
    if all.is_empty() { return; }
    let edit = *world.resource::<State<Mode>>().get() == Mode::Edit;
    let dt = if edit { world.resource::<Time<bevy::time::Real>>().delta_secs().min(0.1) } else { world.resource::<Time>().delta_secs() };
    for me in all {
        let (Some(place), Some(mut p)) = (world.get::<Transform>(me).copied(), world.entity_mut(me).take::<Play>()) else { continue };
        let first = p.age == 0.0;
        for (i, piece) in p.effect.parts.iter().enumerate() {
            if !p.next[i] || piece.after > p.age + if first { 0.0 } else { dt } { continue; }
            p.next[i] = false;
            let at = Transform { translation: place.transform_point(piece.at), ..place };
            begin(world, &piece.what, at, p.by, edit, p.seen.clone());
        }
        p.age += dt.max(1e-4);
        if p.next.iter().any(|n| *n) { world.entity_mut(me).insert(p); } else { world.despawn(me); }
    }
}
fn begin(world: &mut World, part: &Part, at: Transform, by: Option<Entity>, edit: bool, seen: Option<(SeenBy, RenderLayers)>) {
    let mut made = None;
    match part {
        Part::Particles { emitter, seconds } => {
            let mut m = emitter.clone();
            m.on.clear();
            if *seconds <= 0.0 { m.rate = 0.0; }
            made = Some(world.spawn((m, Now, at, Ends(seconds + emitter.life * 1.4 + 0.2), Fades { age: 0.0, seconds: -seconds }, Unsaved)).id());
        }
        Part::Flash { color, lumens, range, seconds } => made = Some(world.spawn((Lamp { color: *color, lumens: *lumens, range: *range, ..default() }, Power(1.0), at.with_translation(at.translation + at.up() * 0.3), Fades { age: 0.0, seconds: seconds.max(0.02) }, Ends(*seconds), Unsaved)).id()),
        Part::Ring { color, size, seconds, upright } => made = Some(world.spawn((Wave { color: *color, size: *size, seconds: seconds.max(0.02), upright: *upright, age: 0.0 }, at, Visibility::default(), Unsaved)).id()),
        Part::Mark { picture, color, size, seconds } => made = Some(world.spawn((Mark { picture: picture.clone(), color: *color, size: *size, seconds: *seconds }, Fresh(0.0), at, Unsaved)).id()),
        Part::Sound { file, volume } => if !file.is_empty() && world.contains_resource::<bevy::audio::DefaultSpatialScale>() { let _ = world.run_system_cached_with(|In((s, at)): In<(Sound, Vec3)>, mut sounds: Sounds| { sounds.play(&s, at, None); }, (Sound { file: file.clone(), volume: *volume, range: 40.0, ..default() }, at.translation)); },
        Part::Shake { metres, seconds } => if !edit && world.contains_resource::<Director>() {
            // Less from far away.
            let far = world.query_filtered::<&GlobalTransform, With<EngineCamera>>().iter(world).next().map_or(0.0, |c| if c.translation().z == crate::flat::FAR_OFF { c.translation().xy().distance(at.translation.xy()) } else { c.translation().distance(at.translation) });
            world.resource_mut::<Director>().shake(metres / (1.0 + (far / 12.0).powi(2)), *seconds);
        },
        Part::Slow { speed, seconds } => if !edit && let Some(mut d) = world.get_resource_mut::<Director>() { d.slow = Some((*speed, *seconds)); },
        Part::Signal { name } => if !edit && !name.is_empty() { world.write_message(Signal { name: name.clone(), from: by, by: None }); },
        Part::Debris { count, size, speed, color, seconds } => {
            let seed = (at.translation.x + at.translation.z).to_bits() ^ world.resource::<Time<bevy::time::Real>>().elapsed().as_millis() as u32;
            let flat = world.query_filtered::<(), With<crate::flat::FlatView>>().iter(world).next().is_some();
            for i in 0..if edit { 0 } else { (*count).min(80) } {
                let r = |k: u32| chance(seed, i, k) * 2.0 - 1.0;
                let mut way = Vec3::new(r(1), 0.7 + r(2) * 0.5, r(3)).normalize();
                if flat { way.z = 0.0; }
                let s = Vec3::new(1.0 + r(4) * 0.4, 1.0 + r(5) * 0.4, 1.0 + r(6) * 0.4) * *size;
                let mut o = world.spawn((crate::block::Block { size: s, color: *color, ..default() }, at.with_translation(at.translation + way * size * 2.0), RigidBody::Dynamic, Collider::cuboid(s.x, s.y, s.z), ColliderDensity(200.0), LinearVelocity(way * *speed * (0.6 + 0.4 * r(7).abs())), avian3d::prelude::AngularVelocity(if flat { Vec3::Z * r(8) } else { Vec3::new(r(8), r(9), r(10)) } * 12.0), Ends(seconds * (0.7 + 0.3 * r(11).abs())), Unsaved, DespawnOnExit(Mode::Play)));
                if flat { o.insert(avian3d::prelude::LockedAxes::new().lock_translation_z().lock_rotation_x().lock_rotation_y()); }
            }
        }
        Part::Blast { radius, speed, harm } => if !edit {
            let share = |p: Vec3| (1.0 - p.distance(at.translation) / radius.max(0.1)).clamp(0.0, 1.0);
            let push = |p: Vec3| ((p - at.translation).normalize_or(Vec3::Y) + Vec3::Y * 0.5) * speed * share(p);
            for (t, body, mut v) in world.query::<(&GlobalTransform, &RigidBody, &mut LinearVelocity)>().iter_mut(world) { if *body == RigidBody::Dynamic && share(t.translation()) > 0.0 { v.0 += push(t.translation()); } }
            for (t, mut g) in world.query::<(&GlobalTransform, &mut Gait)>().iter_mut(world) { let p = t.translation() + Vec3::Y * 0.9; if share(p) > 0.0 { g.push(push(p)); } }
            if *harm != 0.0 { for (t, mut h) in world.query::<(&GlobalTransform, &mut Health)>().iter_mut(world) { let s = share(t.translation()).max(share(t.translation() + Vec3::Y * 0.9)); if s > 0.0 { h.points = (h.points - harm * s).min(h.most); } } }
        },
    }
    if let (Some(e), Some((by, layers))) = (made, seen) { world.entity_mut(e).insert((by, layers)); }
}
fn fade(mut commands: Commands, mut all: Query<(Entity, &mut Fades, Option<&mut Power>, Option<&mut Emitter>)>, mut ends: Query<(Entity, &mut Ends)>, (time, real, mode): (Res<Time>, Res<Time<bevy::time::Real>>, Res<State<Mode>>)) {
    let dt = if *mode.get() == Mode::Edit { real.delta_secs().min(0.1) } else { time.delta_secs() };
    for (_, mut f, power, emitter) in &mut all {
        f.age += dt;
        // Emitters just stop to send new ones.
        if let Some(mut m) = emitter { if m.rate > 0.0 && f.age > -f.seconds { m.rate = 0.0; } } else if let Some(mut p) = power { p.0 = (1.0 - f.age / f.seconds).max(0.0).powi(2); }
    }
    for (e, mut n) in &mut ends { n.0 -= dt; if n.0 <= 0.0 { commands.entity(e).try_despawn(); } }
}
fn reset(mut commands: Commands, all: Query<Entity, Or<(With<Play>, With<Ends>, With<Wave>, With<Fresh>)>>, started: Query<Entity, With<Started>>) { for e in &all { commands.entity(e).try_despawn(); } for e in &started { commands.entity(e).try_remove::<Started>(); } }

// ---------------------------------------------------------------- rings

#[derive(Component)]
struct Wave { color: Color, size: f32, seconds: f32, upright: bool, age: f32 }
#[derive(Resource, Default)]
struct Shapes { ring: Option<Handle<Mesh>> }

fn waves(mut commands: Commands, mut all: Query<(Entity, &mut Wave, &mut Transform, Option<&MeshMaterial3d<StandardMaterial>>)>, (mut meshes, mut materials, mut shapes): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, ResMut<Shapes>), (time, real, mode): (Res<Time>, Res<Time<bevy::time::Real>>, Res<State<Mode>>)) {
    let dt = if *mode.get() == Mode::Edit { real.delta_secs().min(0.1) } else { time.delta_secs() };
    for (e, mut w, mut t, material) in &mut all {
        let share = (w.age / w.seconds).min(1.0);
        let wide = Ease::Out.at(share) * w.size * 0.5;
        t.scale = Vec3::splat(wide.max(0.01));
        let c = w.color.to_linear();
        let color = LinearRgba { alpha: c.alpha * (1.0 - share).powf(1.3), ..c };
        if let Some(m) = material { if let Some(mut m) = materials.get_mut(&m.0) { m.base_color = color.into(); } } else {
            let mesh = shapes.ring.get_or_insert_with(|| {
                // Bright at the outer edge and nothing toward the middle.
                let rows: Vec<Vec<Vec3>> = (0..=64).map(|i| { let (s, c) = (i as f32 / 64.0 * std::f32::consts::TAU).sin_cos(); [0.55, 0.85, 0.96, 1.0].map(|r| Vec3::new(c, 0.0, -s) * r).to_vec() }).collect();
                let mut b = Builder::default();
                b.sheet(&rows, |_, _| Vec2::ZERO, |_, c| Color::WHITE.with_alpha([0.0, 0.35, 1.0, 0.0][c]), false);
                meshes.add(b.mesh())
            }).clone();
            let material = materials.add(StandardMaterial { base_color: color.into(), unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, ..default() });
            if w.upright { t.rotation *= Quat::from_rotation_x(std::f32::consts::FRAC_PI_2); } else { t.translation += Vec3::Y * 0.12; }
            commands.entity(e).try_insert((Mesh3d(mesh), MeshMaterial3d(material), NotShadowCaster, NotShadowReceiver));
        }
        w.age += dt;
        if w.age >= w.seconds { commands.entity(e).try_despawn(); }
    }
}

// ---------------------------------------------------------------- marks

/// A picture that lies on the ground below the object and follows its shape: tracks, moss, blood, cracks, runes.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Mark {
    /// Without one it is a soft, round spot.
    pub picture: String,
    pub color: Color,
    /// Metres across.
    pub size: f32,
    /// Fades away after so many. 0 stays.
    pub seconds: f32,
}
impl Default for Mark { fn default() -> Self { Self { picture: String::new(), color: Color::srgba(0.1, 0.08, 0.06, 0.8), size: 2.0, seconds: 0.0 } } }
/// Made by an effect, and so many seconds ago.
#[derive(Component)]
struct Fresh(f32);
#[derive(Component)]
struct Laid { drawn: Entity, material: Handle<StandardMaterial> }
#[derive(Component)]
struct LaidFor(Entity);

fn lay(
    mut commands: Commands, marks: Query<(Entity, &Mark, &GlobalTransform, Option<&Laid>, Option<&RenderLayers>)>, changed: Query<(), Or<(Changed<Mark>, Changed<GlobalTransform>)>>, reshaped: Query<(), (Changed<crate::terrain::Field>, Without<Unsaved>)>,
    land: Land, server: Res<AssetServer>, dot: Res<Dot>, (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>), old: Query<(Entity, &LaidFor)>, (mode, solid): (Res<State<Mode>>, Solid),
) {
    for (e, of) in &old { if !marks.contains(of.0) { commands.entity(e).try_despawn(); } }
    let play = *mode.get() == Mode::Play;
    for (e, m, place, laid, layers) in &marks {
        if laid.is_some() && !changed.contains(e) && reshaped.is_empty() { continue; }
        if let Some(l) = laid { commands.entity(l.drawn).try_despawn(); }
        let (_, turn, at) = place.to_scale_rotation_translation();
        const N: usize = 8;
        let flat = land.is_flat();
        let rows: Vec<Vec<Vec3>> = (0..=N).map(|y| (0..=N).map(|x| {
            let from = (Vec2::new(x as f32, y as f32) / N as f32 - 0.5) * m.size;
            if flat { return at + turn * Vec3::new(from.x, from.y, 0.0) + Vec3::Z * 0.2; }
            let p = at + turn * Vec3::new(from.x, 0.0, -from.y);
            // On whatever is solid while the game runs, and otherwise on the ground if that is near.
            let hit = if play { solid.below(p + Vec3::Y * 0.5, 2.5) } else { None };
            let ground = land.height(p.x, p.z).filter(|h| (h - at.y).abs() < 1.5 + m.size * 0.5);
            p.with_y(hit.or(ground).unwrap_or(p.y) + 0.025)
        }).collect()).collect();
        let mut b = Builder::default();
        b.sheet(&rows, |r, c| Vec2::new(c as f32 / N as f32, 1.0 - r as f32 / N as f32), |_, _| Color::WHITE, false);
        let material = materials.add(StandardMaterial { base_color: m.color, base_color_texture: Some(if m.picture.is_empty() { dot.0.clone() } else { server.load(m.picture.clone()) }), alpha_mode: AlphaMode::Blend, unlit: flat, perceptual_roughness: 0.95, reflectance: 0.2, depth_bias: 40.0, cull_mode: None, ..default() });
        let drawn = commands.spawn((LaidFor(e), Mesh3d(meshes.add(b.mesh())), MeshMaterial3d(material.clone()), NotShadowCaster, layers.cloned().unwrap_or_default())).id();
        commands.entity(e).try_insert(Laid { drawn, material });
    }
}
/// Rays, where there are bodies.
#[derive(bevy::ecs::system::SystemParam)]
struct Solid<'w, 's> { query: SpatialQuery<'w, 's>, bodies: Query<'w, 's, &'static RigidBody> }
impl Solid<'_, '_> { fn below(&self, from: Vec3, far: f32) -> Option<f32> { let still = |e: Entity| !self.bodies.get(e).is_ok_and(|b| *b != RigidBody::Static); self.query.cast_ray_predicate(from, Dir3::NEG_Y, far, true, &SpatialQueryFilter::default(), &still).map(|h| from.y - h.distance) } }
fn weather(mut commands: Commands, mut all: Query<(Entity, &Mark, &mut Fresh, Option<&Laid>)>, mut materials: ResMut<Assets<StandardMaterial>>, (time, real, mode): (Res<Time>, Res<Time<bevy::time::Real>>, Res<State<Mode>>)) {
    // Shorter in the editor, where it only shows how it will look.
    let edit = *mode.get() == Mode::Edit;
    let dt = if edit { real.delta_secs() } else { time.delta_secs() };
    for (e, m, mut f, laid) in &mut all {
        f.0 += dt;
        let life = if m.seconds <= 0.0 && !edit { continue } else if edit { m.seconds.clamp(1.0, 3.0) } else { m.seconds };
        let left = ((life - f.0) / (life * 0.3).max(0.1)).clamp(0.0, 1.0);
        if left < 1.0 && let Some(l) = laid && let Some(mut mat) = materials.get_mut(&l.material) { mat.base_color = m.color.with_alpha(m.color.alpha() * left); }
        if f.0 >= life { commands.entity(e).try_despawn(); }
    }
}

// ---------------------------------------------------------------- trails and lightning

/// A ribbon behind a moving object: swords, wheels, comets, magic.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Trail {
    /// Two points of the object that the ribbon hangs between, such as both ends of a blade. When they are the same it is
    /// a line `wide` across that faces the camera.
    pub from: Vec3,
    pub to: Vec3,
    pub wide: f32,
    pub seconds: f32,
    pub color: Color,
    pub end_color: Color,
    pub glowing: bool,
    /// Along the ribbon. Without one it is plain.
    pub picture: String,
    /// Only while it moves faster, in metres per second.
    pub faster: f32,
    /// This signal stops and starts it.
    pub on: String,
}
impl Default for Trail { fn default() -> Self { Self { from: Vec3::ZERO, to: Vec3::ZERO, wide: 0.2, seconds: 0.5, color: Color::srgba(0.5, 0.8, 1.0, 0.8), end_color: Color::srgba(0.2, 0.3, 1.0, 0.0), glowing: true, picture: String::new(), faster: 0.5, on: String::new() } } }

/// Lightning, beams and magic threads. From this object to another.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform)]
pub struct Bolt {
    /// The name of an object, or `player`. Without one it goes along the object's -Z until it meets something.
    pub to: String,
    /// The farthest it reaches.
    pub reach: f32,
    pub wide: f32,
    /// How far it jumps aside, as a share of its length. 0 is a straight beam.
    pub wild: f32,
    pub branches: u32,
    /// How often it changes, each second.
    pub flicker: f32,
    pub color: Color,
    /// Switched on and off by this signal; without one it is always there.
    pub on: String,
    /// Goes out by itself after so many seconds. 0 stays.
    pub seconds: f32,
    /// Points of health taken each second from what it meets.
    pub harm: f32,
}
impl Default for Bolt { fn default() -> Self { Self { to: String::new(), reach: 12.0, wide: 0.07, wild: 0.12, branches: 3, flicker: 18.0, color: Color::srgb(0.6, 0.75, 1.0), on: String::new(), seconds: 0.0, harm: 0.0 } } }
impl Bolt { pub fn beam() -> Self { Self { wild: 0.0, branches: 0, wide: 0.08, color: Color::srgb(1.0, 0.25, 0.2), ..default() } } }

#[derive(Component)]
struct Ribbon { drawn: Entity, mesh: Handle<Mesh>, list: Vec<(Vec3, Vec3, f32)>, on: bool, left: f32, look: (String, bool) }
#[derive(Component)]
struct RibbonOf(Entity);

fn stripe(b: &mut Builder, points: &[(Vec3, f32, Color)], eye: Vec3) {
    // Two rows of points, across the way it runs and the way it is seen.
    let n = points.len();
    if n < 2 { return; }
    let part = |i: usize| (points[(i + 1).min(n - 1)].0 - points[i.min(n - 2)].0).normalize_or_zero();
    let mut last = Vec3::ZERO;
    let rows: Vec<Vec<Vec3>> = (0..n).map(|i| {
        let mut side = (part(i) + part(i.max(1) - 1)).cross(eye - points[i].0).normalize_or(if last == Vec3::ZERO { Vec3::Y } else { last });
        // The same edge stays on the same side, also where it bends sharply.
        if side.dot(last) < 0.0 { side = -side; }
        last = side;
        let side = side * points[i].1 * 0.5;
        vec![points[i].0 - side, points[i].0 + side]
    }).collect();
    b.sheet(&rows, |r, c| Vec2::new(r as f32 / (n - 1) as f32, c as f32), |r, _| points[r].2, false);
}

type Eye<'w, 's> = Query<'w, 's, &'static GlobalTransform, With<EngineCamera>>;
fn ribbons(
    mut commands: Commands, mut trails: Query<(Entity, Option<&Trail>, Option<&Bolt>, &GlobalTransform, Option<&mut Ribbon>, Option<&RenderLayers>, (Option<&crate::timeline::Tint>, Option<&Power>, &InheritedVisibility)), Or<(With<Trail>, With<Bolt>)>>, old: Query<(Entity, &RibbonOf)>, eyes: (Eye, Query<(&SeenBy, &GlobalTransform)>, Query<&GlobalTransform, With<Camera>>),
    (mut meshes, mut materials, server, dot): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, Res<AssetServer>, Res<Dot>), names: Query<(&Name, &GlobalTransform), With<Placed>>, players: Query<&GlobalTransform, Or<(With<crate::player::Player>, With<crate::flat::walk::Hero>)>>,
    (time, real, mode): (Res<Time>, Res<Time<bevy::time::Real>>, Res<State<Mode>>), mut signals: MessageReader<Signal>, query: SpatialQuery, mut health: Query<&mut Health>,
) {
    for (e, of) in &old { if !trails.contains(of.0) { commands.entity(e).try_despawn(); } }
    let heard: Vec<String> = signals.read().map(|s| s.name.clone()).filter(|s| !s.is_empty()).collect();
    let edit = *mode.get() == Mode::Edit;
    let dt = if edit { real.delta_secs().min(0.1) } else { time.delta_secs() };
    let Some(main) = eyes.0.iter().next().map(|t| t.translation()) else { return };
    let clock = real.elapsed_secs();
    for (e, trail, bolt, place, ribbon, layers, (tint, power, shown)) in &mut trails {
        let look = trail.map_or((String::new(), true), |t| (t.picture.clone(), t.glowing));
        let Some(mut r) = ribbon.filter(|r| r.look == look) else {
            for (o, of) in &old { if of.0 == e { commands.entity(o).try_despawn(); } }
            let mesh = meshes.add(Builder::default().mesh());
            let picture = if bolt.is_some() { Some(dot.0.clone()) } else if look.0.is_empty() { None } else { Some(server.load(look.0.clone())) };
            // Only the bright line through the middle of the soft dot, so that beams have soft edges.
            let uv = if bolt.is_some() { bevy::math::Affine2::from_scale_angle_translation(Vec2::new(0.0, 1.0), 0.0, Vec2::new(0.5, 0.0)) } else { default() };
            let material = materials.add(StandardMaterial { base_color_texture: picture, uv_transform: uv, unlit: true, cull_mode: None, alpha_mode: if look.1 { AlphaMode::Add } else { AlphaMode::Blend }, ..default() });
            let drawn = commands.spawn((RibbonOf(e), Mesh3d(mesh.clone()), MeshMaterial3d(material), NotShadowCaster, NotShadowReceiver, NoFrustumCulling, layers.cloned().unwrap_or_default())).id();
            let on = bolt.is_none_or(|b| b.on.is_empty());
            commands.entity(e).try_insert(Ribbon { drawn, mesh, list: Vec::new(), on, left: bolt.map_or(0.0, |b| b.seconds), look });
            continue;
        };
        let eye = eyes.1.get(e).ok().and_then(|s| eyes.2.get(s.0.0).ok()).map_or(main, |t| t.translation());
        let name = trail.map(|t| &t.on).or(bolt.map(|b| &b.on)).unwrap();
        for _ in heard.iter().filter(|h| *h == name) { r.on = !r.on; r.left = bolt.map_or(0.0, |b| b.seconds); }
        if let Some(b) = bolt && b.seconds > 0.0 && r.on && !edit { r.left -= dt; if r.left <= 0.0 { r.on = false; } }
        let strong = power.map_or(1.0, |p| p.0);
        let mut b = Builder::default();
        if let Some(t) = trail {
            let (p, q) = (place.transform_point(t.from), place.transform_point(t.to));
            for l in &mut r.list { l.2 += dt; }
            r.list.retain(|l| l.2 < t.seconds.max(0.02));
            let speed = r.list.last().map_or(f32::MAX, |l| l.1.distance(q).max(l.0.distance(p)) / dt.max(1e-4));
            // Put somewhere else at once: nothing in between.
            if speed > 300.0 && speed < f32::MAX && dt > 0.0 { r.list.clear(); }
            if r.on && dt > 0.0 && shown.get() && (speed > t.faster || r.list.is_empty()) { r.list.push((p, q, 0.0)); }
            let (from, to) = (tint.map_or(t.color, |t| t.0).to_linear(), t.end_color.to_linear());
            let look = |age: f32| { let s = age / t.seconds.max(0.02); let mut c = from.mix(&to, s); c.alpha *= strong.min(1.0); (c, 1.0 - s) };
            if r.list.len() > 1 {
                if t.from == t.to { stripe(&mut b, &r.list.iter().map(|l| { let (c, s) = look(l.2); (l.0, t.wide * s.sqrt(), c.into()) }).collect::<Vec<_>>(), eye); }
                else { let rows: Vec<Vec<Vec3>> = r.list.iter().map(|l| vec![l.0, l.1]).collect(); let n = rows.len(); b.sheet(&rows, |r, c| Vec2::new(1.0 - r as f32 / (n - 1) as f32, c as f32), |k, _| look(r.list[k].2).0.into(), false); }
            }
        }
        if let Some(l) = bolt && (r.on || edit) && shown.get() {
            let from = place.translation();
            let target = if l.to.is_empty() { None } else if l.to == "player" { players.iter().next().map(|p| p.translation() + Vec3::Y) } else { names.iter().find(|n| n.0.as_str() == l.to).map(|n| n.1.translation()) };
            let way = target.map_or(*place.forward(), |t| (t - from).normalize_or(Vec3::NEG_Z));
            let mut far = target.map_or(l.reach, |t| t.distance(from)).min(l.reach.max(0.1));
            if target.is_none_or(|t| t.distance(from) <= l.reach) {
                // The nearest solid thing ends it, and is hurt.
                if !edit && (target.is_none() || l.harm > 0.0) && let Some(h) = Dir3::new(way).ok().and_then(|d| query.cast_ray(from, d, far + 0.5, true, &SpatialQueryFilter::from_excluded_entities([e]))) {
                    if target.is_none() { far = far.min(h.distance); }
                    if l.harm != 0.0 && let Ok(mut h) = health.get_mut(h.entity) { h.points -= l.harm * dt; }
                }
                let end = from + way * far;
                let seed = e.index_u32().wrapping_mul(977) ^ (clock * l.flicker.max(0.0)) as u32;
                let c = tint.map_or(l.color, |t| t.0).to_linear();
                let bright = LinearRgba { alpha: strong.min(1.0), ..c };
                // Everyone needs the same width near and far away, at least a little.
                let thin = |p: Vec3, w: f32| w.max(p.distance(eye) * 0.0015);
                let mut line = |a: Vec3, z: Vec3, wide: f32, wild: f32, seed: u32, steps: usize| -> Vec<Vec3> {
                    let long = a.distance(z);
                    let side = (z - a).any_orthogonal_vector().normalize_or(Vec3::X);
                    let other = (z - a).normalize_or(Vec3::Z).cross(side);
                    let mut p = vec![a, z];
                    // Again and again the middle of each piece jumps aside, half as far each time.
                    let (mut far, mut k) = (long * wild, 0);
                    while wild > 0.0 && p.len() < steps { let mut q = vec![p[0]]; for s in p.windows(2) { k += 1; q.push((s[0] + s[1]) * 0.5 + (side * (chance(seed, k, 1) - 0.5) + other * (chance(seed, k, 2) - 0.5)) * 2.0 * far); q.push(s[1]); } p = q; far *= 0.52; }
                    if p.len() == 2 { p = (0..=8).map(|i| a.lerp(z, i as f32 / 8.0)).collect(); }
                    for (w, light) in [(5.0, 0.35), (1.0, 1.0)] { let white = bright.mix(&LinearRgba::WHITE, if w == 1.0 { 0.7 } else { 0.0 }); stripe(&mut b, &p.iter().map(|q| (*q, thin(*q, wide * w), LinearRgba { alpha: bright.alpha * light, ..white }.into())).collect::<Vec<_>>(), eye); }
                    p
                };
                let main = line(from, end, l.wide, l.wild, seed, 32);
                if l.wild > 0.0 { for i in 0..l.branches.min(12) { let k = (chance(seed, i, 6) * (main.len() - 2) as f32) as usize + 1; let off = Vec3::new(chance(seed, i, 7) - 0.5, chance(seed, i, 8) - 0.5, chance(seed, i, 9) - 0.5) * far * 0.35; let z = main[k] + way * far * 0.18 + off; line(main[k], z, l.wide * 0.45, l.wild, seed ^ (i + 1) * 7919, 12); } }
            }
        }
        if let Some(mut m) = meshes.get_mut(&r.mesh) { *m = b.mesh(); }
    }
}
fn still(mut commands: Commands, all: Query<(Entity, &Ribbon)>) { for (e, r) in &all { commands.entity(r.drawn).try_despawn(); commands.entity(e).try_remove::<Ribbon>(); } }

pub(crate) struct EffectPlugin;
impl Plugin for EffectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Shapes>().register_type::<Part>().register_type::<Piece>().game_component::<Effect>().game_component::<Trail>().game_component::<Bolt>().game_component::<Mark>()
            .add_systems(Update, (start.run_if(in_state(Mode::Play)), run, fade, waves, lay, weather).chain().after(KitSystems::React))
            .add_systems(PostUpdate, ribbons.after(TransformSystems::Propagate))
            .add_systems(OnExit(Mode::Play), (reset, still)).add_systems(OnEnter(Mode::Play), still);
    }
}
