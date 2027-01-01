//! Models with several levels of detail, and scattered plants that thin out with a setting.
use crate::{material::{CardMaterial, PlantMaterial}, settings::Settings};
use bevy::{
    camera::{primitives::Aabb, visibility::{RenderLayers, VisibilityRange}},
    light::NotShadowCaster,
    prelude::*,
};

/// Beyond everything.
pub const FAR: f32 = 1.0e4;
/// The camera sees layer 0, the sun sees both.
pub const SHADOW_LAYER: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shadow {
    None,
    Cast,
    /// Invisible to the camera: a simple shape that casts the shadow for a detailed one.
    Only,
}

#[derive(Clone, Debug)]
pub enum Surface {
    Plant(Handle<PlantMaterial>),
    Card(Handle<CardMaterial>),
    /// Bevy's own material. It changes between detail levels at once instead of gradually.
    Standard(Handle<StandardMaterial>),
}
impl From<Handle<PlantMaterial>> for Surface { fn from(h: Handle<PlantMaterial>) -> Self { Self::Plant(h) } }
impl From<Handle<CardMaterial>> for Surface { fn from(h: Handle<CardMaterial>) -> Self { Self::Card(h) } }
impl From<Handle<StandardMaterial>> for Surface { fn from(h: Handle<StandardMaterial>) -> Self { Self::Standard(h) } }

/// One mesh of a model, shown between two camera distances.
#[derive(Clone, Debug)]
pub struct Part {
    pub mesh: Handle<Mesh>,
    pub surface: Surface,
    /// Metres, before `Settings::detail_distance`.
    pub range: DetailRange,
    pub shadow: Shadow,
    /// Needed when the mesh lives only on the GPU, or moves outside its own shape as `CardMaterial` does.
    pub bounds: Option<Aabb>,
}
impl Part {
    pub fn new(mesh: Handle<Mesh>, surface: impl Into<Surface>, near: f32, far: f32) -> Self {
        Self { mesh, surface: surface.into(), range: DetailRange { near, far }, shadow: Shadow::Cast, bounds: None }
    }
    pub fn shadow(mut self, shadow: Shadow) -> Self { self.shadow = shadow; self }
    pub fn bounds(mut self, bounds: Aabb) -> Self { self.bounds = Some(bounds); self }
}

/// The distances between which something is shown. Neighbouring levels should share a distance: there, one
/// turns into the other block by block.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct DetailRange {
    pub near: f32,
    pub far: f32,
}
impl DetailRange {
    fn visibility(self, settings: &Settings, fade: bool) -> VisibilityRange {
        let scale = |d: f32| if d < FAR { d * settings.detail_distance } else { FAR };
        let band = |d: f32| {
            let half = if fade && d > 0.0 && d < FAR { (d * 0.2).min(settings.fade_length * 0.5) } else { 0.0 };
            d - half..d + half
        };
        VisibilityRange { start_margin: band(scale(self.near)), end_margin: band(scale(self.far)), use_aabb: false }
    }
}

/// Shown only while `Settings::foliage` is above this value. Spread the values evenly over 0 to 1.4.
#[derive(Component, Clone, Copy, Debug)]
pub struct Density(pub f32);

/// A model made of parts. Cheap to spawn many times.
#[derive(Clone, Debug, Default)]
pub struct Model(pub Vec<Part>);
impl Model {
    pub fn spawn(&self, commands: &mut Commands, transform: Transform) { self.spawn_with(commands, transform, ()); }

    /// `extra` is added to every part, for example a `Density`.
    pub fn spawn_with(&self, commands: &mut Commands, transform: Transform, extra: impl Bundle + Clone) {
        for part in &self.0 {
            let mut e = commands.spawn((Mesh3d(part.mesh.clone()), transform, part.range, extra.clone()));
            if let Some(b) = part.bounds { e.insert(b); }
            match &part.surface {
                Surface::Plant(m) => e.insert(MeshMaterial3d(m.clone())),
                Surface::Card(m) => e.insert(MeshMaterial3d(m.clone())),
                Surface::Standard(m) => e.insert(MeshMaterial3d(m.clone())),
            };
            match part.shadow {
                Shadow::None => { e.insert(NotShadowCaster); }
                Shadow::Cast => {}
                Shadow::Only => { e.insert(RenderLayers::layer(SHADOW_LAYER)); }
            }
        }
    }
}

type NewRange = Or<(Added<DetailRange>, Changed<DetailRange>)>;

pub(crate) fn apply_ranges(
    mut commands: Commands,
    settings: Res<Settings>,
    mut last: Local<Option<(f32, f32)>>,
    parts: Query<(Entity, &DetailRange, Has<MeshMaterial3d<StandardMaterial>>)>,
    new: Query<(Entity, &DetailRange, Has<MeshMaterial3d<StandardMaterial>>), NewRange>,
) {
    let now = Some((settings.detail_distance, settings.fade_length));
    let mut apply = |(e, range, standard): (Entity, &DetailRange, bool)| { commands.entity(e).try_insert(range.visibility(&settings, !standard)); };
    if *last == now { new.iter().for_each(&mut apply) } else { parts.iter().for_each(&mut apply) }
    *last = now;
}

pub(crate) fn apply_density(
    settings: Res<Settings>,
    mut last: Local<Option<f32>>,
    mut plants: ParamSet<(Query<(&Density, &mut Visibility)>, Query<(&Density, &mut Visibility), Added<Density>>)>,
) {
    let show = |(d, mut v): (&Density, Mut<Visibility>)| { v.set_if_neq(if d.0 < settings.foliage { Visibility::Inherited } else { Visibility::Hidden }); };
    if *last == Some(settings.foliage) { plants.p1().iter_mut().for_each(show) } else { plants.p0().iter_mut().for_each(show) }
    *last = Some(settings.foliage);
}
