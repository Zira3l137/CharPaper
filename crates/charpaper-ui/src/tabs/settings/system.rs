use bevy::prelude::*;
use charpaper_settings::Changelog;
use charpaper_settings::DisplayMode;
use charpaper_settings::GraphicsCard;
use charpaper_settings::GraphicsCards;
use charpaper_settings::StartAtLogin;
use charpaper_settings::SystemSettings;
use charpaper_settings::UpdateAction;
use charpaper_settings::UpdateCheck;
use charpaper_settings::UpdateStatus;
use i18n_embed::fluent::FluentLanguageLoader;
use i18n_embed_fl::fl;

use crate::icons::Icon;
use crate::icons::icon;
use crate::locale::Locale;
use crate::panel::new_panel;
use crate::row::Change;
use crate::row::Setting;
use crate::row::Shown;
use crate::row::choice;
use crate::row::flip;
use crate::row::pick;
use crate::row::switch;
use crate::section::Section;
use crate::section::section;
use crate::theme::*;
use crate::widgets::display;
use crate::widgets::label;
use crate::widgets::translated;
use crate::widgets::translated_button;

pub(super) fn install(app: &mut App) {
    app.add_observer(open_release_page)
        .add_systems(
            Update,
            show_banner.run_if(resource_changed::<UpdateStatus>.or_eager(new_panel)),
        )
        .add_systems(
            Update,
            fill_changelog.run_if(
                resource_changed::<Changelog>
                    .or_eager(resource_changed::<Locale>)
                    .or_eager(new_panel),
            ),
        );
}

#[derive(Component)]
struct UpdateBanner;

#[derive(Component)]
struct ChangelogList;

#[derive(Component)]
struct OpenReleasePage;

// Over everything else on the tab while a newer version is on offer, and gone otherwise.
pub(super) fn update_banner() -> impl Bundle {
    (
        Node {
            display: Display::None,
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            padding: UiRect::new(Val::Px(14.0), Val::Px(14.0), Val::Px(12.0), Val::Px(4.0)),
            border_radius: BorderRadius::all(CARD_RADIUS),
            ..default()
        },
        Fill(SELECTED_BG),
        Pickable::IGNORE,
        UpdateBanner,
        children![
            (
                Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..default() },
                Pickable::IGNORE,
                children![
                    icon(Icon::Download, FontSize::Px(16.0), ACCENT),
                    translated(|l| fl!(l, "update-banner"), TITLE_SIZE, TEXT),
                ],
            ),
            update_version(),
            update(),
        ],
    )
}

fn show_banner(status: Res<UpdateStatus>, banners: Query<&mut Node, With<UpdateBanner>>) {
    let shown = display(!matches!(*status, UpdateStatus::Idle));
    for mut node in banners {
        if node.display != shown {
            node.display = shown;
        }
    }
}

pub(super) fn app_section() -> impl Bundle {
    section(
        |l| fl!(l, "section-app"),
        Section::App,
        children![
            Setting {
                label: |l| fl!(l, "label-mode"),
                help: |l| fl!(l, "help-mode"),
                show: |w, l| {
                    let mode = w.resource::<SystemSettings>().mode;
                    Some(choice(&DisplayMode::ALL, &mode, |mode| match mode {
                        DisplayMode::Wallpaper => fl!(l, "mode-wallpaper"),
                        DisplayMode::Windowed => fl!(l, "mode-window"),
                    }))
                },
                // The app restarts in the new mode, so a wheel passing over the row mustn't.
                change: |w, step| {
                    if !step.continuous {
                        pick(&DisplayMode::ALL, &mut w.resource_mut::<SystemSettings>().mode, step);
                    }
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-graphics-card"),
                help: |l| fl!(l, "help-graphics-card"),
                show: |w, l| {
                    let card = w.resource::<SystemSettings>().graphics_card;
                    let several = w.resource::<GraphicsCards>().0 > 1;
                    let shown = choice(&GraphicsCard::ALL, &card, |card| match card {
                        GraphicsCard::Fastest => fl!(l, "graphics-card-fastest"),
                        GraphicsCard::PowerSaving => fl!(l, "graphics-card-power-saving"),
                    });
                    Some(shown.when(several))
                },
                // Restarts too, as the mode does.
                change: |w, step| {
                    if !step.continuous {
                        let mut settings = w.resource_mut::<SystemSettings>();
                        pick(&GraphicsCard::ALL, &mut settings.graphics_card, step);
                    }
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-start-at-login"),
                help: |l| fl!(l, "help-start-at-login"),
                show: |w, l| {
                    let start = w.resource::<StartAtLogin>().0;
                    Some(switch(l, start == Some(true)).when(start.is_some()))
                },
                change: |w, step| {
                    if let Some(on) = &mut w.resource_mut::<StartAtLogin>().0 {
                        flip(on, step);
                    }
                },
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-check-updates"),
                help: |l| fl!(l, "help-check-updates"),
                show: |w, l| Some(switch(l, w.resource::<SystemSettings>().check_for_updates)),
                change: |w, step| {
                    flip(&mut w.resource_mut::<SystemSettings>().check_for_updates, step);
                },
            }
            .switch(),
            check_now(),
        ],
    )
}

// A button that looks for a newer version and installs what it finds, saying how the last look
// went. Gone while an update downloads: the banner shows that.
fn check_now() -> impl Bundle {
    Setting {
        label: |l| fl!(l, "label-update-now"),
        help: |l| fl!(l, "help-update-now"),
        show: |w, l| {
            let busy = matches!(
                w.resource::<UpdateStatus>(),
                UpdateStatus::Downloading { .. } | UpdateStatus::Installing { .. }
            );
            let label = match w.resource::<UpdateCheck>() {
                UpdateCheck::Unavailable => return Some(Shown::Hidden),
                _ if busy => return Some(Shown::Hidden),
                UpdateCheck::Ready => fl!(l, "update-check"),
                UpdateCheck::Checking => fl!(l, "update-checking"),
                UpdateCheck::Latest => fl!(l, "update-latest"),
                UpdateCheck::Failed => fl!(l, "update-check-failed"),
            };
            Some(Shown::Choice { labels: vec![label], current: None })
        },
        change: |w, step| {
            if let Change::To(0) = step.change {
                w.write_message(UpdateAction::Check);
            }
        },
    }
    .segments()
}

// The banner's two rows are buttons rather than settings: segments with none current, which act
// on a click and ignore the wheel passing over them.

// The version on offer, and how its download goes. Its value opens what changed since the
// running version, with a button to the release's page for the rest.
fn update_version() -> impl Bundle {
    Setting {
        label: |l| fl!(l, "label-update-version"),
        help: |l| fl!(l, "help-update-version"),
        show: |w, l| {
            let text = match w.resource::<UpdateStatus>() {
                UpdateStatus::Idle => return Some(Shown::Hidden),
                UpdateStatus::Available { version } => version.clone(),
                UpdateStatus::Downloading { version, done, total } => {
                    let percent = (done * 100).checked_div(*total).unwrap_or(0);
                    fl!(l, "update-downloading", version = version.as_str(), percent = percent)
                }
                UpdateStatus::Failed { version, .. } => {
                    fl!(l, "update-failed", version = version.as_str())
                }
                UpdateStatus::Installing { version } => {
                    fl!(l, "update-restarting", version = version.as_str())
                }
            };
            Some(Shown::Choice { labels: vec![text], current: Some(0) })
        },
        change: |_, _| {},
    }
    .drawer(
        None,
        children![
            (
                Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() },
                Pickable::IGNORE,
                ChangelogList,
            ),
            translated_button(|l| fl!(l, "update-open-page"))
                .node(|n| {
                    n.align_self = AlignSelf::FlexStart;
                    n.margin = UiRect::vertical(Val::Px(8.0));
                })
                .build(OpenReleasePage),
        ],
    )
}

fn update() -> impl Bundle {
    Setting {
        label: |l| fl!(l, "label-update"),
        help: |l| fl!(l, "help-update"),
        show: |w, l| {
            let install = match w.resource::<UpdateStatus>() {
                UpdateStatus::Available { .. } => fl!(l, "update-install"),
                UpdateStatus::Failed { .. } => fl!(l, "update-retry"),
                _ => return Some(Shown::Hidden),
            };
            Some(Shown::Choice { labels: vec![install, fl!(l, "update-skip")], current: None })
        },
        change: |w, step| {
            let action = match step.change {
                Change::To(0) => UpdateAction::Install,
                Change::To(1) => UpdateAction::Skip,
                _ => return,
            };
            w.write_message(action);
        },
    }
    .segments()
}

// A version's number, then its changes. Their sections are only named when there are several:
// most versions have little but Other.
fn fill_changelog(
    mut commands: Commands,
    changelog: Res<Changelog>,
    locale: Res<Locale>,
    lists: Query<Entity, With<ChangelogList>>,
) {
    for list in &lists {
        commands.entity(list).despawn_children().with_children(|list| {
            for notes in &changelog.0 {
                list.spawn((
                    label(&notes.version, BODY_SIZE, TEXT),
                    Node { margin: UiRect::top(Val::Px(4.0)), ..default() },
                ));
                let titled = notes.sections.len() > 1;
                for (title, items) in &notes.sections {
                    if titled {
                        list.spawn(label(section_title(&locale, title), SMALL_SIZE, TEXT_DIM));
                    }
                    for item in items {
                        list.spawn(label(format!("• {item}"), CONTROL_SIZE, TEXT_LABEL));
                    }
                }
            }
        });
    }
}

// The release notes' section names are cliff.toml's, in English.
fn section_title(l: &FluentLanguageLoader, title: &str) -> String {
    match title {
        "Features" => fl!(l, "changelog-features"),
        "Fixes" => fl!(l, "changelog-fixes"),
        "Performance" => fl!(l, "changelog-performance"),
        "Refactoring" => fl!(l, "changelog-refactoring"),
        "Documentation" => fl!(l, "changelog-documentation"),
        "Tests" => fl!(l, "changelog-tests"),
        "Build" => fl!(l, "changelog-build"),
        "Reverts" => fl!(l, "changelog-reverts"),
        "Other" => fl!(l, "changelog-other"),
        other => other.to_string(),
    }
}

fn open_release_page(
    event: On<Pointer<Click>>,
    buttons: Query<(), With<OpenReleasePage>>,
    mut actions: MessageWriter<UpdateAction>,
) {
    if buttons.contains(event.entity) {
        actions.write(UpdateAction::OpenPage);
    }
}
