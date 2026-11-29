use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::Hash;
use std::hash::Hasher;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::layout::DIFFUSE_MAP;
use crate::layout::SKYBOX_MAP;
use crate::layout::SPECULAR_MAP;

/// Where the app keeps the pictures it takes of a suite's outfits, in the suite's folder.
pub const THUMBNAILS_DIR: &str = "thumbnails";

/// Changes whenever a file of the suite's folder does: added, removed, or written to, by its
/// name, size and time. A suite.chr is one such file. What the app writes there itself is left
/// out, so its own pictures and baked maps never look like a new export: the thumbnails
/// folder, the maps, and backups and half-written files.
pub fn folder_stamp(root: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    walk(root, Path::new(""), &mut hasher);
    hasher.finish()
}

// Sorted, so the same files hash the same whatever order the OS lists them in. A file gone
// between listing and reading is left out; the next look sees it gone too.
fn walk(dir: &Path, relative: &Path, hasher: &mut impl Hasher) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        let path = relative.join(&name);
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            if path != Path::new(THUMBNAILS_DIR) {
                walk(&entry.path(), &path, hasher);
            }
            continue;
        }
        if app_written(&name.to_string_lossy()) {
            continue;
        }
        let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        (path, meta.len(), modified).hash(hasher);
    }
}

fn app_written(name: &str) -> bool {
    [SKYBOX_MAP, SPECULAR_MAP, DIFFUSE_MAP].contains(&name)
        || name.ends_with(".tmp")
        || name.ends_with(".bak")
}
