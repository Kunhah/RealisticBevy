//! Stillwood's levels and editor for Bevy games that have their own look, player and rules.
//!
//! The game goes on building its world in code. It wraps each piece of scenery in `begin` and `end`, and from then on
//! that piece can be moved, turned, copied, covered with a material and removed in the editor. New objects, lamps,
//! effects and materials can be added around it. All of that is kept in `assets/levels/<scene>.ron`, and laid over what
//! the code builds, in the editor and in the finished game.
//!
//! ```no_run
//! use bevy::prelude::*;
//! use stillwood_guest::prelude::*;
//!
//! App::new()
//!     .add_plugins((DefaultPlugins, GuestPlugin::new(env!("CARGO_MANIFEST_DIR"))))
//!     .add_systems(Startup, |mut commands: Commands| {
//!         // The camera that the editor flies.
//!         commands.spawn((Camera3d::default(), EngineCamera::default()));
//!         begin(&mut commands);
//!         commands.spawn((PointLight::default(), Transform::from_xyz(0.0, 3.0, 0.0)));
//!         end(&mut commands, "Lantern");
//!     })
//!     // Input, cameras and the like rest while the editor is in use.
//!     .add_systems(Update, (|| {}).run_if(playing))
//!     .run();
//! ```
//! Start it with the feature `editor` to edit. F5 plays and stops.
use bevy::prelude::*;
use std::path::PathBuf;
use stillwood::{capture::{Action, Capture, Task}, guest::{Drafts, Frame, Guest, follow_scene}};

pub use {stillwood, stillwood_kit};
#[cfg(feature = "editor")]
pub use stillwood_editor;

pub mod prelude {
    pub use crate::GuestPlugin;
    pub use stillwood::{guest::{Scene, editing, playing}, level::{GameApp, Level, Mode, Placed, Templates, Unsaved}, native::{Native, Start, begin, end, end_with}, prelude::EngineCamera};
}

/// Whether this program contains the editor. For going straight into the world instead of a menu.
pub const EDITOR: bool = cfg!(feature = "editor");

/// Add after `DefaultPlugins`.
#[derive(Clone)]
pub struct GuestPlugin {
    /// The game's asset folder. Next to the program if this one does not exist, as in a finished game.
    pub assets: PathBuf,
    /// The folder in it for what is made in the editor.
    pub levels: &'static str,
    /// The first scene. Change the resource `Scene` when the game shows another.
    pub scene: String,
    pub guest: Guest,
    /// Add the kit's scenery: blocks, lamps, particles, ground, forests and animation.
    pub scenery: bool,
    pub frame: Frame,
    /// Things placed in the editor can be solid. Only for games with Avian's `PhysicsPlugins`; add this after them.
    pub solid: bool,
}
impl GuestPlugin {
    /// `root` is the folder of the game, usually `env!("CARGO_MANIFEST_DIR")`.
    pub fn new(root: impl Into<PathBuf>) -> Self { Self { assets: root.into().join("assets"), levels: "levels", scene: "main".into(), guest: Guest::default(), frame: Frame::default(), scenery: true, solid: false } }
    pub fn scene(mut self, name: impl Into<String>) -> Self { self.scene = name.into(); self }
    /// The scenes to offer in the editor, and what goes to one of them.
    pub fn scenes(mut self, names: impl IntoIterator<Item = impl Into<String>>, go: fn(&mut World, &str)) -> Self {
        (self.guest.scenes, self.guest.go) = (names.into_iter().map(Into::into).collect(), Some(go));
        self
    }
    /// A level that is part of the program: a scene and its text, from `include_str!`.
    pub fn built_in(mut self, scene: &'static str, text: &'static str) -> Self { self.guest.built_in.push((scene, text)); self }
    /// For games where not Y is up, or a metre is not one unit. Lamps, particles, new objects and the flying camera follow.
    pub fn measured(mut self, up: Dir3, metre: f32) -> Self { self.frame = Frame::new(up, metre); self }
    pub fn solid(mut self) -> Self { self.solid = true; self }
    /// Do not stop the game's clock while editing.
    pub fn keep_time(mut self) -> Self { self.guest.keep_time = true; self }
}

impl Plugin for GuestPlugin {
    fn build(&self, app: &mut App) {
        let assets = if self.assets.is_dir() || EDITOR { self.assets.clone() } else { bevy::asset::io::file::FileAssetReader::get_base_path().join("assets") };
        let mut guest = self.guest.clone();
        guest.levels = assets.join(self.levels);
        app.insert_resource(self.frame).insert_resource(guest).insert_resource(stillwood::guest::Scene(self.scene.clone())).init_resource::<Drafts>()
            .add_plugins(stillwood::EnginePlugin { assets: Some(assets), guest: true, no_menu: true, hot_reload: EDITOR, ..default() });
        if self.scenery { app.add_plugins(stillwood_kit::SceneryPlugin { solid: self.solid }); }
        #[cfg(feature = "editor")]
        app.add_plugins(stillwood_editor::EditorPlugin);
        if !EDITOR { app.add_systems(PreUpdate, follow_scene); }
        // Simulated input for tests, see `stillwood::capture::Action::parse`.
        if let Ok(text) = std::env::var("STILLWOOD_SCRIPT") {
            match Action::parse(&text) {
                Ok(list) => { app.insert_resource(Capture { task: Task::Script(list), path: std::sync::Arc::new(|_| Transform::default()), length: 1.0, scene_ready: true }); }
                Err(e) => error!("STILLWOOD_SCRIPT: {e}"),
            }
        }
    }
}
