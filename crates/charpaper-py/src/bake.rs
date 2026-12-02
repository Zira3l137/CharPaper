use std::fs;
use std::path::PathBuf;

use charpaper_bake::BakeError;
use charpaper_bake::BakeSettings;
use pyo3::create_exception;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;

use crate::error_chain;

create_exception!(charpaper_pack, BakeFailed, PyException, "A sky can't be baked.");

/// Bakes the sky maps the app needs from an environment's .hdr or .exr panorama into
/// `folder`, as the app would on first load. Maps already in `folder` are left alone.
/// Returns the paths written.
#[pyfunction]
pub(super) fn bake(py: Python<'_>, panorama: PathBuf, folder: PathBuf) -> PyResult<Vec<PathBuf>> {
    py.detach(|| {
        fs::create_dir_all(&folder)
            .map_err(|source| BakeError::Write { path: folder.clone(), source })?;
        charpaper_bake::bake(&panorama, &folder, &BakeSettings::default())
    })
    .map_err(|err| BakeFailed::new_err(error_chain(&err)))
}

/// The names of the sky maps `folder` doesn't have yet.
#[pyfunction]
pub(super) fn missing_maps(folder: PathBuf) -> Vec<&'static str> {
    charpaper_bake::missing(&folder).into_iter().map(|map| map.file_name()).collect()
}
