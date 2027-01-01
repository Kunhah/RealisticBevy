//! Materials for plants, wood, stone and distant trees. They fade between detail levels, stay steady under
//! multisampling, and draw each pixel only once.
use crate::{bake::Light, settings::Settings, toon::Paint};
use bevy::{
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MeshPipelineKey},
    prelude::*,
    render::render_resource::{AsBindGroup, CompareFunction, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError},
    shader::ShaderRef,
};

/// Alpha below this is not drawn. `textures.rs` keeps the covered area constant for this value.
pub const ALPHA_CUTOFF: f32 = 0.4;

pub type PlantMaterial = ExtendedMaterial<StandardMaterial, PlantExtension>;
pub type CardMaterial = ExtendedMaterial<StandardMaterial, CardExtension>;

/// Textures of one surface.
#[derive(Clone, Debug, Default)]
pub struct Maps {
    pub color: Handle<Image>,
    pub normal: Option<Handle<Image>>,
    /// Green is roughness, red is ambient occlusion if `occlusion` is set.
    pub rough: Option<Handle<Image>>,
    pub occlusion: bool,
}
impl Maps {
    pub(crate) fn base(&self, tint: Color) -> StandardMaterial {
        StandardMaterial {
            base_color: tint,
            base_color_texture: Some(self.color.clone()),
            normal_map_texture: self.normal.clone(),
            metallic_roughness_texture: self.rough.clone(),
            occlusion_texture: self.rough.clone().filter(|_| self.occlusion),
            perceptual_roughness: 1.0,
            alpha_mode: AlphaMode::Mask(ALPHA_CUTOFF),
            ..default()
        }
    }
}

/// How a plant moves.
#[derive(Clone, Copy, Debug)]
pub struct Wind {
    /// Metres the top leans.
    pub sway: f32,
    /// Metres single leaves tremble.
    pub flutter: f32,
    /// Height of the plant in metres.
    pub height: f32,
    pub speed: f32,
}
impl Wind {
    pub const NONE: Self = Self { sway: 0.0, flutter: 0.0, height: 1.0, speed: 0.0 };
}

/// Leaves drawn on cards with a cutout. `through` is the share of light passing through a leaf. `close` reads the
/// normal map, which is only worth it nearby. Meshes need tangents, and normals bent outward from the plant.
pub fn leaves(maps: &Maps, tint: Color, through: f32, wind: Wind, close: bool) -> PlantMaterial {
    ExtendedMaterial {
        base: StandardMaterial {
            // Normals are already bent outward, so they must not flip on back faces.
            double_sided: false,
            cull_mode: None,
            diffuse_transmission: through,
            reflectance: 0.12,
            ..maps.base(tint)
        },
        extension: PlantExtension { style: Style { leaf: true, close: close && maps.normal.is_some(), painted: false }, light: LeafLight::new(through), params: Vec4::ZERO, paint: Paint::NONE, wind },
    }
}

/// Bark, wood, stone: Bevy's full material, able to fade between detail levels.
pub fn solid(maps: &Maps, tint: Color) -> PlantMaterial { solid_from(StandardMaterial { cull_mode: Some(Face::Back), ..maps.base(tint) }) }

/// The same for a material of your own. It is drawn opaque.
pub fn solid_from(material: StandardMaterial) -> PlantMaterial {
    ExtendedMaterial {
        base: StandardMaterial { alpha_mode: AlphaMode::Mask(ALPHA_CUTOFF), ..material },
        extension: PlantExtension { style: Style { leaf: false, close: true, painted: false }, light: LeafLight::new(0.0), params: Vec4::ZERO, paint: Paint::NONE, wind: Wind::NONE },
    }
}

/// A distant tree: a flat quad that turns to the camera and shows pictures taken from 16 directions, in 8 columns
/// and 2 rows. Give its `Part` bounds that hold the quad at any angle. `tools/build_models.py` makes such pictures.
pub fn card(color: Handle<Image>, normal: Handle<Image>, tint: Color, through: f32) -> CardMaterial {
    ExtendedMaterial {
        base: StandardMaterial {
            base_color: tint, base_color_texture: Some(color), normal_map_texture: Some(normal), alpha_mode: AlphaMode::Mask(ALPHA_CUTOFF),
            cull_mode: None, diffuse_transmission: through, reflectance: 0.12, perceptual_roughness: 0.8, ..default()
        },
        // The last number: how far the edges of the quad lean away from the sun when it casts a shadow.
        extension: CardExtension { painted: Painted(false), paint: Paint::NONE, light: LeafLight::new(through), layout: Vec4::new(16.0, 8.0, 2.0, 0.15) },
    }
}

/// Constants for the shaders, see `leaf.wesl`. Kept up to date by `apply_settings`.
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct LeafLight {
    sun: Vec4,
    corner: Vec4,
    size: Vec4,
    tuning: Vec4,
}
impl LeafLight {
    pub(crate) fn new(through: f32) -> Self { Self { sun: Vec3::ONE.extend(through), corner: Vec4::ZERO, size: Vec4::ONE, tuning: Vec4::ZERO } }
    pub(crate) fn update(&mut self, settings: &Settings, light: &Light) {
        self.sun = light.sun.extend(self.sun.w);
        self.corner = light.corner.extend(settings.bounce);
        self.size = light.size.extend(0.0);
        self.tuning = Vec4::new(settings.near_fade, 0.0, 0.0, 0.0);
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
#[bind_group_data(Style)]
pub struct PlantExtension {
    style: Style,
    wind: Wind,
    #[uniform(101)]
    light: LeafLight,
    #[uniform(100)]
    params: Vec4,
    #[uniform(103)]
    paint: Paint,
}
impl PlantExtension {
    pub(crate) fn paint(&mut self, paint: Paint) { (self.paint, self.style.painted) = (paint, true); }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
#[bind_group_data(Painted)]
pub struct CardExtension {
    painted: Painted,
    #[uniform(101)]
    light: LeafLight,
    #[uniform(100)]
    layout: Vec4,
    #[uniform(103)]
    paint: Paint,
}
impl CardExtension {
    pub(crate) fn paint(&mut self, paint: Paint) { (self.paint, self.painted) = (paint, Painted(true)); }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Painted(bool);
impl From<&CardExtension> for Painted {
    fn from(e: &CardExtension) -> Self { e.painted }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Style {
    /// Lighting made for leaves instead of the general material.
    leaf: bool,
    /// Read the normal map.
    close: bool,
    /// Drawn like anime, see `toon.rs`.
    painted: bool,
}
impl From<&PlantExtension> for Style {
    fn from(e: &PlantExtension) -> Self { e.style }
}

fn prepare(style: Style, descriptor: &mut RenderPipelineDescriptor, key: MeshPipelineKey) {
    // This hook also runs for the depth prepass and shadow maps.
    let prepass = descriptor.label.as_deref().is_none_or(|l| l.contains("prepass"));
    if prepass {
        let Some(fragment) = &mut descriptor.fragment else { return };
        // Bevy leaves this out for shadow maps, where detail levels would then switch at once.
        if !key.contains(MeshPipelineKey::VISIBILITY_RANGE_DITHER) {
            fragment.shader_defs.push("VISIBILITY_RANGE_DITHER".into());
            descriptor.vertex.shader_defs.push("VISIBILITY_RANGE_DITHER".into());
        }
        if !style.leaf { fragment.shader_defs.push("LEAF_SOLID".into()); }
        // Shadow maps have one sample per texel and take the plain cutout.
        match descriptor.multisample.count {
            2 => fragment.shader_defs.push("LEAF_2X".into()),
            4 => fragment.shader_defs.push("LEAF_4X".into()),
            _ => {}
        }
        return;
    }
    // The prepass has already found the visible leaf for every pixel. Testing for exactly that depth, without
    // writing, lets the GPU reject hidden leaves before shading them.
    let has_prepass = key.contains(MeshPipelineKey::DEPTH_PREPASS);
    if has_prepass && let Some(depth) = &mut descriptor.depth_stencil {
        depth.depth_write_enabled = Some(false);
        depth.depth_compare = Some(CompareFunction::Equal);
    }
    if style.painted {
        let Some(fragment) = &mut descriptor.fragment else { return };
        fragment.shader_defs.push("LEAF_PAINTED".into());
        if style.leaf && !has_prepass { fragment.shader_defs.push("LEAF_DISCARD".into()); }
        return;
    }
    // Without baked light there is nothing for the leaf lighting to read, so the general material steps in.
    let simple = style.leaf && key.contains(MeshPipelineKey::IRRADIANCE_VOLUME);
    let Some(fragment) = descriptor.fragment.as_mut().filter(|_| simple) else { return };
    fragment.shader_defs.push("LEAF_SIMPLE".into());
    if style.close { fragment.shader_defs.push("LEAF_DETAIL".into()); }
    if !has_prepass { fragment.shader_defs.push("LEAF_DISCARD".into()); }
}

impl MaterialExtension for PlantExtension {
    fn specialize(_: &MaterialExtensionPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>)
        -> Result<(), SpecializedMeshPipelineError> {
        prepare(key.bind_group_data, descriptor, key.mesh_key);
        Ok(())
    }
    fn vertex_shader() -> ShaderRef { "embedded://stillwood/shaders/wind_forward.wesl".into() }
    fn fragment_shader() -> ShaderRef { "embedded://stillwood/shaders/leaf.wesl".into() }
    fn prepass_vertex_shader() -> ShaderRef { "embedded://stillwood/shaders/wind_prepass.wesl".into() }
    fn prepass_fragment_shader() -> ShaderRef { "embedded://stillwood/shaders/leaf_prepass.wesl".into() }
}

impl MaterialExtension for CardExtension {
    fn specialize(_: &MaterialExtensionPipeline, descriptor: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>)
        -> Result<(), SpecializedMeshPipelineError> {
        prepare(Style { leaf: true, close: true, painted: key.bind_group_data.0 }, descriptor, key.mesh_key);
        if let Some(fragment) = &mut descriptor.fragment { fragment.shader_defs.push("LEAF_CARD".into()); }
        Ok(())
    }
    fn vertex_shader() -> ShaderRef { "embedded://stillwood/shaders/impostor_forward.wesl".into() }
    fn fragment_shader() -> ShaderRef { "embedded://stillwood/shaders/leaf.wesl".into() }
    fn prepass_vertex_shader() -> ShaderRef { "embedded://stillwood/shaders/impostor_prepass.wesl".into() }
    fn prepass_fragment_shader() -> ShaderRef { "embedded://stillwood/shaders/leaf_prepass.wesl".into() }
}

/// Hand settings and baked light to the shaders. Runs when either changes or a material is added.
pub(crate) fn apply_settings(
    (settings, light, weather): (Res<Settings>, Res<Light>, Option<Res<crate::weather::Weather>>),
    mut last: Local<Option<[f32; 3]>>,
    (mut new_plants, mut new_cards): (MessageReader<AssetEvent<PlantMaterial>>, MessageReader<AssetEvent<CardMaterial>>),
    (mut plants, mut cards): (ResMut<Assets<PlantMaterial>>, ResMut<Assets<CardMaterial>>),
) {
    // In steps, as every plant is told.
    let wind = settings.wind * weather.map_or(1.0, |w| (w.wind * 5.0).round() / 5.0);
    let now = Some([settings.near_fade, settings.bounce, wind]);
    let all = *last != now || light.is_changed();
    *last = now;
    let mut plant_ids: Vec<_> = new_plants.read().filter_map(|e| if let AssetEvent::Added { id } = e { Some(*id) } else { None }).collect();
    let mut card_ids: Vec<_> = new_cards.read().filter_map(|e| if let AssetEvent::Added { id } = e { Some(*id) } else { None }).collect();
    if all { (plant_ids, card_ids) = (plants.ids().collect(), cards.ids().collect()); }
    for id in plant_ids {
        let Some(mut m) = plants.get_mut(id) else { continue };
        let e = &mut m.extension;
        e.light.update(&settings, &light);
        e.params = Vec4::new(e.wind.sway * wind, e.wind.flutter * wind, e.wind.height, e.wind.speed);
    }
    for id in card_ids {
        if let Some(mut m) = cards.get_mut(id) { m.extension.light.update(&settings, &light); }
    }
}
