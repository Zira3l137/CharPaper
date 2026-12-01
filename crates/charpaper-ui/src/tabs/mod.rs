// A module per tab, each laying out its page of sections and rows. Rows need nothing else; a
// tab's plugin only keeps up the few parts that are not rows, such as the outfit grid.

pub(crate) mod character;
pub(crate) mod look;
pub(crate) mod outfit;
pub(crate) mod performance;
mod presets;
pub(crate) mod settings;
pub(crate) mod sound;

use bevy::prelude::*;

pub(crate) struct TabsPlugin;

impl Plugin for TabsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            character::CharacterPlugin,
            outfit::OutfitPlugin,
            look::LookPlugin,
            presets::PresetsPlugin,
            settings::SettingsPlugin,
            sound::SoundPlugin,
        ));
    }
}
