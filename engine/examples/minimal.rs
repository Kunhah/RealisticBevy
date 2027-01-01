//! A small scene made entirely in code: `cargo run --release -p stillwood --example minimal`.
//! Escape opens the settings, Space moves the sun.
use bevy::{
    asset::RenderAssetUsages,
    camera_controller::free_camera::{FreeCamera, FreeCameraPlugin},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::{f32::consts::TAU, sync::Arc};
use stillwood::{capture::{Action, Capture, Task}, material, prelude::*, textures::with_mips};

fn main() {
    let mut app = App::new();
    app.add_plugins((DefaultPlugins, EnginePlugin::default(), FreeCameraPlugin)).add_systems(Startup, setup).add_systems(Update, move_sun);
    // For automatic tests: one argument with a script, see `Action::parse`.
    if let Some(script) = std::env::args().nth(1) {
        let task = Task::Script(Action::parse(&script).expect("a script"));
        app.insert_resource(Capture { task, path: Arc::new(|_| Transform::IDENTITY), length: 1.0, scene_ready: true });
    }
    app.run();
}

fn height(x: f32, z: f32) -> f32 { 0.7 * (x * 0.13).sin() * (z * 0.11).cos() + 6.0 * ((Vec2::new(x, z).length() - 35.0) / 25.0).clamp(0.0, 1.0).powi(2) }

/// Light is baked again in the background; the old light stays until the new one is done.
fn move_sun(keys: Res<ButtonInput<KeyCode>>, mut sun: Single<&mut Sun>) {
    if keys.just_pressed(KeyCode::Space) { sun.direction = Quat::from_rotation_y(0.8) * sun.direction; }
}

/// The same sequence at every start.
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
    fn range(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.next() }
}

fn setup(
    mut commands: Commands,
    (mut meshes, mut images): (ResMut<Assets<Mesh>>, ResMut<Assets<Image>>),
    (mut plants, mut standard): (ResMut<Assets<PlantMaterial>>, ResMut<Assets<StandardMaterial>>),
) {
    commands.spawn((EngineCamera::default(), FreeCamera::default(), Transform::from_xyz(2.0, height(2.0, 13.0) + 1.7, 13.0).looking_at(Vec3::new(0.0, 2.2, 0.0), Vec3::Y)));
    commands.spawn(Sun { direction: Vec3::new(-0.6, 0.6, 0.35) });

    // Any Bevy material works next to the engine's own.
    let ground = Mesh::from(Plane3d::default().mesh().size(120.0, 120.0).subdivisions(120));
    commands.spawn((Mesh3d(meshes.add(bend(ground))), MeshMaterial3d(standard.add(StandardMaterial { base_color: Color::srgb(0.30, 0.33, 0.17), perceptual_roughness: 1.0, ..default() }))));
    for (x, z, s) in [(-2.5, 4.0, 1.2), (3.4, 5.5, 0.7), (5.0, 1.0, 1.7)] {
        commands.spawn((Mesh3d(meshes.add(Cuboid::from_length(s))), Transform::from_xyz(x, height(x, z) + s * 0.4, z).with_rotation(Quat::from_rotation_y(x)),
            MeshMaterial3d(standard.add(StandardMaterial { base_color: Color::srgb(0.75, 0.42, 0.28), perceptual_roughness: 0.6, ..default() }))));
    }

    let leaf = Maps { color: images.add(leaf_picture()), ..default() };
    let bark = plants.add(material::solid_from(StandardMaterial { base_color: Color::srgb(0.27, 0.20, 0.14), perceptual_roughness: 0.95, ..default() }));
    let crown = plants.add(material::leaves(&leaf, Color::WHITE, 0.3, Wind { sway: 0.12, flutter: 0.02, height: 6.0, speed: 2.5 }, false));
    let blades = plants.add(material::leaves(&leaf, Color::srgb(0.9, 1.0, 0.7), 0.35, Wind { sway: 0.05, flutter: 0.01, height: 0.4, speed: 4.0 }, false));

    let mut rng = Rng(7);
    // Two levels: many small leaves up close, fewer and larger ones far away.
    let tree = Model(vec![
        Part::new(meshes.add(Cylinder::new(0.14, 3.0).mesh().resolution(12).build().translated_by(Vec3::Y * 1.5)), bark, 0.0, FAR),
        Part::new(meshes.add(leaf_ball(&mut rng, 900, 0.34)), crown.clone(), 0.0, 18.0),
        Part::new(meshes.add(leaf_ball(&mut rng, 420, 0.46)), crown, 18.0, FAR),
    ]);
    let mut crowns = Vec::new();
    for _ in 0..500 {
        let (a, d) = (rng.next() * TAU, rng.range(6.0, 55.0));
        let (x, z, s) = (a.cos() * d, a.sin() * d, rng.range(0.8, 1.5));
        let base = Vec3::new(x, height(x, z), z);
        if crowns.len() == 90 || crowns.iter().any(|c: &Crown| c.base.distance(base) < 3.5) || (z > 0.0 && x.abs() < 5.0) { continue; }
        tree.spawn(&mut commands, Transform::from_translation(base).with_scale(Vec3::splat(s)).with_rotation(Quat::from_rotation_y(a * 5.0)));
        crowns.push(Crown { base: base + Vec3::Y * 2.0 * s, height: 3.6 * s, radius: 1.7 * s });
    }
    let tuft = Model(vec![Part::new(meshes.add(tuft(&mut rng)), blades, 0.0, 25.0).shadow(Shadow::None)]);
    for i in 0..5000 {
        let (a, d) = (rng.next() * TAU, rng.next().sqrt() * 28.0);
        let (x, z) = (a.cos() * d, a.sin() * d);
        // The foliage setting shows those below its value.
        tuft.spawn_with(&mut commands, Transform::from_xyz(x, height(x, z), z).with_rotation(Quat::from_rotation_y(a * 9.0)), Density(i as f32 / 5000.0 * 1.4));
    }

    commands.insert_resource(BakeScene {
        corner: Vec3::new(-60.0, -2.0, -60.0),
        size: Vec3::new(120.0, 20.0, 120.0),
        ground: Arc::new(height),
        crowns,
        ..default()
    });
}

fn bend(mut mesh: Mesh) -> Mesh {
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        for p in p { p[1] = height(p[0], p[2]); }
    }
    mesh.compute_smooth_normals();
    mesh
}

/// Quads at `places`: centre, normal for lighting, right and up edge.
fn quads(places: impl Iterator<Item = (Vec3, Vec3, Vec3, Vec3)>) -> Mesh {
    let (mut pos, mut nor, mut uv, mut idx) = (vec![], vec![], vec![], vec![]);
    for (i, (c, n, r, u)) in places.enumerate() {
        pos.extend([c - r - u, c + r - u, c + r + u, c - r + u].map(|p| p.to_array()));
        nor.extend([n.to_array(); 4]);
        uv.extend([[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        let i = i as u32 * 4;
        idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

fn leaf_ball(rng: &mut Rng, count: usize, size: f32) -> Mesh {
    quads((0..count).map(|_| {
        let dir = (Vec3::new(rng.next(), rng.next(), rng.next()) * 2.0 - 1.0).normalize_or(Vec3::Y);
        let turn = Quat::from_euler(EulerRot::YXZ, rng.next() * TAU, rng.next() * TAU, rng.next() * TAU);
        let place = Vec3::Y * 3.8 + dir * Vec3::new(1.7, 1.8, 1.7) * rng.next().powf(0.4);
        (place, dir, turn * Vec3::X * size * 0.5, turn * Vec3::Y * size * 0.5)
    }).collect::<Vec<_>>().into_iter())
}

fn tuft(rng: &mut Rng) -> Mesh {
    quads((0..7).map(|_| {
        let turn = Quat::from_rotation_y(rng.next() * TAU) * Quat::from_rotation_x(rng.range(-0.4, 0.4));
        let tall = rng.range(0.10, 0.22);
        (Vec3::new(rng.range(-0.15, 0.15), tall * 0.9, rng.range(-0.15, 0.15)), Vec3::Y, turn * Vec3::X * 0.05, turn * Vec3::Y * tall)
    }).collect::<Vec<_>>().into_iter())
}

/// A pointed leaf, transparent around it.
fn leaf_picture() -> Image {
    const N: u32 = 64;
    let data = (0..N * N).flat_map(|i| {
        let p = (Vec2::new((i % N) as f32, (i / N) as f32) + 0.5) / N as f32;
        let wide = 0.44 * (p.y * std::f32::consts::PI).sin().powf(0.8);
        let vein = if (p.x - 0.5).abs() < 0.02 { 1.25 } else { 1.0 };
        let inside = (p.x - 0.5).abs() < wide;
        [(62.0 * vein) as u8, (98.0 * vein) as u8, 34, if inside { 255 } else { 0 }]
    }).collect();
    let image = Image::new(Extent3d { width: N, height: N, depth_or_array_layers: 1 }, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD);
    with_mips(image, Kind::Leaves)
}
