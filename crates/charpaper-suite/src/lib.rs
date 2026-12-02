//! Suite manifests, asset discovery and look resolution without an engine dependency.
//!
//! [`Suite::load`] parses a manifest and resolves it against either loose files or a suite
//! pack. [`discover`] lists candidate suites before validation.

mod cascades;
mod cube;
mod document;
mod edits;
mod error;
mod files;
mod fog;
mod grading;
mod layout;
mod look;
mod manifest;
mod shape_keys;
mod stamp;

pub use cascades::FIRST_CASCADE;
pub use cascades::MAX_SHADOW_DISTANCE;
pub use cascades::sun_cascades;
pub use cube::CubeLut;
pub use cube::MAX_LUT_SIZE;
pub use cube::parse_cube;
pub use edits::EnvironmentEdits;
pub use edits::LookEdits;
pub use edits::PostSetting;
pub use error::SuiteError;
pub use files::SuiteFiles;
pub use fog::MAX_NOISE_DETAIL;
pub use fog::Medium;
pub use fog::NOISE_CURVE_POINTS;
pub use fog::NoiseMedium;
pub use layout::Actor;
pub use layout::ClipCue;
pub use layout::ClipFile;
pub use layout::DIFFUSE_MAP;
pub use layout::Environment;
pub use layout::ExportedCamera;
pub use layout::ExpressionFile;
pub use layout::LutFile;
pub use layout::ORBIT_CAMERA;
pub use layout::SKYBOX_MAP;
pub use layout::SPECULAR_MAP;
pub use layout::Skin;
pub use layout::Suite;
pub use layout::discover;
pub use layout::track_title;
pub use look::Look;
pub use look::ResolvedLook;
pub use manifest::ActorClip;
pub use manifest::ActorEntry;
pub use manifest::Aim;
pub use manifest::Axis;
pub use manifest::BackgroundBlur;
pub use manifest::Camera;
pub use manifest::CameraEntry;
pub use manifest::ChainCursor;
pub use manifest::ClipEntry;
pub use manifest::ClipMode;
pub use manifest::Cue;
pub use manifest::EnvironmentEntry;
pub use manifest::ExpressionEntry;
pub use manifest::EyeKind;
pub use manifest::FacesCamera;
pub use manifest::Fog;
pub use manifest::FogNoise;
pub use manifest::Gaze;
pub use manifest::GazeShapeKeys;
pub use manifest::Grading;
pub use manifest::GradingSection;
pub use manifest::Grain;
pub use manifest::Hotspot;
pub use manifest::HotspotArea;
pub use manifest::HotspotClip;
pub use manifest::Light;
pub use manifest::Lut;
pub use manifest::MANIFEST_FILE;
pub use manifest::Manifest;
pub use manifest::MaterialEntry;
pub use manifest::NO_LUT;
pub use manifest::Physics;
pub use manifest::PhysicsChain;
pub use manifest::PhysicsCollider;
pub use manifest::Post;
pub use manifest::RenderMethod;
pub use manifest::SCHEMA_VERSION;
pub use manifest::Timeline;
pub use manifest::Tonemapping;
pub use manifest::Trigger;
pub use manifest::Vignette;
pub use manifest::Wind;
pub use shape_keys::MeshShapeKeys;
pub use shape_keys::mesh_shape_keys;
pub use stamp::THUMBNAILS_DIR;
pub use stamp::folder_stamp;

/// The repository keeps a copy in schemas/suite.schema.json; a test fails when it goes stale.
pub fn manifest_schema() -> String {
    let schema = schemars::schema_for!(Manifest);
    serde_json::to_string_pretty(&schema).expect("a schema always serializes") + "\n"
}
