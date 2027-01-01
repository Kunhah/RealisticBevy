//! Steady, sharp outdoor rendering for Bevy: no TAA, no upscaling, light baked where nothing moves.
//!
//! ```no_run
//! use bevy::prelude::*;
//! use stillwood::prelude::*;
//!
//! App::new()
//!     .add_plugins((DefaultPlugins, EnginePlugin::default()))
//!     .add_systems(Startup, |mut commands: Commands| {
//!         commands.spawn((EngineCamera::default(), Transform::from_xyz(0.0, 1.7, 8.0)));
//!         commands.spawn(Sun::default());
//!         // Bounce light and haze for this scene; describe trees with `crowns`.
//!         commands.insert_resource(BakeScene::default());
//!     })
//!     .run();
//! ```
//! Change the `Settings` resource at any time, or press Escape for the menu.
pub mod bake;
pub mod body;
pub mod camera;
pub mod capture;
pub mod field;
pub mod graph;
pub mod guest;
pub mod haze;
pub mod level;
pub mod material;
pub mod menu;
pub mod model;
pub mod native;
mod resolve;
pub mod settings;
mod steady;
pub mod textures;
pub mod toon;
pub mod walls;
pub mod weather;
pub mod water;

pub mod prelude {
    pub use crate::{
        Engine, EnginePlugin,
        bake::{BakeScene, Crown, Light},
        body::{BodyMaterial, Character, Characters, Tissue, body},
        camera::{EngineCamera, Flat, Sun},
        graph::Look,
        haze::Air,
        level::{GameApp, Level, LevelRefresh, Library, Mode, Piece, Placed, InWorld, Templates, Unsaved},
        material::{CardMaterial, Maps, PlantMaterial, Wind},
        model::{Density, DetailRange, FAR, Model, Part, Shadow, Surface},
        settings::{AntiAliasing, Preset, Settings},
        textures::{Kind, Loading, Textures},
        toon::{Ink, Paint, Style, ToonMaterial},
    };
}

use bevy::{asset::embedded_asset, diagnostic::FrameTimeDiagnosticsPlugin, light::GlobalAmbientLight, prelude::*, render::diagnostic::RenderDiagnosticsPlugin};
use settings::{Settings, SettingsFile};
use std::path::PathBuf;

/// Add after `DefaultPlugins`.
#[derive(Clone, Default)]
pub struct EnginePlugin {
    /// Starting values. Those in `settings_file` win.
    pub settings: Settings,
    /// Load settings from here, and save them when the menu closes.
    pub settings_file: Option<PathBuf>,
    /// Keep baked light here. Without it, light is baked again at every start.
    pub cache: Option<PathBuf>,
    /// The level file: loaded at the start, written by the editor.
    pub level: Option<PathBuf>,
    /// The asset folder, where the engine reads and the editor writes materials and prefabs. None is `assets`.
    pub assets: Option<PathBuf>,
    /// Load the level, the settings and textures again when their files change. Bevy's `file_watcher` feature does the
    /// same for shaders and models.
    pub hot_reload: bool,
    /// Realistic, or drawn like anime.
    pub style: toon::Style,
    /// Leave out the menu and the frame rate display.
    pub no_menu: bool,
    /// For a game that draws itself its own way: only levels, models, materials and scripts. The camera, light, sky and
    /// window stay as the game has them. See the crate `stillwood_guest`.
    pub guest: bool,
}

/// Paths the engine works with.
#[derive(Resource, Clone)]
pub struct Engine {
    pub cache: Option<PathBuf>,
    pub hot_reload: bool,
    pub assets: PathBuf,
}

/// Present while the program runs inside the editor.
#[derive(Resource)]
pub struct EditorPresent;

impl Plugin for EnginePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/body.wesl");
        embedded_asset!(app, "shaders/haze.wesl");
        embedded_asset!(app, "shaders/impostor_forward.wesl");
        embedded_asset!(app, "shaders/impostor_prepass.wesl");
        embedded_asset!(app, "shaders/leaf.wesl");
        embedded_asset!(app, "shaders/leaf_prepass.wesl");
        embedded_asset!(app, "shaders/resolve.wesl");
        embedded_asset!(app, "shaders/steady.wesl");
        embedded_asset!(app, "shaders/toon.wesl");
        embedded_asset!(app, "shaders/water.wesl");
        embedded_asset!(app, "shaders/wind_forward.wesl");
        embedded_asset!(app, "shaders/wind_prepass.wesl");

        let mut settings = self.settings.clone();
        if let Some(path) = &self.settings_file {
            let file = SettingsFile(path.clone());
            settings = file.load(settings);
            app.insert_resource(file);
        }
        if !app.is_plugin_added::<FrameTimeDiagnosticsPlugin>() { app.add_plugins(FrameTimeDiagnosticsPlugin::default()); }
        app.insert_resource(settings)
            .insert_resource(self.style)
            .insert_resource(Engine { cache: self.cache.clone(), hot_reload: self.hot_reload, assets: self.assets.clone().unwrap_or_else(|| bevy::asset::io::file::FileAssetReader::get_base_path().join("assets")) })
            .insert_resource(level::Level { path: self.level.clone(), ..default() })
            .init_resource::<level::Library>()
            .init_resource::<level::Templates>()
            .init_resource::<body::Characters>()
            .add_observer(body::dress)
            .add_message::<level::LevelRefresh>()
            .init_state::<level::Mode>()
            .init_resource::<bake::Light>()
            .init_resource::<haze::Air>()
            .init_resource::<textures::Loading>()
            .add_plugins((
                MaterialPlugin::<material::PlantMaterial>::default(),
                MaterialPlugin::<material::CardMaterial>::default(),
                MaterialPlugin::<body::BodyMaterial>::default(),
                MaterialPlugin::<water::WaterMaterial>::default(),
                MaterialPlugin::<toon::ToonMaterial>::default(),
                graph::GraphPlugin,
                capture::CapturePlugin,
                native::NativePlugin,
            ))
            .add_systems(PreUpdate, (textures::find_changed.run_if(|e: Res<Engine>| e.hot_reload), textures::build_mips).chain())
            .add_systems(Update, (water::flow, level::follow_file, settings::follow_file.run_if(|e: Res<Engine>| e.hot_reload)))
            .add_systems(PostUpdate, (textures::touch::<material::PlantMaterial>, textures::touch::<material::CardMaterial>, textures::touch::<body::BodyMaterial>, textures::touch::<StandardMaterial>).run_if(|e: Res<Engine>| e.hot_reload))
            .add_systems(PostUpdate, ((level::show_models, model::apply_ranges).chain(), model::apply_density, material::apply_settings, body::apply_settings)
                .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility).before(bevy::transform::TransformSystems::Propagate));
        use level::GameApp;
        app.game_component::<Name>().game_component::<level::Placed>().game_component::<level::Folder>().game_component::<Transform>().game_component::<graph::Look>();
        if self.guest { return; }
        app.game_component::<camera::Sun>()
            .add_plugins(weather::WeatherPlugin)
            // All ambient light comes from the sky and the bake.
            .insert_resource(GlobalAmbientLight::NONE)
            .insert_resource(ClearColor(if self.style == toon::Style::Anime { Color::srgb(0.30, 0.48, 0.46) } else { Color::BLACK }))
            .add_plugins((RenderDiagnosticsPlugin, haze::HazePlugin, resolve::ResolvePlugin, steady::SteadyPlugin))
            // After the game's own changes, before anything is prepared for drawing.
            .add_systems(PostUpdate, (
                (camera::set_up_camera, camera::apply_to_camera, camera::apply_to_sun, camera::freeze_sky_light, camera::apply_to_window).chain(),
                (bake::drop_for_flat, bake::start.run_if(resource_exists::<bake::BakeScene>), bake::finish.run_if(resource_exists::<bake::Baking>), bake::apply_strength, bake::choose_rooms, bake::light_beyond, bake::open_eyes, haze::apply).chain().before(material::apply_settings),
            ).before(bevy::camera::visibility::VisibilitySystems::CheckVisibility).before(bevy::transform::TransformSystems::Propagate));
        if self.style == toon::Style::Anime {
            app.add_systems(PostUpdate, (toon::hang_sky, toon::follow_camera).before(bevy::transform::TransformSystems::Propagate));
        }
        if !self.no_menu { app.add_plugins(menu::MenuPlugin); }
    }
}
