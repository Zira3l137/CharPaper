use std::collections::BTreeMap;

use bevy::camera::Exposure;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::light::EnvironmentMapLight;
use bevy::post_process::bloom::Bloom;
use bevy::post_process::bloom::BloomCompositeMode;
use bevy::post_process::bloom::BloomPrefilter;
use bevy::post_process::effect_stack;
use bevy::post_process::effect_stack::ChromaticAberration;
use bevy::prelude::*;
use bevy::render::view::ColorGrading;
use bevy::render::view::ColorGradingGlobal;
use bevy::render::view::ColorGradingSection;
use charpaper_settings::Allowed;
use charpaper_settings::Graphics;
use charpaper_suite::Grading;
use charpaper_suite::GradingSection;
use charpaper_suite::Look;
use charpaper_suite::LookEdits;
use charpaper_suite::ResolvedLook;
use charpaper_suite::Suite;
use charpaper_suite::Tonemapping as SuiteTonemapping;

use crate::SceneSet;
use crate::camera::SceneCamera;
use crate::environment::EnvironmentReady;
use crate::environment::ShownEnvironment;
use crate::environment::SpawnEnvironmentScenes;
use crate::environment::listed;
use crate::environment::shown_environment;
use crate::render::SceneImage;
use crate::render::ScreenParts;
use crate::sky::SceneSky;
use crate::stage::FocusedStage;
use crate::stage::StageOf;
use crate::suite::ActiveSuite;
use crate::suite::folder_of;

// Applies the look, the settings the viewer can change while the app runs, to the camera
// and the environment's lights. Recomputed whole on every change, so no value is kept twice.
//
// Each stage has a look of its own: the author's from suite.toml, with that stage's edits on
// top. Edits never touch suite.toml; the app saves them with the stage.
pub(crate) struct LookPlugin;

impl Plugin for LookPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<RestoreLook>()
            .add_systems(Update, (restore_look, note_edits).chain().in_set(SceneSet::Run))
            .add_systems(
                Update,
                (apply_look, apply_grain)
                    .run_if(look_needs_applying)
                    .in_set(SceneSet::Run)
                    .after(SpawnEnvironmentScenes),
            );
    }
}

// Light a little under the threshold glows a little, so the glow has no hard edge.
const BLOOM_SOFTNESS: f32 = 0.5;
// The tone contrast turns around, in linear light: what Blender's and most grading tools call
// middle gray.
const MIDDLE_GRAY: f32 = 0.18;

#[derive(Component, Deref, DerefMut, Clone, Debug, Default)]
pub struct ActiveLook(pub Look);

// Whether the look shown differs from the author's, which is when there is something to
// restore.
#[derive(Component, Default, Debug, PartialEq)]
pub struct LookEdited(pub bool);

// Takes the focused stage's look back to the suite's own.
#[derive(Message, Debug)]
pub struct RestoreLook;

// A stage's edits to each suite's look, by the suite's folder, for the suites it is not
// showing. The one shown is in ActiveLook.
#[derive(Component, Default, Debug)]
pub(crate) struct EditedLooks(pub BTreeMap<String, LookEdits>);

impl EditedLooks {
    pub fn look_for(&self, suite: &Suite) -> Look {
        let mut look = suite.look();
        if let Some(edits) = self.0.get(&folder_of(suite)) {
            edits.apply(&mut look);
        }
        look
    }

    pub fn keep(&mut self, suite: &Suite, look: &Look) {
        let edits = LookEdits::between(&suite.look(), look);
        match edits.is_empty() {
            true => self.0.remove(&folder_of(suite)),
            false => self.0.insert(folder_of(suite), edits),
        };
    }
}

fn note_edits(
    mut stages: Query<(&ActiveSuite, &ActiveLook, &mut LookEdited), Changed<ActiveLook>>,
) {
    for (suite, look, mut edited) in &mut stages {
        edited.set_if_neq(LookEdited(look.0 != suite.look()));
    }
}

fn restore_look(
    mut requests: MessageReader<RestoreLook>,
    focused: Res<FocusedStage>,
    mut stages: Query<(&ActiveSuite, &mut ActiveLook)>,
) {
    if requests.read().count() == 0 {
        return;
    }
    let Some((suite, mut look)) = focused.0.and_then(|stage| stages.get_mut(stage).ok()) else {
        return;
    };
    look.0 = suite.look();
    info!("the look of suite {:?} is the author's again", suite.name);
}

// As a Point Mapping node turns Blender's Environment Texture: it samples the sky turned by
// the angle, which shows the sky turned the other way. Bevy turns it the way given.
pub(crate) fn sky_turn(degrees: f32) -> Quat {
    Quat::from_rotation_y(-degrees.to_radians())
}

// As Blender's Glare node does it: only light past the threshold glows, and the glow is added
// on top of the image. Bevy's own default instead fades the whole image towards a blurred copy
// of itself, which at full strength is nothing but the blur.
fn bloom(resolved: &ResolvedLook) -> Bloom {
    Bloom {
        intensity: resolved.bloom,
        prefilter: BloomPrefilter {
            threshold: resolved.bloom_threshold,
            threshold_softness: BLOOM_SOFTNESS,
        },
        composite_mode: BloomCompositeMode::Additive,
        ..Bloom::NATURAL
    }
}

type LookedCameras<'w, 's> = Query<
    'w,
    's,
    (Entity, Option<&'static mut SceneSky>, Option<&'static mut EnvironmentMapLight>),
    With<SceneCamera>,
>;
type LookedLights<'w, 's> = Query<
    'w,
    's,
    AnyOf<(&'static mut DirectionalLight, &'static mut PointLight, &'static mut SpotLight)>,
>;

type LookedStages<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static ActiveLook>,
        &'static ShownEnvironment,
        Option<&'static ActiveSuite>,
        Option<&'static Graphics>,
    ),
>;

pub(crate) fn apply_look(
    mut commands: Commands,
    stages: LookedStages,
    mut cameras: LookedCameras,
    stage_of: StageOf,
    tree: LightTree,
    mut lights: LookedLights,
) {
    let defaults = Look::default();
    for (stage, look, shown, suite, graphics) in &stages {
        let look = look.map_or(&defaults, |look| &look.0);
        let resolved = ResolvedLook::new(look, shown.name.as_deref());
        let allowed = graphics.map_or(Allowed::ALL, |g| g.allowed);
        let mine: Vec<Entity> = cameras
            .iter()
            .map(|(camera, ..)| camera)
            .filter(|&c| stage_of.get(c) == Some(stage))
            .collect();
        let unshadowed = shown_environment(suite, shown)
            .map(|e| e.settings.no_shadows.as_slice())
            .unwrap_or_default();
        let lit = (unshadowed, &tree, &mut lights);
        apply_stage_look(
            &mut commands,
            (&resolved, &look.post.grading, allowed),
            shown.root,
            &mine,
            &mut cameras,
            lit,
        );
    }
}

#[derive(SystemParam)]
pub(crate) struct LightTree<'w, 's> {
    pub children: Query<'w, 's, &'static Children>,
    pub parents: Query<'w, 's, &'static ChildOf>,
    pub names: Query<'w, 's, &'static Name>,
}

fn apply_stage_look(
    commands: &mut Commands,
    (resolved, grading, allowed): (&ResolvedLook, &Grading, Allowed),
    environment_root: Option<Entity>,
    mine: &[Entity],
    cameras: &mut LookedCameras,
    (unshadowed, tree, lights): (&[String], &LightTree, &mut LookedLights),
) {
    for &camera in mine {
        let Ok((entity, sky, environment_light)) = cameras.get_mut(camera) else {
            continue;
        };
        // A higher EV100 is darker; a higher look exposure is brighter.
        let ev100 = Exposure::EV100_BLENDER - resolved.exposure;
        commands.entity(entity).insert((to_bevy(resolved.tonemapping), Exposure { ev100 }));
        if allowed.bloom && resolved.bloom > 0.0 {
            commands.entity(entity).insert(bloom(resolved));
        } else {
            commands.entity(entity).remove::<Bloom>();
        }
        if allowed.chromatic_aberration && resolved.chromatic_aberration > 0.0 {
            let intensity = resolved.chromatic_aberration;
            commands.entity(entity).insert(ChromaticAberration { intensity, ..default() });
        } else {
            commands.entity(entity).remove::<ChromaticAberration>();
        }
        if allowed.vignette && resolved.vignette > 0.0 {
            let [r, g, b] = resolved.vignette_color;
            commands.entity(entity).insert(effect_stack::Vignette {
                intensity: resolved.vignette,
                radius: resolved.vignette_size,
                smoothness: resolved.vignette_falloff,
                roundness: resolved.vignette_roundness,
                color: Color::srgb(r, g, b),
                ..default()
            });
        } else {
            commands.entity(entity).remove::<effect_stack::Vignette>();
        }
        commands.entity(entity).insert(color_grading(grading, resolved));
        let rotation = sky_turn(resolved.sky_rotation_deg);
        // At Blender's exposure, a panorama texel of 1 shows as 1, as Blender shows it.
        let luminance = resolved.sky_strength / Exposure::BLENDER.exposure();
        if let Some(mut sky) = sky {
            sky.brightness = luminance * resolved.background;
            sky.rotation = rotation;
            sky.blur = resolved.background_blur;
        }
        if let Some(mut environment_light) = environment_light {
            environment_light.intensity = luminance;
            environment_light.rotation = rotation;
        }
    }

    // glTF can't say whether a light casts shadows. The look decides for all of them, and
    // suite.toml can leave some out, as Blender's per-light Shadow does.
    let Some(root) = environment_root else {
        return;
    };
    for entity in tree.children.iter_descendants(root) {
        let Ok((directional, point, spot)) = lights.get_mut(entity) else {
            continue;
        };
        let shadows = resolved.shadows && !listed(unshadowed, entity, &tree.names, &tree.parents);
        if let Some(mut light) = directional {
            light.shadow_maps_enabled = shadows;
            light.contact_shadows_enabled = shadows;
        }
        if let Some(mut light) = point {
            light.shadow_maps_enabled = shadows;
            light.contact_shadows_enabled = shadows;
        }
        if let Some(mut light) = spot {
            light.shadow_maps_enabled = shadows;
            light.contact_shadows_enabled = shadows;
        }
    }
}

// Always present, and neutral when the look has no grading.
//
// The look's contrast isn't Bevy's. Bevy's turns colors around 0.5 in linear light, before the
// view transform, where almost everything lies far below 0.5: a few percent more crushes the
// shadows to black, a few less lifts them into a gray haze. The look's scales each tone's
// distance from middle gray in stops instead, out = g · (in / g)^c, which leaves black and
// middle gray in place. Bevy's grading ends in (in · gain + lift)^(1 / gamma), and that curve
// on top of it folds into the same three numbers: gain and lift times g^((1 − c) · gamma / c),
// and gamma over c.
fn color_grading(grading: &Grading, resolved: &ResolvedLook) -> ColorGrading {
    let [temperature, tint] = grading.white_balance();
    let [start, end] = grading.midtones_range();
    let contrast = resolved.contrast.max(0.01);
    let section = |section: &GradingSection| {
        let scale = MIDDLE_GRAY.powf((1.0 - contrast) * section.gamma() / contrast);
        ColorGradingSection {
            saturation: section.saturation(),
            contrast: section.contrast(),
            gamma: section.gamma() / contrast,
            gain: section.gain() * scale,
            lift: section.lift() * scale,
        }
    };
    ColorGrading {
        global: ColorGradingGlobal {
            temperature,
            tint,
            hue: grading.hue_deg().to_radians(),
            post_saturation: resolved.saturation,
            midtones_range: start..end,
            ..default()
        },
        shadows: section(&grading.shadows),
        midtones: section(&grading.midtones),
        highlights: section(&grading.highlights),
    }
}

pub(crate) fn apply_grain(
    screens: Query<&ScreenParts>,
    stage_of: StageOf,
    stages: Query<(Option<&ActiveLook>, Option<&Graphics>)>,
    mut materials: ResMut<Assets<SceneImage>>,
) {
    for parts in &screens {
        let (look, graphics) =
            stage_of.get(parts.camera).and_then(|stage| stages.get(stage).ok()).unwrap_or_default();
        let grain = look.map(|l| l.post.grain.clone()).unwrap_or_default();
        let allowed = graphics.is_none_or(|g| g.allowed.grain);
        let intensity = if allowed { grain.intensity() } else { 0.0 };
        let colored = if grain.colored() { 1.0 } else { 0.0 };
        let wanted = Vec4::new(intensity, grain.size(), colored, 0.0);
        // Only on a real change: every change rebuilds the material on the GPU.
        if materials.get(&parts.material).is_some_and(|m| m.settings.grain != wanted)
            && let Some(mut material) = materials.get_mut(&parts.material)
        {
            material.settings.grain = wanted;
        }
    }
}

// A new camera, for a screen added while the app runs, needs the whole look too. A preset can
// keep some of the look's effects from showing.
pub(crate) fn look_needs_applying(
    stages: Query<(), Or<(Changed<ActiveLook>, Changed<ShownEnvironment>, Changed<Graphics>)>>,
    ready: Query<(), Added<EnvironmentReady>>,
    new_cameras: Query<(), Added<SceneCamera>>,
) -> bool {
    !stages.is_empty() || !ready.is_empty() || !new_cameras.is_empty()
}

fn to_bevy(from: SuiteTonemapping) -> Tonemapping {
    match from {
        SuiteTonemapping::None => Tonemapping::None,
        SuiteTonemapping::Reinhard => Tonemapping::Reinhard,
        SuiteTonemapping::ReinhardLuminance => Tonemapping::ReinhardLuminance,
        SuiteTonemapping::AcesFitted => Tonemapping::AcesFitted,
        SuiteTonemapping::Agx => Tonemapping::AgX,
        SuiteTonemapping::SomewhatBoringDisplayTransform => {
            Tonemapping::SomewhatBoringDisplayTransform
        }
        SuiteTonemapping::TonyMcMapface => Tonemapping::TonyMcMapface,
        SuiteTonemapping::BlenderFilmic => Tonemapping::BlenderFilmic,
    }
}
