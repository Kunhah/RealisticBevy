//! Ground haze with sun shafts, drawn in one pass from sunlight baked by `bake.rs`.
use crate::{bake::Light, camera::{EngineCamera, Sun}, settings::Settings};
use bevy::{
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    light::light_consts::lux,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        diagnostic::RecordDiagnostics,
        extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_resource::{binding_types::{sampler, texture_3d, texture_depth_2d, texture_depth_2d_multisampled, uniform_buffer}, *},
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        view::{ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset, ViewUniforms},
    },
};

/// The look of the haze. `Settings::haze` scales the density.
#[derive(Resource, Clone, Debug)]
pub struct Air {
    /// Share of light lost per metre at the ground.
    pub density: f32,
    /// How quickly it thins with height, per metre.
    pub falloff: f32,
    pub color: Vec3,
    /// From 0, light scattered evenly, to 1, light only around the sun.
    pub glow: f32,
    /// Light scattered in from the sky, in the unit of illuminance.
    pub sky: Vec3,
    /// Farthest distance in metres.
    pub reach: f32,
}
impl Default for Air {
    fn default() -> Self { Self { density: 0.0038, falloff: 0.118, color: Vec3::new(0.92, 0.95, 1.0) * 0.62, glow: 0.72, sky: Vec3::ZERO, reach: 110.0 } }
}

/// Put on the camera by `apply`. Layout documented in `haze.wesl`.
#[derive(Component, Default, Clone, Copy, PartialEq, ExtractComponent, ShaderType)]
#[extract_app(RenderApp)]
pub struct Haze {
    pub sun: Vec4,
    pub toward: Vec4,
    pub sky: Vec4,
    pub corner: Vec4,
    pub size: Vec4,
    pub march: Vec4,
    pub clouds: Vec4,
}

/// The baked share of sunlight reaching each point.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct Sunlit(pub Handle<Image>);

pub struct HazePlugin;
impl Plugin for HazePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<Haze>::default(),
            UniformComponentPlugin::<Haze>::default(),
            ExtractResourcePlugin::<Sunlit>::default(),
        ));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.add_systems(RenderStartup, prepare)
            .add_systems(Core3d, draw.after(Core3dSystems::MainPass).after(crate::resolve::Resolve).before(Core3dSystems::EarlyPostProcess));
    }
}

/// Keep the camera's haze in step with settings, sun and bake.
pub(crate) fn apply(
    mut commands: Commands,
    (settings, air, light, weather): (Res<Settings>, Res<Air>, Res<Light>, Option<Res<crate::weather::Weather>>),
    sun: Option<Single<&Sun>>,
    cameras: Query<(Entity, Option<&Haze>, Has<crate::camera::Flat>), With<EngineCamera>>,
) {
    let weather = weather.map(|w| w.clone()).unwrap_or_default();
    let haze = sun.filter(|_| light.usable && (settings.haze > 0.0 || weather.clouds > 0.0)).map(|sun| Haze {
        sun: (light.sun * lux::RAW_SUNLIGHT * settings.sun * air.color * weather.sunlight()).extend(0.0),
        toward: sun.toward().extend(air.glow),
        sky: air.sky.extend(0.0),
        corner: light.corner.extend(air.density * settings.haze),
        size: light.size.extend(air.falloff),
        march: Vec4::new(settings.haze_steps as f32, air.reach, 0.0, 0.0),
        clouds: Vec4::new(weather.clouds, weather.flash, weather.drift.x, weather.drift.y),
    });
    for (e, old, flat) in &cameras {
        match haze.filter(|_| !flat) {
            Some(h) if old != Some(&h) => { commands.entity(e).insert(h); }
            None if old.is_some() => { commands.entity(e).remove::<Haze>(); }
            _ => {}
        }
    }
}

#[derive(Resource)]
struct Pipeline {
    sampler: Sampler,
    /// For one depth sample per pixel, and for several.
    variants: [(BindGroupLayoutDescriptor, CachedRenderPipelineId); 2],
}

fn prepare(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>, screen: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let variants = [false, true].map(|msaa| {
        let depth = if msaa { texture_depth_2d_multisampled() } else { texture_depth_2d() };
        let layout = BindGroupLayoutDescriptor::new("haze", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (
            uniform_buffer::<ViewUniform>(true),
            uniform_buffer::<Haze>(true),
            depth,
            texture_3d(TextureSampleType::Float { filterable: true }),
            sampler(SamplerBindingType::Filtering),
        )));
        let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some("haze".into()),
            layout: vec![layout.clone()],
            vertex: screen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: assets.load("embedded://stillwood/shaders/haze.wesl"),
                shader_defs: if msaa { vec!["HAZE_MSAA".into()] } else { vec![] },
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba16Float,
                    // Add scattered light and dim what lies behind; the target's own alpha stays.
                    blend: Some(BlendState {
                        color: BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::SrcAlpha, operation: BlendOperation::Add },
                        alpha: BlendComponent { src_factor: BlendFactor::Zero, dst_factor: BlendFactor::One, operation: BlendOperation::Add },
                    }),
                    write_mask: ColorWrites::ALL,
                })],
                ..default()
            }),
            ..default()
        });
        (layout, id)
    });
    let sampler = device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() });
    commands.insert_resource(Pipeline { sampler, variants });
}

fn draw(
    view: ViewQuery<(&ViewTarget, &Msaa, &ViewDepthStencilTexture, &ViewUniformOffset, &DynamicUniformIndex<Haze>), With<Haze>>,
    (pipeline, cache, device): (Res<Pipeline>, Res<PipelineCache>, Res<RenderDevice>),
    (views, settings, images): (Res<ViewUniforms>, Res<ComponentUniforms<Haze>>, Res<RenderAssets<GpuImage>>),
    sunlit: Option<Res<Sunlit>>,
    mut ctx: RenderContext,
) {
    let (target, msaa, depth, offset, index) = view.into_inner();
    let (layout, id) = &pipeline.variants[(msaa.samples() > 1) as usize];
    let (Some(ready), Some(view_data), Some(haze_data), Some(depth), Some(light)) = (
        cache.get_render_pipeline(*id), views.uniforms.binding(), settings.uniforms().binding(),
        depth.attachment.depth_stencil_views().depth_only_view(), sunlit.and_then(|s| images.get(&s.0)),
    ) else { return };
    let group = device.create_bind_group("haze", &cache.get_bind_group_layout(layout),
        &BindGroupEntries::sequential((view_data, haze_data, depth, &light.texture_view, &pipeline.sampler)));

    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("haze"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target.main_texture_view(), depth_slice: None, resolve_target: None,
            ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
        })],
        depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "haze");
    pass.set_pipeline(ready);
    pass.set_bind_group(0, &group, &[offset.offset, index.index()]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}
