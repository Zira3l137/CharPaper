use std::collections::BTreeMap;
use std::collections::BTreeSet;

use bevy::prelude::*;
use charpaper_suite::LookEdits;
use serde::Deserialize;
use serde::Serialize;

use crate::render::Graphics;
use crate::screen::StageId;

// What a stage keeps between runs, and while none of its monitors is connected.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct StageSeed {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suite: Option<String>,
    pub gaze: GazeSettings,
    pub view: ViewSettings,
    pub music: MusicSettings,
    pub physics: PhysicsSettings,
    // The picks per suite, by the suite's folder.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub suites: BTreeMap<String, Picks>,
    // The edits to each suite's look, by the suite's folder.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<String, LookEdits>,
    pub graphics: Graphics,
}

// Every stage's seed, filled from state.toml and brought up to date as a stage goes away.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(transparent)]
pub struct StageSeeds(pub BTreeMap<StageId, StageSeed>);

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GazeSettings {
    pub follow_cursor: bool,
    // Whether the suite's hotspots react to clicks and the cursor resting on them.
    pub reactions: bool,
    // How readily the character turns for the cursor: 1 is as its author set it up.
    pub strength: f32,
}

impl GazeSettings {
    pub const WEAKEST: f32 = 0.25;
    pub const STRONGEST: f32 = 2.0;

    // Clamped, in case state.toml was edited by hand.
    pub fn strength(&self) -> f32 {
        self.strength.clamp(Self::WEAKEST, Self::STRONGEST)
    }
}

// How the suite's spring chains move: hair, clothes and tails swinging on their own.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhysicsSettings {
    pub enabled: bool,
    // Chains keep off the body's own mesh, read from the worn skin's file, instead of off the
    // capsules around its bones.
    pub high_quality: bool,
    // The environment's wind blows them.
    pub wind: bool,
    // The pointer moving over them pushes them aside.
    pub cursor: bool,
}

impl Default for PhysicsSettings {
    fn default() -> Self {
        Self { enabled: true, high_quality: false, wind: true, cursor: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrbitPose {
    pub focus: [f32; 3],
    pub radius: f32,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewSettings {
    pub locked: bool,
    // The camera leans a little towards the cursor.
    pub parallax: bool,
    pub parallax_strength: f32,
}

impl ViewSettings {
    pub const WEAKEST: f32 = 0.25;
    pub const STRONGEST: f32 = 2.0;

    pub fn parallax_strength(&self) -> f32 {
        self.parallax_strength.clamp(Self::WEAKEST, Self::STRONGEST)
    }
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self { locked: false, parallax: false, parallax_strength: 1.0 }
    }
}

impl Default for GazeSettings {
    fn default() -> Self {
        Self { follow_cursor: true, reactions: true, strength: 1.0 }
    }
}

// What the viewer picked in one suite on a stage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picks {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animation: Option<String>,
    // ORBIT_CAMERA for the orbit camera, so None can mean "no preference".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orbit: Option<OrbitPose>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden: BTreeMap<String, BTreeSet<String>>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub expressions: BTreeMap<String, String>,
}

impl Picks {
    // An unset choice keeps the older value: the scene fills choices in over several
    // frames, and a gap must not erase what was remembered.
    pub fn merge(&mut self, newer: Picks) {
        let keep = |new: Option<String>, old: &mut Option<String>| *old = new.or(old.take());
        keep(newer.skin, &mut self.skin);
        keep(newer.animation, &mut self.animation);
        keep(newer.camera, &mut self.camera);
        keep(newer.environment, &mut self.environment);
        self.hidden.extend(newer.hidden);
        self.expressions.extend(newer.expressions);
        self.orbit = newer.orbit.or(self.orbit);
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicSettings {
    pub paused: bool,
    pub order: MusicOrder,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicOrder {
    #[default]
    InOrder,
    Shuffle,
    RepeatOne,
}

impl MusicOrder {
    pub const ALL: [Self; 3] = [Self::InOrder, Self::Shuffle, Self::RepeatOne];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_picks_keep_older_choices() {
        let original = r#"
skin = "formal"
animation = "idle"
camera = "closeup"
environment = "room"
[expressions]
formal = "smile"
casual = "blink"
"#;
        let mut remembered: Picks = toml::from_str(original).unwrap();
        remembered.merge(Picks { environment: Some("garden".into()), ..Default::default() });
        assert_eq!(remembered.skin.as_deref(), Some("formal"));
        assert_eq!(remembered.animation.as_deref(), Some("idle"));
        assert_eq!(remembered.camera.as_deref(), Some("closeup"));
        assert_eq!(remembered.environment.as_deref(), Some("garden"));
        assert_eq!(remembered.expressions["formal"], "smile");
    }

    #[test]
    fn orbit_and_neutral_are_explicit_in_the_saved_format() {
        let mut remembered = Picks {
            camera: Some("closeup".into()),
            expressions: BTreeMap::from([
                ("formal".into(), "smile".into()),
                ("casual".into(), "blink".into()),
            ]),
            ..Default::default()
        };
        let explicit: Picks =
            toml::from_str("camera = \"orbit\"\n[expressions]\nformal = \"\"").unwrap();
        remembered.merge(explicit);
        assert_eq!(remembered.camera.as_deref(), Some("orbit"));
        assert_eq!(remembered.expressions["formal"], "");
        assert_eq!(remembered.expressions["casual"], "blink");
        let text = toml::to_string(&remembered).unwrap();
        assert_eq!(toml::from_str::<Picks>(&text).unwrap(), remembered);
    }
}
