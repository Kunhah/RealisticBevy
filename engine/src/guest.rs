//! For games that are not built on this engine, but use its levels and its editor. The crate `stillwood_guest` sets this up.
use crate::level::{self, Level, Mode};
use bevy::{platform::collections::HashMap, prelude::*};
use std::path::PathBuf;

/// How the game measures its world: which way is up, and how many units a metre has. Always present.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct Frame(pub Transform);
impl Frame {
    pub fn new(up: Dir3, unit: f32) -> Self { Self(Transform::from_rotation(Quat::from_rotation_arc(Vec3::Y, *up)).with_scale(Vec3::splat(unit))) }
    pub fn up(&self) -> Dir3 { self.0.up() }
    pub fn unit(&self) -> f32 { self.0.scale.x }
    /// Metres with Y up, as this engine counts, from a place in the game.
    pub fn metres(&self, place: Vec3) -> Vec3 { self.0.rotation.inverse() * place / self.unit() }
    /// The other way.
    pub fn place(&self, metres: Vec3) -> Vec3 { self.0.rotation * metres * self.unit() }
}

/// Present in such games.
#[derive(Resource, Clone, Default)]
pub struct Guest {
    /// Folder with one level file per scene.
    pub levels: PathBuf,
    /// Levels that are part of the program, by scene. Used where there is no file.
    pub built_in: Vec<(&'static str, &'static str)>,
    /// The scenes that the editor offers to go to.
    pub scenes: Vec<String>,
    /// How to go there.
    pub go: Option<fn(&mut World, &str)>,
    /// Let the game's clock run on while editing.
    pub keep_time: bool,
}

/// The part of the game that is shown now. Set it when the player goes elsewhere: each has a level file of its own.
#[derive(Resource, Clone, Debug, PartialEq, Eq, Default)]
pub struct Scene(pub String);

/// Changes that are not saved yet, of scenes that were left.
#[derive(Resource, Default)]
pub struct Drafts(pub HashMap<PathBuf, String>);

/// A condition for systems that must rest while the editor is in use: input, cameras, enemies. Also right in programs
/// without the engine, such as tests.
pub fn playing(mode: Option<Res<State<Mode>>>) -> bool { mode.is_none_or(|m| *m.get() == Mode::Play) }
pub fn editing(mode: Option<Res<State<Mode>>>) -> bool { !playing(mode) }

/// Load the level of the scene that is shown.
pub fn follow_scene(world: &mut World) {
    let Some(scene) = world.get_resource::<Scene>().cloned().filter(|s| !s.0.is_empty()) else { return };
    let path = world.resource::<Guest>().levels.join(format!("{}.ron", scene.0));
    if world.resource::<Level>().path.as_ref() == Some(&path) { return; }
    let result = if path.exists() { level::open(world, path.clone()) } else {
        let text = world.resource::<Guest>().built_in.iter().find(|b| b.0 == scene.0).map(|b| b.1);
        level::open(world, path.clone()).and_then(|_| text.map_or(Ok(()), |t| level::apply_text(world, t)))
    };
    // A broken file must not be tried again every frame.
    if let Err(e) = result { error!("{e}"); world.resource_mut::<Level>().path = Some(path.clone()); }
    // Nothing is changed yet, so there is nothing to save, even without a file.
    if world.resource::<Level>().saved.is_none() { let text = level::to_text(world); world.resource_mut::<Level>().saved = Some(text); }
    if let Some(text) = world.resource_mut::<Drafts>().0.remove(&path) && let Err(e) = level::apply_text(world, &text) { error!("could not bring back changes: {e}"); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_axes_and_units() {
        let frame = Frame::new(Dir3::Z, 100.0);
        assert!(frame.up().abs_diff_eq(Vec3::Z, 1e-5) && (frame.unit() - 100.0).abs() < 1e-3);
        assert!(frame.place(Vec3::new(1.0, 2.0, 0.0)).abs_diff_eq(Vec3::new(100.0, 0.0, 200.0), 1e-2));
        let p = Vec3::new(3.0, -40.0, 7.0);
        assert!(frame.metres(frame.place(p)).abs_diff_eq(p, 1e-3));
        assert_eq!(Frame::default().place(p), p);
    }
}
