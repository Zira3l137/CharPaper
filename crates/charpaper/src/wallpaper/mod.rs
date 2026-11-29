mod activity;
mod attach;
mod cursor;
mod input;
mod keeper;
mod monitors;
pub(crate) mod platform;
mod recover;
mod watchdog;
mod windows;

use bevy::prelude::*;
use charpaper_wallpaper::WallpaperBackend;
use charpaper_wallpaper::WallpaperConfig;
use charpaper_wallpaper::WindowKey;

pub(crate) use activity::OthersPlaying;
pub(crate) use activity::Paused;
pub(crate) use activity::ReadActivity;
pub use keeper::KeeperArgs;
pub use keeper::keep_desktop;
pub use platform::BackendOptions;
#[cfg(feature = "diagnostics")]
pub use platform::inspect_report;

// Puts a window behind the desktop icons on every chosen monitor and keeps them working there:
// attaching, keeping each on its monitor, replaying the mouse input the desktop keeps from
// them, telling the scene where the cursor is, and telling the app when nobody can see them.
// Everything OS-specific stays behind the WallpaperBackend that platform.rs picks.
pub struct WallpaperPlugin {
    pub config: WallpaperConfig,
    pub backend: BackendOptions,
    // Crashes in a row before this run, when a keeper started it.
    pub after_crash: u32,
}

impl Plugin for WallpaperPlugin {
    fn build(&self, app: &mut App) {
        let backend = platform::create_backend(self.backend.clone());
        info!("wallpaper backend: {}", backend.name());
        if self.after_crash > 0 {
            warn!("started again after a crash ({} in a row)", self.after_crash);
        }
        app.insert_resource(WallpaperSettings(self.config.clone()))
            .insert_resource(CrashesInARow(self.after_crash))
            .insert_resource(Backend(backend))
            .add_plugins((
                monitors::MonitorsPlugin,
                windows::WindowsPlugin,
                attach::AttachPlugin,
                cursor::CursorPlugin,
                input::InputPlugin,
                activity::ActivityPlugin,
                recover::RecoverPlugin,
                watchdog::WatchdogPlugin,
            ));
    }
}

// The backend knows our windows by these: the window entity's bits, so turning one back into
// the other needs no table.
fn key(window: Entity) -> WindowKey {
    WindowKey(window.to_bits())
}

fn window_of(key: WindowKey) -> Option<Entity> {
    Entity::try_from_bits(key.0)
}

// WallpaperConfig lives in a Bevy-free crate, so it can't derive Resource itself.
#[derive(Resource, Deref)]
struct WallpaperSettings(WallpaperConfig);

#[derive(Resource)]
struct Backend(Box<dyn WallpaperBackend>);

// Handed on to the keeper, which stops starting the app again after a few.
#[derive(Resource)]
struct CrashesInARow(u32);
