use bevy::prelude::*;

/// Where updating the app stands, for the panel. Not in state.toml: each run checks anew.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    // Nothing newer found, not yet checked, or not checking at all.
    #[default]
    Idle,
    Available {
        version: String,
    },
    // Bytes so far and in all. The total is 0 until the download has started.
    Downloading {
        version: String,
        done: u64,
        total: u64,
    },
    // The download or its checksum failed, and can be tried again.
    Failed {
        version: String,
        reason: String,
    },
    // Downloaded; the app is quitting to install it and start again.
    Installing {
        version: String,
    },
}

// The panel's own look for a newer version, apart from what it found, which is UpdateStatus.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateCheck {
    // Debug builds, the benchmark, and systems releases carry no build for.
    #[default]
    Unavailable,
    Ready,
    Checking,
    // Nothing newer than the running version at the last look.
    Latest,
    // GitHub couldn't be reached or read at the last look.
    Failed,
}

// What changed in each version since the running one, up to the one on offer, newest first.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct Changelog(pub Vec<VersionNotes>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionNotes {
    pub version: String,
    // Each section's title, in English as the release notes have it, and its changes.
    pub sections: Vec<(String, Vec<String>)>,
}

/// What the panel asks of the updater. All but Check are about the version it offers.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateAction {
    // Look for a newer version now, skipped or not, and install it if there is one.
    Check,
    // Download it, then restart into it. Also tries a failed download again.
    Install,
    // Stop offering it. A newer version is offered again.
    Skip,
    // Its page on GitHub, with what changed.
    OpenPage,
}
