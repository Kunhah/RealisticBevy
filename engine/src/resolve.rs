//! Blends the samples of multisampled pixels by what the eye will see, see `resolve.wesl`. Replaces the plain
//! average Bevy has already made. This needs the patched `bevy_render`, see `vendor/README.md`; with the original it
//! does nothing.
use crate::steady::Steady;
use bevy::{
    core_pipeline::{Core3dSystems, FullscreenShader, schedule::Core3d},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        diagnostic::RecordDiagnostics,
        render_resource::{binding_types::{texture_2d_multisampled, texture_depth_2d_multisampled}, *},
        renderer::{RenderContext, RenderDevice, ViewQuery},
        view::{ViewDepthStencilTexture, ViewTarget},
    },
};

/// The haze must come after this.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Resolve;

pub struct ResolvePlugin;
impl Plugin for ResolvePlugin {
    fn build(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.add_systems(RenderStartup, prepare)
            .add_systems(Core3d, draw.in_set(Resolve).after(Core3dSystems::MainPass).before(Core3dSystems::EarlyPostProcess));
    }
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    id: CachedRenderPipelineId,
}

fn prepare(mut commands: Commands, assets: Res<AssetServer>, screen: Res<FullscreenShader>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new("resolve", &BindGroupLayoutEntries::sequential(
        ShaderStages::FRAGMENT, (texture_2d_multisampled(TextureSampleType::Float { filterable: false }), texture_depth_2d_multisampled()),
    ));
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("resolve".into()),
        layout: vec![layout.clone()],
        vertex: screen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load("embedded://stillwood/shaders/resolve.wesl"),
            targets: vec![Some(ColorTargetState { format: TextureFormat::Rgba16Float, blend: None, write_mask: ColorWrites::ALL })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(Pipeline { layout, id });
}

fn draw(
    view: ViewQuery<(&ViewTarget, &ViewDepthStencilTexture), With<Steady>>,
    (pipeline, cache, device): (Res<Pipeline>, Res<PipelineCache>, Res<RenderDevice>),
    mut ctx: RenderContext,
) {
    let (target, depth) = view.into_inner();
    if !target.sampled_main_texture().is_some_and(|t| t.usage().contains(TextureUsages::TEXTURE_BINDING)) { return; }
    // There are no samples without multisampling.
    let (Some(ready), Some(samples), Some(depth)) = (cache.get_render_pipeline(pipeline.id), target.sampled_main_texture_view(), depth.attachment.depth_stencil_views().depth_only_view()) else { return };
    let group = device.create_bind_group("resolve", &cache.get_bind_group_layout(&pipeline.layout), &BindGroupEntries::sequential((samples, depth)));
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("resolve"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: target.main_texture_view(), depth_slice: None, resolve_target: None, ops: Operations::default(),
        })],
        depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
    });
    let span = diagnostics.pass_span(&mut pass, "resolve");
    pass.set_pipeline(ready);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
    span.end(&mut pass);
}
