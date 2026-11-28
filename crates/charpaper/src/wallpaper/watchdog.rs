use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use bevy::prelude::*;
use charpaper_wallpaper::DesktopWatch;

use crate::wallpaper::Backend;
use crate::wallpaper::attach::Attachment;

// Frames come at least once a second, even while paused, so this long without one is stuck.
const STUCK: Duration = Duration::from_secs(5);
const LOOK_EVERY: Duration = Duration::from_secs(1);

// On the raised desktop of Windows 11, the app stops dead when Explorer restarts under its
// windows, somewhere no system of its own can see. Only another thread can tell. When frames
// have stopped and the desktop is gone, it ends the app as a crash, and the keeper starts it
// again on the new desktop. Frames that stop for any other reason are left alone.
pub(crate) struct WatchdogPlugin;

impl Plugin for WatchdogPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Heartbeat::default())
            .add_systems(First, beat)
            .add_systems(Update, start_watchdog);
    }
}

#[derive(Resource, Clone)]
struct Heartbeat {
    since: Instant,
    // Milliseconds from `since` to the last frame.
    last: Arc<AtomicU64>,
}

impl Default for Heartbeat {
    fn default() -> Self {
        Self { since: Instant::now(), last: Arc::default() }
    }
}

impl Heartbeat {
    fn age(&self) -> Duration {
        let last = Duration::from_millis(self.last.load(Ordering::Relaxed));
        self.since.elapsed().saturating_sub(last)
    }
}

fn beat(heartbeat: Res<Heartbeat>) {
    let now = heartbeat.since.elapsed().as_millis() as u64;
    heartbeat.last.store(now, Ordering::Relaxed);
}

// Once, when the first window is attached: before that there's no desktop to lose.
fn start_watchdog(
    backend: Res<Backend>,
    heartbeat: Res<Heartbeat>,
    windows: Query<&Attachment>,
    mut started: Local<bool>,
) {
    if *started || !windows.iter().any(|a| *a == Attachment::Attached) {
        return;
    }
    *started = true;
    let Some(desktop_gone) = backend.0.desktop_watch() else {
        return;
    };
    let heartbeat = heartbeat.clone();
    let spawned = thread::Builder::new()
        .name("charpaper-watchdog".to_string())
        .spawn(move || watch(heartbeat, desktop_gone));
    if let Err(err) = spawned {
        warn!("cannot start the watchdog, so an Explorer restart may freeze the wallpaper: {err}");
    }
}

fn watch(heartbeat: Heartbeat, desktop_gone: DesktopWatch) {
    loop {
        thread::sleep(LOOK_EVERY);
        if heartbeat.age() > STUCK && desktop_gone() {
            error!("the app froze when the desktop went away; ending it to be started again");
            std::process::abort();
        }
    }
}
