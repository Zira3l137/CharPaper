use std::time::Duration;

use bevy::prelude::*;
use charpaper_scene::FocusedStage;
use charpaper_scene::{CameraChoice, CharacterState};

use crate::row::Step;
use crate::row::stepped;

// How long the steps must stop before a held choice is put in place.
const SETTLE: Duration = Duration::from_millis(300);

// Choices that load files: a suite, an environment, an exported camera. Picked with the wheel
// or a held arrow they wait here until the steps stop, so spinning past five environments
// loads one rather than five. Their rows already show them meanwhile.
pub(crate) struct HeldPlugin;

impl Plugin for HeldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Held>().add_systems(Update, apply_settled);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Loads {
    Suite,
    Environment,
    Camera,
}

impl Loads {
    fn current(self, state: &CharacterState) -> Option<String> {
        match self {
            Loads::Suite => state.suite.clone(),
            Loads::Environment => state.environment.clone(),
            Loads::Camera => state.camera.exported().map(str::to_string),
        }
    }

    fn select(self, state: &mut CharacterState, value: Option<String>) {
        match self {
            Loads::Suite => state.suite = value,
            Loads::Environment => state.environment = value,
            Loads::Camera => {
                state.camera = value.map_or(CameraChoice::Orbit, CameraChoice::Exported);
            }
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct Held(Vec<HeldChoice>);

struct HeldChoice {
    stage: Entity,
    suite: Option<String>,
    loads: Loads,
    value: Option<String>,
    at: Duration,
}

impl HeldChoice {
    fn belongs_to(&self, stage: Entity, state: &CharacterState) -> bool {
        self.stage == stage && self.suite == state.suite
    }
}

// What the row shows, and where its next step starts from: the held choice, or else the one in
// place. None without a stage.
pub(crate) fn current(world: &World, loads: Loads) -> Option<Option<String>> {
    let stage = world.get_resource::<FocusedStage>()?.0?;
    let state = world.get::<CharacterState>(stage)?;
    let held = world
        .resource::<Held>()
        .0
        .iter()
        .find(|choice| choice.loads == loads && choice.belongs_to(stage, state));
    Some(held.map_or_else(|| loads.current(state), |choice| choice.value.clone()))
}

// The `change` of these rows. A click's choice is put in place at once, and drops anything held
// for the row, which would otherwise land after it.
pub(crate) fn step(world: &mut World, loads: Loads, options: &[Option<String>], step: &Step) {
    let Some(next) = current(world, loads).and_then(|current| stepped(options, &current, step))
    else {
        return;
    };
    let Some(stage) = world.resource::<FocusedStage>().0 else {
        return;
    };
    let Some(state) = world.get::<CharacterState>(stage) else {
        return;
    };
    let suite = state.suite.clone();
    let now = world.resource::<Time<Real>>().elapsed();
    let mut held = world.resource_mut::<Held>();
    held.0.retain(|choice| choice.stage != stage || choice.loads != loads);
    if step.continuous {
        held.0.push(HeldChoice { stage, suite, loads, value: next, at: now });
        return;
    }
    if let Some(mut state) = world.get_mut::<CharacterState>(stage) {
        loads.select(&mut state, next);
    }
}

fn apply_settled(
    time: Res<Time<Real>>,
    mut held: ResMut<Held>,
    mut stages: Query<&mut CharacterState>,
) {
    // Read first: touching `held` mutably would mark it changed every frame.
    if held.0.is_empty() {
        return;
    }
    let now = time.elapsed();
    held.0.retain(|choice| {
        let Ok(mut state) = stages.get_mut(choice.stage) else {
            return false;
        };
        if choice.suite != state.suite {
            return false;
        }
        if now.saturating_sub(choice.at) < SETTLE {
            return true;
        }
        choice.loads.select(&mut state, choice.value.clone());
        false
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row::Change;

    #[test]
    fn a_held_choice_settles_on_its_own_stage() {
        let mut app = App::new();
        app.add_plugins(HeldPlugin).init_resource::<Time<Real>>();
        let world = app.world_mut();
        let first = world.spawn(CharacterState::default()).id();
        let second = world.spawn(CharacterState::default()).id();
        world.insert_resource(FocusedStage(Some(first)));
        let wheel = Step { change: Change::By(1), continuous: true };
        step(world, Loads::Camera, &[None, Some("close".into())], &wheel);

        world.insert_resource(FocusedStage(Some(second)));
        assert_eq!(current(world, Loads::Camera), Some(None));
        world.resource_mut::<Time<Real>>().advance_by(SETTLE);
        app.update();
        assert_eq!(
            app.world().get::<CharacterState>(first).unwrap().camera,
            CameraChoice::Exported("close".into())
        );
        assert_eq!(app.world().get::<CharacterState>(second).unwrap().camera, CameraChoice::Unset);
    }

    #[test]
    fn a_held_choice_expires_when_its_suite_changes() {
        let mut app = App::new();
        app.add_plugins(HeldPlugin).init_resource::<Time<Real>>();
        let world = app.world_mut();
        let stage = world.spawn(CharacterState::default()).id();
        world.insert_resource(FocusedStage(Some(stage)));
        let wheel = Step { change: Change::By(1), continuous: true };
        step(world, Loads::Camera, &[None, Some("close".into())], &wheel);
        world.get_mut::<CharacterState>(stage).unwrap().suite = Some("new".into());
        world.resource_mut::<Time<Real>>().advance_by(SETTLE);
        app.update();
        assert_eq!(app.world().get::<CharacterState>(stage).unwrap().camera, CameraChoice::Unset);
        assert!(app.world().resource::<Held>().0.is_empty());
    }
}
