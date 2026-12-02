use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

use super::animation::ClipEntry;
use super::character::FacesCamera;
use super::post::BackgroundBlur;

/// One animated object or armature of an environment.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ActorEntry {
    /// The clip it plays by itself: one of its `timeline` or `hold` clips.
    /// Defaults to its first `timeline` clip by name, else its first `hold`
    /// one.
    pub default_clip: Option<String>,
    /// Settings for its clips, keyed by clip name: a file name in its
    /// `clips/<actor>/` folder without its extension.
    #[serde(default)]
    pub clips: BTreeMap<String, ClipEntry>,
}

/// What surrounds the character.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentSection {
    /// Environment shown at start. Defaults to the first in name order.
    pub default: Option<String>,
}

/// One environment's settings. Its lights come from its own `.glb`; these
/// only adjust how the scene is shown while it is.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentEntry {
    /// How bright the sky is and how strongly it lights the scene, as the
    /// Strength of the Background node in Blender's World: 1 shows the
    /// panorama as it is. Defaults to 1.
    pub sky_strength: Option<f32>,
    /// Older suites' sky brightness in cd/m², 1000 for a strength of 1. Read
    /// only without `sky_strength`.
    pub brightness: Option<f32>,
    /// Whether the environment's lights cast shadows. glTF cannot say, so it
    /// is set here. Defaults to true.
    pub shadows: Option<bool>,
    /// Whether the environment's sun shines from its sky's sun, the sky's
    /// brightest spot, turning as the sky is turned, so that its light and
    /// shadows match the sun in the background. A sky only has a sun when
    /// that spot stands far out from the rest: not an overcast one, nor one
    /// whose brightest spot is below the horizon. With several suns, the
    /// brightest follows. Defaults to true.
    pub sun_follows_sky: Option<bool>,
    /// Exposure compensation in EV stops while this environment is shown,
    /// replacing `post.exposure`. A sunlit scene needs far less than a room.
    pub exposure: Option<f32>,
    /// Turns the sky, and the light it casts, around the vertical axis, in
    /// degrees, as the Z Rotation of a Point-type Mapping node turns Blender's
    /// Environment Texture. Defaults to 0.
    pub sky_rotation_deg: Option<f32>,
    /// How bright the sky looks behind the scene, as a share of how brightly
    /// it lights it: 0 hides it, 1 shows it as it is. Like Blender's Light
    /// Path trick, it leaves the lighting alone. Defaults to 1.
    pub background: Option<f32>,
    /// How blurred the sky looks behind the scene, from 0, sharp, to 1, as
    /// if a lens were focused close: about what a Principled BSDF of
    /// Roughness 0.5 reflects. The lighting stays as it is. Defaults to 0.
    pub background_blur: Option<BackgroundBlur>,
    /// Boxes of fog, keyed by the name of their object in the environment's
    /// file: in Blender, usually a cube with a Principled Volume material. The
    /// fog fills the object's bounding box, or the 2 m cube Blender draws for
    /// an empty, and moves, turns and scales with it. The sky lights fog
    /// evenly; lights also cast light shafts through it.
    #[serde(default)]
    pub fog: BTreeMap<String, Fog>,
    /// Lights that do not light the fog, by object name, like a Blender light
    /// whose Volume Scatter is 0. Every other light does. A sun only lights
    /// fog while it casts shadows.
    #[serde(default)]
    pub no_volume_scatter: Vec<String>,
    /// Lights and objects that cast no shadows, by object name, like a Blender
    /// light whose Shadow is off or an object whose Visibility > Ray
    /// Visibility > Shadow is. Every other light does while `shadows` is on.
    /// A light without shadows costs far less: a point light draws the scene
    /// six times a frame for its shadows. A sun without shadows doesn't light
    /// fog. An object left out of shadows is drawn into none of them, and an
    /// animated one no longer makes lamps draw their shadows again.
    #[serde(default)]
    pub no_shadows: Vec<String>,
    /// What glTF can't carry of the environment's lights, keyed by object
    /// name.
    #[serde(default)]
    pub lights: BTreeMap<String, Light>,
    /// Settings for the environment's animated objects and armatures, keyed by
    /// object name. Each one's clips are the files in the environment's
    /// `clips/<name>/` folder.
    #[serde(default)]
    pub actors: BTreeMap<String, ActorEntry>,
    /// Wind that blows the character's physics chains while this
    /// environment shows, as a Wind force field in Blender would.
    pub wind: Option<Wind>,
    /// The environment's objects and bones that turn towards the camera.
    /// The add-on writes them from its constraints.
    #[serde(default)]
    pub faces_camera: Vec<FacesCamera>,
    /// Materials whose meshes show the scene reflected, tinted by their base
    /// color, while the viewer has Mirrors on, and aren't drawn while it's
    /// off. By material name. A mirror's mesh must be flat, lying along two of
    /// its object's axes. The add-on writes them from the CharPaper Surface's
    /// Mirror.
    #[serde(default)]
    pub mirrors: Vec<String>,
}

/// Wind on the character's physics chains. Gusts roll along with it, so
/// what's close together sways together.
#[derive(Deserialize, JsonSchema, Debug, Clone, Copy, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Wind {
    /// The way it blows, in the app's space, glTF's, with +Y up. Its length
    /// doesn't matter.
    pub direction: [f32; 3],
    /// How hard it pushes, as an acceleration in m/s², as gravity pulls at
    /// 9.81: about 2 stirs hair, 10 blows it out sideways.
    #[schemars(range(min = 0.0))]
    pub strength: f32,
    /// How much it comes and goes: 0 blows steadily, 1 drops to calm and
    /// rises to twice as strong. Defaults to 0.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub gusts: Option<f32>,
}

/// A light's settings beyond glTF's.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// The size of a point or spot light's bulb, in meters, as Blender's
    /// Radius: it widens and softens the light's reflections. Its shadows stay
    /// sharp. Defaults to 0, a point.
    pub radius: Option<f32>,
}

/// A box of fog, set up like Blender's Principled Volume. Colors are linear,
/// as the node shows them.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fog {
    /// The color light takes on as the fog scatters it. Defaults to
    /// [0.5, 0.5, 0.5].
    pub color: Option<[f32; 3]>,
    /// How thick the fog is. Defaults to 1.
    pub density: Option<f32>,
    /// From -1 to 1. Above 0, light keeps going the way it was heading, so
    /// the fog glows most when looking towards a light. Defaults to 0.
    pub anisotropy: Option<f32>,
    /// The fog absorbs the light this color lacks. Defaults to black.
    pub absorption_color: Option<[f32; 3]>,
    /// Varies how thick the fog is from place to place, as a Noise Texture
    /// feeding Density does. density then scales what it gives.
    pub noise: Option<FogNoise>,
}

/// Blender's Noise Texture in fBM mode, and what the nodes between it and
/// Density make of it.
#[derive(Deserialize, JsonSchema, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FogNoise {
    /// Three rows of the affine matrix from the fog box's own space, the cube
    /// from -0.5 to 0.5 with Y up, to the noise's coordinates, its Scale
    /// included.
    pub transform: [[f32; 4]; 3],
    /// How far the noise's coordinates move each second, as an animated
    /// Mapping node's Location moves them. Defaults to none.
    pub drift: Option<[f32; 3]>,
    /// Octaves past the first; the app stops at 3. Defaults to 2.
    pub detail: Option<f32>,
    /// How much each octave counts next to the one before. Defaults to 0.5.
    pub roughness: Option<f32>,
    /// How much finer each octave is than the one before. Defaults to 2.
    pub lacunarity: Option<f32>,
    /// Keeps the noise between 0 and 1. Defaults to true.
    pub normalize: Option<bool>,
    /// The fog's density at evenly spaced noise values from 0 to 1, in place
    /// of density; at least two.
    pub density: Vec<f32>,
}

// What older suites' `brightness` was per unit of strength.
const LEGACY_BRIGHTNESS_PER_STRENGTH: f32 = 1000.0;

impl EnvironmentEntry {
    /// `sky_strength`, or what an older suite's `brightness` stands for.
    pub fn strength(&self) -> Option<f32> {
        self.sky_strength.or(self.brightness.map(legacy_strength))
    }
}

pub(crate) fn legacy_strength(brightness: f32) -> f32 {
    brightness / LEGACY_BRIGHTNESS_PER_STRENGTH
}
