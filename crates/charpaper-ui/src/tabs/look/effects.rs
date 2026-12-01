use bevy::prelude::*;
use charpaper_settings::Allowed;
use charpaper_settings::AmbientOcclusionSoftness;
use charpaper_settings::DepthOfFieldShape;
use charpaper_settings::Graphics;
use charpaper_settings::StrokeStrength;
use charpaper_settings::StrokeWidth;
use i18n_embed::fluent::FluentLanguageLoader;
use i18n_embed_fl::fl;

use super::super::performance::tune;
use super::blurs;
use super::edit_look;
use super::foggy;
use super::has_lens;
use super::resolved;
use crate::row::FocusedWorld;
use crate::row::Scale;
use crate::row::Setting;
use crate::row::Shown;
use crate::row::Step;
use crate::row::choice;
use crate::row::flip;
use crate::row::number;
use crate::row::off_or_percent;
use crate::row::on_off;
use crate::row::percent;
use crate::row::pick;
use crate::row::step_stops;
use crate::row::switch;
use crate::section::Section;
use crate::section::summarized;

const BLOOM: Scale = Scale { step: 0.05, min: 0.0, max: 1.0, per_unit: 100.0 };

// Brightness before tonemapping, 1.0 being white.
const BLOOM_THRESHOLD: Scale = Scale { step: 0.1, min: 0.0, max: 5.0, per_unit: 10.0 };

const ABERRATION: Scale = Scale { step: 0.0025, min: 0.0, max: 0.05, per_unit: 10_000.0 };

const VIGNETTE: Scale = Scale { step: 0.05, min: 0.0, max: 1.0, per_unit: 100.0 };

const VIGNETTE_SIZE: Scale = Scale { step: 0.1, min: 0.3, max: 2.0, per_unit: 10.0 };

const GRAIN: Scale = Scale { step: 0.01, min: 0.0, max: 0.2, per_unit: 100.0 };

const GRAIN_SIZE: Scale = Scale { step: 0.25, min: 1.0, max: 4.0, per_unit: 100.0 };

// Depth of field strength, a stop of aperture apart: each doubles or halves the blur's area.
const BLUR_STRENGTH_STOPS: [f32; 9] = [0.25, 0.35, 0.5, 0.7, 1.0, 1.4, 2.0, 2.8, 4.0];

const FOG_DENSITY_STOPS: [f32; 9] = BLUR_STRENGTH_STOPS;

// Diameters in pixels. Beyond 128 the near blur would need more tiles around each pixel.
const MAX_BLUR_STOPS: [f32; 7] = [16.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0];

const HIGHLIGHTS: Scale = Scale { step: 0.25, min: 0.0, max: 3.0, per_unit: 100.0 };

// How much of a look's effect shows: none while the preset keeps it from showing.
fn showing(world: &World, amount: f32, allowed: fn(&Allowed) -> bool) -> f32 {
    let shows = world.focused::<Graphics>().is_none_or(|g| allowed(&g.allowed));
    if shows { amount } else { 0.0 }
}

// While the preset keeps a look's effect from showing, its row shows Off and turning it up
// lets it show, at the look's own amount, rather than changing that amount. True when it took
// the step.
fn gated(world: &mut World, allowed: fn(&mut Allowed) -> &mut bool, step: &Step) -> bool {
    let Some(mut now) = world.focused::<Graphics>().map(|g| g.allowed) else {
        return false;
    };
    if *allowed(&mut now) {
        return false;
    }
    if step.by() > 0 {
        tune(world, |graphics, _| *allowed(&mut graphics.allowed) = true);
    }
    true
}

fn strength(l: &FluentLanguageLoader, value: f32, scale: Scale) -> Shown {
    let text = off_or_percent(l, value / scale.max);
    scale.number(text, value)
}

pub(super) fn bloom() -> impl Bundle {
    summarized(
        |l| fl!(l, "section-bloom"),
        Section::Bloom,
        bloom_summary,
        children![
            Setting {
                label: |l| fl!(l, "label-bloom"),
                help: |l| fl!(l, "help-bloom"),
                show: |w, l| Some(strength(l, showing(w, resolved(w)?.bloom, |a| a.bloom), BLOOM)),
                change: |w, step| {
                    if gated(w, |a| &mut a.bloom, step) {
                        return;
                    }
                    edit_look(w, |look, current, _| {
                        look.post.bloom = Some(BLOOM.nudge(current.bloom, step));
                    });
                },
            }
            .stepper(),
            // Does nothing with bloom off.
            Setting {
                label: |l| fl!(l, "label-bloom-threshold"),
                help: |l| fl!(l, "help-bloom-threshold"),
                show: |w, _| {
                    let current = resolved(w)?;
                    let threshold = current.bloom_threshold;
                    let shown = BLOOM_THRESHOLD.number(format!("{threshold:.1}"), threshold);
                    Some(shown.when(showing(w, current.bloom, |a| a.bloom) > 0.0))
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        let threshold = BLOOM_THRESHOLD.nudge(current.bloom_threshold, step);
                        look.post.bloom_threshold = Some(threshold);
                    });
                },
            }
            .stepper(),
        ],
    )
}

pub(super) fn depth_of_field() -> impl Bundle {
    summarized(
        |l| fl!(l, "section-depth-of-field"),
        Section::DepthOfField,
        depth_of_field_summary,
        children![
            Setting {
                label: |l| fl!(l, "label-depth-of-field"),
                help: |l| fl!(l, "help-depth-of-field"),
                show: |w, l| {
                    let dof = w.focused::<Graphics>()?.depth_of_field;
                    Some(switch(l, dof.enabled).when(has_lens(w)))
                },
                change: |w, step| {
                    tune(w, |g, _| flip(&mut g.depth_of_field.enabled, step));
                },
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-blur-shape"),
                help: |l| fl!(l, "help-blur-shape"),
                show: |w, l| {
                    let dof = w.focused::<Graphics>()?.depth_of_field;
                    let label = |shape: &DepthOfFieldShape| match shape {
                        DepthOfFieldShape::Blur => fl!(l, "value-blur"),
                        DepthOfFieldShape::Bokeh => fl!(l, "value-bokeh"),
                    };
                    Some(choice(&DepthOfFieldShape::ALL, &dof.shape, label).when(blurs(w)))
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| {
                        pick(&DepthOfFieldShape::ALL, &mut g.depth_of_field.shape, step);
                    });
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-blur-strength"),
                help: |l| fl!(l, "help-blur-strength"),
                show: |w, _| {
                    let dof = w.focused::<Graphics>()?.depth_of_field;
                    let [min, .., max] = BLUR_STRENGTH_STOPS;
                    let shown =
                        number(percent(dof.strength), dof.strength.ln(), min.ln(), max.ln());
                    Some(shown.when(blurs(w)))
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| {
                        let dof = &mut g.depth_of_field;
                        dof.strength = step_stops(&BLUR_STRENGTH_STOPS, dof.strength, step.by());
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-blur-foreground"),
                help: |l| fl!(l, "help-blur-foreground"),
                show: |w, l| {
                    let dof = w.focused::<Graphics>()?.depth_of_field;
                    Some(switch(l, dof.foreground).when(blurs(w)))
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| flip(&mut g.depth_of_field.foreground, step));
                },
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-max-blur"),
                help: |l| fl!(l, "help-max-blur"),
                show: |w, _| {
                    let dof = w.focused::<Graphics>()?.depth_of_field;
                    let [min, .., max] = MAX_BLUR_STOPS;
                    let text = format!("{:.0} px", dof.max_blur);
                    Some(number(text, dof.max_blur.ln(), min.ln(), max.ln()).when(blurs(w)))
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| {
                        let dof = &mut g.depth_of_field;
                        dof.max_blur = step_stops(&MAX_BLUR_STOPS, dof.max_blur, step.by());
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-bokeh-highlights"),
                help: |l| fl!(l, "help-bokeh-highlights"),
                show: |w, l| {
                    let dof = w.focused::<Graphics>()?.depth_of_field;
                    let text = if dof.highlights <= 0.0 {
                        on_off(l, false)
                    } else {
                        percent(dof.highlights)
                    };
                    let bokeh = blurs(w) && dof.shape == DepthOfFieldShape::Bokeh;
                    Some(HIGHLIGHTS.number(text, dof.highlights).when(bokeh))
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| {
                        let dof = &mut g.depth_of_field;
                        dof.highlights = HIGHLIGHTS.nudge(dof.highlights, step);
                    });
                },
            }
            .stepper(),
        ],
    )
}

pub(super) fn fog() -> impl Bundle {
    summarized(
        |l| fl!(l, "section-fog"),
        Section::Fog,
        fog_summary,
        children![
            Setting {
                label: |l| fl!(l, "label-fog"),
                help: |l| fl!(l, "help-fog"),
                show: |w, l| Some(switch(l, w.focused::<Graphics>()?.fog).when(foggy(w))),
                change: |w, step| tune(w, |g, _| flip(&mut g.fog, step)),
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-fog-density"),
                help: |l| fl!(l, "help-fog-density"),
                show: |w, _| {
                    let graphics = w.focused::<Graphics>()?;
                    let density = graphics.fog_density;
                    let [min, .., max] = FOG_DENSITY_STOPS;
                    let shown = number(percent(density), density.ln(), min.ln(), max.ln());
                    Some(shown.when(graphics.fog && foggy(w)))
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| {
                        g.fog_density = step_stops(&FOG_DENSITY_STOPS, g.fog_density, step.by());
                    });
                },
            }
            .stepper(),
        ],
    )
}

pub(super) fn ambient_occlusion() -> impl Bundle {
    summarized(
        |l| fl!(l, "section-ambient-occlusion"),
        Section::AmbientOcclusion,
        ambient_occlusion_summary,
        children![
            Setting {
                label: |l| fl!(l, "label-ambient-occlusion"),
                help: |l| fl!(l, "help-ambient-occlusion"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    Some(switch(l, graphics.ambient_occlusion))
                },
                change: |w, step| tune(w, |g, _| flip(&mut g.ambient_occlusion, step)),
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-ambient-occlusion-softness"),
                help: |l| fl!(l, "help-ambient-occlusion-softness"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    let current = graphics.ambient_occlusion_softness;
                    let shown = graphics.ambient_occlusion;
                    let label = |softness: &AmbientOcclusionSoftness| match softness {
                        AmbientOcclusionSoftness::Sharp => fl!(l, "value-distance-short"),
                        AmbientOcclusionSoftness::Medium => fl!(l, "value-distance-medium"),
                        AmbientOcclusionSoftness::Soft => fl!(l, "value-distance-long"),
                    };
                    Some(choice(&AmbientOcclusionSoftness::ALL, &current, label).when(shown))
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| {
                        let softness = &mut g.ambient_occlusion_softness;
                        pick(&AmbientOcclusionSoftness::ALL, softness, step);
                    });
                },
            }
            .segments(),
        ],
    )
}

pub(super) fn strokes() -> impl Bundle {
    summarized(
        |l| fl!(l, "section-strokes"),
        Section::Strokes,
        strokes_summary,
        children![
            Setting {
                label: |l| fl!(l, "label-strokes"),
                help: |l| fl!(l, "help-strokes"),
                show: |w, l| Some(switch(l, w.focused::<Graphics>()?.draws_strokes())),
                // Turning them on while the preset keeps them off lets them show.
                change: |w, step| {
                    let Some(mut on) = w.focused::<Graphics>().map(Graphics::draws_strokes) else {
                        return;
                    };
                    flip(&mut on, step);
                    tune(w, |g, _| {
                        g.strokes = on;
                        g.allowed.strokes |= on;
                    });
                },
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-stroke-width"),
                help: |l| fl!(l, "help-stroke-width"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    let label = |width: &StrokeWidth| match width {
                        StrokeWidth::Thin => fl!(l, "value-width-thin"),
                        StrokeWidth::Medium => fl!(l, "value-width-medium"),
                        StrokeWidth::Thick => fl!(l, "value-width-thick"),
                    };
                    let current = graphics.stroke_width;
                    Some(choice(&StrokeWidth::ALL, &current, label).when(graphics.draws_strokes()))
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| pick(&StrokeWidth::ALL, &mut g.stroke_width, step));
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-stroke-strength"),
                help: |l| fl!(l, "help-stroke-strength"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    let label = |strength: &StrokeStrength| match strength {
                        StrokeStrength::Light => fl!(l, "value-strength-light"),
                        StrokeStrength::Medium => fl!(l, "value-strength-medium"),
                        StrokeStrength::Strong => fl!(l, "value-strength-strong"),
                    };
                    let current = graphics.stroke_strength;
                    Some(
                        choice(&StrokeStrength::ALL, &current, label)
                            .when(graphics.draws_strokes()),
                    )
                },
                change: |w, step| {
                    w.edit(|g: &mut Graphics| {
                        pick(&StrokeStrength::ALL, &mut g.stroke_strength, step);
                    });
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-stroke-creases"),
                help: |l| fl!(l, "help-stroke-creases"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    Some(switch(l, graphics.stroke_creases).when(graphics.draws_strokes()))
                },
                change: |w, step| w.edit(|g: &mut Graphics| flip(&mut g.stroke_creases, step)),
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-stroke-hand-drawn"),
                help: |l| fl!(l, "help-stroke-hand-drawn"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    Some(switch(l, graphics.stroke_hand_drawn).when(graphics.draws_strokes()))
                },
                change: |w, step| w.edit(|g: &mut Graphics| flip(&mut g.stroke_hand_drawn, step)),
            }
            .switch(),
        ],
    )
}

pub(super) fn film() -> impl Bundle {
    summarized(
        |l| fl!(l, "section-film"),
        Section::Film,
        film_summary,
        children![
            Setting {
                label: |l| fl!(l, "label-vignette"),
                help: |l| fl!(l, "help-vignette"),
                show: |w, l| {
                    Some(strength(l, showing(w, resolved(w)?.vignette, |a| a.vignette), VIGNETTE))
                },
                change: |w, step| {
                    if gated(w, |a| &mut a.vignette, step) {
                        return;
                    }
                    edit_look(w, |look, current, _| {
                        look.post.vignette.intensity = Some(VIGNETTE.nudge(current.vignette, step));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-vignette-size"),
                help: |l| fl!(l, "help-vignette-size"),
                show: |w, _| {
                    let resolved = resolved(w)?;
                    let size = resolved.vignette_size;
                    Some(
                        VIGNETTE_SIZE
                            .number(format!("{size:.1}"), size)
                            .when(showing(w, resolved.vignette, |a| a.vignette) > 0.0),
                    )
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        look.post.vignette.size =
                            Some(VIGNETTE_SIZE.nudge(current.vignette_size, step));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-grain"),
                help: |l| fl!(l, "help-grain"),
                show: |w, l| Some(strength(l, showing(w, resolved(w)?.grain, |a| a.grain), GRAIN)),
                change: |w, step| {
                    if gated(w, |a| &mut a.grain, step) {
                        return;
                    }
                    edit_look(w, |look, current, _| {
                        look.post.grain.intensity = Some(GRAIN.nudge(current.grain, step));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-grain-size"),
                help: |l| fl!(l, "help-grain-size"),
                show: |w, _| {
                    let resolved = resolved(w)?;
                    let size = resolved.grain_size;
                    Some(
                        GRAIN_SIZE
                            .number(format!("{size:.2} px"), size)
                            .when(showing(w, resolved.grain, |a| a.grain) > 0.0),
                    )
                },
                change: |w, step| {
                    edit_look(w, |look, current, _| {
                        look.post.grain.size = Some(GRAIN_SIZE.nudge(current.grain_size, step));
                    });
                },
            }
            .stepper(),
            Setting {
                label: |l| fl!(l, "label-chromatic-aberration"),
                help: |l| fl!(l, "help-chromatic-aberration"),
                show: |w, l| {
                    let amount = resolved(w)?.chromatic_aberration;
                    Some(strength(l, showing(w, amount, |a| a.chromatic_aberration), ABERRATION))
                },
                change: |w, step| {
                    if gated(w, |a| &mut a.chromatic_aberration, step) {
                        return;
                    }
                    edit_look(w, |look, current, _| {
                        let aberration = ABERRATION.nudge(current.chromatic_aberration, step);
                        look.post.chromatic_aberration = Some(aberration);
                    });
                },
            }
            .stepper(),
        ],
    )
}

fn bloom_summary(w: &World, l: &FluentLanguageLoader) -> Option<String> {
    let bloom = showing(w, resolved(w)?.bloom, |a| a.bloom);
    Some(off_or_percent(l, bloom.max(0.0) / BLOOM.max))
}

fn depth_of_field_summary(w: &World, l: &FluentLanguageLoader) -> Option<String> {
    let on = has_lens(w) && w.focused::<Graphics>()?.depth_of_field.enabled;
    Some(on_off(l, on))
}

fn fog_summary(w: &World, l: &FluentLanguageLoader) -> Option<String> {
    let graphics = w.focused::<Graphics>()?;
    let on = graphics.fog && foggy(w);
    Some(if on { percent(graphics.fog_density) } else { on_off(l, false) })
}

fn ambient_occlusion_summary(w: &World, l: &FluentLanguageLoader) -> Option<String> {
    let graphics = w.focused::<Graphics>()?;
    Some(on_off(l, graphics.ambient_occlusion))
}

fn strokes_summary(w: &World, l: &FluentLanguageLoader) -> Option<String> {
    Some(on_off(l, w.focused::<Graphics>()?.draws_strokes()))
}

// The film effects that show, by name.
fn film_summary(w: &World, l: &FluentLanguageLoader) -> Option<String> {
    let look = resolved(w)?;
    let shown = [
        (showing(w, look.vignette, |a| a.vignette), fl!(l, "label-vignette")),
        (showing(w, look.grain, |a| a.grain), fl!(l, "label-grain")),
        (
            showing(w, look.chromatic_aberration, |a| a.chromatic_aberration),
            fl!(l, "label-chromatic-aberration"),
        ),
    ];
    let names: Vec<String> =
        shown.into_iter().filter(|(amount, _)| *amount > 0.0).map(|(_, name)| name).collect();
    Some(if names.is_empty() { on_off(l, false) } else { names.join(", ") })
}
