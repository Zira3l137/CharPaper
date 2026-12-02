use std::collections::HashMap;
use std::path::PathBuf;

use charpaper_gltf as gltf;
use glam::Vec2;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::pybacked::PyBackedBytes;

use crate::buffer::{floats, groups, ints, matrices, matrix3, vec3s};
use crate::pack::{pack_error, write_file};

/// An armature's bones as the add-on reads them out of Blender, in the armature's order.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(super) struct BonesArg {
    // Each bone's exported parent by index, -1 for none, and whether it has any in Blender.
    parents: Vec<i64>,
    has_parent: Vec<bool>,
    // Float32 matrices, column by column as Blender's foreach_get gives them: `rest` one per
    // bone, `poses` one per bone for every sample in turn.
    rest: PyBackedBytes,
    poses: PyBackedBytes,
    // The bones to write, by index, and their names.
    written: Vec<(usize, String)>,
}

/// Writes a clip's .glb: the bones and objects it moves, sampled `samples` times
/// `step_seconds` apart. `objects` are (name, float32 matrices relative to the parent in
/// Blender, one per sample). `channels` tells, by node, how the exporter treats translation,
/// rotation and scale: "keyed", "stepped" or "baked"; a node left out is keyed. Lets go of
/// Python's lock while it works.
#[pyfunction]
#[pyo3(signature = (path, name, samples, step_seconds, optimize, bones = None, objects = Vec::new(), channels = HashMap::new()))]
#[expect(
    clippy::too_many_arguments,
    reason = "the Python write_clip signature is shared with existing exporters"
)]
pub(super) fn write_clip(
    py: Python<'_>,
    path: PathBuf,
    name: String,
    samples: usize,
    step_seconds: f32,
    optimize: bool,
    bones: Option<BonesArg>,
    objects: Vec<(String, PyBackedBytes)>,
    channels: HashMap<String, [String; 3]>,
) -> PyResult<()> {
    py.detach(|| {
        let mut nodes = Vec::new();
        if let Some(bones) = bones {
            let count = bones.parents.len();
            if bones.has_parent.len() != count {
                return Err(PyValueError::new_err("has_parent must have one entry per bone"));
            }
            if bones.parents.iter().any(|&parent| {
                parent >= 0 && usize::try_from(parent).map_or(true, |parent| parent >= count)
            }) {
                return Err(PyValueError::new_err("bone parent index is out of range"));
            }
            let pose_count = count
                .checked_mul(samples)
                .ok_or_else(|| PyValueError::new_err("too many bone pose matrices"))?;
            let rest = matrices(&bones.rest, count, "rest")?;
            let poses = matrices(&bones.poses, pose_count, "poses")?;
            let armature = gltf::blender::Bones {
                rest,
                parents: bones.parents.iter().map(|&p| usize::try_from(p).ok()).collect(),
                has_parent: bones.has_parent,
            };
            let mut tracks: Vec<Vec<gltf::Trs>> =
                (0..count).map(|_| Vec::with_capacity(samples)).collect();
            for frame in poses.chunks_exact(count.max(1)) {
                for (track, local) in tracks.iter_mut().zip(armature.locals(frame)) {
                    track.push(local);
                }
            }
            for (index, bone) in bones.written {
                let samples = tracks
                    .get(index)
                    .cloned()
                    .ok_or_else(|| PyValueError::new_err("no such bone"))?;
                let channels = channel_kinds(&channels, &bone)?;
                nodes.push(gltf::ClipNode { name: bone, samples, channels });
            }
        }
        nodes.extend(object_nodes(objects, samples, &[], &channels)?);
        let clip = gltf::Clip { name, step_seconds, optimize, drop_still_baked: false, nodes };
        write_file(&path, &clip.to_glb()).map_err(pack_error)
    })
}

fn object_nodes(
    objects: Vec<(String, PyBackedBytes)>,
    samples: usize,
    turned: &[String],
    channels: &HashMap<String, [String; 3]>,
) -> PyResult<Vec<gltf::ClipNode>> {
    objects
        .into_iter()
        .map(|(object, locals)| {
            let local = match turned.contains(&object) {
                true => gltf::blender::turned_local,
                false => gltf::blender::object_local,
            };
            let samples = matrices(&locals, samples, &object)?.into_iter().map(local).collect();
            let channels = channel_kinds(channels, &object)?;
            Ok(gltf::ClipNode { name: object, samples, channels })
        })
        .collect()
}

fn channel_kinds(
    channels: &HashMap<String, [String; 3]>,
    node: &str,
) -> PyResult<[gltf::Channel; 3]> {
    let Some(kinds) = channels.get(node) else {
        return Ok([gltf::Channel::Keyed; 3]);
    };
    let mut found = [gltf::Channel::Keyed; 3];
    for (slot, kind) in found.iter_mut().zip(kinds) {
        *slot = match kind.as_str() {
            "keyed" => gltf::Channel::Keyed,
            "stepped" => gltf::Channel::Stepped,
            "baked" => gltf::Channel::Baked,
            other => {
                return Err(PyValueError::new_err(format!("{node}: no channel kind {other:?}")));
            }
        };
    }
    Ok(found)
}

/// What plays in a scene's file, as `write_clip` has it, its objects among the scene's nodes.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct AnimationArg {
    name: String,
    samples: usize,
    step_seconds: f32,
    optimize: bool,
    drop_still_baked: bool,
    objects: Vec<(String, PyBackedBytes)>,
    // Cameras and lights, whose rotation the exporter turns.
    turned: Vec<String>,
    channels: HashMap<String, [String; 3]>,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct LightArg {
    name: String,
    // "point", "spot" or "directional".
    kind: String,
    color: [f32; 3],
    intensity: f32,
    range: Option<f32>,
    cone: Option<(f32, f32)>,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct CameraArg {
    name: String,
    // "perspective" with aspect_ratio and yfov, or "orthographic" with xmag and ymag.
    kind: String,
    znear: f32,
    zfar: f32,
    aspect_ratio: Option<f32>,
    yfov: Option<f32>,
    xmag: Option<f32>,
    ymag: Option<f32>,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(super) struct SceneArg {
    name: String,
    nodes: Vec<NodeArg>,
    roots: Vec<usize>,
    skins: Vec<SkinArg>,
    meshes: Vec<MeshArg>,
    lights: Vec<LightArg>,
    cameras: Vec<CameraArg>,
    animation: Option<AnimationArg>,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct NodeArg {
    name: String,
    // Relative to the parent, in Blender's axes.
    matrix: PyBackedBytes,
    children: Vec<usize>,
    mesh: Option<usize>,
    skin: Option<usize>,
    light: Option<usize>,
    camera: Option<usize>,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct SkinArg {
    name: String,
    joints: Vec<usize>,
    inverse_binds: PyBackedBytes,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct MeshArg {
    name: String,
    positions: PyBackedBytes,
    corner_verts: PyBackedBytes,
    normals: PyBackedBytes,
    uvs: Vec<PyBackedBytes>,
    tangents: Option<PyBackedBytes>,
    signs: Option<PyBackedBytes>,
    triangles: PyBackedBytes,
    triangle_slots: PyBackedBytes,
    shape_keys: Vec<ShapeKeyArg>,
    skin: Option<InfluencesArg>,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct ShapeKeyArg {
    name: String,
    weight: f32,
    positions: PyBackedBytes,
    normals: Option<PyBackedBytes>,
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct InfluencesArg {
    // Per vertex how many of `joints` and `weights` are its, in order.
    counts: PyBackedBytes,
    joints: PyBackedBytes,
    weights: PyBackedBytes,
    object_world: PyBackedBytes,
    // Each nine float32s, column by column: see SkinData.
    normal_matrix: PyBackedBytes,
    tangent_matrix: PyBackedBytes,
    float32: bool,
}

/// Writes a model or skin .glb from what the add-on read out of Blender, with the materials,
/// textures and images of `materials`, a .glb Blender's exporter wrote of the meshes' material
/// slots. Raises ValueError for what it doesn't write as Blender's exporter would, having
/// written nothing.
#[pyfunction]
#[pyo3(signature = (path, scene, materials = None))]
pub(super) fn write_scene(
    py: Python<'_>,
    path: PathBuf,
    scene: SceneArg,
    materials: Option<PyBackedBytes>,
) -> PyResult<()> {
    py.detach(|| {
        let nodes = scene
            .nodes
            .into_iter()
            .map(|node| {
                let matrix = matrices(&node.matrix, 1, &node.name)?[0];
                Ok(gltf::scene::Node {
                    trs: gltf::blender::object_local(matrix),
                    name: node.name,
                    children: node.children,
                    mesh: node.mesh,
                    skin: node.skin,
                    light: node.light,
                    camera: node.camera,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let skins = scene
            .skins
            .into_iter()
            .map(|skin| {
                let inverse_binds = matrices(&skin.inverse_binds, skin.joints.len(), &skin.name)?;
                Ok(gltf::scene::Skin { name: skin.name, joints: skin.joints, inverse_binds })
            })
            .collect::<PyResult<Vec<_>>>()?;
        let meshes = scene.meshes.into_iter().map(mesh_data).collect::<PyResult<Vec<_>>>()?;
        let lights = scene.lights.into_iter().map(light).collect::<PyResult<Vec<_>>>()?;
        let cameras = scene.cameras.into_iter().map(camera).collect::<PyResult<Vec<_>>>()?;
        let animation = match scene.animation {
            None => None,
            Some(clip) => Some(gltf::Clip {
                nodes: object_nodes(clip.objects, clip.samples, &clip.turned, &clip.channels)?,
                name: clip.name,
                step_seconds: clip.step_seconds,
                optimize: clip.optimize,
                drop_still_baked: clip.drop_still_baked,
            }),
        };
        let scene = gltf::Scene {
            name: scene.name,
            nodes,
            roots: scene.roots,
            meshes,
            skins,
            lights,
            cameras,
            animation,
            materials: materials.map(|m| m.to_vec()),
        };
        let glb = scene.to_glb().map_err(PyValueError::new_err)?;
        write_file(&path, &glb).map_err(pack_error)
    })
}

fn light(light: LightArg) -> PyResult<gltf::scene::Light> {
    use gltf::scene::LightKind;
    let kind = match light.kind.as_str() {
        "point" => LightKind::Point,
        "spot" => LightKind::Spot,
        "directional" => LightKind::Directional,
        other => {
            return Err(PyValueError::new_err(format!("{}: no light kind {other:?}", light.name)));
        }
    };
    Ok(gltf::scene::Light {
        name: light.name,
        kind,
        color: light.color,
        intensity: light.intensity,
        range: light.range,
        cone: light.cone,
    })
}

fn camera(camera: CameraArg) -> PyResult<gltf::scene::Camera> {
    use gltf::scene::Projection;
    let missing = || PyValueError::new_err(format!("{}: the camera lacks a value", camera.name));
    let (znear, zfar) = (camera.znear, camera.zfar);
    let projection = match camera.kind.as_str() {
        "perspective" => Projection::Perspective {
            aspect_ratio: camera.aspect_ratio.ok_or_else(missing)?,
            yfov: camera.yfov.ok_or_else(missing)?,
            znear,
            zfar,
        },
        "orthographic" => Projection::Orthographic {
            xmag: camera.xmag.ok_or_else(missing)?,
            ymag: camera.ymag.ok_or_else(missing)?,
            znear,
            zfar,
        },
        other => {
            return Err(PyValueError::new_err(format!(
                "{}: no camera kind {other:?}",
                camera.name
            )));
        }
    };
    Ok(gltf::scene::Camera { name: camera.name, projection })
}

fn mesh_data(mesh: MeshArg) -> PyResult<gltf::mesh::MeshData> {
    let name = mesh.name;
    let wrong = |what: &str| PyValueError::new_err(format!("{name}: {what} don't fit the mesh"));
    let positions = vec3s(&mesh.positions, "positions")?;
    let corner_verts = ints(&mesh.corner_verts, "corner_verts")?;
    let corners = corner_verts.len();
    let normals = vec3s(&mesh.normals, "normals")?;
    if normals.len() != corners || corner_verts.iter().any(|&v| v as usize >= positions.len()) {
        return Err(wrong("normals or corners"));
    }
    let uvs: Vec<Vec<Vec2>> = mesh
        .uvs
        .iter()
        .map(|layer| {
            let values = floats(layer, "UVs")?;
            Ok(groups::<_, 2>(&values, "UVs")?.iter().copied().map(Vec2::from_array).collect())
        })
        .collect::<PyResult<_>>()?;
    if uvs.iter().any(|layer: &Vec<Vec2>| layer.len() != corners) {
        return Err(wrong("UVs"));
    }
    let tangents = match (mesh.tangents, mesh.signs) {
        (Some(tangents), Some(signs)) => {
            Some((vec3s(&tangents, "tangents")?, floats(&signs, "tangent signs")?))
        }
        (None, None) => None,
        _ => {
            return Err(PyValueError::new_err(format!(
                "{name}: tangents and signs must be supplied together"
            )));
        }
    };
    if tangents.as_ref().is_some_and(|(t, s)| t.len() != corners || s.len() != corners) {
        return Err(wrong("tangents"));
    }
    let triangle_corners = ints(&mesh.triangles, "triangles")?;
    if triangle_corners.iter().any(|&c| c as usize >= corners) {
        return Err(wrong("triangles"));
    }
    let triangles = groups::<_, 3>(&triangle_corners, "triangles")?.to_vec();
    let triangle_slots = ints(&mesh.triangle_slots, "triangle_slots")?;
    if triangle_slots.len() != triangles.len() {
        return Err(wrong("material slots"));
    }
    let shape_keys = mesh
        .shape_keys
        .into_iter()
        .map(|key| {
            let positions = vec3s(&key.positions, "shape key positions")?;
            let normals = key
                .normals
                .as_deref()
                .map(|bytes| vec3s(bytes, "shape key normals"))
                .transpose()?;
            if normals.as_ref().is_some_and(|n| n.len() != corners) {
                return Err(wrong("shape keys"));
            }
            Ok(gltf::mesh::ShapeKey { name: key.name, weight: key.weight, positions, normals })
        })
        .collect::<PyResult<Vec<_>>>()?;
    if shape_keys.iter().any(|k| k.positions.len() != positions.len()) {
        return Err(wrong("shape keys"));
    }
    let skin = match mesh.skin {
        None => None,
        Some(skin) => {
            let counts = ints(&skin.counts, "influence counts")?;
            let joints = ints(&skin.joints, "influence joints")?;
            let weights = floats(&skin.weights, "influence weights")?;
            if counts.len() != positions.len() || joints.len() != weights.len() {
                return Err(wrong("vertex groups"));
            }
            let mut influences = Vec::with_capacity(counts.len());
            let mut at = 0usize;
            for count in counts {
                let end = at.checked_add(count as usize).ok_or_else(|| wrong("vertex groups"))?;
                let pairs = joints
                    .get(at..end)
                    .zip(weights.get(at..end))
                    .ok_or_else(|| wrong("vertex groups"))?;
                let vertex = pairs.0.iter().zip(pairs.1).map(|(&joint, &weight)| {
                    u16::try_from(joint)
                        .map(|joint| (joint, weight))
                        .map_err(|_| wrong("vertex groups"))
                });
                influences.push(vertex.collect::<PyResult<_>>()?);
                at = end;
            }
            if at != joints.len() {
                return Err(wrong("vertex groups"));
            }
            Some(gltf::mesh::SkinData {
                influences,
                object_world: matrices(&skin.object_world, 1, &name)?[0],
                normal_matrix: matrix3(&skin.normal_matrix, &name)?,
                tangent_matrix: matrix3(&skin.tangent_matrix, &name)?,
                float32: skin.float32,
            })
        }
    };
    Ok(gltf::mesh::MeshData {
        name,
        positions,
        corner_verts,
        normals,
        uvs,
        tangents,
        triangles,
        triangle_slots,
        shape_keys,
        skin,
    })
}
