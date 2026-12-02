mod ambient_occlusion;
mod depth_of_field;
mod strokes;
mod taa;

use bevy::core_pipeline::schedule::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::RenderApp;

pub(crate) use ambient_occlusion::{AmbientOcclusionPlugin, SceneAmbientOcclusion};
pub(crate) use depth_of_field::{DepthOfFieldPlugin, SceneDepthOfField};
pub(crate) use strokes::{SceneStrokes, StrokesPlugin, follow_strokes};
pub(crate) use taa::{SceneTaa, TaaPlugin};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PostPass {
    BeforeFog,
    Fog,
    TemporalAntiAlias,
    DepthOfField,
}

pub(crate) fn configure_pass_order(app: &mut App) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app.configure_sets(
        Core3d,
        (
            (PostPass::BeforeFog, PostPass::Fog)
                .chain()
                .after(Core3dSystems::MainPass)
                .before(Core3dSystems::EarlyPostProcess),
            PostPass::TemporalAntiAlias
                .in_set(Core3dSystems::EarlyPostProcess)
                .after(bevy::anti_alias::taa::temporal_anti_alias),
            // Order DOF against the entire effect stack. Passes swap the view's read and
            // write textures on the CPU, so the GPU must run them in the same order.
            PostPass::DepthOfField
                .after(Core3dSystems::EarlyPostProcess)
                .before(Core3dSystems::PostProcess),
        ),
    );
}
