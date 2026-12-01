use std::collections::BTreeMap;

use crate::manifest::EnvironmentEntry;
use crate::manifest::Post;
use crate::manifest::Tonemapping;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub post: Post,
    pub environments: BTreeMap<String, EnvironmentEntry>,
}

impl Look {
    pub fn environment(&self, name: &str) -> EnvironmentEntry {
        self.environments.get(name).cloned().unwrap_or_default()
    }
}

/// Effective look values after the suite's defaults and the active environment are applied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedLook {
    pub tonemapping: Tonemapping,
    pub bloom: f32,
    pub bloom_threshold: f32,
    pub chromatic_aberration: f32,
    pub vignette: f32,
    pub vignette_size: f32,
    pub vignette_falloff: f32,
    pub vignette_roundness: f32,
    pub vignette_color: [f32; 3],
    pub grain: f32,
    pub grain_size: f32,
    pub warmth: f32,
    pub tint: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub lut_strength: f32,
    pub sky_strength: f32,
    pub shadows: bool,
    pub exposure: f32,
    pub sky_rotation_deg: f32,
    pub background: f32,
    pub background_blur: f32,
    pub sun_follows_sky: bool,
}

impl ResolvedLook {
    /// Fill in missing values for this environment. Apply saved viewer edits to `look` first.
    pub fn new(look: &Look, environment: Option<&str>) -> Self {
        let post = &look.post;
        let defaults = EnvironmentEntry::default();
        let entry = environment.and_then(|name| look.environments.get(name)).unwrap_or(&defaults);
        Self {
            tonemapping: post.tonemapping.unwrap_or(Tonemapping::TonyMcMapface),
            bloom: post.bloom.unwrap_or(0.0),
            bloom_threshold: post.bloom_threshold.unwrap_or(1.0),
            chromatic_aberration: post.chromatic_aberration.unwrap_or(0.0),
            vignette: post.vignette.intensity(),
            vignette_size: post.vignette.size(),
            vignette_falloff: post.vignette.falloff(),
            vignette_roundness: post.vignette.roundness(),
            vignette_color: post.vignette.color(),
            grain: post.grain.intensity(),
            grain_size: post.grain.size(),
            warmth: post.grading.warmth(),
            tint: post.grading.tint(),
            saturation: post.grading.saturation(),
            contrast: post.grading.contrast(),
            lut_strength: post.lut.strength(),
            sky_strength: entry.strength().unwrap_or(1.0),
            shadows: entry.shadows.unwrap_or(true),
            exposure: entry.exposure.or(post.exposure).unwrap_or(0.0),
            sky_rotation_deg: entry.sky_rotation_deg.unwrap_or(0.0),
            background: entry.background.unwrap_or(1.0),
            background_blur: entry.background_blur.unwrap_or_default().0,
            sun_follows_sky: entry.sun_follows_sky.unwrap_or(true),
        }
    }
}

impl Default for ResolvedLook {
    fn default() -> Self {
        Self::new(&Look::default(), None)
    }
}
