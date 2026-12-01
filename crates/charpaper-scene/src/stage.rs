use std::collections::BTreeSet;

use bevy::app::HierarchyPropagatePlugin;
use bevy::app::Propagate;
use bevy::app::PropagateSet;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::visibility::VisibilitySystems;
use bevy::ecs::component::Mutable;
use bevy::ecs::query::QueryData;
use bevy::ecs::query::QueryItem;
use bevy::ecs::system::SystemParam;
use bevy::light::cluster::GlobalClusterSettings;
use bevy::prelude::*;
use charpaper_audio::Fader;
use charpaper_settings::GazeSettings;
use charpaper_settings::Graphics;
use charpaper_settings::MusicSettings;
use charpaper_settings::PhysicsSettings;
use charpaper_settings::StageId;
use charpaper_settings::StageSeed;
use charpaper_settings::StageSeeds;
use charpaper_settings::ViewSettings;

use crate::camera::ShownOrbit;
use crate::camera::ShownRig;
use crate::camera::view_bundle;
use crate::character::Expressions;
use crate::character::ShownSkin;
use crate::character::SkinObjects;
use crate::clips::Timeline;
use crate::config::SceneConfig;
use crate::environment::Baking;
use crate::environment::ShownEnvironment;
use crate::gaze::CursorPosition;
use crate::gaze::GazeRig;
use crate::look::ActiveLook;
use crate::look::EditedLooks;
use crate::look::LookEdited;
use crate::lut::ShownLut;
use crate::screens::Screen;
use crate::screens::ScreenSync;
use crate::screens::ShowsStage;
use crate::soundscape::Soundscape;
use crate::state::CharacterState;
use crate::state::picks_of;
use crate::suite::ActiveSuite;
use crate::suite::AvailableSuites;
use crate::suite::LoadedSuite;
use crate::suite::Remembered;
use crate::suite::SuiteProblems;
use crate::suite::starting_suite;

// One scene running on its own: a suite with its character, environment and view, and what
// the viewer picked for them. Everything a stage spawns hangs under it, so despawning it takes
// all of that away. A stage runs while a screen shows it.
#[derive(Component)]
#[require(
    Transform,
    Visibility,
    CharacterState,
    GazeSettings,
    ViewSettings,
    MusicSettings,
    PhysicsSettings,
    Remembered,
    LoadedSuite,
    SuiteProblems,
    LookEdited,
    EditedLooks,
    ShownSkin,
    ShownOrbit,
    SkinObjects,
    Expressions,
    Timeline,
    ShownRig,
    ShownEnvironment,
    Baking,
    ShownLut,
    Soundscape,
    GazeRig,
    Fader,
    Graphics
)]
pub struct Stage;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageKey(pub StageId);

// The stage the viewer is pointing at: the one under the cursor, which the panels show and
// change.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct FocusedStage(pub Option<Entity>);

pub(crate) struct StagePlugin;

impl Plugin for StagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FocusedStage>()
            .add_plugins(HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate))
            .configure_sets(
                PostUpdate,
                PropagateSet::<RenderLayers>::default().before(VisibilitySystems::CheckVisibility),
            )
            .add_observer(remember_stage)
            .add_systems(Startup, cluster_on_cpu)
            .add_systems(PreUpdate, (sync_stages, follow_cursor).chain().in_set(ScreenSync));
    }
}

// Bevy can sort lights into each camera's clusters on the GPU or the CPU, and picks the GPU
// where it can. In Bevy 0.19 only the CPU's way checks render layers: on the GPU, every
// stage's lamps would light, and shadow, every other stage. CharPaper's scenes have a handful
// of lights, which the CPU sorts in no time.
fn cluster_on_cpu(settings: Option<ResMut<GlobalClusterSettings>>) {
    if let Some(mut settings) = settings {
        settings.gpu_clustering = None;
    }
}

pub(crate) fn sync_stages(
    mut commands: Commands,
    config: Res<SceneConfig>,
    available: Res<AvailableSuites>,
    seeds: Res<StageSeeds>,
    screens: Query<&ShowsStage>,
    stages: Query<(Entity, &StageKey)>,
) {
    let wanted: BTreeSet<StageId> = screens.iter().map(|shows| shows.0).collect();
    for (stage, key) in &stages {
        if !wanted.contains(&key.0) {
            info!("stage {} rests: no monitor shows it", key.0);
            commands.entity(stage).despawn();
        }
    }
    for id in wanted {
        if stages.iter().any(|(_, key)| key.0 == id) {
            continue;
        }
        let seed = seeds.0.get(&id).cloned().unwrap_or_default();
        // The --suite flag picks stage A's suite.
        let asked = if id == StageId::FIRST { config.suite.clone() } else { None };
        let suite = starting_suite(&config, &available, asked.or(seed.suite));
        let stage = commands
            .spawn((
                Name::new(format!("Stage {id}")),
                Stage,
                StageKey(id),
                CharacterState { suite, ..default() },
                seed.gaze,
                Remembered(seed.suites),
                EditedLooks(seed.looks),
                seed.graphics,
                seed.music,
                seed.physics,
                seed.view,
                // Every stage stands at the origin, overlapping the others, and only its render
                // layer keeps it apart. Placed far away instead, its positions would lose the
                // fraction of a millimetre that layered meshes keep between them, and they would
                // flicker through each other. Layer 0 is everything outside the stages, which no
                // stage camera sees. Bevy's light probes and clustered decals ignore layers, so a
                // stage can't use them yet.
                Propagate(RenderLayers::layer(id.index() + 1)),
            ))
            .id();
        commands.spawn((view_bundle(), ChildOf(stage)));
        info!("stage {id} starts");
    }
}

// A stage going away leaves its seed behind, so it picks up where it was when it comes back.
fn remember_stage(
    removed: On<Remove, Stage>,
    stages: Query<StageMemory>,
    mut seeds: ResMut<StageSeeds>,
) {
    if let Ok(memory) = stages.get(removed.entity) {
        seeds.0.insert(memory.key.0, seed_of(memory));
    }
}

#[derive(QueryData)]
struct StageMemory {
    key: &'static StageKey,
    state: &'static CharacterState,
    gaze: &'static GazeSettings,
    view: &'static ViewSettings,
    music: &'static MusicSettings,
    physics: &'static PhysicsSettings,
    orbit: &'static ShownOrbit,
    remembered: &'static Remembered,
    edited: &'static EditedLooks,
    graphics: &'static Graphics,
    shown: Option<(&'static ActiveSuite, &'static ActiveLook)>,
}

fn seed_of(memory: QueryItem<'_, '_, StageMemory>) -> StageSeed {
    let mut suites = memory.remembered.0.clone();
    let mut looks = EditedLooks(memory.edited.0.clone());
    if let Some((suite, look)) = memory.shown {
        suites.entry(suite.folder()).or_default().merge(picks_of(memory.state, memory.orbit));
        looks.keep(suite, look);
    }
    StageSeed {
        suite: memory.state.suite.clone(),
        gaze: memory.gaze.clone(),
        view: memory.view.clone(),
        music: memory.music.clone(),
        physics: memory.physics.clone(),
        suites,
        looks: looks.0,
        graphics: memory.graphics.clone(),
    }
}

// What the app saves: every stage's seed, running or not.
#[derive(SystemParam)]
pub struct StageMemories<'w, 's> {
    seeds: Res<'w, StageSeeds>,
    stages: Query<'w, 's, StageMemory>,
}

impl StageMemories<'_, '_> {
    pub fn all(&self) -> StageSeeds {
        let mut all = self.seeds.clone();
        for memory in &self.stages {
            all.0.insert(memory.key.0, seed_of(memory));
        }
        all
    }
}

pub fn stage_memory_changed(
    seeds: Res<StageSeeds>,
    stages: Query<
        (),
        (
            With<Stage>,
            // Remembered only changes along with CharacterState, on a switch of suite.
            Or<(
                Changed<CharacterState>,
                Changed<GazeSettings>,
                Changed<ViewSettings>,
                Changed<MusicSettings>,
                Changed<PhysicsSettings>,
                Changed<ShownOrbit>,
                Added<ActiveSuite>,
                Changed<ActiveLook>,
                Changed<Graphics>,
            )>,
        ),
    >,
) -> bool {
    seeds.is_changed() || !stages.is_empty()
}

// The cursor over a screen focuses the stage it shows. Off the screens, the focus stays.
fn follow_cursor(
    cursor: Res<CursorPosition>,
    screens: Query<(&Screen, &ShowsStage)>,
    stages: Query<(Entity, &StageKey)>,
    mut focused: ResMut<FocusedStage>,
) {
    let stage_of = |id: StageId| stages.iter().find(|(_, key)| key.0 == id).map(|(e, _)| e);
    let pointed = cursor
        .0
        .and_then(|at| screens.iter().find(|(screen, _)| screen.window == at.window))
        .and_then(|(_, shows)| stage_of(shows.0));
    let kept = focused.0.filter(|&stage| stages.contains(stage));
    let first = || stages.iter().min_by_key(|(_, key)| key.0).map(|(stage, _)| stage);
    focused.set_if_neq(FocusedStage(pointed.or(kept).or_else(first)));
}

// The stage an entity belongs to: the nearest one above it, or itself.
#[derive(SystemParam)]
pub(crate) struct StageOf<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    stages: Query<'w, 's, (), With<Stage>>,
}

impl StageOf<'_, '_> {
    pub fn get(&self, entity: Entity) -> Option<Entity> {
        std::iter::once(entity)
            .chain(self.parents.iter_ancestors(entity))
            .find(|&e| self.stages.contains(e))
    }
}

// What the panel reads: one of the focused stage's components.
#[derive(SystemParam)]
pub struct Focused<'w, 's, T: Component> {
    focused: Res<'w, FocusedStage>,
    stages: Query<'w, 's, &'static T, With<Stage>>,
}

impl<T: Component> Focused<'_, '_, T> {
    pub fn get(&self) -> Option<&T> {
        self.stages.get(self.focused.0?).ok()
    }
}

// What the panel changes: one of the focused stage's components.
#[derive(SystemParam)]
pub struct FocusedMut<'w, 's, T: Component<Mutability = Mutable>> {
    focused: Res<'w, FocusedStage>,
    stages: Query<'w, 's, &'static mut T, With<Stage>>,
}

impl<T: Component<Mutability = Mutable>> FocusedMut<'_, '_, T> {
    pub fn get(&self) -> Option<&T> {
        self.stages.get(self.focused.0?).ok()
    }

    pub fn get_mut(&mut self) -> Option<Mut<'_, T>> {
        self.stages.get_mut(self.focused.0?).ok()
    }
}

// Run conditions for the panel, standing in for resource_changed and resource_added. Moving
// the focus to another stage counts as a change of everything it shows.

pub fn focused_changed<T: Component>(
    focused: Res<FocusedStage>,
    stages: Query<Ref<T>, With<Stage>>,
) -> bool {
    let current = focused.0.and_then(|stage| stages.get(stage).ok());
    current.is_some_and(|value| focused.is_changed() || value.is_changed())
}

pub fn focused_added<T: Component>(
    focused: Res<FocusedStage>,
    stages: Query<Ref<T>, With<Stage>>,
) -> bool {
    let current = focused.0.and_then(|stage| stages.get(stage).ok());
    current.is_some_and(|value| focused.is_changed() || value.is_added())
}

pub fn focused_has<T: Component>(
    focused: Res<FocusedStage>,
    stages: Query<(), (With<T>, With<Stage>)>,
) -> bool {
    focused.0.is_some_and(|stage| stages.contains(stage))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use charpaper_settings::SavedState;

    use super::*;
    use crate::suite::switch_suite;

    struct Suites(PathBuf);

    impl Suites {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("charpaper-stage-memory-{}", std::process::id()));
            for name in ["Demo", "Other"] {
                let folder = root.join(name);
                fs::create_dir_all(&folder).unwrap();
                fs::write(folder.join("suite.toml"), "schema = 2\n").unwrap();
                fs::write(
                    folder.join("model.gltf"),
                    r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
                       "nodes":[{"name":"Armature"}]}"#,
                )
                .unwrap();
            }
            Self(root)
        }

        fn app(&self, seeds: StageSeeds) -> App {
            let mut app = App::new();
            app.insert_resource(SceneConfig { characters_dir: self.0.clone(), ..default() })
                .insert_resource(AvailableSuites(vec!["Demo".into(), "Other".into()]))
                .insert_resource(seeds)
                .add_observer(remember_stage)
                .add_systems(PreUpdate, sync_stages)
                .add_systems(Update, switch_suite);
            app
        }
    }

    impl Drop for Suites {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn only_stage(app: &mut App) -> Entity {
        let world = app.world_mut();
        world.query_filtered::<Entity, With<Stage>>().single(world).unwrap()
    }

    fn memories(app: &mut App) -> StageSeeds {
        app.world_mut().run_system_cached(|stages: StageMemories| stages.all()).unwrap()
    }

    #[test]
    fn suite_and_stage_memories_survive_a_switch_disconnect_and_restart() {
        let suites = Suites::new();
        let disconnected = StageId::new(1).unwrap();
        let saved_disconnected = StageSeed { suite: Some("Demo".into()), ..default() };
        let mut seeds = StageSeeds::default();
        seeds.0.insert(disconnected, saved_disconnected.clone());
        let mut app = suites.app(seeds);

        let screen = app.world_mut().spawn(ShowsStage(StageId::FIRST)).id();
        app.update();
        let stage = only_stage(&mut app);
        assert_eq!(app.world().get::<ActiveSuite>(stage).unwrap().folder(), "Demo");
        app.world_mut().get_mut::<CharacterState>(stage).unwrap().skin = Some("formal".into());
        app.world_mut().get_mut::<ActiveLook>(stage).unwrap().post.exposure = Some(0.5);

        app.world_mut().get_mut::<CharacterState>(stage).unwrap().suite = Some("Other".into());
        app.update();
        assert_eq!(app.world().get::<ActiveSuite>(stage).unwrap().folder(), "Other");
        app.world_mut().get_mut::<CharacterState>(stage).unwrap().skin = Some("casual".into());
        app.world_mut().get_mut::<ActiveLook>(stage).unwrap().post.exposure = Some(0.75);
        app.world_mut().get_mut::<ViewSettings>(stage).unwrap().locked = true;

        let running = memories(&mut app);
        let first = &running.0[&StageId::FIRST];
        assert_eq!(first.suites["Demo"].skin.as_deref(), Some("formal"));
        assert_eq!(first.suites["Other"].skin.as_deref(), Some("casual"));
        assert_eq!(running.0[&disconnected], saved_disconnected);

        app.world_mut().despawn(screen);
        app.update();
        assert!(app.world().get_entity(stage).is_err());
        assert_eq!(memories(&mut app), running);

        let path = suites.0.join(charpaper_settings::STATE_FILE);
        let state = SavedState { stages: running.clone(), ..default() };
        assert!(charpaper_settings::write(&path, &state).unwrap().is_none());
        let loaded = charpaper_settings::load(&path);
        assert_eq!(loaded.state, state);
        let mut restarted = suites.app(loaded.state.stages);
        restarted.world_mut().spawn(ShowsStage(StageId::FIRST));
        restarted.update();
        let stage = only_stage(&mut restarted);
        assert_eq!(restarted.world().get::<ActiveSuite>(stage).unwrap().folder(), "Other");
        assert_eq!(restarted.world().get::<ActiveLook>(stage).unwrap().post.exposure, Some(0.75));
        assert!(restarted.world().get::<ViewSettings>(stage).unwrap().locked);
        assert_eq!(memories(&mut restarted), running);
    }
}
