"""Generate the scene's driver reference fixture with Blender's driver solver.

blender -b --factory-startup --python-exit-code 1 \
    --python tools/blender/compare/driver_poses.py

Run from the repository root. The fixture needs no native add-on module.
"""

import json
import sys
import tempfile
import types
from pathlib import Path
from types import SimpleNamespace

import bpy
from mathutils import Euler

# Some Blender builds lack aud. This fixture doesn't export or play any audio.
try:
    import aud  # noqa: F401
except ImportError:
    sys.modules["aud"] = types.ModuleType("aud")

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from charpaper_exporter import drivers


def make_rig():
    rig = bpy.data.objects.new("Rig", bpy.data.armatures.new("Rig"))
    bpy.context.collection.objects.link(rig)
    bpy.context.view_layer.objects.active = rig
    rig.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    root = rig.data.edit_bones.new("Root")
    root.head, root.tail, root.roll = (0.3, 0.0, 0.5), (0.5, 0.4, 1.0), 0.22
    child = rig.data.edit_bones.new("Child")
    child.head, child.tail, child.roll = (0.5, 0.4, 1.0), (0.9, 0.3, 1.4), -0.4
    child.parent = root
    helper = rig.data.edit_bones.new("Helper")
    helper.head, helper.tail = (0.1, 0.4, 1.3), (0.4, 0.5, 1.5)
    helper.parent, helper.use_deform = root, False
    bpy.ops.object.mode_set(mode="OBJECT")
    rig.location = (0.3, -0.2, 0.4)
    rig.rotation_euler = (0.08, 0.23, -0.3)
    return rig


def make_skin(rig):
    skin = bpy.data.objects.new("Skin", bpy.data.meshes.new("Skin"))
    bpy.context.collection.objects.link(skin)
    skin.parent = rig
    skin.data.from_pydata([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [], [(0, 1, 2)])
    skin.vertex_groups.new(name="Child").add([0, 1, 2], 1.0, "REPLACE")
    skin.modifiers.new("Rig", "ARMATURE").object = rig
    skin.shape_key_add(name="Basis")
    return skin


def variable(skin, name, kind, expression=None):
    key = skin.shape_key_add(name=name)
    key.slider_min, key.slider_max = -10.0, 10.0
    curve = key.driver_add("value")
    for modifier in list(curve.modifiers):
        curve.modifiers.remove(modifier)
    driver = curve.driver
    driver.type = "AVERAGE" if expression is None else "SCRIPTED"
    var = driver.variables.new()
    var.name, var.type = "v", kind
    if expression is not None:
        driver.expression = expression
    return var


def add_drivers(rig, skin):
    # Set up the dependent driver first, to exercise binding order.
    target = variable(skin, "Dependent", "SINGLE_PROP", "0.4 * v + 0.1").targets[0]
    target.id_type, target.id = "KEY", skin.data.shape_keys
    target.data_path = 'key_blocks["distance"].value'

    channels = (
        ("local_y", "Child", "LOCAL_SPACE", "LOC_Y", "XYZ"),
        ("local_xzy_x", "Child", "LOCAL_SPACE", "ROT_X", "XZY"),
        ("local_quat_w", "Child", "LOCAL_SPACE", "ROT_W", "QUATERNION"),
        ("local_twist_y", "Child", "LOCAL_SPACE", "ROT_Y", "SWING_TWIST_Y"),
        ("local_scale", "Child", "LOCAL_SPACE", "SCALE_AVG", "XYZ"),
        ("world_z", "Child", "WORLD_SPACE", "LOC_Z", "XYZ"),
        ("helper_world_y", "Helper", "WORLD_SPACE", "LOC_Y", "XYZ"),
        ("helper_local_y", "Helper", "LOCAL_SPACE", "LOC_Y", "XYZ"),
    )
    for name, bone, space, channel, rotation in channels:
        target = variable(skin, name, "TRANSFORMS").targets[0]
        target.id, target.bone_target = rig, bone
        target.transform_space, target.transform_type, target.rotation_mode = space, channel, rotation

    for name, kind in (("angle", "ROTATION_DIFF"), ("distance", "LOC_DIFF")):
        for target, bone in zip(variable(skin, name, kind).targets, ("Child", "Helper")):
            target.id, target.bone_target, target.transform_space = rig, bone, "WORLD_SPACE"


def sample(label, skin, path):
    bpy.context.view_layer.update()
    evaluated = skin.evaluated_get(bpy.context.evaluated_depsgraph_get())
    expected = {key.name: key.value for key in list(evaluated.data.shape_keys.key_blocks)[1:]}
    bpy.ops.export_scene.gltf(
        filepath=str(path), export_format="GLTF_SEPARATE", export_yup=True,
        export_animations=False, export_def_bones=True, export_rest_position_armature=False,
    )
    nodes = json.loads(path.read_text(encoding="utf-8"))["nodes"]
    rig_nodes = {
        node["name"]: {key: node[key] for key in ("translation", "rotation", "scale") if key in node}
        for node in nodes if node["name"] in {"Rig", "Root", "Child"}
    }
    assert len(rig_nodes) == 3 and all(node["name"] != "Helper" for node in nodes)
    return {"name": label, "nodes": rig_nodes, "expected": expected}


def main():
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    rig = make_rig()
    skin = make_skin(rig)
    add_drivers(rig, skin)
    bpy.context.view_layer.update()
    suite = SimpleNamespace(armature=rig, gltf=SimpleNamespace(deform_bones_only=True), animations=[])
    entry = SimpleNamespace(collection=SimpleNamespace(all_objects=[skin]))
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / "skin.gltf"
        written, notes = drivers.write(suite, entry, str(path), files=None)
        if notes or not written:
            raise RuntimeError(f"Driver export failed: {notes}")
        sidecar = json.loads(Path(written[0]).read_text(encoding="utf-8"))
        rest = sample("rest", skin, path)

        root, child = rig.pose.bones["Root"], rig.pose.bones["Child"]
        root.rotation_quaternion = Euler((0.5, -0.2, 0.4)).to_quaternion()
        child.location = (0.3, 0.2, -0.4)
        child.rotation_quaternion = Euler((0.33, -0.42, 0.23)).to_quaternion()
        posed = sample("parent and child turn", skin, path)

        root.location = (-0.1, 0.3, 0.2)
        root.rotation_quaternion = Euler((-0.25, 0.65, -0.42)).to_quaternion()
        child.location = (-0.2, -0.35, 0.16)
        child.rotation_quaternion = Euler((-0.61, 0.18, 0.56)).to_quaternion()
        child.scale = (1.2, 0.9, 1.4)
        scaled = sample("translated parent and scaled child", skin, path)

    fixture = {"blender": bpy.app.version_string, "drivers": sidecar, "samples": [rest, posed, scaled]}
    path = Path("crates/charpaper-scene/src/character/drivers/reference.json")
    path.write_text(json.dumps(fixture, indent=2, allow_nan=False) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
