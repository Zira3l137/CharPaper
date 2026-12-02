use std::collections::BTreeMap;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::audio::Hearing;
use crate::audio::Volumes;
use crate::render::RenderSettings;
use crate::screen::ScreenSettings;
use crate::screen::StageId;
use crate::stage::StageSeed;
use crate::stage::StageSeeds;
use crate::system::SystemSettings;
use crate::ui::UiState;

pub const STATE_FILE: &str = "state.toml";
const STATE_VERSION: i64 = 1;

/// Everything state.toml holds. The app inserts each part as a resource at startup.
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

/// Problems are returned, not logged, because this runs before Bevy's logger exists.
#[derive(Clone)]
pub struct Loaded {
    pub state: SavedState,
    pub problems: Vec<String>,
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
        problems: vec![format!(
            "cannot load settings ({problem}). Using defaults with saving disabled."
        )],
        writable: false,
    };
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Loaded { state: SavedState::default(), problems: Vec::new(), writable: true };
        }
        Err(err) => return read_only(err.to_string()),
    };
    let document = match read_document(&text) {
        Ok(document) => document,
        Err(problem) => return read_only(problem),
    };
    let mut problems = Vec::new();
    let state = recover(document, &mut problems);
    if !problems.is_empty() {
        problems.push(
            "Recovered readable settings. The next save will back up the original file.".into(),
        );
    }
    Loaded { state, problems, writable: true }
}

fn recover(mut document: toml::Table, problems: &mut Vec<String>) -> SavedState {
    SavedState {
        system: section(&mut document, "system", "", problems),
        ui: section(&mut document, "ui", "", problems),
        render: section(&mut document, "render", "", problems),
        screen: section(&mut document, "screen", "", problems),
        audio: section(&mut document, "audio", "", problems),
        hearing: section(&mut document, "hearing", "", problems),
        stages: recover_stages(section(&mut document, "stages", "", problems), problems),
    }
}

fn recover_stages(stages: toml::Table, problems: &mut Vec<String>) -> StageSeeds {
    let mut seeds = BTreeMap::new();
    for (name, value) in stages {
        let stage = match StageId::try_from(name) {
            Ok(stage) => stage,
            Err(err) => {
                problems.push(err);
                continue;
            }
        };
        let path = format!("stages.{stage}");
        let Some(mut fields) = decode(value, &path, problems) else {
            continue;
        };
        let mut seed = StageSeed {
            suite: section(&mut fields, "suite", &path, problems),
            gaze: section(&mut fields, "gaze", &path, problems),
            view: section(&mut fields, "view", &path, problems),
            music: section(&mut fields, "music", &path, problems),
            physics: section(&mut fields, "physics", &path, problems),
            suites: suite_entries(&mut fields, "suites", &path, problems),
            looks: suite_entries(&mut fields, "looks", &path, problems),
            graphics: section(&mut fields, "graphics", &path, problems),
        };
        for edits in seed.looks.values_mut() {
            edits.migrate_legacy_brightness();
        }
        seeds.insert(stage, seed);
    }
    StageSeeds(seeds)
}

fn suite_entries<T: DeserializeOwned>(
    stage: &mut toml::Table,
    key: &str,
    path: &str,
    problems: &mut Vec<String>,
) -> BTreeMap<String, T> {
    let entries: toml::Table = section(stage, key, path, problems);
    entries
        .into_iter()
        .filter_map(|(name, value)| {
            let value = decode(value, &format!("{path}.{key}.{name:?}"), problems)?;
            Some((name, value))
        })
        .collect()
}

fn section<T: DeserializeOwned + Default>(
    table: &mut toml::Table,
    key: &str,
    parent: &str,
    problems: &mut Vec<String>,
) -> T {
    let Some(value) = table.remove(key) else {
        return T::default();
    };
    let path = if parent.is_empty() { key.to_string() } else { format!("{parent}.{key}") };
    decode(value, &path, problems).unwrap_or_default()
}

fn decode<T: DeserializeOwned>(
    value: toml::Value,
    path: &str,
    problems: &mut Vec<String>,
) -> Option<T> {
    value
        .try_into()
        .inspect_err(|err| problems.push(format!("invalid settings in {path} ({err})")))
        .ok()
}

// A backup path is returned when the existing settings needed recovery.
pub fn write(path: &Path, state: &SavedState) -> io::Result<Option<PathBuf>> {
    let document = StateDocument { version: STATE_VERSION, state };
    let text = toml::to_string_pretty(&document).map_err(io::Error::other)?;
    let (temporary, mut file) = create_temporary(path)?;
    let written = file.write_all(text.as_bytes()).and_then(|()| file.sync_all());
    drop(file);

    let saved = written.and_then(|()| {
        let backup = backup_invalid_state(path)?;
        fs::rename(&temporary, path)?;
        Ok(backup)
    });
    if saved.is_err() {
        let _ = fs::remove_file(temporary);
    }
    saved
}

fn create_temporary(path: &Path) -> io::Result<(PathBuf, File)> {
    let pid = std::process::id();
    let mut number = 0u64;
    loop {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".tmp.{pid}.{number}"));
        let temporary = PathBuf::from(name);
        match File::create_new(&temporary) {
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => number += 1,
            result => return result.map(|file| (temporary, file)),
        }
    }
}

fn backup_invalid_state(path: &Path) -> io::Result<Option<PathBuf>> {
    let original = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    let document = read_document(&original)
        .map_err(|problem| io::Error::new(io::ErrorKind::InvalidData, problem))?;
    if document.try_into::<SavedState>().is_ok() {
        return Ok(None);
    }
    backup(path, original.as_bytes()).map(Some).map_err(|err| {
        io::Error::new(err.kind(), format!("cannot back up the recovered settings ({err})"))
    })
}

fn backup(path: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let mut base = path.as_os_str().to_owned();
    base.push(".bad");
    let mut number = 0u64;
    loop {
        let mut name = base.clone();
        if number != 0 {
            name.push(format!(".{number}"));
        }
        let path = PathBuf::from(name);
        match File::create_new(&path) {
            Ok(mut file) => {
                if let Err(err) = file.write_all(bytes).and_then(|()| file.sync_all()) {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(err);
                }
                return Ok(path);
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                if same_backup(&path, bytes) {
                    return Ok(path);
                }
                number += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

fn same_backup(path: &Path, original: &[u8]) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|info| info.is_file() && info.len() == original.len() as u64)
        && fs::read(path).is_ok_and(|bytes| bytes == original)
}

#[cfg(test)]
mod tests {
    use super::*;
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

    const PARTIAL: &str = r#"
version = 1
[system]
mode = "windowed"
[ui]
tab = "future_tab"
[stages]
B = true
[stages.A]
suite = "Demo"
[stages.A.gaze]
strength = "strong"
[stages.A.view]
locked = true
[stages.A.suites.Demo]
skin = "formal"
[stages.A.suites.Broken]
skin = 42
[stages.A.looks.Demo.environments.Room]
sky_strength = 0.625
[stages.A.looks.Broken]
tonemapping = "future_curve"
[stages.C]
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
        assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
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
        assert!(write(&path, &state).unwrap().is_none());
        let doc: toml::Table = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["version"].as_integer(), Some(STATE_VERSION));
        let again = load(&path);
        assert!(again.problems.is_empty(), "{:?}", again.problems);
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
            assert!(loaded.problems[0].contains(diagnostic));
            assert_eq!(write(&path, &loaded.state).unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert_eq!(fs::read_to_string(&path).unwrap(), source);
            assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
        }
    }

    #[test]
    fn corrupt_sections_leave_other_settings_and_suite_memories_intact() {
        let fixture = Fixture::new("partial", PARTIAL);
        let path = fixture.path();
        let loaded = load(&path);
        assert!(loaded.writable);
        assert_eq!(loaded.state.system.mode, DisplayMode::Windowed);
        assert_eq!(loaded.state.ui, UiState::default());
        let stages = &loaded.state.stages.0;
        assert_eq!(stages.len(), 2);
        let stage = &stages[&StageId::FIRST];
        assert_eq!(stage.suite.as_deref(), Some("Demo"));
        assert_eq!(stage.gaze, crate::stage::GazeSettings::default());
        assert!(stage.view.locked);
        assert_eq!(stage.suites.len(), 1);
        assert_eq!(stage.suites["Demo"].skin.as_deref(), Some("formal"));
        assert_eq!(stage.looks.len(), 1);
        assert_eq!(stage.looks["Demo"].environments["Room"].sky_strength, Some(0.625));
        assert_eq!(stages[&StageId::new(2).unwrap()].suite.as_deref(), Some("Other"));
        for location in ["ui", "stages.A.gaze", "stages.A.suites", "stages.A.looks", "stages.B"] {
            assert!(loaded.problems.iter().any(|problem| problem.contains(location)));
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), PARTIAL);
    }

    #[test]
    fn saving_recovered_settings_keeps_the_original_and_any_older_backup() {
        let fixture = Fixture::new("save-recovered", PARTIAL);
        let path = fixture.path();
        let old = path.with_extension("toml.bad");
        fs::write(&old, LEGACY).unwrap();
        let loaded = load(&path);

        let backup = write(&path, &loaded.state).unwrap().unwrap();
        assert_eq!(backup, path.with_extension("toml.bad.1"));
        assert_eq!(fs::read(&backup).unwrap(), PARTIAL.as_bytes());
        assert_eq!(fs::read(&old).unwrap(), LEGACY.as_bytes());
        let again = load(&path);
        assert!(again.problems.is_empty(), "{:?}", again.problems);
        assert_eq!(again.state, loaded.state);
    }

    #[test]
    fn a_retried_save_reuses_an_identical_backup() {
        let fixture = Fixture::new("repeat-backup", PARTIAL);
        let path = fixture.path();
        let first = backup_invalid_state(&path).unwrap().unwrap();
        let second = backup_invalid_state(&path).unwrap().unwrap();
        assert_eq!(first, second);
        assert_eq!(fs::read(&first).unwrap(), PARTIAL.as_bytes());
    }

    #[test]
    fn replacement_keeps_an_existing_temporary_file_and_cleans_up_its_own() {
        let fixture = Fixture::new("stale-temporary", LEGACY);
        let path = fixture.path();
        let (earlier, mut file) = create_temporary(&path).unwrap();
        file.write_all(b"an interrupted save").unwrap();
        drop(file);

        let mut state = load(&path).state;
        state.audio.muted = true;
        assert!(write(&path, &state).unwrap().is_none());
        assert_eq!(load(&path).state, state);
        assert_eq!(fs::read(&earlier).unwrap(), b"an interrupted save");
        assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 2);
    }

    #[test]
    fn a_saved_legacy_tab_and_look_are_written_in_the_current_format() {
        for (old, tab, current) in [
            ("scene", Tab::Character, "character"),
            ("graphics", Tab::Look, "look"),
            ("system", Tab::Settings, "settings"),
        ] {
            let source = format!(
                r#"[ui]
tab = "{old}"
[stages.A.looks.Demo.environments.Room]
brightness = 750.0
background_blur = "medium"
[stages.A.looks.Demo.environments.Outside]
sky_strength = 0.5
brightness = 1.0
"#
            );
            let fixture = Fixture::new(old, &source);
            let path = fixture.path();
            let loaded = load(&path);
            assert!(loaded.problems.is_empty(), "{:?}", loaded.problems);
            assert_eq!(loaded.state.ui.tab, tab);
            let environments = &loaded.state.stages.0[&StageId::FIRST].looks["Demo"].environments;
            assert_eq!(environments["Room"].sky_strength, Some(0.75));
            assert_eq!(environments["Room"].background_blur.unwrap().0, 0.87);
            assert_eq!(environments["Outside"].sky_strength, Some(0.5));
            assert!(environments.values().all(|edits| edits.brightness.is_none()));

            assert!(write(&path, &loaded.state).unwrap().is_none());
            let text = fs::read_to_string(&path).unwrap();
            let document: toml::Table = toml::from_str(&text).unwrap();
            assert_eq!(document["ui"]["tab"].as_str(), Some(current));
            let room = &document["stages"]["A"]["looks"]["Demo"]["environments"]["Room"];
            assert_eq!(room["sky_strength"].as_float(), Some(0.75));
            assert!(room["background_blur"].as_float().is_some());
            assert!(!text.contains("brightness"));
            assert_eq!(load(&path).state, loaded.state);
        }
    }
}
