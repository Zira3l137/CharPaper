use std::path::PathBuf;
use std::time::Duration;

use bevy::prelude::*;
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

// Saved once changes settle rather than on exit: a logoff, shutdown or killed process never
// runs Bevy's exit path.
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
                    save_settled,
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
    // A change not on disk yet, and when it was made.
    unsaved: Option<(SavedState, Duration)>,
    problems: Vec<String>,
    retry_at: Option<Duration>,
}

impl StateFile {
    fn new(path: PathBuf, loaded: &Loaded) -> Self {
        Self {
            path,
            saved: loaded.state.clone(),
            unsaved: None,
            problems: loaded.problems.clone(),
            retry_at: None,
        }
    }

    fn save(&mut self, now: Duration, quitting: bool) {
        if !quitting && self.retry_at.is_some_and(|retry_at| now < retry_at) {
            return;
        }
        let due = |(_, changed_at): &mut (SavedState, Duration)| {
            quitting || now.saturating_sub(*changed_at) >= SETTLE
        };
        let Some((state, changed_at)) = self.unsaved.take_if(due) else {
            return;
        };

        match charpaper_settings::write(&self.path, &state) {
            Ok(backup) => {
                if let Some(backup) = backup {
                    warn!("kept the original settings in {}", backup.display());
                }
                debug!("saved choices to {}", self.path.display());
                self.saved = state;
                self.retry_at = None;
            }
            Err(err) => {
                if self.retry_at.is_none() {
                    warn!("cannot save choices to {}: {err}", self.path.display());
                }
                self.unsaved = Some((state, changed_at));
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
    file.unsaved = (next != file.saved).then(|| (next, time.elapsed()));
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
        file.unsaved = Some((next.clone(), Duration::ZERO));

        file.save(SETTLE, false);
        let retry = SETTLE + RETRY_DELAY;
        assert_eq!(file.unsaved, Some((next.clone(), Duration::ZERO)));
        assert_eq!(file.retry_at, Some(retry));
        assert!(!file.saved.audio.muted);

        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        file.save(retry - Duration::from_millis(1), false);
        assert!(!file.path.exists());
        file.save(retry, false);
        assert!(file.unsaved.is_none());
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
        file.unsaved = Some((next.clone(), Duration::ZERO));
        file.save(SETTLE, false);
        assert!(file.retry_at.is_some());

        fs::create_dir_all(file.path.parent().unwrap()).unwrap();
        file.save(SETTLE, true);
        assert_eq!(charpaper_settings::load(&file.path).state, next);
    }
}
