//! Stages, actors, cameras and rendering for the suites shown by CharPaper.
//!
//! Each stage owns its live picks and can be shown on several screens. The panel reads and edits
//! the focused stage through [`Focused`] and [`FocusedMut`].

#![allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Bevy systems and render passes declare their dependencies and component filters in their signatures"
)]

mod actor;
mod animated;
mod assets;
mod bevy_fixes;
mod camera;
mod character;
mod clips;
mod config;
mod dither;
mod environment;
mod facing;
mod fog;
mod gaze;
mod hotspots;
mod lights;
mod live;
mod look;
mod lut;
mod materials;
mod mirror;
mod pack_source;
mod post;
mod props;
mod render;
mod schedule;
mod screens;
mod shadows;
mod shape_keys;
mod sky;
mod soundscape;
mod span;
mod stage;
mod state;
mod suite;
mod sun;
mod thumbnails;

pub use assets::ARMATURE_SOURCE;
pub use assets::CHARACTERS_SOURCE;
use bevy::light::GlobalAmbientLight;
use bevy::prelude::*;
pub use character::Character;
pub use character::CharacterClips;
pub use character::Expressions;
pub use character::SkinObjects;
use charpaper_settings::RenderSettings;
use charpaper_settings::StageSeeds;
pub use config::SceneConfig;
pub use gaze::CursorAt;
pub use gaze::CursorPosition;
pub use look::ActiveLook;
pub use look::LookEdited;
pub use look::RestoreLook;
pub use pack_source::suite_source;
pub use render::MsaaSupport;
use schedule::SceneSet;
pub use screens::Screen;
pub use screens::ScreenMonitor;
pub use screens::ScreenPlace;
pub use screens::ScreenSync;
pub use screens::ScreenUi;
pub use screens::ShowsStage;
pub use screens::Unseen;
pub use soundscape::PlayTrack;
pub use soundscape::Soundscape;
pub use stage::Focused;
pub use stage::FocusedMut;
pub use stage::FocusedStage;
pub use stage::Stage;
pub use stage::StageKey;
pub use stage::StageMemories;
pub use stage::focused_added;
pub use stage::focused_changed;
pub use stage::focused_has;
pub use stage::stage_memory_changed;
pub use state::{CameraChoice, CharacterState, ExpressionChoice};
pub use suite::ActiveSuite;
pub use suite::AvailableSuites;
pub use suite::SuiteProblems;
pub use thumbnails::Thumbnails;

// What a screen shows wherever no stage draws, such as before its suite has loaded.
const CLEAR_COLOR: Color = Color::srgb(0.05, 0.06, 0.09);

/// Registers suite loading and the scene systems that follow the application's screens.
pub struct ScenePlugin {
    pub config: SceneConfig,
}

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        schedule::configure(app);
        post::configure_pass_order(app);
        // The app inserts what state.toml holds before adding this plugin.
        app.insert_resource(self.config.clone())
            .init_resource::<RenderSettings>()
            .init_resource::<StageSeeds>()
            .insert_resource(ClearColor(CLEAR_COLOR))
            // No built-in lighting: only what the environment ships lights the character.
            .insert_resource(GlobalAmbientLight::NONE)
            .add_plugins((
                stage::StagePlugin,
                post::AmbientOcclusionPlugin,
                suite::SuitePlugin,
                character::CharacterPlugin,
                clips::ClipsPlugin,
                camera::CameraPlugin,
                environment::EnvironmentPlugin,
                lights::LightsPlugin,
                sun::SunPlugin,
                thumbnails::ThumbnailsPlugin,
                animated::AnimatedPlugin,
                bevy_fixes::BevyFixesPlugin,
                materials::MaterialsPlugin,
                dither::DitherPlugin,
            ))
            .add_plugins((
                fog::FogPlugin,
                post::DepthOfFieldPlugin,
                look::LookPlugin,
                lut::LutPlugin,
                props::PropsPlugin,
                hotspots::HotspotsPlugin,
                render::RenderPlugin,
                shadows::ShadowsPlugin,
                shape_keys::ShapeKeysPlugin,
                sky::SkyPlugin,
                gaze::GazePlugin,
                soundscape::SoundscapePlugin,
                span::SpanPlugin,
                post::StrokesPlugin,
                facing::FacingPlugin,
            ))
            .add_plugins((live::LivePlugin, post::TaaPlugin, mirror::MirrorPlugin));
    }
}
