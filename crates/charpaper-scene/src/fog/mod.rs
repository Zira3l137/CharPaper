// Volumetric fog. Each fog object named in suite.toml gets a box of fog shaped by its mesh's
// bounds, and its own mesh is hidden. The sky and the lights light it, and every light that
// does adds to the work of every pixel the fog covers, so the camera only does fog while there
// is fog to draw. pass.rs draws it.

mod noise;
mod pass;

pub(crate) use pass::FogPass;

use bevy::camera::primitives::Aabb;
use bevy::light::FogVolume;
use bevy::light::VolumetricLight;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;
use charpaper_settings::Graphics;
use charpaper_suite::Medium;
use charpaper_suite::ResolvedLook;

use crate::SceneSet;
use crate::camera::SceneCamera;
use crate::environment::ShownEnvironment;
use crate::environment::SpawnEnvironmentScenes;
use crate::environment::listed;
use crate::environment::shown_environment;
use crate::fog::pass::DensityNoise;
use crate::fog::pass::SceneFog;
use crate::look::ActiveLook;
use crate::look::look_needs_applying;
use crate::stage::StageOf;
use crate::suite::ActiveSuite;

pub(crate) struct FogPlugin;

impl Plugin for FogPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(pass::FogPassPlugin).add_observer(spawn_fog).add_systems(
            Update,
            light_fog
                .run_if(look_needs_applying.or_eager(any_match_filter::<Changed<Graphics>>))
                .in_set(SceneSet::Run)
                .after(SpawnEnvironmentScenes),
        );
    }
}

fn spawn_fog(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    stages: Query<(&ShownEnvironment, Option<&ActiveSuite>)>,
    children: Query<&Children>,
    names: Query<&Name>,
    bounds: Query<&Aabb, With<Mesh3d>>,
) {
    let Some((shown, suite)) = stages.iter().find(|(shown, _)| shown.root == Some(ready.entity))
    else {
        return;
    };
    let Some(environment) = shown_environment(suite, shown) else {
        return;
    };

    for (name, fog) in &environment.settings.fog {
        let Some(object) = children
            .iter_descendants(ready.entity)
            .find(|&e| names.get(e).is_ok_and(|n| n.as_str() == name))
        else {
            warn!("environment {:?} has no fog object {name:?}", environment.name);
            continue;
        };

        // A glTF mesh spawns as one child per primitive, each with bounds in the object's
        // own space.
        let meshes: Vec<Entity> = children
            .get(object)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&e| bounds.contains(e))
            .collect();
        let (min, max) = meshes
            .iter()
            .filter_map(|&e| bounds.get(e).ok())
            .map(|b| (Vec3::from(b.min()), Vec3::from(b.max())))
            .reduce(|(a_min, a_max), (b_min, b_max)| (a_min.min(b_min), a_max.max(b_max)))
            .unwrap_or((Vec3::NEG_ONE, Vec3::ONE));
        for mesh in meshes {
            commands.entity(mesh).insert(Visibility::Hidden);
        }

        // Bevy's fog fills a 1 m cube, so the box's size is its scale. Never quite flat: the
        // fog shader needs the inverse of this scale.
        let size = (max - min).max(Vec3::splat(0.001));
        let medium = fog.medium();
        let mut fog_box = commands.spawn((
            Name::new(format!("Fog {name}")),
            volume(&medium),
            Transform::from_translation((min + max) / 2.0).with_scale(size),
            ChildOf(object),
        ));
        if let Some(noise) = medium.noise {
            fog_box.insert(DensityNoise(noise));
        }
    }
}

fn volume(medium: &Medium) -> FogVolume {
    let [r, g, b] = medium.color;
    FogVolume {
        fog_color: Color::linear_rgb(r, g, b),
        density_factor: medium.density,
        absorption: medium.absorption,
        scattering: medium.scattering,
        scattering_asymmetry: medium.anisotropy,
        ..default()
    }
}

type FogLights<'w, 's> = Query<
    'w,
    's,
    Has<DirectionalLight>,
    Or<(With<DirectionalLight>, With<PointLight>, With<SpotLight>)>,
>;

fn light_fog(
    mut commands: Commands,
    stages: Query<(
        Entity,
        &Graphics,
        Option<&ActiveLook>,
        &ShownEnvironment,
        Option<&ActiveSuite>,
    )>,
    cameras: Query<Entity, With<SceneCamera>>,
    stage_of: StageOf,
    volumes: Query<(), With<FogVolume>>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    lights: FogLights,
) {
    for (stage, graphics, look, shown, suite) in &stages {
        // Only this stage's fog counts: the fog boxes are under its environment.
        let has_fog = shown
            .root
            .is_some_and(|root| children.iter_descendants(root).any(|e| volumes.contains(e)));
        let on = graphics.fog && has_fog;
        for camera in cameras.iter().filter(|&camera| stage_of.get(camera) == Some(stage)) {
            if on {
                commands.entity(camera).insert(scene_fog(graphics));
            } else {
                commands.entity(camera).remove::<SceneFog>();
            }
        }
        let Some(root) = shown.root else {
            continue;
        };
        let shadows = look
            .map_or_else(ResolvedLook::default, |look| {
                ResolvedLook::new(&look.0, shown.name.as_deref())
            })
            .shadows;
        let settings = shown_environment(suite, shown).map(|e| &e.settings);
        let skipped = settings.map(|s| s.no_volume_scatter.as_slice()).unwrap_or_default();
        let unshadowed = settings.map(|s| s.no_shadows.as_slice()).unwrap_or_default();
        let lit = Lit { on, shadows, skipped, unshadowed };
        light_volumes(&mut commands, root, lit, &children, &parents, &names, &lights);
    }
}

struct Lit<'a> {
    on: bool,
    shadows: bool,
    skipped: &'a [String],
    unshadowed: &'a [String],
}

fn light_volumes(
    commands: &mut Commands,
    root: Entity,
    Lit { on, shadows, skipped, unshadowed }: Lit,
    children: &Query<&Children>,
    parents: &Query<&ChildOf>,
    names: &Query<&Name>,
    lights: &FogLights,
) {
    for entity in children.iter_descendants(root) {
        let Ok(directional) = lights.get(entity) else {
            continue;
        };
        let skip = listed(skipped, entity, names, parents);
        let shadowed = shadows && !listed(unshadowed, entity, names, parents);
        // A sun lights fog through its shadow map, so without shadows it can't.
        if on && !skip && (shadowed || !directional) {
            commands.entity(entity).insert(VolumetricLight);
        } else {
            commands.entity(entity).remove::<VolumetricLight>();
        }
    }
}

fn scene_fog(graphics: &Graphics) -> SceneFog {
    SceneFog {
        max_steps: graphics.fog_quality.max_steps(),
        step_length: graphics.fog_quality.step_length(),
        dithering: graphics.fog_dithering,
        downscale: graphics.fog_resolution.downscale(),
        density: graphics.fog_density.max(0.0),
    }
}
