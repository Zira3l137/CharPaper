// Ambient occlusion drawn by CharPaper rather than Bevy: Bevy's, which can't run with MSAA,
// read the MSAA prepass's first sample of each pixel instead, and laid over the finished
// picture rather than mixed into the sky's light. So it darkens creases and contact under any
// light, the lamps' and the sun's too, and looks the same with every anti-aliasing. Its radius
// is the softness setting, where Bevy's is fixed at 0.73 m. pass.rs has the passes.

mod pass;

use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::core_pipeline::prepass::NormalPrepass;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::extract_component::ExtractComponentPlugin;

pub(crate) struct AmbientOcclusionPlugin;

impl Plugin for AmbientOcclusionPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<SceneAmbientOcclusion>::default(),
            pass::AmbientOcclusionPassPlugin,
        ));
    }
}

// On a scene camera while it draws ambient occlusion.
#[derive(Component, ExtractComponent, Clone, Copy, Debug, PartialEq)]
#[require(DepthPrepass, NormalPrepass)]
pub(crate) struct SceneAmbientOcclusion {
    // How many directions and steps each pixel looks along, as Bevy's quality levels.
    pub slices: u32,
    pub samples_per_slice_side: u32,
    // How far around each pixel it darkens, in meters.
    pub radius: f32,
}
