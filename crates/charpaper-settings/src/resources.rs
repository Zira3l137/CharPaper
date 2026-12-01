use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::Hearing;
use crate::RenderSettings;
use crate::SavedState;
use crate::ScreenSettings;
use crate::StageSeeds;
use crate::SystemSettings;
use crate::UiState;
use crate::Volumes;

impl SavedState {
    /// Installs saved choices before the runtime plugins initialize their defaults.
    pub fn install(self, app: &mut App) {
        let Self { system, ui, render, screen, audio, hearing, stages } = self;
        app.insert_resource(system)
            .insert_resource(ui)
            .insert_resource(render)
            .insert_resource(screen)
            .insert_resource(audio)
            .insert_resource(hearing)
            .insert_resource(stages);
    }
}

/// The global resources saved together. The scene supplies the stage memories separately.
#[derive(SystemParam)]
pub struct SavedResources<'w> {
    system: Res<'w, SystemSettings>,
    ui: Res<'w, UiState>,
    render: Res<'w, RenderSettings>,
    screen: Res<'w, ScreenSettings>,
    audio: Res<'w, Volumes>,
    hearing: Res<'w, Hearing>,
}

pub fn saved_resources_changed(resources: SavedResources) -> bool {
    let SavedResources { system, ui, render, screen, audio, hearing } = resources;
    system.is_changed()
        || ui.is_changed()
        || render.is_changed()
        || screen.is_changed()
        || audio.is_changed()
        || hearing.is_changed()
}

impl SavedResources<'_> {
    pub fn snapshot(self, stages: StageSeeds) -> SavedState {
        let Self { system, ui, render, screen, audio, hearing } = self;
        SavedState {
            system: system.clone(),
            ui: ui.clone(),
            render: render.clone(),
            screen: screen.clone(),
            audio: audio.clone(),
            hearing: hearing.clone(),
            stages,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StageId;
    use crate::StageSeed;
    use crate::Tab;

    #[derive(Resource, Default)]
    struct Snapshots(Vec<SavedState>);

    #[test]
    fn installed_resources_are_captured_only_after_a_change() {
        let mut state = SavedState::default();
        state.ui.tab = Tab::Sound;
        state.audio.master = 0.75;
        state
            .stages
            .0
            .insert(StageId::FIRST, StageSeed { suite: Some("Demo".into()), ..default() });
        let mut app = App::new();
        state.clone().install(&mut app);
        let capture =
            |settings: SavedResources, stages: Res<StageSeeds>, mut seen: ResMut<Snapshots>| {
                seen.0.push(settings.snapshot(stages.clone()));
            };
        app.init_resource::<Snapshots>()
            .add_systems(Update, capture.run_if(saved_resources_changed));

        app.update();
        app.update();
        assert_eq!(app.world().resource::<Snapshots>().0, [state.clone()]);

        app.world_mut().resource_mut::<Hearing>().follow_cursor = true;
        app.update();
        let seen = &app.world().resource::<Snapshots>().0;
        assert_eq!(seen.len(), 2);
        state.hearing.follow_cursor = true;
        assert_eq!(seen[1], state);
    }
}
