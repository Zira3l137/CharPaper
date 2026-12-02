use std::io;
use std::process::Command;

use raw_window_handle::RawWindowHandle;

use crate::error::WallpaperError;
use crate::input::PointerSource;
use crate::input::Wake;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DesktopActivity {
    // Nobody is at the screen: the session is locked, the screen saver runs, or another user
    // is signed in. Always a reason to pause, with no setting.
    pub away: bool,
    // Every screen is off, as the power settings turn them off after a while, while the session
    // stays unlocked. Always a reason to pause, with no setting.
    pub screen_off: bool,
    pub fullscreen_app: bool,
    // The attached windows whose monitor other windows cover completely, alone or together.
    pub covered: Vec<WindowKey>,
    pub on_battery: bool,
    // Windows' energy saver, or battery saver before Windows 11 24H2, is on.
    pub energy_saver: bool,
}

// How the app's process ended, as its keeper saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    // It quit by itself, and left the desktop as it was.
    Clean,
    // It crashed, so it's worth starting again.
    Crashed,
    // Someone ended it, or it was gone before it could be watched.
    Ended,
}

// How the attached windows stand with the desktop. The desktop can restart under them, as
// Explorer does after a crash or an update.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DesktopCheck {
    // Still there, but no longer behind the icons: attach them again.
    pub adrift: Vec<WindowKey>,
    // Destroyed along with the desktop they sat in. Nothing brings them back.
    pub gone: Vec<WindowKey>,
    // No desktop to attach to yet, as while it restarts.
    pub down: bool,
}

// Names one of the app's windows. The app makes it up; the backend only keeps it, and hands it
// back with the input meant for that window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowKey(pub u64);

/// A rectangle in physical pixels on the plane the OS lays every monitor out on. Coordinates
/// can be negative: Windows puts the primary monitor's corner at (0, 0), so a monitor left of
/// it starts below zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DesktopMonitor {
    // Stays the same across reboots and driver updates, so a choice saved by it finds its
    // monitor again.
    pub id: String,
    // For people: the model, when the OS knows it.
    pub name: String,
    pub area: ScreenArea,
    // Physical pixels per logical one, as the OS's display scaling sets it.
    pub scale: f64,
    pub primary: bool,
}

impl ScreenArea {
    pub fn contains(&self, [x, y]: [i32; 2]) -> bool {
        let (right, bottom) = (self.x + self.width as i32, self.y + self.height as i32);
        (self.x..right).contains(&x) && (self.y..bottom).contains(&y)
    }
}

/// Asks, from a thread of its own, whether the desktop the windows were last attached to is
/// gone. It must keep working while the app's own thread is stuck.
pub type DesktopWatch = Box<dyn Fn() -> bool + Send>;

/// Send + Sync so it fits in a Bevy Resource; callers keep to the main thread themselves.
pub trait WallpaperBackend: Send + Sync + 'static {
    fn name(&self) -> &'static str;

    // `area` is the part of the screen the window covers, usually one monitor. Any number of
    // windows can be attached, each under its own key.
    fn attach(
        &mut self,
        window: WindowKey,
        handle: RawWindowHandle,
        area: ScreenArea,
    ) -> Result<(), WallpaperError>;

    // Moves an attached window over `area`. Does nothing for a window that isn't attached.
    fn place(&mut self, _window: WindowKey, _area: ScreenArea) -> Result<(), WallpaperError> {
        Ok(())
    }

    // The window is about to close: take it off the desktop and forget it.
    fn detach(&mut self, _window: WindowKey) {}

    // The app is quitting: take every window off the desktop and leave it as it was. Called
    // while the windows still exist. A process that is killed or crashes never gets here; the
    // keeper calls `tidy` for it instead.
    fn release(&mut self) {}

    // Whether a keeper can watch the app from a process of its own. If so, once a window is
    // attached the app leaves one running, which calls `watch_app`, then `tidy` when the app
    // ended badly, and starts the app again after a crash.
    fn can_keep(&self) -> bool {
        false
    }

    // Starts the keeper, given the command that runs it. Here the backend can keep it from
    // ending together with the app.
    fn spawn_keeper(&self, keeper: &mut Command) -> io::Result<()> {
        keeper.spawn().map(drop)
    }

    // The keeper's wait, in a process of its own: until the app's process ends.
    fn watch_app(&mut self, _app: u32) -> Ending {
        Ending::Ended
    }

    // After the app ended without `release`: put right what it left on the desktop.
    fn tidy(&mut self) {}

    // Every monitor, freshly read. Polled about once a second. Empty when the backend can't
    // tell, which leaves the app to Bevy's own list: it has no lasting ids and can miss a
    // monitor changing resolution.
    fn monitors(&mut self) -> Vec<DesktopMonitor> {
        Vec::new()
    }

    // One source for every attached window, those attached later included. Ok(None) means
    // there is nothing to recover: the windows get their input on their own.
    fn forward_input(
        &mut self,
        _wake: Wake,
    ) -> Result<Option<Box<dyn PointerSource>>, WallpaperError> {
        Ok(None)
    }

    // For a watchdog thread. None when the backend can't tell, which leaves the app without one.
    fn desktop_watch(&self) -> Option<DesktopWatch> {
        None
    }

    // Polled about once a second, so keep it cheap while nothing has changed.
    fn check_desktop(&mut self) -> DesktopCheck {
        DesktopCheck::default()
    }

    // Polled about once a second, so keep it cheap.
    fn activity(&mut self) -> DesktopActivity {
        DesktopActivity::default()
    }

    // Whether another app is making sound on the speakers the app plays to, for keeping quiet
    // meanwhile. Polled about once a second, only while that setting is on, so it's fine to
    // start watching on the first call. None when the backend can't tell.
    fn others_playing(&mut self) -> Option<bool> {
        None
    }

    // Where the cursor is, wherever it is on screen, in physical pixels on the plane ScreenArea
    // uses. Polled every frame. None when unknown, which leaves the app to Bevy's own cursor
    // position, known only while the cursor is over one of its windows.
    fn cursor_position(&mut self) -> Option<[i32; 2]> {
        None
    }
}
