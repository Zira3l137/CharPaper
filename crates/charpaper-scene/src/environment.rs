// An environment is everything that lights the character: its .glb brings a scene with
// lights, its maps become the camera's sky and reflections. Maps missing next to a
// panorama are baked in the background the first time it shows, and appear when done.

use std::collections::HashMap;
use std::collections::HashSet;

use bevy::gltf::GltfLoaderSettings;
use bevy::light::EnvironmentMapLight;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::tasks::AsyncComputeTaskPool;
use bevy::tasks::Task;
use bevy::tasks::block_on;
use bevy::tasks::poll_once;
use bevy::world_serialization::WorldInstanceReady;
use charpaper_bake::BakeSettings;
use charpaper_suite::Environment;
use charpaper_suite::Suite;

use crate::SceneSet;
use crate::assets::GPU_ONLY;
use crate::assets::asset_path;
use crate::camera::SceneCamera;
use crate::look::LightTree;
use crate::props::PropActor;
use crate::props::light_of;
use crate::props::rig_of;
use crate::sky::SceneSky;
use crate::stage::StageOf;
use crate::state::CharacterState;
use crate::state::prefer;
use crate::suite::ActiveSuite;
use crate::suite::Remembered;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct SpawnEnvironmentScenes;

pub(crate) struct EnvironmentPlugin;

impl Plugin for EnvironmentPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_environment_ready)
            .add_observer(uncast_shadows)
            .add_systems(Update, choose_environment.in_set(SceneSet::Fill))
            .add_systems(
                Update,
                (
                    switch_environment,
                    finish_bakes,
                    equip_new_cameras,
                    spawn_environment_scenes.in_set(SpawnEnvironmentScenes),
                    bind_actors,
                )
                    .chain()
                    .in_set(SceneSet::Run),
            );
    }
}

#[derive(Component, Default)]
pub(crate) struct ShownEnvironment {
    pub name: Option<String>,
    pub root: Option<Entity>,
}

#[derive(Component)]
pub(crate) struct EnvironmentRoot {
    file: Handle<Gltf>,
}

#[derive(Component)]
pub(crate) struct AwaitingScene;

#[derive(Component, Default)]
pub(crate) struct Baking(pub HashMap<String, Task<Result<(), String>>>);

#[derive(Component)]
pub(crate) struct EnvironmentReady;

#[derive(Component)]
pub(crate) struct ActorsBound;

pub(crate) fn shown_environment<'a>(
    suite: Option<&'a ActiveSuite>,
    shown: &ShownEnvironment,
) -> Option<&'a Environment> {
    let name = shown.name.as_deref()?;
    suite?.environments.iter().find(|e| e.name == name)
}

// Whether suite.toml lists a light or a mesh, by its object's name or its data's: glTF puts
// both on a child of their object, named after the data.
pub(crate) fn listed(
    list: &[String],
    entity: Entity,
    names: &Query<&Name>,
    parents: &Query<&ChildOf>,
) -> bool {
    let named = |e: Entity| names.get(e).is_ok_and(|n| list.iter().any(|s| s == n.as_str()));
    named(entity) || parents.get(entity).is_ok_and(|p| named(p.parent()))
}

pub(crate) fn choose_environment(
    mut stages: Query<(&ActiveSuite, &Remembered, &mut CharacterState), Added<ActiveSuite>>,
) {
    for (suite, remembered, mut state) in &mut stages {
        state.environment = prefer(
            suite.remembered(remembered).environment,
            |name| suite.environments.iter().any(|e| e.name == name),
            suite.default_environment.clone(),
        );
    }
}

pub(crate) fn switch_environment(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut stages: Query<(
        Entity,
        &CharacterState,
        Option<&ActiveSuite>,
        &mut ShownEnvironment,
        &mut Baking,
    )>,
    cameras: Query<Entity, With<SceneCamera>>,
    stage_of: StageOf,
) {
    for (stage, state, suite, mut shown, mut baking) in &mut stages {
        if shown.name == state.environment {
            continue;
        }
        let Some(suite) = suite else {
            continue;
        };
        let cameras: Vec<Entity> =
            cameras.iter().filter(|&camera| stage_of.get(camera) == Some(stage)).collect();

        if let Some(root) = shown.root.take() {
            commands.entity(root).despawn();
        }
        for &camera in &cameras {
            commands.entity(camera).remove::<(SceneSky, EnvironmentMapLight)>();
        }
        shown.name = state.environment.clone();

        let Some(environment) = state
            .environment
            .as_ref()
            .and_then(|name| suite.environments.iter().find(|e| &e.name == name))
        else {
            continue;
        };

        for &camera in &cameras {
            attach_maps(&mut commands, camera, &assets, suite, environment);
        }
        if environment.needs_baking() && !baking.0.contains_key(&environment.name) {
            start_bake(&mut baking, suite, environment);
        }
        if let Some(scene) = &environment.scene {
            let file = assets
                .load_builder()
                .with_settings(|s: &mut GltfLoaderSettings| {
                    s.load_cameras = false;
                    s.load_animations = false;
                    s.load_meshes = GPU_ONLY;
                    s.load_materials = GPU_ONLY;
                })
                .load(asset_path(suite, scene));
            let root = commands
                .spawn((
                    Name::new(format!("Environment {}", environment.name)),
                    EnvironmentRoot { file },
                    AwaitingScene,
                    Transform::default(),
                    Visibility::default(),
                    ChildOf(stage),
                ))
                .id();
            shown.root = Some(root);
        }
        info!("environment {:?}", environment.name);
    }
}

// Brightness starts at 0; apply_look sets it right after.
fn attach_maps(
    commands: &mut Commands,
    camera: Entity,
    assets: &AssetServer,
    suite: &Suite,
    environment: &Environment,
) {
    let mut reflections = None;
    if let Some((diffuse, specular)) = environment.reflections() {
        let specular_map: Handle<Image> = assets.load(asset_path(suite, specular));
        reflections = Some(specular_map.clone());
        commands.entity(camera).insert(EnvironmentMapLight {
            diffuse_map: assets.load(asset_path(suite, diffuse)),
            specular_map,
            intensity: 0.0,
            ..default()
        });
    }
    if let Some(sky) = environment.sky() {
        commands.entity(camera).insert(SceneSky {
            image: assets.load(asset_path(suite, sky)),
            reflections,
            brightness: 0.0,
            rotation: Quat::IDENTITY,
            blur: 0.0,
        });
    }
}

fn start_bake(baking: &mut Baking, suite: &Suite, environment: &Environment) {
    let Some(panorama) = &environment.panorama else {
        return;
    };
    let panorama = suite.absolute(panorama);
    let folder = suite.absolute(&environment.folder());
    info!(
        "baking the missing maps of environment {:?} from {}; it shows without them until done",
        environment.name,
        panorama.display()
    );
    let task = AsyncComputeTaskPool::get().spawn(async move {
        charpaper_bake::bake(&panorama, &folder, &BakeSettings::default())
            .map(drop)
            .map_err(|e| e.to_string())
    });
    baking.0.insert(environment.name.clone(), task);
}

pub(crate) fn finish_bakes(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut stages: Query<(Entity, &mut Baking, &mut ActiveSuite, &mut ShownEnvironment)>,
    cameras: Query<Entity, With<SceneCamera>>,
    stage_of: StageOf,
) {
    for (stage, mut baking, mut suite, mut shown) in &mut stages {
        let mut finished = Vec::new();
        for (name, task) in &mut baking.0 {
            if let Some(result) = block_on(poll_once(task)) {
                finished.push((name.clone(), result));
            }
        }

        for (name, result) in finished {
            baking.0.remove(&name);
            if let Err(err) = result {
                warn!("cannot bake the maps of environment {name:?}: {err}");
                continue;
            }
            let files = suite.files.clone();
            let Some(environment) = suite.0.environments.iter_mut().find(|e| e.name == name) else {
                continue;
            };
            environment.find_maps(&files);
            info!("environment {name:?}: maps baked");

            if shown.name.as_deref() == Some(name.as_str()) {
                let environment = environment.clone();
                for camera in &cameras {
                    if stage_of.get(camera) == Some(stage) {
                        attach_maps(&mut commands, camera, &assets, &suite, &environment);
                    }
                }
                shown.set_changed();
            }
        }
    }
}

// A camera that comes later, for a screen added while the app runs, gets the maps too.
fn equip_new_cameras(
    mut commands: Commands,
    stages: Query<(&ActiveSuite, &ShownEnvironment)>,
    assets: Res<AssetServer>,
    cameras: Query<Entity, Added<SceneCamera>>,
    stage_of: StageOf,
) {
    for camera in &cameras {
        let Some((suite, shown)) = stage_of.get(camera).and_then(|s| stages.get(s).ok()) else {
            continue;
        };
        let shown = shown
            .name
            .as_ref()
            .and_then(|name| suite.environments.iter().find(|e| &e.name == name));
        if let Some(environment) = shown {
            attach_maps(&mut commands, camera, &assets, suite, environment);
        }
    }
}

fn spawn_environment_scenes(
    mut commands: Commands,
    roots: Query<(Entity, &EnvironmentRoot), With<AwaitingScene>>,
    gltfs: Res<Assets<Gltf>>,
    assets: Res<AssetServer>,
) {
    for (entity, root) in &roots {
        if assets.load_state(root.file.id()).is_failed() {
            warn!("the environment's file failed to load");
            commands.entity(entity).remove::<AwaitingScene>();
            continue;
        }
        let Some(gltf) = gltfs.get(&root.file) else {
            continue;
        };
        commands.entity(entity).remove::<AwaitingScene>();
        let Some(scene) = gltf.default_scene.clone().or_else(|| gltf.scenes.first().cloned())
        else {
            warn!("the environment's file holds no scene");
            continue;
        };
        commands.entity(entity).insert(WorldAssetRoot(scene));
    }
}

pub(crate) fn on_environment_ready(
    ready: On<WorldInstanceReady>,
    roots: Query<(), With<EnvironmentRoot>>,
    mut commands: Commands,
) {
    if roots.contains(ready.entity) {
        commands.entity(ready.entity).insert(EnvironmentReady);
    }
}

// Each of the environment's actors is the node of its name. Its clips move it and everything
// under it, apart from the actors under it, which move on their own.
fn bind_actors(
    mut commands: Commands,
    roots: Query<(Entity, &ChildOf), (With<EnvironmentReady>, Without<ActorsBound>)>,
    stages: Query<(Option<&ActiveSuite>, &ShownEnvironment)>,
    assets: Res<AssetServer>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform)>,
    lights: Query<AnyOf<(&PointLight, &SpotLight, &DirectionalLight)>>,
) {
    for (root, stage) in &roots {
        commands.entity(root).insert(ActorsBound);
        let Ok((suite, shown)) = stages.get(stage.parent()) else {
            continue;
        };
        let (Some(suite), Some(environment)) = (suite, shown_environment(suite, shown)) else {
            continue;
        };
        let named =
            |entity: Entity, name: &str| nodes.get(entity).is_ok_and(|(n, _)| n.as_str() == name);
        let mut found = Vec::new();
        for actor in &environment.actors {
            match children.iter_descendants(root).find(|&e| named(e, &actor.name)) {
                Some(entity) => found.push((actor, entity)),
                None => warn!(
                    "environment {:?}: no object {:?} for its clips",
                    environment.name, actor.name
                ),
            }
        }
        let actors: HashSet<Entity> = found.iter().map(|&(_, entity)| entity).collect();
        for (actor, entity) in found {
            let prop = PropActor::new(
                &actor.name,
                rig_of(entity, &actors, &children, &nodes),
                (&actor.clips, actor.default_clip.as_deref()),
                (&suite.0, &assets),
                light_of(entity, &children, &lights),
            );
            commands.entity(entity).insert(prop);
        }
    }
}

// Objects suite.toml lists under no_shadows. Bevy leaves them out of every shadow map, which
// also keeps an animated one from making lamps draw their shadows again each frame.
fn uncast_shadows(
    ready: On<WorldInstanceReady>,
    roots: Query<&ChildOf, With<EnvironmentRoot>>,
    stages: Query<(Option<&ActiveSuite>, &ShownEnvironment)>,
    meshes: Query<(), With<Mesh3d>>,
    tree: LightTree,
    mut commands: Commands,
) {
    let Ok(stage) = roots.get(ready.entity) else {
        return;
    };
    let Ok((suite, shown)) = stages.get(stage.parent()) else {
        return;
    };
    let Some(environment) = shown_environment(suite, shown) else {
        return;
    };
    let unshadowed = &environment.settings.no_shadows;
    if unshadowed.is_empty() {
        return;
    }
    for entity in tree.children.iter_descendants(ready.entity) {
        if meshes.contains(entity) && listed(unshadowed, entity, &tree.names, &tree.parents) {
            commands.entity(entity).insert(NotShadowCaster);
        }
    }
}
