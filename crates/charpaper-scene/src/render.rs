use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::asset::embedded_asset;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::core_pipeline::prepass::MotionVectorPrepass;
use bevy::core_pipeline::prepass::NORMAL_PREPASS_FORMAT;
use bevy::core_pipeline::prepass::NormalPrepass;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::DirectionalLightShadowMap;
use bevy::light::PointLightShadowMap;
use bevy::light::ShadowFilteringMethod;
use bevy::prelude::*;
use bevy::render::camera::MipBias;
use bevy::render::camera::TemporalJitter;
use bevy::render::render_resource::AsBindGroup;
use bevy::render::render_resource::Extent3d;
use bevy::render::render_resource::ShaderType;
use bevy::render::render_resource::TextureFormat;
use bevy::render::renderer::RenderAdapter;
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::WgpuFeatures;
use bevy::shader::ShaderRef;
use bevy::window::WindowRef;
use charpaper_settings::AmbientOcclusionQuality;
use charpaper_settings::AntiAliasing;
use charpaper_settings::Graphics;
use charpaper_settings::RenderSettings;
use charpaper_settings::ShadowQuality;

use crate::SceneSet;
use crate::camera::SceneCamera;
use crate::post::SceneAmbientOcclusion;
use crate::post::SceneStrokes;
use crate::post::SceneTaa;
use crate::post::follow_strokes;
use crate::screens::Screen;
use crate::screens::Unseen;
use crate::stage::StageOf;

pub(crate) struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "scene_image.wgsl");
        let new_camera = any_match_filter::<Added<SceneCamera>>;
        app.add_plugins(UiMaterialPlugin::<SceneImage>::default())
            .init_resource::<MsaaSupport>()
            .add_systems(Startup, check_msaa_support)
            .add_observer(remove_screen_parts)
            .add_systems(
                Update,
                (
                    rest_unseen,
                    fit_scene_targets,
                    follow_strokes,
                    apply_anti_aliasing
                        .run_if(any_match_filter::<Changed<Graphics>>.or_eager(new_camera)),
                    apply_shadow_quality
                        .run_if(resource_changed::<RenderSettings>.or_eager(new_camera)),
                )
                    .in_set(SceneSet::Run),
            );
    }
}

// What MSAA this GPU can take on every texture a scene multisamples: the picture, the depth
// and the normals strokes read. 4 samples always; 8 when the GPU says so.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MsaaSupport {
    pub eight: bool,
}

impl MsaaSupport {
    // What the scene draws for the setting: 8x as 4x where the GPU can't take 8.
    pub fn allows(self, anti_aliasing: AntiAliasing) -> AntiAliasing {
        match anti_aliasing {
            AntiAliasing::Msaa8 if !self.eight => AntiAliasing::Msaa4,
            other => other,
        }
    }
}

// wgpu only reports counts other than 1 and 4 with the adapter-specific format feature on,
// which Bevy asks for by default.
fn check_msaa_support(
    mut support: ResMut<MsaaSupport>,
    adapter: Option<Res<RenderAdapter>>,
    device: Option<Res<RenderDevice>>,
) {
    let (Some(adapter), Some(device)) = (adapter, device) else {
        return;
    };
    let specific =
        device.features().contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES);
    // The picture's is what Bevy gives an Hdr camera, as the scene's are.
    let formats = [TextureFormat::Rgba16Float, CORE_3D_DEPTH_FORMAT, NORMAL_PREPASS_FORMAT];
    let eight = specific
        && formats.into_iter().all(|format| {
            adapter.get_texture_format_features(format).flags.sample_count_supported(8)
        });
    if !eight {
        info!("this graphics card can't do 8x MSAA; 8x draws as 4x");
    }
    support.eight = eight;
}

// What the scene added to a Screen to draw on it. Despawned along with the screen.
#[derive(Component)]
pub(crate) struct ScreenParts {
    pub camera: Entity,
    pub display: Entity,
    pub image_node: Entity,
    image: Handle<Image>,
    pub material: Handle<SceneImage>,
}

// Shows the scene image graded by the LUT, then with film grain on top. Both happen here,
// after the 3D camera, so grain stays one screen pixel fine at any render scale and TAA
// can't smear it. The LUT is read without a sampler: the shader blends its entries itself,
// which lets it be 32-bit float, a format not every GPU can filter.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct SceneImage {
    #[texture(0)]
    #[sampler(1)]
    image: Handle<Image>,
    #[uniform(2)]
    pub settings: SceneImageSettings,
    #[texture(3, dimension = "3d", sample_type = "float", filterable = false)]
    pub lut: Option<Handle<Image>>,
}

#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SceneImageSettings {
    // Intensity, grain size in pixels, 1 for colored grain, unused.
    pub grain: Vec4,
    // 0 while there is no LUT.
    pub lut_strength: f32,
}

impl UiMaterial for SceneImage {
    fn fragment_shader() -> ShaderRef {
        "embedded://charpaper_scene/scene_image.wgsl".into()
    }
}

// The 3D camera draws into an image, and a second camera shows that image across the
// screen's window under the UI. So the scene can render at a lower resolution while the UI
// stays sharp. Returns what the 3D camera needs, and the parts to keep on the screen, still
// without the 3D camera, which the caller spawns.
pub(crate) fn screen_parts(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    materials: &mut Assets<SceneImage>,
    screen: &Screen,
    window: &Window,
    graphics: &Graphics,
    support: MsaaSupport,
) -> (impl Bundle, ScreenParts) {
    let size = scaled(window, graphics);
    let image =
        images.add(Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None));
    let material =
        materials.add(SceneImage { image: image.clone(), settings: default(), lut: None });

    let display = commands
        .spawn((
            Name::new("Display camera"),
            Camera2d,
            Camera { order: 1, ..default() },
            RenderTarget::Window(WindowRef::Entity(screen.window)),
            Msaa::Off,
            Tonemapping::None,
        ))
        .id();
    let image_node = commands
        .spawn((
            Name::new("Scene image"),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            MaterialNode(material.clone()),
            GlobalZIndex(i32::MIN),
            UiTargetCamera(display),
        ))
        .id();

    let parts = ScreenParts {
        camera: Entity::PLACEHOLDER,
        display,
        image_node,
        image: image.clone(),
        material,
    };
    ((RenderTarget::from(image), msaa(graphics.anti_aliasing, support)), parts)
}

fn remove_screen_parts(
    remove: On<Remove, ScreenParts>,
    parts: Query<&ScreenParts>,
    mut commands: Commands,
) {
    let Ok(parts) = parts.get(remove.entity) else {
        return;
    };
    for entity in [parts.camera, parts.display, parts.image_node] {
        commands.entity(entity).try_despawn();
    }
}

// Bevy recreates the GPU texture behind the same handle. The material that shows it keeps
// the old texture until it is marked changed, which makes Bevy build it again.
pub(crate) fn fit_scene_targets(
    screens: Query<(&Screen, &ScreenParts)>,
    windows: Query<&Window>,
    stage_of: StageOf,
    graphics: Query<&Graphics>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SceneImage>>,
    mut taa: Query<&mut SceneTaa>,
) {
    for (screen, parts) in &screens {
        let (Ok(window), Some(graphics)) = (
            windows.get(screen.window),
            stage_of.get(parts.camera).and_then(|s| graphics.get(s).ok()),
        ) else {
            continue;
        };
        let size = scaled(window, graphics);
        if images.get(&parts.image).is_none_or(|image| image.size() == size) {
            continue;
        }
        if let Some(mut image) = images.get_mut(&parts.image) {
            image.resize(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 });
            debug!("scene renders at {}×{} on {}", size.x, size.y, screen.window);
        }
        if let Some(material) = materials.get_mut(&parts.material) {
            let _ = material.into_inner();
        }
        // Its history is of another size, and holds nothing yet.
        if let Ok(mut taa) = taa.get_mut(parts.camera) {
            taa.reset = true;
        }
    }
}

fn rest_unseen(
    screens: Query<(&ScreenParts, Has<Unseen>)>,
    mut cameras: Query<(&mut Camera, Option<&mut SceneTaa>), With<SceneCamera>>,
) {
    for (parts, unseen) in &screens {
        let Ok((mut camera, taa)) = cameras.get_mut(parts.camera) else {
            continue;
        };
        if camera.is_active != unseen {
            continue;
        }
        camera.is_active = !unseen;
        // Its past frames show the scene as it was before it rested.
        if !unseen && let Some(mut taa) = taa {
            taa.reset = true;
        }
    }
}

fn ambient_occlusion(graphics: &Graphics) -> SceneAmbientOcclusion {
    // Bevy's Low, Medium, High and Ultra.
    let (slices, samples_per_slice_side) = match graphics.ambient_occlusion_quality {
        AmbientOcclusionQuality::Low => (1, 2),
        AmbientOcclusionQuality::Medium => (2, 2),
        AmbientOcclusionQuality::High => (3, 3),
        AmbientOcclusionQuality::Ultra => (9, 3),
    };
    SceneAmbientOcclusion {
        slices,
        samples_per_slice_side,
        radius: graphics.ambient_occlusion_softness.radius(),
    }
}

// TAA can't run with MSAA. Inserting TAA, ambient occlusion or strokes brings the prepasses and
// camera jitter they need, but removing them leaves those behind, so they go explicitly, once
// nothing needs them. Ambient occlusion is smoothest with TAA, which blends away its noise.
// Only new cameras, and those of a stage whose graphics changed, are touched.
pub(crate) fn apply_anti_aliasing(
    mut commands: Commands,
    cameras: Query<(Entity, Ref<SceneCamera>)>,
    stage_of: StageOf,
    graphics: Query<Ref<Graphics>>,
    support: Res<MsaaSupport>,
) {
    for (camera, marker) in &cameras {
        let new = marker.is_added();
        let Some(graphics) = stage_of.get(camera).and_then(|s| graphics.get(s).ok()) else {
            continue;
        };
        if !new && !graphics.is_changed() {
            continue;
        }
        let taa = graphics.anti_aliasing == AntiAliasing::Taa;
        let ssao = graphics.ambient_occlusion;
        let mut camera = commands.entity(camera);
        camera.insert(msaa(graphics.anti_aliasing, *support));
        if taa {
            camera.insert((SceneTaa::default(), taa_sharpening()));
        } else {
            camera.remove::<(
                SceneTaa,
                ContrastAdaptiveSharpening,
                TemporalJitter,
                MipBias,
                MotionVectorPrepass,
            )>();
        }
        if ssao {
            camera.insert(ambient_occlusion(&graphics));
        } else {
            camera.remove::<SceneAmbientOcclusion>();
        }
        let strokes = graphics.draws_strokes();
        if strokes {
            let settings = SceneStrokes::new(
                graphics.stroke_strength.darkening(),
                graphics.stroke_width.pixels(),
                graphics.stroke_creases,
                graphics.stroke_hand_drawn,
            );
            camera.insert((settings, DepthPrepass, NormalPrepass));
        } else {
            camera.remove::<SceneStrokes>();
        }
        if !ssao && !strokes {
            camera.remove::<NormalPrepass>();
        }
        if !taa && !ssao && !strokes {
            camera.remove::<DepthPrepass>();
        }
    }
}

// The maps' sizes are shared by every light; the filtering belongs to each camera.
fn apply_shadow_quality(
    mut commands: Commands,
    settings: Res<RenderSettings>,
    cameras: Query<Entity, With<SceneCamera>>,
    mut point: ResMut<PointLightShadowMap>,
    mut sun: ResMut<DirectionalLightShadowMap>,
) {
    let quality = settings.shadow_quality;
    if point.size != point_map(quality) {
        point.size = point_map(quality);
    }
    if sun.size != sun_map(quality) {
        sun.size = sun_map(quality);
    }
    for camera in &cameras {
        commands.entity(camera).insert(shadow_filtering(quality));
    }
}

// TAA softens a little, as it blends each pixel with its neighbors' past; this gives back
// about what it takes, lightly, so edges don't ring.
fn taa_sharpening() -> ContrastAdaptiveSharpening {
    ContrastAdaptiveSharpening { enabled: true, sharpening_strength: 0.3, denoise: false }
}

fn scaled(window: &Window, graphics: &Graphics) -> UVec2 {
    let scale = graphics.scale_percent() as f32 / 100.0;
    let physical = UVec2::new(window.physical_width(), window.physical_height()).as_vec2();
    (physical * scale).round().as_uvec2().max(UVec2::ONE)
}

fn msaa(anti_aliasing: AntiAliasing, support: MsaaSupport) -> Msaa {
    match support.allows(anti_aliasing) {
        AntiAliasing::Off | AntiAliasing::Taa => Msaa::Off,
        AntiAliasing::Msaa4 => Msaa::Sample4,
        AntiAliasing::Msaa8 => Msaa::Sample8,
    }
}

// Pixels a side of each of a point light's six maps.
fn point_map(quality: ShadowQuality) -> usize {
    match quality {
        ShadowQuality::Low => 512,
        ShadowQuality::Medium => 1024,
        ShadowQuality::High => 2048,
    }
}

// Pixels a side of each of a sun's cascades.
fn sun_map(quality: ShadowQuality) -> usize {
    point_map(quality) * 2
}

fn shadow_filtering(quality: ShadowQuality) -> ShadowFilteringMethod {
    match quality {
        ShadowQuality::Low => ShadowFilteringMethod::Hardware2x2,
        ShadowQuality::Medium | ShadowQuality::High => ShadowFilteringMethod::Gaussian,
    }
}
