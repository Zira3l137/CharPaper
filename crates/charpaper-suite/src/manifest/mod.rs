mod animation;
mod camera;
mod character;
mod environment;
mod interaction;
mod post;

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

pub use animation::ClipEntry;
pub use animation::ClipMode;
pub use animation::Cue;
pub use animation::ExpressionEntry;
pub use animation::Timeline;
pub use camera::Camera;
pub use camera::CameraEntry;
pub use character::Aim;
pub use character::Axis;
pub use character::ChainCursor;
pub use character::CharacterSection;
pub use character::EyeKind;
pub use character::FacesCamera;
pub use character::Gaze;
pub use character::GazeShapeKeys;
pub use character::Physics;
pub use character::PhysicsChain;
pub use character::PhysicsCollider;
pub use environment::ActorEntry;
pub use environment::EnvironmentEntry;
pub use environment::EnvironmentSection;
pub use environment::Fog;
pub use environment::FogNoise;
pub use environment::Light;
pub use environment::Wind;
pub(crate) use environment::legacy_strength;
pub use interaction::ActorClip;
pub use interaction::Hotspot;
pub use interaction::HotspotArea;
pub use interaction::HotspotClip;
pub use interaction::Trigger;
pub use post::BackgroundBlur;
pub use post::Grading;
pub use post::GradingSection;
pub use post::Grain;
pub use post::Lut;
pub use post::MaterialEntry;
pub use post::NO_LUT;
pub use post::Post;
pub use post::RenderMethod;
pub use post::Tonemapping;
pub use post::Vignette;

// Doc comments in this file become the hover text of the generated JSON Schema, so they
// are written for suite authors. `deny_unknown_fields` everywhere: a misspelt key that
// silently does nothing is worse than an error.

pub const MANIFEST_FILE: &str = "suite.toml";

// Bumped only for changes old files can't be read under, not for new optional keys. Only the
// current version is read: the Blender add-on writes every suite, so an old one is exported
// again.
pub const SCHEMA_VERSION: u32 = 2;

/// A CharPaper character suite: the `suite.toml` at the root of the suite's
/// folder.
#[derive(Deserialize, JsonSchema, Debug, Clone)]
#[serde(deny_unknown_fields)]
#[schemars(title = "CharPaper suite manifest")]
pub struct Manifest {
    /// Version of this file's format. Use 2.
    #[schemars(range(min = SCHEMA_VERSION, max = SCHEMA_VERSION))]
    pub schema: u32,
    /// Name shown in the app. Defaults to the folder name.
    pub name: Option<String>,
    #[serde(default)]
    pub timeline: Timeline,
    #[serde(default)]
    pub character: CharacterSection,
    #[serde(default)]
    pub environment: EnvironmentSection,
    /// Settings for each environment, keyed by its name: the `.glb` file name
    /// in `environment/` without its extension, or the name of its folder.
    /// That folder may also hold the environment's sound: `music/`, whose
    /// `.ogg` files play in file-name order and then start over, and
    /// `ambience.ogg`, which loops under them. Its `animated/` folder holds
    /// GIFs that play on the scene's materials, each on the material it is
    /// named after: `animated/TV screen.gif` replaces the base color of the
    /// material named "TV screen".
    #[serde(default)]
    pub environments: BTreeMap<String, EnvironmentEntry>,
    #[serde(default)]
    pub post: Post,
    #[serde(default)]
    pub camera: Camera,
    /// Settings for each exported camera, keyed by its name: the file name in
    /// `cameras/` without its extension, or the camera's own name in a file
    /// that holds several.
    #[serde(default)]
    pub cameras: BTreeMap<String, CameraEntry>,
    /// Makes the character look towards the mouse cursor. Without this
    /// section it never does.
    pub gaze: Option<Gaze>,
    /// Places on the character or on an environment's armatures that react
    /// to the mouse, keyed by name. Each plays clips when clicked or hovered.
    #[serde(default)]
    pub hotspots: BTreeMap<String, Hotspot>,
    /// Bones of the character that swing on their own: hair, ribbons,
    /// skirts, tails, and the body they keep off.
    #[serde(default)]
    pub physics: Physics,
    /// Settings for materials, keyed by the material's name in Blender. Only
    /// see-through materials have any: the add-on writes one for each whose
    /// Render Method is Blended.
    #[serde(default)]
    pub materials: BTreeMap<String, MaterialEntry>,
}
