[CharPaper](https://github.com/Zira3l137/CharPaper) › [Docs](README.md)

# Translating, building and icons

## Translating the panel

English is built in. To add a language:

1. Copy [`crates/charpaper-ui/i18n/en-US/charpaper_ui.ftl`](https://github.com/Zira3l137/CharPaper/blob/main/crates/charpaper-ui/i18n/en-US/charpaper_ui.ftl)
   to `locales\<tag>\charpaper_ui.ftl` next to `charpaper.exe`, where `<tag>` is a
   language tag such as `de-DE`.
2. Translate the text after each `=`. Leave the names before it as they are.
3. Restart CharPaper and pick the language in **Settings → Interface**.

A line you leave out shows in English, so a half-done translation works. Russian comes
with the app. Translations are welcome as pull requests into [`locales/`](https://github.com/Zira3l137/CharPaper/tree/main/locales).

## Building from source

Use [Rust](https://rustup.rs) 1.95 or newer. The Bevy version in `Cargo.lock` requires 1.95.
On Windows, install the MSVC build tools offered by rustup.

```
cargo run --locked -p charpaper -- --windowed
cargo build --locked --release -p charpaper
```

- The app looks for `characters` next to the executable, so under `cargo run` that is
  `target\debug\characters`.
- A release build takes a long time. It trades build time for speed everywhere it can.
- `--features diagnostics` adds troubleshooting options such as `--inspect`, and
  `--features profile` connects the app to the Tracy profiler.

### Contributing changes

Use stable rustfmt. The root `rustfmt.toml` supplies the shared settings. Keep optional
nightly settings such as `imports_granularity` and `group_imports` in your editor's
local configuration. Run `cargo fmt --all` to format the workspace.

These checks work without compiling Bevy. For Clippy, substitute the core crate you
are working on.

```
cargo fmt --all --check
cargo test --locked -p charpaper-anim -p charpaper-bake -p charpaper-drivers -p charpaper-gaze -p charpaper-gltf -p charpaper-pack -p charpaper-suite
cargo clippy --locked --all-targets -p charpaper-suite
```

Use names from the domain, such as suite, stage and look. Prefer concrete types and
functions, and extract shared logic when it gives a behavior one owner. Keep the core
crates independent of Bevy and put platform-specific wallpaper code behind
`WallpaperBackend`.

Keep formatting and file moves in their own commits. When a regression test fails on the
previous commit, include it with its fix. Say which checks you ran and which still need
to run.

### Crate map

The code is split so that the Windows-specific part stays small and another system can be
added beside it:

| Crate | What it does |
|-------|--------------|
| `charpaper` | The executable: start-up, command line, saving, frame pacing. |
| `charpaper-scene` | Stage lifecycle, actors, cameras and rendering. AO, strokes, TAA and depth of field live in its `post` module. |
| `charpaper-ui` | The panel and the performance overlay. |
| `charpaper-suite` | Reads a suite folder and suite.toml. No engine inside, so it's quick to test. |
| `charpaper-pack` | Reads and writes the [suite pack](chr-format.md), `suite.chr`. |
| `charpaper-gltf` | Writes a suite's glTF files from what the add-on reads out of Blender, as Blender's exporter would. |
| `charpaper-py` | The Blender add-on's Python module, `charpaper_pack`: packs, sky baking, and the glTF files of a packed export. |
| `charpaper-bake` | Makes the sky files from a panorama. |
| `charpaper-anim` | Reads animation clips and mixes them into poses. |
| `charpaper-drivers` | Runs Blender's shape key drivers. |
| `charpaper-gaze` | Works out where the character looks, and how neck, head and eyes share the turn. |
| `charpaper-audio` | Sound. |
| `charpaper-settings` | Saved viewer choices and live resources shared by the app, scene and panel. |
| `charpaper-monitor` | Measurements for the performance overlay. |
| `charpaper-wallpaper` | What any system must provide to be a wallpaper. |
| `charpaper-windows` | How Windows provides it. |
| `charpaper-tray` | The notification-area icon and its menu. |
| `charpaper-update` | Downloads and installs app updates. |

The Blender add-on is in [`tools/blender/charpaper_exporter`](https://github.com/Zira3l137/CharPaper/tree/main/tools/blender/charpaper_exporter).

### Scene and pose scheduling

A `Screen` represents an app window. Its `ShowsStage` points to a stage ID, so several
windows can show one running scene. The stage entity owns the suite, character, environment and
view. Each window gets a camera under that view. In `PreUpdate`, `ScreenSync` reconciles those
entities before the panel follows them.

`FocusedStage` follows the cursor over these screens and keeps the last valid stage when the
cursor leaves. Use `Focused<T>` and `FocusedMut<T>` in systems that read or change a component
on that stage. Use `focused_changed<T>` when a change in focus should refresh the result.

In Bevy's `Update` schedule, `SceneSet::Switch` swaps the active suite, `Fill` applies the initial picks and resets the
stage timeline, and `Run` applies current picks and binds loaded assets. Bevy applies queued
`Commands` at the ordering boundaries so downstream systems can see new entities and components.

Asset loading can take several frames. Adding a `WorldAssetRoot` requests an instance. Bevy's
`SpawnScene` schedule runs after `Update` and sends `WorldInstanceReady` when the instance exists.
Systems that need its bones or meshes use that readiness signal. Clip binding separately checks
`Assets<ClipAsset>` each frame and picks up clips as they arrive.

`ClipLoader` reads a clip's JSON and any companion GLB for the `charpaper-anim` mixer.
Bevy loads the scene assets. Its `morph` feature renders the shape key weights written by
scene systems.

The pose systems run in `PostUpdate`. `crates/charpaper-scene/src/schedule.rs` declares their order.

| Order | Work |
|-------|------|
| Clock | Advance the stage's timeline, shared by the character and its props. |
| Mix | Blend the character's clips, then write its skin shape keys. Props bind loaded clips, then mix their own poses. Both mixers queue sounds for clip cues crossed this frame. |
| Aim, face, physics | Apply cursor gaze, then camera-facing constraints, then spring physics. Each reads the pose written by the earlier steps. |
| Transform propagation | Bevy builds each `GlobalTransform` from the entity's local `Transform` and its ancestors. |
| Correctives | Shape key drivers read current local and global transforms and write their corrective weights. |

The character and prop mixer chains share a phase. Bevy schedules them according to their data
access. Camera following runs after transform propagation, and mirrors and shadow cascades use
the camera pose it writes. Look and fog updates follow the environment's scene-root setup. Work
that needs the environment's spawned meshes still waits for `WorldInstanceReady`.

#### Shape key drivers

CharPaper reads the exporter's `<skin>.drivers.json`. Drivers can use simple Blender
expressions or average, sum, min and max. Inputs can read rotation differences, bone
distances, transform channels and shape keys on the same skin. The driver applies its
curve, then clamps to the shape key's slider range.

World channels use the rig as exported. Local channels compare a bone's current transform
to its rest transform in the bone's axes. If the exporter leaves out a helper bone, the
runtime keeps it at its rest offset from its nearest exported ancestor. That assumes
the helper and any omitted ancestors stay fixed. Blender's raw channels before constraints
can differ from the final pose that CharPaper sees.

Drivers read the current frame's pose after transform propagation. A driver that reads a
shape key follows the driver for that key. When a cycle blocks the remaining drivers,
CharPaper logs it, runs the first remaining file entry and resumes dependency ordering.

Regenerate the Blender reference poses from the repository root, then run the scene test.

```
blender -b --factory-startup --python-exit-code 1 --python tools/blender/compare/driver_poses.py
cargo test --locked -p charpaper-scene character::drivers::tests
```

### Saved settings and panel rows

The binary reads `SavedState` from `state.toml` and installs its resources before adding the
runtime plugins. `SavedResources` reads the global choices. The scene's `StageMemories` supplies
stage choices, including stages whose monitors are disconnected. The binary's `StatePlugin`
writes a settled snapshot or saves immediately on normal exit. Live resources such as
`Monitors` and `UpdateStatus` are rebuilt on each run.

To add a setting row:

1. Find the section in `crates/charpaper-ui/src/tabs/`. Use the existing `row` builders.
2. Set the row's label and help using Fluent keys. The `show` function reads the value and
   returns the displayed state. The `change` function translates the user's click, drag or
   wheel step into an edit. Use `FocusedWorld` for a stage component and a resource for a
   global setting.
3. When the row reads a new resource or stage component, add the dependency to
   `row/refresh.rs` so external changes refresh both its display and section summary.
   Check focus changes and the relevant mouse controls on a running panel.

### Extending a backend or render pass

The binary turns diagnostic flags into native options. Its `wallpaper/platform.rs` chooses
a backend. Implement `WallpaperBackend` in a platform crate. Keep platform handles, FFI
and callbacks there. Document who owns each handle or pointer and which thread can use it.
Try attach, move, detach, recovery and monitor changes on the target OS.

For an effect, keep GPU commands and shaders together under `charpaper-scene/src/post/`
and apply viewer settings from the scene. Bevy extracts components for the render world.
The `Core3d` schedule runs the GPU passes. Keep the ordering in `PostPass` explicit when
two passes both read and replace the view image. Ambient occlusion and strokes run before
fog. TAA runs after fog. Depth of field follows early post-processing and precedes final
post-processing. Compare the effect with TAA, MSAA and adjacent passes enabled.

#### Bevy upgrades

Search the Rust source for `BEVY 0.19:` when upgrading. Review these areas against the
target Bevy revision and exercise each affected render path.

| Code | What to check |
|------|---------------|
| `bevy_fixes.rs` | Switch TAA off and check that the prepass drops the old background motion-vector pipeline. |
| `shape_keys.rs` | Show a morphed mesh for the first time, then keep it still under TAA. Check that its weights and their motion vectors are correct. |
| `stage.rs` | Check lights and shadows on separate stages. Cluster assignment needs to respect render layers. |
| `charpaper-ui/src/fonts.rs` | Reopen the panel and tune a setting. Check that repeated layout of system text does not grow the font atlases. |
| `fog/pass.rs` and `shadows/cache.rs` | Review the copied fog pass and the shadow-view cache against Bevy's shader bindings, texture allocation and light preparation. |

### The add-on's Python module

The add-on packs suites and bakes skies through `charpaper_pack`, a Python module written
in Rust, in [`crates/charpaper-py`](https://github.com/Zira3l137/CharPaper/tree/main/crates/charpaper-py), so it runs the app's own code
for both. A packed export also writes its model, skin, environment, camera and clip files
through it, with [`crates/charpaper-gltf`](https://github.com/Zira3l137/CharPaper/tree/main/crates/charpaper-gltf), which is much faster
than Blender's glTF exporter. It's built as a wheel with [maturin](https://www.maturin.rs),
1.9.4 or newer:

```
pip install maturin
maturin build -m crates/charpaper-py/Cargo.toml --out dist
pip install dist/charpaper_pack-*.whl
python -m unittest discover crates/charpaper-py/tests
```

- One wheel per system fits every Blender from 4.2 on, since it's built for Python's stable
  ABI from 3.11 up.
- It builds with the `wheel` profile: the release profile, except that a panic becomes a
  Python exception instead of closing Blender.
- [`charpaper_pack.pyi`](https://github.com/Zira3l137/CharPaper/blob/main/crates/charpaper-py/charpaper_pack.pyi) describes everything
  the module offers, for editors and for reading.
- The Build workflow makes and tests a wheel for each platform Blender runs on, Linux's in a
  manylinux_2_28 container so it runs on every glibc Blender does, and
  `packaging/addon_zips.py` puts each in its own add-on zip.
- On Windows the rest of the workspace builds without Python installed. On Linux,
  `cargo build` needs a Python 3.11 or newer to link this crate against.

### Working on the add-on from a checkout

Link the add-on's folder into Blender's user extensions, so Blender loads it straight from
the checkout and every change shows after a restart. On Windows, from the repository root,
with Blender closed and the add-on not installed from a zip:

```
cmd /c mklink /J "%APPDATA%\Blender Foundation\Blender\4.2\extensions\user_default\charpaper_exporter" tools\blender\charpaper_exporter
```

On Linux the folder is `~/.config/blender/4.2/extensions/user_default/`, on macOS
`~/Library/Application Support/Blender/4.2/extensions/user_default/`, and `ln -s` links it.
Then enable *CharPaper Exporter* in *Edit > Preferences > Add-ons*.

The link brings the Python files only. Blender installs `charpaper_pack` with the add-on only
from a zip that carries its wheel, so install the module into Blender's own Python yourself,
and again after every change to `charpaper-py`, `charpaper-gltf` or `charpaper-pack`:

```
maturin build -m crates/charpaper-py/Cargo.toml --out dist
"<blender>/4.2/python/bin/python" -m pip install --force-reinstall --no-deps dist/charpaper_pack-<version>-*.whl
```

- Close Blender first: on Windows it holds the module's file open, and pip can't replace it.
- Blender in Program Files needs an administrator's terminal for the second line.
- Each Blender version has its own Python and extensions folder: do both for each you test.
- The panel shows *Export unpacked* once Blender finds the module, and says it isn't
  installed when it doesn't.
- A module older than the Python files fails the export with *the charpaper_pack module at …
  doesn't match this add-on*, naming the folder Blender loaded it from. Install it again.

### Checking packed exports against Blender's

A packed export writes the model, skins, environments, cameras and clips with `charpaper_pack`
instead of Blender's glTF exporter, and they should come out the same.
[`tools/blender/compare`](https://github.com/Zira3l137/CharPaper/tree/main/tools/blender/compare) checks that. It builds a test character
and exports it both ways three times: as it is, with *Deform bones only*, and with every second
frame. Then it compares every model, skin, environment, camera and clip file between the two,
vertex by vertex and frame by frame:

```
blender -b --factory-startup --python tools/blender/compare/run.py -- <work folder>
```

Blender's Python needs `charpaper_pack` for this, installed as
[above](#working-on-the-add-on-from-a-checkout), or run the script with the
[bpy module](https://pypi.org/project/bpy/) from PyPI in a virtual environment that has the
wheel. It takes about 20 seconds and prints each difference it finds, if any.
Run it after changing `charpaper-gltf`, `gltf_write.py`, `clips.py`, `isolate.py` or
`image_cache.py`, and with each Blender version the add-on supports. It also fails when an
export leaves data behind in the .blend.

[RELEASING.md](https://github.com/Zira3l137/CharPaper/blob/main/RELEASING.md) explains how versions and nightly builds are made.

## File format compatibility

Use the Blender exporter shipped with the app release when checking an export. Include the
app and exporter versions when reporting a problem from a nightly or development build.
The file formats have independent versions.

| File | Supported input |
|---|---|
| `suite.toml` | Schema 2, including legacy `brightness` and named `background_blur` values. New exports use `sky_strength` and numeric blur. |
| `suite.chr` | Pack format 1. See the [pack layout and limits](chr-format.md). |
| A clip's `.json` | Clip format 1. |
| `state.toml` | Settings format 1 and older unversioned saves. Opening a newer version puts settings in read-only mode. |

Keep existing schema-2 exports readable. An optional field can be added to the same
schema when an older export without it still behaves the same. Update the exporter,
schema and validation tests together. An incompatible format change needs a version
decision and a documented conversion that works from an existing export, including
when its original Blender project is unavailable.

Manifest types live under `charpaper-suite/src/manifest/`. Keep validation and asset
resolution under `charpaper-suite/src/layout/`. When adding a field, update
`schemas/suite.example.toml`, the matching Blender export code and the relevant guide.
Use this command in PowerShell to regenerate `schemas/suite.schema.json` and then verify it.

```powershell
$env:CHARPAPER_UPDATE_SCHEMA = '1'
cargo test --locked -p charpaper-suite --test schema committed_schema_matches_the_manifest_types
Remove-Item Env:CHARPAPER_UPDATE_SCHEMA
cargo test --locked -p charpaper-suite
```

## The panel's icons

The panel draws its icons from a font of its own,
[`crates/charpaper-ui/assets/icons.ttf`](https://github.com/Zira3l137/CharPaper/blob/main/crates/charpaper-ui/assets/icons.ttf), made from the
SVGs in [`resources/icons`](https://github.com/Zira3l137/CharPaper/tree/main/resources/icons). To add or change an icon:

1. Draw it as lines on a 24×24 grid, 2 units thick, as the others are. Copy one of them for
   the `<svg>` line at the top, which sets that up. `fill="currentColor"` fills a shape too,
   and `stroke="none"` leaves its line out. Only `path`, `circle`, `rect`, `line` and
   `polyline` are understood, without transforms.
2. Save it in `resources/icons` under a lower-case name with underscores, such as
   `arrow_left.svg`. In Rust it's then `Icon::ArrowLeft`.
3. Run the script, which needs two Python packages:

   ```
   pip install fonttools skia-pathops
   python tools/icons.py
   ```

   It writes the font and `crates/charpaper-ui/src/icons/glyphs.rs`, the icons' names in
   Rust. Commit both with the SVG.

Show icons at 16 pixels or larger: any smaller and their lines blur.

## The docs website

The pages in `docs/` are also the [docs website](https://zira3l137.github.io/CharPaper/docs/),
built with [mdBook](https://rust-lang.github.io/mdBook/) whenever `docs/` changes on main.
Write them as before; they read the same on GitHub.

- **A new page** goes into `docs/SUMMARY.md` too, which is the website's sidebar. A page left
  out of it isn't on the website.
- **Images** go in `docs/images/<page>/`, linked as usual.
- **Links out of `docs/`** are full GitHub addresses: a relative one works on GitHub but not
  on the website.
- **The path at the top of a page and the links at its bottom**, after a `---`, are for
  GitHub: the website hides them. A `---` anywhere else in a page stays.
- **Preview it:** install mdBook (`cargo install mdbook`, or `mdbook.exe` from its releases),
  then `mdbook serve docs --open` from the repository's folder. It reloads as you save.
- **The Russian docs** are in `docs/ru/`, page for page: the same file names, the same
  headings in the same order, and a `SUMMARY.md` of their own. A change to an English page
  belongs in its Russian twin too; say so in the pull request if you can't write it. The
  website builds them into `docs/ru/`, and the RU and EN buttons in the top bar switch
  between twins. `mdbook serve docs/ru --open` previews them, without the site's own styles.

---

[All docs](README.md)
