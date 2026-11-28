use std::fs;
use std::path::PathBuf;

use bevy::prelude::*;
use charpaper_settings::OpenRequest;
use charpaper_update::REPOSITORY;

use crate::wallpaper::platform;

// Opens what the panel or the tray asks for, outside the app.
pub struct OpenPlugin {
    pub characters_dir: PathBuf,
}

#[derive(Resource)]
struct CharactersDir(PathBuf);

impl Plugin for OpenPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<OpenRequest>()
            .insert_resource(CharactersDir(self.characters_dir.clone()))
            .add_systems(Update, open_requested);
    }
}

fn open_requested(mut requests: MessageReader<OpenRequest>, characters: Res<CharactersDir>) {
    for request in requests.read() {
        match request {
            // Made if it's missing, so there is a folder to open and to put a character in.
            OpenRequest::CharactersFolder => {
                if let Err(err) = fs::create_dir_all(&characters.0) {
                    warn!("cannot make {}: {err}", characters.0.display());
                }
                platform::open(&characters.0.to_string_lossy());
            }
            OpenRequest::CharacterGuide => platform::open(&format!(
                "https://github.com/{REPOSITORY}/blob/main/docs/using.md#getting-started"
            )),
        }
    }
}
