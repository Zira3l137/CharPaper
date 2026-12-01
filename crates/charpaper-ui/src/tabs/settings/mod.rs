mod display;
mod system;
pub(crate) use display::{PickedMonitor, this_monitor};

use bevy::prelude::*;
use charpaper_settings::Hsv;
use charpaper_settings::Palette;
use charpaper_settings::PanelSide;
use charpaper_settings::UiState;
use i18n_embed_fl::fl;

use crate::locale::Languages;
use crate::row::Scale;
use crate::row::Setting;
use crate::row::choice;
use crate::row::flip;
use crate::row::number;
use crate::row::percent;
use crate::row::pick;
use crate::row::switch;
use crate::section::Section;
use crate::section::section;
use crate::theme::*;

// The list of monitors, which are not rows but a button each, and the list of what changed
// in a newer version.
pub(crate) struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        display::install(app);
        system::install(app);
    }
}

// Settings of the app itself rather than of what it shows: how and when it runs, which
// monitors it is on and which stage each shows, how often it draws and when it stops, and the
// panel's language and looks.
pub(crate) fn page() -> impl Bundle {
    children![
        system::update_banner(),
        system::app_section(),
        display::display_section(),
        interface()
    ]
}

fn interface() -> impl Bundle {
    section(
        |l| fl!(l, "section-interface"),
        Section::Interface,
        children![
            Setting {
                label: |l| fl!(l, "label-language"),
                help: |l| fl!(l, "help-language"),
                show: |w, l| {
                    let languages = w.resource::<Languages>();
                    let label = |tag: &Option<String>| match tag {
                        None => fl!(l, "language-system"),
                        Some(tag) => languages.name(tag).unwrap_or(tag).to_string(),
                    };
                    let current = &w.resource::<UiState>().language;
                    Some(choice(&languages_of(languages), current, label))
                },
                change: |w, step| {
                    let options = languages_of(w.resource::<Languages>());
                    pick(&options, &mut w.resource_mut::<UiState>().language, step);
                },
            }
            .picker(),
            Setting {
                label: |l| fl!(l, "label-theme"),
                help: |l| fl!(l, "help-theme"),
                show: |w, l| {
                    let palette = w.resource::<UiState>().theme.palette;
                    Some(choice(&Palette::ALL, &palette, |palette| match palette {
                        Palette::Slate => fl!(l, "theme-slate"),
                        Palette::Midnight => fl!(l, "theme-midnight"),
                        Palette::Light => fl!(l, "theme-light"),
                    }))
                },
                change: |w, step| {
                    pick(&Palette::ALL, &mut w.resource_mut::<UiState>().theme.palette, step);
                },
            }
            .segments(),
            accent(),
            Setting {
                label: |l| fl!(l, "label-opacity"),
                help: |l| fl!(l, "help-opacity"),
                show: |w, _| {
                    let opacity = w.resource::<UiState>().theme.opacity;
                    Some(OPACITY.number(percent(opacity), opacity))
                },
                change: |w, step| {
                    let mut ui = w.resource_mut::<UiState>();
                    ui.theme.opacity = OPACITY.nudge(ui.theme.opacity, step);
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-size"),
                help: |l| fl!(l, "help-size"),
                show: |w, _| {
                    let size = w.resource::<UiState>().theme.size;
                    Some(SIZE.number(percent(size), size))
                },
                change: |w, step| {
                    let mut ui = w.resource_mut::<UiState>();
                    ui.theme.size = SIZE.nudge(ui.theme.size, step);
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-side"),
                help: |l| fl!(l, "help-side"),
                show: |w, l| {
                    let side = w.resource::<UiState>().theme.side;
                    Some(choice(&PanelSide::ALL, &side, |side| match side {
                        PanelSide::Left => fl!(l, "side-left"),
                        PanelSide::Right => fl!(l, "side-right"),
                    }))
                },
                change: |w, step| {
                    pick(&PanelSide::ALL, &mut w.resource_mut::<UiState>().theme.side, step);
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-auto-hide"),
                help: |l| fl!(l, "help-auto-hide"),
                show: |w, l| Some(switch(l, w.resource::<UiState>().hide_reveal_button)),
                change: |w, step| flip(&mut w.resource_mut::<UiState>().hide_reveal_button, step),
            }
            .switch(),
        ],
    )
}

const OPACITY: Scale = Scale { step: 0.05, min: 0.4, max: 1.0, per_unit: 100.0 };
const SIZE: Scale = Scale { step: 0.05, min: 0.75, max: 1.5, per_unit: 100.0 };
const HUE_STEP: f32 = 5.0;
const PART: Scale = Scale { step: 0.02, min: 0.0, max: 1.0, per_unit: 100.0 };

// The value is the accent as hex. Its hue, saturation and brightness are rows in a drawer under
// it, which change it; the wheel over the value itself does nothing.
fn accent() -> impl Bundle {
    Setting {
        label: |l| fl!(l, "label-accent"),
        help: |l| fl!(l, "help-accent"),
        show: |w, _| {
            let hex = w.resource::<UiState>().theme.accent.hex();
            Some(choice(std::slice::from_ref(&hex), &hex, String::clone))
        },
        change: |_, _| {},
    }
    .drawer(
        Some(ACCENT),
        children![
            Setting {
                label: |l| fl!(l, "label-accent-hue"),
                help: |l| fl!(l, "help-accent-hue"),
                show: |w, _| {
                    let hue = w.resource::<UiState>().theme.accent.hue;
                    Some(number(format!("{hue:.0}°"), hue, 0.0, 360.0))
                },
                // Round the color wheel and past 360 back to 0, either way.
                change: |w, step| {
                    let mut ui = w.resource_mut::<UiState>();
                    let accent = &mut ui.theme.accent;
                    let hue = (accent.hue + step.by() as f32 * HUE_STEP).round();
                    *accent = Hsv::new(hue, accent.saturation, accent.value);
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-accent-saturation"),
                help: |l| fl!(l, "help-accent-saturation"),
                show: |w, _| {
                    let saturation = w.resource::<UiState>().theme.accent.saturation;
                    Some(PART.number(percent(saturation), saturation))
                },
                change: |w, step| {
                    let mut ui = w.resource_mut::<UiState>();
                    let accent = &mut ui.theme.accent;
                    accent.saturation = PART.nudge(accent.saturation, step);
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-accent-brightness"),
                help: |l| fl!(l, "help-accent-brightness"),
                show: |w, _| {
                    let value = w.resource::<UiState>().theme.accent.value;
                    Some(PART.number(percent(value), value))
                },
                change: |w, step| {
                    let mut ui = w.resource_mut::<UiState>();
                    let accent = &mut ui.theme.accent;
                    accent.value = PART.nudge(accent.value, step);
                },
            }
            .stepper(),
        ],
    )
}

// None, following the system's languages, comes first.
fn languages_of(languages: &Languages) -> Vec<Option<String>> {
    std::iter::once(None).chain(languages.0.iter().map(|l| Some(l.tag.clone()))).collect()
}
