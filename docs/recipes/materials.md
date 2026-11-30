[CharPaper](https://github.com/Zira3l137/CharPaper) › [Docs](../README.md) › [Making a character](../making-a-character.md) › [Recipes](../making-a-character.md#recipes)

# Materials and textures

**On this page:** [The CharPaper Surface node](#the-charpaper-surface-node) · [What comes over](#what-comes-over) · [Transparency](#transparency) · [Dithered or Blended](#dithered-or-blended) · [Hair, lashes and lace](#hair-lashes-and-lace) · [Glass](#glass) · [Mirrors](#mirrors) · [One side or both](#one-side-or-both) · [Glow](#glow) · [Normal maps](#normal-maps) · [Textures](#textures) · [Vertex colors](#vertex-colors) · [Warnings about materials](#warnings-about-materials)

The same for the character and the environment: every material goes out as glTF, so the app
sees only what glTF can carry. Build materials from a **CharPaper Surface** or a **Principled
BSDF**, and **Image Texture** nodes. Anything procedural (Noise, Voronoi, Bump, color ramps
feeding colors) has to be baked to an image first.

## The CharPaper Surface node

A shader node the add-on brings: a Principled BSDF with only the inputs the app draws, and
the setups below that otherwise take extra nodes as settings on the node itself. Add it with
*Add → Shader → CharPaper Surface*; it plugs itself into the Material Output if nothing is
plugged in there.

- **Transparency:** *Solid*, *Cutout* with its *Cutoff*, or *See-through*. See
  [Transparency](#transparency).
- **Unlit:** shows *Base Color* as it is, lit by nothing. See [Glow](#glow).
- **Refraction:** bends what's seen through it, with an *Absorption Color* and *Distance*.
  See [Glass](#glass).
- **Baked Occlusion:** an ambient occlusion map baked for the mesh, plugged in through a
  *Separate Color* node's Red.
- **Mirror:** shows the scene reflected, tinted by *Base Color*. See [Mirrors](#mirrors).

It's a node group inside: Blender draws it as it would those nodes, and the export lays them
out in the material while it runs. Inputs a setting makes meaningless hide, unless something
is plugged into them.

- **Export with the add-on.** Blender's own *File → Export → glTF 2.0* can't read the
  node, so a material exported that way comes out mostly blank.
- **Keep it in the material itself**, not inside a node group of your own: the export only
  lays out the nodes it finds in the material, and Check doesn't see one inside a group.
- **A material linked from another .blend** can't be laid out, so it exports blank: make it
  local first (*Object → Relations → Make Local*).

**Converting.** *Material Properties → CharPaper* converts the active material: **Convert to
CharPaper Surface** replaces a Principled BSDF, or the unlit setup, and the cutout, refraction
and occlusion nodes around it; it says which inputs it left out because the app doesn't draw
them. **Convert to Principled BSDF** lays the node's insides out in its place, so the material
needs no add-on: anyone opening the .blend without it sees a red, empty node otherwise. A
mirror becomes the plain metal it shows in Blender; converting back doesn't make it a mirror
again, so tick *Mirror* once more. The buttons below do every material of the suite's skins
and environments.

## What comes over

| Principled BSDF input | In the app |
|---|---|
| *Base Color*, *Metallic*, *Roughness*, *Alpha*, *Normal* (through a Normal Map node), *Emission Color* and *Strength* | Yes, values and textures. |
| *Transmission Weight*, *Coat Weight*, *Coat Roughness*, *Coat Normal*, *Specular IOR Level*, *Specular Tint*, *Anisotropic*, *Anisotropic Rotation* | Yes, values and textures. |
| *IOR* | Only along with transmission or specular. |
| *Sheen*, *Subsurface*, *Thin Film*, *Coat Tint* | No. |

- **One Mapping node per material.** The app places every texture of a material the way
  its base color texture is placed. A normal map scaled by its own Mapping node lines up
  wrong.
- **Animating a material doesn't come over.** For a screen, use a GIF: see
  [A screen that plays a GIF](environment.md#a-screen-that-plays-a-gif).

## Transparency

Blender 4.2 dropped the material's *Blend Mode* setting, and the glTF exporter doesn't
read one anyway: it works out the kind of transparency from what feeds the **Alpha** input.

With a CharPaper Surface, pick the kind with its *Transparency* setting and plug the
image's *Alpha* into its Alpha. With a Principled BSDF:

| Kind | In glTF | How to get it |
|---|---|---|
| **Solid** | Opaque | Nothing plugged into Alpha, slider at 1. |
| **Cutout**: each pixel shown or not, nothing in between | Mask | Alpha through a **Math** node set to **Round** (cut at 0.5), or to **Greater Than** with your cutoff as its second value. Or `1 − (alpha < cutoff)`: a *Less Than* node, then a *Subtract* node with 1 on top. |
| **See-through**: partly shows what's behind | Blend | Anything else: a texture's Alpha plugged straight in, or the Alpha slider below 1. |

The same goes for a Mix Shader with a Transparent BSDF in its first slot, as for a
see-through screen: its *Fac* counts as the alpha.

### Dithered or Blended

A see-through material is drawn the way its *Material → Settings → Render Method* says,
as EEVEE draws it:

- **Dithered**, Blender's default: solid pixels with gaps between them, more gaps the more
  see-through it is. Every pixel is in front or behind on its own, so overlapping hair cards
  and panes of glass are always in the right order; its shadow is as see-through as it is;
  and depth of field, fog and ambient occlusion treat it as the surface it is. Ink strokes
  leave it alone. With **TAA** anti-aliasing the pattern changes every frame and blends into
  smooth transparency. With **MSAA 4x** each pixel is split four ways, so the pattern is four
  times finer: smooth from a little way off, faintly grainy close up. **MSAA 8x** splits it
  eight ways, on graphics cards that can, and is twice as fine again. With anti-aliasing
  off it looks grainy, like a fine screen.
- **Blended**: mixed over what's behind, smooth with any anti-aliasing. But:
  - **It's sorted per object, not per face.** Of two blended objects the farther is drawn
    first, but the faces inside one object are drawn in whatever order they're stored: a
    mesh of overlapping hair cards shows inner cards over outer ones.
  - **It casts a solid shadow** wherever its alpha is above about 5%. Untick *Object →
    Visibility → Ray Visibility → Shadow* on it to cast none.
  - **The effects that need the scene's depth don't see it.** Depth of field blurs it as
    much as whatever is behind it, fog in front of it is the fog in front of the wall behind,
    strokes of what's behind show through, and with TAA a moving blended part smears.

Leave it on **Dithered** unless the grain bothers you on a surface that's alone in its
spot: a single window or a bottle. Outfit pictures (the tiles in the Character tab) draw
every see-through material blended, since a still picture can't smooth the grain.
*Transmission* (glass that bends light) always has the Blended depth limits.

## Hair, lashes and lace

Both work:

- **Dithered see-through** keeps soft strand edges, and sorts and shadows properly. Under
  TAA it looks like Blender's viewport, under MSAA nearly so; with anti-aliasing off it's
  grainy.
- **A cutout** has hard edges, but no grain with any anti-aliasing:
  1. Plug the image's *Color* into *Base Color*.
  2. Set a CharPaper Surface to **Cutout** and plug the image's *Alpha* into its Alpha; the
     *Cutoff* makes strands thinner or thicker. With a Principled BSDF instead, add a
     **Math** node set to **Round**, plug the image's *Alpha* into it, and its result into
     the Principled BSDF's *Alpha*; or **Greater Than**, with the cutoff as its second value.

Leave **Backface Culling** unticked for cards seen from both sides. A cutout's edges
stair-step a little; TAA smooths them best, MSAA only the mesh's own edges. The app
makes smaller copies of every texture for distant views (mipmaps) and keeps a cutout's
strands as thick at a distance as close up, so hair doesn't thin out or flicker away.

## Glass

Two kinds:

- **See-through glass:** a See-through material with a low Alpha. Dithered needs nothing
  special. For Blended glass, keep each piece its own object so they sort against each other,
  tick **Backface Culling** on closed shapes, and untick the object's *Shadow* visibility
  unless it should cast a full shadow.
- **Glass that bends light:** *Transmission* at 1. On its own it's a thin sheet, a window
  pane: what's behind shows through tinted by *Base Color*, but not bent. For solid glass, a
  bottle or water, that bends what's behind by its *IOR*, turn on the CharPaper Surface's
  **Refraction**, set *Thickness* to how thick the glass is, and plug its *Volume* output
  into the Material Output's *Volume*. *Thickness* is in the object's own units, so it
  scales with the object: apply the scale (*Ctrl+A → Scale*) for it to be in meters.
  *Absorption Color* tints the light the farther it goes inside: it's the color white
  light has after *Absorption Distance*.

  With a Principled BSDF, the same takes a **Volume Absorption** node in the Material
  Output's *Volume* (its *Density* is 1 / the distance) and a node group named **glTF
  Material Output** with a *Thickness* input, which Blender's glTF exporter looks for by its
  name. Convert to CharPaper Surface reads both.

The app draws only opaque things through bending glass: see-through ones behind it are left
out of what it bends.

## Mirrors

An environment's mirror shows the room, the character and the sky reflected, live. Tick
**Mirror** on a CharPaper Surface: the node then takes only *Base Color*, which tints what the
mirror shows; a texture there adds smudges or a colored glass. In Blender it shows as a
perfect metal, which Cycles draws as a mirror, and EEVEE too with *Render Properties →
Raytracing* ticked; without it EEVEE reflects only the sky.

- **A flat mesh**, such as a plane, lying along two of its object's axes: turn the object,
  not the faces in Edit Mode. Check says when it isn't. Each mesh with the material is a
  mirror of its own.
- **Environments only.** On the character, a mirror shows as Blender's metal.
- **One or two.** Each mirror in sight draws the scene once more, so it costs about as much
  as another screen. The viewer can draw mirrors at half their pixels, or not at all.
- **What shows with Mirrors off is up to you.** With the viewer's *Mirrors* off, a mirror
  isn't drawn, and whatever is behind it shows: put a second plane there, with a material
  of its own, a dull metal say, a few millimeters behind the mirror so the two don't
  flicker against each other. The mirror never shows that plane, nor anything else behind
  it. Without one, the wall behind shows through, or nothing. A plane in front of the mirror
  covers it with Mirrors on too.
- **It may move with its object**, in a clip, but not bend with an armature.

What the reflection leaves out:

- **Fog, ambient occlusion and ink strokes.** It shows the sky and the lighting as the room
  has them.
- **Other mirrors**, and blur: it's always sharp, whatever the *Roughness*.
- **Smooth dithering.** Dithered see-through things, hair cards say, look grainy in it, as
  with anti-aliasing off. Make what will be seen in the mirror a cutout, or Blended.
- **The far side of what faces the camera.** A sprite or card that
  [turns to the camera](facing-camera.md) turns to the viewer, so the mirror shows its back:
  nothing, with *Backface Culling* ticked.

Depth of field blurs a mirror by how far the mirror is, not by how far what it shows is.

## One side or both

Blender shows both sides of a face unless *Material → Settings → Backface Culling →
Camera* is ticked, and the app follows that checkbox. A new material has it unticked, so
everything shows both sides by default.

- Tick it on **closed meshes**: bodies, heads, props. It's a little faster.
- Always tick it on a **closed Blended mesh**. Otherwise its back faces can be drawn over
  its front ones. Dithered ones sort their faces themselves.
- Leave it unticked on **cards and single planes** seen from both sides: hair cards,
  leaves, a flag.

## Glow

- **Emission** on the Principled BSDF glows and lights nothing else: an emission of
  *Strength* 1 shows as bright as in Blender, and darkens or brightens with the exposure like
  everything else. Bright enough, it blooms.
- **Unlit**: tick a CharPaper Surface's **Unlit**, or plug the image's *Color* straight into
  the Material Output's *Surface* (or use a *Background* shader). The app shows the color as
  it is, ignoring the lights **and the exposure**. Right for a screen or a sign that should
  look the same in any light.
- An **Emission shader** on its own exports as a black base color with the image as its
  glow. That glows fine, but a GIF never shows on it: the app plays GIFs on the base color.
  Use the unlit setup for a GIF screen.

## Normal maps

Image Texture set to **Non-Color**, into a **Normal Map** node left on **Tangent Space**,
into *Normal*. Other spaces don't come over, and neither does a Bump node: bake it to a
normal map.

Blender and glTF both use the OpenGL convention (green up). A map made for DirectX (green
down) looks lit from the wrong side in both; invert its green channel. Keep **Tangents**
ticked in the add-on's export settings.

## Textures

- **PNG for anything with transparency.** JPEG has no alpha, so alpha read from a JPEG is
  solid everywhere. The add-on's JPEG image setting is safe: textures that carry alpha stay
  PNG.
- **No WebP.** The app can't load it, so leave the image setting on *Automatic* or *JPEG*.
- **2K is plenty** for a character seen on a desktop.
- **Mipmaps are made for you.** The app makes each texture's smaller copies when the
  character loads: about a third more video memory, and a moment of work (a 4K texture
  takes about a quarter of a second, a 2K one a fifteenth).

## Vertex colors

The app multiplies the base color by a mesh's color attribute whenever the mesh comes
with one. With *Vertex colors* on *Used by materials*, the exporter can still ship a color
attribute no material uses (seen in Blender 4.2 and 5.2), so a mask you painted for baking
tints the mesh in the app. Delete color attributes you don't need, or set *Vertex colors* to
*None* in the add-on's export settings.

## Warnings about materials

- **"…is see-through with Render Method Blended"** on a skin: see
  [Dithered or Blended](#dithered-or-blended). Set it back to Dithered unless you want the
  blending and its limits.
- **"…is Blended and shows both sides"**: tick *Backface Culling* unless both sides must
  show. A blue tip.
- **"…takes alpha from a JPEG"**: save that image as a PNG and load the PNG.
- **"…Sheen / Subsurface doesn't come over"**: a blue tip; the app shows the material without.
  Convert to CharPaper Surface leaves them out.
- **"…has a CharPaper Surface that isn't plugged into the Material Output's Surface"**: plug
  it in, or delete it; whatever is plugged in is exported.
- **"…is set to Cutout (See-through), but nothing is plugged into its Alpha"**: a blue tip; it
  shows solid. **"…a Cutout with an Alpha typed in"**: a cutout needs a texture's Alpha.
- **"…has Refraction on, but its Volume output isn't plugged in"**, **"…with a Transmission
  of 0"**, **"…with a Thickness of 0"**: see [Glass](#glass).
- **"…mirror isn't flat"**, **"…is flat, but tilted inside its object"**: see
  [Mirrors](#mirrors). **"…has 3 mirrors"**: a blue tip about the cost.
  **"…a mirror, but only an environment's mirrors reflect"**: on a skin.
- **"…placed by different Mapping nodes"**: give all the material's textures one Mapping
  node, or bake the placement into the images.
- **"…glows through an Emission shader"** on a GIF's material: see [Glow](#glow).
- **"…painted color attributes no material uses"**: see [Vertex colors](#vertex-colors).

---

← [An outfit (skin)](outfit.md) · [All recipes](../making-a-character.md#recipes) · [An animation](animation.md) →
