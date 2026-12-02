use bevy::prelude::*;
use serde::Deserialize;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    // Behind the desktop icons.
    #[default]
    Wallpaper,
    // In an ordinary window.
    Windowed,
}

impl DisplayMode {
    pub const ALL: [Self; 2] = [Self::Wallpaper, Self::Windowed];
}

// The app itself rather than what it shows. A changed mode takes effect on the next start,
// which the app makes at once.
#[derive(Resource, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SystemSettings {
    pub mode: DisplayMode,
    // Whether each start asks GitHub for a newer stable version.
    pub check_for_updates: bool,
    // The version the viewer chose to skip. Any newer one is offered again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_version: Option<String>,
    // Takes effect on the next start, as the mode does.
    pub graphics_card: GraphicsCard,
}

impl Default for SystemSettings {
    fn default() -> Self {
        Self {
            mode: DisplayMode::default(),
            check_for_updates: true,
            skipped_version: None,
            graphics_card: GraphicsCard::default(),
        }
    }
}

// Which graphics card draws, on a computer with two, such as a laptop with one built into its
// processor and a faster one beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsCard {
    // The faster one, which uses more power.
    #[default]
    Fastest,
    // The one that uses less, often the one in the processor.
    PowerSaving,
}

impl GraphicsCard {
    pub const ALL: [Self; 2] = [Self::Fastest, Self::PowerSaving];
}

// How many graphics cards the computer has, once the renderer has counted them; 0 until then.
// The choice of card only shows with more than one.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphicsCards(pub usize);

/// Whether the app starts when the user signs in. Not in state.toml: the OS keeps it, and the
/// app reads it from there, so the panel agrees with the OS's own list of startup apps. None
/// where the app can't arrange it.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartAtLogin(pub Option<bool>);

/// Something the app opens for the viewer, outside itself: a folder in File Explorer, a page in
/// the browser.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRequest {
    // Where characters go: `characters` next to the executable.
    CharactersFolder,
    // The guide on where to get a character, or how to make one.
    CharacterGuide,
}

// The viewer paused the app, from the tray. Not saved: the next start plays as usual.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PausedByUser(pub bool);
