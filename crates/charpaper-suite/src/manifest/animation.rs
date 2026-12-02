use schemars::JsonSchema;
use serde::Deserialize;

/// The loop everything plays on, as Blender's timeline: the scene's frame
/// range at its frame rate. Clips in `timeline` mode show the timeline's
/// frame, so they stay in step with each other.
#[derive(Deserialize, JsonSchema, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Timeline {
    /// First frame, as Blender's Frame Start. Defaults to 1.
    #[serde(default = "Timeline::default_start")]
    pub start: i32,
    /// Last frame, as Blender's Frame End. It is shown for one frame before
    /// the loop starts over. Defaults to 250.
    #[serde(default = "Timeline::default_end")]
    pub end: i32,
    /// Frames per second, as Blender's Frame Rate. Defaults to 24.
    #[serde(default = "Timeline::default_fps")]
    #[schemars(range(min = 0.0))]
    pub fps: f32,
}

impl Timeline {
    fn default_start() -> i32 {
        1
    }

    fn default_end() -> i32 {
        250
    }

    fn default_fps() -> f32 {
        24.0
    }

    /// How long one loop lasts, in seconds: from the first frame to the end of the last.
    pub fn seconds(&self) -> f64 {
        f64::from(self.end - self.start + 1) / f64::from(self.fps)
    }
}

impl Default for Timeline {
    fn default() -> Self {
        Self { start: 1, end: 250, fps: 24.0 }
    }
}

/// How one clip plays.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ClipEntry {
    #[serde(default)]
    pub mode: ClipMode,
    /// Name shown in the app. Defaults to the clip's name.
    pub label: Option<String>,
    /// Whether the character may look towards the cursor while this plays.
    /// Defaults to true. Turn it off where the character has to look somewhere on
    /// purpose, like a dance or a sleeping pose. Only the character's clips
    /// have it.
    pub gaze: Option<bool>,
    /// Sounds to play as the clip passes given moments, from the pose markers
    /// of its action. A clip on the timeline plays them again on every loop.
    /// They stop when the clip does.
    #[serde(default)]
    pub cues: Vec<Cue>,
    /// Keeps the clip out of the app's list of animations, for clips only
    /// hotspots play, like a flinch.
    #[serde(default)]
    pub reaction_only: bool,
}

/// One expression's settings.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ExpressionEntry {
    /// Name shown in the app. Defaults to the expression's name.
    pub label: Option<String>,
}

/// A sound played at a moment of an animation.
#[derive(Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    /// Seconds from the start of the clip.
    #[schemars(range(min = 0.0))]
    pub at: f32,
    /// A file name in `sounds/` without its `.ogg` extension.
    pub sound: String,
}

/// How a clip plays. Defaults to `timeline`.
#[derive(Deserialize, JsonSchema, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClipMode {
    /// Shows the timeline's frame and loops with it, in step with every
    /// other clip on the timeline.
    #[default]
    Timeline,
    /// Plays through from its first frame when started, then hands back to
    /// what played before.
    Once,
    /// Holds its first frame. For still poses.
    Hold,
}
