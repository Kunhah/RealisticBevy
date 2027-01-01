//! A photoscanned forest clearing: a showcase and GPU benchmark for the Stillwood engine.
mod forest;
mod game;
mod options;

use bevy::{
    camera_controller::free_camera::{FreeCamera, FreeCameraPlugin},
    prelude::*,
    window::{PresentMode, WindowResolution},
};
use options::Options;
use std::{path::PathBuf, sync::Arc};
use stillwood::{capture::{Capture, Task}, prelude::*, settings::SettingsFile};
use stillwood_kit::{input::Bindings, prelude::*};

#[derive(States, Default, Debug, Clone, PartialEq, Eq, Hash)]
pub enum Stage {
    #[default]
    Loading,
    Running,
}

fn main() {
    let options = Options::from_args();
    // The same variable Bevy reads, for running with another copy of the assets.
    let root = std::env::var_os("BEVY_ASSET_ROOT").map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")), PathBuf::from);
    // Measurements must not depend on what was last chosen in the menu.
    let settings_file = options.file.clone().or(options.task.is_none().then(|| root.join("settings.txt")));
    let mut settings = Settings { show_fps: !matches!(options.task, Some(Task::Shot { .. } | Task::Motion(_))), ..default() };

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Realistic Bevy".into(),
                resolution: WindowResolution::new(options.size.0, options.size.1).with_scale_factor_override(1.0),
                present_mode: PresentMode::AutoNoVsync,
                // Tiling window managers leave fixed-size windows alone, keeping benchmark resolution exact.
                resizable: options.task.is_none(),
                ..default()
            }),
            ..default()
        }).set(AssetPlugin {
            // Absolute, so running the binary directly works as well as `cargo run`.
            file_path: root.join("assets").to_string_lossy().into(),
            ..default()
        }));
    // Logging has started by now, so mistakes in the file are reported.
    if let Some(file) = &settings_file { settings = SettingsFile(file.clone()).load(settings); }
    options.apply(&mut settings);
    let mut bindings = Bindings::default();
    bindings.read("fly = KeyV\nview = KeyT, PadSelect").expect("known keys");
    if options.style == Style::Anime { app.insert_resource(forest::anime_air()); }
    app.add_plugins((EnginePlugin { settings, style: options.style, cache: Some(root.join("assets/baked")), assets: Some(root.join("assets")), level: Some(options.level.clone().unwrap_or_else(|| root.join("assets/levels/forest.ron"))), hot_reload: cfg!(feature = "editor"), ..default() },
        KitPlugin {
            bindings,
            // Measurements use the usual keys.
            controls_file: options.task.is_none().then(|| root.join("controls.txt")),
            saves: Some(root.join("saves")),
            levels: root.join("assets/levels"),
            ..default()
        },
        FreeCameraPlugin, forest::ForestPlugin, game::GamePlugin))
        .init_state::<Stage>()
        .add_systems(Startup, spawn_view)
        .add_systems(OnEnter(Stage::Running), start)
        .add_systems(Update, (hint, controls));
    // Measurements show the game itself.
    #[cfg(feature = "editor")]
    if options.task.is_none() || matches!(options.task, Some(Task::Script(_))) { app.add_plugins(stillwood_editor::EditorPlugin); }
    if let Some(file) = settings_file { app.insert_resource(SettingsFile(file)); }
    if let Some(task) = options.task.clone() {
        app.insert_resource(Capture { task, path: Arc::new(flythrough), length: PATH_LENGTH, scene_ready: false });
    }
    app.insert_resource(options).run();
}

fn start(capture: Option<ResMut<Capture>>) {
    if let Some(mut c) = capture { c.scene_ready = true; }
}

/// Where the camera stands and the distance it focuses on.
fn viewpoint(index: usize) -> (Transform, EngineCamera) {
    let ground = |x: f32, z: f32, h: f32| Vec3::new(x, forest::height(x, z) + h, z);
    let path = |z: f32, h: f32| ground(forest::path_x(z), z, h);
    let (eye, target, focus) = match index % 6 {
        0 => (path(9.5, 1.55), ground(-0.6, -4.0, 1.5), 9.0),
        1 => (ground(-0.2, 3.6, 0.55), ground(-3.0, 0.9, 0.35), 3.6),
        2 => (path(-8.0, 1.6), path(-22.0, 2.2), 9.0),
        3 => (ground(2.2, -6.5, 1.2), ground(-4.5, 3.5, 0.8), 8.0),
        // The hiker: face, then whole.
        n => {
            let at = forest::hiker_spot();
            let spot = |x: f32, z: f32, h: f32| Vec3::new(at.x + x, forest::height(at.x, at.y) + h, at.y + z);
            if n == 4 { (spot(-0.42, 1.00, 1.66), spot(0.0, 0.0, 1.58), 1.1) } else { (spot(-0.4, 3.2, 1.45), spot(0.1, 0.0, 0.98), 3.2) }
        }
    };
    (Transform::from_translation(eye).looking_at(target, Vec3::Y), EngineCamera { focus })
}

const PATH_LENGTH: f32 = 52.0;

/// Camera path for the benchmark; `t` runs from 0 to 1.
fn flythrough(t: f32) -> Transform {
    let z = 24.0 - PATH_LENGTH * t;
    let eye = Vec3::new(forest::path_x(z), forest::height(forest::path_x(z), z) + 1.6, z);
    let ahead = z - 7.0;
    let x = forest::path_x(ahead) + 3.5 * (t * 9.0).sin();
    Transform::from_translation(eye).looking_at(Vec3::new(x, forest::height(x, ahead) + 1.7, ahead), Vec3::Y)
}

fn spawn_view(mut commands: Commands, options: Res<Options>) {
    let mut camera = commands.spawn(viewpoint(options.view));
    match options.task {
        Some(Task::Bench { .. } | Task::Motion(_)) => { camera.insert(flythrough(0.0)); }
        Some(Task::Shot { .. }) => {}
        _ => { camera.insert(FreeCamera { walk_speed: 2.0, run_speed: 7.0, ..default() }); }
    }
    if cfg!(not(feature = "editor")) && matches!(options.task, None | Some(Task::Bench { .. })) {
        commands.spawn((Hint, Text::new("Loading the forest..."), TextFont { font_size: FontSize::Px(15.0), ..default() }, TextShadow { offset: Vec2::splat(1.0), color: Color::BLACK },
            Node { position_type: PositionType::Absolute, top: px(12), left: px(14), ..default() }));
    }
}

#[derive(Component)]
struct Hint;

/// Name the controls for a while, then leave the picture alone.
fn hint(mut commands: Commands, mut hint: Query<(Entity, &mut Text), With<Hint>>, stage: Res<State<Stage>>, light: Res<Light>, (time, mut shown): (Res<Time>, Local<f32>)) {
    let Ok((e, mut text)) = hint.single_mut() else { return };
    if *stage.get() != Stage::Running { return; }
    if !light.ready { text.set_if_neq(Text::new("Baking the light. This happens once...")); return; }
    text.set_if_neq(Text::new("WASD: walk   Shift: run   Space: jump   V: fly   T: third person   F1-F6: views   F7/F9: save, load   Esc: settings"));
    *shown += time.delta_secs();
    if *shown > 8.0 { commands.entity(e).despawn(); }
}

fn controls(keys: Res<ButtonInput<KeyCode>>, mut camera: Query<(&mut Transform, &mut EngineCamera), Without<Player>>, mut players: Query<(&mut Transform, &mut Player, &mut Gait)>) {
    let Ok((mut transform, mut view)) = camera.single_mut() else { return };
    // The last two show the hiker. In the editor those keys play and pause.
    let count = if cfg!(feature = "editor") { 4 } else { 6 };
    for (i, key) in [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5, KeyCode::F6].into_iter().take(count).enumerate() {
        if !keys.just_pressed(key) { continue; }
        (*transform, *view) = viewpoint(i);
        for (mut place, mut player, mut gait) in &mut players { player.put(&mut place, &mut gait, game::standing(&transform)); }
    }
}
