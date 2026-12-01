mod color;
mod effects;
mod lighting;

use bevy::prelude::*;
use charpaper_scene::ActiveLook;
use charpaper_scene::ActiveSuite;
use charpaper_scene::CharacterState;
use charpaper_scene::Focused;
use charpaper_scene::LookEdited;
use charpaper_scene::RestoreLook;
use charpaper_scene::focused_changed;
use charpaper_settings::Graphics;
use charpaper_suite::Environment;
use charpaper_suite::EnvironmentEntry;
use charpaper_suite::Look;
use charpaper_suite::ResolvedLook;
use i18n_embed_fl::fl;

use crate::panel::new_panel;
use crate::row::FocusedWorld;
use crate::theme::*;
use crate::widgets::display;
use crate::widgets::translated;
use crate::widgets::translated_button;

// The banner over the Look tab that drops the viewer's look edits.
pub(crate) struct LookPlugin;

impl Plugin for LookPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_click).add_systems(
            Update,
            show_restore.run_if(focused_changed::<LookEdited>.or_eager(new_panel)),
        );
    }
}

// Shown while the viewer has changed the look.
#[derive(Component)]
struct RestoreBanner;

#[derive(Component)]
struct RestoreButton;

// How the picture looks: the light, the color, and an effect to a section, each folding away
// to a line saying how it's set. Most of it is the look, which the app saves with the stage;
// which effects show at all is the stage's Graphics, where the preset can keep them off.
pub(crate) fn look_page() -> impl Bundle {
    children![
        restore_banner(),
        lighting::light(),
        color::color(),
        effects::bloom(),
        effects::depth_of_field(),
        effects::fog(),
        effects::ambient_occlusion(),
        effects::strokes(),
        effects::film(),
    ]
}

fn restore_banner() -> impl Bundle {
    (
        Node {
            display: Display::None,
            align_items: AlignItems::Center,
            column_gap: Val::Px(10.0),
            padding: UiRect::new(Val::Px(14.0), Val::Px(8.0), Val::Px(8.0), Val::Px(8.0)),
            border_radius: BorderRadius::all(CARD_RADIUS),
            ..default()
        },
        Fill(SELECTED_BG),
        Pickable::IGNORE,
        RestoreBanner,
        children![
            (
                translated(|l| fl!(l, "look-edited"), SMALL_SIZE, TEXT_LABEL),
                Node { flex_grow: 1.0, min_width: Val::ZERO, ..default() },
            ),
            translated_button(|l| fl!(l, "restore-look")).build(RestoreButton),
        ],
    )
}

fn show_restore(edited: Focused<LookEdited>, mut banners: Query<&mut Node, With<RestoreBanner>>) {
    let Some(edited) = edited.get() else {
        return;
    };
    for mut node in &mut banners {
        node.display = display(edited.0);
    }
}

fn on_click(
    event: On<Pointer<Click>>,
    buttons: Query<(), With<RestoreButton>>,
    mut restore: MessageWriter<RestoreLook>,
) {
    if buttons.contains(event.entity) {
        restore.write(RestoreLook);
    }
}

// The look as the focused stage shows it: the suite's, with the viewer's edits, for the
// environment on screen. Until a look loads, the panel uses defaults.
pub(super) fn resolved(world: &World) -> Option<ResolvedLook> {
    let state = world.focused::<CharacterState>()?;
    Some(world.focused::<ActiveLook>().map_or_else(ResolvedLook::default, |look| {
        ResolvedLook::new(&look.0, state.environment.as_deref())
    }))
}

// The environment on screen, from the suite. None when it shows none.
pub(super) fn shown_environment(world: &World) -> Option<&Environment> {
    let name = world.focused::<CharacterState>()?.environment.as_ref()?;
    world.focused::<ActiveSuite>()?.environments.iter().find(|e| &e.name == name)
}

// Edits the focused stage's look, which the app saves with the stage. `edit` gets the values as
// they are now, and the name of the environment on screen: environment settings are kept per
// environment, so they only change while one shows.
pub(super) fn edit_look(
    world: &mut World,
    edit: impl FnOnce(&mut Look, &ResolvedLook, Option<&str>),
) {
    let Some(environment) = world.focused::<CharacterState>().map(|s| s.environment.clone()) else {
        return;
    };
    let Some(mut look) = world.focused_mut::<ActiveLook>() else {
        return;
    };
    let resolved = ResolvedLook::new(&look.0, environment.as_deref());
    edit(&mut look.0, &resolved, environment.as_deref());
}

// Environment edits only have a destination once an environment is chosen.
pub(super) fn edit_environment(
    world: &mut World,
    edit: impl FnOnce(&mut EnvironmentEntry, &ResolvedLook),
) {
    let Some(name) = world.focused::<CharacterState>().and_then(|s| s.environment.clone()) else {
        return;
    };
    world.edit(|look: &mut ActiveLook| {
        let current = ResolvedLook::new(&look.0, Some(&name));
        edit(look.environments.entry(name).or_default(), &current);
    });
}

// Fog only shows in an environment with fog boxes.
pub(super) fn foggy(world: &World) -> bool {
    shown_environment(world).is_some_and(|e| !e.settings.fog.is_empty())
}

// The rows that tune the blur, while there is one.
pub(super) fn blurs(world: &World) -> bool {
    has_lens(world) && world.focused::<Graphics>().is_some_and(|g| g.depth_of_field.enabled)
}

// Depth of field only for a camera whose lens asks for it, as the scene reads it.
fn has_lens(world: &World) -> bool {
    let (Some(state), Some(suite)) =
        (world.focused::<CharacterState>(), world.focused::<ActiveSuite>())
    else {
        return false;
    };
    match state.camera.as_deref() {
        None => suite.camera.f_stop.is_some(),
        Some(name) => suite.cameras.iter().any(|c| c.name == name && c.settings.f_stop.is_some()),
    }
}
