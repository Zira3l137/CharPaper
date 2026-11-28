use std::ffi::OsString;
use std::io;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use bevy::prelude::*;
use charpaper_wallpaper::Ending;
use charpaper_wallpaper::WallpaperBackend;

use crate::restart;
use crate::wallpaper::platform;
use crate::wallpaper::platform::BackendOptions;

// A process that is killed or crashes can't take its windows off the desktop, and on some
// desktops that leaves a frozen picture of them behind. Nor can it start itself again. So once
// a window is attached, a keeper is left running: this same executable with --keep-desktop,
// which waits for the app to end, tidies the desktop if it ended badly, and starts it again
// after a crash.

// A run this long counts as steady: a crash after it starts the count of crashes over.
const STEADY: Duration = Duration::from_secs(120);
// Crashes in a row, each soon after the start before it, after which the app stays closed: one
// that crashes at every start would otherwise flicker on the desktop forever.
const MAX_IN_A_ROW: u32 = 3;
// Waited before starting again, once more for each crash in the row. A GPU that just reset,
// or a driver being updated, needs a moment.
const BACKOFF: Duration = Duration::from_secs(2);

// What a keeper is started with, besides --keep-desktop itself.
pub struct KeeperArgs {
    pub app: u32,
    pub orphaned: bool,
    // Crashes in a row that came before the app being watched.
    pub crashes: u32,
    // What to start the app with again.
    pub app_args: Vec<OsString>,
}

pub(super) fn start(backend: &dyn WallpaperBackend, crashes: u32) {
    let keeper = KeeperArgs {
        app: std::process::id(),
        orphaned: false,
        crashes,
        app_args: restart::kept_args(),
    };
    match spawn(backend, &keeper) {
        Ok(()) => debug!("a keeper will tidy the desktop if the app is killed or crashes"),
        Err(err) => warn!("cannot start the desktop keeper, so a crash may leave a ghost: {err}"),
    }
}

// The keeper's whole run, before Bevy or logging start. Task Manager ends a process together
// with the ones it started, so the first keeper only starts a second and leaves. With no
// parent left, the second ends only on its own.
pub fn keep_desktop(keeper: KeeperArgs) {
    let mut backend = platform::create_backend(BackendOptions::default());
    if !keeper.orphaned {
        let _ = spawn(backend.as_ref(), &KeeperArgs { orphaned: true, ..keeper });
        return;
    }

    let watched = Instant::now();
    match backend.watch_app(keeper.app) {
        Ending::Clean => {}
        Ending::Ended => backend.tidy(),
        Ending::Crashed => {
            backend.tidy();
            let crashes = if watched.elapsed() > STEADY { 1 } else { keeper.crashes + 1 };
            if crashes <= MAX_IN_A_ROW {
                thread::sleep(BACKOFF * crashes);
                let _ = start_app(&keeper.app_args, crashes);
            }
        }
    }
}

fn spawn(backend: &dyn WallpaperBackend, keeper: &KeeperArgs) -> io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("--keep-desktop").arg(keeper.app.to_string());
    if keeper.orphaned {
        command.arg("--orphaned");
    }
    command.arg("--after-crash").arg(keeper.crashes.to_string());
    command.arg("--").args(&keeper.app_args);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    backend.spawn_keeper(&mut command)
}

fn start_app(args: &[OsString], crashes: u32) -> io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command.args(args).arg("--after-crash").arg(crashes.to_string());
    command.spawn().map(drop)
}
