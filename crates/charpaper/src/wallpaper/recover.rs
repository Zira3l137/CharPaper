use std::time::Duration;

use bevy::ecs::system::NonSendMarker;
use bevy::prelude::*;
use bevy::window::RawHandleWrapper;
use bevy::window::WindowDestroyed;

use crate::restart::Restart;
use crate::wallpaper::Backend;
use crate::wallpaper::ReadActivity;
use crate::wallpaper::attach::Attachment;
use crate::wallpaper::window_of;
use crate::wallpaper::windows::OnMonitor;

const CHECK_EVERY: Duration = Duration::from_secs(1);

// The desktop can restart under the wallpaper: Explorer does after a crash, an update, or a
// restart from Task Manager. A window it leaves standing is attached again once the icons are
// back. One it destroys can't be brought back, so the app starts again then, as it does for a
// new mode, which attaches fresh windows.
pub(crate) struct RecoverPlugin;

impl Plugin for RecoverPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DesktopDown>().add_systems(Update, recover.before(ReadActivity));
    }
}

// The windows can show nothing now: the desktop is gone, or took them with it. The app rests
// meanwhile, which also keeps the renderer from complaining about them every frame.
#[derive(Resource, Default, PartialEq)]
pub(crate) struct DesktopDown(pub bool);

#[derive(Default)]
struct Watch {
    since: Duration,
    destroyed: bool,
    down: bool,
    quitting: bool,
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy injects the windows, watchdog state and restart resources"
)]
fn recover(
    _main_thread: NonSendMarker,
    time: Res<Time<Real>>,
    mut watch: Local<Watch>,
    mut destroyed: MessageReader<WindowDestroyed>,
    mut backend: ResMut<Backend>,
    mut down: ResMut<DesktopDown>,
    windows: Query<(&OnMonitor, &Attachment, &RawHandleWrapper)>,
    restart: Option<Res<Restart>>,
    mut exit: MessageWriter<AppExit>,
) {
    // Bevy reports only windows destroyed from outside: those it closes itself are gone from
    // its list before the OS says so. It isn't always told, so the backend looks too.
    let reported = destroyed
        .read()
        .any(|event| windows.get(event.window).is_ok_and(|(_, a, _)| *a == Attachment::Attached));
    if reported {
        watch.lost_windows();
    }
    down.set_if_neq(DesktopDown(watch.destroyed || watch.down));

    watch.since += time.delta();
    if watch.since < CHECK_EVERY || watch.quitting {
        return;
    }
    watch.since = Duration::ZERO;

    let check = backend.0.check_desktop();
    if !check.gone.is_empty() {
        watch.lost_windows();
    }
    if check.down != watch.down {
        watch.down = check.down;
        match check.down {
            true => warn!("the desktop is gone; waiting for it to come back"),
            false => info!("the desktop is back"),
        }
    }
    down.set_if_neq(DesktopDown(watch.destroyed || watch.down));
    if check.down {
        return;
    }

    if watch.destroyed {
        watch.quitting = true;
        match restart {
            Some(restart) => restart.ask(),
            None => error!("cannot start again from here; quitting"),
        }
        exit.write(AppExit::Success);
        return;
    }

    for key in check.adrift {
        let Some((on, _, handle)) = window_of(key).and_then(|w| windows.get(w).ok()) else {
            continue;
        };
        info!("the desktop let go of the window on {}; attaching it again", on.0.name);
        match backend.0.attach(key, handle.get_window_handle(), on.0.area) {
            Ok(()) => info!("attached the window on {} again", on.0.name),
            Err(err) => {
                let err = anyhow::Error::new(err);
                warn!("cannot attach the window on {} again yet: {err:#}", on.0.name);
            }
        }
    }
}

impl Watch {
    fn lost_windows(&mut self) {
        if !self.destroyed {
            warn!("the desktop took the wallpaper down with it; starting again once it is back");
            self.destroyed = true;
        }
    }
}
