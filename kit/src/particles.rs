//! Smoke, fire, sparks, dust and falling snow: soft pictures that always face the camera. Each `Emitter` is one mesh
//! and one draw. Keep them few and small on the screen, since every layer is shaded again.
use crate::{KitSystems, logic::Signal, timeline::Power};
use bevy::{
    asset::RenderAssetUsages, camera::visibility::{NoFrustumCulling, RenderLayers}, light::{NotShadowCaster, NotShadowReceiver}, mesh::{Indices, PrimitiveTopology}, prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use stillwood::{guest::Frame, prelude::*};

#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Component, Default)]
#[require(Transform, Visibility)]
pub struct Emitter {
    /// At this signal `burst` particles appear at once.
    pub on: String,
    pub burst: u32,
    /// Particles per second, always.
    pub rate: f32,
    /// Seconds.
    pub life: f32,
    /// They appear anywhere in a box of this size.
    pub area: Vec3,
    /// Metres per second, along the object's +Y.
    pub speed: f32,
    /// Degrees away from that direction. 180 is everywhere.
    pub spread: f32,
    /// Metres per second squared: -9.8 falls, above 0 rises.
    pub lift: f32,
    /// Share of the speed lost per second.
    pub drag: f32,
    /// Drawn this many times longer along the way they fly. 0 is round; rain has 8.
    pub stretch: f32,
    /// Metres across, at the start and at the end.
    pub size: Vec2,
    pub color: Color,
    pub end_color: Color,
    /// Adds light instead of covering what is behind: fire and sparks.
    pub glowing: bool,
    /// A picture from the asset folder. Without one it is a soft dot.
    pub picture: String,
    /// Not simulated beyond this many metres.
    pub visible: f32,
    /// Size and colour at more moments of a particle's life. With these, `size` and the two colours do not count.
    pub life_line: Vec<Stop>,
    /// Metres per second squared, to and fro: smoke that curls, leaves in the wind.
    pub swirl: f32,
    /// Bounces off the ground and walls and keeps this share of its speed. 0 goes through.
    pub bounce: f32,
    /// The area is a ball instead of a box.
    pub round: bool,
    /// The picture is a sheet with so many across and down, played once in the life of each particle.
    pub sheet: UVec2,
    /// How fast they turn, in degrees per second at most.
    pub spin: f32,
}
/// How a particle looks at one moment of its life.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
#[reflect(Default)]
pub struct Stop { /** From 0 to 1. */ pub at: f32, /** Metres. */ pub size: f32, pub color: Color }
impl Default for Stop { fn default() -> Self { Self { at: 0.0, size: 0.1, color: Color::WHITE } } }
impl Default for Emitter {
    fn default() -> Self {
        Self {
            on: String::new(), burst: 0, rate: 20.0, life: 2.0, area: Vec3::ZERO, speed: 1.0, spread: 20.0, lift: 0.0, drag: 0.5, stretch: 0.0, size: Vec2::new(0.1, 0.1),
            color: Color::WHITE, end_color: Color::srgba(1.0, 1.0, 1.0, 0.0), glowing: false, picture: String::new(), visible: 60.0,
            life_line: Vec::new(), swirl: 0.0, bounce: 0.0, round: false, sheet: UVec2::ONE, spin: 0.0,
        }
    }
}
impl Emitter {
    /// Size and colour at a share of the life.
    pub fn look(&self, t: f32) -> (f32, LinearRgba) {
        let l = &self.life_line;
        if l.is_empty() { return (self.size.x + (self.size.y - self.size.x) * t, self.color.to_linear().mix(&self.end_color.to_linear(), t)); }
        match l.iter().position(|s| s.at > t) {
            Some(0) => (l[0].size, l[0].color.to_linear()),
            None => { let s = l[l.len() - 1]; (s.size, s.color.to_linear()) }
            Some(i) => { let (a, b) = (l[i - 1], l[i]); let k = (t - a.at) / (b.at - a.at).max(1e-5); (a.size + (b.size - a.size) * k, a.color.to_linear().mix(&b.color.to_linear(), k)) }
        }
    }
    /// Fire that begins blue, burns yellow and ends as dark smoke.
    pub fn blaze() -> Self {
        let c = |at, size, r, g, b, a| Stop { at, size, color: Color::srgba(r, g, b, a) };
        Self { rate: 30.0, life: 1.5, area: Vec3::new(0.35, 0.0, 0.35), round: true, speed: 1.1, spread: 12.0, lift: 1.4, swirl: 1.5, spin: 90.0, life_line: vec![c(0.0, 0.2, 0.3, 0.5, 1.0, 0.5), c(0.15, 0.45, 1.0, 0.75, 0.25, 0.8), c(0.45, 0.4, 1.0, 0.3, 0.05, 0.6), c(0.7, 0.5, 0.12, 0.1, 0.1, 0.35), c(1.0, 0.9, 0.2, 0.2, 0.2, 0.0)], ..default() }
    }
    pub fn leaves() -> Self { Self { rate: 6.0, life: 7.0, area: Vec3::new(6.0, 0.5, 6.0), speed: -0.4, spread: 40.0, lift: -0.4, drag: 0.6, swirl: 2.5, bounce: 0.05, spin: 160.0, size: Vec2::splat(0.09), color: Color::srgb(0.8, 0.45, 0.12), end_color: Color::srgba(0.6, 0.35, 0.1, 0.0), ..default() } }
    pub fn embers() -> Self { Self { rate: 12.0, life: 3.0, area: Vec3::new(0.6, 0.1, 0.6), speed: 0.7, spread: 30.0, lift: 0.5, drag: 0.4, swirl: 2.0, size: Vec2::new(0.03, 0.01), color: Color::srgb(1.0, 0.6, 0.2), end_color: Color::srgba(1.0, 0.15, 0.02, 0.0), glowing: true, ..default() } }
    pub fn smoke() -> Self {
        Self { rate: 12.0, life: 4.0, area: Vec3::new(0.2, 0.0, 0.2), speed: 0.9, spread: 12.0, lift: 0.15, drag: 0.25, size: Vec2::new(0.3, 1.5), color: Color::srgba(0.5, 0.5, 0.5, 0.35), end_color: Color::srgba(0.6, 0.6, 0.6, 0.0), ..default() }
    }
    pub fn fire() -> Self {
        Self { rate: 45.0, life: 0.8, area: Vec3::new(0.3, 0.0, 0.3), speed: 0.9, spread: 10.0, lift: 1.2, size: Vec2::new(0.35, 0.08), color: Color::srgba(1.0, 0.45, 0.1, 0.7), end_color: Color::srgba(0.8, 0.1, 0.02, 0.0), glowing: true, ..default() }
    }
    pub fn steam() -> Self {
        Self { rate: 25.0, life: 1.6, area: Vec3::new(0.05, 0.0, 0.05), speed: 1.8, spread: 9.0, lift: 0.3, drag: 1.2, size: Vec2::new(0.08, 0.7), color: Color::srgba(0.95, 0.97, 1.0, 0.25), end_color: Color::srgba(1.0, 1.0, 1.0, 0.0), ..default() }
    }
    /// Place it above the ground; the box is as wide as the shower.
    pub fn rain() -> Self {
        Self { rate: 900.0, life: 0.9, area: Vec3::new(14.0, 0.5, 14.0), speed: -9.0, spread: 2.0, lift: -3.0, drag: 0.0, stretch: 14.0, size: Vec2::splat(0.018), color: Color::srgba(0.75, 0.82, 0.9, 0.35), end_color: Color::srgba(0.75, 0.82, 0.9, 0.3), ..default() }
    }
    pub fn snow() -> Self {
        Self { rate: 220.0, life: 7.0, area: Vec3::new(14.0, 0.5, 14.0), speed: -0.9, spread: 25.0, lift: 0.0, drag: 0.0, size: Vec2::splat(0.045), color: Color::srgba(1.0, 1.0, 1.0, 0.9), end_color: Color::srgba(1.0, 1.0, 1.0, 0.6), ..default() }
    }
    pub fn dust() -> Self {
        Self { rate: 14.0, life: 7.0, area: Vec3::new(4.0, 2.5, 4.0), speed: 0.06, spread: 180.0, drag: 0.0, size: Vec2::splat(0.02), color: Color::srgba(1.0, 0.95, 0.8, 0.5), end_color: Color::srgba(1.0, 0.95, 0.8, 0.0), ..default() }
    }
    pub fn fireflies() -> Self {
        Self { rate: 6.0, life: 5.0, area: Vec3::new(5.0, 1.5, 5.0), speed: 0.35, spread: 180.0, lift: 0.02, drag: 0.1, size: Vec2::new(0.07, 0.04), color: Color::srgb(0.75, 1.0, 0.25), end_color: Color::srgba(0.4, 0.9, 0.1, 0.0), glowing: true, ..default() }
    }
    pub fn magic() -> Self {
        Self { rate: 70.0, life: 1.4, area: Vec3::new(0.9, 0.05, 0.9), speed: 0.9, spread: 6.0, lift: 0.5, stretch: 3.0, size: Vec2::new(0.05, 0.015), color: Color::srgb(0.35, 0.6, 1.0), end_color: Color::srgba(0.8, 0.25, 1.0, 0.0), glowing: true, ..default() }
    }
    pub fn fountain() -> Self {
        Self { rate: 260.0, life: 1.3, area: Vec3::new(0.05, 0.0, 0.05), speed: 5.5, spread: 9.0, lift: -9.8, drag: 0.1, stretch: 3.0, size: Vec2::new(0.035, 0.07), color: Color::srgba(0.8, 0.9, 1.0, 0.5), end_color: Color::srgba(0.85, 0.93, 1.0, 0.1), ..default() }
    }
    /// Appear at the signal `on`.
    pub fn sparks(on: &str) -> Self {
        Self { on: on.into(), burst: 40, rate: 0.0, life: 0.7, speed: 5.0, spread: 70.0, lift: -9.8, size: Vec2::new(0.04, 0.02), color: Color::srgb(1.0, 0.8, 0.4), end_color: Color::srgba(1.0, 0.3, 0.05, 0.0), glowing: true, ..default() }
    }
}

/// Seen by this camera instead of the player's, as in the previews of the editor. The particles are on the same
/// `RenderLayers` as their emitter.
#[derive(Component, Clone, Copy)]
pub struct SeenBy(pub Entity);

/// More would be slow, and unnoticed.
const MOST: usize = 3000;

#[derive(Clone, Copy)]
pub(crate) struct Particle { pub at: Vec3, pub speed: Vec3, age: f32, life: f32, turn: f32, spin: f32, size: f32 }

/// The particles of one emitter, and the entity that draws them.
#[derive(Component)]
pub(crate) struct Cloud { pub list: Vec<Particle>, now: bool, owed: f32, seed: u32, drawn: Entity, mesh: Handle<Mesh> }
/// Draws the cloud of this emitter.
#[derive(Component)]
struct CloudOf(Entity);

/// Lets its burst go at once instead of waiting for a signal.
#[derive(Component)]
pub struct Now;

#[derive(Resource)]
pub(crate) struct Dot(pub Handle<Image>);
impl FromWorld for Dot {
    fn from_world(world: &mut World) -> Self {
        const N: u32 = 64;
        let data = (0..N * N).flat_map(|i| {
            let p = (Vec2::new((i % N) as f32, (i / N) as f32) + 0.5) / N as f32 * 2.0 - 1.0;
            let a = (1.0 - p.length()).clamp(0.0, 1.0);
            [255, 255, 255, (a * a * (3.0 - 2.0 * a) * 255.0) as u8]
        }).collect();
        let image = Image::new(Extent3d { width: N, height: N, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
        Self(world.resource_mut::<Assets<Image>>().add(image))
    }
}

/// One quad without a size, since Bevy warns about meshes with nothing in them.
fn empty() -> Mesh { fill(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()), vec![[0.0; 3]; 4], vec![[0.0; 2]; 4], vec![[0.0; 4]; 4]) }
fn fill(mut mesh: Mesh, pos: Vec<[f32; 3]>, uv: Vec<[f32; 2]>, color: Vec<[f32; 4]>) -> Mesh {
    let n = pos.len() as u32;
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n as usize]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, pos);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, color);
    mesh.insert_indices(Indices::U32((0..n / 4).flat_map(|i| [0, 1, 2, 0, 2, 3].map(|k| i * 4 + k)).collect()));
    mesh
}

fn prepare(
    mut commands: Commands, emitters: Query<(Entity, &Emitter, Option<&Cloud>, Option<&RenderLayers>, Has<Now>), Changed<Emitter>>, clouds: Query<(Entity, &CloudOf)>, all: Query<(), With<Emitter>>,
    (server, dot): (Res<AssetServer>, Res<Dot>), (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    for (e, of) in &clouds { if !all.contains(of.0) { commands.entity(e).despawn(); if let Ok(mut o) = commands.get_entity(of.0) { o.try_remove::<Cloud>(); } } }
    for (e, emitter, cloud, layers, now) in &emitters {
        let material = MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(if emitter.picture.is_empty() { dot.0.clone() } else { server.load(emitter.picture.clone()) }),
            unlit: true, cull_mode: None, alpha_mode: if emitter.glowing { AlphaMode::Add } else { AlphaMode::Blend }, ..default()
        }));
        if let Some(c) = cloud { commands.entity(c.drawn).try_insert(material); continue; }
        let mesh = meshes.add(empty());
        // Not a child: particles stay behind when the emitter moves.
        let drawn = commands.spawn((CloudOf(e), Mesh3d(mesh.clone()), material, NotShadowCaster, NotShadowReceiver, NoFrustumCulling, Visibility::Hidden, layers.cloned().unwrap_or_default())).id();
        commands.entity(e).try_insert(Cloud { list: Vec::new(), now, owed: 0.0, seed: e.index_u32().wrapping_mul(0x9E37_79B9) | 1, drawn, mesh });
    }
}

fn random(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as f32 / (1 << 24) as f32
}

fn simulate(
    (time, real, mode, frame): (Res<Time>, Res<Time<bevy::time::Real>>, Res<State<Mode>>, Res<Frame>), mut signals: MessageReader<Signal>, camera: Query<&GlobalTransform, With<EngineCamera>>, eyes: Query<&GlobalTransform, With<Camera>>, mut meshes: ResMut<Assets<Mesh>>,
    mut emitters: Query<(&Emitter, &GlobalTransform, &InheritedVisibility, &mut Cloud, Option<&SeenBy>, Option<&Power>)>, mut drawn: Query<&mut Visibility, With<CloudOf>>,
) {
    let heard: Vec<String> = signals.read().map(|s| s.name.clone()).filter(|s| !s.is_empty()).collect();
    let Some(main) = camera.iter().next() else { return };
    // Also seen while editing, when the game's clock may stand.
    let dt = if *mode.get() == Mode::Edit { real.delta_secs() } else { time.delta_secs() }.min(0.1);
    let (unit, rise) = (frame.unit(), *frame.up());
    for (m, place, seen, mut cloud, by, power) in &mut emitters {
        let eye = by.and_then(|b| eyes.get(b.0).ok()).unwrap_or(main);
        let cloud = &mut *cloud;
        let near = place.translation().distance(eye.translation()) < m.visible * unit;
        let bursts = heard.iter().filter(|h| **h == m.on).count() as u32 * m.burst + if std::mem::take(&mut cloud.now) { m.burst } else { 0 };
        cloud.owed = if near && seen.get() { cloud.owed + m.rate.max(0.0) * power.map_or(1.0, |p| p.0) * dt } else { 0.0 };
        let new = (cloud.owed as usize + if near { bursts as usize } else { 0 }).min(MOST.saturating_sub(cloud.list.len()));
        cloud.owed = cloud.owed.fract();
        let turned = place.rotation();
        for _ in 0..new {
            let mut r = || random(&mut cloud.seed);
            // Even over the cap of a sphere.
            let (up, around) = (1.0 - r() * (1.0 - m.spread.clamp(0.0, 180.0).to_radians().cos()), r() * std::f32::consts::TAU);
            let flat = (1.0 - up * up).max(0.0).sqrt();
            let way = turned * Vec3::new(around.cos() * flat, up, around.sin() * flat);
            let mut within = Vec3::new(r(), r(), r()) - 0.5;
            // Drawn in toward the ball that fits into the box.
            if m.round { let far = within.abs().max_element(); within = within.normalize_or_zero() * far; }
            let at = place.transform_point(within * m.area);
            let particle = Particle { at, speed: way * m.speed * unit * (0.7 + 0.6 * r()), age: r() * dt, life: m.life.max(0.02) * (0.7 + 0.6 * r()), turn: r() * std::f32::consts::TAU, spin: (r() * 2.0 - 1.0) * m.spin.to_radians(), size: 0.8 + 0.4 * r() };
            cloud.list.push(particle);
        }
        for p in &mut cloud.list {
            p.age += dt;
            p.speed = p.speed * (-m.drag.max(0.0) * dt).exp() + rise * m.lift * unit * dt;
            if m.swirl != 0.0 {
                let (q, t) = (p.at / unit * 1.3, p.age * 0.7 + p.life * 5.0);
                p.speed += Vec3::new((q.y + t).sin() + (q.z * 1.7 - t).cos(), (q.z + t * 1.3).sin() * 0.5, (q.x * 1.2 + t).cos() + (q.y * 1.9 + t).sin()) * m.swirl * unit * dt;
            }
            p.turn += p.spin * dt;
            p.at += p.speed * dt;
        }
        cloud.list.retain(|p| p.age < p.life);
        let Ok(mut shown) = drawn.get_mut(cloud.drawn) else { continue };
        let visible = near && !cloud.list.is_empty();
        shown.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
        if !visible { continue; }

        let (right, up, ahead) = (*eye.right(), *eye.up(), *eye.forward());
        // Those behind first. Added light needs no order.
        if !m.glowing { cloud.list.sort_by(|a, b| b.at.dot(ahead).total_cmp(&a.at.dot(ahead))); }
        let count = cloud.list.len() * 4;
        let (mut pos, mut uv, mut color) = (Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count));
        for p in &cloud.list {
            let t = p.age / p.life;
            let (size, mix) = m.look(t);
            let size = size * p.size * 0.5 * unit;
            let (x, y) = if m.stretch > 0.0 {
                // Along the way it flies, as seen from here.
                let way = (p.speed - ahead * p.speed.dot(ahead)).normalize_or(up);
                (way.cross(ahead) * size, way * size * (1.0 + m.stretch))
            } else {
                let (s, c) = p.turn.sin_cos();
                ((right * c + up * s) * size, (up * c - right * s) * size)
            };
            let pictures = m.sheet.max(UVec2::ONE);
            let frame = crate::flat::frame_uv(pictures.x, pictures.y, ((t * pictures.element_product() as f32) as u32).min(pictures.element_product() - 1));
            // Fade in over the first tenth, so that nothing pops up.
            let a = mix.alpha * (t * 10.0).min(1.0);
            for (px, py) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                pos.push((p.at + x * px + y * py).to_array());
                uv.push((frame.min + frame.size() * Vec2::new(px * 0.5 + 0.5, 0.5 - py * 0.5)).to_array());
                color.push([mix.red, mix.green, mix.blue, a]);
            }
        }
        if let Some(mut mesh) = meshes.get_mut(&cloud.mesh) { let old = std::mem::replace(&mut *mesh, Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())); *mesh = fill(old, pos, uv, color); }
    }
}

/// Particles that bounce look ahead to what they will hit. Each only every second time, as this is the costly part.
fn bounce(query: avian3d::prelude::SpatialQuery, mut all: Query<(&Emitter, &mut Cloud)>, time: Res<Time>, mut turn: Local<usize>) {
    let dt = time.delta_secs();
    if dt <= 0.0 { return; }
    *turn += 1;
    for (m, mut cloud) in &mut all {
        if m.bounce <= 0.0 { continue; }
        for p in cloud.list.iter_mut().skip(*turn % 2).step_by(2).take(400) {
            let Ok((way, far)) = Dir3::new_and_length(p.speed) else { continue };
            if far < 0.05 { continue; }
            if let Some(hit) = query.cast_ray(p.at, way, far * dt * 2.5 + 0.02, true, &default()) {
                let into = p.speed.dot(hit.normal);
                if into < 0.0 { p.speed -= hit.normal * into * (1.0 + m.bounce.min(1.0)); let along = p.speed - hit.normal * p.speed.dot(hit.normal); p.speed -= along * 0.25; if into > -0.6 { p.speed *= 0.5; p.spin *= 0.5; } }
            }
        }
    }
}
pub(crate) struct BouncePlugin;
impl Plugin for BouncePlugin { fn build(&self, app: &mut App) { app.add_systems(Update, bounce.after(KitSystems::React).before(simulate).run_if(in_state(Mode::Play))); } }

pub(crate) struct ParticlePlugin;
impl Plugin for ParticlePlugin {
    fn build(&self, app: &mut App) { app.register_type::<Stop>().init_resource::<Frame>().game_component::<Emitter>().init_resource::<Dot>().add_systems(Update, (prepare, simulate).chain().after(KitSystems::React)); }
}
