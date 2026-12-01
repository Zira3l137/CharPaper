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
