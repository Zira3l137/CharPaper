use bevy::prelude::*;
use serde::Deserialize;
use serde::Serialize;

use crate::screen::StageId;

// From 0 (silent) to 1 (as loud as the file).
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Volumes {
    pub master: f32,
    pub music: f32,
    pub ambience: f32,
    pub character: f32,
    // Silences everything and keeps the volumes as they are, for when it's on again.
    pub muted: bool,
}

// Quiet at first: a wallpaper that suddenly plays loud sound is unwelcome.
impl Default for Volumes {
    fn default() -> Self {
        Self { master: 0.25, music: 1.0, ambience: 1.0, character: 1.0, muted: false }
    }
}

/// Which stage is heard, and when the app keeps quiet.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hearing {
    // The stage under the cursor is heard, and the sound moves with it.
    pub follow_cursor: bool,
    // Otherwise this one. While no monitor shows it, the first stage one does show stands in.
    pub stage: StageId,
    // Fades out while another app makes sound, and comes back once it stops.
    pub quiet_for_others: bool,
}

impl Default for Hearing {
    fn default() -> Self {
        Self { follow_cursor: false, stage: StageId::FIRST, quiet_for_others: true }
    }
}
