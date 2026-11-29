use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::time::Duration;

use bevy::asset::AssetLoadError;
use bevy::asset::UntypedAssetLoadFailedEvent;
use bevy::asset::io::AssetReaderError;

use bevy::ecs::system::SystemParam;
use bevy::light::EnvironmentMapLight;
use bevy::prelude::*;
use charpaper_settings::Picks;
use charpaper_suite::Suite;

use crate::SceneSet;
use crate::assets::ARMATURE_SOURCE;
use crate::assets::CHARACTERS_SOURCE;
use crate::camera::SceneCamera;
use crate::camera::ShownOrbit;
use crate::camera::ShownRig;
use crate::character::Character;
use crate::character::CharacterClips;
use crate::character::Expressions;
use crate::character::ShownSkin;
use crate::character::SkinObjects;
use crate::config::SceneConfig;
use crate::environment::Baking;
use crate::environment::ShownEnvironment;
use crate::look::ActiveLook;
use crate::look::EditedLooks;
use crate::sky::SceneSky;
use crate::stage::Stage;
use crate::stage::StageOf;
use crate::state::CharacterState;
use crate::state::picks_of;

// Which suite each stage shows, and swapping it while the app runs. A missing or broken suite
// is logged and told to the panel, not fatal: a wallpaper with nothing on it beats one that
// never starts.
pub(crate) struct SuitePlugin;

impl Plugin for SuitePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AvailableSuites>().add_systems(Startup, discover_suites).add_systems(
            Update,
            (switch_suite.in_set(SceneSet::Switch), note_failed_files, look_again_while_empty),
        );
    }
}

// What went wrong with the suite a stage shows, a line each, for whoever made it. Emptied when
// the stage shows another.
#[derive(Component, Default, Debug, Clone, PartialEq)]
pub struct SuiteProblems(pub Vec<String>);

impl SuiteProblems {
    fn add(&mut self, problem: String) {
        if !self.0.contains(&problem) {
            self.0.push(problem);
        }
    }
}

// A newtype because Suite lives in a Bevy-free crate.
#[derive(Component, Deref)]
pub struct ActiveSuite(pub Suite);

pub(crate) fn folder_of(suite: &Suite) -> String {
    suite.root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl ActiveSuite {
    pub fn folder(&self) -> String {
        folder_of(self)
    }

    pub(crate) fn remembered(&self, remembered: &Remembered) -> Picks {
        remembered.0.get(&self.folder()).cloned().unwrap_or_default()
    }
}

#[derive(Resource, Default, Debug)]
pub struct AvailableSuites(pub Vec<String>);

// A stage's choices per suite, updated on leaving one, so coming back picks up where it was
// left.
#[derive(Component, Default)]
pub(crate) struct Remembered(pub BTreeMap<String, Picks>);

// Set even when loading failed, so a broken suite is tried once, not every frame.
#[derive(Component, Default)]
pub(crate) struct LoadedSuite(Option<String>);

// Reads the stage's suite again, its files having changed: it's left as on a switch, which
// keeps what the stage had picked, and loaded again a few frames later. By then Bevy has let go
// of the files' old assets, which it would otherwise hand back for the same paths.
#[derive(Component)]
pub(crate) struct Reloading {
    left: bool,
    frames: u8,
}

impl Default for Reloading {
    fn default() -> Self {
        Self { left: false, frames: 3 }
    }
}

pub(crate) fn discover_suites(config: Res<SceneConfig>, mut available: ResMut<AvailableSuites>) {
    let dir = &config.characters_dir;
    match list_suites(dir) {
        Ok(found) => available.0 = found,
        Err(err) => error!("cannot list character suites: {err}"),
    }
    debug!("character suites in {}: {:?}", dir.display(), available.0);
}

fn list_suites(dir: &Path) -> Result<Vec<String>, String> {
    let found = charpaper_suite::discover(dir).map_err(|err| chain(&err))?;
    Ok(found.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into()).collect())
}

// While there's no character, the folder is read again every few seconds, so one put in shows
// up without a restart and every stage starts showing it.
fn look_again_while_empty(
    time: Res<Time<Real>>,
    mut since: Local<Duration>,
    config: Res<SceneConfig>,
    mut available: ResMut<AvailableSuites>,
    mut stages: Query<&mut CharacterState, With<Stage>>,
) {
    const EVERY: Duration = Duration::from_secs(2);
    if !available.0.is_empty() {
        return;
    }
    *since += time.delta();
    if *since < EVERY {
        return;
    }
    *since = Duration::ZERO;
    let Ok(found) = list_suites(&config.characters_dir) else {
        return;
    };
    let Some(first) = found.first().cloned() else {
        return;
    };
    info!("character suites appeared: {found:?}");
    available.0 = found;
    for mut state in &mut stages {
        if state.suite.is_none() {
            state.suite = Some(first.clone());
        }
    }
}

// The suite asked for, or the first there is.
pub(crate) fn starting_suite(
    config: &SceneConfig,
    available: &AvailableSuites,
    asked: Option<String>,
) -> Option<String> {
    let dir = &config.characters_dir;
    let first = available.0.first().cloned();
    let suite = match &asked {
        Some(name) if available.0.contains(name) => Some(name.clone()),
        Some(name) => {
            error!("no suite named {name:?} in {}; using the first instead", dir.display());
            first
        }
        None => first,
    };
    if suite.is_none() {
        warn!("no character suites in {}", dir.display());
    }
    suite
}

pub(crate) fn switch_suite(
    mut commands: Commands,
    config: Res<SceneConfig>,
    mut stages: Query<(
        Entity,
        &ShownOrbit,
        &mut LoadedSuite,
        &mut CharacterState,
        Option<&ActiveSuite>,
        Option<&ActiveLook>,
        &mut Remembered,
        &mut EditedLooks,
        &mut SuiteProblems,
        Option<&mut Reloading>,
    )>,
    mut teardown: Teardown,
) {
    for (
        stage,
        orbit,
        mut loaded,
        mut state,
        active,
        look,
        mut remembered,
        mut edited,
        mut problems,
        reloading,
    ) in &mut stages
    {
        let mut leave = |commands: &mut Commands, teardown: &mut Teardown| {
            if let Some(old) = active {
                remembered.0.entry(old.folder()).or_default().merge(picks_of(&state, orbit));
                if let Some(look) = look {
                    edited.keep(old, look);
                }
                teardown.run(commands, stage);
                info!("left suite {:?}", old.name);
            }
        };
        if let Some(mut reloading) = reloading {
            if !reloading.left {
                leave(&mut commands, &mut teardown);
                loaded.0 = None;
                reloading.left = true;
                continue;
            }
            if reloading.frames > 0 {
                reloading.frames -= 1;
                continue;
            }
            commands.entity(stage).remove::<Reloading>();
        } else if loaded.0 == state.suite {
            continue;
        } else {
            leave(&mut commands, &mut teardown);
        }
        *state = CharacterState { suite: state.suite.clone(), ..default() };
        loaded.0 = state.suite.clone();
        problems.set_if_neq(SuiteProblems::default());

        let Some(name) = &state.suite else {
            continue;
        };
        let root = config.characters_dir.join(name);
        let suite = match Suite::load(&root) {
            Ok(suite) => suite,
            Err(err) => {
                let reason = chain(&err);
                error!("cannot load suite at {}: {reason}", root.display());
                problems.add(reason);
                continue;
            }
        };

        info!("showing suite {:?} from {}", suite.name, root.display());
        let look = edited.look_for(&suite);
        commands.entity(stage).insert((ActiveLook(look), ActiveSuite(suite)));
    }
}

// Any file of a suite that fails to load, a skin, a clip, a picture or a sound, goes to the
// problems of every stage showing that suite. A file that fails for a suite on no stage, as a
// close-up of another character may, is only logged, by Bevy.
fn note_failed_files(
    mut failed: MessageReader<UntypedAssetLoadFailedEvent>,
    mut stages: Query<(&LoadedSuite, &mut SuiteProblems)>,
) {
    for event in failed.read() {
        let source = event.path.source().as_str();
        if source != Some(CHARACTERS_SOURCE) && source != Some(ARMATURE_SOURCE) {
            continue;
        }
        let mut parts = event.path.path().iter();
        let Some(folder) = parts.next().map(|f| f.to_string_lossy().into_owned()) else {
            continue;
        };
        let file = format!("{}: ", parts.as_path().display());
        let problem = format!("{file}{}", failure(&event.error));
        for (loaded, mut problems) in &mut stages {
            // The armature loads a skin's file a second time, failing the same way.
            let known = problems.0.iter().any(|p| p.starts_with(&file));
            if loaded.0.as_deref() == Some(folder.as_str()) && !known {
                problems.add(problem.clone());
            }
        }
    }
}

// What went wrong, without the asset path and loader name Bevy puts in front of it.
fn failure(error: &AssetLoadError) -> String {
    match error {
        AssetLoadError::AssetReaderError(AssetReaderError::NotFound(_)) => "not found".into(),
        AssetLoadError::AssetLoaderError(error) => error.error().to_string(),
        error => error.to_string(),
    }
}

#[derive(SystemParam)]
pub(crate) struct Teardown<'w, 's> {
    characters: Query<'w, 's, (Entity, &'static ChildOf), With<Character>>,
    cameras: Query<'w, 's, Entity, With<SceneCamera>>,
    stage_of: StageOf<'w, 's>,
    shown: Query<
        'w,
        's,
        (
            &'static mut ShownSkin,
            &'static mut ShownRig,
            &'static mut ShownEnvironment,
            &'static mut Baking,
            &'static mut SkinObjects,
            &'static mut Expressions,
        ),
    >,
}

impl Teardown<'_, '_> {
    fn run(&mut self, commands: &mut Commands, stage: Entity) {
        for (entity, parent) in &self.characters {
            if parent.parent() == stage {
                commands.entity(entity).despawn();
            }
        }
        for camera in &self.cameras {
            if self.stage_of.get(camera) == Some(stage) {
                commands.entity(camera).remove::<(SceneSky, EnvironmentMapLight)>();
            }
        }
        let Ok((mut skin, mut rig, mut environment, mut baking, mut objects, mut expressions)) =
            self.shown.get_mut(stage)
        else {
            return;
        };
        for root in [rig.root.take(), environment.root.take()].into_iter().flatten() {
            commands.entity(root).despawn();
        }
        *skin = default();
        *rig = default();
        *environment = default();
        baking.0.clear();
        objects.0.clear();
        expressions.0.clear();
        commands.entity(stage).remove::<(ActiveSuite, ActiveLook, CharacterClips)>();
    }
}

// Display alone drops details like the TOML line and column.
fn chain(err: &dyn Error) -> String {
    let mut text = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        text.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    text
}
