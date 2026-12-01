use bevy::prelude::*;
use charpaper_scene::ActiveLook;
use charpaper_scene::ActiveSuite;
use charpaper_suite::NO_LUT;
use charpaper_suite::Tonemapping;
use i18n_embed::fluent::FluentLanguageLoader;
use i18n_embed_fl::fl;

use super::edit_look;
use super::resolved;
use crate::row::FocusedWorld;
use crate::row::Scale;
use crate::row::Setting;
use crate::row::choice;
use crate::row::on_off;
use crate::row::percent;
use crate::row::signed_percent;
use crate::row::stepped;
use crate::section::Section;
use crate::section::summarized;

const EXPOSURE: Scale = Scale { step: 0.5, min: -10.0, max: 10.0, per_unit: 10.0 };

// Warmth and tint.
const SHIFT: Scale = Scale { step: 0.05, min: -1.0, max: 1.0, per_unit: 100.0 };

// 100% leaves the picture as it is, which sits in the middle of both ranges.
const SATURATION: Scale = Scale { step: 0.05, min: 0.0, max: 2.0, per_unit: 100.0 };

const CONTRAST: Scale = Scale { step: 0.05, min: 0.5, max: 1.5, per_unit: 100.0 };

const LUT_STRENGTH: Scale = Scale { step: 0.05, min: 0.0, max: 1.0, per_unit: 100.0 };

// None is no LUT.
fn luts(world: &World) -> Option<Vec<Option<String>>> {
    let suite = world.focused::<ActiveSuite>()?;
    Some(std::iter::once(None).chain(suite.luts.iter().map(|l| Some(l.name.clone()))).collect())
}

fn tonemapping_name(tonemapping: Tonemapping) -> &'static str {
    match tonemapping {
        Tonemapping::None => "None",
        Tonemapping::Reinhard => "Reinhard",
        Tonemapping::ReinhardLuminance => "Reinhard lum.",
        Tonemapping::AcesFitted => "ACES",
        Tonemapping::Agx => "AgX",
        Tonemapping::SomewhatBoringDisplayTransform => "Boring",
        Tonemapping::TonyMcMapface => "TonyMcMapface",
        Tonemapping::BlenderFilmic => "Filmic",
    }
}

pub(super) fn color() -> impl Bundle {
    summarized(
        |l| fl!(l, "section-color"),
        Section::Color,
        color_summary,
        children![
            Setting {
                label: |l| fl!(l, "label-tonemapping"),
                help: |l| fl!(l, "help-tonemapping"),
                show: |w, _| {
                    let current = resolved(w)?.tonemapping;
                    Some(choice(&Tonemapping::ALL, &current, |t| tonemapping_name(*t).into()))
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        look.post.tonemapping =
                            stepped(&Tonemapping::ALL, &current.tonemapping, step);
                    });
                },
            }
            .picker(),
            // Kept for the environment on screen while one shows, and for the suite otherwise.
            Setting {
                label: |l| fl!(l, "label-exposure"),
                help: |l| fl!(l, "help-exposure"),
                show: |w, _| {
                    let exposure = resolved(w)?.exposure;
                    Some(EXPOSURE.balance(format!("{exposure:+.1} EV"), exposure))
                },
                change: |w, step| {
                    edit_look(w, |look, current, environment| {
                        let exposure = Some(EXPOSURE.nudge(current.exposure, step));
                        match environment {
                            Some(name) => {
                                look.environments.entry(name.into()).or_default().exposure =
                                    exposure;
                            }
                            None => look.post.exposure = exposure,
                        }
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-warmth"),
                help: |l| fl!(l, "help-warmth"),
                show: |w, _| {
                    let warmth = resolved(w)?.warmth;
                    Some(SHIFT.balance(signed_percent(warmth), warmth))
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        look.post.grading.warmth = Some(SHIFT.nudge(current.warmth, step));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-tint"),
                help: |l| fl!(l, "help-tint"),
                show: |w, _| {
                    let tint = resolved(w)?.tint;
                    Some(SHIFT.balance(signed_percent(tint), tint))
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        look.post.grading.tint = Some(SHIFT.nudge(current.tint, step));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-saturation"),
                help: |l| fl!(l, "help-saturation"),
                show: |w, _| {
                    let saturation = resolved(w)?.saturation;
                    Some(SATURATION.balance(percent(saturation), saturation))
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        look.post.grading.saturation =
                            Some(SATURATION.nudge(current.saturation, step));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-contrast"),
                help: |l| fl!(l, "help-contrast"),
                show: |w, _| {
                    let contrast = resolved(w)?.contrast;
                    Some(CONTRAST.balance(percent(contrast), contrast))
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        look.post.grading.contrast = Some(CONTRAST.nudge(current.contrast, step));
                    });
                },
            }
            .stepper(),
            // The LUT rows only for a suite with LUTs.
            Setting {
                label: |l| fl!(l, "label-lut"),
                help: |l| fl!(l, "help-lut"),
                show: |w, l| {
                    let options = luts(w)?;
                    let current = w.focused::<ActiveLook>().and_then(|look| look.post.lut.name());
                    let current = current.map(str::to_string);
                    let label =
                        |lut: &Option<String>| lut.clone().unwrap_or_else(|| on_off(l, false));
                    Some(choice(&options, &current, label).when(options.len() > 1))
                },
                change: |w, step| {
                    let Some(options) = luts(w) else {
                        return;
                    };
                    w.edit(|look: &mut ActiveLook| {
                        let current = look.post.lut.name().map(str::to_string);
                        if let Some(next) = stepped(&options, &current, step) {
                            look.post.lut.name = Some(next.unwrap_or_else(|| NO_LUT.to_string()));
                        }
                    });
                },
            }
            .picker(),
            Setting {
                label: |l| fl!(l, "label-lut-strength"),
                help: |l| fl!(l, "help-lut-strength"),
                show: |w, _| {
                    let has_luts = luts(w).is_some_and(|options| options.len() > 1);
                    let picked =
                        w.focused::<ActiveLook>().is_some_and(|l| l.post.lut.name().is_some());
                    let strength = resolved(w)?.lut_strength;
                    let shown = LUT_STRENGTH.number(percent(strength), strength);
                    Some(shown.when(has_luts && picked))
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        look.post.lut.strength =
                            Some(LUT_STRENGTH.nudge(current.lut_strength, step));
                    });
                },
            }
            .stepper(),
        ],
    )
}

fn color_summary(w: &World, _: &FluentLanguageLoader) -> Option<String> {
    let look = resolved(w)?;
    let exposure =
        if look.exposure == 0.0 { String::new() } else { format!(" · {:+.1} EV", look.exposure) };
    Some(format!("{}{exposure}", tonemapping_name(look.tonemapping)))
}
