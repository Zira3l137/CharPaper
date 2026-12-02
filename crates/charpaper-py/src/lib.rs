//! The Blender add-on's Python module, `charpaper_pack`: suite packs, sky baking, and glTF export, through
//! the same code the app runs. Every call lets go of Python's lock while it works, so
//! Blender keeps drawing.

mod bake;
mod buffer;
mod gltf;
mod pack;

use pyo3::prelude::*;

// "cannot read x: Access is denied", not just "cannot read x".
fn error_chain(err: &dyn std::error::Error) -> String {
    let mut message = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        message = format!("{message}: {cause}");
        source = cause.source();
    }
    message
}

#[pymodule]
mod charpaper_pack {
    #[pymodule_export]
    use super::bake::BakeFailed;
    #[pymodule_export]
    use super::bake::bake;
    #[pymodule_export]
    use super::bake::missing_maps;
    #[pymodule_export]
    use super::gltf::write_clip;
    #[pymodule_export]
    use super::gltf::write_scene;
    #[pymodule_export]
    use super::pack::PackFailed;
    #[pymodule_export]
    use super::pack::PackReplaced;
    #[pymodule_export]
    use super::pack::PyPack;
    #[pymodule_export]
    use super::pack::pack;

    #[pymodule_export]
    const VERSION: u16 = chr::VERSION;
    #[pymodule_export]
    const PACK_FILE: &str = chr::PACK_FILE;
    #[pymodule_export]
    const DEFAULT_LEVEL: i32 = chr::DEFAULT_LEVEL;
}
