// Our own cameras do all the rendering. Each exported camera is loaded as a rig whose own
// Camera is switched off; the stage's view copies the rig's transform, and every camera under
// it the rig's projection. Only the rig in use is loaded, as a child of its stage.

use std::collections::HashSet;

use bevy::gltf::GltfLoaderSettings;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;
use charpaper_suite::CameraEntry;
use charpaper_suite::ClipFile;
use charpaper_suite::ClipMode;
use charpaper_suite::ExportedCamera;
use charpaper_suite::ORBIT_CAMERA;

use crate::assets::asset_path;
use crate::camera::SceneCamera;
use crate::camera::SceneView;
use crate::camera::focus::FocusTarget;
use crate::camera::orbit::OrbitCamera;
use crate::camera::orbit::update_camera_transform;
use crate::camera::parallax::Sway;
use crate::character::Armature;
use crate::props::PropActor;
use crate::props::rig_of;
use crate::stage::Stage;
use crate::stage::StageOf;
use crate::state::CharacterState;
use crate::state::prefer;
use crate::suite::ActiveSuite;
use crate::suite::Remembered;

#[derive(Component, Default)]
pub(crate) struct ShownRig {
    pub name: Option<String>,
    pub root: Option<Entity>,
    pub loading: Option<(Handle<Gltf>, ExportedCamera)>,
}

#[derive(Component)]
pub(crate) struct CameraRig {
    pub name: String,
    pub settings: CameraEntry,
    node: Option<String>,
    clip: Option<ClipFile>,
    _file: Handle<Gltf>,
}

#[derive(Component)]
pub(crate) struct Lens(pub Entity);

#[derive(Component, Default)]
pub(crate) struct Following(Option<String>);

impl Following {
    pub fn name(&self) -> Option<&str> {
        self.0.as_deref()
    }
}

pub(crate) fn choose_camera(
    mut stages: Query<(&ActiveSuite, &Remembered, &mut CharacterState), Added<ActiveSuite>>,
) {
    for (suite, remembered, mut state) in &mut stages {
        state.camera = match suite.remembered(remembered).camera.as_deref() {
            Some(ORBIT_CAMERA) if suite.orbit() => None,
            Some(ORBIT_CAMERA) => suite.default_camera.clone(),
            remembered => prefer(
                remembered.map(str::to_string),
                |name| suite.cameras.iter().any(|c| c.name == name),
                suite.default_camera.clone(),
            ),
        };
    }
}

// Loaded as a whole Gltf for its clip: asking for a missing #Animation0 label would fail
// every static camera.
pub(crate) fn switch_rig(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut stages: Query<(&CharacterState, Option<&ActiveSuite>, &mut ShownRig)>,
) {
    for (state, suite, mut shown) in &mut stages {
        if shown.name == state.camera {
            continue;
        }
        let Some(suite) = suite else {
            continue;
        };
        if let Some(root) = shown.root.take() {
            commands.entity(root).despawn();
        }
        shown.name = state.camera.clone();
        shown.loading = state
            .camera
            .as_ref()
            .and_then(|name| suite.cameras.iter().find(|c| &c.name == name))
            .map(|camera| {
                let file = assets
                    .load_builder()
                    .with_settings(|s: &mut GltfLoaderSettings| {
                        s.load_lights = false;
                        s.load_animations = false;
                    })
                    .load(asset_path(suite, &camera.file));
                (file, camera.clone())
            });
    }
}

pub(crate) fn spawn_rig(
    mut commands: Commands,
    mut stages: Query<(Entity, &mut ShownRig)>,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
) {
    for (stage, mut shown) in &mut stages {
        let (Some(name), Some((file, camera))) = (shown.name.clone(), shown.loading.clone()) else {
            continue;
        };
        if assets.load_state(file.id()).is_failed() {
            warn!("camera {name:?}: its file failed to load");
            shown.loading = None;
            continue;
        }
        let Some(gltf) = gltfs.get(&file) else {
            continue;
        };
        shown.loading = None;
        let Some(scene) = gltf.default_scene.clone().or_else(|| gltf.scenes.first().cloned())
        else {
            warn!("camera {name:?}: its file holds no scene");
            continue;
        };
        // On the timeline, so a camera keyed over the character's frames moves in step with it.
        let clip = camera.clip.map(|json| ClipFile {
            name: name.clone(),
            json,
            glb: Some(camera.file.clone()),
            mode: ClipMode::Timeline,
            label: None,
            gaze: false,
            reaction_only: false,
            cues: Vec::new(),
        });
        let rig =
            CameraRig { name, settings: camera.settings, node: camera.node, clip, _file: file };
        let root = commands
            .spawn((
                Name::new(format!("Camera rig {}", rig.name)),
                rig,
                FocusTarget::default(),
                WorldAssetRoot(scene),
                ChildOf(stage),
            ))
            .id();
        shown.root = Some(root);
    }
}

// An observer, so the rig's camera is off in the frame it spawns. A system would run a
// frame later and let it render once over the real one.
pub(crate) fn on_rig_ready(
    ready: On<WorldInstanceReady>,
    rigs: Query<(&CameraRig, &ChildOf)>,
    suites: Query<&ActiveSuite>,
    assets: Res<AssetServer>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform)>,
    mut cameras: Query<&mut Camera>,
    mut commands: Commands,
) {
    let Ok((rig, stage)) = rigs.get(ready.entity) else {
        return;
    };

    let lenses: Vec<Entity> =
        children.iter_descendants(ready.entity).filter(|&e| cameras.contains(e)).collect();
    for &lens in &lenses {
        if let Ok(mut camera) = cameras.get_mut(lens) {
            camera.is_active = false;
        }
    }

    let named = |lens: Entity, node: &str| nodes.get(lens).is_ok_and(|(n, _)| n.as_str() == node);
    let lens = match &rig.node {
        Some(node) => lenses.iter().copied().find(|&l| named(l, node)),
        None => lenses.first().copied(),
    };
    let Some(lens) = lens else {
        warn!("camera {:?}: its file holds no such camera", rig.name);
        return;
    };
    commands.entity(ready.entity).insert(Lens(lens));

    let (Some(clip), Ok(suite)) = (&rig.clip, suites.get(stage.parent())) else {
        info!("camera {:?} ready, static", rig.name);
        return;
    };
    let prop = PropActor::new(
        &rig.name,
        rig_of(ready.entity, &HashSet::new(), &children, &nodes),
        (std::slice::from_ref(clip), None),
        (&suite.0, &assets),
        None,
    );
    commands.entity(ready.entity).insert(prop);
    info!("camera {:?} ready, moving on the timeline", rig.name);
}

// GlobalTransform is written too, the cameras' as well as the view's, because propagation
// already ran this frame. The view's own transform counts from its stage. The projection is
// copied only on a switch or to a new camera: assigning it makes Bevy refit the aspect ratio.
// Parallax swings it last, around the orbit's focus, or for a suite's camera around the point
// in front of it as far away as the character is.
pub(crate) fn follow_selected(
    stages: Query<
        (&CharacterState, &GlobalTransform),
        (With<Stage>, Without<SceneView>, Without<SceneCamera>),
    >,
    rigs: Query<(&CameraRig, &Lens, &ChildOf)>,
    lenses: Query<(&GlobalTransform, &Projection), (Without<SceneView>, Without<SceneCamera>)>,
    mut views: Query<
        (
            Entity,
            &mut Transform,
            &mut GlobalTransform,
            &OrbitCamera,
            &mut Following,
            &ChildOf,
            &Sway,
        ),
        With<SceneView>,
    >,
    mut cameras: Query<
        (Ref<SceneCamera>, &mut GlobalTransform, &mut Projection, &ChildOf),
        Without<SceneView>,
    >,
    armatures: Query<
        (Entity, &GlobalTransform),
        (With<Armature>, Without<SceneView>, Without<SceneCamera>),
    >,
    stage_of: StageOf,
) {
    for (view, mut transform, mut global, orbit, mut following, stage, sway) in &mut views {
        let Ok((state, stage_global)) = stages.get(stage.parent()) else {
            continue;
        };
        let wanted = state.camera.as_deref();
        let lens = wanted
            .and_then(|name| {
                rigs.iter().find(|(rig, _, at)| rig.name == name && at.parent() == stage.parent())
            })
            .and_then(|(_, lens, _)| lenses.get(lens.0).ok());

        let (wanted_projection, switched) = match lens {
            Some((lens_global, lens_projection)) => {
                let switched = following.0.as_deref() != wanted;
                if switched {
                    following.0 = wanted.map(str::to_string);
                }
                *transform = lens_global.reparented_to(stage_global);
                (lens_projection.clone(), switched)
            }
            // The orbit camera's transform is kept by its handlers, so it's only taken over
            // here to lean, or on the way back from a rig. A rig still loading keeps the last
            // view instead of flashing the orbit camera.
            None if wanted.is_none() => {
                // Written only on a switch: a change to it resets TAA's history, which shows
                // as the picture trembling if it happens every frame.
                let switched = following.0.is_some();
                if switched {
                    following.0 = None;
                }
                if !switched && !sway.leaning() {
                    continue;
                }
                update_camera_transform(&mut transform, orbit);
                (Projection::default(), switched)
            }
            None => continue,
        };
        let pivot = match lens {
            None => orbit.focus,
            Some(_) => {
                let character = armatures
                    .iter()
                    .find(|(armature, _)| stage_of.get(*armature) == Some(stage.parent()))
                    .map(|(_, at)| {
                        stage_global.affine().inverse().transform_point3(at.translation())
                    });
                let ahead = transform.forward();
                let depth =
                    character.map_or(3.0, |at| (at - transform.translation).dot(*ahead)).max(0.5);
                transform.translation + ahead * depth
            }
        };
        sway.apply(&mut transform, pivot);
        *global = stage_global.mul_transform(*transform);
        for (camera, mut camera_global, mut projection, _) in
            cameras.iter_mut().filter(|(.., parent)| parent.parent() == view)
        {
            *camera_global = *global;
            if switched || camera.is_added() {
                *projection = wanted_projection.clone();
            }
        }
    }
}
