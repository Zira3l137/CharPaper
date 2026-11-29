"""Converting materials to the CharPaper Surface node and back.

To the node: a material whose surface is a Principled BSDF, or the unlit arrangement Blender's
glTF importer makes, is read for what the app draws (a cutout's Math node, a Volume Absorption
for refraction, the "glTF Material Output" group's Thickness and Occlusion) and those nodes give
way to one CharPaper Surface. What the app doesn't draw is reported, not carried over.

Back: the node's insides are laid out in the material in its place, so it needs no add-on.
"""

import bpy
from bpy.props import EnumProperty
from bpy.types import Operator
from bpy.types import Panel

from . import materials
from . import surface
from .props import suite_of

# Principled BSDF inputs the app doesn't draw: (input, the value that draws nothing).
DROPPED = (
    ("Subsurface Weight", 0.0),
    ("Sheen Weight", 0.0),
    ("Coat Tint", (1.0, 1.0, 1.0, 1.0)),
    ("Coat IOR", 1.5),
    ("Thin Film Thickness", 0.0),
    ("Diffuse Roughness", 0.0),
)
GLTF_GROUPS = ("gltf material output", "gltf settings")


def _from(socket):
    """The socket feeding one, past reroutes, or None."""
    while socket is not None and socket.is_linked:
        link = socket.links[0]
        if link.from_node.type != "REROUTE":
            return link.from_socket
        socket = link.from_node.inputs[0]
    return None


def _node(socket):
    source = _from(socket)
    return source.node if source is not None else None


def _given(socket):
    """What a socket is given: ("link", the socket feeding it) or ("value", its value)."""
    source = _from(socket)
    if source is not None:
        return ("link", source)
    value = socket.default_value
    return ("value", tuple(value) if hasattr(value, "__len__") else value)


def _math(node, *operations):
    return node is not None and node.type == "MATH" and node.operation in operations


def _cutout(socket, plan):
    """Reads an alpha socket into the plan: a cutout's Math nodes, or see-through alpha."""
    node = _node(socket)
    if _math(node, "GREATER_THAN", "ROUND"):
        plan["transparency"] = "CUTOUT"
        plan["cutoff"] = 0.5 if node.operation == "ROUND" else node.inputs[1].default_value
        plan["inputs"]["Alpha"] = _given(node.inputs[0])
        plan["consumed"].add(node)
        return
    if _math(node, "SUBTRACT") and not node.inputs[0].is_linked and abs(node.inputs[0].default_value - 1.0) < 1e-6:
        less = _node(node.inputs[1])
        if _math(less, "LESS_THAN"):
            plan["transparency"] = "CUTOUT"
            plan["cutoff"] = less.inputs[1].default_value
            plan["inputs"]["Alpha"] = _given(less.inputs[0])
            plan["consumed"] |= {node, less}
            return
    given = _given(socket)
    if given[0] == "link" or given[1] < 1.0:
        plan["transparency"] = "SEE_THROUGH"
        plan["inputs"]["Alpha"] = given


def _unlit_mix(node):
    """The importer's unlit: Mix Shader by Is Camera Ray of Transparent and Emission. Returns the
    Emission node and the nodes of it, or None."""
    if node is None or node.type != "MIX_SHADER":
        return None
    ray, hidden, emission = (_from(node.inputs[0]), _node(node.inputs[1]), _node(node.inputs[2]))
    if (
        ray is not None and ray.node.type == "LIGHT_PATH" and ray.identifier == "Is Camera Ray"
        and hidden is not None and hidden.type == "BSDF_TRANSPARENT"
        and emission is not None and emission.type == "EMISSION"
    ):
        return emission, {node, ray.node, hidden, emission}
    return None


def _new_plan(node):
    return {
        "transparency": "SOLID", "cutoff": 0.5, "unlit": False, "refraction": False,
        "absorption_color": (1.0, 1.0, 1.0), "absorption_distance": 1.0,
        "inputs": {}, "consumed": {node}, "dropped": [], "at": node.location.copy(),
    }


def _unlit(node):
    if node.type == "BACKGROUND":
        plan = _new_plan(node)
        plan["unlit"] = True
        plan["inputs"]["Base Color"] = _given(node.inputs["Color"])
        return plan
    found = _unlit_mix(node)
    mixed = None
    if found is None and node.type == "MIX_SHADER":
        hidden = _node(node.inputs[1])
        if hidden is not None and hidden.type == "BSDF_TRANSPARENT":
            found = _unlit_mix(_node(node.inputs[2]))
            mixed = hidden
    if found is None:
        return None
    emission, parts = found
    plan = _new_plan(node)
    plan["unlit"] = True
    plan["consumed"] |= parts
    plan["inputs"]["Base Color"] = _given(emission.inputs["Color"])
    if mixed is not None:
        plan["consumed"].add(mixed)
        _cutout(node.inputs[0], plan)
    return plan


def _principled(material, bsdf):
    plan = _new_plan(bsdf)
    for mine, theirs in surface.PRINCIPLED.items():
        plan["inputs"][mine] = _given(bsdf.inputs[theirs])
    for mine, theirs in surface.NORMALS.items():
        source = _from(bsdf.inputs[theirs])
        if source is not None:
            plan["inputs"][mine] = ("link", source)
    _cutout(bsdf.inputs["Alpha"], plan)

    tree = material.node_tree
    output = tree.get_output_node("ALL")
    volume = _node(output.inputs["Volume"])
    if volume is not None and volume.type == "VOLUME_ABSORPTION":
        plan["refraction"] = True
        plan["absorption_color"] = tuple(volume.inputs["Color"].default_value[:3])
        density = volume.inputs["Density"].default_value
        plan["absorption_distance"] = 1.0 / density if density > 0.0 else 1000.0
        plan["consumed"].add(volume)
    for node in tree.nodes:
        if node.type == "GROUP" and node.node_tree is not None and node.node_tree.name.lower().startswith(GLTF_GROUPS):
            for mine, theirs in (("Thickness", "Thickness"), ("Baked Occlusion", "Occlusion")):
                if theirs in node.inputs:
                    plan["inputs"][mine] = _given(node.inputs[theirs])
            plan["consumed"].add(node)

    for name, nothing in DROPPED:
        socket = bsdf.inputs.get(name)
        if socket is None:
            continue
        value = socket.default_value
        same = tuple(value) == nothing if hasattr(value, "__len__") else abs(value - nothing) < 1e-6
        if socket.is_linked or not same:
            plan["dropped"].append(name)
    return plan


def plan(material):
    """What converting the material to a CharPaper Surface would make, or None and why not."""
    node = materials._surface(material)
    if node is None:
        return None, "nothing is plugged into its Material Output's Surface"
    if surface.is_surface(node):
        return None, "it already is one"
    if node.type == "BSDF_PRINCIPLED":
        return _principled(material, node), None
    found = _unlit(node)
    if found is not None:
        return found, None
    return None, "its surface is neither a Principled BSDF nor an unlit one"


def _apply(material, plan):
    tree = material.node_tree
    output = tree.get_output_node("ALL")
    node = tree.nodes.new(surface.IDNAME)
    node.location = plan["at"]
    for key in ("transparency", "cutoff", "unlit", "refraction", "absorption_color", "absorption_distance"):
        setattr(node, key, plan[key])
    for name, (kind, given) in plan["inputs"].items():
        if kind == "link":
            tree.links.new(given, node.inputs[name])
        else:
            node.inputs[name].default_value = given
    tree.links.new(node.outputs["Surface"], output.inputs["Surface"])
    if plan["refraction"]:
        tree.links.new(node.outputs["Volume"], output.inputs["Volume"])

    consumed = plan["consumed"]
    for each in consumed:
        # Kept if something else still uses it.
        used = any(link.to_node not in consumed and link.to_node != output for o in each.outputs for link in o.links)
        if not used:
            tree.nodes.remove(each)
    tree.nodes.active = node
    surface.catch_up()
    return node


def to_surface(material):
    """Returns the inputs dropped, or raises ValueError saying why it can't."""
    made, why = plan(material)
    if made is None:
        raise ValueError(why)
    _apply(material, made)
    return made["dropped"]


def to_principled(material):
    """Returns whether there was a CharPaper Surface to convert."""
    nodes = surface.nodes_in(material)
    for node in nodes:
        surface.flatten(material.node_tree, node)
    return bool(nodes)


def _suite_materials(context):
    suite = suite_of(context)
    found = {}
    for entry in list(suite.skins) + list(suite.environments):
        if entry.enabled and entry.collection is not None:
            found.update(materials._users(entry.collection.all_objects))
    return [m for m in found if m.library is None and m.node_tree is not None]


SCOPES = (
    ("MATERIAL", "This material", "The active object's active material"),
    ("SUITE", "The suite's materials", "Every material of the suite's skins and environments"),
)


class CHARPAPER_OT_convert_surface(Operator):
    """Replaces the material's Principled BSDF, or unlit shader, with a CharPaper Surface, which
    shows only what the app draws"""

    bl_idname = "charpaper.convert_surface"
    bl_label = "Convert to CharPaper Surface"
    bl_options = {"REGISTER", "UNDO"}

    scope: EnumProperty(name="Convert", items=SCOPES, default="MATERIAL")

    def execute(self, context):
        targets = _targets(self, context)
        done, dropped, skipped = 0, {}, []
        for material in targets:
            try:
                lost = to_surface(material)
            except ValueError as why:
                if str(why) != "it already is one":
                    skipped.append(f"{material.name} ({why})")
                continue
            done += 1
            for name in lost:
                dropped.setdefault(name.removesuffix(" Weight"), []).append(material.name)
        notes = [f"Converted {done} material{'s' if done != 1 else ''}"]
        if dropped:
            notes.append("left out, as the app doesn't draw them: " + "; ".join(
                f"{name} on {materials._examples(names)}" for name, names in dropped.items()
            ))
        if skipped:
            notes.append("not converted: " + materials._examples(skipped))
        self.report({"WARNING"} if dropped or skipped else {"INFO"}, ". ".join(notes))
        return {"FINISHED"}


class CHARPAPER_OT_convert_principled(Operator):
    """Lays the CharPaper Surface's insides out in the material in its place, a Principled
    BSDF for the most part, so the material needs no add-on"""

    bl_idname = "charpaper.convert_principled"
    bl_label = "Convert to Principled BSDF"
    bl_options = {"REGISTER", "UNDO"}

    scope: EnumProperty(name="Convert", items=SCOPES, default="MATERIAL")

    def execute(self, context):
        done = sum(1 for material in _targets(self, context) if to_principled(material))
        self.report({"INFO"}, f"Converted {done} material{'s' if done != 1 else ''}")
        return {"FINISHED"}


def _active(context):
    obj = context.object
    material = getattr(obj, "active_material", None) if obj is not None else None
    return material if material is not None and material.library is None and material.node_tree is not None else None


def _targets(op, context):
    if op.scope == "SUITE":
        return _suite_materials(context)
    material = getattr(context, "material", None) or _active(context)
    return [material] if material is not None else []


class CHARPAPER_PT_material(Panel):
    bl_label = "CharPaper"
    bl_space_type = "PROPERTIES"
    bl_region_type = "WINDOW"
    bl_context = "material"
    bl_options = {"DEFAULT_CLOSED"}

    @classmethod
    def poll(cls, context):
        return _active(context) is not None

    def draw(self, context):
        material = _active(context)
        layout = self.layout
        col = layout.column(align=True)
        if surface.nodes_in(material):
            col.operator(CHARPAPER_OT_convert_principled.bl_idname, icon="NODE_MATERIAL").scope = "MATERIAL"
        else:
            col.operator(CHARPAPER_OT_convert_surface.bl_idname, icon="NODE_MATERIAL").scope = "MATERIAL"
        layout.label(text="All the suite's skins and environments:")
        row = layout.row(align=True)
        row.operator(CHARPAPER_OT_convert_surface.bl_idname, text="To CharPaper Surface").scope = "SUITE"
        row.operator(CHARPAPER_OT_convert_principled.bl_idname, text="To Principled BSDF").scope = "SUITE"


classes = (CHARPAPER_OT_convert_surface, CHARPAPER_OT_convert_principled, CHARPAPER_PT_material)


def register():
    for cls in classes:
        bpy.utils.register_class(cls)


def unregister():
    for cls in reversed(classes):
        bpy.utils.unregister_class(cls)
