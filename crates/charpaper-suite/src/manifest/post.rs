use schemars::JsonSchema;
use serde::Deserialize;
use serde::Serialize;

#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MaterialEntry {
    /// How a see-through material is drawn, as Blender's Material > Settings >
    /// Render Method. Defaults to dithered.
    #[serde(default)]
    pub render_method: RenderMethod,
}

#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RenderMethod {
    /// Solid pixels with gaps, more of them the more see-through it is: in
    /// the right order everywhere, with shadows and depth of field to match,
    /// and smooth under TAA anti-aliasing.
    #[default]
    Dithered,
    /// Blended over what's behind: smooth without TAA, but sorted per object,
    /// casting solid shadows, and left out of depth of field, fog and strokes.
    Blended,
}

/// Effects applied to the finished image.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Post {
    pub tonemapping: Option<Tonemapping>,
    /// Exposure compensation in EV stops; positive is brighter.
    pub exposure: Option<f32>,
    /// How much glow is added around light brighter than the threshold, as
    /// Blender's Glare node does. 0.0 turns bloom off; 0.1 is subtle.
    pub bloom: Option<f32>,
    /// How bright light must be to glow, before tonemapping: 1.0 is white,
    /// like the Glare node's threshold. Defaults to 1.0.
    pub bloom_threshold: Option<f32>,
    /// Color fringes that grow towards the edges of the image, as a fraction
    /// of its size. 0.0 turns them off; 0.005 is subtle.
    pub chromatic_aberration: Option<f32>,
    #[serde(default)]
    pub vignette: Vignette,
    #[serde(default)]
    pub grain: Grain,
    #[serde(default)]
    pub grading: Grading,
    #[serde(default)]
    pub lut: Lut,
}

/// A color lookup table from `luts/`: the .cube files grading apps like
/// Resolve and Photoshop export. It grades the finished image, after
/// everything else but the grain.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Lut {
    /// The file in `luts/` without its extension, or `none`. Defaults to
    /// none.
    pub name: Option<String>,
    /// How much of the LUT shows, from 0 to 1. Defaults to 1.
    pub strength: Option<f32>,
}

/// The `[post.lut]` name that picks no LUT.
pub const NO_LUT: &str = "none";

impl Lut {
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref().filter(|&name| name != NO_LUT)
    }

    pub fn strength(&self) -> f32 {
        self.strength.unwrap_or(1.0).clamp(0.0, 1.0)
    }
}

/// Darkens the edges of the image, the way a lens does towards its rim.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Vignette {
    /// How dark the edges get, from 0 (off) to 1. Defaults to 0.
    pub intensity: Option<f32>,
    /// The size of the clear middle: higher pushes the darkening out towards
    /// the corners, lower closes it in. Defaults to 1.
    pub size: Option<f32>,
    /// How far in from the edges the darkening reaches: higher spreads it
    /// towards the middle. Defaults to 2.
    pub falloff: Option<f32>,
    /// 1 is a circle; above stretches it tall, below wide. Defaults to 1.
    pub roundness: Option<f32>,
    /// The color the edges fade to, as [r, g, b] from 0 to 1, the way a color
    /// picker shows it. Defaults to black.
    pub color: Option<[f32; 3]>,
}

impl Vignette {
    pub fn intensity(&self) -> f32 {
        self.intensity.unwrap_or(0.0).clamp(0.0, 1.0)
    }

    pub fn size(&self) -> f32 {
        self.size.unwrap_or(1.0).max(0.01)
    }

    pub fn falloff(&self) -> f32 {
        self.falloff.unwrap_or(2.0).max(0.01)
    }

    pub fn roundness(&self) -> f32 {
        self.roundness.unwrap_or(1.0).max(0.01)
    }

    pub fn color(&self) -> [f32; 3] {
        self.color.unwrap_or([0.0; 3])
    }
}

/// Color grading: white balance, saturation and contrast for the whole
/// image, and finer controls for its shadows, midtones and highlights. Bevy
/// grades while it tonemaps, so none of this works with `tonemapping =
/// "none"`.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Grading {
    /// Warms the image towards orange (positive) or cools it towards blue
    /// (negative), from -1 to 1. 0.25 is a gentle shift. Defaults to 0.
    pub warmth: Option<f32>,
    /// Shifts the image towards magenta (positive) or green (negative), from
    /// -1 to 1. Defaults to 0.
    pub tint: Option<f32>,
    /// Turns every color around the color wheel, in degrees. Defaults to 0.
    pub hue_deg: Option<f32>,
    /// 0 is black and white, 1 unchanged, above more vivid. Applied after
    /// tonemapping. Defaults to 1.
    pub saturation: Option<f32>,
    /// Spreads tones away from middle gray (above 1) or pulls them towards
    /// it (below 1), as a power of their distance in stops: 1.1 puts
    /// something 3 stops darker than middle gray 3.3 stops darker. Black and
    /// middle gray stay where they are. Each section's own contrast applies
    /// on top. Defaults to 1.
    pub contrast: Option<f32>,
    /// Where the midtones begin and end, as brightness from 0 to 1; the
    /// sections blend into each other smoothly. Defaults to [0.2, 0.7].
    pub midtones_range: Option<[f32; 2]>,
    #[serde(default)]
    pub shadows: GradingSection,
    #[serde(default)]
    pub midtones: GradingSection,
    #[serde(default)]
    pub highlights: GradingSection,
}

/// Grading for one brightness range, as in the ASC CDL formula
/// `out = (in × gain + lift) ^ gamma`.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GradingSection {
    /// 0 is black and white, 1 unchanged, above more vivid. Defaults to 1.
    pub saturation: Option<f32>,
    /// Spreads colors away from middle gray (above 1) or pulls them towards
    /// it (below 1). Defaults to 1.
    pub contrast: Option<f32>,
    /// Bends brightness, mostly in the upper part of the range: above 1
    /// darker, below brighter. Defaults to 1.
    pub gamma: Option<f32>,
    /// Multiplies brightness, mostly in the middle of the range. Defaults to
    /// 1.
    pub gain: Option<f32>,
    /// Adds to brightness, mostly in the lower part of the range. Defaults to
    /// 0.
    pub lift: Option<f32>,
}

/// Film grain: fine noise over the finished image that changes every frame.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Grain {
    /// How strong the grain is: 0 is off, 0.04 subtle, 0.1 heavy. Defaults to
    /// 0.
    pub intensity: Option<f32>,
    /// The size of a grain in screen pixels, whatever the render scale.
    /// Defaults to 1.5.
    pub size: Option<f32>,
    /// Grain of separate colors, like color film, instead of gray. Defaults to
    /// false.
    pub colored: Option<bool>,
}

impl Grain {
    pub fn intensity(&self) -> f32 {
        self.intensity.unwrap_or(0.0).max(0.0)
    }

    pub fn size(&self) -> f32 {
        self.size.unwrap_or(1.5).max(1.0)
    }

    pub fn colored(&self) -> bool {
        self.colored.unwrap_or(false)
    }
}

/// How blurred the sky looks behind the scene, from 0 to 1.
#[derive(Serialize, JsonSchema, Debug, Clone, Copy, PartialEq, Default)]
#[serde(transparent)]
#[schemars(with = "BackgroundBlurInput")]
pub struct BackgroundBlur(pub f32);

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum BackgroundBlurInput {
    Amount(f32),
    /// A name used by older suites. Use a number for new suites.
    Step(BackgroundBlurStep),
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum BackgroundBlurStep {
    Off,
    Low,
    Medium,
    High,
}

impl<'de> Deserialize<'de> for BackgroundBlur {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self(match BackgroundBlurInput::deserialize(deserializer)? {
            BackgroundBlurInput::Amount(amount) => amount.clamp(0.0, 1.0),
            BackgroundBlurInput::Step(BackgroundBlurStep::Off) => 0.0,
            BackgroundBlurInput::Step(BackgroundBlurStep::Low) => 0.71,
            BackgroundBlurInput::Step(BackgroundBlurStep::Medium) => 0.87,
            BackgroundBlurInput::Step(BackgroundBlurStep::High) => 1.0,
        }))
    }
}

// Mirrors Bevy's Tonemapping so this crate doesn't need Bevy.
/// How bright colors are squeezed into what the screen can show.
#[derive(Serialize, Deserialize, JsonSchema, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Tonemapping {
    None,
    Reinhard,
    ReinhardLuminance,
    AcesFitted,
    Agx,
    SomewhatBoringDisplayTransform,
    TonyMcMapface,
    /// Blender's "Filmic" view transform.
    BlenderFilmic,
}

impl Tonemapping {
    pub const ALL: [Tonemapping; 8] = [
        Tonemapping::None,
        Tonemapping::Reinhard,
        Tonemapping::ReinhardLuminance,
        Tonemapping::AcesFitted,
        Tonemapping::Agx,
        Tonemapping::SomewhatBoringDisplayTransform,
        Tonemapping::TonyMcMapface,
        Tonemapping::BlenderFilmic,
    ];

    /// The name `suite.toml` uses.
    pub fn as_str(self) -> &'static str {
        match self {
            Tonemapping::None => "none",
            Tonemapping::Reinhard => "reinhard",
            Tonemapping::ReinhardLuminance => "reinhard_luminance",
            Tonemapping::AcesFitted => "aces_fitted",
            Tonemapping::Agx => "agx",
            Tonemapping::SomewhatBoringDisplayTransform => "somewhat_boring_display_transform",
            Tonemapping::TonyMcMapface => "tony_mc_mapface",
            Tonemapping::BlenderFilmic => "blender_filmic",
        }
    }
}
