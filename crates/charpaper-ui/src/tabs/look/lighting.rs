use bevy::prelude::*;
use charpaper_suite::BackgroundBlur;
use i18n_embed_fl::fl;

use super::edit_environment;
use super::resolved;
use super::shown_environment;
use crate::row::Scale;
use crate::row::Setting;
use crate::row::balance;
use crate::row::flipped;
use crate::row::number;
use crate::row::off_or_percent;
use crate::row::step_stops;
use crate::row::switch;
use crate::section::Section;
use crate::section::section;

// Degrees, wrapping around at half a turn.
const SKY_TURN_STEP: f32 = 15.0;

// A share of the sky's brightness.
const BACKGROUND: Scale = Scale { step: 0.1, min: 0.0, max: 2.0, per_unit: 100.0 };

const BACKGROUND_BLUR: Scale = Scale { step: 0.05, min: 0.0, max: 1.0, per_unit: 100.0 };

// As Blender's Background Strength, spaced so each step looks about as big as the last.
const SKY_STRENGTH_STOPS: [f32; 15] =
    [0.05, 0.1, 0.2, 0.3, 0.5, 0.7, 1.0, 1.5, 2.0, 3.0, 5.0, 8.0, 12.0, 20.0, 30.0];

pub(super) fn light() -> impl Bundle {
    section(
        |l| fl!(l, "section-lighting"),
        Section::Lighting,
        children![
            Setting {
                label: |l| fl!(l, "label-sky-strength"),
                help: |l| fl!(l, "help-sky-strength"),
                show: |w, _| {
                    let lit = shown_environment(w)
                        .is_some_and(|e| e.sky().is_some() || e.reflections().is_some());
                    let strength = resolved(w)?.sky_strength;
                    let [min, .., max] = SKY_STRENGTH_STOPS;
                    let text = format!("{strength:.2}");
                    Some(number(text, strength.max(min).ln(), min.ln(), max.ln()).when(lit))
                },
                change: |w, step| {
                    edit_environment(w, |environment, current| {
                        let strength =
                            step_stops(&SKY_STRENGTH_STOPS, current.sky_strength, step.by());
                        environment.sky_strength = Some(strength);
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-sky-rotation"),
                help: |l| fl!(l, "help-sky-rotation"),
                show: |w, _| {
                    let lit = shown_environment(w)
                        .is_some_and(|e| e.sky().is_some() || e.reflections().is_some());
                    let turn = resolved(w)?.sky_rotation_deg;
                    Some(balance(format!("{turn:.0}°"), turn, -180.0, 180.0).when(lit))
                },
                change: |w, step| {
                    edit_environment(w, |environment, current| {
                        let turned = current.sky_rotation_deg + SKY_TURN_STEP * step.by() as f32;
                        // Into (-180, 180], so 180 and -180 aren't two stops.
                        let turn = 180.0 - (180.0 - turned).rem_euclid(360.0);
                        environment.sky_rotation_deg = Some(turn);
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-sun-follows-sky"),
                help: |l| fl!(l, "help-sun-follows-sky"),
                show: |w, l| {
                    let both = shown_environment(w)
                        .is_some_and(|e| e.scene.is_some() && e.sky().is_some());
                    Some(switch(l, resolved(w)?.sun_follows_sky).when(both))
                },
                change: |w, step| {
                    edit_environment(w, |environment, current| {
                        environment.sun_follows_sky = Some(flipped(current.sun_follows_sky, step));
                    });
                },
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-background"),
                help: |l| fl!(l, "help-background"),
                show: |w, l| {
                    let sky = shown_environment(w).is_some_and(|e| e.sky().is_some());
                    let background = resolved(w)?.background;
                    let text = off_or_percent(l, background);
                    Some(BACKGROUND.number(text, background).when(sky))
                },
                change: |w, step| {
                    edit_environment(w, |environment, current| {
                        environment.background = Some(BACKGROUND.nudge(current.background, step));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-background-blur"),
                help: |l| fl!(l, "help-background-blur"),
                show: |w, l| {
                    // Blurred from the reflection map.
                    let blurrable = shown_environment(w).is_some_and(|e| e.reflections().is_some());
                    let resolved = resolved(w)?;
                    let blur = resolved.background_blur;
                    let text = off_or_percent(l, blur);
                    let shown = blurrable && resolved.background > 0.0;
                    Some(BACKGROUND_BLUR.number(text, blur).when(shown))
                },
                change: |w, step| {
                    edit_environment(w, |environment, current| {
                        let blur = BACKGROUND_BLUR.nudge(current.background_blur, step);
                        environment.background_blur = Some(BackgroundBlur(blur));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-shadows"),
                help: |l| fl!(l, "help-shadows"),
                show: |w, l| {
                    let scene = shown_environment(w).is_some_and(|e| e.scene.is_some());
                    Some(switch(l, resolved(w)?.shadows).when(scene))
                },
                change: |w, step| {
                    edit_environment(w, |environment, current| {
                        environment.shadows = Some(flipped(current.shadows, step));
                    });
                },
            }
            .switch(),
        ],
    )
}
