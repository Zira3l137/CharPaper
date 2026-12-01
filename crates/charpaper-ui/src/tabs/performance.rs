use bevy::prelude::*;
use charpaper_scene::MsaaSupport;
use charpaper_settings::AmbientOcclusionQuality;
use charpaper_settings::AntiAliasing;
use charpaper_settings::DepthOfFieldQuality;
use charpaper_settings::FogQuality;
use charpaper_settings::FogResolution;
use charpaper_settings::FpsLimit;
use charpaper_settings::Graphics;
use charpaper_settings::Mirrors;
use charpaper_settings::RENDER_SCALES;
use charpaper_settings::RenderSettings;
use charpaper_settings::ShadowQuality;
use charpaper_settings::ShadowUpdates;
use charpaper_settings::Tuning;
use charpaper_settings::UiState;
use i18n_embed_fl::fl;

use super::look::blurs;
use super::look::foggy;
use super::look::shown_environment;
use crate::row::FocusedWorld;
use crate::row::Setting;
use crate::row::choice;
use crate::row::flip;
use crate::row::on_off;
use crate::row::pick;
use crate::row::switch;
use crate::section::Section;
use crate::section::section;

// How finely the focused stage is drawn and how often, which the app saves with the stage in
// its Graphics, and when it stops. A preset sets all that trades looks for speed at once;
// changing any of it by hand makes the mix the viewer's own, Custom. Shadow quality, the frame
// rate and when to pause are shared by every stage.
pub(crate) fn page() -> impl Bundle {
    children![super::presets::section(), frame_rate(), pause(), advanced()]
}

fn msaa_support(world: &World) -> MsaaSupport {
    world.get_resource::<MsaaSupport>().copied().unwrap_or_default()
}

// 8x only where the GPU can take it.
fn anti_aliasings(support: MsaaSupport) -> Vec<AntiAliasing> {
    AntiAliasing::ALL.into_iter().filter(|&aa| support.allows(aa) == aa).collect()
}

fn mirrored(world: &World) -> bool {
    shown_environment(world).is_some_and(|e| !e.settings.mirrors.is_empty())
}

// An intensity reads as a share of the strongest the row allows, Off at none.
// The focused stage's graphics, with the settings every stage shares, which presets set too.
pub(super) fn edit_graphics(
    world: &mut World,
    edit: impl FnOnce(&mut Graphics, &mut RenderSettings),
) {
    let mut render = world.resource::<RenderSettings>().clone();
    world.edit(|graphics: &mut Graphics| edit(graphics, &mut render));
    if *world.resource::<RenderSettings>() != render {
        *world.resource_mut::<RenderSettings>() = render;
    }
}

// Changes by hand something a preset sets. When anything did change, what is there now is the
// viewer's own mix.
pub(super) fn tune(world: &mut World, change: impl FnOnce(&mut Graphics, &mut RenderSettings)) {
    edit_graphics(world, |graphics, render| {
        let before = Tuning::of(graphics, render);
        change(graphics, render);
        if Tuning::of(graphics, render) != before {
            graphics.tuned_by_hand();
        }
    });
}

fn frame_rate() -> impl Bundle {
    section(
        |l| fl!(l, "section-frame-rate"),
        Section::FrameRate,
        children![
            Setting {
                label: |l| fl!(l, "label-fps-limit"),
                help: |l| fl!(l, "help-fps-limit"),
                show: |w, l| {
                    let current = w.resource::<RenderSettings>().fps_limit;
                    Some(choice(&FpsLimit::ALL, &current, |limit| match limit.per_second() {
                        Some(fps) => format!("{fps:.0}"),
                        None => fl!(l, "value-max"),
                    }))
                },
                change: |w, step| {
                    let mut settings = w.resource_mut::<RenderSettings>();
                    pick(&FpsLimit::ALL, &mut settings.fps_limit, step);
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-render-scale"),
                help: |l| fl!(l, "help-render-scale"),
                show: |w, _| {
                    let scale = w.focused::<Graphics>()?.scale_percent();
                    Some(choice(&RENDER_SCALES, &scale, |scale| format!("{scale}%")))
                },
                change: |w, step| {
                    tune(w, |graphics, _| {
                        let mut scale = graphics.scale_percent();
                        pick(&RENDER_SCALES, &mut scale, step);
                        graphics.render_scale = scale;
                    });
                },
            }
            .segments(),
        ],
    )
}

fn pause() -> impl Bundle {
    section(
        |l| fl!(l, "section-pause"),
        Section::Pause,
        children![
            Setting {
                label: |l| fl!(l, "label-pause-fullscreen"),
                help: |l| fl!(l, "help-pause-fullscreen"),
                show: |w, l| Some(switch(l, w.resource::<RenderSettings>().pause_when_fullscreen)),
                change: |w, step| {
                    flip(&mut w.resource_mut::<RenderSettings>().pause_when_fullscreen, step);
                },
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-pause-covered"),
                help: |l| fl!(l, "help-pause-covered"),
                show: |w, l| Some(switch(l, w.resource::<RenderSettings>().pause_when_covered)),
                change: |w, step| {
                    flip(&mut w.resource_mut::<RenderSettings>().pause_when_covered, step);
                },
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-pause-battery"),
                help: |l| fl!(l, "help-pause-battery"),
                show: |w, l| Some(switch(l, w.resource::<RenderSettings>().pause_on_battery)),
                change: |w, step| {
                    flip(&mut w.resource_mut::<RenderSettings>().pause_on_battery, step);
                },
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-pause-energy-saver"),
                help: |l| fl!(l, "help-pause-energy-saver"),
                show: |w, l| Some(switch(l, w.resource::<RenderSettings>().pause_on_energy_saver)),
                change: |w, step| {
                    flip(&mut w.resource_mut::<RenderSettings>().pause_on_energy_saver, step);
                },
            }
            .switch(),
        ],
    )
}

// What presets set beyond the frame rate and render scale, for fine-tuning by hand, and the
// overlay that shows what each of them costs.
fn advanced() -> impl Bundle {
    section(
        |l| fl!(l, "section-advanced"),
        Section::Advanced,
        children![
            Setting {
                label: |l| fl!(l, "label-anti-aliasing"),
                help: |l| fl!(l, "help-anti-aliasing"),
                show: |w, l| {
                    let support = msaa_support(w);
                    let current = support.allows(w.focused::<Graphics>()?.anti_aliasing);
                    Some(choice(&anti_aliasings(support), &current, |aa| match aa {
                        AntiAliasing::Off => on_off(l, false),
                        AntiAliasing::Msaa4 => "MSAA 4x".into(),
                        AntiAliasing::Msaa8 => "MSAA 8x".into(),
                        AntiAliasing::Taa => "TAA".into(),
                    }))
                },
                change: |w, step| {
                    let support = msaa_support(w);
                    tune(w, |g, _| {
                        let mut current = support.allows(g.anti_aliasing);
                        pick(&anti_aliasings(support), &mut current, step);
                        g.anti_aliasing = current;
                    });
                },
            }
            .picker(),
            Setting {
                label: |l| fl!(l, "label-shadow-quality"),
                help: |l| fl!(l, "help-shadow-quality"),
                show: |w, l| {
                    let current = w.resource::<RenderSettings>().shadow_quality;
                    Some(choice(&ShadowQuality::ALL, &current, |quality| match quality {
                        ShadowQuality::Low => fl!(l, "value-low"),
                        ShadowQuality::Medium => fl!(l, "value-medium"),
                        ShadowQuality::High => fl!(l, "value-high"),
                    }))
                },
                change: |w, step| {
                    tune(w, |_, render| {
                        pick(&ShadowQuality::ALL, &mut render.shadow_quality, step)
                    });
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-shadow-updates"),
                help: |l| fl!(l, "help-shadow-updates"),
                show: |w, l| {
                    let current = w.resource::<RenderSettings>().shadow_updates;
                    Some(choice(&ShadowUpdates::ALL, &current, |updates| match updates {
                        ShadowUpdates::EveryFrame => fl!(l, "value-every-frame"),
                        ShadowUpdates::EveryOtherFrame => fl!(l, "value-every-other-frame"),
                    }))
                },
                change: |w, step| {
                    tune(w, |_, render| {
                        pick(&ShadowUpdates::ALL, &mut render.shadow_updates, step)
                    });
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-ambient-occlusion-quality"),
                help: |l| fl!(l, "help-ambient-occlusion-quality"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    let current = graphics.ambient_occlusion_quality;
                    let shown = graphics.ambient_occlusion;
                    let label = |quality: &AmbientOcclusionQuality| match quality {
                        AmbientOcclusionQuality::Low => fl!(l, "value-low"),
                        AmbientOcclusionQuality::Medium => fl!(l, "value-medium"),
                        AmbientOcclusionQuality::High => fl!(l, "value-high"),
                        AmbientOcclusionQuality::Ultra => fl!(l, "value-ultra"),
                    };
                    Some(choice(&AmbientOcclusionQuality::ALL, &current, label).when(shown))
                },
                change: |w, step| {
                    tune(w, |g, _| {
                        pick(&AmbientOcclusionQuality::ALL, &mut g.ambient_occlusion_quality, step);
                    });
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-fog-quality"),
                help: |l| fl!(l, "help-fog-quality"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    let label = |quality: &FogQuality| match quality {
                        FogQuality::VeryLow => fl!(l, "value-very-low"),
                        FogQuality::Low => fl!(l, "value-low"),
                        FogQuality::Medium => fl!(l, "value-medium"),
                        FogQuality::High => fl!(l, "value-high"),
                        FogQuality::Ultra => fl!(l, "value-ultra"),
                    };
                    let shown = graphics.fog && foggy(w);
                    Some(choice(&FogQuality::ALL, &graphics.fog_quality, label).when(shown))
                },
                change: |w, step| {
                    tune(w, |g, _| pick(&FogQuality::ALL, &mut g.fog_quality, step));
                },
            }
            .picker(),
            Setting {
                label: |l| fl!(l, "label-fog-dithering"),
                help: |l| fl!(l, "help-fog-dithering"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    Some(switch(l, graphics.fog_dithering).when(graphics.fog && foggy(w)))
                },
                change: |w, step| tune(w, |g, _| flip(&mut g.fog_dithering, step)),
            }
            .switch(),
            Setting {
                label: |l| fl!(l, "label-fog-resolution"),
                help: |l| fl!(l, "help-fog-resolution"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    let label = |resolution: &FogResolution| match resolution {
                        FogResolution::Full => fl!(l, "value-full"),
                        FogResolution::Half => fl!(l, "value-half"),
                        FogResolution::Quarter => fl!(l, "value-quarter"),
                    };
                    let current = graphics.fog_resolution;
                    let shown = graphics.fog && foggy(w);
                    Some(choice(&FogResolution::ALL, &current, label).when(shown))
                },
                change: |w, step| {
                    tune(w, |g, _| pick(&FogResolution::ALL, &mut g.fog_resolution, step));
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-mirrors"),
                help: |l| fl!(l, "help-mirrors"),
                show: |w, l| {
                    let graphics = w.focused::<Graphics>()?;
                    let label = |mirrors: &Mirrors| match mirrors {
                        Mirrors::Off => fl!(l, "value-off"),
                        Mirrors::Half => fl!(l, "value-half"),
                        Mirrors::Full => fl!(l, "value-full"),
                    };
                    Some(choice(&Mirrors::ALL, &graphics.mirrors(), label).when(mirrored(w)))
                },
                change: |w, step| {
                    tune(w, |g, _| {
                        let mut mirrors = g.mirrors();
                        pick(&Mirrors::ALL, &mut mirrors, step);
                        g.mirrors = Some(mirrors);
                    });
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-blur-quality"),
                help: |l| fl!(l, "help-blur-quality"),
                show: |w, l| {
                    let dof = w.focused::<Graphics>()?.depth_of_field;
                    let label = |quality: &DepthOfFieldQuality| match quality {
                        DepthOfFieldQuality::Low => fl!(l, "value-low"),
                        DepthOfFieldQuality::Medium => fl!(l, "value-medium"),
                        DepthOfFieldQuality::High => fl!(l, "value-high"),
                        DepthOfFieldQuality::Ultra => fl!(l, "value-ultra"),
                    };
                    Some(choice(&DepthOfFieldQuality::ALL, &dof.quality, label).when(blurs(w)))
                },
                change: |w, step| {
                    tune(w, |g, _| {
                        pick(&DepthOfFieldQuality::ALL, &mut g.depth_of_field.quality, step);
                    });
                },
            }
            .segments(),
            Setting {
                label: |l| fl!(l, "label-monitor"),
                help: |l| fl!(l, "help-monitor"),
                show: |w, l| Some(switch(l, w.resource::<UiState>().performance_monitor)),
                change: |w, step| flip(&mut w.resource_mut::<UiState>().performance_monitor, step),
            }
            .switch(),
        ],
    )
}

// What a folded section says of itself.
