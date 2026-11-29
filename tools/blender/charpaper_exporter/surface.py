"""The CharPaper Surface node: a material's surface with what the app draws and nothing else.

It's a Python-defined group node. Inside is an ordinary node group of Blender's own nodes, a
Principled BSDF for the most part, so EEVEE and Cycles draw it as they would. The node's
settings rebuild that group: a cutout's Math node, the unlit arrangement Blender's glTF
importer makes, the Volume Absorption and the "glTF Material Output" group for refraction.

The glTF exporter reads through Blender's own group nodes only, so for an export each node's
insides are laid out in its material in its place (expanded), as Convert to Principled
(convert.py) does for good. Without the add-on Blender can't draw the node at all.

Each node owns its group: copying one copies its group too.
"""

from contextlib import contextmanager

import bpy
from bpy.app.handlers import persistent

IDNAME = "ShaderNodeCharPaperSurface"
# The insides are rebuilt, values kept, in files saved by an older one.
VERSION = 1
TREE_NAME = ".CharPaper Surface"
# The glTF exporter's name for its extra outputs, by which it finds them.
GLTF_OUTPUT = "glTF Material Output"

WHITE = (1.0, 1.0, 1.0, 1.0)

# (name, socket type, default, min, max, subtype, panel), in order. Names are the node's own,
# and the Principled BSDF's where it has one.
SOCKETS = (
    ("Base Color", "NodeSocketColor", (0.8, 0.8, 0.8, 1.0), None, None, None, None),
    ("Alpha", "NodeSocketFloat", 1.0, 0.0, 1.0, "FACTOR", None),
    ("Metallic", "NodeSocketFloat", 0.0, 0.0, 1.0, "FACTOR", None),
    ("Roughness", "NodeSocketFloat", 0.5, 0.0, 1.0, "FACTOR", None),
    ("Normal", "NodeSocketVector", None, None, None, None, None),
    ("Baked Occlusion", "NodeSocketFloat", 1.0, 0.0, 1.0, "FACTOR", None),
    ("Emission Color", "NodeSocketColor", WHITE, None, None, None, "Emission"),
    ("Emission Strength", "NodeSocketFloat", 0.0, 0.0, 1000000.0, None, "Emission"),
    ("Specular IOR Level", "NodeSocketFloat", 0.5, 0.0, 1.0, "FACTOR", "Specular"),
    ("Specular Tint", "NodeSocketColor", WHITE, None, None, None, "Specular"),
    ("IOR", "NodeSocketFloat", 1.5, 1.0, 1000.0, None, "Specular"),
    ("Transmission", "NodeSocketFloat", 0.0, 0.0, 1.0, "FACTOR", "Transmission"),
    ("Thickness", "NodeSocketFloat", 0.0, 0.0, 1000000.0, "DISTANCE", "Transmission"),
    ("Coat Weight", "NodeSocketFloat", 0.0, 0.0, 1.0, "FACTOR", "Coat"),
    ("Coat Roughness", "NodeSocketFloat", 0.03, 0.0, 1.0, "FACTOR", "Coat"),
    ("Coat Normal", "NodeSocketVector", None, None, None, None, "Coat"),
    ("Anisotropic", "NodeSocketFloat", 0.0, 0.0, 1.0, "FACTOR", "Anisotropy"),
    ("Anisotropic Rotation", "NodeSocketFloat", 0.0, 0.0, 1.0, "FACTOR", "Anisotropy"),
)
PANELS = ("Emission", "Specular", "Transmission", "Coat", "Anisotropy")

# The node's inputs always linked to the Principled BSDF's, by its names for them.
UNSHARED = {"Alpha", "Normal", "Coat Normal", "Baked Occlusion", "Thickness"}
PRINCIPLED = {name: name for name, *_ in SOCKETS if name not in UNSHARED}
PRINCIPLED["Transmission"] = "Transmission Weight"
# Linked only when something feeds them: unlinked, a group passes a normal of zero, and the
# exporter would write an occlusion map of nothing.
NORMALS = {"Normal": "Normal", "Coat Normal": "Coat Normal"}
FED = (*NORMALS, "Baked Occlusion")
# What an unlit material shows; the app draws only its color and alpha.
UNLIT_INPUTS = {"Base Color", "Alpha"}
# A mirror shows what it reflects, tinted by its Base Color, and nothing else.
MIRROR_INPUTS = {"Base Color"}

TRANSPARENCY = (
    ("SOLID", "Solid", "Not see-through"),
    ("CUTOUT", "Cutout", "Each pixel shown or not, cut where Alpha falls below the cutoff"),
    (
        "SEE_THROUGH", "See-through",
        "Partly shows what's behind, by Alpha; dithered or blended by the material's Render Method",
    ),
)


def is_surface(node):
    return node is not None and node.bl_idname == IDNAME


def _rebuild(self, _context=None):
    build(self)


class CharPaperSurfaceNode(bpy.types.ShaderNodeCustomGroup):
    """Only what CharPaper draws: a Principled BSDF's inputs the app reads, cutouts, unlit
    and refraction"""

    bl_idname = IDNAME
    bl_label = "CharPaper Surface"
    bl_width_default = 240

    transparency: bpy.props.EnumProperty(name="Transparency", items=TRANSPARENCY, default="SOLID", update=_rebuild)
    cutoff: bpy.props.FloatProperty(
        name="Cutoff", description="Alpha below which a pixel isn't drawn", default=0.5, min=0.0, max=1.0,
        subtype="FACTOR", update=_rebuild,
    )
    unlit: bpy.props.BoolProperty(
        name="Unlit", description="Shows its color as it is, lit by nothing, as a screen or a painted backdrop",
        update=_rebuild,
    )
    refraction: bpy.props.BoolProperty(
        name="Refraction",
        description="Bends what's seen through it, by its Thickness and IOR, as solid glass or water does. Needs "
                    "Transmission, and the Volume output in the Material Output's Volume",
        update=_rebuild,
    )
    absorption_color: bpy.props.FloatVectorProperty(
        name="Absorption Color", description="The color white light takes on after Absorption Distance inside it",
        subtype="COLOR", size=3, min=0.0, max=1.0, default=(1.0, 1.0, 1.0), update=_rebuild,
    )
    absorption_distance: bpy.props.FloatProperty(
        name="Absorption Distance", description="How far light goes inside it to take on the Absorption Color",
        subtype="DISTANCE", default=1.0, min=0.0001, soft_max=100.0, update=_rebuild,
    )
    mirror: bpy.props.BoolProperty(
        name="Mirror",
        description="Shows the scene reflected, tinted by Base Color, while the viewer has Mirrors on. "
                    "In an environment, on a flat mesh",
        update=_rebuild,
    )
    version: bpy.props.IntProperty(default=0, options={"HIDDEN"})
    # Which of FED were linked at the last build.
    fed: bpy.props.StringProperty(default="", options={"HIDDEN"})

    @classmethod
    def poll(cls, tree):
        return tree.bl_idname == "ShaderNodeTree"

    def init(self, _context):
        build(self)

    def copy(self, node):
        if node.node_tree is not None:
            self.node_tree = node.node_tree.copy()

    def free(self):
        tree = self.node_tree
        if tree is not None and not _shared(tree, self):
            self.node_tree = None
            bpy.data.node_groups.remove(tree)

    def update(self):
        # Called on every change of the material's links, and once before init. Rebuilt only
        # when one of FED is newly linked, or no longer, and not here: group nodes added
        # while Blender updates a tree get no sockets.
        if self.node_tree is not None and not _building and _fed(self) != self.fed:
            _later()

    def draw_buttons(self, _context, layout):
        layout.prop(self, "mirror", toggle=True, icon="MOD_MIRROR")
        if self.mirror:
            return
        layout.prop(self, "transparency", text="")
        if self.transparency == "CUTOUT":
            layout.prop(self, "cutoff")
        row = layout.row(align=True)
        row.prop(self, "unlit", toggle=True)
        sub = row.row(align=True)
        sub.active = not self.unlit
        sub.prop(self, "refraction", toggle=True)
        if self.refraction and not self.unlit:
            col = layout.column(align=True)
            col.prop(self, "absorption_color", text="")
            col.prop(self, "absorption_distance")

    def draw_buttons_ext(self, context, layout):
        self.draw_buttons(context, layout)
        layout.operator("charpaper.convert_principled", icon="NODE_MATERIAL").scope = "MATERIAL"

    def draw_label(self):
        return "CharPaper Surface"


_pending = False


def _later():
    global _pending
    if not _pending:
        _pending = True
        bpy.app.timers.register(catch_up, first_interval=0.0)


def catch_up():
    """Rebuilds the nodes whose links changed what their groups need."""
    global _pending
    _pending = False
    for node in list(_surfaces()):
        if node.id_data.library is None and node.node_tree is not None and _fed(node) != node.fed:
            build(node)


def _fed(node):
    return ",".join(name for name in FED if node.inputs.get(name) is not None and node.inputs[name].is_linked)


def _interface(tree):
    """Adds the sockets and panels a group lacks, so an older one gains the new ones and keeps
    the values given its old ones. Returns the inputs added, with their defaults."""
    interface = tree.interface
    # Panels apart: Transmission is the name of a panel and of a socket in it.
    panels = {item.name: item for item in interface.items_tree if item.item_type == "PANEL"}
    have = {(item.in_out, item.name) for item in interface.items_tree if item.item_type == "SOCKET"}
    for name in PANELS:
        if name not in panels:
            panels[name] = interface.new_panel(name, default_closed=True)
    for name in ("Surface", "Volume"):
        if ("OUTPUT", name) not in have:
            interface.new_socket(name, in_out="OUTPUT", socket_type="NodeSocketShader")
    added = {}
    for name, kind, default, low, high, subtype, panel in SOCKETS:
        if ("INPUT", name) in have:
            continue
        socket = interface.new_socket(name, in_out="INPUT", socket_type=kind, parent=panels.get(panel))
        if subtype is not None:
            socket.subtype = subtype
        if default is None:
            socket.hide_value = True
            continue
        socket.default_value = default
        added[name] = default
        if low is not None:
            socket.min_value, socket.max_value = low, high
    return added


def gltf_output():
    """The exporter's group for Thickness and Occlusion, the user's if the file has one."""
    group = bpy.data.node_groups.get(GLTF_OUTPUT)
    if group is None or group.bl_idname != "ShaderNodeTree":
        group = bpy.data.node_groups.new(GLTF_OUTPUT, "ShaderNodeTree")
    names = {item.name for item in group.interface.items_tree}
    missing = [name for name in ("Occlusion", "Thickness") if name not in names]
    for name in missing:
        group.interface.new_socket(name, in_out="INPUT", socket_type="NodeSocketFloat")
    if missing:
        # Group nodes gain the new sockets only on the next update otherwise, too late when
        # this runs inside one.
        group.interface_update(bpy.context)
    return group


def _surfaces():
    for material in bpy.data.materials:
        yield from nodes_in(material)
    for group in bpy.data.node_groups:
        if group.bl_idname == "ShaderNodeTree":
            yield from (n for n in group.nodes if is_surface(n))


def _shared(tree, node):
    """Whether another node uses the group. Counted by hand: the group's users count
    doesn't follow a Python node's."""
    me = node.as_pointer()
    return any(other.node_tree == tree and other.as_pointer() != me for other in _surfaces())


def _own_tree(node):
    tree = node.node_tree
    if tree is None:
        tree = bpy.data.node_groups.new(TREE_NAME, "ShaderNodeTree")
    elif _shared(tree, node):
        tree = tree.copy()
    added = _interface(tree)
    if node.node_tree != tree:
        node.node_tree = tree
    for name, default in added.items():
        node.inputs[name].default_value = default
    return tree


# Building changes the group, and expanding the node's links, which call update() on it again.
_building = False


def build(node):
    """Lays out the node's group for its settings, keeping what its inputs are set to."""
    global _building
    if _building:
        return
    _building = True
    try:
        _build(node)
    finally:
        _building = False


def _build(node):
    tree = _own_tree(node)
    tree.nodes.clear()
    nodes, links = tree.nodes, tree.links
    given = nodes.new("NodeGroupInput")
    given.location = (-900, 0)
    out = nodes.new("NodeGroupOutput")
    out.location = (500, 0)
    fed = _fed(node)

    if node.mirror:
        # A perfect metal, which reflects as a mirror in EEVEE and Cycles. The app draws its
        # own reflection over it instead.
        shader = nodes.new("ShaderNodeBsdfPrincipled")
        shader.location = (-200, 0)
        links.new(given.outputs["Base Color"], shader.inputs["Base Color"])
        shader.inputs["Metallic"].default_value = 1.0
        shader.inputs["Roughness"].default_value = 0.0
        links.new(shader.outputs[0], out.inputs["Surface"])
        node.fed = fed
        node.version = VERSION
        _show(node)
        return

    if node.unlit:
        # Blender's glTF importer's unlit: lit by nothing, and seen only by the camera.
        emission = nodes.new("ShaderNodeEmission")
        emission.location = (-300, -150)
        links.new(given.outputs["Base Color"], emission.inputs["Color"])
        path = nodes.new("ShaderNodeLightPath")
        path.location = (-300, 300)
        hidden = nodes.new("ShaderNodeBsdfTransparent")
        hidden.location = (-300, 0)
        shader = nodes.new("ShaderNodeMixShader")
        shader.location = (0, 0)
        links.new(path.outputs["Is Camera Ray"], shader.inputs[0])
        links.new(hidden.outputs[0], shader.inputs[1])
        links.new(emission.outputs[0], shader.inputs[2])
        alpha_into = None
    else:
        shader = nodes.new("ShaderNodeBsdfPrincipled")
        shader.location = (-200, 0)
        for mine, theirs in PRINCIPLED.items():
            links.new(given.outputs[mine], shader.inputs[theirs])
        for mine, theirs in NORMALS.items():
            if mine in fed.split(","):
                links.new(given.outputs[mine], shader.inputs[theirs])
        alpha_into = shader.inputs["Alpha"]

    alpha = None
    if node.transparency == "CUTOUT":
        # The exporter writes Greater Than's second value as the cutoff.
        cut = nodes.new("ShaderNodeMath")
        cut.operation = "GREATER_THAN"
        cut.location = (-550, -300)
        cut.inputs[1].default_value = node.cutoff
        links.new(given.outputs["Alpha"], cut.inputs[0])
        alpha = cut.outputs[0]
    elif node.transparency == "SEE_THROUGH":
        alpha = given.outputs["Alpha"]

    if alpha is not None and alpha_into is not None:
        links.new(alpha, alpha_into)
    elif alpha is not None:
        # As the importer: mixed with transparency by alpha, around the unlit shader.
        hidden = nodes.new("ShaderNodeBsdfTransparent")
        hidden.location = (0, 200)
        mixed = nodes.new("ShaderNodeMixShader")
        mixed.location = (250, 0)
        links.new(alpha, mixed.inputs[0])
        links.new(hidden.outputs[0], mixed.inputs[1])
        links.new(shader.outputs[0], mixed.inputs[2])
        shader = mixed
    links.new(shader.outputs[0], out.inputs["Surface"])

    refracts = node.refraction and not node.unlit
    occluded = not node.unlit and "Baked Occlusion" in fed.split(",")
    if refracts:
        volume = nodes.new("ShaderNodeVolumeAbsorption")
        volume.location = (-200, -700)
        volume.inputs["Color"].default_value = (*node.absorption_color, 1.0)
        # The exporter writes the inverse of Density as the absorption distance.
        volume.inputs["Density"].default_value = 1.0 / node.absorption_distance
        links.new(volume.outputs[0], out.inputs["Volume"])
    if refracts or occluded:
        extra = nodes.new("ShaderNodeGroup")
        extra.node_tree = gltf_output()
        extra.location = (-200, -900)
        if refracts:
            links.new(given.outputs["Thickness"], extra.inputs["Thickness"])
        if occluded:
            links.new(given.outputs["Baked Occlusion"], extra.inputs["Occlusion"])

    node.fed = fed
    node.version = VERSION
    _show(node)


def _show(node):
    """Hides the inputs the settings make meaningless."""
    for socket in node.inputs:
        name = socket.name
        if node.mirror:
            shown = name in MIRROR_INPUTS
        elif node.unlit:
            shown = name in UNLIT_INPUTS
        else:
            shown = name != "Thickness" or node.refraction
        if name == "Alpha":
            shown = node.transparency != "SOLID" and not node.mirror
        socket.hide = not shown and not socket.is_linked
    volume = node.outputs.get("Volume")
    if volume is not None:
        volume.hide = not (node.refraction and not node.unlit and not node.mirror) and not volume.is_linked


def nodes_in(material):
    tree = material.node_tree
    return [n for n in tree.nodes if is_surface(n)] if tree is not None else []


@contextmanager
def expanded():
    """Lays each CharPaper Surface's insides out in its material while the exporter runs, and
    takes them away after."""
    global _building
    catch_up()
    done = []
    _building = True
    try:
        for material in bpy.data.materials:
            if material.library is not None:
                continue
            tree = material.node_tree
            for node in nodes_in(material):
                if node.node_tree is None or node.mute:
                    continue
                into = [(i, link.from_socket) for i, socket in enumerate(node.inputs) for link in socket.links]
                out = [(i, link.to_socket) for i, socket in enumerate(node.outputs) for link in socket.links]
                added = expand(tree, node)
                done.append((tree, node, added, into, out))
        yield
    finally:
        for tree, node, added, into, out in reversed(done):
            for each in added:
                tree.nodes.remove(each)
            for i, socket in into:
                tree.links.new(socket, node.inputs[i])
            for i, socket in out:
                tree.links.new(node.outputs[i], socket)
        _building = False


# What isn't copied from a node to its copy: where it is and how it's shown.
_UNCOPIED = {
    "name", "label", "location", "location_absolute", "width", "height", "parent", "select",
    "hide", "mute", "show_options", "show_preview", "show_texture", "color", "use_custom_color",
    "warning_propagation", "color_tag",
}


def expand(tree, node):
    """Copies the node's group into the material in its place, wired as the node was, and
    unlinks the node. Returns the nodes added."""
    inner = node.node_tree
    given = next(n for n in inner.nodes if n.type == "GROUP_INPUT")
    copies = {}
    for each in inner.nodes:
        if each.type in {"GROUP_INPUT", "GROUP_OUTPUT"}:
            continue
        copy = tree.nodes.new(each.bl_idname)
        for prop in each.bl_rna.properties:
            if not prop.is_readonly and prop.identifier not in _UNCOPIED:
                setattr(copy, prop.identifier, getattr(each, prop.identifier))
        copy.location = (node.location.x + each.location.x - 500, node.location.y + each.location.y)
        copy.label = each.label
        for theirs, mine in zip(each.inputs, copy.inputs):
            if hasattr(theirs, "default_value"):
                mine.default_value = theirs.default_value
        copies[each.name] = copy

    sources = {i: [link.from_socket for link in socket.links] for i, socket in enumerate(node.inputs)}
    targets = {i: [link.to_socket for link in socket.links] for i, socket in enumerate(node.outputs)}
    for socket in (*node.inputs, *node.outputs):
        for link in socket.links:
            tree.links.remove(link)

    for link in inner.links:
        if link.from_node.type == "GROUP_INPUT":
            i = list(given.outputs).index(link.from_socket)
            to = _socket(copies[link.to_node.name].inputs, link.to_node.inputs, link.to_socket)
            if sources[i]:
                tree.links.new(sources[i][0], to)
            elif hasattr(to, "default_value") and hasattr(node.inputs[i], "default_value"):
                to.default_value = node.inputs[i].default_value
        elif link.to_node.type == "GROUP_OUTPUT":
            j = list(link.to_node.inputs).index(link.to_socket)
            frm = _socket(copies[link.from_node.name].outputs, link.from_node.outputs, link.from_socket)
            for target in targets[j]:
                tree.links.new(frm, target)
        else:
            frm = _socket(copies[link.from_node.name].outputs, link.from_node.outputs, link.from_socket)
            to = _socket(copies[link.to_node.name].inputs, link.to_node.inputs, link.to_socket)
            tree.links.new(frm, to)
    return list(copies.values())


def flatten(tree, node):
    """Replaces the node with its insides for good."""
    global _building
    _building = True
    try:
        added = expand(tree, node)
        tree.nodes.remove(node)
    finally:
        _building = False
    if added:
        tree.nodes.active = added[0]


def _socket(mine, theirs, socket):
    return mine[list(theirs).index(socket)]


@persistent
def _upgrade(*_):
    used = set()
    for node in list(_surfaces()):
        if node.id_data.library is None and (node.version < VERSION or node.node_tree is None):
            build(node)
        used.add(node.node_tree)
    # Groups left behind by materials deleted with the add-on off.
    for group in list(bpy.data.node_groups):
        if group.name.startswith(TREE_NAME) and group.library is None and group not in used:
            bpy.data.node_groups.remove(group)


class CHARPAPER_OT_add_surface(bpy.types.Operator):
    """Adds a CharPaper Surface, plugged into the Material Output where nothing is"""

    bl_idname = "charpaper.add_surface"
    bl_label = "CharPaper Surface"
    bl_options = {"REGISTER", "UNDO"}

    @classmethod
    def poll(cls, context):
        space = context.space_data
        return (
            space is not None and space.type == "NODE_EDITOR"
            and space.tree_type == "ShaderNodeTree" and space.edit_tree is not None
        )

    def execute(self, context):
        bpy.ops.node.add_node("INVOKE_DEFAULT", type=IDNAME, use_transform=True)
        tree = context.space_data.edit_tree
        node = tree.nodes.active
        output = tree.get_output_node("ALL") if hasattr(tree, "get_output_node") else None
        if is_surface(node) and output is not None:
            if not output.inputs["Surface"].is_linked:
                tree.links.new(node.outputs["Surface"], output.inputs["Surface"])
            if not output.inputs["Volume"].is_linked:
                tree.links.new(node.outputs["Volume"], output.inputs["Volume"])
        return {"FINISHED"}


def _menu(self, _context):
    self.layout.operator(CHARPAPER_OT_add_surface.bl_idname, icon="NODE_MATERIAL")


# The Shader category of the Add menu, as 4.x and 5.x name it.
MENUS = ("NODE_MT_category_shader_shader", "NODE_MT_category_SH_NEW_SHADER")


def register():
    bpy.utils.register_class(CharPaperSurfaceNode)
    bpy.utils.register_class(CHARPAPER_OT_add_surface)
    for name in MENUS:
        menu = getattr(bpy.types, name, None)
        if menu is not None:
            menu.append(_menu)
            break
    bpy.app.handlers.load_post.append(_upgrade)


def unregister():
    if _upgrade in bpy.app.handlers.load_post:
        bpy.app.handlers.load_post.remove(_upgrade)
    for name in MENUS:
        menu = getattr(bpy.types, name, None)
        if menu is not None:
            menu.remove(_menu)
    bpy.utils.unregister_class(CHARPAPER_OT_add_surface)
    bpy.utils.unregister_class(CharPaperSurfaceNode)
