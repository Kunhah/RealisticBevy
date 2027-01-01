//! The anime look: flat, drawn light instead of physical light. Choose it with `EnginePlugin::style`.
//!
//! People, ground and sky use `ToonMaterial`. Plants, wood and stone keep their materials, with their wind and detail
//! levels, and get a `Paint` on top. Like the rest of the engine this works on single frames at native resolution: ink
//! lines are geometry (the model once more, inside out and a little larger), so multisampling smooths them.
use crate::{camera::{EngineCamera, Sun}, material::{CardMaterial, PlantMaterial}};
use bevy::{
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
    shader::ShaderRef,
};

/// Fixed at the start: it decides which models, textures and shaders are loaded.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Photo,
    Anime,
}

/// Three tones for a painted surface.
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct Paint {
    /// The last number: how much of the texture's own colour stays.
    light: Vec4,
    /// The last number: from 0, lit by its own shape, to 1, lit like the ground below it.
    mid: Vec4,
    /// The last number: how much light glows through against the sun.
    shade: Vec4,
}
impl Paint {
    pub const NONE: Self = Self { light: Vec4::ZERO, mid: Vec4::ZERO, shade: Vec4::ZERO };
    pub fn new(light: Color, mid: Color, shade: Color) -> Self { Self { light: rgb(light, 0.0), mid: rgb(mid, 0.0), shade: rgb(shade, 0.0) } }
    pub fn texture(mut self, share: f32) -> Self { self.light.w = share; self }
    pub fn flat(mut self, share: f32) -> Self { self.mid.w = share; self }
    pub fn glow(mut self, share: f32) -> Self { self.shade.w = share; self }

    pub fn plant(self, mut m: PlantMaterial) -> PlantMaterial { m.extension.paint(self); m }
    pub fn card(self, mut m: CardMaterial) -> CardMaterial { m.extension.paint(self); m }
}

fn rgb(c: Color, w: f32) -> Vec4 { c.to_linear().to_vec3().extend(w) }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ink {
    Skin,
    /// Four frames of a drawn face, two by two: open, half open, closed, looking aside. Alpha is 0.25 in drawn shadow.
    Face,
    Hair,
    Cloth,
    /// Terrain. Second texture coordinates: moss and hollows. Vertex colours: open to the light, trail.
    Ground,
    Sky,
    /// The ink line around a model. `extra.x` is its greatest width in metres.
    Line,
}
impl Ink {
    fn def(self) -> &'static str {
        match self {
            Ink::Skin => "TOON_SKIN", Ink::Face => "TOON_FACE", Ink::Hair => "TOON_HAIR", Ink::Cloth => "TOON_CLOTH",
            Ink::Ground => "TOON_GROUND", Ink::Sky => "TOON_SKY", Ink::Line => "TOON_LINE",
        }
    }
}

#[derive(Clone, Copy, Debug, ShaderType)]
pub struct Tones {
    pub color: Vec4,
    pub shade: Vec4,
    pub extra: Vec4,
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
#[bind_group_data(Ink)]
pub struct ToonMaterial {
    pub ink: Ink,
    #[uniform(0)]
    pub tones: Tones,
    #[texture(1)]
    #[sampler(2)]
    pub picture: Option<Handle<Image>>,
}
impl From<&ToonMaterial> for Ink {
    fn from(m: &ToonMaterial) -> Self { m.ink }
}
impl ToonMaterial {
    pub fn new(ink: Ink, color: Color, shade: Color) -> Self {
        Self { ink, tones: Tones { color: rgb(color, 1.0), shade: rgb(shade, 1.0), extra: Vec4::ZERO }, picture: None }
    }
    pub fn picture(mut self, picture: Handle<Image>) -> Self { self.picture = Some(picture); self }
    pub fn line(color: Color, width: f32) -> Self {
        let mut m = Self::new(Ink::Line, color, color);
        m.tones.extra.x = width;
        m
    }
}

impl Material for ToonMaterial {
    fn vertex_shader() -> ShaderRef { "embedded://stillwood/shaders/toon.wesl".into() }
    fn fragment_shader() -> ShaderRef { "embedded://stillwood/shaders/toon.wesl".into() }
    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, key: MaterialPipelineKey<Self>)
        -> Result<(), SpecializedMeshPipelineError> {
        let ink = key.bind_group_data;
        descriptor.vertex.shader_defs.push(ink.def().into());
        descriptor.primitive.cull_mode = match ink {
            Ink::Line => Some(Face::Front),
            Ink::Ground => Some(Face::Back),
            _ => None,
        };
        if let Some(fragment) = &mut descriptor.fragment { fragment.shader_defs.push(ink.def().into()); }
        Ok(())
    }
}

/// Draw the sky once there is a sun.
pub(crate) fn hang_sky(mut commands: Commands, suns: Query<(), Added<Sun>>, mut done: Local<bool>, (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<ToonMaterial>>)) {
    if suns.is_empty() || std::mem::replace(&mut *done, true) { return; }
    commands.spawn((
        SkyDome, Mesh3d(meshes.add(Sphere::new(900.0).mesh().uv(48, 24))), NotShadowCaster, NotShadowReceiver, NoFrustumCulling,
        MeshMaterial3d(materials.add(ToonMaterial::new(Ink::Sky, Color::srgb(0.16, 0.44, 0.86), Color::srgb(0.66, 0.87, 0.97)))),
    ));
}

#[derive(Component)]
pub(crate) struct SkyDome;

pub(crate) fn follow_camera(camera: Query<&Transform, (With<EngineCamera>, Without<SkyDome>)>, mut dome: Query<&mut Transform, With<SkyDome>>) {
    if let (Ok(eye), Ok(mut t)) = (camera.single(), dome.single_mut()) { t.translation = eye.translation; }
}
