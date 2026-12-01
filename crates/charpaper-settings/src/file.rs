use std::fs;
use std::io;
use std::path::Path;

use serde::Deserialize;
use serde::Serialize;

use crate::audio::Hearing;
use crate::audio::Volumes;
use crate::render::RenderSettings;
use crate::screen::ScreenSettings;
use crate::stage::StageSeeds;
use crate::system::SystemSettings;
use crate::ui::UiState;

pub const STATE_FILE: &str = "state.toml";

// Everything state.toml holds. The app inserts each part as a resource at startup.
#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
#[serde(default)]
pub struct SavedState {
    pub system: SystemSettings,
    pub ui: UiState,
    pub render: RenderSettings,
    pub screen: ScreenSettings,
    pub audio: Volumes,
    pub hearing: Hearing,
    pub stages: StageSeeds,
}

// Problems are returned, not logged, because this runs before Bevy's logger exists.
#[derive(Clone)]
pub struct Loaded {
    pub state: SavedState,
    pub problem: Option<String>,
}

pub fn load(path: &Path) -> Loaded {
    let fresh = |problem: String| Loaded { state: SavedState::default(), problem: Some(problem) };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Loaded { state: SavedState::default(), problem: None };
        }
        Err(err) => return fresh(format!("cannot read {}: {err}; starting fresh", path.display())),
    };
    match toml::from_str::<SavedState>(&text) {
        Ok(state) => Loaded { state, problem: None },
        Err(err) => {
            // Moved aside rather than overwritten, in case it was edited by hand.
            let aside = path.with_extension("toml.bad");
            let moved = fs::rename(path, &aside).is_ok();
            let fate = if moved {
                format!("moved it to {}", aside.display())
            } else {
                "ignored it".into()
            };
            fresh(format!("{} is not valid ({err}); {fate} and started fresh", path.display()))
        }
    }
}

// Written to a temporary file and renamed, so a crash mid-write can't truncate it.
pub fn write(path: &Path, state: &SavedState) -> io::Result<()> {
    let text = toml::to_string_pretty(state).map_err(io::Error::other)?;
    let temporary = path.with_extension("toml.tmp");
    fs::write(&temporary, text)?;
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::screen::StageId;
    use crate::system::DisplayMode;
    use crate::ui::Tab;

    const LEGACY: &str = r#"
[system]
mode = "windowed"
[audio]
master = 0.5
[ui]
tab = "look"
[stages.A]
suite = "Demo"
[stages.A.suites.Demo]
skin = "formal"
camera = "orbit"
[stages.A.looks.Demo.environments.Room]
sky_strength = 0.625
[stages.B]
suite = "Other"
"#;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str, text: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("charpaper-state-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let fixture = Self(dir);
            fs::write(fixture.path(), text).unwrap();
            fixture
        }

        fn path(&self) -> PathBuf {
            self.0.join(STATE_FILE)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn legacy_state_round_trips_global_stage_and_look_settings() {
        let fixture = Fixture::new("round-trip", LEGACY);
        let path = fixture.path();
        let loaded = load(&path);
        assert!(loaded.problem.is_none(), "{:?}", loaded.problem);
        let state = loaded.state;
        assert_eq!(state.system.mode, DisplayMode::Windowed);
        assert_eq!(state.ui.tab, Tab::Look);
        assert_eq!(state.audio.master, 0.5);
        assert_eq!(state.hearing, Hearing::default());
        let stage = &state.stages.0[&StageId::FIRST];
        assert_eq!(stage.suites["Demo"].skin.as_deref(), Some("formal"));
        assert_eq!(stage.suites["Demo"].camera.as_deref(), Some("orbit"));
        assert_eq!(stage.looks["Demo"].environments["Room"].sky_strength, Some(0.625));
        assert_eq!(state.stages.0[&StageId::new(1).unwrap()].suite.as_deref(), Some("Other"));
        write(&path, &state).unwrap();
        let again = load(&path);
        assert!(again.problem.is_none(), "{:?}", again.problem);
        assert_eq!(again.state, state);
    }
}
