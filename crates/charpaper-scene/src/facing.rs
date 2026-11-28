// Objects and bones that turn towards the camera, as a Blender Damped Track, Locked Track or
// Track To constraint aimed at a camera turns them. glTF can't carry constraints, so the
// add-on writes them into suite.toml and leaves them out of the file. Whichever camera a
// stage shows counts, the orbit camera too, wherever it moves.

use std::collections::HashMap;

use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy::transform::TransformSystems;
use charpaper_gaze::Eye;
use charpaper_gaze::Facing;
use charpaper_gaze::face;
use charpaper_gaze::from_blender;
use charpaper_suite::Aim;
use charpaper_suite::Axis;

use crate::camera::SceneView;
use crate::gaze;
use crate::stage::StageOf;
use crate::state::CharacterState;
use crate::suite::ActiveSuite;

pub(crate) struct FacingPlugin;

// After the pose and gaze, as a constraint comes after the action in Blender, and before
// physics, so a chain hanging from what turns swings from where it turned to.
impl Plugin for FacingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, find_facing).add_systems(
            PostUpdate,
            face_camera.after(gaze::aim).before(TransformSystems::Propagate),
        );
    }
}

#[derive(Component)]
pub(crate) struct FacesCamera {
    facing: Facing,
    influence: f32,
    // The rotation it has before it turns, which the turn starts from each frame.
    base: Quat,
    // What it wrote last frame. Anything else there now is a new pose from its animation.
    written: Option<Quat>,
}

// As anything is spawned, by its name: an object's node, or a bone under its armature. A mesh
// is named after its data, which in Blender is often the object's name too, so meshes don't
// count: the node above them turns, and they with it.
fn find_facing(
    mut commands: Commands,
    named: Query<(Entity, &Name), (Added<Name>, Without<Mesh3d>)>,
    stage_of: StageOf,
    stages: Query<(&ActiveSuite, &CharacterState)>,
    names: Query<&Name>,
    parents: Query<&ChildOf>,
) {
    for (entity, name) in &named {
        let Some((suite, state)) = stage_of.get(entity).and_then(|s| stages.get(s).ok()) else {
            continue;
        };
        let shown = state
            .environment
            .as_deref()
            .and_then(|shown| suite.environments.iter().find(|e| e.name == shown));
        let mut entries = suite
            .faces_camera
            .iter()
            .chain(shown.into_iter().flat_map(|e| &e.settings.faces_camera));
        let found = entries.find(|entry| match (&entry.object, &entry.bone, &entry.armature) {
            (Some(object), ..) => object == name.as_str(),
            (None, Some(bone), Some(armature)) => {
                bone == name.as_str()
                    && parents
                        .iter_ancestors(entity)
                        .any(|a| names.get(a).is_ok_and(|n| n.as_str() == armature))
            }
            _ => false,
        });
        let Some(entry) = found else {
            continue;
        };
        let facing = match entry.constraint {
            Aim::DampedTrack => Facing::Damped { track: axis(entry.track) },
            Aim::LockedTrack => Facing::Locked {
                track: axis(entry.track),
                lock: axis(entry.lock.unwrap_or(Axis::Z)),
            },
            Aim::TrackTo => Facing::TrackTo {
                track: axis(entry.track),
                up: axis(entry.up.unwrap_or(Axis::Z)),
                target_up: entry.target_z.unwrap_or(false),
            },
        };
        let influence = entry.influence.unwrap_or(1.0);
        debug!("{name} faces the camera: {:?}", entry.constraint);
        commands.entity(entity).insert(FacesCamera {
            facing,
            influence,
            base: Quat::IDENTITY,
            written: None,
        });
    }
}

fn axis(axis: Axis) -> Vec3 {
    from_blender(match axis {
        Axis::X => Vec3::X,
        Axis::Y => Vec3::Y,
        Axis::Z => Vec3::Z,
        Axis::NegX => Vec3::NEG_X,
        Axis::NegY => Vec3::NEG_Y,
        Axis::NegZ => Vec3::NEG_Z,
    })
}

// The camera is where it ended up last frame: the view only gets its final place, parallax
// and all, after propagation. A frame late is too little to see, and gaze takes the same.
pub(crate) fn face_camera(
    mut facing: Query<(Entity, &mut FacesCamera)>,
    mut transforms: Query<&mut Transform>,
    parents: Query<&ChildOf>,
    views: Query<(&GlobalTransform, &ChildOf), With<SceneView>>,
    stage_of: StageOf,
) {
    if facing.is_empty() {
        return;
    }
    let eyes: HashMap<Entity, Eye> = views
        .iter()
        .map(|(global, stage)| {
            (stage.parent(), Eye { position: global.translation(), rotation: global.rotation() })
        })
        .collect();
    // Parents first, so what hangs from a turned bone turns from where that one ended up.
    let mut order: Vec<(usize, Entity)> =
        facing.iter().map(|(entity, _)| (parents.iter_ancestors(entity).count(), entity)).collect();
    order.sort_unstable();

    for (_, entity) in order {
        let Some(eye) = stage_of.get(entity).and_then(|stage| eyes.get(&stage)) else {
            continue;
        };
        let (Ok((_, mut faces)), Ok(local)) = (facing.get_mut(entity), transforms.get(entity))
        else {
            continue;
        };
        let local = *local;
        if faces.written != Some(local.rotation) {
            faces.base = local.rotation;
        }
        let parent = parents
            .get(entity)
            .map_or(Affine3A::IDENTITY, |parent| world(parent.parent(), &parents, &transforms));
        let (_, parent_rotation, _) = parent.to_scale_rotation_translation();
        let rotation = parent_rotation * faces.base;
        let position = parent.transform_point3(local.translation);
        let Some(aimed) = face(&faces.facing, rotation, position, eye) else {
            continue;
        };
        let turned = rotation.slerp(aimed, faces.influence);
        let written = (parent_rotation.inverse() * turned).normalize();
        faces.written = Some(written);
        if let Ok(mut transform) = transforms.get_mut(entity) {
            transform.rotation = written;
        }
    }
}

// Worked out from the transforms as they are now, unlike GlobalTransform, which is last
// frame's until they are propagated.
fn world(
    entity: Entity,
    parents: &Query<&ChildOf>,
    transforms: &Query<&mut Transform>,
) -> Affine3A {
    std::iter::once(entity)
        .chain(parents.iter_ancestors(entity))
        .filter_map(|e| transforms.get(e).ok())
        .fold(Affine3A::IDENTITY, |below, transform| transform.compute_affine() * below)
}
