use std::mem;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;

use bevy::prelude::*;
use charpaper_settings::Changelog;
use charpaper_settings::SystemSettings;
use charpaper_settings::UpdateAction;
use charpaper_settings::UpdateCheck;
use charpaper_settings::UpdateStatus;
use charpaper_settings::VersionNotes;
use charpaper_update::Release;
use charpaper_update::Staged;
use charpaper_update::Version;
use crossbeam_channel::Receiver;
use crossbeam_channel::Sender;

use crate::restart::Restart;
use crate::wallpaper::platform;

// Asks GitHub for a newer stable version once per start and whenever the panel asks, and
// downloads it when the panel asks, each on a thread of its own. What was downloaded is
// installed by app::run once Bevy has stopped, as a running executable can't be replaced, and
// the app then starts again the way a new display mode does.
pub struct UpdatePlugin {
    pub app_dir: PathBuf,
    // Releases newer than this are offered. Not the build's own only when testing.
    pub current: Version,
    // Off for debug builds and the benchmark. Tidying runs either way.
    pub check: bool,
    pub installer: Installer,
    pub restart: Restart,
}

// Shared with app::run, which outlives the app.
#[derive(Resource, Clone, Default)]
pub struct Installer(Arc<Mutex<Option<Staged>>>);

impl Installer {
    pub fn take(&self) -> Option<Staged> {
        self.0.lock().ok()?.take()
    }
}

enum Report {
    Found(Release),
    Latest,
    Unreachable(String),
    Progress { done: u64, total: u64 },
    Staged(Staged),
    Failed(String),
}

#[derive(Resource)]
struct Worker {
    app_dir: PathBuf,
    current: Version,
    check: bool,
    restart: Restart,
    sender: Sender<Report>,
    receiver: Receiver<Report>,
    // Disconnected once what the last update left is removed. A download waits for it, so its
    // folder is never removed from under it.
    tidied: Receiver<()>,
    tidying: Option<Sender<()>>,
}

// Set by the panel's Check until the look it asked for, or the one already under way, answers.
// A newer version found then is downloaded at once, even one the viewer skipped.
#[derive(Resource, Default)]
struct Wanted(bool);

// The release on offer, kept for downloading it and for its page.
#[derive(Resource, Default)]
struct Offered(Option<Release>);

impl Plugin for UpdatePlugin {
    fn build(&self, app: &mut App) {
        let (sender, receiver) = crossbeam_channel::unbounded();
        let (tidying, tidied) = crossbeam_channel::bounded(0);
        app.add_message::<UpdateAction>()
            .init_resource::<UpdateStatus>()
            .init_resource::<UpdateCheck>()
            .init_resource::<Changelog>()
            .init_resource::<Offered>()
            .init_resource::<Wanted>()
            .insert_resource(self.installer.clone())
            .insert_resource(Worker {
                app_dir: self.app_dir.clone(),
                current: self.current.clone(),
                check: self.check,
                restart: self.restart.clone(),
                sender,
                receiver,
                tidied,
                tidying: Some(tidying),
            })
            .add_systems(Startup, start)
            .add_systems(Update, (receive, act).chain());
    }
}

fn start(
    mut worker: ResMut<Worker>,
    settings: Res<SystemSettings>,
    mut check: ResMut<UpdateCheck>,
) {
    let (app_dir, done) = (worker.app_dir.clone(), worker.tidying.take());
    let spawned = thread::Builder::new().name("update tidy".into()).spawn(move || {
        if let Err(err) = charpaper_update::tidy(&app_dir) {
            warn!("cannot remove what the last update left: {err}");
        }
        drop(done);
    });
    if let Err(err) = spawned {
        warn!("cannot remove what the last update left: {err}");
    }
    if worker.check && charpaper_update::supported() {
        *check = UpdateCheck::Ready;
        if settings.check_for_updates {
            look(&worker, &mut check);
        }
    }
}

fn look(worker: &Worker, check: &mut UpdateCheck) {
    let (current, sender) = (worker.current.clone(), worker.sender.clone());
    let spawned = thread::Builder::new().name("update check".into()).spawn(move || {
        let report = match charpaper_update::check(&current) {
            Ok(Some(release)) => Report::Found(release),
            Ok(None) => Report::Latest,
            Err(err) => Report::Unreachable(err.to_string()),
        };
        let _ = sender.send(report);
    });
    *check = match spawned {
        Ok(_) => UpdateCheck::Checking,
        Err(err) => {
            warn!("cannot start checking for a newer version: {err}");
            UpdateCheck::Failed
        }
    };
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy injects the resources that receive worker results and handle install or restart"
)]
fn receive(
    worker: Res<Worker>,
    installer: Res<Installer>,
    settings: Res<SystemSettings>,
    mut offered: ResMut<Offered>,
    mut status: ResMut<UpdateStatus>,
    mut check: ResMut<UpdateCheck>,
    mut wanted: ResMut<Wanted>,
    mut changelog: ResMut<Changelog>,
    mut exit: MessageWriter<AppExit>,
) {
    for report in worker.receiver.try_iter() {
        match report {
            Report::Found(release) => {
                *check = UpdateCheck::Ready;
                let wanted = mem::take(&mut wanted.0);
                let version = release.version.to_string();
                if !wanted && settings.skipped_version.as_deref() == Some(version.as_str()) {
                    info!("CharPaper {version} is out, but was skipped");
                } else {
                    info!("CharPaper {version} is out");
                    *status = if wanted {
                        begin(&release, &worker)
                    } else {
                        UpdateStatus::Available { version }
                    };
                    *changelog = Changelog(release.changes.iter().map(version_notes).collect());
                    offered.0 = Some(release);
                }
            }
            Report::Latest => {
                info!("CharPaper {} is the latest version", worker.current);
                *check = UpdateCheck::Latest;
                wanted.0 = false;
            }
            Report::Unreachable(reason) => {
                warn!("cannot check for a newer version: {reason}");
                *check = UpdateCheck::Failed;
                wanted.0 = false;
            }
            Report::Progress { done, total } => {
                if let UpdateStatus::Downloading { done: was, total: of, .. } = &mut *status {
                    (*was, *of) = (done, total);
                }
            }
            Report::Staged(staged) => {
                let version = staged.version.to_string();
                info!("CharPaper {version} is downloaded; restarting to install it");
                if let Ok(mut slot) = installer.0.lock() {
                    *slot = Some(staged);
                }
                *status = UpdateStatus::Installing { version };
                // As the Quit button does: off the desktop, state.toml written.
                worker.restart.ask();
                exit.write(AppExit::Success);
            }
            Report::Failed(reason) => {
                warn!("cannot download the update: {reason}");
                if let Some(release) = &offered.0 {
                    let version = release.version.to_string();
                    *status = UpdateStatus::Failed { version, reason };
                }
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Bevy injects the input queue and resources for applying update actions"
)]
fn act(
    mut actions: MessageReader<UpdateAction>,
    worker: Res<Worker>,
    mut offered: ResMut<Offered>,
    mut status: ResMut<UpdateStatus>,
    mut check: ResMut<UpdateCheck>,
    mut wanted: ResMut<Wanted>,
    mut changelog: ResMut<Changelog>,
    mut settings: ResMut<SystemSettings>,
) {
    for action in actions.read() {
        match action {
            UpdateAction::Check => {
                let busy = matches!(
                    *status,
                    UpdateStatus::Downloading { .. } | UpdateStatus::Installing { .. }
                );
                if busy || *check == UpdateCheck::Unavailable {
                    continue;
                }
                wanted.0 = true;
                if *check != UpdateCheck::Checking {
                    look(&worker, &mut check);
                }
            }
            UpdateAction::Install => {
                let idle =
                    matches!(*status, UpdateStatus::Available { .. } | UpdateStatus::Failed { .. });
                if let (true, Some(release)) = (idle, &offered.0) {
                    *status = begin(release, &worker);
                }
            }
            UpdateAction::Skip => {
                let Some(release) = offered.0.take() else {
                    continue;
                };
                info!("skipping CharPaper {}", release.version);
                settings.skipped_version = Some(release.version.to_string());
                *status = UpdateStatus::Idle;
                *changelog = Changelog::default();
            }
            UpdateAction::OpenPage => {
                if let Some(release) = &offered.0 {
                    platform::open(&release.page);
                }
            }
        }
    }
}

fn begin(release: &Release, worker: &Worker) -> UpdateStatus {
    let version = release.version.to_string();
    match download(release.clone(), worker) {
        Ok(()) => UpdateStatus::Downloading { version, done: 0, total: 0 },
        Err(reason) => UpdateStatus::Failed { version, reason },
    }
}

fn version_notes(notes: &charpaper_update::Notes) -> VersionNotes {
    let sections = notes.sections.iter();
    VersionNotes {
        version: notes.version.to_string(),
        sections: sections.map(|section| (section.title.clone(), section.items.clone())).collect(),
    }
}

fn download(release: Release, worker: &Worker) -> Result<(), String> {
    let (app_dir, sender) = (worker.app_dir.clone(), worker.sender.clone());
    let tidied = worker.tidied.clone();
    let spawned = thread::Builder::new().name("update download".into()).spawn(move || {
        let _ = tidied.recv();
        let mut shown = None;
        let progress = |done: u64, total: u64| {
            // Once per whole percent rather than per chunk, so the panel redraws at most a
            // hundred times.
            let percent = (done * 100).checked_div(total);
            if percent != shown {
                shown = percent;
                let _ = sender.send(Report::Progress { done, total });
            }
        };
        let report = match charpaper_update::download(&release, &app_dir, progress) {
            Ok(staged) => Report::Staged(staged),
            Err(err) => Report::Failed(err.to_string()),
        };
        let _ = sender.send(report);
    });
    spawned.map(drop).map_err(|err| format!("cannot start downloading: {err}"))
}
