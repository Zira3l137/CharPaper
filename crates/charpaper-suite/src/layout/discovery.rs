use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

use gltf::Document;
use tracing::debug;
use tracing::warn;

use crate::document::read_document_in;
use crate::error::SuiteError;
use crate::files::SuiteFiles;
use crate::manifest::CameraEntry;
use crate::manifest::MANIFEST_FILE;

use super::{ENVIRONMENT_DIR, Environment, ExportedCamera};

const CAMERAS_DIR: &str = "cameras";
const MUSIC_DIR: &str = "music";
const AMBIENCE_FILE: &str = "ambience.ogg";
const SOUND_EXTENSIONS: &[&str] = &["ogg"];
const ANIMATED_DIR: &str = "animated";

/// Whether each one loads is left to Suite::load, so one broken suite can't hide the others.
pub fn discover(dir: impl AsRef<Path>) -> Result<Vec<PathBuf>, SuiteError> {
    let dir = dir.as_ref();
    let mut found: Vec<PathBuf> =
        read_dir(dir)?.into_iter().filter(|path| path.join(MANIFEST_FILE).is_file()).collect();
    found.sort();
    Ok(found)
}

pub(super) fn discover_cameras(files: &SuiteFiles) -> Result<Vec<ExportedCamera>, SuiteError> {
    let mut cameras: Vec<ExportedCamera> = Vec::new();
    for (name, file) in named_files(files, CAMERAS_DIR, "camera")? {
        // An unreadable file stays one camera here; the app reports it when it loads the file.
        let found = read_document_in(files, &file).map(|d| camera_nodes(&d)).unwrap_or_default();
        let json = file.with_extension("json");
        let clip = (has_extension(&file, &["glb"]) && files.is_file(&json)).then_some(json);
        if found.len() <= 1 {
            cameras.push(ExportedCamera {
                name,
                file,
                node: None,
                clip,
                settings: CameraEntry::default(),
            });
            continue;
        }
        for node in found {
            let camera = ExportedCamera {
                name: node.clone(),
                file: file.clone(),
                node: Some(node),
                clip: clip.clone(),
                settings: CameraEntry::default(),
            };
            cameras.push(camera);
        }
    }

    cameras.sort_by(|a, b| a.name.cmp(&b.name));
    if let Some(pair) = cameras.windows(2).find(|pair| pair[0].name == pair[1].name) {
        return Err(SuiteError::DuplicateCamera {
            name: pair[0].name.clone(),
            files: format!("{}, {}", pair[0].file.display(), pair[1].file.display()),
        });
    }

    Ok(cameras)
}

fn camera_nodes(doc: &Document) -> Vec<String> {
    doc.nodes()
        .filter(|node| node.camera().is_some())
        .map(|node| node.name().map_or_else(|| format!("GltfNode{}", node.index()), str::to_string))
        .collect()
}

// A folder only counts if it holds a map or a panorama, or shares a scene file's name. A
// .gltf's own texture folder is neither.
pub(super) fn discover_environments(
    files: &SuiteFiles,
) -> Result<BTreeMap<String, Environment>, SuiteError> {
    let mut found: BTreeMap<String, Environment> =
        named_files(files, ENVIRONMENT_DIR, "environment")?
            .into_iter()
            .map(|(name, scene)| {
                let environment =
                    Environment { name: name.clone(), scene: Some(scene), ..Default::default() };
                (name, environment)
            })
            .collect();

    for name in files.folders_in(Path::new(ENVIRONMENT_DIR))? {
        let mut candidate = Environment { name: name.clone(), ..Default::default() };
        candidate.find_maps(files);
        candidate.find_sounds(files)?;
        candidate.find_animated(files)?;
        let relative = candidate.folder();
        let mut panoramas: Vec<PathBuf> = files
            .files_in(&relative)?
            .into_iter()
            .filter(|p| has_extension(p, &["hdr", "exr"]))
            .collect();
        if panoramas.len() > 1 {
            let names: Vec<String> = panoramas.iter().map(|p| p.display().to_string()).collect();
            return Err(SuiteError::SeveralPanoramas { folder: relative, found: names.join(", ") });
        }
        candidate.panorama = panoramas.pop();
        let has_content = candidate.panorama.is_some()
            || candidate.skybox.is_some()
            || candidate.diffuse.is_some()
            || candidate.specular.is_some();
        if !has_content && !found.contains_key(&name) {
            continue;
        }
        // The app bakes maps into the suite folder, and a pack can't take them: the add-on bakes
        // them before it packs.
        if files.is_packed() && candidate.panorama.is_some() && candidate.needs_baking() {
            warn!(
                "environment {name:?} has a panorama but not all its sky maps in suite.chr, so \
                 it shows without a sky; export it again"
            );
            candidate.panorama = None;
        }
        let environment = found.entry(name.clone()).or_insert_with(|| candidate.clone());
        environment.panorama = candidate.panorama;
        environment.skybox = candidate.skybox;
        environment.diffuse = candidate.diffuse;
        environment.specular = candidate.specular;
        environment.music = candidate.music;
        environment.ambience = candidate.ambience;
        environment.animated = candidate.animated;
        debug!("environment {name:?}: folder found");
    }

    Ok(found)
}

impl Environment {
    fn find_sounds(&mut self, files: &SuiteFiles) -> Result<(), SuiteError> {
        let folder = self.folder();
        let ambience = folder.join(AMBIENCE_FILE);
        self.ambience = files.is_file(&ambience).then_some(ambience);
        self.music = files
            .files_in(&folder.join(MUSIC_DIR))?
            .into_iter()
            .filter(|p| has_extension(p, SOUND_EXTENSIONS))
            .collect();
        Ok(())
    }

    fn find_animated(&mut self, files: &SuiteFiles) -> Result<(), SuiteError> {
        let folder = self.folder().join(ANIMATED_DIR);
        self.animated = files
            .files_in(&folder)?
            .into_iter()
            .filter(|p| has_extension(p, &["gif"]))
            .map(|p| (p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), p))
            .collect();
        Ok(())
    }
}

pub(super) fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

pub(super) fn named_files(
    files: &SuiteFiles,
    dir: &str,
    kind: &'static str,
) -> Result<Vec<(String, PathBuf)>, SuiteError> {
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    for file in files.files_in(Path::new(dir))?.into_iter().filter(|p| is_gltf(p)) {
        let name = stem(&file);
        if found.contains_key(&name) {
            return Err(SuiteError::DuplicateName { kind, name });
        }
        debug!("discovered {kind} {name:?}");
        found.insert(name, file);
    }
    Ok(found.into_iter().collect())
}

// Rejects anything that could reach outside the suite folder.
fn relative(path: &Path) -> Result<PathBuf, SuiteError> {
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return Err(SuiteError::UnsafePath(path.to_path_buf())),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(SuiteError::UnsafePath(path.to_path_buf()));
    }
    Ok(clean)
}

pub(super) fn existing(files: &SuiteFiles, path: &Path) -> Result<PathBuf, SuiteError> {
    let clean = relative(path)?;
    if files.is_file(&clean) { Ok(clean) } else { Err(SuiteError::Missing(clean)) }
}

pub(super) fn sole(
    files: &SuiteFiles,
    dir: &str,
    place: &'static str,
    wanted: impl Fn(&Path) -> bool,
) -> Result<Option<PathBuf>, SuiteError> {
    let mut found: Vec<PathBuf> =
        files.files_in(Path::new(dir))?.into_iter().filter(|p| wanted(p)).collect();
    match found.len() {
        0 | 1 => Ok(found.pop()),
        _ => {
            let names: Vec<String> = found.iter().map(|p| p.display().to_string()).collect();
            Err(SuiteError::Ambiguous { place, found: names.join(", ") })
        }
    }
}

fn read_dir(dir: &Path) -> Result<Vec<PathBuf>, SuiteError> {
    let io_error = |source| SuiteError::Io { path: dir.to_path_buf(), source };
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(io_error(err)),
    };
    entries.map(|entry| entry.map(|e| e.path()).map_err(io_error)).collect()
}

pub(super) fn is_gltf(path: &Path) -> bool {
    has_extension(path, &["glb", "gltf"])
}

pub(super) fn has_extension(path: &Path, wanted: &[&str]) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    wanted.iter().any(|w| ext.eq_ignore_ascii_case(w))
}
