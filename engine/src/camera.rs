//! The camera and the sun. Both follow `Settings`.
use crate::{model::SHADOW_LAYER, settings::{AntiAliasing, Settings}, steady::Steady, toon::Style};
use bevy::{
    anti_alias::{contrast_adaptive_sharpening::ContrastAdaptiveSharpening, smaa::Smaa, taa::TemporalAntiAliasing},
    camera::{Exposure, ScalingMode, visibility::RenderLayers},
    core_pipeline::{prepass::{DepthPrepass, MotionVectorPrepass}, tonemapping::{DebandDither, Tonemapping}},
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfigBuilder, DirectionalLightShadowMap, EnvironmentMapLight, ShadowFilteringMethod,
        SunDisk, atmosphere::ScatteringMedium, light_consts::lux,
    },
    pbr::{AtmosphereSettings, ContactShadows},
    post_process::{bloom::Bloom, dof::{DepthOfField, DepthOfFieldMode}, effect_stack::Vignette},
    prelude::*,
    render::{camera::{MipBias, TemporalJitter}, render_resource::TextureUsages, view::{ColorGrading, ColorGradingGlobal, ColorGradingSection}},
    time::Real,
    window::{PresentMode, PrimaryWindow},
};

/// Spawn this with a `Transform`. The engine adds the rest.
#[derive(Component, Clone, Copy, Debug)]
#[require(Camera3d, Transform)]
pub struct EngineCamera {
    /// Distance in metres that is sharp while depth of field is on.
    pub focus: f32,
}
impl Default for EngineCamera {
    fn default() -> Self { Self { focus: 9.0 } }
}

/// On the camera of a 2D level: it looks straight at the plane of X and Y, everything keeps its size at any depth, and
/// colours are shown as they were drawn. Without it, the camera is back to depth and daylight.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Flat {
    /// How much is seen from top to bottom.
    pub height: f32,
    pub background: Color,
    /// Bright things shine beyond their edges.
    pub bloom: f32,
}
impl Default for Flat { fn default() -> Self { Self { height: 12.0, background: Color::BLACK, bloom: 0.0 } } }

/// Spawn one of these. It brings the sunlight, its shadows and the sky.
#[derive(Component, Reflect, Clone, Copy, Debug)]
#[reflect(Component, Default)]
pub struct Sun {
    /// From the scene toward the sun. Any length.
    pub direction: Vec3,
}
impl Sun {
    pub fn toward(&self) -> Vec3 { self.direction.normalize_or(Vec3::Y) }
    /// The turn the engine gives it.
    pub fn pose(&self) -> Transform { Transform::default().looking_to(-self.toward(), if self.toward().y > 0.999 { Vec3::X } else { Vec3::Y }) }
}
impl Default for Sun {
    fn default() -> Self { Self { direction: Vec3::new(-0.55, 0.50, -0.80) } }
}

pub(crate) fn set_up_camera(mut commands: Commands, style: Res<Style>, mut unflat: RemovedComponents<Flat>, mut cameras: Query<(Entity, &mut EngineCamera, &mut Camera)>) {
    let new: Vec<Entity> = cameras.iter_mut().filter(|c| c.1.is_added()).map(|c| c.0).collect();
    let back: Vec<Entity> = unflat.read().filter(|e| cameras.contains(*e)).collect();
    for e in &back { if let Ok((_, mut c, mut camera)) = cameras.get_mut(*e) { c.set_changed(); camera.clear_color = ClearColorConfig::Default; } }
    for e in new.into_iter().chain(back) {
        commands.entity(e).insert((
            Camera3d {
                // The haze pass reads depth.
                depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING).into(),
                ..default()
            },
            // Foliage relies on the prepass to shade each pixel once.
            DepthPrepass, DebandDither::Enabled,
        ));
        match *style {
            Style::Photo => commands.entity(e).insert((AtmosphereSettings::default(), AtmosphereEnvironmentMapLight { intensity: 0.75, ..default() }, Tonemapping::AgX)),
            // Drawn colours are final, apart from the menu's contrast and saturation.
            Style::Anime => commands.entity(e).insert(Tonemapping::Linear),
        };
    }
}

pub(crate) fn apply_to_camera(
    mut commands: Commands,
    (settings, style): (Res<Settings>, Res<Style>),
    mut cameras: Query<(Entity, Ref<EngineCamera>, Option<Ref<Flat>>, &mut Camera)>,
) {
    let s = &*settings;
    for (id, camera, flat, mut view) in &mut cameras {
        if !settings.is_changed() && !camera.is_changed() && !flat.as_ref().is_some_and(|f| f.is_changed()) { continue; }
        let msaa = s.msaa();
        if let Some(flat) = flat {
            view.clear_color = ClearColorConfig::Custom(flat.background);
            let mut e = commands.entity(id);
            e.insert((
                msaa, Exposure { ev100: 9.7 }, ColorGrading::default(), Tonemapping::None, DebandDither::Disabled,
                Projection::Orthographic(OrthographicProjection { near: 0.1, far: 400.0, scaling_mode: ScalingMode::FixedVertical { viewport_height: flat.height.max(0.01) }, ..OrthographicProjection::default_3d() }),
            ));
            if flat.bloom > 0.0 { e.insert(Bloom { intensity: flat.bloom, ..Bloom::NATURAL }); } else { e.remove::<Bloom>(); }
            e.remove::<(Steady, Smaa, ContrastAdaptiveSharpening, Vignette, ContactShadows, DepthOfField)>();
            e.remove::<(TemporalAntiAliasing, TemporalJitter, MipBias, MotionVectorPrepass)>();
            e.remove::<(AtmosphereSettings, AtmosphereEnvironmentMapLight, EnvironmentMapLight)>();
            continue;
        }
        // The defaults bring photographic light to life. Drawn colours start out finished, so there they mean no change.
        let usual = Settings::default();
        let (warmth, saturation, contrast, vignette) = match *style {
            Style::Photo => (0.02, s.saturation, s.contrast, s.vignette),
            Style::Anime => (0.0, s.saturation / usual.saturation, s.contrast / usual.contrast, s.vignette * 0.5),
        };
        let mut e = commands.entity(id);
        e.insert((
            msaa,
            Projection::Perspective(PerspectiveProjection { fov: s.field_of_view.to_radians(), near: 0.05, ..default() }),
            Exposure { ev100: s.exposure },
            ColorGrading {
                global: ColorGradingGlobal { temperature: warmth, post_saturation: saturation, ..default() },
                midtones: ColorGradingSection { contrast, ..default() },
                ..default()
            },
            if s.anti_aliasing == AntiAliasing::Taa { ShadowFilteringMethod::Temporal } else { ShadowFilteringMethod::Gaussian },
        ));
        macro_rules! only_if {
            ($on:expr, $type:ty, $new:expr) => { if $on { e.insert($new); } else { e.remove::<$type>(); } };
        }
        only_if!(s.anti_aliasing == AntiAliasing::Filter, Steady, Steady::new(msaa, s.softness));
        only_if!(s.anti_aliasing == AntiAliasing::Smaa, Smaa, Smaa::default());
        only_if!(s.anti_aliasing == AntiAliasing::Taa, ContrastAdaptiveSharpening, ContrastAdaptiveSharpening { sharpening_strength: 0.35, ..default() });
        if s.anti_aliasing == AntiAliasing::Taa { e.insert_if_new(TemporalAntiAliasing::default()); } else {
            // Along with what it brought, except for the depth prepass, which stays in use.
            e.remove::<(TemporalAntiAliasing, TemporalJitter, MipBias, MotionVectorPrepass)>();
        }
        only_if!(s.bloom > 0.0, Bloom, Bloom { intensity: s.bloom, ..Bloom::NATURAL });
        only_if!(vignette > 0.0, Vignette, Vignette { intensity: vignette, ..default() });
        only_if!(s.contact_shadows && s.shadows, ContactShadows, ContactShadows { linear_steps: 12, thickness: 0.05, length: 0.18 });
        only_if!(s.depth_of_field, DepthOfField, DepthOfField { mode: DepthOfFieldMode::Bokeh, focal_distance: camera.focus, aperture_f_stops: 1.2, max_depth: 60.0, ..default() });
    }
}

pub(crate) fn apply_to_window(settings: Res<Settings>, window: Option<Single<&mut Window, With<PrimaryWindow>>>) {
    let Some(mut window) = window else { return };
    let mode = if settings.vsync { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync };
    if window.present_mode != mode { window.present_mode = mode; }
}

pub(crate) fn apply_to_sun(
    mut commands: Commands,
    (settings, style): (Res<Settings>, Res<Style>),
    suns: Query<(Entity, Ref<Sun>)>,
    mut mediums: ResMut<Assets<ScatteringMedium>>,
    sky: Query<(), With<Atmosphere>>,
) {
    let s = &*settings;
    for (id, sun) in &suns {
        if !settings.is_changed() && !sun.is_changed() { continue; }
        if sun.is_added() && sky.is_empty() && *style == Style::Photo { commands.spawn(Atmosphere::earth(mediums.add(ScatteringMedium::earth(256, 256)))); }
        commands.insert_resource(DirectionalLightShadowMap { size: s.shadow_map as usize });
        commands.entity(id).insert((
            DirectionalLight {
                illuminance: lux::RAW_SUNLIGHT * s.sun,
                shadow_maps_enabled: s.shadows,
                contact_shadows_enabled: s.contact_shadows && s.shadows,
                soft_shadow_size: s.soft_shadows.then_some(4.0),
                shadow_normal_bias: 1.2,
                ..default()
            },
            sun.pose(),
            CascadeShadowConfigBuilder {
                num_cascades: s.cascades as usize,
                minimum_distance: 0.1,
                maximum_distance: s.shadow_distance,
                first_cascade_far_bound: 6.0,
                overlap_proportion: 0.2,
            }.build(),
            SunDisk::EARTH,
            RenderLayers::from_layers(&[0, SHADOW_LAYER]),
        ));
    }
}

/// Sky reflections only change with the sun, but Bevy would redo them every frame. Let them settle, then keep them.
pub(crate) fn freeze_sky_light(
    mut commands: Commands,
    camera: Query<(Entity, &EnvironmentMapLight), (With<AtmosphereEnvironmentMapLight>, With<EngineCamera>, Without<Flat>)>,
    frozen: Query<Entity, (With<EngineCamera>, Without<AtmosphereEnvironmentMapLight>, Without<Flat>)>,
    (suns, settings, style, time, compiling): (Query<Ref<Sun>>, Res<Settings>, Res<Style>, Res<Time<Real>>, Res<crate::capture::Compiling>),
    (mut frames, mut seconds, mut strength): (Local<u32>, Local<f32>, Local<f32>),
) {
    if *style == Style::Anime { return; }
    if suns.iter().any(|s| s.is_changed()) || *strength != settings.sun {
        (*frames, *seconds, *strength) = (0, 0.0, settings.sun);
        for e in &frozen { commands.entity(e).insert(AtmosphereEnvironmentMapLight { intensity: 0.75, ..default() }); }
        return;
    }
    // The generating shaders compile in the background first. Kept too early, the reflection would stay black.
    if !compiling.is_done() { return; }
    *frames += 1;
    *seconds += time.delta_secs();
    if *frames < 60 || *seconds < 3.0 { return; }
    for (e, light) in &camera {
        // Removing the generator also removes its result, so put that back.
        commands.entity(e).remove::<AtmosphereEnvironmentMapLight>().insert(light.clone());
    }
}
