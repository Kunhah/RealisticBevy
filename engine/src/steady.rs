//! The last step against flickering leaves, see `steady.wesl`. Works together with multisampling, on single frames.
use bevy::{
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d, tonemapping::tonemapping},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        diagnostic::RecordDiagnostics,
        extract_component::{ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin, UniformComponentPlugin},
        render_resource::{binding_types::{sampler, texture_2d, uniform_buffer}, *},
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::ViewTarget,
    },
};

/// Settings on the camera. `x` is the share each direct neighbour contributes to a pixel.
#[derive(Component, Default, Clone, Copy, ExtractComponent, ShaderType)]
#[extract_app(RenderApp)]
pub struct Steady {
    pub strength: Vec4,
}
impl Steady {
    /// With a softness of 1, measured with `tools/motion.py`: the least flicker without falling below the detail of the ideal picture.
    pub fn new(msaa: Msaa, softness: f32) -> Self {
        Self { strength: Vec4::splat(softness * if msaa.samples() >= 4 { 0.045 } else { 0.06 }) }
    }
}

pub struct SteadyPlugin;
impl Plugin for SteadyPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ExtractComponentPlugin::<Steady>::default(), UniformComponentPlugin::<Steady>::default()));
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.add_systems(RenderStartup, prepare)
            .add_systems(Core3d, draw.after(tonemapping).in_set(Core3dSystems::PostProcess));
    }
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    id: CachedRenderPipelineId,
}

fn prepare(mut commands: Commands, device: Res<RenderDevice>, assets: Res<AssetServer>, screen: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new("steady", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (
        texture_2d(TextureSampleType::Float { filterable: true }),
        sampler(SamplerBindingType::Filtering),
        uniform_buffer::<Steady>(true),
    )));
    let sampler = device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..default() });
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("steady".into()),
        layout: vec![layout.clone()],
        vertex: screen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load("embedded://stillwood/shaders/steady.wesl"),
            targets: vec![Some(ColorTargetState { format: TextureFormat::Rgba16Float, blend: None, write_mask: ColorWrites::ALL })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(Pipeline { layout, sampler, id });
}

fn draw(
    // Bevy keeps the index after the component is gone, so ask for both.
    view: ViewQuery<(&ViewTarget, &DynamicUniformIndex<Steady>), With<Steady>>,
    (pipeline, cache, device, settings): (Res<Pipeline>, Res<PipelineCache>, Res<RenderDevice>, Res<ComponentUniforms<Steady>>),
    mut ctx: RenderContext,
) {
    let (target, index) = view.into_inner();
    let (Some(ready), Some(uniform)) = (cache.get_render_pipeline(pipeline.id), settings.uniforms().binding()) else { return };
    let post = target.post_process_write();
    let group = device.create_bind_group("steady", &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((post.source, &pipeline.sampler, uniform)));
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("steady"),
        color_attachments: &[Some(RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None, ops: Operations::default() })],
        depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "steady");
    pass.set_pipeline(ready);
    pass.set_bind_group(0, &group, &[index.index()]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}
