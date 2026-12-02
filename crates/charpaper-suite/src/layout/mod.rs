mod discovery;
mod resolution;
mod validation;

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::document::read_document_in;
use crate::error::SuiteError;
use crate::files::SuiteFiles;
use crate::look::Look;
use crate::manifest::Camera;
use crate::manifest::CameraEntry;
use crate::manifest::ClipMode;
use crate::manifest::EnvironmentEntry;
use crate::manifest::FacesCamera;
use crate::manifest::Gaze;
use crate::manifest::Hotspot;
use crate::manifest::MANIFEST_FILE;
use crate::manifest::Manifest;
use crate::manifest::Physics;
use crate::manifest::Post;
use crate::manifest::Timeline;
use crate::shape_keys::MeshShapeKeys;
use crate::shape_keys::shape_keys_of;

pub use discovery::discover;

pub const ORBIT_CAMERA: &str = "orbit";
const ENVIRONMENT_DIR: &str = "environment";
pub const SKYBOX_MAP: &str = "skybox.ktx2";
pub const DIFFUSE_MAP: &str = "diffuse.ktx2";
pub const SPECULAR_MAP: &str = "specular.ktx2";

#[derive(Debug, Clone)]
pub struct Suite {
    pub root: PathBuf,
    pub files: SuiteFiles,
    pub name: String,
    pub model: PathBuf,
    // No model file of its own, so `model` is the default skin's file, whose meshes are that
    // skin's and must not show twice.
    pub model_is_skin: bool,
    pub timeline: Timeline,
    pub clips: Vec<ClipFile>,
    pub default_clip: Option<String>,
    pub expressions: Vec<ExpressionFile>,
    pub skins: Vec<Skin>,
    pub default_skin: Option<String>,
    pub cameras: Vec<ExportedCamera>,
    pub default_camera: Option<String>,
    pub environments: Vec<Environment>,
    pub default_environment: Option<String>,
    pub luts: Vec<LutFile>,
    pub post: Post,
    pub camera: Camera,
    pub gaze: Option<Gaze>,
    pub hotspots: BTreeMap<String, Hotspot>,
    pub physics: Physics,
    // The character's: those of an environment are in its settings.
    pub faces_camera: Vec<FacesCamera>,
    // See-through materials to blend rather than dither, by name.
    pub blended: BTreeSet<String>,
}

// A clip is its .json, which every clip has, and the .glb beside it when it keys bones or
// objects.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipFile {
    pub name: String,
    pub json: PathBuf,
    pub glb: Option<PathBuf>,
    pub mode: ClipMode,
    pub label: Option<String>,
    pub gaze: bool,
    pub reaction_only: bool,
    pub cues: Vec<ClipCue>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExpressionFile {
    pub name: String,
    pub json: PathBuf,
    pub label: Option<String>,
}

// An environment's animated object or armature, by its object's name.
#[derive(Debug, Clone, PartialEq)]
pub struct Actor {
    pub name: String,
    pub clips: Vec<ClipFile>,
    /// The clip it plays by itself, if suite.toml picks one.
    pub default_clip: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipCue {
    pub at: f32,
    pub sound: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    pub name: String,
    pub file: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LutFile {
    pub name: String,
    pub file: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportedCamera {
    pub name: String,
    pub file: PathBuf,
    pub node: Option<String>,
    // The .json beside a .glb camera file that moves, the file being its clip's .glb. In a file
    // holding several cameras, it moves them all.
    pub clip: Option<PathBuf>,
    pub settings: CameraEntry,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Environment {
    pub name: String,
    pub scene: Option<PathBuf>,
    pub panorama: Option<PathBuf>,
    pub skybox: Option<PathBuf>,
    pub diffuse: Option<PathBuf>,
    pub specular: Option<PathBuf>,
    // In file-name order, which is the order they play in.
    pub music: Vec<PathBuf>,
    pub ambience: Option<PathBuf>,
    // GIFs that play on the scene's materials, keyed by the material each is named after.
    pub animated: BTreeMap<String, PathBuf>,
    pub actors: Vec<Actor>,
    // Its `actors` are moved out into `actors`, so these are only how it looks.
    pub settings: EnvironmentEntry,
}

impl Environment {
    pub fn folder(&self) -> PathBuf {
        Path::new(ENVIRONMENT_DIR).join(&self.name)
    }

    pub fn find_maps(&mut self, files: &SuiteFiles) {
        let folder = self.folder();
        let map = |file: &str| {
            let path = folder.join(file);
            files.is_file(&path).then_some(path)
        };
        (self.skybox, self.diffuse, self.specular) =
            (map(SKYBOX_MAP), map(DIFFUSE_MAP), map(SPECULAR_MAP));
    }

    pub fn needs_baking(&self) -> bool {
        self.panorama.is_some()
            && (self.skybox.is_none() || self.diffuse.is_none() || self.specular.is_none())
    }

    pub fn reflections(&self) -> Option<(&Path, &Path)> {
        Some((self.diffuse.as_deref()?, self.specular.as_deref()?))
    }

    pub fn sky(&self) -> Option<&Path> {
        self.skybox.as_deref().or(self.specular.as_deref())
    }
}

impl Suite {
    // Whether the viewer may look through the orbit camera. Off, default_camera is always set.
    pub fn orbit(&self) -> bool {
        self.camera.orbit.unwrap_or(true)
    }

    pub fn look(&self) -> Look {
        Look {
            post: self.post.clone(),
            environments: self
                .environments
                .iter()
                .filter(|e| e.settings != EnvironmentEntry::default())
                .map(|e| (e.name.clone(), e.settings.clone()))
                .collect(),
        }
    }

    /// Parses the suite manifest, opens its files and resolves its assets.
    pub fn load(root: impl AsRef<Path>) -> Result<Self, SuiteError> {
        let root = root.as_ref();
        let path = root.join(MANIFEST_FILE);
        let text = fs::read_to_string(&path)
            .map_err(|source| SuiteError::Io { path: path.clone(), source })?;
        let manifest: Manifest =
            toml::from_str(&text).map_err(|source| SuiteError::Manifest { path, source })?;
        Self::resolve(SuiteFiles::open(root)?, manifest)
    }

    /// Where a file would be on disk; a packed suite's files aren't there.
    pub fn absolute(&self, relative: &Path) -> PathBuf {
        self.root.join(relative)
    }

    pub fn read(&self, relative: &Path) -> Result<Vec<u8>, SuiteError> {
        self.files.read(relative)
    }

    /// The shape keys of each mesh in a .glb or .gltf of the suite, by node.
    pub fn shape_keys(&self, file: &Path) -> Result<Vec<MeshShapeKeys>, String> {
        shape_keys_of(&read_document_in(&self.files, file)?)
    }
}

/// What the settings panel calls a music track: its file name, less the `01 - ` the Blender
/// add-on puts in front to keep the playlist's order.
pub fn track_title(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let digits = stem.bytes().take_while(u8::is_ascii_digit).count();
    match stem[digits..].strip_prefix(" - ") {
        Some(title) if digits > 0 && !title.is_empty() => title.to_owned(),
        _ => stem,
    }
}
