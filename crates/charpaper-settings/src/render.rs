use bevy::prelude::*;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;

use crate::quality::Allowed;
use crate::quality::Preset;
use crate::quality::Tuning;

// What every stage shares, saved between runs by the app, whose frame pacing reads the fps and
// pause settings. Bevy gives all lights' shadow maps one size, so their quality is shared too.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderSettings {
    pub fps_limit: FpsLimit,
    pub shadow_quality: ShadowQuality,
    pub shadow_updates: ShadowUpdates,
    pub pause_when_fullscreen: bool,
    pub pause_when_covered: bool,
    pub pause_on_battery: bool,
    pub pause_on_energy_saver: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            fps_limit: FpsLimit::default(),
            shadow_quality: ShadowQuality::default(),
            shadow_updates: ShadowUpdates::default(),
            pause_when_fullscreen: true,
            pause_when_covered: true,
            pause_on_battery: false,
            pause_on_energy_saver: true,
        }
    }
}

// How finely a stage is drawn. Each stage has its own, saved with it.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Graphics {
    #[serde(default = "Preset::before_presets")]
    pub preset: Preset,
    // The viewer's own mix, kept while a preset is picked so that picking Custom brings it back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<Tuning>,
    pub render_scale: u32,
    pub anti_aliasing: AntiAliasing,
    #[serde(deserialize_with = "DepthOfField::saved")]
    pub depth_of_field: DepthOfField,
    pub fog: bool,
    // Multiplies every fog box's density, as raising Density in Blender by that much would.
    pub fog_density: f32,
    pub fog_quality: FogQuality,
    pub fog_dithering: bool,
    pub fog_resolution: FogResolution,
    pub ambient_occlusion: bool,
    pub ambient_occlusion_quality: AmbientOcclusionQuality,
    pub ambient_occlusion_softness: AmbientOcclusionSoftness,
    pub strokes: bool,
    pub stroke_width: StrokeWidth,
    pub stroke_strength: StrokeStrength,
    pub stroke_creases: bool,
    pub stroke_hand_drawn: bool,
    // None, as saved before mirrors, is the preset's: its own default, not the struct's, which
    // is Fancy's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrors: Option<Mirrors>,
    // What the preset lets show.
    pub allowed: Allowed,
}

impl Default for Graphics {
    fn default() -> Self {
        let mut graphics = Self {
            preset: Preset::default(),
            custom: None,
            render_scale: 100,
            anti_aliasing: AntiAliasing::default(),
            depth_of_field: DepthOfField::default(),
            fog: true,
            fog_density: 1.0,
            fog_quality: FogQuality::default(),
            fog_dithering: false,
            fog_resolution: FogResolution::default(),
            ambient_occlusion: false,
            ambient_occlusion_quality: AmbientOcclusionQuality::default(),
            ambient_occlusion_softness: AmbientOcclusionSoftness::default(),
            strokes: false,
            stroke_width: StrokeWidth::default(),
            stroke_strength: StrokeStrength::default(),
            stroke_creases: true,
            stroke_hand_drawn: false,
            mirrors: None,
            allowed: Allowed::default(),
        };
        if let Some(tuning) = graphics.preset.tuning() {
            tuning.apply_to_stage(&mut graphics);
        }
        graphics
    }
}

pub const RENDER_SCALES: [u32; 3] = [50, 75, 100];

impl Graphics {
    pub fn scale_percent(&self) -> u32 {
        RENDER_SCALES.into_iter().min_by_key(|s| s.abs_diff(self.render_scale)).unwrap_or(100)
    }

    pub fn mirrors(&self) -> Mirrors {
        self.mirrors.or_else(|| self.preset.tuning().map(|t| t.mirrors)).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FpsLimit {
    #[serde(rename = "15")]
    Fps15,
    #[default]
    #[serde(rename = "30")]
    Fps30,
    #[serde(rename = "60")]
    Fps60,
    #[serde(rename = "max")]
    Max,
}

impl FpsLimit {
    pub const ALL: [FpsLimit; 4] =
        [FpsLimit::Fps15, FpsLimit::Fps30, FpsLimit::Fps60, FpsLimit::Max];

    pub fn per_second(self) -> Option<f64> {
        match self {
            FpsLimit::Fps15 => Some(15.0),
            FpsLimit::Fps30 => Some(30.0),
            FpsLimit::Fps60 => Some(60.0),
            FpsLimit::Max => None,
        }
    }
}

// Every GPU takes 4 MSAA samples. 8 only where the GPU says it can: an unsupported count
// crashes on the first frame, so the scene draws 8x as 4x elsewhere. TAA blends each frame
// with the ones before, but can leave faint trails behind motion, more so at low frame rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntiAliasing {
    Off,
    #[default]
    #[serde(rename = "4x")]
    Msaa4,
    #[serde(rename = "8x")]
    Msaa8,
    Taa,
}

impl AntiAliasing {
    pub const ALL: [AntiAliasing; 4] =
        [AntiAliasing::Off, AntiAliasing::Msaa4, AntiAliasing::Msaa8, AntiAliasing::Taa];

    pub fn is_msaa(self) -> bool {
        matches!(self, AntiAliasing::Msaa4 | AntiAliasing::Msaa8)
    }
}

// Only for cameras whose suite asks for depth of field, whose lens sets how much blurs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DepthOfField {
    pub enabled: bool,
    pub shape: DepthOfFieldShape,
    // Multiplies every blur, as opening the aperture by that much would.
    pub strength: f32,
    // The widest a blur may grow, as a diameter in pixels at full render scale.
    pub max_blur: f32,
    pub quality: DepthOfFieldQuality,
    // Whether what is in front of the focus blurs too, or only what is behind it.
    pub foreground: bool,
    // How far bright spots outweigh the rest in a bokeh blur: 0 weighs all alike.
    pub highlights: f32,
}

impl Default for DepthOfField {
    fn default() -> Self {
        Self {
            enabled: true,
            shape: DepthOfFieldShape::default(),
            strength: 1.0,
            max_blur: 64.0,
            quality: DepthOfFieldQuality::default(),
            foreground: true,
            highlights: 1.0,
        }
    }
}

impl DepthOfField {
    // Older saves hold a single value, one of off, blur and bokeh, rather than a table.
    fn saved<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Before {
            Off,
            Blur,
            Bokeh,
        }

        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Before(Before),
            Now(DepthOfField),
        }

        Ok(match Saved::deserialize(deserializer)? {
            Saved::Now(now) => now,
            Saved::Before(before) => DepthOfField {
                enabled: !matches!(before, Before::Off),
                shape: match before {
                    Before::Blur => DepthOfFieldShape::Blur,
                    Before::Off | Before::Bokeh => DepthOfFieldShape::Bokeh,
                },
                ..default()
            },
        })
    }
}

// Bokeh turns bright out-of-focus spots into lens-shaped discs, as Blender does; Blur is a
// softer plain blur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepthOfFieldShape {
    Blur,
    #[default]
    Bokeh,
}

impl DepthOfFieldShape {
    pub const ALL: [DepthOfFieldShape; 2] = [DepthOfFieldShape::Blur, DepthOfFieldShape::Bokeh];
}

// How many samples each blurred pixel takes. Too few for a wide blur show as rings or grain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepthOfFieldQuality {
    Low,
    #[default]
    Medium,
    High,
    Ultra,
}

impl DepthOfFieldQuality {
    pub const ALL: [DepthOfFieldQuality; 4] = [
        DepthOfFieldQuality::Low,
        DepthOfFieldQuality::Medium,
        DepthOfFieldQuality::High,
        DepthOfFieldQuality::Ultra,
    ];

    // A bokeh disk has a hard edge, which shows the sampling pattern sooner than a soft blur.
    pub fn samples(self, shape: DepthOfFieldShape) -> u32 {
        let samples = match self {
            DepthOfFieldQuality::Low => 16,
            DepthOfFieldQuality::Medium => 32,
            DepthOfFieldQuality::High => 48,
            DepthOfFieldQuality::Ultra => 64,
        };
        match shape {
            DepthOfFieldShape::Blur => samples,
            DepthOfFieldShape::Bokeh => samples * 3 / 2,
        }
    }
}

// What shadows cost the GPU. Every point light draws the scene six times a frame into its
// shadow map, a sun once per cascade; the size of those maps is what the setting changes,
// along with how many times each lit pixel looks its shadow up. Medium is Bevy's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowQuality {
    // One look-up a pixel, so edges are hard and can look jagged.
    Low,
    #[default]
    Medium,
    // Each point light's maps take 96 MB of video memory instead of 24.
    High,
}

impl ShadowQuality {
    pub const ALL: [ShadowQuality; 3] =
        [ShadowQuality::Low, ShadowQuality::Medium, ShadowQuality::High];
}

// How often a lamp's shadow is drawn again while only animation changes it: the character
// breathing, a prop on a loop. Every other frame halves what those shadows cost, and they
// trail the motion by a frame. A lamp that moves, or an object coming into its light, is
// drawn at once either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowUpdates {
    #[default]
    EveryFrame,
    EveryOtherFrame,
}

impl ShadowUpdates {
    pub const ALL: [ShadowUpdates; 2] = [ShadowUpdates::EveryFrame, ShadowUpdates::EveryOtherFrame];

    pub fn period(self) -> u8 {
        match self {
            ShadowUpdates::EveryFrame => 1,
            ShadowUpdates::EveryOtherFrame => 2,
        }
    }
}

// How many samples each pixel takes around itself, Bevy's four levels: 4, 8, 18 and 54. Fewer
// show as grain, which TAA smooths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbientOcclusionQuality {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

impl AmbientOcclusionQuality {
    pub const ALL: [AmbientOcclusionQuality; 4] = [
        AmbientOcclusionQuality::Low,
        AmbientOcclusionQuality::Medium,
        AmbientOcclusionQuality::High,
        AmbientOcclusionQuality::Ultra,
    ];
}

// How far from a crease or contact the darkening spreads. Sharp keeps it a thin line in the
// corners, Soft lets it fade over a wide area, with a little more grain for the same samples.
// Medium is Bevy's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbientOcclusionSoftness {
    Sharp,
    #[default]
    Medium,
    Soft,
}

impl AmbientOcclusionSoftness {
    pub const ALL: [AmbientOcclusionSoftness; 3] = [
        AmbientOcclusionSoftness::Sharp,
        AmbientOcclusionSoftness::Medium,
        AmbientOcclusionSoftness::Soft,
    ];

    /// In meters.
    pub fn radius(self) -> f32 {
        match self {
            AmbientOcclusionSoftness::Sharp => 0.3,
            AmbientOcclusionSoftness::Medium => 0.7285,
            AmbientOcclusionSoftness::Soft => 1.5,
        }
    }
}

// How wide the lines drawn along edges are, in pixels of the scene image, so a lower render
// scale draws them wider on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeWidth {
    Thin,
    #[default]
    Medium,
    Thick,
}

impl StrokeWidth {
    pub const ALL: [StrokeWidth; 3] = [StrokeWidth::Thin, StrokeWidth::Medium, StrokeWidth::Thick];

    pub fn pixels(self) -> f32 {
        match self {
            StrokeWidth::Thin => 1.0,
            StrokeWidth::Medium => 2.0,
            StrokeWidth::Thick => 3.0,
        }
    }
}

// How much a line darkens what it's drawn over: a share of its brightness taken away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeStrength {
    Light,
    #[default]
    Medium,
    Strong,
}

impl StrokeStrength {
    pub const ALL: [StrokeStrength; 3] =
        [StrokeStrength::Light, StrokeStrength::Medium, StrokeStrength::Strong];

    pub fn darkening(self) -> f32 {
        match self {
            StrokeStrength::Light => 0.35,
            StrokeStrength::Medium => 0.6,
            StrokeStrength::Strong => 0.9,
        }
    }
}

// How closely each pixel samples the fog along its ray: one sample per step length, up to a
// most a ray may take. Too few show as stripes wherever shadows cross the fog; each step up
// halves the step and doubles the most, so long rays cost twice as much. Short rays, such as
// fog just in front of a wall, stay cheap at any quality. Very low is meant for dithering,
// whose noise the fog averages over frames into a smooth result while the view is still.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FogQuality {
    VeryLow,
    Low,
    #[default]
    Medium,
    High,
    Ultra,
}

impl FogQuality {
    pub const ALL: [FogQuality; 5] = [
        FogQuality::VeryLow,
        FogQuality::Low,
        FogQuality::Medium,
        FogQuality::High,
        FogQuality::Ultra,
    ];

    pub fn max_steps(self) -> u32 {
        match self {
            FogQuality::VeryLow => 16,
            FogQuality::Low => 32,
            FogQuality::Medium => 64,
            FogQuality::High => 128,
            FogQuality::Ultra => 256,
        }
    }

    // In meters. A ray longer than the most steps allow, about 10 m at any quality, takes
    // longer steps instead.
    pub fn step_length(self) -> f32 {
        match self {
            FogQuality::VeryLow => 0.6,
            FogQuality::Low => 0.3,
            FogQuality::Medium => 0.15,
            FogQuality::High => 0.075,
            FogQuality::Ultra => 0.0375,
        }
    }
}

// How sharply an environment's mirrors reflect: each one in sight draws the scene once more,
// at the pixels it covers on screen, or a quarter of them at Half. Off, mirrors aren't drawn,
// and whatever the environment has behind them shows instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mirrors {
    Off,
    Half,
    #[default]
    Full,
}

impl Mirrors {
    pub const ALL: [Mirrors; 3] = [Mirrors::Off, Mirrors::Half, Mirrors::Full];

    // A mirror's reflection pixels for each of its pixels on screen, across and down.
    pub fn scale(self) -> Option<f32> {
        match self {
            Mirrors::Off => None,
            Mirrors::Half => Some(0.5),
            Mirrors::Full => Some(1.0),
        }
    }
}

// Fog is soft, so one fog pixel can stand for a few on screen. Half draws one for every 2×2,
// about four times cheaper, and Quarter one for every 4×4, about sixteen times. Each is spread
// back out without blurring across the edges of what's in front of it; Quarter softens light
// shafts noticeably.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FogResolution {
    Full,
    #[default]
    Half,
    Quarter,
}

impl FogResolution {
    pub const ALL: [FogResolution; 3] =
        [FogResolution::Full, FogResolution::Half, FogResolution::Quarter];

    // Screen pixels per fog pixel, across and down.
    pub fn downscale(self) -> u32 {
        match self {
            FogResolution::Full => 1,
            FogResolution::Half => 2,
            FogResolution::Quarter => 4,
        }
    }
}
