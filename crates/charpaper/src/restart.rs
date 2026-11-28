use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use bevy::prelude::*;
use charpaper_settings::DisplayMode;
use charpaper_settings::GraphicsCard;
use charpaper_settings::SystemSettings;

// A changed mode starts the app again rather than switching on the spot: a window is made for
// one mode, with its styles, its parent and the windows beside it on other monitors all set up
// for it. So does another graphics card, which the renderer picks only as it starts. This run quits as the Quit button does, which takes the windows off the desktop and
// writes state.toml, and main starts the next once Bevy has finished.
pub struct RestartPlugin {
    pub restart: Restart,
}

// Shared with main, which outlives the app.
#[derive(Resource, Clone, Default)]
pub struct Restart(Arc<AtomicBool>);

impl Restart {
    pub fn asked(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub fn ask(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl Plugin for RestartPlugin {
    fn build(&self, app: &mut App) {
        // Before Last, where quitting takes the windows off the desktop and saves.
        app.insert_resource(self.restart.clone()).add_systems(PostUpdate, restart_when_needed);
    }
}

fn restart_when_needed(
    settings: Res<SystemSettings>,
    restart: Res<Restart>,
    mut started_as: Local<Option<(DisplayMode, GraphicsCard)>>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = (settings.mode, settings.graphics_card);
    let started_as = *started_as.get_or_insert(now);
    if now == started_as || restart.asked() {
        return;
    }
    info!("restarting to show the scene as {:?}, on the {:?} graphics card", now.0, now.1);
    restart.ask();
    exit.write(AppExit::Success);
}

// `exe` is the path this run started from. Asking Windows again after an update has moved the
// running executable aside may give where it went rather than the new one in its place.
pub fn start_again(exe: &Path) -> io::Result<()> {
    Command::new(exe).args(kept_args()).spawn().map(drop)
}

// This run's arguments, less those state.toml now answers instead: the mode, and the suite and
// language, which the panel may have changed since. A version to pretend to be goes too, or an
// update would be offered again after installing it, and so do a benchmark and a count of
// crashes, which belong to this run only.
pub(crate) fn kept_args() -> Vec<OsString> {
    let mut args = std::env::args_os().skip(1);
    let mut kept = Vec::new();
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        // `--suite=alice` holds its value; `--suite alice` has it in the next argument.
        let (name, joined) = text.split_once('=').map_or((&*text, false), |(n, _)| (n, true));
        match name {
            "--windowed" | "--dry-run" | "--benchmark" => {}
            "--suite" | "--language" | "--update-from" | "--after-crash" => {
                if !joined {
                    args.next();
                }
            }
            _ => kept.push(arg.clone()),
        }
    }
    kept
}
