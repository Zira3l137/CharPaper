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
use crate::tabs::settings::PickedMonitor;

use super::Row;
use super::RowsDirty;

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

// Rows and section summaries share this policy. Each system observes the change ticks
// independently, including when a row command runs between their schedules.
pub(crate) fn rows_need_refresh(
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
