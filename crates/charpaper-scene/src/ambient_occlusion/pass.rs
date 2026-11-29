// Bevy's three compute passes (MIT or Apache-2.0), then one that lays the result over the
// picture, after the main pass and before strokes and fog, so fog in front stays as light as
// it is:
//
// 1. preprocess_depth: the prepass's depth, and four smaller copies of it, for samples far
//    from the pixel to read fewer texels.
// 2. ssao: how much of each pixel the surfaces around it hide, by the GTAO-style visibility
//    bitmasks Bevy's uses, and how sharply the depth changes around it.
// 3. spatial_denoise: the noisy result blurred within each surface, not across edges.
// 4. apply: the picture multiplied by it.
//
// Under MSAA the first two read the first sample of each pixel of the prepass. Textures come
// from Bevy's texture cache, which hands the same ones back while their size stays the same.

use bevy::asset::embedded_asset;
use bevy::asset::load_embedded_asset;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::schedule::Core3d;
use bevy::core_pipeline::schedule::Core3dSystems;
use bevy::prelude::*;
use bevy::render::GpuResourceAppExt;
use bevy::render::Render;
use bevy::render::RenderApp;
use bevy::render::RenderStartup;
use bevy::render::RenderSystems;
use bevy::render::camera::ExtractedCamera;
use bevy::render::camera::TemporalJitter;
use bevy::render::globals::GlobalsBuffer;
use bevy::render::globals::GlobalsUniform;
use bevy::render::render_resource::binding_types::sampler;
use bevy::render::render_resource::binding_types::texture_2d;
use bevy::render::render_resource::binding_types::texture_2d_multisampled;
use bevy::render::render_resource::binding_types::texture_depth_2d;
use bevy::render::render_resource::binding_types::texture_depth_2d_multisampled;
use bevy::render::render_resource::binding_types::texture_storage_2d;
use bevy::render::render_resource::binding_types::uniform_buffer;
use bevy::render::render_resource::*;
use bevy::render::renderer::RenderAdapter;
use bevy::render::renderer::RenderContext;
use bevy::render::renderer::RenderDevice;
use bevy::render::renderer::RenderQueue;
use bevy::render::renderer::ViewQuery;
use bevy::render::texture::CachedTexture;
use bevy::render::texture::TextureCache;
use bevy::render::view::ExtractedView;
use bevy::render::view::Msaa;
use bevy::render::view::ViewTarget;
use bevy::render::view::ViewUniform;
use bevy::render::view::ViewUniformOffset;
use bevy::render::view::ViewUniforms;
use bevy::shader::Shader;
use bevy::shader::ShaderDefVal;

use super::SceneAmbientOcclusion;
use crate::fog::FogPass;

const HILBERT_WIDTH: u16 = 64;
const DEPTH_MIPS: u32 = 5;

pub(super) struct AmbientOcclusionPassPlugin;

impl Plugin for AmbientOcclusionPassPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "preprocess_depth.wgsl");
        embedded_asset!(app, "ssao.wgsl");
        embedded_asset!(app, "spatial_denoise.wgsl");
        embedded_asset!(app, "apply.wgsl");
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_gpu_resource::<SpecializedComputePipelines<AoPipelines>>()
            .init_gpu_resource::<SpecializedRenderPipelines<AoPipelines>>()
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(
                Render,
                (
                    prepare_pipelines.in_set(RenderSystems::Prepare),
                    prepare_textures.in_set(RenderSystems::PrepareResources),
                    prepare_bind_groups.in_set(RenderSystems::PrepareBindGroups),
                ),
            )
            .add_systems(
                Core3d,
                draw_ambient_occlusion
                    .after(Core3dSystems::MainPass)
                    .before(FogPass)
                    .before(Core3dSystems::EarlyPostProcess),
            );
    }
}

#[derive(Resource)]
struct AoPipelines {
    // Without and with MSAA, where the prepass is read.
    preprocess: [CachedComputePipelineId; 2],
    denoise: CachedComputePipelineId,

    common_layout: BindGroupLayoutDescriptor,
    preprocess_layouts: [BindGroupLayoutDescriptor; 2],
    ssao_layouts: [BindGroupLayoutDescriptor; 2],
    denoise_layout: BindGroupLayoutDescriptor,
    apply_layout: BindGroupLayoutDescriptor,

    hilbert_index_lut: TextureView,
    point_clamp: Sampler,
    linear_clamp: Sampler,

    ssao_shader: Handle<Shader>,
    apply_shader: Handle<Shader>,
    vertex: VertexState,
    // R16Float where it can be written from a compute shader, else R32Float.
    depth_format: TextureFormat,
}

fn init_pipelines(
    mut commands: Commands,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    adapter: Res<RenderAdapter>,
    pipeline_cache: Res<PipelineCache>,
    fullscreen: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
) {
    let depth_format = match adapter
        .get_texture_format_features(TextureFormat::R16Float)
        .allowed_usages
        .contains(TextureUsages::STORAGE_BINDING)
    {
        true => TextureFormat::R16Float,
        false => TextureFormat::R32Float,
    };

    let hilbert_index_lut = device
        .create_texture_with_data(
            &queue,
            &TextureDescriptor {
                label: Some("charpaper_ao_hilbert_index_lut"),
                size: Extent3d {
                    width: HILBERT_WIDTH as u32,
                    height: HILBERT_WIDTH as u32,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::R16Uint,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            TextureDataOrder::default(),
            &hilbert_index_lut(),
        )
        .create_view(&TextureViewDescriptor::default());
    let clamped = |label, filter, mipmap| {
        device.create_sampler(&SamplerDescriptor {
            label: Some(label),
            min_filter: filter,
            mag_filter: filter,
            mipmap_filter: mipmap,
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            ..default()
        })
    };

    let compute = ShaderStages::COMPUTE;
    let common_layout = BindGroupLayoutDescriptor::new(
        "charpaper_ao_common",
        &BindGroupLayoutEntries::sequential(
            compute,
            (
                sampler(SamplerBindingType::NonFiltering),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<ViewUniform>(true),
            ),
        ),
    );
    let mip = || texture_storage_2d(depth_format, StorageTextureAccess::WriteOnly);
    let preprocess_layout = |label, depth| {
        BindGroupLayoutDescriptor::new(
            label,
            &BindGroupLayoutEntries::sequential(
                compute,
                (depth, mip(), mip(), mip(), mip(), mip()),
            ),
        )
    };
    let ssao_layout = |label, normals| {
        BindGroupLayoutDescriptor::new(
            label,
            &BindGroupLayoutEntries::sequential(
                compute,
                (
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    normals,
                    texture_2d(TextureSampleType::Uint),
                    texture_storage_2d(depth_format, StorageTextureAccess::WriteOnly),
                    texture_storage_2d(TextureFormat::R32Uint, StorageTextureAccess::WriteOnly),
                    uniform_buffer::<GlobalsUniform>(false),
                    uniform_buffer::<f32>(false),
                ),
            ),
        )
    };
    let normals = TextureSampleType::Float { filterable: false };
    let preprocess_layouts = [
        preprocess_layout("charpaper_ao_preprocess", texture_depth_2d()),
        preprocess_layout("charpaper_ao_preprocess_multisampled", texture_depth_2d_multisampled()),
    ];
    let ssao_layouts = [
        ssao_layout("charpaper_ao_ssao", texture_2d(normals)),
        ssao_layout("charpaper_ao_ssao_multisampled", texture_2d_multisampled(normals)),
    ];
    let denoise_layout = BindGroupLayoutDescriptor::new(
        "charpaper_ao_denoise",
        &BindGroupLayoutEntries::sequential(
            compute,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Uint),
                texture_storage_2d(depth_format, StorageTextureAccess::WriteOnly),
            ),
        ),
    );
    let apply_layout = BindGroupLayoutDescriptor::new(
        "charpaper_ao_apply",
        &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT,
            texture_2d(TextureSampleType::Float { filterable: false }),
        ),
    );

    let format_def: Vec<ShaderDefVal> = match depth_format {
        TextureFormat::R16Float => vec!["USE_R16FLOAT".into()],
        _ => vec![],
    };
    let preprocess_shader = load_embedded_asset!(asset_server.as_ref(), "preprocess_depth.wgsl");
    let preprocess = |multisampled: bool| {
        let mut shader_defs = format_def.clone();
        if multisampled {
            shader_defs.push("MULTISAMPLED".into());
        }
        pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: Some("charpaper_ao_preprocess".into()),
            layout: vec![
                preprocess_layouts[usize::from(multisampled)].clone(),
                common_layout.clone(),
            ],
            shader: preprocess_shader.clone(),
            shader_defs,
            entry_point: Some("preprocess_depth".into()),
            ..default()
        })
    };
    let preprocess = [preprocess(false), preprocess(true)];
    let denoise = pipeline_cache.queue_compute_pipeline(ComputePipelineDescriptor {
        label: Some("charpaper_ao_denoise".into()),
        layout: vec![denoise_layout.clone(), common_layout.clone()],
        shader: load_embedded_asset!(asset_server.as_ref(), "spatial_denoise.wgsl"),
        shader_defs: format_def,
        entry_point: Some("spatial_denoise".into()),
        ..default()
    });

    commands.insert_resource(AoPipelines {
        preprocess,
        denoise,
        common_layout,
        preprocess_layouts,
        ssao_layouts,
        denoise_layout,
        apply_layout,
        hilbert_index_lut,
        point_clamp: clamped("charpaper_ao_point", FilterMode::Nearest, MipmapFilterMode::Nearest),
        linear_clamp: clamped("charpaper_ao_linear", FilterMode::Linear, MipmapFilterMode::Nearest),
        ssao_shader: load_embedded_asset!(asset_server.as_ref(), "ssao.wgsl"),
        apply_shader: load_embedded_asset!(asset_server.as_ref(), "apply.wgsl"),
        vertex: fullscreen.to_vertex_state(),
        depth_format,
    });
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct SsaoKey {
    slices: u32,
    samples_per_slice_side: u32,
    temporal_jitter: bool,
    multisampled: bool,
}

impl SpecializedComputePipeline for AoPipelines {
    type Key = SsaoKey;

    fn specialize(&self, key: Self::Key) -> ComputePipelineDescriptor {
        let mut shader_defs = vec![
            ShaderDefVal::Int("SLICE_COUNT".into(), key.slices as i32),
            ShaderDefVal::Int("SAMPLES_PER_SLICE_SIDE".into(), key.samples_per_slice_side as i32),
        ];
        // Under TAA the noise changes every frame, and TAA averages it away.
        if key.temporal_jitter {
            shader_defs.push("TEMPORAL_JITTER".into());
        }
        if key.multisampled {
            shader_defs.push("MULTISAMPLED".into());
        }
        if self.depth_format == TextureFormat::R16Float {
            shader_defs.push("USE_R16FLOAT".into());
        }
        ComputePipelineDescriptor {
            label: Some("charpaper_ao_ssao".into()),
            layout: vec![
                self.ssao_layouts[usize::from(key.multisampled)].clone(),
                self.common_layout.clone(),
            ],
            shader: self.ssao_shader.clone(),
            shader_defs,
            entry_point: Some("ssao".into()),
            ..default()
        }
    }
}

impl SpecializedRenderPipeline for AoPipelines {
    type Key = TextureFormat;

    // What's drawn is multiplied by the shader's output, and the picture keeps its alpha, as
    // the strokes are laid on.
    fn specialize(&self, target_format: Self::Key) -> RenderPipelineDescriptor {
        let multiply = BlendComponent {
            src_factor: BlendFactor::Dst,
            dst_factor: BlendFactor::Zero,
            operation: BlendOperation::Add,
        };
        let keep = BlendComponent {
            src_factor: BlendFactor::Zero,
            dst_factor: BlendFactor::One,
            operation: BlendOperation::Add,
        };
        RenderPipelineDescriptor {
            label: Some("charpaper_ao_apply".into()),
            layout: vec![self.apply_layout.clone()],
            vertex: self.vertex.clone(),
            fragment: Some(FragmentState {
                shader: self.apply_shader.clone(),
                shader_defs: vec![],
                entry_point: Some("apply".into()),
                targets: vec![Some(ColorTargetState {
                    format: target_format,
                    blend: Some(BlendState { color: multiply, alpha: keep }),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            ..default()
        }
    }
}

#[derive(Component)]
struct AoPipelineIds {
    ssao: CachedComputePipelineId,
    apply: CachedRenderPipelineId,
}

fn prepare_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut compute: ResMut<SpecializedComputePipelines<AoPipelines>>,
    mut render: ResMut<SpecializedRenderPipelines<AoPipelines>>,
    pipelines: Res<AoPipelines>,
    views: Query<(Entity, &ExtractedView, &SceneAmbientOcclusion, &Msaa, Has<TemporalJitter>)>,
) {
    for (entity, view, settings, msaa, temporal_jitter) in &views {
        let key = SsaoKey {
            slices: settings.slices,
            samples_per_slice_side: settings.samples_per_slice_side,
            temporal_jitter,
            multisampled: *msaa != Msaa::Off,
        };
        commands.entity(entity).insert(AoPipelineIds {
            ssao: compute.specialize(&pipeline_cache, &pipelines, key),
            apply: render.specialize(&pipeline_cache, &pipelines, view.target_format),
        });
    }
}

#[derive(Component)]
struct AoTextures {
    preprocessed_depth: CachedTexture,
    noisy: CachedTexture,
    denoised: CachedTexture,
    depth_differences: CachedTexture,
    radius: Buffer,
}

fn prepare_textures(
    mut commands: Commands,
    mut textures: ResMut<TextureCache>,
    device: Res<RenderDevice>,
    pipelines: Res<AoPipelines>,
    views: Query<(Entity, &ExtractedCamera, &SceneAmbientOcclusion)>,
    stale: Query<Entity, (With<AoTextures>, Without<SceneAmbientOcclusion>)>,
) {
    for view in &stale {
        commands.entity(view).remove::<(AoTextures, AoBindGroups, AoPipelineIds)>();
    }
    for (entity, camera, settings) in &views {
        let Some(size) = camera.physical_viewport_size else {
            continue;
        };
        let mut texture = |label, mips, format| {
            textures.get(
                &device,
                TextureDescriptor {
                    label: Some(label),
                    size: Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
                    mip_level_count: mips,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format,
                    usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
            )
        };
        let format = pipelines.depth_format;
        let textures = AoTextures {
            preprocessed_depth: texture("charpaper_ao_depth", DEPTH_MIPS, format),
            noisy: texture("charpaper_ao_noisy", 1, format),
            denoised: texture("charpaper_ao", 1, format),
            depth_differences: texture("charpaper_ao_edges", 1, TextureFormat::R32Uint),
            radius: device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("charpaper_ao_radius"),
                contents: &settings.radius.to_le_bytes(),
                usage: BufferUsages::UNIFORM,
            }),
        };
        commands.entity(entity).insert(textures);
    }
}

#[derive(Component)]
struct AoBindGroups {
    common: BindGroup,
    preprocess: BindGroup,
    ssao: BindGroup,
    denoise: BindGroup,
    apply: BindGroup,
}

fn prepare_bind_groups(
    mut commands: Commands,
    device: Res<RenderDevice>,
    pipelines: Res<AoPipelines>,
    pipeline_cache: Res<PipelineCache>,
    view_uniforms: Res<ViewUniforms>,
    globals: Res<GlobalsBuffer>,
    views: Query<(Entity, &AoTextures, &ViewPrepassTextures, &Msaa)>,
) {
    let (Some(view_uniforms), Some(globals)) =
        (view_uniforms.uniforms.binding(), globals.buffer.binding())
    else {
        return;
    };
    let layout = |descriptor| pipeline_cache.get_bind_group_layout(descriptor);
    for (entity, textures, prepass, msaa) in &views {
        let (Some(depth), Some(normals)) = (prepass.depth_view(), prepass.normal_view()) else {
            continue;
        };
        let multisampled = usize::from(*msaa != Msaa::Off);
        let mip = |level| {
            textures.preprocessed_depth.texture.create_view(&TextureViewDescriptor {
                label: Some("charpaper_ao_depth_mip"),
                base_mip_level: level,
                format: Some(pipelines.depth_format),
                dimension: Some(TextureViewDimension::D2),
                mip_level_count: Some(1),
                ..default()
            })
        };
        let bind_groups = AoBindGroups {
            common: device.create_bind_group(
                "charpaper_ao_common",
                &layout(&pipelines.common_layout),
                &BindGroupEntries::sequential((
                    &pipelines.point_clamp,
                    &pipelines.linear_clamp,
                    view_uniforms.clone(),
                )),
            ),
            preprocess: device.create_bind_group(
                "charpaper_ao_preprocess",
                &layout(&pipelines.preprocess_layouts[multisampled]),
                &BindGroupEntries::sequential((depth, &mip(0), &mip(1), &mip(2), &mip(3), &mip(4))),
            ),
            ssao: device.create_bind_group(
                "charpaper_ao_ssao",
                &layout(&pipelines.ssao_layouts[multisampled]),
                &BindGroupEntries::sequential((
                    &textures.preprocessed_depth.default_view,
                    normals,
                    &pipelines.hilbert_index_lut,
                    &textures.noisy.default_view,
                    &textures.depth_differences.default_view,
                    globals.clone(),
                    textures.radius.as_entire_binding(),
                )),
            ),
            denoise: device.create_bind_group(
                "charpaper_ao_denoise",
                &layout(&pipelines.denoise_layout),
                &BindGroupEntries::sequential((
                    &textures.noisy.default_view,
                    &textures.depth_differences.default_view,
                    &textures.denoised.default_view,
                )),
            ),
            apply: device.create_bind_group(
                "charpaper_ao_apply",
                &layout(&pipelines.apply_layout),
                &BindGroupEntries::single(&textures.denoised.default_view),
            ),
        };
        commands.entity(entity).insert(bind_groups);
    }
}

fn draw_ambient_occlusion(
    view: ViewQuery<
        (&ExtractedCamera, &ViewTarget, &AoPipelineIds, &AoBindGroups, &ViewUniformOffset, &Msaa),
        With<SceneAmbientOcclusion>,
    >,
    pipelines: Res<AoPipelines>,
    pipeline_cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (camera, target, ids, bind_groups, view_offset, msaa) = view.into_inner();
    let preprocess = pipelines.preprocess[usize::from(*msaa != Msaa::Off)];
    let (Some(size), Some(preprocess), Some(ssao), Some(denoise), Some(apply)) = (
        camera.physical_viewport_size,
        pipeline_cache.get_compute_pipeline(preprocess),
        pipeline_cache.get_compute_pipeline(ids.ssao),
        pipeline_cache.get_compute_pipeline(pipelines.denoise),
        pipeline_cache.get_render_pipeline(ids.apply),
    ) else {
        return;
    };

    let encoder = ctx.command_encoder();
    encoder.push_debug_group("charpaper_ao");
    let steps = [
        ("charpaper_ao_preprocess", preprocess, &bind_groups.preprocess, groups(size, 16)),
        ("charpaper_ao_ssao", ssao, &bind_groups.ssao, groups(size, 8)),
        ("charpaper_ao_denoise", denoise, &bind_groups.denoise, groups(size, 8)),
    ];
    for (label, pipeline, bind_group, groups) in steps {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some(label),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_bind_group(1, &bind_groups.common, &[view_offset.offset]);
        pass.dispatch_workgroups(groups.x, groups.y, 1);
    }
    encoder.pop_debug_group();

    let attachment = [Some(RenderPassColorAttachment {
        view: target.main_texture_view(),
        depth_slice: None,
        resolve_target: None,
        ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
    })];
    let mut pass = ctx.command_encoder().begin_render_pass(&RenderPassDescriptor {
        label: Some("charpaper_ao_apply"),
        color_attachments: &attachment,
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(apply);
    pass.set_bind_group(0, &bind_groups.apply, &[]);
    pass.draw(0..3, 0..1);
}

fn groups(size: UVec2, per_group: u32) -> UVec2 {
    (size + UVec2::splat(per_group - 1)) / per_group
}

// https://www.shadertoy.com/view/3tB3z3, as Bevy builds it: a row of the texture for each x.
fn hilbert_index_lut() -> Vec<u8> {
    (0..HILBERT_WIDTH)
        .flat_map(|x| (0..HILBERT_WIDTH).map(move |y| hilbert_index(x, y)))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn hilbert_index(mut x: u16, mut y: u16) -> u16 {
    let mut index = 0;
    let mut level: u16 = HILBERT_WIDTH / 2;
    while level > 0 {
        let region_x = u16::from(x & level > 0);
        let region_y = u16::from(y & level > 0);
        index += level * level * ((3 * region_x) ^ region_y);
        if region_y == 0 {
            if region_x == 1 {
                x = HILBERT_WIDTH - 1 - x;
                y = HILBERT_WIDTH - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        level /= 2;
    }
    index
}
