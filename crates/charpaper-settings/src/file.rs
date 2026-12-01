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
const STATE_VERSION: i64 = 1;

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
    pub writable: bool,
}

#[derive(Serialize)]
struct StateDocument<'a> {
    version: i64,
    #[serde(flatten)]
    state: &'a SavedState,
}

fn read_document(text: &str) -> Result<toml::Table, String> {
    let mut document =
        toml::from_str::<toml::Table>(text).map_err(|e| format!("invalid TOML ({e})"))?;
    match document.remove("version") {
        // Before versioning the state had the same fields at the top level.
        None | Some(toml::Value::Integer(STATE_VERSION)) => Ok(document),
        Some(toml::Value::Integer(version)) => {
            Err(format!("settings version {version} is unsupported by this build"))
        }
        Some(_) => Err("settings version must be an integer".into()),
    }
}

pub fn load(path: &Path) -> Loaded {
    let read_only = |problem: String| Loaded {
        state: SavedState::default(),
        problem: Some(format!(
            "cannot load {}: {problem}; using defaults with saving disabled",
            path.display()
        )),
        writable: false,
    };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Loaded { state: SavedState::default(), problem: None, writable: true };
        }
        Err(err) => return read_only(err.to_string()),
    };
    match read_document(&text).and_then(|doc| doc.try_into().map_err(|e| e.to_string())) {
        Ok(state) => Loaded { state, problem: None, writable: true },
        Err(problem) => read_only(problem),
    }
}

// Written to a temporary file and renamed, so a crash mid-write can't truncate it.
pub fn write(path: &Path, state: &SavedState) -> io::Result<()> {
    let document = StateDocument { version: STATE_VERSION, state };
    let text = toml::to_string_pretty(&document).map_err(io::Error::other)?;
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
        let doc: toml::Table = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["version"].as_integer(), Some(STATE_VERSION));
        let again = load(&path);
        assert!(again.problem.is_none(), "{:?}", again.problem);
        assert_eq!(again.state, state);
    }

    #[test]
    fn unsupported_versions_and_bad_syntax_are_read_only() {
        for (name, source, diagnostic) in [
            ("newer", "version = 2\n[ui]\ntab = 'look'\n", "version 2 is unsupported"),
            ("bad-version", "version = '1'\n", "version must be an integer"),
            ("syntax", "[ui\ntab = 'look'\n", "invalid TOML"),
        ] {
            let fixture = Fixture::new(name, source);
            let path = fixture.path();
            let loaded = load(&path);
            assert!(!loaded.writable);
            assert_eq!(loaded.state, SavedState::default());
            assert!(loaded.problem.unwrap().contains(diagnostic));
            assert_eq!(fs::read_to_string(&path).unwrap(), source);
        }
    }
}
