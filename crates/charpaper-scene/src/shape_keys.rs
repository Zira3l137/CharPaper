use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::VisibilitySystems;
use bevy::ecs::entity::EntityHashMap;
use bevy::light::SimulationLightSystems;
use bevy::mesh::morph::MeshMorphWeights;
use bevy::mesh::morph::MorphWeights;
use bevy::pbr::check_entities_needing_specialization;
use bevy::prelude::*;

use crate::dither::DitheredMaterial;
use crate::mirror::MirrorMaterial;

// Works around a bug in Bevy 0.19.1, still there in 0.20.0, that leaves a mesh's shape keys
// frozen from the moment it comes into view until something about the mesh changes.
//
// The render world finds a mesh's shape key weights on the GPU through a slot it gives the
// mesh in prepare_morph_descriptors (bevy_pbr/src/render/morph.rs), and only gives one to a
// mesh it already knows. It learns of a mesh coming into view later that same frame, in
// collect_meshes_for_gpu_building, so it writes that mesh down with no slot, and writes it
// again only when the mesh moves, changes or leaves view. A skinned mesh gets away with it
// only while its bones move: its bounds follow them. Other meshes with shape keys stay frozen,
// and so does a skinned one whose bones hold still, as in the thumbnail studio, depending on
// when each came into view, which looks random from outside.
//
// Marking the bounds of every such mesh changed each frame it is in view has the render world
// write it down again, by then with its slot. It costs about what a skinned mesh costs anyway.
// Check whether this is still needed on every Bevy upgrade.
pub(crate) struct ShapeKeysPlugin;

impl Plugin for ShapeKeysPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            rewrite_shape_keyed
                .after(VisibilitySystems::MarkNewlyHiddenEntitiesInvisible)
                .after(SimulationLightSystems::CheckLightVisibility)
                .before(check_entities_needing_specialization::<StandardMaterial>)
                .before(check_entities_needing_specialization::<DitheredMaterial>)
                .before(check_entities_needing_specialization::<MirrorMaterial>),
        );
    }
}

#[derive(Default)]
struct MorphHistory {
    // The value says whether the pipeline has been refreshed for this run of visible frames.
    previous: EntityHashMap<bool>,
    current: EntityHashMap<bool>,
}

fn rewrite_shape_keyed(
    mut meshes: Query<(Entity, &ViewVisibility, &MeshMorphWeights, &mut Mesh3d, Option<&mut Aabb>)>,
    weights: Query<&MorphWeights>,
    mut history: Local<MorphHistory>,
) {
    let history = &mut *history;
    for (entity, visibility, morphs, mut mesh, bounds) in &mut meshes {
        if !visibility.get() {
            continue;
        }
        if let Some(mut bounds) = bounds {
            bounds.set_changed();
        }
        if let MeshMorphWeights::Reference(source) = morphs
            && !weights.contains(*source)
        {
            continue;
        }

        // The first pipeline lacks HAS_PREVIOUS_MORPH. Refresh it once Bevy can extract
        // both frames' weights. Changing the bounds doesn't invalidate this pipeline.
        let previous = history.previous.get(&entity).copied();
        if previous == Some(false) {
            mesh.set_changed();
        }
        history.current.insert(entity, previous.is_some());
    }
    std::mem::swap(&mut history.previous, &mut history.current);
    history.current.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refreshes_once_after_morph_history_exists() {
        let mut world = World::new();
        let source = world.spawn_empty().id();
        let mesh = world
            .spawn((
                Mesh3d::default(),
                ViewVisibility::VISIBLE,
                MeshMorphWeights::Reference(source),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(rewrite_shape_keyed);

        for (visibility, provide_weights, changed) in [
            (ViewVisibility::VISIBLE, false, false),
            (ViewVisibility::VISIBLE, true, false),
            (ViewVisibility::VISIBLE, false, true),
            (ViewVisibility::VISIBLE, false, false),
            (ViewVisibility::HIDDEN, false, false),
            (ViewVisibility::VISIBLE, false, false),
            (ViewVisibility::VISIBLE, false, true),
            (ViewVisibility::VISIBLE, false, false),
        ] {
            if provide_weights {
                world.entity_mut(source).insert(MorphWeights::new(vec![0.8], None).unwrap());
            }
            world.entity_mut(mesh).insert(visibility);
            world.clear_trackers();
            schedule.run(&mut world);
            assert_eq!(world.entity(mesh).get_ref::<Mesh3d>().unwrap().is_changed(), changed);
        }
    }
}
