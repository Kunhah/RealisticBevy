//! Stillwood Studio: make a game on the screen, without writing code. A project is a folder with a `game.txt` and an
//! `assets` folder; everything in it is a plain file.
//!
//! `stillwood-studio` shows the start screen, `stillwood-studio FOLDER` opens a project, and with `--play` it only plays
//! it. A copy of the program beside a `game.txt` is that game, which is what "Export" makes.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod project;
mod welcome;

use bevy::prelude::*;
use project::Project;
use std::{path::PathBuf, sync::Arc};
use stillwood::{capture::{Action, Capture, Task}, graph, level, prelude::*};
use stillwood_editor::{EditorPlugin, Extras, LevelKind, begin};
use stillwood_kit::prelude::*;

const HELP: &str = "stillwood-studio [FOLDER] [--new] [--kind 3d|adventure|side|above] [--play] [--level NAME] [--size WIDTHxHEIGHT] [--script STEPS]";

#[derive(Default)]
struct Options { folder: Option<PathBuf>, play: bool, new: bool, kind: LevelKind, level: Option<String>, size: Option<UVec2>, script: Option<String> }

fn options() -> Result<Options, String> {
    let (mut o, mut args) = (Options::default(), std::env::args().skip(1));
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--play" => o.play = true,
            "--new" => o.new = true,
            "--kind" => o.kind = match value()?.as_str() { "3d" => LevelKind::Deep, "adventure" => LevelKind::Adventure, "side" => LevelKind::Side, "above" => LevelKind::Above, other => return Err(format!("'{other}' is not a kind of game\n{HELP}")) },
            "--level" => o.level = Some(value()?),
            "--script" => o.script = Some(value()?),
            "--size" => o.size = Some(value()?.split_once('x').and_then(|(w, h)| Some(UVec2::new(w.parse().ok()?, h.parse().ok()?))).ok_or("a size looks like 1600x900")?),
            "--help" | "-h" => return Err(HELP.into()),
            _ if a.starts_with('-') => return Err(format!("unknown option {a}\n{HELP}")),
            _ => o.folder = Some(a.into()),
        }
    }
    Ok(o)
}

fn main() {
    let mut options = match options() { Ok(o) => o, Err(e) => { eprintln!("{e}"); std::process::exit(2) } };
    // An exported game.
    if options.folder.is_none() && let Some(here) = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).filter(|p| p.join(project::FILE).exists()) {
        (options.folder, options.play) = (Some(here), true);
    }
    let Some(folder) = options.folder.clone() else { return welcome::run() };
    let project = if options.new { Project::create(&folder, &folder.file_name().map_or("Game".into(), |n| n.to_string_lossy())) } else { Project::open(&folder) };
    match project {
        Ok(project) => run(project, options),
        Err(e) => { eprintln!("{e}"); std::process::exit(1) }
    }
}

fn run(project: Project, options: Options) {
    let root = project.root.clone();
    let assets = root.join("assets");
    let edit = !options.play;
    if edit { project::remember(&root); }
    let size = options.size.unwrap_or(UVec2::new(1600, 900));
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: if edit { format!("{} - Stillwood Studio", project.title) } else { project.title.clone() }, resolution: bevy::window::WindowResolution::new(size.x, size.y),
            // Tests need the exact size.
            resizable: options.script.is_none(), ..default()
        }), ..default()
    }).set(AssetPlugin { file_path: assets.to_string_lossy().into(), ..default() }));
    let start = options.level.clone().unwrap_or_else(|| project.start.clone());
    app.add_plugins((
        EnginePlugin {
            settings: Settings { show_fps: false, vsync: true, ..default() }, settings_file: options.script.is_none().then(|| root.join("settings.txt")), cache: Some(assets.join("baked")),
            level: Some(assets.join("levels").join(format!("{start}.ron"))), assets: Some(assets.clone()), hot_reload: edit, ..default()
        },
        // The ground is a `Terrain` here, which is solid by itself.
        KitPlugin { controls_file: Some(root.join("controls.txt")), saves: Some(root.join("saves")), levels: assets.join("levels"), ground: false, ..default() },
    )).add_systems(Startup, |mut commands: Commands| { commands.spawn((EngineCamera::default(), Transform::from_xyz(-5.0, 3.2, -11.0).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y))); });
    if edit {
        app.add_plugins(EditorPlugin).insert_resource(Extras(extras())).insert_resource(First(options.kind)).add_systems(Update, (first_level, project::exporting));
    }
    app.insert_resource(project);
    if let Some(script) = options.script {
        match Action::parse(&script) {
            Ok(steps) => { app.insert_resource(Capture { task: Task::Script(steps), path: Arc::new(|_| Transform::IDENTITY), length: 1.0, scene_ready: true }); }
            Err(e) => { eprintln!("{e}"); std::process::exit(2) }
        }
    }
    app.run();
}

/// In the menu of levels.
fn extras() -> Vec<(&'static str, fn(&mut World) -> String)> {
    let mut all: Vec<(&'static str, fn(&mut World) -> String)> = vec![("Export the game", project::export)];
    if cfg!(target_os = "linux") { all.push(("Export for Windows", project::export_windows)); }
    all.push(("Begin the game with this level", project::begin_here));
    all
}

/// What the first level of a new project is.
#[derive(Resource)]
struct First(LevelKind);

/// A project without any level gets one.
fn first_level(world: &mut World, mut done: Local<bool>) {
    if std::mem::replace(&mut *done, true) { return; }
    if world.resource::<Level>().path.as_ref().is_some_and(|p| p.exists()) { return; }
    let kind = world.resource::<First>().0;
    if let Err(e) = begin(world, kind).and_then(|_| level::save(world).map(|_| ())) { error!("{e}"); }
}

/// Materials every new project has.
fn materials(folder: &std::path::Path) -> std::io::Result<()> {
    for name in stillwood_editor::starters::STARTERS.iter().filter(|n| **n != "Plain") {
        std::fs::write(folder.join(format!("{name}.mat")), graph::to_text(&stillwood_editor::starters::starter(name)))?;
    }
    Ok(())
}
