use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
use bevy::window::ExitSystems;
use charpaper_scene::StageMemories;
use charpaper_scene::stage_memory_changed;
use charpaper_settings::Hearing;
use charpaper_settings::Loaded;
use charpaper_settings::RenderSettings;
use charpaper_settings::SavedState;
use charpaper_settings::ScreenSettings;
use charpaper_settings::SystemSettings;
use charpaper_settings::UiState;
use charpaper_settings::Volumes;

// How long changes must stop before they are written, so stepping a setting with the wheel
// writes the file once rather than on every step.
const SETTLE: Duration = Duration::from_secs(1);
const RETRY_DELAY: Duration = Duration::from_secs(5);

// Save settled changes during the run as well as on normal exit, since abrupt termination
// can skip Bevy's exit systems.
pub struct StatePlugin {
    pub path: PathBuf,
    pub loaded: Loaded,
}

impl Plugin for StatePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(StateFile::new(self.path.clone(), &self.loaded))
            .add_systems(Startup, report_problem);
        if self.loaded.writable {
            app.add_systems(
                Last,
                (
                    note_change.run_if(
                        stage_memory_changed
                            .or_eager(resource_changed::<SystemSettings>)
                            .or_eager(resource_changed::<UiState>)
                            .or_eager(resource_changed::<RenderSettings>)
                            .or_eager(resource_changed::<ScreenSettings>)
                            .or_eager(resource_changed::<Volumes>)
                            .or_eager(resource_changed::<Hearing>),
                    ),
                    save_settled.after(ExitSystems),
                )
                    .chain(),
            );
        }
    }
}

#[derive(Resource)]
struct StateFile {
    path: PathBuf,
    saved: SavedState,
    pending: Option<PendingSave>,
    problems: Vec<String>,
    retry_at: Option<Duration>,
}

struct PendingSave {
    state: SavedState,
    changed_at: Duration,
}

impl StateFile {
    fn new(path: PathBuf, loaded: &Loaded) -> Self {
        Self {
            path,
            saved: loaded.state.clone(),
            pending: None,
            problems: loaded.problems.clone(),
            retry_at: None,
        }
    }

    fn note_change(&mut self, next: SavedState, now: Duration) {
        if next == self.saved {
            self.pending = None;
            self.retry_at = None;
        } else if self.pending.as_ref().is_none_or(|pending| pending.state != next) {
            self.pending = Some(PendingSave { state: next, changed_at: now });
        }
    }

    fn save(&mut self, now: Duration, quitting: bool) {
        if !quitting && self.retry_at.is_some_and(|retry_at| now < retry_at) {
            return;
        }
        let due = |pending: &mut PendingSave| {
            quitting || now.saturating_sub(pending.changed_at) >= SETTLE
        };
        let Some(pending) = self.pending.take_if(due) else {
            return;
        };

        match charpaper_settings::write(&self.path, &pending.state) {
            Ok(backup) => {
                if let Some(backup) = backup {
                    warn!("kept the original settings in {}", backup.display());
                }
                debug!("saved choices to {}", self.path.display());
                self.saved = pending.state;
                self.retry_at = None;
            }
            Err(err) => {
                if self.retry_at.is_none() {
                    warn!("cannot save choices to {}: {err}", self.path.display());
                }
                self.pending = Some(pending);
                self.retry_at = Some(now.saturating_add(RETRY_DELAY));
            }
        }
    }
}

fn report_problem(mut file: ResMut<StateFile>) {
    for problem in std::mem::take(&mut file.problems) {
        warn!("{}: {problem}", file.path.display());
    }
}

// The stages' memories hold every stage, those whose monitors are unplugged included, so
// none is dropped from the file while it is away.
fn note_change(
    time: Res<Time<Real>>,
    mut file: ResMut<StateFile>,
    system: Res<SystemSettings>,
    ui: Res<UiState>,
    render: Res<RenderSettings>,
    screen: Res<ScreenSettings>,
    volumes: Res<Volumes>,
    hearing: Res<Hearing>,
    stages: StageMemories,
) {
    let next = SavedState {
        system: system.clone(),
        ui: ui.clone(),
        render: render.clone(),
        screen: screen.clone(),
        audio: volumes.clone(),
        hearing: hearing.clone(),
        stages: stages.all(),
    };
    file.note_change(next, time.elapsed());
}

// Quitting writes at once: the app is gone before the settle time is up.
fn save_settled(
    time: Res<Time<Real>>,
    mut exits: MessageReader<AppExit>,
    mut file: ResMut<StateFile>,
) {
    file.save(time.elapsed(), exits.read().count() > 0);
}

#[cfg(test)]
mod tests {
    use std::fs;

    use bevy::window::ExitCondition;
    use charpaper_settings::StageSeeds;

    use super::*;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("charpaper-save-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn state_file(&self) -> StateFile {
            let path = self.0.join("choices").join(charpaper_settings::STATE_FILE);
            let loaded = charpaper_settings::load(&path);
            StateFile::new(path, &loaded)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn failure_keeps_the_pending_state_until_a_retry_succeeds() {
        let fixture = Fixture::new("retry");
        let mut file = fixture.state_file();
        let mut next = file.saved.clone();
        next.audio.muted = true;
        file.note_change(next.clone(), Duration::ZERO);

        file.save(SETTLE, false);
        let retry = SETTLE + RETRY_DELAY;
        let pending = file.pending.as_ref().unwrap();
        assert_eq!(pending.state, next);
        assert_eq!(pending.changed_at, Duration::ZERO);
        assert_eq!(file.retry_at, Some(retry));
        assert!(!file.saved.audio.muted);

        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        file.save(retry - Duration::from_millis(1), false);
        assert!(!file.path.exists());
        file.save(retry, false);
        assert!(file.pending.is_none());
        assert!(file.retry_at.is_none());
        assert_eq!(file.saved, next);
        assert_eq!(charpaper_settings::load(&file.path).state, next);
    }

    #[test]
    fn quitting_attempts_a_pending_save_even_during_the_retry_delay() {
        let fixture = Fixture::new("quit-retry");
        let mut file = fixture.state_file();
        let mut next = file.saved.clone();
        next.audio.muted = true;
        file.note_change(next.clone(), Duration::ZERO);
        file.save(SETTLE, false);
        assert!(file.retry_at.is_some());

        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        file.save(SETTLE, true);
        assert_eq!(charpaper_settings::load(&file.path).state, next);
    }

    #[test]
    fn only_meaningful_changes_move_the_debounce_deadline() {
        let fixture = Fixture::new("debounce");
        let mut file = fixture.state_file();
        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        let mut next = file.saved.clone();
        next.audio.muted = true;
        file.note_change(next.clone(), Duration::ZERO);

        let second_change = SETTLE - Duration::from_millis(1);
        next.audio.master = 0.5;
        file.note_change(next.clone(), second_change);
        file.save(SETTLE, false);
        assert!(!file.path.exists());

        let deadline = second_change + SETTLE;
        file.note_change(next.clone(), deadline - Duration::from_millis(1));
        file.save(deadline, false);
        assert_eq!(charpaper_settings::load(&file.path).state, next);
    }

    #[test]
    fn returning_to_the_saved_state_cancels_a_pending_retry() {
        let fixture = Fixture::new("cancel-retry");
        let mut file = fixture.state_file();
        let original = file.saved.clone();
        let mut next = original.clone();
        next.audio.muted = true;
        file.note_change(next, Duration::ZERO);
        file.save(SETTLE, false);
        assert!(file.retry_at.is_some());

        file.note_change(original, SETTLE);
        assert!(file.pending.is_none());
        assert!(file.retry_at.is_none());
    }

    #[test]
    fn bevy_window_close_flushes_changes_in_the_same_frame() {
        let fixture = Fixture::new("last-window");
        let path = fixture.state_file().path;
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let loaded = charpaper_settings::load(&path);
        let mut app = App::new();
        app.add_plugins(WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::OnAllClosed,
            ..default()
        })
        .init_resource::<Time<Real>>()
        .init_resource::<StageSeeds>()
        .init_resource::<SystemSettings>()
        .init_resource::<UiState>()
        .init_resource::<RenderSettings>()
        .init_resource::<ScreenSettings>()
        .init_resource::<Volumes>()
        .init_resource::<Hearing>()
        .add_plugins(StatePlugin { path: path.clone(), loaded });
        app.world_mut().resource_mut::<Volumes>().muted = true;
        app.update();
        assert_eq!(app.should_exit(), Some(AppExit::Success));
        assert!(charpaper_settings::load(&path).state.audio.muted);
    }
}
