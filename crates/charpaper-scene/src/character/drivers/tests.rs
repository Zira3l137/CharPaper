use std::collections::BTreeMap;

use bevy::transform::TransformPlugin;
use bevy::transform::TransformSystems;
use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
struct Reference {
    drivers: DriversFile,
    samples: Vec<Sample>,
}

#[derive(Deserialize)]
struct Sample {
    name: String,
    nodes: BTreeMap<String, GltfTransform>,
    expected: BTreeMap<String, f32>,
}

#[derive(Deserialize)]
#[serde(default)]
struct GltfTransform {
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
}

impl Default for GltfTransform {
    fn default() -> Self {
        Self { translation: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] }
    }
}

impl GltfTransform {
    fn transform(&self) -> Transform {
        Transform {
            translation: self.translation.into(),
            rotation: Quat::from_array(self.rotation).normalize(),
            scale: self.scale.into(),
        }
    }
}

#[test]
fn evaluates_blenders_drivers_at_rest_and_in_pose() {
    let fixture: Reference = serde_json::from_str(include_str!("reference.json")).unwrap();
    assert_eq!(fixture.drivers.version, DriversFile::VERSION);
    let rest = &fixture.samples[0];
    let mut app = App::new();
    app.add_plugins(TransformPlugin)
        .add_systems(PostUpdate, drive_shape_keys.after(TransformSystems::Propagate));
    let world = app.world_mut();
    let armature = world
        .spawn(Transform::from_xyz(3.0, -1.0, 0.5).with_rotation(Quat::from_rotation_y(0.41)))
        .id();
    let mut nodes = BTreeMap::new();
    let mut parent = armature;
    for name in ["Rig", "Root", "Child"] {
        let entity =
            world.spawn((Name::new(name), rest.nodes[name].transform(), ChildOf(parent))).id();
        nodes.insert(name, entity);
        parent = entity;
    }
    let rest_pose = world
        .run_system_cached_with(
            |In(armature): In<Entity>,
             children: Query<&Children>,
             parents: Query<&ChildOf>,
             names: Query<&Name>,
             transforms: Query<&Transform>| {
                capture_rest_pose(armature, &children, &parents, &names, &transforms)
            },
            armature,
        )
        .unwrap();
    let key_names: Vec<_> = rest.expected.keys().cloned().collect();
    let skin = world.spawn(MorphWeights::new(vec![0.0; key_names.len()], None).unwrap()).id();
    let objects = SkinObjects(vec![("Skin".into(), skin)]);
    let meshes = [MeshShapeKeys { node: "Skin".into(), keys: key_names.clone() }];
    let keys = SkinKeys { objects: &objects, meshes: &meshes };
    let bound = fixture
        .drivers
        .drivers
        .iter()
        .map(|entry| bind(entry, &fixture.drivers, &keys, &rest_pose).unwrap())
        .collect();
    let (drivers, cyclic) = in_running_order(bound);
    assert!(!cyclic);
    world.spawn(ShapeKeyDrivers { armature, drivers });

    for sample in fixture.samples {
        for (name, &entity) in &nodes {
            app.world_mut().entity_mut(entity).insert(sample.nodes[*name].transform());
        }
        app.update();
        let weights = app.world().get::<MorphWeights>(skin).unwrap().weights();
        for (key, &actual) in key_names.iter().zip(weights) {
            let expected = sample.expected[key];
            assert!(
                (actual - expected).abs() < 0.0005,
                "{} / {key}: CharPaper {actual}, Blender {expected}",
                sample.name,
            );
        }
    }
}
