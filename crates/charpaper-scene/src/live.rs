// The suites on show are read again when their files change, as when the add-on exports one
// or a file is edited by hand, without restarting the app. Only those: a suite no stage shows
// costs nothing. Their folders are looked at twice a second on a thread of their own, so a
// big suite never costs a frame, and a change counts once nothing has changed for SETTLE, so
// an export that writes file after file for a while reloads once, when it's done.

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use bevy::prelude::*;
use charpaper_suite::folder_stamp;
use crossbeam_channel::Receiver;
use crossbeam_channel::Sender;

use crate::SceneSet;
use crate::config::SceneConfig;
use crate::state::CharacterState;
use crate::suite::Reloading;
use crate::suite::switch_suite;

const POLL: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_secs(2);

pub(crate) struct LivePlugin;

impl Plugin for LivePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SuiteChanged>()
            .init_resource::<Watcher>()
            .add_systems(
                Update,
                watch_shown.run_if(
                    any_match_filter::<Changed<CharacterState>>
                        .or_eager(any_component_removed::<CharacterState>),
                ),
            )
            .add_systems(Update, reload_changed.in_set(SceneSet::Switch).before(switch_suite));
    }
}

// The folder of a suite whose files changed, as stages showing it start reading it again.
#[derive(Message, Debug, Clone)]
pub(crate) struct SuiteChanged(pub PathBuf);

#[derive(Resource)]
struct Watcher {
    folders: Arc<Mutex<BTreeSet<PathBuf>>>,
    changed: Receiver<PathBuf>,
    stop: Arc<AtomicBool>,
}

impl Default for Watcher {
    fn default() -> Self {
        let folders = Arc::new(Mutex::new(BTreeSet::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (send, changed) = crossbeam_channel::unbounded();
        let (watched, stopped) = (folders.clone(), stop.clone());
        let spawned = thread::Builder::new()
            .name("suite watch".into())
            .spawn(move || watch(&watched, &send, &stopped));
        if let Err(err) = spawned {
            warn!("cannot watch suites for changes: {err}");
        }
        Self { folders, changed, stop }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Watch {
    // The stamp of the files the stages show, or are reading.
    shown: u64,
    // The last one seen, and since when.
    seen: u64,
    since: Instant,
}

fn watch(folders: &Mutex<BTreeSet<PathBuf>>, changed: &Sender<PathBuf>, stop: &AtomicBool) {
    let mut watched: HashMap<PathBuf, Watch> = HashMap::new();
    while !stop.load(Ordering::Relaxed) {
        let wanted = folders.lock().unwrap_or_else(PoisonError::into_inner).clone();
        watched.retain(|folder, _| wanted.contains(folder));
        for folder in wanted {
            let (stamp, now) = (folder_stamp(&folder), Instant::now());
            let watch = watched.entry(folder.clone()).or_insert(Watch {
                shown: stamp,
                seen: stamp,
                since: now,
            });
            if stamp != watch.seen {
                (watch.seen, watch.since) = (stamp, now);
            } else if stamp != watch.shown && now - watch.since >= SETTLE {
                watch.shown = stamp;
                if changed.send(folder).is_err() {
                    return;
                }
            }
        }
        thread::sleep(POLL);
    }
}

// Every stage's suite, loaded or not: one that failed to load is read again once it's fixed.
fn watch_shown(config: Res<SceneConfig>, stages: Query<&CharacterState>, watcher: Res<Watcher>) {
    let shown: BTreeSet<PathBuf> = stages
        .iter()
        .filter_map(|state| state.suite.as_ref())
        .map(|name| config.characters_dir.join(name))
        .collect();
    let mut folders = watcher.folders.lock().unwrap_or_else(PoisonError::into_inner);
    if *folders != shown {
        *folders = shown;
    }
}

fn reload_changed(
    mut commands: Commands,
    config: Res<SceneConfig>,
    watcher: Res<Watcher>,
    stages: Query<(Entity, &CharacterState)>,
    mut changed: MessageWriter<SuiteChanged>,
) {
    for folder in watcher.changed.try_iter() {
        let showing = stages.iter().filter(|(_, state)| {
            state.suite.as_ref().is_some_and(|name| config.characters_dir.join(name) == folder)
        });
        let mut any = false;
        for (stage, _) in showing {
            commands.entity(stage).insert(Reloading::default());
            any = true;
        }
        if any {
            info!("{} changed; reading it again", folder.display());
            changed.write(SuiteChanged(folder));
        }
    }
}
