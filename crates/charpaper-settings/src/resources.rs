use bevy::prelude::*;

use crate::SavedState;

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
