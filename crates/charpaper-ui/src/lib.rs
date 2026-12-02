//! CharPaper's settings panel and performance overlay.
//!
//! Tabs lay out their controls in `tabs/`. The row systems handle rendering, refresh and
//! input for those controls.

#![allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "Bevy panel systems declare their observed resources and component filters in their signatures"
)]

mod fonts;
mod held;
mod icons;
mod locale;
mod overlay;
mod panel;
mod row;
mod section;
mod tabs;
mod theme;
mod tray;
mod widgets;

use bevy::prelude::*;
use charpaper_settings::GraphicsCards;
use charpaper_settings::StartAtLogin;
use charpaper_settings::SystemSettings;
use charpaper_settings::UiState;
use charpaper_settings::UpdateAction;
use charpaper_settings::UpdateCheck;
use charpaper_settings::UpdateStatus;

pub use locale::Locale;
pub use locale::UiConfig;
pub use tray::WakeApp;

/// Whether the pointer is on the panel or on the button that brings it back. The app keeps the
/// frame rate up meanwhile, so the panel answers at once whatever the scene's own pace.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelHovered(pub bool);

/// The collapsible settings panel on the desktop. A page of it is a module in `tabs/`, which lays
/// out sections of rows; a new tab is such a module plus a line in panel.rs.
pub struct SettingsPanelPlugin {
    pub config: UiConfig,
}

impl Plugin for SettingsPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiState>()
            .init_resource::<SystemSettings>()
            .init_resource::<StartAtLogin>()
            .init_resource::<GraphicsCards>()
            .init_resource::<UpdateStatus>()
            .init_resource::<UpdateCheck>()
            .add_message::<UpdateAction>()
            .insert_resource(locale::Locale::load(&self.config))
            .insert_resource(locale::Languages::find(&self.config.locales_dir))
            .insert_resource(self.config.clone())
            .add_systems(
                Update,
                (locale::switch_language.run_if(resource_changed::<UiState>), locale::relabel)
                    .chain(),
            )
            .add_plugins((
                fonts::FontsPlugin,
                icons::IconsPlugin,
                panel::PanelPlugin,
                overlay::OverlayPlugin,
                section::SectionsPlugin,
                row::RowsPlugin,
                held::HeldPlugin,
                tabs::TabsPlugin,
                theme::ThemePlugin,
                tray::TrayPlugin,
            ));
    }
}
