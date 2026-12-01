use std::time::Duration;

use bevy::prelude::*;
use charpaper_anim::Actor;
use charpaper_anim::Event;
use charpaper_anim::Rig;

pub(crate) struct BoundActor {
    mixer: Actor,
    nodes: Vec<Entity>,
    events: Vec<Event>,
}

impl BoundActor {
    pub(crate) fn bind(
        entities: impl IntoIterator<Item = Entity>,
        named: &Query<(&Name, &Transform)>,
        slots: usize,
        fade: Duration,
    ) -> Self {
        let mut rig = Rig::default();
        let mut nodes = Vec::new();
        for entity in entities {
            if let Ok((name, transform)) = named.get(entity) {
                rig.nodes.push((name.to_string(), to_anim(transform)));
                nodes.push(entity);
            }
        }
        Self { mixer: Actor::new(rig, slots, fade.as_secs_f32()), nodes, events: Vec::new() }
    }

    pub(crate) fn node(&self, name: &str) -> Option<Entity> {
        let index = self.mixer.rig().nodes.iter().position(|(own, _)| own == name)?;
        self.nodes.get(index).copied()
    }

    pub(crate) fn node_index(&self, entity: Entity) -> Option<usize> {
        self.nodes.iter().position(|&node| node == entity)
    }

    pub(crate) fn mixer(&self) -> &Actor {
        &self.mixer
    }

    pub(crate) fn mixer_mut(&mut self) -> &mut Actor {
        &mut self.mixer
    }

    pub(crate) fn advance(&mut self, timeline: f64, dt: f32) {
        self.events.clear();
        self.mixer.update(timeline, dt, &mut self.events);
    }

    pub(crate) fn write_pose(&self, transforms: &mut Query<&mut Transform>) {
        for (&entity, pose) in self.nodes.iter().zip(&self.mixer.pose().nodes) {
            if let Ok(mut transform) = transforms.get_mut(entity) {
                transform.set_if_neq(to_bevy(pose));
            }
        }
    }

    pub(crate) fn events(&self) -> &[Event] {
        &self.events
    }
}

pub(crate) fn to_anim(transform: &Transform) -> charpaper_anim::Transform {
    charpaper_anim::Transform {
        translation: transform.translation,
        rotation: transform.rotation,
        scale: transform.scale,
    }
}

pub(crate) fn to_bevy(transform: &charpaper_anim::Transform) -> Transform {
    Transform {
        translation: transform.translation,
        rotation: transform.rotation,
        scale: transform.scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_named_rest_transforms_and_only_changes_live_nodes_that_move() {
        #[derive(Resource)]
        struct TestActor(BoundActor);

        let mut world = World::new();
        let rest = Transform::from_xyz(2.0, 3.0, 4.0)
            .with_rotation(Quat::from_rotation_y(0.5))
            .with_scale(Vec3::new(1.0, 2.0, 3.0));
        let live = world.spawn((Name::new("live"), rest)).id();
        let gone = world.spawn((Name::new("gone"), Transform::default())).id();
        let unnamed = world.spawn(Transform::default()).id();
        let bound = world
            .run_system_cached_with(
                |In(entities): In<[Entity; 3]>, named: Query<(&Name, &Transform)>| {
                    BoundActor::bind(entities, &named, 1, Duration::ZERO)
                },
                [unnamed, gone, live],
            )
            .unwrap();
        assert_eq!(bound.node("live"), Some(live));
        assert_eq!(bound.node_index(live), Some(1));
        assert_eq!(bound.node_index(unnamed), None);
        assert_eq!(bound.mixer().rig().nodes[1].1, to_anim(&rest));

        world.insert_resource(TestActor(bound));
        world.despawn(gone);
        world.entity_mut(live).insert(Transform::default());
        let mut schedule = Schedule::default();
        schedule.add_systems(|actor: Res<TestActor>, mut transforms: Query<&mut Transform>| {
            actor.0.write_pose(&mut transforms);
        });
        for changed in [true, false] {
            world.clear_trackers();
            schedule.run(&mut world);
            let transform = world.entity(live).get_ref::<Transform>().unwrap();
            assert_eq!(*transform, rest);
            assert_eq!(transform.is_changed(), changed);
        }
    }
}
