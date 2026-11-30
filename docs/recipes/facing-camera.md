[CharPaper](https://github.com/Zira3l137/CharPaper) › [Docs](../README.md) › [Making a character](../making-a-character.md) › [Recipes](../making-a-character.md#recipes)

# Things that face the camera

A tree made of flat cards, a sprite, a glow, a sign that's always readable: aim it at a
camera with a constraint, as you would for a Blender render, and the app turns it towards
**whichever camera shows the scene**: your own cameras, and the orbit camera wherever the
viewer drags it, parallax included.

**On this page:** [Setting it up](#setting-it-up) · [Which constraint](#which-constraint) · [What it works on](#what-it-works-on) · [Worth knowing](#worth-knowing)

## Setting it up

1. Select the object, or the bone in Pose Mode.
2. *Object Constraint Properties* (or *Bone Constraint Properties*) → **Add Object
   Constraint** → **Damped Track**, **Locked Track** or **Track To**.
3. Set its **Target** to a camera. Any camera does; the app swaps in the one showing.
4. Pick the axes until it faces the camera in the viewport, as in Blender.

That's all. On export the add-on writes the constraint into suite.toml as
`faces_camera`, and leaves it out of the model: the file has the object as it stands with
the constraint muted.

## Which constraint

| Constraint | What it does | Good for |
|---|---|---|
| **Damped Track** | Swings the *Track Axis* straight at the camera, the shortest way. | Glows, round sprites. |
| **Locked Track** | Turns only around the *Lock* axis. | Tree cards and grass: they turn to you but stay upright. |
| **Track To** | Points the *Track Axis* at the camera and keeps the *Up* axis up. *Target Z* takes "up" from the camera instead of the world. | Signs and text that should stay level. |

The constraint's *Influence* comes over: 0.5 turns it halfway.

## What it works on

- **Objects in an environment**: props, planes, empties with things parented to them.
- **Objects and bones of the character**: a bone of the armature, or an object of a skin.
- **Bones of a prop's armature.**

Not on:

- **Lights and cameras.** Parent the light to an empty and aim the empty.
- **A skinned mesh** (one with an Armature modifier): glTF moves it only by its bones.
  Aim a bone, and weight the mesh to it.
- **A gaze or physics bone**: those already turn by themselves, and the two would fight.
  Add a bone of its own under it.

**Check** warns about each of these.

## Worth knowing

- **Put it last in the constraint stack.** The app turns it after everything else, as if it
  were at the bottom. Only one camera-aimed constraint counts per object or bone; the first.
- **World Space only.** Leave *Owner* and *Target* space as World.
- **Animation still plays.** A clip that turns the object sets where Damped and Locked Track
  start from, as in Blender; Track To ignores it, as in Blender.
- **Children turn with it**, so a card under an aimed empty turns too.
- **In a [mirror](materials.md#mirrors) it shows its back**, since it faces the viewer, not
  the mirror. Untick *Backface Culling* on it if it should show there.
- **Small flat things with shadows** cost a little each frame, since their shadows move as
  they turn. Untick *Object Properties → Visibility → Shadow* on sprites that don't need one.

---

← [Fog and light shafts](fog.md) · [All recipes](../making-a-character.md#recipes) · [A camera](camera.md) →
