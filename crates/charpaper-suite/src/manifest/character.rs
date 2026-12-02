use std::collections::BTreeMap;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Deserialize;

use super::animation::ClipEntry;
use super::animation::ExpressionEntry;

/// Bone chains the app moves with springs, following the animation, and the
/// capsules around the body's bones they stay out of.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Physics {
    /// Keyed by name.
    #[serde(default)]
    pub chains: BTreeMap<String, PhysicsChain>,
    /// Keyed by name. Every chain stays out of every collider.
    #[serde(default)]
    pub colliders: BTreeMap<String, PhysicsCollider>,
}

/// Bones that swing together, from the root down.
#[derive(Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PhysicsChain {
    /// The bones' names, each the child of the one before. The first one's
    /// parent stays where the animation puts it.
    pub bones: Vec<String>,
    /// The last bone's length, from its head to its tail, in meters.
    #[schemars(range(min = 0.0))]
    pub length: f32,
    /// How far the bones' tails keep from colliders, in meters. Defaults to 0.
    #[schemars(range(min = 0.0))]
    pub radius: Option<f32>,
    /// How much of the way back to the animated pose a tail goes in each of
    /// the 60 steps a second: 0 hangs loose, 1 follows the animation exactly.
    /// Defaults to 0.2.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub stiffness: Option<f32>,
    /// How much of its speed a tail loses each step: 0 swings on, 1 stops
    /// dead. Defaults to 0.1.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub drag: Option<f32>,
    /// Gravity, as a multiple of Earth's. Defaults to 1.
    #[schemars(range(min = 0.0))]
    pub gravity: Option<f32>,
    /// What the cursor does to it. Defaults to `pushes`.
    #[serde(default)]
    pub cursor: ChainCursor,
}

/// What the cursor moving over a chain does to it.
#[derive(Deserialize, JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChainCursor {
    /// It swings on its own, and the cursor pushes it aside too.
    #[default]
    Pushes,
    /// It swings on its own, and the cursor goes through it.
    Ignores,
    /// It moves only when the cursor pushes it, and springs back. The
    /// animation carries it along without swinging it; gravity, wind and
    /// colliders leave it be.
    Only,
}

/// A capsule around one of the character's bones: from its head along the
/// bone, grown by `radius`, both in meters.
#[derive(Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PhysicsCollider {
    pub bone: String,
    #[schemars(range(min = 0.0))]
    pub length: f32,
    #[schemars(range(min = 0.0))]
    pub radius: f32,
}

/// The character itself.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct CharacterSection {
    /// Path to the model (the armature), relative to this file. Only needed
    /// when more than one .glb/.gltf sits next to this file. Without a model
    /// file at all, the armature comes from the default skin, since every
    /// skin carries a copy of it.
    pub model: Option<PathBuf>,
    /// Skin worn at start: a file name in `skins/` without its extension.
    /// Defaults to the first skin in name order.
    pub default_skin: Option<String>,
    /// Clip played at start: a file name in `clips/` without its extension.
    /// Without one the character holds its rest pose.
    pub default_clip: Option<String>,
    /// Settings for the character's clips, keyed by clip name: a file name in
    /// `clips/` without its extension. Every clip found there plays on the
    /// timeline unless set otherwise here.
    #[serde(default)]
    pub clips: BTreeMap<String, ClipEntry>,
    /// Settings for the character's expressions, keyed by name: a file name in
    /// `expressions/` without its extension. An expression sets shape keys by
    /// name on whichever skin is worn and loops while chosen.
    #[serde(default)]
    pub expressions: BTreeMap<String, ExpressionEntry>,
    /// The character's objects and bones that turn towards the camera. The
    /// add-on writes them from the skins and the armature.
    #[serde(default)]
    pub faces_camera: Vec<FacesCamera>,
}

/// An object or bone that turns towards the camera, as a Blender Damped Track,
/// Locked Track or Track To constraint aimed at a camera turns it. Whichever
/// camera a stage shows counts, the orbit camera too, wherever it moves. The
/// turn comes last, after the object's own animation, as in Blender. Axes are
/// Blender's, in the object's or bone's own space.
#[derive(Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FacesCamera {
    /// The object, by its name in Blender.
    pub object: Option<String>,
    /// The armature object a `bone` is on, by its name in Blender.
    pub armature: Option<String>,
    /// A bone of `armature`, instead of an object.
    pub bone: Option<String>,
    pub constraint: Aim,
    /// The axis that points at the camera.
    pub track: Axis,
    /// For `locked_track`: the axis it turns around, which stays put.
    pub lock: Option<Axis>,
    /// For `track_to`: the axis kept pointing up, towards Blender's +Z.
    pub up: Option<Axis>,
    /// For `track_to`: keep `up` towards the camera's own Z axis instead,
    /// as Blender's Target Z does. Defaults to false.
    pub target_z: Option<bool>,
    /// How much of the turn is made, from 0 to 1. Defaults to 1.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub influence: Option<f32>,
}

/// Which Blender constraint the turn follows.
#[derive(Deserialize, JsonSchema, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Aim {
    /// Turns the shortest way that points `track` at the camera.
    DampedTrack,
    /// Turns only around `lock`, as far as points `track` closest to the
    /// camera: the usual way for trees, grass and flames.
    LockedTrack,
    /// Points `track` at the camera and keeps `up` upright.
    TrackTo,
}

/// One of an object's or bone's own axes, as Blender names them.
#[derive(Deserialize, JsonSchema, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    #[serde(rename = "x")]
    X,
    #[serde(rename = "y")]
    Y,
    #[serde(rename = "z")]
    Z,
    #[serde(rename = "-x")]
    NegX,
    #[serde(rename = "-y")]
    NegY,
    #[serde(rename = "-z")]
    NegZ,
}

impl Axis {
    // Which line it lies along, whichever way it points.
    pub fn line(self) -> usize {
        match self {
            Self::X | Self::NegX => 0,
            Self::Y | Self::NegY => 1,
            Self::Z | Self::NegZ => 2,
        }
    }
}

/// Looking towards the mouse cursor. Where the character looks comes from
/// where the cursor is on screen: with the cursor on its eyes it looks at
/// the viewer, and the further from them the cursor is, the further aside
/// it looks. The head and neck go part of the way and the eyes cover the
/// rest. The head's angles are measured from the bone above the neck, with
/// the animation's own turn counted in, and the eyes' from the head. A
/// cursor the character can't turn to, it lets go of.
#[derive(Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Gaze {
    /// The eye bones, usually two. Gaze sets them outright while it is on,
    /// so an animation's own keys on them only show in a clip with
    /// `gaze = false`. May be left out: eyes can follow by `shape_keys`
    /// alone, and a head can follow without eyes.
    #[serde(default)]
    pub eyes: Vec<String>,
    #[serde(default)]
    pub eye_kind: EyeKind,
    /// The head bone. Without it, only the neck and eyes turn.
    pub head: Option<String>,
    /// The neck bone. Without it, the head does all of the turning.
    pub neck: Option<String>,
    /// How far the eye bones turn sideways, in degrees. Defaults to 30.
    pub eye_yaw_deg: Option<f32>,
    /// How far the eye bones turn up or down, in degrees. Defaults to 20.
    pub eye_pitch_deg: Option<f32>,
    /// How far the head itself turns sideways, in degrees. Together with the
    /// neck's, it is how far the head may point from the bone above the
    /// neck, whether an animation or gaze turned it there. Defaults to 50.
    pub head_yaw_deg: Option<f32>,
    /// How far the head itself turns up or down, in degrees. Defaults to 25.
    pub head_pitch_deg: Option<f32>,
    /// How far the neck turns sideways, in degrees. Defaults to 25.
    pub neck_yaw_deg: Option<f32>,
    /// How far the neck turns up or down, in degrees. Defaults to 15.
    pub neck_pitch_deg: Option<f32>,
    /// With both a head and a neck: the head's share of their turn, from 0
    /// to 1. The neck takes the rest, up to its limit. Defaults to 0.7.
    pub head_share: Option<f32>,
    /// How much of the way to where the character looks the head and neck
    /// go, from 0 to 1, leaving the rest to the eyes. At 0 the head only moves for what
    /// the eyes can't reach; at 1 it points straight there and the eyes stay
    /// centered. Defaults to 0.6. Without eyes the head goes all the way.
    pub head_turn: Option<f32>,
    /// Which way the character's face points in the rest pose, in Blender's
    /// world axes as exported: `[0, -1, 0]` faces Blender's front view.
    /// Rarely needed: it is worked out from where the eye bones sit from
    /// the head bone. Without those and without this, the character is
    /// taken to face Blender's front view. Only its horizontal part counts.
    pub front: Option<[f32; 3]>,
    /// Shape keys that follow the eyes: eyelids, or on a character without
    /// eye bones, the eyes themselves. Each is set in proportion to how far
    /// the character looks that way, reaching 1 at a full look. Any may be
    /// left out, and a skin without one ignores it.
    #[serde(default)]
    pub shape_keys: GazeShapeKeys,
}

/// What the eye bones turn. Defaults to `ball`.
#[derive(Deserialize, JsonSchema, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EyeKind {
    /// A round eyeball in its socket. It is aimed exactly, up to its limits.
    #[default]
    Ball,
    /// Anything else, like an iris that slides over a flat eye. Aimed, such
    /// a bone would shoot past, so it turns in proportion to how far aside
    /// the character looks instead, reaching its limits for a look about
    /// 35° aside.
    Drawn,
}

impl Gaze {
    /// `front` in glTF's axes, which are Bevy's: Blender's +Z up is +Y, its -Y
    /// front is +Z.
    pub fn front_gltf(&self) -> [f32; 3] {
        let [x, y, z] = self.front.unwrap_or([0.0, -1.0, 0.0]);
        [x, z, -y]
    }

    pub fn eye_limits_deg(&self) -> [f32; 2] {
        [self.eye_yaw_deg.unwrap_or(30.0), self.eye_pitch_deg.unwrap_or(20.0)]
    }

    pub fn head_limits_deg(&self) -> [f32; 2] {
        [self.head_yaw_deg.unwrap_or(50.0), self.head_pitch_deg.unwrap_or(25.0)]
    }

    pub fn neck_limits_deg(&self) -> [f32; 2] {
        [self.neck_yaw_deg.unwrap_or(25.0), self.neck_pitch_deg.unwrap_or(15.0)]
    }

    pub fn head_share(&self) -> f32 {
        self.head_share.unwrap_or(0.7).clamp(0.0, 1.0)
    }

    pub fn head_turn(&self) -> f32 {
        self.head_turn.unwrap_or(0.6).clamp(0.0, 1.0)
    }

    /// Every bone the section names.
    pub fn bones(&self) -> impl Iterator<Item = &str> {
        self.eyes.iter().map(String::as_str).chain(self.head.as_deref()).chain(self.neck.as_deref())
    }
}

/// Shape keys set as the eyes turn, by direction. Left and right are the
/// character's own, as in Blender's `.L` and `.R`.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GazeShapeKeys {
    pub left: Option<String>,
    pub right: Option<String>,
    pub up: Option<String>,
    pub down: Option<String>,
}

impl GazeShapeKeys {
    pub fn named(&self) -> impl Iterator<Item = &str> {
        [&self.left, &self.right, &self.up, &self.down].into_iter().flatten().map(String::as_str)
    }
}
