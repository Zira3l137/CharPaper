use std::collections::BTreeMap;
use std::collections::BTreeSet;

use bevy::prelude::*;
use charpaper_settings::Picks;
use charpaper_suite::ORBIT_CAMERA;

use crate::camera::ShownOrbit;

// What the viewer asked for on a stage. Systems compare it with what is shown and catch up,
// so writing here is how the UI switches things.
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

    pub(crate) fn from_remembered(value: Option<String>) -> Self {
        match value {
            None => Self::Unset,
            Some(name) if name == ORBIT_CAMERA => Self::Orbit,
            Some(name) => Self::Exported(name),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpressionChoice {
    Neutral,
    Named(String),
}

impl ExpressionChoice {
    pub(crate) fn from_remembered(name: String) -> Self {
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

pub(crate) fn prefer(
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
