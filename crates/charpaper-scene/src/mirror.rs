// An environment's mirrors: meshes wearing a material suite.toml lists under `mirrors`, which
// show the scene reflected, tinted by their base color.
//
// Each mirror on a stage has a camera of its own, behind the mirror where the stage's view
// would be if the mirror folded the room over. From there, through the mirror's rectangle, it
// sees what the view sees in the mirror. Its frustum is cut to that rectangle, so all it draws
// lands on the mirror, and its near plane lies on the mirror, so nothing behind it shows: the
// wall, or the plane under a mirror that stands in for it with Mirrors off. The mirror's
// material looks each of its points up where that camera saw it (mirror.wgsl). Every screen of
// a stage looks from the same place, so one camera serves them all.

use bevy::asset::embedded_asset;
use bevy::camera::CameraProjection;
use bevy::camera::Exposure;
use bevy::camera::Hdr;
use bevy::camera::RenderTarget;
use bevy::camera::SubCameraView;
use bevy::camera::primitives::Aabb;
use bevy::camera::primitives::Frustum;
use bevy::camera::visibility::VisibilitySystems;
use bevy::core_pipeline::tonemapping::DebandDither;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::gltf::GltfMaterialName;
use bevy::light::EnvironmentMapLight;
use bevy::light::NotShadowCaster;
use bevy::math::Vec3A;
use bevy::pbr::ExtendedMaterial;
use bevy::pbr::MaterialExtension;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::render::render_resource::Extent3d;
use bevy::render::render_resource::TextureFormat;
use bevy::shader::ShaderRef;
use charpaper_settings::Graphics;

use crate::camera::SceneCamera;
use crate::camera::follow_selected;
use crate::environment::ShownEnvironment;
use crate::environment::shown_environment;
use crate::sky::SceneSky;
use crate::stage::StageOf;
use crate::suite::ActiveSuite;

const SHADER: &str = "embedded://charpaper_scene/mirror.wgsl";

// The mirror's own plane and what's within half a millimeter in front of it are left out of
// its reflection, so it never reflects itself.
const NEAR_MARGIN: f32 = 0.0005;
// The camera's frustum is built a frame before it draws with it (see aim_mirrors), so it
// reaches this far past the mirror's edges to keep them covered while the view moves.
const EDGE_MARGIN: f32 = 0.1;
// A resized reflection starts out black, and its first frames on the mirror go into TAA's
// history, which fades towards them. So the size changes seldom: in powers of two, from
// SMALLEST, at once when it must grow, and only after SHRINK_AFTER seconds at half or less.
const SMALLEST: u32 = 64;
const LARGEST: u32 = 4096;
const SHRINK_AFTER: f32 = 2.0;
const FAR: f32 = 1000.0;

pub(crate) type MirrorMaterial = ExtendedMaterial<StandardMaterial, Reflection>;

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub(crate) struct Reflection {
    // Where the mirror's camera drew each point of the world, in its clip space.
    #[uniform(100)]
    clip_from_world: Mat4,
    #[texture(101)]
    #[sampler(102)]
    image: Handle<Image>,
}

impl MaterialExtension for Reflection {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub(crate) struct MirrorPlugin;

impl Plugin for MirrorPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "mirror.wgsl");
        app.add_plugins(MaterialPlugin::<MirrorMaterial>::default()).add_systems(
            PostUpdate,
            (
                find_mirrors,
                keep_cameras,
                aim_mirrors.after(follow_selected).before(VisibilitySystems::UpdateFrusta),
                dress_cameras,
            )
                .chain(),
        );
    }
}

// On a mirror's mesh.
#[derive(Component)]
struct Mirror {
    stage: Entity,
    image: Handle<Image>,
    material: Handle<MirrorMaterial>,
    camera: Option<Entity>,
    // Since when the reflection has been twice the size it needs, or more.
    oversized_since: Option<f32>,
}

#[derive(Component)]
struct MirrorCamera {
    mirror: Entity,
}

fn find_mirrors(
    mut commands: Commands,
    worn: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>, &GltfMaterialName),
        Added<MeshMaterial3d<StandardMaterial>>,
    >,
    stage_of: StageOf,
    stages: Query<(&ActiveSuite, &ShownEnvironment)>,
    materials: Res<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut mirrors: ResMut<Assets<MirrorMaterial>>,
) {
    for (entity, worn, name) in &worn {
        let Some(stage) = stage_of.get(entity) else {
            continue;
        };
        let Ok((suite, shown)) = stages.get(stage) else {
            continue;
        };
        let listed = shown_environment(Some(suite), shown)
            .is_some_and(|environment| environment.settings.mirrors.contains(&name.0));
        let Some(material) = materials.get(&worn.0).filter(|_| listed) else {
            continue;
        };
        let image = images.add(Image::new_target_texture(
            SMALLEST,
            SMALLEST,
            TextureFormat::Rgba16Float,
            None,
        ));
        let base = StandardMaterial { alpha_mode: AlphaMode::Opaque, ..material.clone() };
        let extension = Reflection { clip_from_world: Mat4::ZERO, image: image.clone() };
        let material = mirrors.add(ExtendedMaterial { base, extension });
        commands.entity(entity).remove::<MeshMaterial3d<StandardMaterial>>().insert((
            MeshMaterial3d(material.clone()),
            NotShadowCaster,
            Mirror { stage, image, material, camera: None, oversized_since: None },
        ));
    }
}

// A camera for each mirror while its stage has mirrors on; none, and the mirror not drawn,
// while off. A camera whose mirror went, with its environment, goes too.
fn keep_cameras(
    mut commands: Commands,
    mut mirrors: Query<(Entity, &mut Mirror, &mut Visibility)>,
    cameras: Query<(Entity, &MirrorCamera)>,
    graphics: Query<&Graphics>,
) {
    for (camera, of) in &cameras {
        if !mirrors.contains(of.mirror) {
            commands.entity(camera).despawn();
        }
    }
    for (entity, mut mirror, mut visibility) in &mut mirrors {
        let on = graphics.get(mirror.stage).is_ok_and(|g| g.mirrors().scale().is_some());
        visibility.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        match (on, mirror.camera) {
            (true, None) => {
                let camera = commands
                    .spawn((
                        Name::new("Mirror camera"),
                        MirrorCamera { mirror: entity },
                        Camera3d::default(),
                        // Before the scene cameras, which show what it drew.
                        Camera { order: -1, is_active: false, ..default() },
                        RenderTarget::from(mirror.image.clone()),
                        Hdr,
                        // The scene camera tones it, with the rest of its picture.
                        Tonemapping::None,
                        DebandDither::Disabled,
                        Msaa::Off,
                        Projection::custom(Opening::default()),
                        ChildOf(mirror.stage),
                    ))
                    .id();
                mirror.camera = Some(camera);
            }
            (false, Some(camera)) => {
                commands.entity(camera).despawn();
                mirror.camera = None;
            }
            _ => {}
        }
    }
}

type Views<'w, 's> =
    Query<'w, 's, (&'static Camera, &'static GlobalTransform, &'static Frustum), With<SceneCamera>>;

// After the view has moved for the frame, and before frusta are built from cameras.
//
// Bevy turns a camera's projection into its matrix before transforms are final, so a frustum
// set here is drawn with next frame. The material therefore looks points up with the matrix
// the camera does draw with this frame: last frame's frustum, from where the camera is now.
// That frustum is a frame behind the view, hence EDGE_MARGIN.
fn aim_mirrors(
    mut mirrors: Query<
        (&mut Mirror, &Aabb, &GlobalTransform, &InheritedVisibility),
        Without<MirrorCamera>,
    >,
    mut cameras: Query<
        (&MirrorCamera, &mut Camera, &mut Projection, &mut Transform, &mut GlobalTransform),
        Without<SceneCamera>,
    >,
    views: Views,
    stage_of: StageOf,
    stages: Query<(&Graphics, &GlobalTransform), Without<MirrorCamera>>,
    scene_cameras: Query<(Entity, &Camera), With<SceneCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<MirrorMaterial>>,
    time: Res<Time<Real>>,
) {
    for (of, mut camera, mut projection, mut transform, mut global) in &mut cameras {
        let Ok((mut mirror, aabb, placed, visible)) = mirrors.get_mut(of.mirror) else {
            continue;
        };
        let Ok((graphics, stage_global)) = stages.get(mirror.stage) else {
            continue;
        };
        let Some(scale) = graphics.mirrors().scale() else {
            continue;
        };
        let watching: Vec<Entity> = scene_cameras
            .iter()
            .filter(|(e, c)| c.is_active && stage_of.get(*e) == Some(mirror.stage))
            .map(|(e, _)| e)
            .collect();
        let plane = Plane::of(aabb, placed);
        let eye =
            watching.first().and_then(|&e| views.get(e).ok()).map(|(_, g, _)| g.translation());
        let seen = visible.get()
            && watching
                .iter()
                .filter_map(|&e| views.get(e).ok())
                .any(|(_, _, frustum)| frustum.intersects_obb(aabb, &placed.affine(), true, false));
        let aimed = eye.filter(|_| seen).and_then(|eye| plane.aim(eye));
        let Some((from, opening)) = aimed else {
            if camera.is_active {
                camera.is_active = false;
            }
            continue;
        };

        *global = GlobalTransform::from(from);
        *transform = global.reparented_to(stage_global);
        let current = match projection.as_ref() {
            Projection::Custom(custom) => custom.get::<Opening>().copied(),
            _ => None,
        };
        // Written only when it changed: a write makes Bevy work the matrix out again.
        if current != Some(opening) {
            *projection = Projection::custom(opening);
        }
        // Bevy works its matrix out the frame after it spawns.
        let clip_from_view = camera.clip_from_view();
        let ready = camera.physical_target_size().is_some();
        if camera.is_active != ready {
            camera.is_active = ready;
        }
        if let Some(mut material) = materials.get_mut(&mirror.material) {
            material.extension.clip_from_world =
                clip_from_view * Mat4::from(from.compute_affine().inverse());
        }

        let size = watching
            .iter()
            .filter_map(|&e| views.get(e).ok())
            .map(|(view, view_global, _)| plane.size_on(view, view_global))
            .fold(UVec2::ZERO, UVec2::max);
        let needed = stepped(size.as_vec2() * scale);
        let Some(has) = images.get(&mirror.image).map(Image::size) else {
            continue;
        };
        let now = time.elapsed_secs();
        let resized = if needed.cmpgt(has).any() {
            Some(needed.max(has))
        } else if needed.cmple(has / 2).all() {
            let since = *mirror.oversized_since.get_or_insert(now);
            (now - since >= SHRINK_AFTER).then_some(needed)
        } else {
            if mirror.oversized_since.is_some() {
                mirror.oversized_since = None;
            }
            None
        };
        if let Some(size) = resized
            && let Some(mut image) = images.get_mut(&mirror.image)
        {
            image.resize(Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 });
            mirror.oversized_since = None;
        }
    }
}

fn stepped(size: Vec2) -> UVec2 {
    let step = |pixels: f32| (pixels.ceil() as u32).clamp(SMALLEST, LARGEST).next_power_of_two();
    UVec2::new(step(size.x), step(size.y))
}

// The scene camera's sky, image-based lighting and exposure, so the reflection is lit and
// exposed as the room around it.
fn dress_cameras(
    mut commands: Commands,
    cameras: Query<(Entity, &MirrorCamera, Has<Exposure>)>,
    mirrors: Query<&Mirror>,
    stage_of: StageOf,
    scenes: Query<
        (Entity, Ref<Exposure>, Option<Ref<SceneSky>>, Option<Ref<EnvironmentMapLight>>),
        With<SceneCamera>,
    >,
) {
    for (entity, of, dressed) in &cameras {
        let Ok(mirror) = mirrors.get(of.mirror) else {
            continue;
        };
        let Some((_, exposure, sky, light)) =
            scenes.iter().find(|(e, ..)| stage_of.get(*e) == Some(mirror.stage))
        else {
            continue;
        };
        let changed = exposure.is_changed()
            || sky.as_ref().is_some_and(Ref::is_changed)
            || light.as_ref().is_some_and(Ref::is_changed);
        if dressed && !changed {
            continue;
        }
        let mut camera = commands.entity(entity);
        camera.insert(*exposure);
        match sky {
            Some(sky) => camera.insert(SceneSky::clone(&sky)),
            None => camera.remove::<SceneSky>(),
        };
        match light {
            Some(light) => camera.insert(EnvironmentMapLight::clone(&light)),
            None => camera.remove::<EnvironmentMapLight>(),
        };
    }
}

// The rectangle a mirror's mesh lies in, from the box around it: the box's thinnest axis is
// the mirror's normal.
struct Plane {
    center: Vec3,
    normal: Vec3,
    corners: [Vec3; 4],
}

impl Plane {
    fn of(aabb: &Aabb, placed: &GlobalTransform) -> Self {
        let half = Vec3::from(aabb.half_extents);
        let flat = if half.x <= half.y && half.x <= half.z {
            0
        } else if half.y <= half.z {
            1
        } else {
            2
        };
        let (a, b) = ((flat + 1) % 3, (flat + 2) % 3);
        let axis = |i: usize| Vec3::AXES[i] * half[i];
        let center = Vec3::from(aabb.center);
        let corners = [
            center - axis(a) - axis(b),
            center + axis(a) - axis(b),
            center + axis(a) + axis(b),
            center - axis(a) + axis(b),
        ]
        .map(|corner| placed.transform_point(corner));
        // Normals turn by the inverse transpose, so a mirror scaled unevenly still faces right.
        let normal = placed.affine().matrix3.inverse().transpose() * Vec3A::from(Vec3::AXES[flat]);
        Self {
            center: placed.transform_point(center),
            normal: Vec3::from(normal).normalize(),
            corners,
        }
    }

    // Where the mirror's camera looks from, for an eye on either side, and its frustum. None
    // for an eye in the mirror's own plane.
    fn aim(&self, eye: Vec3) -> Option<(Transform, Opening)> {
        let side = (eye - self.center).dot(self.normal);
        if side.abs() < NEAR_MARGIN {
            return None;
        }
        let from = eye - 2.0 * side * self.normal;
        // The camera's back points away from the mirror, to its own side.
        let back = -self.normal * side.signum();
        let up = (self.corners[3] - self.corners[0]).normalize();
        let right = up.cross(back);
        let distance = side.abs();
        let near = distance + NEAR_MARGIN;
        let (mut min, mut max) = (Vec2::MAX, Vec2::MIN);
        for corner in self.corners {
            let offset = corner - from;
            let at = Vec2::new(offset.dot(right), offset.dot(up)) * near / distance;
            min = min.min(at);
            max = max.max(at);
        }
        let reach = (max - min) * EDGE_MARGIN;
        let (min, max) = (min - reach, max + reach);
        let rotation = Quat::from_mat3(&Mat3::from_cols(right, up, back));
        let opening = Opening { left: min.x, right: max.x, bottom: min.y, top: max.y, near };
        Some((Transform::from_translation(from).with_rotation(rotation), opening))
    }

    // How many pixels across and down the mirror covers on a scene camera's picture, at most
    // all of it.
    fn size_on(&self, view: &Camera, view_global: &GlobalTransform) -> UVec2 {
        let Some(target) = view.physical_target_size() else {
            return UVec2::ZERO;
        };
        let clip_from_world = view.clip_from_view() * view_global.affine().inverse();
        let (mut min, mut max) = (Vec2::MAX, Vec2::MIN);
        for corner in self.corners {
            let clip = clip_from_world * corner.extend(1.0);
            // A corner behind the eye stands for the whole picture.
            if clip.w <= 0.0 {
                return target;
            }
            let at = clip.truncate().truncate() / clip.w;
            min = min.min(at);
            max = max.max(at);
        }
        let covered = (max.min(Vec2::ONE) - min.max(Vec2::NEG_ONE)).max(Vec2::ZERO) * 0.5;
        (covered * target.as_vec2()).ceil().as_uvec2().min(target)
    }
}

// A frustum through a rectangle off to the side of the camera: left, right, bottom and top
// are the rectangle's edges on the near plane, in view space. Bevy's reverse Z, to infinity,
// as its perspective projection.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Opening {
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
    near: f32,
}

impl Default for Opening {
    fn default() -> Self {
        Self { left: -0.1, right: 0.1, bottom: -0.1, top: 0.1, near: 0.1 }
    }
}

impl CameraProjection for Opening {
    fn get_clip_from_view(&self) -> Mat4 {
        let Self { left, right, bottom, top, near } = *self;
        Mat4::from_cols(
            Vec4::new(2.0 * near / (right - left), 0.0, 0.0, 0.0),
            Vec4::new(0.0, 2.0 * near / (top - bottom), 0.0, 0.0),
            Vec4::new((right + left) / (right - left), (top + bottom) / (top - bottom), 0.0, -1.0),
            Vec4::new(0.0, 0.0, near, 0.0),
        )
    }

    fn get_clip_from_view_for_sub(&self, _sub_view: &SubCameraView) -> Mat4 {
        self.get_clip_from_view()
    }

    // Its shape is the mirror's, whatever the image's.
    fn update(&mut self, _width: f32, _height: f32) {}

    fn far(&self) -> f32 {
        FAR
    }

    // As Bevy's: bottom right, top right, top left, bottom left, near then far, with z
    // negative in front.
    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        let Self { left, right, bottom, top, near } = *self;
        let at = |x: f32, y: f32, z: f32| Vec3A::new(x * z.abs() / near, y * z.abs() / near, z);
        [
            at(right, bottom, z_near),
            at(right, top, z_near),
            at(left, top, z_near),
            at(left, bottom, z_near),
            at(right, bottom, z_far),
            at(right, top, z_far),
            at(left, top, z_far),
            at(left, bottom, z_far),
        ]
    }
}
