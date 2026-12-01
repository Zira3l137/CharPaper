// A module per tab, each laying out its page of sections and rows. Rows need nothing else; a
// tab's plugin only keeps up the few parts that are not rows, such as the outfit grid.

pub(crate) mod character;
pub(crate) mod graphics;
mod look;
pub(crate) mod outfit;
mod presets;
pub(crate) mod settings;
pub(crate) mod sound;

use bevy::prelude::*;
use charpaper_scene::ActiveLook;
use charpaper_scene::ActiveSuite;
use charpaper_scene::AvailableSuites;
use charpaper_scene::CharacterClips;
use charpaper_scene::CharacterState;
use charpaper_scene::Expressions;
use charpaper_scene::FocusedStage;
use charpaper_scene::Soundscape;
use charpaper_scene::Stage;
use charpaper_scene::StageKey;
use charpaper_settings::GazeSettings;
use charpaper_settings::Graphics;
use charpaper_settings::GraphicsCards;
use charpaper_settings::Hearing;
use charpaper_settings::Monitors;
use charpaper_settings::MusicSettings;
use charpaper_settings::PhysicsSettings;
use charpaper_settings::RenderSettings;
use charpaper_settings::ScreenSettings;
use charpaper_settings::StartAtLogin;
use charpaper_settings::SystemSettings;
use charpaper_settings::UiState;
use charpaper_settings::UpdateCheck;
use charpaper_settings::UpdateStatus;
use charpaper_settings::ViewSettings;
use charpaper_settings::Volumes;

use crate::held::Held;
use crate::locale::Locale;
use crate::row::Row;
use crate::row::RowsDirty;
use settings::PickedMonitor;

pub(crate) struct TabsPlugin;

impl Plugin for TabsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            character::CharacterPlugin,
            outfit::OutfitPlugin,
            graphics::GraphicsPlugin,
            presets::PresetsPlugin,
            settings::SettingsPlugin,
            sound::SoundPlugin,
        ));
    }
}

type StageSources = (
    Changed<CharacterState>,
    Changed<ActiveSuite>,
    Changed<ActiveLook>,
    Changed<Graphics>,
    Changed<GazeSettings>,
    Changed<ViewSettings>,
    Changed<MusicSettings>,
    Changed<PhysicsSettings>,
    Changed<Soundscape>,
    Changed<Expressions>,
    Changed<CharacterClips>,
    Changed<StageKey>,
);

// Whether anything the rows read from has changed, which is when they work out what they show
// again. A row reading from something new adds it here. Moving the focus to another stage
// changes all that the stage gives them.
pub(crate) fn sources_changed(
    focus: Res<FocusedStage>,
    stages: Query<(), (With<Stage>, Or<StageSources>)>,
    settings: (Res<UiState>, Res<RenderSettings>, Res<ScreenSettings>, Res<Volumes>, Res<Hearing>),
    world: (Res<Monitors>, Res<AvailableSuites>, Res<Held>, Res<Locale>),
    app: (Res<SystemSettings>, Res<StartAtLogin>, Res<PickedMonitor>),
    updates: (Res<UpdateStatus>, Res<UpdateCheck>),
    cards: Res<GraphicsCards>,
    new_rows: Query<(), Added<Row>>,
    dirty: Res<RowsDirty>,
) -> bool {
    let (ui, render, screen, volumes, hearing) = settings;
    let (monitors, suites, held, locale) = world;
    let (system, start_at_login, picked_monitor) = app;
    let (update, check) = updates;
    dirty.is_changed()
        || focus.is_changed()
        || focus.0.is_some_and(|stage| stages.contains(stage))
        || ui.is_changed()
        || render.is_changed()
        || screen.is_changed()
        || volumes.is_changed()
        || hearing.is_changed()
        || monitors.is_changed()
        || suites.is_changed()
        || held.is_changed()
        || locale.is_changed()
        || system.is_changed()
        || start_at_login.is_changed()
        || update.is_changed()
        || check.is_changed()
        || picked_monitor.is_changed()
        || cards.is_changed()
        || !new_rows.is_empty()
}
