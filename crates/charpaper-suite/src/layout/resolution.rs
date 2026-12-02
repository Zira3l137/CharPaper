use std::collections::BTreeMap;
use std::path::Path;

use tracing::debug;
use tracing::warn;

use crate::error::SuiteError;
use crate::files::SuiteFiles;
use crate::manifest::ClipEntry;
use crate::manifest::ClipMode;
use crate::manifest::Cue;
use crate::manifest::ExpressionEntry;
use crate::manifest::Manifest;
use crate::manifest::NO_LUT;
use crate::manifest::RenderMethod;

use super::discovery::{
    discover_cameras, discover_environments, existing, has_extension, is_gltf, named_files, sole,
    stem,
};
use super::validation::{check_facing, check_header, check_hotspot, check_physics, check_wind};
use super::{
    Actor, ClipCue, ClipFile, Environment, ExportedCamera, ExpressionFile, LutFile, ORBIT_CAMERA,
    Skin, Suite,
};

const CLIPS_DIR: &str = "clips";
const EXPRESSIONS_DIR: &str = "expressions";
const SKINS_DIR: &str = "skins";
const LUTS_DIR: &str = "luts";
const SOUNDS_DIR: &str = "sounds";

impl Suite {
    /// Resolves a parsed manifest against an already opened suite.
    pub fn resolve(files: SuiteFiles, manifest: Manifest) -> Result<Self, SuiteError> {
        check_header(&manifest)?;
        let root = files.root();

        let name = match &manifest.name {
            Some(name) => name.clone(),
            None => root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        };

        let clips = clip_files(&files, Path::new(CLIPS_DIR), &manifest.character.clips, "")?;
        let expressions = expression_files(&files, &manifest.character.expressions)?;
        let default_clip = match &manifest.character.default_clip {
            Some(name) if !clips.iter().any(|c| &c.name == name) => {
                return Err(SuiteError::UnknownDefault { kind: "clip", name: name.clone() });
            }
            default => default.clone(),
        };
        let skins: Vec<Skin> = named_files(&files, SKINS_DIR, "skin")?
            .into_iter()
            .map(|(name, file)| Skin { name, file })
            .collect();
        let environments = resolve_environments(&files, &manifest)?;
        let cameras = resolve_cameras(&files, &manifest)?;
        if cameras.iter().any(|c| c.name == ORBIT_CAMERA) {
            return Err(SuiteError::ReservedName { kind: "camera", name: ORBIT_CAMERA.into() });
        }

        let default_skin = match manifest.character.default_skin {
            Some(name) if !skins.iter().any(|s| s.name == name) => {
                return Err(SuiteError::UnknownDefault { kind: "skin", name });
            }
            Some(name) => Some(name),
            None => {
                let first = skins.first().map(|s| s.name.clone());
                if let Some(name) = &first {
                    debug!("no default skin set; using {name:?}");
                }
                first
            }
        };

        let own_model = match &manifest.character.model {
            Some(path) => Some(existing(&files, path)?),
            None => sole(&files, "", "the suite folder", is_gltf)?,
        };
        let skeleton_skin = default_skin.as_ref().and_then(|d| skins.iter().find(|s| &s.name == d));
        let (model, model_is_skin) = match (own_model, skeleton_skin) {
            (Some(model), _) => (model, false),
            (None, Some(skin)) => {
                debug!("no model file; taking the armature from skin {:?}", skin.name);
                (skin.file.clone(), true)
            }
            (None, None) => return Err(SuiteError::NoModel),
        };

        let orbit = manifest.camera.orbit.unwrap_or(true);
        if !orbit && cameras.is_empty() {
            return Err(SuiteError::NoCamera);
        }
        let default_camera = match manifest.camera.default.as_deref() {
            None | Some(ORBIT_CAMERA) if orbit => None,
            None | Some(ORBIT_CAMERA) => cameras.first().map(|c| c.name.clone()),
            Some(name) if !cameras.iter().any(|c| c.name == name) => {
                return Err(SuiteError::UnknownDefault { kind: "camera", name: name.into() });
            }
            Some(name) => Some(name.to_string()),
        };

        let luts: Vec<LutFile> = files
            .files_in(Path::new(LUTS_DIR))?
            .into_iter()
            .filter(|p| has_extension(p, &["cube"]))
            .map(|file| {
                let name = stem(&file);
                LutFile { name, file }
            })
            .collect();
        if luts.iter().any(|l| l.name == NO_LUT) {
            return Err(SuiteError::ReservedName { kind: "LUT", name: NO_LUT.into() });
        }

        let default_environment = match &manifest.environment.default {
            Some(name) if !environments.iter().any(|e| &e.name == name) => {
                return Err(SuiteError::UnknownDefault { kind: "environment", name: name.clone() });
            }
            Some(name) => Some(name.clone()),
            None => environments.first().map(|e| e.name.clone()),
        };

        let mut camera = manifest.camera;
        above_zero(&mut camera.f_stop, "camera: `f_stop`");

        for (name, hotspot) in &manifest.hotspots {
            check_hotspot(hotspot, &clips, &expressions, &environments)
                .map_err(|problem| SuiteError::Hotspot { hotspot: name.clone(), problem })?;
        }
        check_physics(&manifest.physics)?;
        check_facing(&manifest.character.faces_camera)?;
        for environment in &environments {
            check_facing(&environment.settings.faces_camera)?;
        }

        Ok(Self {
            root: root.to_path_buf(),
            files,
            name,
            model,
            model_is_skin,
            timeline: manifest.timeline,
            clips,
            default_clip,
            expressions,
            skins,
            default_skin,
            cameras,
            default_camera,
            environments,
            default_environment,
            luts,
            post: manifest.post,
            camera,
            gaze: manifest.gaze,
            hotspots: manifest.hotspots,
            physics: manifest.physics,
            faces_camera: manifest.character.faces_camera,
            blended: manifest
                .materials
                .into_iter()
                .filter(|(_, entry)| entry.render_method == RenderMethod::Blended)
                .map(|(name, _)| name)
                .collect(),
        })
    }
}

// Settings for a clip that isn't there are refused, so a typo doesn't go unnoticed. `owner`
// prefixes clip names in that error, for an environment's actors.
fn clip_files(
    files: &SuiteFiles,
    dir: &Path,
    settings: &BTreeMap<String, ClipEntry>,
    owner: &str,
) -> Result<Vec<ClipFile>, SuiteError> {
    let found = files.files_in(dir)?;
    let mut clips = Vec::new();
    for json in found.iter().filter(|p| has_extension(p, &["json"])) {
        let name = stem(json);
        let glb = Some(json.with_extension("glb")).filter(|path| found.contains(path));
        let entry = settings.get(&name).cloned().unwrap_or_default();
        clips.push(ClipFile {
            json: json.clone(),
            glb,
            mode: entry.mode,
            label: entry.label,
            gaze: entry.gaze.unwrap_or(true),
            reaction_only: entry.reaction_only,
            cues: cues(files, &entry.cues)?,
            name,
        });
    }
    for path in found.iter().filter(|p| is_gltf(p)) {
        if !clips.iter().any(|c| c.glb.as_ref() == Some(path)) {
            warn!("{} has no .json beside it, so it is not a clip", path.display());
        }
    }
    if let Some(name) = settings.keys().find(|name| !clips.iter().any(|c| &c.name == *name)) {
        return Err(SuiteError::UnknownEntry { kind: "clip", name: format!("{owner}{name}") });
    }
    Ok(clips)
}

fn cues(files: &SuiteFiles, cues: &[Cue]) -> Result<Vec<ClipCue>, SuiteError> {
    cues.iter()
        .map(|cue| {
            let file = Path::new(SOUNDS_DIR).join(format!("{}.ogg", cue.sound));
            Ok(ClipCue { at: cue.at, sound: existing(files, &file)? })
        })
        .collect()
}

fn expression_files(
    files: &SuiteFiles,
    settings: &BTreeMap<String, ExpressionEntry>,
) -> Result<Vec<ExpressionFile>, SuiteError> {
    let expressions: Vec<ExpressionFile> = files
        .files_in(Path::new(EXPRESSIONS_DIR))?
        .into_iter()
        .filter(|p| has_extension(p, &["json"]))
        .map(|json| {
            let name = stem(&json);
            let label = settings.get(&name).and_then(|entry| entry.label.clone());
            ExpressionFile { name, json, label }
        })
        .collect();
    if let Some(name) = settings.keys().find(|name| !expressions.iter().any(|e| &e.name == *name)) {
        return Err(SuiteError::UnknownEntry { kind: "expression", name: name.clone() });
    }
    Ok(expressions)
}

fn actors(files: &SuiteFiles, environment: &mut Environment) -> Result<Vec<Actor>, SuiteError> {
    let settings = std::mem::take(&mut environment.settings.actors);
    let dir = environment.folder().join(CLIPS_DIR);
    let mut actors = Vec::new();
    for name in files.folders_in(&dir)? {
        let entry = settings.get(&name);
        let owner = format!("{}/{name}/", environment.name);
        let empty = BTreeMap::new();
        let clips = entry.map_or(&empty, |actor| &actor.clips);
        let clips = clip_files(files, &dir.join(&name), clips, &owner)?;
        let default_clip = entry.and_then(|actor| actor.default_clip.clone());
        if let Some(wanted) = &default_clip {
            let clip = clips.iter().find(|clip| &clip.name == wanted);
            if clip.is_none_or(|clip| clip.mode == ClipMode::Once) {
                return Err(SuiteError::UnknownDefault {
                    kind: "timeline or hold clip",
                    name: format!("{owner}{wanted}"),
                });
            }
        }
        actors.push(Actor { name, clips, default_clip });
    }
    actors.sort_by(|a, b| a.name.cmp(&b.name));
    if let Some(name) = settings.keys().find(|name| !actors.iter().any(|a| &a.name == *name)) {
        let name = format!("{}/{name}", environment.name);
        return Err(SuiteError::UnknownEntry { kind: "actor", name });
    }
    Ok(actors)
}

fn resolve_cameras(
    files: &SuiteFiles,
    manifest: &Manifest,
) -> Result<Vec<ExportedCamera>, SuiteError> {
    let mut cameras = discover_cameras(files)?;
    for (name, settings) in &manifest.cameras {
        let Some(camera) = cameras.iter_mut().find(|c| &c.name == name) else {
            return Err(SuiteError::UnknownEntry { kind: "camera", name: name.clone() });
        };
        camera.settings = settings.clone();
        let lens = &mut camera.settings;
        for (key, value) in [
            ("f_stop", &mut lens.f_stop),
            ("focus_distance", &mut lens.focus_distance),
            ("sensor_height_mm", &mut lens.sensor_height_mm),
        ] {
            above_zero(value, &format!("camera {name:?}: `{key}`"));
        }
    }
    Ok(cameras)
}

// Depth of field divides by each of these, so a value that isn't above 0 counts as not given:
// no f-stop leaves depth of field off, and the others fall back to their defaults.
fn above_zero(value: &mut Option<f32>, what: &str) {
    if let Some(v) = *value
        && !(v > 0.0 && v.is_finite())
    {
        warn!("{what} is {v}, but must be above 0, so it counts as not given");
        *value = None;
    }
}

fn resolve_environments(
    files: &SuiteFiles,
    manifest: &Manifest,
) -> Result<Vec<Environment>, SuiteError> {
    let mut found = discover_environments(files)?;
    for (name, settings) in &manifest.environments {
        let Some(environment) = found.get_mut(name) else {
            return Err(SuiteError::UnknownEntry { kind: "environment", name: name.clone() });
        };
        if let Some(wind) = &settings.wind {
            check_wind(wind)
                .map_err(|problem| SuiteError::Wind { environment: name.clone(), problem })?;
        }
        environment.settings = settings.clone();
    }
    for environment in found.values_mut() {
        environment.actors = actors(files, environment)?;
    }

    Ok(found.into_values().collect())
}
