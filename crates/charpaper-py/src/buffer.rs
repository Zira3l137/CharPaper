use glam::Mat3;
use glam::Mat4;
use glam::Vec3;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

pub(super) fn groups<'a, T, const N: usize>(values: &'a [T], what: &str) -> PyResult<&'a [[T; N]]> {
    let (complete, tail) = values.as_chunks();
    if !tail.is_empty() {
        return Err(PyValueError::new_err(format!(
            "{what}: {} entries, expected a multiple of {N}",
            values.len()
        )));
    }
    Ok(complete)
}

pub(super) fn floats(bytes: &[u8], what: &str) -> PyResult<Vec<f32>> {
    Ok(groups::<_, 4>(bytes, what)?.iter().map(|&b| f32::from_le_bytes(b)).collect())
}

pub(super) fn ints(bytes: &[u8], what: &str) -> PyResult<Vec<u32>> {
    Ok(groups::<_, 4>(bytes, what)?.iter().map(|&b| u32::from_le_bytes(b)).collect())
}

pub(super) fn vec3s(bytes: &[u8], what: &str) -> PyResult<Vec<Vec3>> {
    let values = floats(bytes, what)?;
    Ok(groups::<_, 3>(&values, what)?.iter().copied().map(Vec3::from_array).collect())
}

pub(super) fn matrix3(bytes: &[u8], what: &str) -> PyResult<Mat3> {
    if bytes.len() != 36 {
        return Err(PyValueError::new_err(format!(
            "{what}: {} bytes for a 3x3 matrix",
            bytes.len()
        )));
    }
    Ok(Mat3::from_cols_slice(&floats(bytes, what)?))
}

pub(super) fn matrices(bytes: &[u8], count: usize, what: &str) -> PyResult<Vec<Mat4>> {
    if count.checked_mul(64) != Some(bytes.len()) {
        let message = format!("{what}: {} bytes for {count} matrices", bytes.len());
        return Err(PyValueError::new_err(message));
    }
    let values = floats(bytes, what)?;
    Ok(groups::<_, 16>(&values, what)?.iter().map(Mat4::from_cols_array).collect())
}
