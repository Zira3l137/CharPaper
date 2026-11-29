// TAA, drawn by CharPaper rather than Bevy: Bevy's, with what a wallpaper wants from it. A
// wallpaper mostly stands still, which Bevy's makes little of:
//
// - The camera's jitter goes through 16 places in each pixel rather than 8, so a still edge
//   comes out of twice as many samples.
// - Each pixel keeps the plain average of as many frames as it has been still for, up to 64,
//   and fewer the more it moves, rather than a fixed share of 10% for whatever moves at all.
//   The character's breathing moves it a fraction of a pixel, and now keeps most of its
//   history; something that sweeps across the screen keeps no more than before.
// - The colors the history may hold widen as a pixel settles, so the dither's few frames
//   average out rather than being cut back to this frame's.
//
// Otherwise Bevy's, MIT or Apache-2.0 like CharPaper: the same inputs, prepasses, history
// textures and tonemapped blending (taa.wgsl).

use bevy::asset::embedded_asset;
use bevy::asset::load_embedded_asset;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::core_pipeline::prepass::MotionVectorPrepass;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::Core3d;
use bevy::core_pipeline::schedule::Core3dSystems;
use bevy::diagnostic::FrameCount;
use bevy::prelude::*;
use bevy::render::ExtractSchedule;
use bevy::render::MainWorld;
use bevy::render::Render;
use bevy::render::RenderApp;
use bevy::render::RenderStartup;
use bevy::render::RenderSystems;
use bevy::render::camera::ExtractedCamera;
use bevy::render::camera::MipBias;
use bevy::render::camera::TemporalJitter;
use bevy::render::render_resource::binding_types::sampler;
use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::binding_types::texture_depth_2d;
use bevy::render::render_resource::*;
use bevy::render::renderer::RenderContext;
use bevy::render::renderer::RenderDevice;
use bevy::render::renderer::ViewQuery;
use bevy::render::sync_component::SyncComponent;
use bevy::render::sync_component::SyncComponentPlugin;
use bevy::render::sync_world::RenderEntity;
use bevy::render::texture::CachedTexture;
use bevy::render::texture::TextureCache;
use bevy::render::view::ExtractedView;
use bevy::render::view::Msaa;
use bevy::render::view::ViewTarget;
use bevy::shader::Shader;
use bevy::shader::ShaderDefVal;

// How many places the jitter goes through.
const JITTER_PLACES: u32 = 16;

pub(crate) struct TaaPlugin;

impl Plugin for TaaPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "taa.wgsl");
        app.add_plugins(SyncComponentPlugin::<SceneTaa>::default());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<SpecializedRenderPipelines<TaaPipeline>>()
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(ExtractSchedule, extract_taa)
            .add_systems(
                Render,
                (
                    jitter.in_set(RenderSystems::PrepareViews),
                    prepare_pipelines.in_set(RenderSystems::Prepare),
                    prepare_history.in_set(RenderSystems::PrepareResources),
                ),
            )
            // Where Bevy's would run, after it, which does nothing for these cameras.
            .add_systems(
                Core3d,
                draw_taa
                    .in_set(Core3dSystems::EarlyPostProcess)
                    .after(bevy::anti_alias::taa::temporal_anti_alias),
            );
    }
}

// On a scene camera while it smooths with TAA. Needs MSAA off. `reset` throws the frames
// before away, for when they no longer show what the camera sees: set on a cut, and cleared
// once the render world has it.
#[derive(Component, Clone)]
#[require(TemporalJitter, MipBias, DepthPrepass, MotionVectorPrepass)]
pub(crate) struct SceneTaa {
    pub reset: bool,
}

impl Default for SceneTaa {
    fn default() -> Self {
        Self { reset: true }
    }
}

impl SyncComponent for SceneTaa {
    type Target = (Self, TaaHistory, TaaPipelineId);
}

fn extract_taa(mut commands: Commands, mut main_world: ResMut<MainWorld>) {
    let mut cameras = main_world.query::<(RenderEntity, &Camera, Option<&mut SceneTaa>)>();
    for (entity, camera, taa) in cameras.iter_mut(&mut main_world) {
        let Ok(mut render) = commands.get_entity(entity) else {
            continue;
        };
        match taa {
            Some(mut taa) if camera.is_active => {
                render.insert(taa.clone());
                taa.reset = false;
            }
            _ => {
                render.remove::<(SceneTaa, TaaHistory, TaaPipelineId)>();
            }
        }
    }
}

// Halton (2, 3), from its second point, as its first is the pixel's corner; centered on the
// pixel.
fn jitter(frame: Res<FrameCount>, mut cameras: Query<&mut TemporalJitter, With<SceneTaa>>) {
    let index = frame.0 % JITTER_PLACES + 1;
    let offset = Vec2::new(halton(index, 2), halton(index, 3)) - 0.5;
    for mut jitter in &mut cameras {
        jitter.offset = offset;
    }
}

fn halton(mut index: u32, base: u32) -> f32 {
    let (mut fraction, mut result) = (1.0, 0.0);
    while index > 0 {
        fraction /= base as f32;
        result += fraction * (index % base) as f32;
        index /= base;
    }
    result
}

#[derive(Resource)]
struct TaaPipeline {
    layout: BindGroupLayoutDescriptor,
    nearest: Sampler,
    linear: Sampler,
    vertex: VertexState,
    shader: Handle<Shader>,
}

fn init_pipeline(
    mut commands: Commands,
    device: Res<RenderDevice>,
    fullscreen: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    let filterable = || texture_2d(TextureSampleType::Float { filterable: true });
    let layout = BindGroupLayoutDescriptor::new(
        "charpaper_taa",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                // This frame, the history, the motion vectors and the depth.
                filterable(),
                filterable(),
                filterable(),
                texture_depth_2d(),
                sampler(SamplerBindingType::NonFiltering),
                sampler(SamplerBindingType::Filtering),
            ),
        ),
    );
    let sampler_with = |label, filter| {
        device.create_sampler(&SamplerDescriptor {
            label: Some(label),
            mag_filter: filter,
            min_filter: filter,
            ..default()
        })
    };
    commands.insert_resource(TaaPipeline {
        layout,
        nearest: sampler_with("charpaper_taa_nearest", FilterMode::Nearest),
        linear: sampler_with("charpaper_taa_linear", FilterMode::Linear),
        vertex: fullscreen.to_vertex_state(),
        shader: load_embedded_asset!(asset_server.as_ref(), "taa.wgsl"),
    });
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct TaaKey {
    target_format: TextureFormat,
    tonemap: bool,
    reset: bool,
}

impl SpecializedRenderPipeline for TaaPipeline {
    type Key = TaaKey;

    fn specialize(&self, key: Self::Key) -> RenderPipelineDescriptor {
        let mut shader_defs: Vec<ShaderDefVal> = Vec::new();
        if key.tonemap {
            shader_defs.push("TONEMAP".into());
        }
        if key.reset {
            shader_defs.push("RESET".into());
        }
        let target = ColorTargetState {
            format: key.target_format,
            blend: None,
            write_mask: ColorWrites::ALL,
        };
        RenderPipelineDescriptor {
            label: Some("charpaper_taa".into()),
            layout: vec![self.layout.clone()],
            vertex: self.vertex.clone(),
            fragment: Some(FragmentState {
                shader: self.shader.clone(),
                shader_defs,
                entry_point: Some("taa".into()),
                // The picture, and the history the next frame reads.
                targets: vec![Some(target.clone()), Some(target)],
            }),
            ..default()
        }
    }
}

#[derive(Component)]
pub(crate) struct TaaPipelineId(CachedRenderPipelineId);

// The reset pipeline only runs for a frame, and the other one is needed the frame after, so
// both are asked for at once.
fn prepare_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipelines: ResMut<SpecializedRenderPipelines<TaaPipeline>>,
    pipeline: Res<TaaPipeline>,
    cameras: Query<(Entity, &ExtractedCamera, &ExtractedView, &SceneTaa)>,
) {
    for (entity, camera, view, taa) in &cameras {
        let key = |reset| TaaKey { target_format: view.target_format, tonemap: camera.hdr, reset };
        let id = pipelines.specialize(&pipeline_cache, &pipeline, key(taa.reset));
        if taa.reset {
            pipelines.specialize(&pipeline_cache, &pipeline, key(false));
        }
        commands.entity(entity).insert(TaaPipelineId(id));
    }
}

// Two textures that take turns: one is read as the frames before, the other written for the
// next frame.
#[derive(Component)]
pub(crate) struct TaaHistory {
    write: CachedTexture,
    read: CachedTexture,
}

fn prepare_history(
    mut commands: Commands,
    mut textures: ResMut<TextureCache>,
    device: Res<RenderDevice>,
    frame: Res<FrameCount>,
    cameras: Query<(Entity, &ExtractedView, &ExtractedCamera), With<SceneTaa>>,
) {
    for (entity, view, camera) in &cameras {
        let Some(size) = camera.physical_target_size else {
            continue;
        };
        let mut texture = |label| {
            textures.get(
                &device,
                TextureDescriptor {
                    label: Some(label),
                    size: Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: view.target_format,
                    usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                },
            )
        };
        let (one, two) = (texture("charpaper_taa_history_1"), texture("charpaper_taa_history_2"));
        let history = match frame.0.is_multiple_of(2) {
            true => TaaHistory { write: one, read: two },
            false => TaaHistory { write: two, read: one },
        };
        commands.entity(entity).insert(history);
    }
}

fn draw_taa(
    view: ViewQuery<(
        &ExtractedCamera,
        &ViewTarget,
        &TaaHistory,
        &ViewPrepassTextures,
        &TaaPipelineId,
        &Msaa,
    )>,
    pipeline: Option<Res<TaaPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (camera, target, history, prepass, id, msaa) = view.into_inner();
    if *msaa != Msaa::Off {
        return;
    }
    let (Some(pipeline), Some(render_pipeline), Some(motion), Some(depth)) = (
        pipeline,
        pipeline_cache.get_render_pipeline(id.0),
        &prepass.motion_vectors,
        &prepass.depth,
    ) else {
        return;
    };
    let device = ctx.render_device().clone();
    let post_process = target.post_process_write();
    let bind_group = device.create_bind_group(
        "charpaper_taa",
        &pipeline_cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((
            post_process.source,
            &history.read.default_view,
            &motion.texture.default_view,
            &depth.texture.default_view,
            &pipeline.nearest,
            &pipeline.linear,
        )),
    );
    let attachment = |view| {
        Some(RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })
    };
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("charpaper_taa"),
        color_attachments: &[
            attachment(post_process.destination),
            attachment(&history.write.default_view),
        ],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(render_pipeline);
    pass.set_bind_group(0, &bind_group, &[]);
    if let Some(viewport) = &camera.viewport {
        let (position, size) =
            (viewport.physical_position.as_vec2(), viewport.physical_size.as_vec2());
        pass.set_viewport(
            position.x,
            position.y,
            size.x,
            size.y,
            viewport.depth.start,
            viewport.depth.end,
        );
    }
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halton_spreads_over_the_pixel() {
        assert_eq!(halton(1, 2), 0.5);
        assert_eq!(halton(2, 2), 0.25);
        assert!((halton(1, 3) - 1.0 / 3.0).abs() < 1e-6);
        let places: Vec<Vec2> =
            (1..=JITTER_PLACES).map(|i| Vec2::new(halton(i, 2), halton(i, 3)) - 0.5).collect();
        assert!(places.iter().all(|p| p.abs().max_element() < 0.5));
        let mean = places.iter().sum::<Vec2>() / JITTER_PLACES as f32;
        assert!(mean.abs().max_element() < 0.05);
    }
}
