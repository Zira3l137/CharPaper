use std::collections::BTreeMap;
use std::collections::BTreeSet;

use bevy::prelude::*;
use charpaper_settings::Picks;
use charpaper_suite::ORBIT_CAMERA;
use charpaper_suite::Suite;

use crate::camera::ShownOrbit;

/// What the viewer asked for on a stage. Systems compare it with what is shown and catch up,
/// so writing here is how the UI switches things.
#[derive(Component, Default, Debug)]
pub struct CharacterState {
    pub suite: Option<String>,
    pub skin: Option<String>,
    pub animation: Option<String>,
    pub camera: CameraChoice,
    pub environment: Option<String>,
    pub hidden: BTreeMap<String, BTreeSet<String>>,
    pub expressions: BTreeMap<String, ExpressionChoice>,
}

impl CharacterState {
    pub(crate) fn restore_character(&mut self, suite: &Suite, picks: Picks) {
        self.hidden = picks.hidden;
        self.expressions = picks
            .expressions
            .into_iter()
            .map(|(skin, name)| (skin, ExpressionChoice::from_remembered(name)))
            .collect();
        self.skin = prefer(
            picks.skin,
            |name| suite.skins.iter().any(|skin| skin.name == name),
            suite.default_skin.clone(),
        );
    }

    pub(crate) fn restore_environment(&mut self, suite: &Suite, remembered: Option<String>) {
        self.environment = prefer(
            remembered,
            |name| suite.environments.iter().any(|environment| environment.name == name),
            suite.default_environment.clone(),
        );
    }

    pub(crate) fn restore_animation(
        &mut self,
        suite: &Suite,
        remembered: Option<String>,
        offered: impl Fn(&str) -> bool,
    ) {
        self.animation = prefer(remembered, offered, suite.default_clip.clone());
    }

    pub(crate) fn restore_camera(&mut self, suite: &Suite, remembered: Option<String>) {
        self.camera = CameraChoice::restored(
            remembered,
            suite.orbit(),
            suite.default_camera.clone(),
            |name| suite.cameras.iter().any(|camera| camera.name == name),
        );
    }

    pub fn expression(&self) -> Option<&str> {
        match self.expression_choice() {
            ExpressionChoice::Neutral => None,
            ExpressionChoice::Named(name) => Some(name),
        }
    }

    pub fn expression_choice(&self) -> &ExpressionChoice {
        self.skin
            .as_ref()
            .and_then(|skin| self.expressions.get(skin))
            .unwrap_or(&ExpressionChoice::Neutral)
    }

    pub fn set_expression(&mut self, choice: ExpressionChoice) {
        if let Some(skin) = &self.skin {
            self.expressions.insert(skin.clone(), choice);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CameraChoice {
    /// The suite's camera choice has yet to be initialized.
    #[default]
    Unset,
    Orbit,
    Exported(String),
}

impl CameraChoice {
    pub fn exported(&self) -> Option<&str> {
        match self {
            Self::Exported(name) => Some(name),
            Self::Orbit | Self::Unset => None,
        }
    }

    fn remembered(&self) -> Option<String> {
        match self {
            Self::Unset => None,
            Self::Orbit => Some(ORBIT_CAMERA.into()),
            Self::Exported(name) => Some(name.clone()),
        }
    }

    fn from_remembered(value: Option<String>) -> Self {
        match value {
            None => Self::Unset,
            Some(name) if name == ORBIT_CAMERA => Self::Orbit,
            Some(name) => Self::Exported(name),
        }
    }

    fn restored(
        remembered: Option<String>,
        orbit_allowed: bool,
        default: Option<String>,
        offered: impl Fn(&str) -> bool,
    ) -> Self {
        let exported = match Self::from_remembered(remembered) {
            Self::Orbit if orbit_allowed => return Self::Orbit,
            Self::Exported(name) => Some(name),
            Self::Unset | Self::Orbit => None,
        };
        prefer(exported, offered, default).map_or(Self::Orbit, Self::Exported)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpressionChoice {
    Neutral,
    Named(String),
}

impl ExpressionChoice {
    fn from_remembered(name: String) -> Self {
        if name.is_empty() { Self::Neutral } else { Self::Named(name) }
    }

    fn remembered(&self) -> String {
        match self {
            Self::Neutral => String::new(),
            Self::Named(name) => name.clone(),
        }
    }
}

// What a stage remembers of its picks in a suite, for when it comes back to that suite.
pub(crate) fn picks_of(state: &CharacterState, orbit: &ShownOrbit) -> Picks {
    Picks {
        skin: state.skin.clone(),
        animation: state.animation.clone(),
        camera: state.camera.remembered(),
        environment: state.environment.clone(),
        hidden: state.hidden.clone(),
        expressions: state
            .expressions
            .iter()
            .map(|(skin, expression)| (skin.clone(), expression.remembered()))
            .collect(),
        orbit: orbit.0,
    }
}

fn prefer(
    remembered: Option<String>,
    offered: impl Fn(&str) -> bool,
    default: Option<String>,
) -> Option<String> {
    match remembered {
        Some(pick) if offered(&pick) => Some(pick),
        Some(pick) => {
            debug!("remembered choice {pick:?} is no longer offered; using the default");
            default
        }
        None => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_distinguishes_unset_from_orbit_and_keeps_neutral() {
        let mut state = CharacterState { skin: Some("formal".into()), ..default() };
        assert_eq!(picks_of(&state, &ShownOrbit(None)).camera, None);
        assert!(picks_of(&state, &ShownOrbit(None)).expressions.is_empty());
        state.camera = CameraChoice::Orbit;
        state.set_expression(ExpressionChoice::Neutral);
        let saved = picks_of(&state, &ShownOrbit(None));
        assert_eq!(saved.camera.as_deref(), Some(ORBIT_CAMERA));
        assert_eq!(saved.expressions.get("formal").map(String::as_str), Some(""));
    }

    #[test]
    fn restored_camera_respects_the_suite_default_and_orbit_permission() {
        let restore = |saved: Option<&str>, orbit_allowed| {
            CameraChoice::restored(
                saved.map(str::to_string),
                orbit_allowed,
                Some("wide".into()),
                |name| name == "closeup" || name == "wide",
            )
        };
        assert_eq!(restore(None, true), CameraChoice::Exported("wide".into()));
        assert_eq!(restore(Some("closeup"), true), CameraChoice::Exported("closeup".into()));
        assert_eq!(restore(Some("missing"), true), CameraChoice::Exported("wide".into()));
        assert_eq!(restore(Some(ORBIT_CAMERA), true), CameraChoice::Orbit);
        assert_eq!(restore(Some(ORBIT_CAMERA), false), CameraChoice::Exported("wide".into()));
    }

    #[test]
    fn an_unavailable_choice_returns_to_the_suite_default() {
        let offered = |name: &str| name == "available";
        assert_eq!(
            prefer(Some("available".into()), offered, Some("default".into())).as_deref(),
            Some("available")
        );
        for remembered in [None, Some("removed".into())] {
            assert_eq!(
                prefer(remembered, offered, Some("default".into())).as_deref(),
                Some("default")
            );
        }
        assert_eq!(prefer(Some("removed".into()), offered, None), None);
    }
}
