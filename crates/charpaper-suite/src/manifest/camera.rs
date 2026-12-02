use schemars::JsonSchema;
use serde::Deserialize;

/// Which camera the app starts with, and where the built-in orbit camera
/// starts. The user can switch cameras, and orbit and zoom the orbit camera.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    /// Camera active at start: a file name in `cameras/` without its
    /// extension, or `orbit` for the built-in orbit camera. Defaults to
    /// `orbit`.
    pub default: Option<String>,
    /// Whether the viewer can look through the orbit camera. Defaults to true.
    /// Off, only the suite's own cameras are offered, so it needs one, and the
    /// first starts unless `default` names another.
    pub orbit: Option<bool>,
    /// The point the orbit camera orbits around, as [x, y, z]. Y is up.
    pub focus: Option<[f32; 3]>,
    /// The orbit camera's distance from the focus point.
    pub radius: Option<f32>,
    /// Angle around the vertical axis, in degrees.
    pub yaw_deg: Option<f32>,
    /// Angle above the horizon, in degrees.
    pub pitch_deg: Option<f32>,
    /// Turns on depth of field for the orbit camera with this f-stop, as in
    /// Blender: lower blurs more. The point it orbits stays sharp.
    pub f_stop: Option<f32>,
}

/// One exported camera's lens, which glTF cannot carry. The Blender exporter
/// fills it in from the camera's Depth of Field settings.
#[derive(Deserialize, JsonSchema, Debug, Clone, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CameraEntry {
    /// Turns on depth of field with this f-stop, as in Blender: lower blurs
    /// more. Without it the whole image is sharp.
    pub f_stop: Option<f32>,
    /// What stays sharp, followed as it moves: the name of an object in the
    /// camera's file, or of a bone or object on the character. Used instead of
    /// `focus_distance` when found.
    pub focus_object: Option<String>,
    /// Distance in meters to what stays sharp, measured along the direction
    /// the camera looks. Defaults to 10.
    pub focus_distance: Option<f32>,
    /// Height of the camera's sensor in millimeters. With the field of view it
    /// sets the lens, and so how strong the blur is. Defaults to 18.66. To
    /// match Blender with Sensor Fit on Auto and a landscape image: its sensor
    /// size × image height ÷ image width.
    pub sensor_height_mm: Option<f32>,
}

impl CameraEntry {
    pub fn focus_distance(&self) -> f32 {
        self.focus_distance.unwrap_or(10.0)
    }

    pub fn sensor_height_mm(&self) -> f32 {
        self.sensor_height_mm.unwrap_or(18.66)
    }
}
