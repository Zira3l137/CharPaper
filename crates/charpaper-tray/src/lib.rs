#![warn(clippy::undocumented_unsafe_blocks)]

// The icon in the notification area, with its menu: a way to the app while windows cover the
// desktop and its panel. The tray runs on a thread of its own. The app hands it what the menu
// shows as a TrayMenu, and takes back what was picked as TrayActions.

#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

#[cfg(not(windows))]
pub use unsupported::Tray;
#[cfg(windows)]
pub use windows::Tray;

// Called on the tray's thread whenever something was picked, so a resting app looks at once.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

// Everything the menu shows, already in the viewer's language.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrayMenu {
    pub tooltip: String,
    pub paused: bool,
    pub muted: bool,
    // The stages some monitor shows. With one, its characters are listed straight under
    // Character; with more, under a submenu each.
    pub stages: Vec<TrayStage>,
    pub text: TrayText,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrayText {
    pub pause: String,
    pub resume: String,
    pub mute: String,
    pub character: String,
    pub no_characters: String,
    pub open_folder: String,
    pub quit: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrayStage {
    // The app's own number for it, handed back in ShowCharacter.
    pub id: u32,
    pub name: String,
    // Folder names, as the panel's tiles show them.
    pub characters: Vec<String>,
    pub shown: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    TogglePause,
    ToggleMute,
    ShowCharacter { stage: u32, character: String },
    OpenCharactersFolder,
    Quit,
}

const SHOW: &str = "show:";

// A menu item's id says what it does, so a click is answered without looking anything up.
#[cfg_attr(not(windows), allow(dead_code))]
impl TrayAction {
    fn id(&self) -> String {
        match self {
            Self::TogglePause => "pause".into(),
            Self::ToggleMute => "mute".into(),
            Self::ShowCharacter { stage, character } => format!("{SHOW}{stage}:{character}"),
            Self::OpenCharactersFolder => "folder".into(),
            Self::Quit => "quit".into(),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "pause" => Self::TogglePause,
            "mute" => Self::ToggleMute,
            "folder" => Self::OpenCharactersFolder,
            "quit" => Self::Quit,
            _ => {
                // A folder name can hold a colon, so only the first one ends the stage.
                let (stage, character) = id.strip_prefix(SHOW)?.split_once(':')?;
                Self::ShowCharacter { stage: stage.parse().ok()?, character: character.into() }
            }
        })
    }
}

// An `&` in menu text marks the next letter as the item's shortcut, so a name's own is doubled.
#[cfg_attr(not(windows), allow(dead_code))]
fn menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_survives_its_id() {
        let actions = [
            TrayAction::TogglePause,
            TrayAction::ToggleMute,
            TrayAction::ShowCharacter { stage: 2, character: "Aki: summer".into() },
            TrayAction::OpenCharactersFolder,
            TrayAction::Quit,
        ];
        for action in actions {
            assert_eq!(TrayAction::from_id(&action.id()), Some(action));
        }
    }

    #[test]
    fn an_unknown_id_is_no_action() {
        assert_eq!(TrayAction::from_id("show:x:Aki"), None);
        assert_eq!(TrayAction::from_id("show:1"), None);
        assert_eq!(TrayAction::from_id("other"), None);
    }

    #[test]
    fn an_ampersand_stays_one() {
        assert_eq!(menu_text("Rock & Roll"), "Rock && Roll");
    }
}
