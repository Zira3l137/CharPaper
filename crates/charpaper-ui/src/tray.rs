use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use charpaper_scene::AvailableSuites;
use charpaper_scene::CharacterState;
use charpaper_scene::Stage;
use charpaper_scene::StageKey;
use charpaper_settings::OpenRequest;
use charpaper_settings::PausedByUser;
use charpaper_settings::Volumes;
use charpaper_tray::Tray;
use charpaper_tray::TrayAction;
use charpaper_tray::TrayMenu;
use charpaper_tray::TrayStage;
use charpaper_tray::TrayText;
use i18n_embed_fl::fl;

use crate::locale::Locale;

// Stages come and go with monitors, which nothing here hears of, so the menu is also looked at
// this often. It's only sent to the tray when it changed.
const LOOK_EVERY: Duration = Duration::from_secs(1);

// What the app can be woken with when the tray asks for something while it rests. The app
// inserts it; without it, a pick waits for the next frame, a second at most.
#[derive(Resource, Clone)]
pub struct WakeApp(pub Arc<dyn Fn() + Send + Sync>);

pub(crate) struct TrayPlugin;

impl Plugin for TrayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PausedByUser>()
            .add_message::<OpenRequest>()
            .add_systems(Update, (start_tray, update_tray, act).chain())
            .add_systems(Last, remove_tray);
    }
}

#[derive(Resource)]
struct TrayIcon {
    tray: Tray,
    shown: TrayMenu,
    since: Duration,
}

fn start_tray(
    mut commands: Commands,
    mut tried: Local<bool>,
    wake: Option<Res<WakeApp>>,
    locale: Res<Locale>,
    sources: MenuSources,
) {
    if *tried {
        return;
    }
    *tried = true;
    let wake = wake.map_or_else(|| Arc::new(|| {}) as charpaper_tray::Wake, |w| w.0.clone());
    let menu = sources.menu(&locale);
    match Tray::start(menu.clone(), wake) {
        Ok(tray) => commands.insert_resource(TrayIcon { tray, shown: menu, since: Duration::ZERO }),
        Err(err) => warn!("no tray icon: {err}"),
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct MenuSources<'w, 's> {
    paused: Res<'w, PausedByUser>,
    volumes: Res<'w, Volumes>,
    suites: Res<'w, AvailableSuites>,
    stages: Query<'w, 's, (&'static StageKey, &'static CharacterState), With<Stage>>,
}

impl MenuSources<'_, '_> {
    fn changed(&self, locale: &Res<Locale>) -> bool {
        self.paused.is_changed()
            || self.volumes.is_changed()
            || self.suites.is_changed()
            || locale.is_changed()
    }

    fn menu(&self, l: &Locale) -> TrayMenu {
        let mut stages: Vec<_> = self.stages.iter().collect();
        stages.sort_by_key(|(key, _)| key.0);
        let stages = stages
            .into_iter()
            .map(|(key, state)| TrayStage {
                id: key.0.index() as u32,
                name: fl!(l, "stage-name", letter = key.0.to_string()),
                characters: self.suites.0.clone(),
                shown: state.suite.clone(),
            })
            .collect();
        TrayMenu {
            tooltip: fl!(l, "tray-tooltip"),
            paused: self.paused.0,
            muted: self.volumes.muted,
            stages,
            text: TrayText {
                pause: fl!(l, "tray-pause"),
                resume: fl!(l, "tray-resume"),
                mute: fl!(l, "tray-mute"),
                character: fl!(l, "tray-character"),
                no_characters: fl!(l, "tray-no-characters"),
                open_folder: fl!(l, "tray-open-folder"),
                quit: fl!(l, "tray-quit"),
            },
        }
    }
}

fn update_tray(
    time: Res<Time<Real>>,
    icon: Option<ResMut<TrayIcon>>,
    locale: Res<Locale>,
    sources: MenuSources,
    changed_stages: Query<(), (With<Stage>, Changed<CharacterState>)>,
) {
    let Some(mut icon) = icon else {
        return;
    };
    icon.since += time.delta();
    let changed = sources.changed(&locale) || !changed_stages.is_empty();
    if !changed && icon.since < LOOK_EVERY {
        return;
    }
    icon.since = Duration::ZERO;
    let menu = sources.menu(&locale);
    if menu != icon.shown {
        icon.tray.show(menu.clone());
        icon.shown = menu;
    }
}

fn act(
    icon: Option<Res<TrayIcon>>,
    mut paused: ResMut<PausedByUser>,
    mut volumes: ResMut<Volumes>,
    suites: Res<AvailableSuites>,
    mut stages: Query<(&StageKey, &mut CharacterState), With<Stage>>,
    mut open: MessageWriter<OpenRequest>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(icon) = icon else {
        return;
    };
    for action in icon.tray.actions() {
        match action {
            TrayAction::TogglePause => {
                paused.0 = !paused.0;
                info!("{} from the tray", if paused.0 { "paused" } else { "resumed" });
            }
            TrayAction::ToggleMute => volumes.muted = !volumes.muted,
            TrayAction::ShowCharacter { stage, character } => {
                if !suites.0.contains(&character) {
                    continue;
                }
                let picked = stages.iter_mut().find(|(key, _)| key.0.index() as u32 == stage);
                if let Some((_, mut state)) = picked {
                    state.suite = Some(character);
                }
            }
            TrayAction::OpenCharactersFolder => {
                open.write(OpenRequest::CharactersFolder);
            }
            TrayAction::Quit => {
                info!("quitting, from the tray");
                exit.write(AppExit::Success);
            }
        }
    }
}

// Dropping the tray takes its icon off the taskbar. Done as the app quits, since a process
// that just ends leaves the icon there until the pointer passes over it.
fn remove_tray(mut commands: Commands, mut exits: MessageReader<AppExit>) {
    if exits.read().count() > 0 {
        commands.remove_resource::<TrayIcon>();
    }
}
