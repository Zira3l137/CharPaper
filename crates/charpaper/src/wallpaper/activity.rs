use std::time::Duration;

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use charpaper_scene::Screen;
use charpaper_scene::Unseen;
use charpaper_settings::Hearing;
use charpaper_settings::PausedByUser;
use charpaper_settings::RenderSettings;

use crate::wallpaper::Backend;
use crate::wallpaper::key;
use crate::wallpaper::recover::DesktopDown;

const ACTIVITY_POLL: Duration = Duration::from_secs(1);
// Another app's sound counts once it has gone on this long, and stops counting once it has
// been silent this long, so a ping doesn't silence the wallpaper and the gap between two songs
// or a pause in a call doesn't bring its sound back for a moment.
const OTHERS_START: Duration = Duration::from_secs(1);
const OTHERS_HOLD: Duration = Duration::from_secs(4);

// Why the app should rest now, if it should: nobody can see or wants to see the wallpaper.
// The app's pacing decides what resting means.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct Paused(pub Option<&'static str>);

// Whether the app keeps quiet for another app's sound now.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct OthersPlaying(pub bool);

// Where the desktop's activity is read, so what acts on it can run after in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ReadActivity;

pub(crate) struct ActivityPlugin;

impl Plugin for ActivityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Paused>()
            .init_resource::<PausedByUser>()
            .init_resource::<OthersPlaying>()
            .add_systems(Update, (poll_activity, poll_others).in_set(ReadActivity));
    }
}

// A covered monitor's screen rests on its own; only when every one is covered does the whole
// app pause.
#[expect(
    clippy::too_many_arguments,
    reason = "Bevy injects the desktop backend, frame timing and pause state"
)]
fn poll_activity(
    _main_thread: NonSendMarker,
    mut commands: Commands,
    screens: Query<(Entity, &Screen, Has<Unseen>)>,
    time: Res<Time<Real>>,
    mut since: Local<Duration>,
    mut backend: ResMut<Backend>,
    settings: Res<RenderSettings>,
    desktop_down: Res<DesktopDown>,
    by_user: Res<PausedByUser>,
    mut paused: ResMut<Paused>,
) {
    *since += time.delta();
    let changed = settings.is_changed() || desktop_down.is_changed() || by_user.is_changed();
    if *since < ACTIVITY_POLL && !changed {
        return;
    }
    *since = Duration::ZERO;

    let activity = backend.0.activity();
    let mut all_covered = !screens.is_empty();
    for (entity, screen, was_unseen) in &screens {
        let unseen = settings.pause_when_covered && activity.covered.contains(&key(screen.window));
        all_covered &= unseen;
        if unseen != was_unseen {
            match unseen {
                true => commands.entity(entity).insert(Unseen),
                false => commands.entity(entity).remove::<Unseen>(),
            };
        }
    }
    let reason = if desktop_down.0 {
        Some("the desktop is gone")
    } else if by_user.0 {
        Some("paused from the tray")
    } else if activity.away {
        Some("nobody is at the screen")
    } else if activity.screen_off {
        Some("the screens are off")
    } else if settings.pause_when_fullscreen && activity.fullscreen_app {
        Some("an app is fullscreen")
    } else if all_covered {
        Some("the desktop is covered")
    } else if settings.pause_on_battery && activity.on_battery {
        Some("running on battery")
    } else if settings.pause_on_energy_saver && activity.energy_saver {
        Some("energy saver is on")
    } else {
        None
    };
    if paused.0 != reason {
        match reason {
            Some(why) => info!("pausing rendering: {why}"),
            None => info!("resuming rendering"),
        }
        paused.0 = reason;
    }
}

#[derive(Default)]
struct OtherSound {
    polled: Duration,
    // Since when another app's sound has been heard, or not heard, without a break.
    heard_since: Option<Duration>,
    silent_since: Option<Duration>,
}

fn poll_others(
    _main_thread: NonSendMarker,
    time: Res<Time<Real>>,
    hearing: Res<Hearing>,
    mut backend: ResMut<Backend>,
    mut state: Local<OtherSound>,
    mut others: ResMut<OthersPlaying>,
) {
    if !hearing.quiet_for_others {
        *state = OtherSound::default();
        others.set_if_neq(OthersPlaying(false));
        return;
    }
    let now = time.elapsed();
    if now.saturating_sub(state.polled) < ACTIVITY_POLL && !hearing.is_changed() {
        return;
    }
    state.polled = now;

    if backend.0.others_playing() == Some(true) {
        state.silent_since = None;
        state.heard_since.get_or_insert(now);
    } else {
        state.heard_since = None;
        state.silent_since.get_or_insert(now);
    }
    let lasted = |since: Option<Duration>, long: Duration| {
        since.is_some_and(|since| now.saturating_sub(since) >= long)
    };
    let quiet = match others.0 {
        true => !lasted(state.silent_since, OTHERS_HOLD),
        false => lasted(state.heard_since, OTHERS_START),
    };
    if others.0 != quiet {
        match quiet {
            true => info!("keeping quiet: another app is playing sound"),
            false => info!("no other app is playing sound any more"),
        }
        others.0 = quiet;
    }
}
