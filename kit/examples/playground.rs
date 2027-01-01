//! Everything in the kit, in one place built from blocks: `cargo run --release -p stillwood_kit --example playground`.
//! WASD, Space, Shift and C to move, E to use and carry, left mouse button to throw, V for the third person, F7 and F9
//! to save and load, Escape for the settings. A gamepad works as well.
use bevy::{asset::io::{AssetSourceBuilder, memory::{Dir, MemoryAssetReader}}, prelude::*};
use std::{f32::consts::TAU, path::Path, sync::Arc};
use stillwood::{capture::{Action, Capture, Task}, prelude::*};
use stillwood_kit::{logic::Who, prelude::*};

fn main() {
    let files = Dir::default();
    make_sounds(&files);
    let mut app = App::new();
    // Sounds made below, as if they were files. A game of yours has them in its asset folder.
    app.register_asset_source("made", AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: files.clone() })));
    // Evening light, so that lamps matter.
    let settings = Settings { exposure: 9.8, sun: 0.05, haze: 0.3, field_of_view: 60.0, ..default() };
    app.add_plugins((
        DefaultPlugins.set(AssetPlugin { file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/../assets").into(), ..default() }),
        EnginePlugin { settings, ..default() }, KitPlugin { saves: Some(std::env::temp_dir().join("stillwood_playground")), ..default() },
    )).add_systems(Startup, build).add_systems(Update, give_looks);
    // For automatic tests: one argument with a script, see `Action::parse`.
    if let Some(script) = std::env::args().nth(1) {
        let task = Task::Script(Action::parse(&script).expect("a script"));
        app.insert_resource(Capture { task, path: Arc::new(|_| Transform::IDENTITY), length: 1.0, scene_ready: true });
    }
    app.run();
}

const STONE: Color = Color::srgb(0.46, 0.45, 0.43);
const WOOD: Color = Color::srgb(0.46, 0.3, 0.18);

fn height(x: f32, z: f32) -> f32 { 4.0 * ((Vec2::new(x, z).length() - 26.0) / 14.0).clamp(0.0, 1.0).powi(2) }

fn build(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.spawn((EngineCamera::default(), Transform::default()));
    commands.spawn(Sun { direction: Vec3::new(-0.7, 0.32, 0.45) });
    commands.insert_resource(BakeScene { ground: Arc::new(height), ..default() });
    let mut ground = Mesh::from(Plane3d::default().mesh().size(120.0, 120.0).subdivisions(100));
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = ground.attribute_mut(Mesh::ATTRIBUTE_POSITION) { for p in p { p[1] = height(p[0], p[2]); } }
    ground.compute_smooth_normals();
    commands.spawn((Mesh3d(meshes.add(ground)), MeshMaterial3d(materials.add(StandardMaterial { base_color: Color::srgb(0.24, 0.27, 0.17), perceptual_roughness: 1.0, ..default() }))));

    let steps = ["made://step1.wav", "made://step2.wav", "made://step3.wav"].map(String::from).to_vec();
    // `Placed` makes an object part of the level, and so of saved games.
    let mut put = |name: &str, x: f32, y: f32, z: f32| -> Entity { commands.spawn((Placed::default(), Name::new(name.to_string()), Transform::from_xyz(x, y, z))).id() };
    let wall = |size: Vec3, color: Color| (Block { size, color, ..default() }, Body::default());

    let start = put("Start", 0.0, 0.0, 11.0);
    let say = put("Welcome", 0.0, 1.0, 10.0);
    // A room with a door that a button opens.
    let [back, left, right, front_l, front_r, roof] = [("Back wall", 0.0, 1.5, -6.0), ("Left wall", -4.0, 1.5, -2.5), ("Right wall", 4.0, 1.5, -2.5), ("Front left", -2.4, 1.5, 1.0), ("Front right", 2.4, 1.5, 1.0), ("Roof", 0.0, 3.1, -2.5)].map(|(n, x, y, z)| put(n, x, y, z));
    let (door, button, room_lamp, fire, smoke) = (put("Door", 0.0, 1.5, 1.0), put("Button", 1.4, 1.35, 1.2), put("Room lamp", 0.0, 2.6, -2.5), put("Fire", -2.5, 0.15, -4.5), put("Smoke", -2.5, 0.8, -4.5));
    let hearth = put("Hearth", -2.5, 0.06, -4.5);
    // A lift to a terrace, with stairs on its far side.
    let (terrace, lift, lift_lamp) = (put("Terrace", 10.0, 1.4, -4.0), put("Lift", 10.0, 0.1, -0.4), put("Lift lamp", 10.9, 0.5, 0.5));
    let stairs: Vec<Entity> = (0..8).map(|i| put("Step", 13.2 + i as f32 * 0.4, 1.225 - i as f32 * 0.175, -4.0)).collect();
    // A plate that wants a crate, which lights the beacon.
    let (plate, plate_zone, beacon, beacon_lamp, sparks, spoken) = (put("Plate", -8.0, 0.03, 4.0), put("Plate zone", -8.0, 0.4, 4.0), put("Beacon", -8.0, 1.5, 0.0), put("Beacon lamp", -8.0, 3.6, 0.0), put("Sparks", -8.0, 3.1, 0.0), put("Praise", -8.0, 1.0, 2.0));
    let crates: Vec<Entity> = (0..6).map(|i| put("Crate", -6.0 + (i % 3) as f32 * 0.62 + (i / 3) as f32 * 0.3, 0.3 + (i / 3) as f32 * 0.6, 7.0)).collect();
    let balls: Vec<Entity> = (0..3).map(|i| put("Ball", 4.0 + i as f32 * 0.7, 0.4, 6.0)).collect();
    let ramp = put("Ramp", 6.0, 0.5, 8.0);
    let (guard, a, b) = (put("Guard", 3.0, 0.0, 4.0), put("Post A", 7.0, 0.0, 3.0), put("Post B", -4.0, 0.0, 3.0));
    let hot = put("Hot coals", 14.0, 0.02, 6.0);

    commands.entity(start).insert((PlayerStart { view: View::First, ..default() }, Footsteps { files: steps.clone(), ..default() }));
    commands.entity(say).insert((Zone { enter: "hello".into(), once: true, size: Vec3::new(6.0, 3.0, 6.0), ..default() }, Say { on: "hello".into(), text: "The button beside the door opens it. The plate on the left wants a crate.".into(), seconds: 8.0 }));
    for (e, size) in [(back, Vec3::new(8.2, 3.0, 0.2)), (left, Vec3::new(0.2, 3.0, 7.0)), (right, Vec3::new(0.2, 3.0, 7.0)), (front_l, Vec3::new(3.4, 3.0, 0.2)), (front_r, Vec3::new(3.4, 3.0, 0.2)), (roof, Vec3::new(8.6, 0.2, 7.4))] { commands.entity(e).insert(wall(size, STONE)); }
    commands.entity(door).insert((Block { size: Vec3::new(1.4, 3.0, 0.1), color: WOOD, ..default() }, Body::driven(), Mover { on: "door".into(), turn: Vec3::Y * 100.0, hinge: Vec3::X * -0.7, seconds: 1.2, ..default() }, Sound { file: "made://creak.wav".into(), on: "door".into(), ..default() }));
    commands.entity(button).insert((Block { size: Vec3::new(0.16, 0.16, 0.1), color: Color::srgb(0.8, 0.2, 0.12), glow: 0.4, ..default() }, Body::default(), Usable { prompt: "Open or close the door".into(), signal: "door".into(), ..default() }));
    commands.entity(room_lamp).insert(Lamp { lumens: 9000.0, range: 9.0, shadows: true, ..default() });
    commands.entity(hearth).insert(wall(Vec3::new(1.0, 0.12, 1.0), Color::srgb(0.1, 0.09, 0.09)));
    commands.entity(fire).insert((Emitter::fire(), Lamp { color: Color::srgb(1.0, 0.5, 0.2), lumens: 9000.0, range: 6.0, flicker: 0.4, ..default() }, Sound { file: "made://fire.wav".into(), looped: true, range: 9.0, volume: 0.7, ..default() }));
    commands.entity(smoke).insert(Emitter { rate: 6.0, life: 2.5, ..Emitter::smoke() });
    commands.entity(terrace).insert(wall(Vec3::new(6.0, 0.2, 5.0), STONE));
    commands.entity(lift).insert((Block { size: Vec3::new(2.0, 0.2, 2.0), color: Color::srgb(0.32, 0.38, 0.45), metal: 0.8, roughness: 0.4, ..default() }, Body::driven(), Mover { offset: Vec3::Y * 1.3, seconds: 2.5, wait: 2.0, way: Way::Loop, ..default() }));
    commands.entity(lift_lamp).insert((Block { shape: Shape::Ball, size: Vec3::splat(0.16), color: Color::srgb(0.5, 0.75, 1.0), glow: 2.0, ..default() }, Lamp { color: Color::srgb(0.5, 0.75, 1.0), lumens: 3000.0, range: 6.0, ..default() }, Attach { to: "Lift".into() }));
    for (i, e) in stairs.into_iter().enumerate() { commands.entity(e).insert(wall(Vec3::new(0.4, 0.175, 3.0), if i % 2 == 0 { STONE } else { Color::srgb(0.4, 0.39, 0.37) })); }
    commands.entity(plate).insert((Block { size: Vec3::new(1.4, 0.06, 1.4), color: Color::srgb(0.7, 0.55, 0.2), metal: 1.0, roughness: 0.35, ..default() }, Body::default()));
    commands.entity(plate_zone).insert(Zone { size: Vec3::new(1.4, 0.8, 1.4), who: Who::Things, enter: "beacon".into(), leave: "beacon".into(), ..default() });
    commands.entity(beacon).insert((Block { shape: Shape::Cylinder, size: Vec3::new(0.5, 3.0, 0.5), color: STONE, ..default() }, Body::default()));
    commands.entity(beacon_lamp).insert((Lamp { on: "beacon".into(), lit: false, color: Color::srgb(0.45, 1.0, 0.7), lumens: 60_000.0, range: 18.0, ..default() }, Block { shape: Shape::Ball, size: Vec3::splat(0.6), color: Color::srgb(0.45, 1.0, 0.7), glow: 3.0, ..default() }, Appear { on: "beacon".into(), shown: false }));
    commands.entity(sparks).insert((Emitter::sparks("beacon"), Sound { file: "made://chime.wav".into(), on: "beacon".into(), range: 40.0, ..default() }));
    commands.entity(spoken).insert(Say { on: "beacon".into(), text: "Something happened.".into(), seconds: 3.0 });
    for e in crates { commands.entity(e).insert((Block { size: Vec3::splat(0.6), color: WOOD, ..default() }, Body { density: 90.0, ..Body::loose() })); }
    for (i, e) in balls.into_iter().enumerate() { commands.entity(e).insert((Block { shape: Shape::Ball, size: Vec3::splat(0.45), color: Color::hsl(i as f32 * 120.0, 0.65, 0.5), roughness: 0.35, ..default() }, Body { bounce: 0.75, density: 80.0, ..Body::loose() })); }
    commands.entity(ramp).insert((Block { shape: Shape::Ramp, size: Vec3::new(2.0, 1.0, 3.5), color: WOOD, ..default() }, Body::default()));
    commands.entity(guard).insert((Walker { height: 1.75, ..default() }, Npc { patrol: vec!["Post A".into(), "Post B".into()], follow: true, sight: 5.0, near: 1.6, ..default() }, Footsteps { files: steps, volume: 0.25, ..default() }));
    for e in [a, b] { commands.entity(e).insert((Block { shape: Shape::Cylinder, size: Vec3::new(0.7, 0.02, 0.7), color: Color::srgb(0.25, 0.4, 0.6), ..default() },)); }
    commands.entity(hot).insert((Block { size: Vec3::new(3.0, 0.04, 3.0), color: Color::srgb(0.9, 0.2, 0.05), glow: 0.5, ..default() }, Harm::default(), Zone { size: Vec3::new(3.0, 1.0, 3.0), ..default() }));
}

/// A simple figure for everyone who walks. With a model of your own, set `PlayerStart::model` or `Placed::model` instead.
fn give_looks(mut commands: Commands, new: Query<(Entity, &Walker, Has<Player>), Added<Walker>>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    for (e, walker, player) in &new {
        let body = materials.add(StandardMaterial { base_color: if player { Color::srgb(0.75, 0.4, 0.2) } else { Color::srgb(0.2, 0.4, 0.62) }, perceptual_roughness: 0.8, ..default() });
        commands.entity(e).with_children(|e| {
            e.spawn((Mesh3d(meshes.add(Capsule3d::new(0.24, walker.height - 0.85))), MeshMaterial3d(body.clone()), Transform::from_xyz(0.0, (walker.height - 0.37) * 0.5, 0.0)));
            e.spawn((Mesh3d(meshes.add(Sphere::new(0.17))), MeshMaterial3d(materials.add(Color::srgb(0.8, 0.6, 0.48))), Transform::from_xyz(0.0, walker.height - 0.17, 0.0)));
            // A nose, to see where they look.
            e.spawn((Mesh3d(meshes.add(Sphere::new(0.04))), MeshMaterial3d(body), Transform::from_xyz(0.0, walker.height - 0.17, 0.17)));
        });
    }
}

// ---------------------------------------------------------------- sounds made from nothing

fn make_sounds(files: &Dir) {
    const RATE: u32 = 44100;
    let save = |name: &str, seconds: f32, wave: &mut dyn FnMut(f32) -> f32| {
        let samples: Vec<i16> = (0..(seconds * RATE as f32) as u32).map(|i| (wave(i as f32 / RATE as f32).clamp(-1.0, 1.0) * 32000.0) as i16).collect();
        let size = samples.len() as u32 * 2;
        let mut out = Vec::new();
        out.extend(b"RIFF"); out.extend((36 + size).to_le_bytes()); out.extend(b"WAVEfmt "); out.extend(16u32.to_le_bytes());
        out.extend(1u16.to_le_bytes()); out.extend(1u16.to_le_bytes()); out.extend(RATE.to_le_bytes()); out.extend((RATE * 2).to_le_bytes()); out.extend(2u16.to_le_bytes()); out.extend(16u16.to_le_bytes());
        out.extend(b"data"); out.extend(size.to_le_bytes());
        for s in samples { out.extend(s.to_le_bytes()); }
        files.insert_asset(Path::new(name), out);
    };
    let mut seed = 1u32;
    let mut noise = move || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; (seed >> 8) as f32 / (1 << 23) as f32 - 1.0 };
    for (i, pitch) in [70.0f32, 82.0, 63.0].into_iter().enumerate() {
        let mut low = 0.0;
        save(&format!("step{}.wav", i + 1), 0.16, &mut |t| { low += (noise() - low) * 0.12; ((t * pitch * TAU).sin() * 0.5 + low * 1.6) * (-t * 32.0).exp() * (t * 300.0).min(1.0) });
    }
    let mut low = 0.0;
    save("creak.wav", 1.1, &mut |t| { low += (noise() - low) * 0.2; let f = 180.0 + 60.0 * (t * 5.0).sin(); (((t * f).fract() - 0.5) * 0.25 + low * 0.2) * (t * TAU * 11.0).sin().abs() * (1.1 - t).min(0.3) * 2.0 });
    save("chime.wav", 2.0, &mut |t| [523.25f32, 659.25, 783.99, 1046.5].iter().enumerate().map(|(i, f)| { let t = t - i as f32 * 0.12; if t < 0.0 { 0.0 } else { (t * f * TAU).sin() * (-t * 3.0).exp() * 0.22 } }).sum());
    let mut low = 0.0;
    let mut crack = 0.0f32;
    save("fire.wav", 4.0, &mut |t| { low += (noise() - low) * 0.05; if noise() > 0.9996 { crack = 0.6; } crack *= 0.995; (low * 1.1 + noise() * crack * 0.5) * (t * 10.0).min(1.0) * ((4.0 - t) * 10.0).min(1.0) });
}
