use std::fs;
use std::path::Path;
use std::path::PathBuf;

use charpaper_suite::folder_stamp;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("charpaper-stamp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folder = Self(root);
        folder.write("suite.toml", "schema = 2");
        folder.write("skins/casual.glb", "mesh");
        folder
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn stamp(&self) -> u64 {
        folder_stamp(&self.0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_same_files_stamp_the_same() {
    let folder = Folder::new("same");
    assert_eq!(folder.stamp(), folder.stamp());
}

#[test]
fn a_file_written_added_or_removed_changes_it() {
    let folder = Folder::new("changes");
    let before = folder.stamp();
    folder.write("skins/casual.glb", "a longer mesh");
    let written = folder.stamp();
    assert_ne!(before, written);

    folder.write("clips/idle.json", "{}");
    let added = folder.stamp();
    assert_ne!(written, added);

    fs::remove_file(folder.0.join("clips/idle.json")).unwrap();
    assert_ne!(added, folder.stamp());
}

#[test]
fn what_the_app_writes_itself_doesnt() {
    let folder = Folder::new("app");
    let before = folder.stamp();
    folder.write("thumbnails/casual.0123456789abcdef.rgba", "picture");
    folder.write("environment/garden/skybox.ktx2", "map");
    folder.write("environment/garden/specular.ktx2.tmp", "half a map");
    folder.write("suite.toml.bak", "schema = 2");
    // The garden folder itself is new, but holds nothing that counts.
    assert_eq!(before, folder.stamp());
}

#[test]
fn a_missing_folder_has_a_stamp_too() {
    assert_eq!(
        folder_stamp(Path::new("/no/such/suite")),
        folder_stamp(Path::new("/no/such/other"))
    );
}
