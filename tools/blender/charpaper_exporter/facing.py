"""Objects and bones that turn towards the camera. A Damped Track, Locked Track or Track To
constraint aimed at a camera can't go into glTF, which has no constraints, and baked it would
face wherever the camera was at export, while the app's camera orbits, leans and switches. So
the export mutes it on its copy, leaving the object as it is without it, and suite.toml tells
the app to turn it, towards whichever camera shows the scene."""

KINDS = {"DAMPED_TRACK": "damped_track", "LOCKED_TRACK": "locked_track", "TRACK_TO": "track_to"}
_AXES = {"X": "x", "Y": "y", "Z": "z", "NEGATIVE_X": "-x", "NEGATIVE_Y": "-y", "NEGATIVE_Z": "-z"}
# glTF turns these nodes to look down its own axes, so their axes aren't Blender's in the file.
UNTURNED = {"CAMERA", "LIGHT"}


def aims_at_camera(constraint):
    target = getattr(constraint, "target", None)
    return (
        constraint.type in KINDS
        and not constraint.mute
        and constraint.influence > 0.0
        and target is not None
        and target.type == "CAMERA"
    )


def aiming(holder):
    """The holder's constraints aimed at a camera: an object's or a pose bone's."""
    return [c for c in holder.constraints if aims_at_camera(c)]


def _bones(obj):
    return obj.pose.bones if obj.type == "ARMATURE" and obj.pose else ()


def aims(obj):
    """Whether the object or one of its bones turns towards a camera."""
    return bool(aiming(obj)) or any(aiming(bone) for bone in _bones(obj))


def _axis(value):
    # TRACK_NEGATIVE_Y, LOCK_Z, UP_X: what comes after the first underscore.
    return _AXES[value.split("_", 1)[1]]


def entry(constraint, **owner):
    table = {**owner, "constraint": KINDS[constraint.type], "track": _axis(constraint.track_axis)}
    if constraint.type == "LOCKED_TRACK":
        table["lock"] = _axis(constraint.lock_axis)
    if constraint.type == "TRACK_TO":
        table["up"] = _axis(constraint.up_axis)
        if constraint.use_target_z:
            table["target_z"] = True
    if constraint.influence < 1.0:
        table["influence"] = round(constraint.influence, 4)
    return table


def tables(objects):
    """suite.toml's faces_camera entries for these objects and their armatures' bones. The first
    such constraint of each counts; Check warns about the others."""
    found = []
    for obj in sorted(objects, key=lambda o: o.name):
        if obj.type in UNTURNED:
            continue
        constraints = aiming(obj)
        if constraints:
            found.append(entry(constraints[0], object=obj.name))
        for bone in sorted(_bones(obj), key=lambda b: b.name):
            constraints = aiming(bone)
            if constraints:
                found.append(entry(constraints[0], armature=obj.name, bone=bone.name))
    return found


def mute(copy):
    """Mutes, on an export's copy, what the app does instead."""
    for holder in [copy, *_bones(copy)]:
        for constraint in aiming(holder):
            constraint.mute = True


def character_objects(suite):
    objects = set()
    for skin in suite.skins:
        if skin.enabled and skin.collection:
            objects.update(skin.collection.all_objects)
    if suite.armature is not None:
        objects.add(suite.armature)
    return objects
