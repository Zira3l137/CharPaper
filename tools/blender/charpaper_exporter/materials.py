import os
from array import array

import bpy

from . import animated
from . import surface

# Inputs that don't come over at all.
DROPPED = ("Sheen Weight", "Subsurface Weight")
INFLUENCES = 4


def _examples(names, limit=3):
    names = sorted(names)
    shown = ", ".join(names[:limit])
    return shown + (f" and {len(names) - limit} more" if len(names) > limit else "")


def _source(socket):
    """The node feeding a socket, past reroutes, or None."""
    while socket is not None and socket.is_linked:
        node = socket.links[0].from_node
        if node.type != "REROUTE":
            return node
        socket = node.inputs[0]
    return None


def _surface(material):
    tree = material.node_tree if material.use_nodes else None
    output = tree.get_output_node("ALL") if tree is not None else None
    return _source(output.inputs["Surface"]) if output is not None else None


def _principled(material):
    node = _surface(material)
    return node if node is not None and node.type == "BSDF_PRINCIPLED" else None


def _is_math(node, *operations):
    return node is not None and node.type == "MATH" and node.operation in operations


def _alpha(material):
    """The socket the exporter reads alpha from: the Principled BSDF's Alpha, or the Fac of a
    Mix Shader mixing a Transparent BSDF in, as for an unlit screen."""
    surface = _surface(material)
    if surface is None:
        return None
    if surface.type == "BSDF_PRINCIPLED":
        return surface.inputs["Alpha"]
    if surface.type == "MIX_SHADER":
        transparent = _source(surface.inputs[1])
        fac = _source(surface.inputs[0])
        # Mixing by Is Camera Ray is the unlit trick, not alpha.
        if transparent is not None and transparent.type == "BSDF_TRANSPARENT" and (fac is None or fac.type != "LIGHT_PATH"):
            return surface.inputs[0]
    return None


def alpha_mode(material):
    """What the glTF exporter makes of a material's alpha: OPAQUE, MASK (a cutout) or BLEND.

    It writes MASK only for alpha rounded to 0 or 1: a Round or Greater Than node, or
    1 - (alpha < cutoff). Anything else less than 1 becomes BLEND."""
    node = _surface(material)
    if surface.is_surface(node):
        return _surface_alpha_mode(node)
    socket = _alpha(material)
    if socket is None:
        return "OPAQUE"
    if not socket.is_linked:
        return "BLEND" if socket.default_value < 1.0 else "OPAQUE"
    node = _source(socket)
    if _is_math(node, "ROUND", "GREATER_THAN"):
        return "MASK"
    if (
        _is_math(node, "SUBTRACT")
        and not node.inputs[0].is_linked
        and abs(node.inputs[0].default_value - 1.0) < 1e-6
        and _is_math(_source(node.inputs[1]), "LESS_THAN")
    ):
        return "MASK"
    return "BLEND"


def _surface_alpha_mode(node):
    if node.mirror:
        return "OPAQUE"
    alpha = node.inputs["Alpha"]
    if node.transparency == "CUTOUT" and alpha.is_linked:
        return "MASK"
    if node.transparency == "SEE_THROUGH" and (alpha.is_linked or alpha.default_value < 1.0):
        return "BLEND"
    return "OPAQUE"


def is_blended(material):
    """See-through and set to Render Method Blended, which the app blends instead of
    dithering. Dithered is Blender's default."""
    return alpha_mode(material) == "BLEND" and getattr(material, "surface_render_method", "DITHERED") == "BLENDED"


def render_methods(suite):
    """The names of the materials in the suite's skins and environments, and of those of them
    the app should blend."""
    known, blended = set(), set()
    for entry in list(suite.skins) + list(suite.environments):
        if entry.enabled and entry.collection is not None:
            for material in _users(entry.collection.all_objects):
                known.add(material.name)
                if is_blended(material):
                    blended.add(material.name)
    return known, sorted(blended)


def _users(objects):
    users = {}
    for obj in objects:
        for slot in getattr(obj, "material_slots", ()):
            if slot.material is not None:
                users.setdefault(slot.material, obj)
    return users


def _is_jpeg(image):
    return os.path.splitext(image.filepath)[1].lower() in {".jpg", ".jpeg"}


def _mapping(node):
    """The Mapping node placing an Image Texture, or None. One left as it was places nothing,
    and the exporter writes nothing for it."""
    source = _source(node.inputs["Vector"])
    if source is None or source.type != "MAPPING":
        return None
    moved = any(
        source.inputs[name].is_linked or any(abs(v - rest) > 1e-6 for v in source.inputs[name].default_value)
        for name, rest in (("Location", 0.0), ("Rotation", 0.0), ("Scale", 1.0))
        if name in source.inputs
    )
    return source if moved else None


def check(where, objects, add, Finding, character):
    """Warnings for the materials of a skin (character=True) or an environment."""
    for material, obj in _users(objects).items():
        name = f"{where}: material {material.name!r}"
        if not material.use_nodes or material.node_tree is None:
            continue
        blended = is_blended(material)
        if blended and character:
            add(Finding(
                f"{name} is see-through with Render Method Blended: the app sorts it per object, so "
                "hair cards in one mesh overlap wrongly, and it casts solid shadows. Dithered, "
                "Blender's default, has neither problem",
                obj,
            ))
        if blended and not material.use_backface_culling:
            add(Finding(
                f"{name} is Blended and shows both sides, so its back faces can draw over its "
                "front; tick Backface Culling unless both sides must show",
                obj,
                severity="INFO",
            ))

        nodes = animated.image_nodes(material)
        jpeg_alpha = sorted({n.image.name for n in nodes if _is_jpeg(n.image) and n.outputs["Alpha"].is_linked})
        if jpeg_alpha:
            add(Finding(
                f"{name} takes alpha from a JPEG, which has none, so it is solid everywhere: "
                f"{_examples(jpeg_alpha)}. Save it as a PNG",
                obj,
            ))

        bsdf = _principled(material)
        if bsdf is not None:
            dropped = [s.split()[0] for s in DROPPED if bsdf.inputs[s].is_linked or bsdf.inputs[s].default_value > 0.0]
            if dropped:
                verb = "doesn't" if len(dropped) == 1 else "don't"
                add(Finding(
                    f"{name}: {' and '.join(dropped)} {verb} come over to the app. Convert to "
                    "CharPaper Surface, in the material's CharPaper panel, leaves only what does",
                    obj,
                    severity="INFO",
                ))
        _check_surface(name, material, obj, add, Finding)

        placed = {_mapping(n) for n in nodes if any(o.is_linked for o in n.outputs)}
        if len(placed) > 1:
            add(Finding(
                f"{name}: its textures are placed by different Mapping nodes, but the app places "
                "them all as the base color's is; give them one Mapping node",
                obj,
            ))


def _check_surface(name, material, obj, add, Finding):
    nodes = surface.nodes_in(material)
    if not nodes:
        return
    node = _surface(material)
    if not surface.is_surface(node):
        add(Finding(
            f"{name} has a CharPaper Surface that isn't plugged into the Material Output's "
            "Surface, so it isn't what's exported",
            obj,
        ))
        return
    if node.mirror:
        return
    alpha = node.inputs["Alpha"]
    if node.transparency != "SOLID" and not alpha.is_linked and alpha.default_value >= 1.0:
        kind = "Cutout" if node.transparency == "CUTOUT" else "See-through"
        add(Finding(
            f"{name} is set to {kind}, but nothing is plugged into its Alpha, so it is solid",
            obj,
            severity="INFO",
        ))
    elif node.transparency == "CUTOUT" and not alpha.is_linked:
        add(Finding(
            f"{name} is a Cutout with an Alpha typed in, not plugged in, so it is all shown or "
            "all hidden; plug a texture's Alpha into it",
            obj,
        ))
    if node.unlit or not node.refraction:
        return
    output = material.node_tree.get_output_node("ALL")
    volume = _source(output.inputs["Volume"]) if output is not None else None
    if volume != node:
        add(Finding(
            f"{name} has Refraction on, but its Volume output isn't plugged into the Material "
            "Output's Volume, so it doesn't refract",
            obj,
        ))
    transmission = node.inputs["Transmission"]
    if not transmission.is_linked and transmission.default_value <= 0.0:
        add(Finding(f"{name} has Refraction on with a Transmission of 0, so nothing is seen through it to bend", obj))
    thickness = node.inputs["Thickness"]
    if not thickness.is_linked and thickness.default_value <= 0.0:
        add(Finding(
            f"{name} has Refraction on with a Thickness of 0, so it's drawn as a thin sheet "
            "that doesn't bend what's behind it",
            obj,
        ))


def is_mirror(material):
    node = _surface(material)
    return surface.is_surface(node) and node.mirror


def mirrors(objects):
    """The names of the materials among the objects' that are mirrors."""
    return sorted(m.name for m in _users(objects) if m.node_tree is not None and is_mirror(m))


# How far a mirror's points may stray from its plane, as a share of its size.
FLAT = 1e-4
# Each mirror draws the scene once more.
MANY_MIRRORS = 2


def check_mirrors(where, objects, add, Finding, character):
    """A mirror needs a flat mesh lying along two of its object's axes: the app finds its
    plane from the box around it."""
    found = []
    for obj in objects:
        if obj.type != "MESH":
            continue
        for index, slot in enumerate(obj.material_slots):
            material = slot.material
            if material is not None and material.node_tree is not None and is_mirror(material):
                found.append((obj, index, material))
    if character:
        for material in sorted({m for _, _, m in found}, key=lambda m: m.name):
            add(Finding(
                f"{where}: material {material.name!r} is a mirror, but only an environment's "
                "mirrors reflect; on the character it shows as Blender's metal",
                next(o for o, _, m in found if m == material),
            ))
        return
    depsgraph = bpy.context.evaluated_depsgraph_get()
    for obj, index, material in found:
        problem = _unflat(obj, index, depsgraph)
        if problem:
            add(Finding(f"{where}: {obj.name}'s mirror {material.name!r} {problem}", obj))
    if len(found) > MANY_MIRRORS:
        add(Finding(
            f"{where} has {len(found)} mirrors; each draws the scene once more while it is in "
            f"sight, so more than {MANY_MIRRORS} can slow the app down",
            found[0][0],
            severity="INFO",
        ))


def _unflat(obj, index, depsgraph):
    evaluated = obj.evaluated_get(depsgraph)
    mesh = evaluated.to_mesh()
    try:
        faces = [p for p in mesh.polygons if p.material_index == index]
        points = [mesh.vertices[v].co.copy() for v in {v for p in faces for v in p.vertices}]
        normal = sum((p.normal * p.area for p in faces), start=mesh.vertices[0].co * 0.0) if faces else None
    finally:
        evaluated.to_mesh_clear()
    if len(points) < 3:
        return "has no faces"
    spans = [max(p[axis] for p in points) - min(p[axis] for p in points) for axis in range(3)]
    size = max(spans)
    if min(spans) <= FLAT * size:
        return None
    middle = sum(points, start=points[0] * 0.0) / len(points)
    if normal.length > 0.0:
        normal.normalize()
        if max(abs((p - middle).dot(normal)) for p in points) <= FLAT * size:
            return (
                "is flat, but tilted inside its object: the app needs it lying along two of the "
                "object's axes. In Edit Mode, turn it to lie flat, and turn the object instead"
            )
    return "isn't flat, so it can't reflect as one mirror"


def check_gif_surface(material, add, Finding):
    """A GIF plays on the base color, which an Emission shader exports as black."""
    surface = _surface(material)
    if surface is not None and surface.type == "EMISSION":
        add(Finding(
            f"material {material.name!r} glows through an Emission shader, which exports a black "
            "base color, and the app plays the GIF on the base color. Plug the image straight into "
            "the Material Output's Surface instead",
        ))


def check_influences(where, meshes, armature, add, Finding):
    """The app moves each vertex by its four strongest bones."""
    bones = set(armature.data.bones.keys())
    for obj in meshes:
        deform = {g.index for g in obj.vertex_groups if g.name in bones}
        if not deform:
            continue
        over = sum(1 for v in obj.data.vertices if sum(1 for g in v.groups if g.group in deform and g.weight > 0.0) > INFLUENCES)
        if over:
            add(Finding(
                f"{where}: {over} vertices of {obj.name} are weighted to more than {INFLUENCES} "
                f"bones; the app keeps the {INFLUENCES} strongest, so they bend a little "
                "differently than in Blender. Limit Total in Weight Paint fixes it",
                obj,
            ))


def check_color_attributes(where, objects, vertex_color, add, Finding):
    """Bevy multiplies base color by a mesh's first color attribute, and the exporter can ship
    one no material uses."""
    if vertex_color == "NONE":
        return
    for obj in objects:
        if obj.type != "MESH":
            continue
        used = set()
        for slot in obj.material_slots:
            material = slot.material
            if material is None or material.node_tree is None:
                continue
            for node in material.node_tree.nodes:
                if node.type == "VERTEX_COLOR":
                    used.add(node.layer_name)
                elif node.type == "ATTRIBUTE":
                    used.add(node.attribute_name)
        unused = [a for a in obj.data.color_attributes if a.name not in used and not _all_white(a)]
        if unused and not used:
            add(Finding(
                f"{where}: {obj.name} has painted color attributes no material uses "
                f"({_examples([a.name for a in unused])}); the exporter can ship them anyway and "
                "the app tints the mesh by them. Remove them, or set Vertex colors to None",
                obj,
            ))


def _all_white(attribute):
    values = array("f", bytes(4 * 4 * len(attribute.data)))
    attribute.data.foreach_get("color", values)
    return min(values, default=1.0) >= 0.999
