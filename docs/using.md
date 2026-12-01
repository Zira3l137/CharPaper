[CharPaper](https://github.com/Zira3l137/CharPaper) › [Docs](README.md)

# Using CharPaper

**On this page:** [Getting started](#getting-started) · [The panel](#the-panel) · [The tray icon](#the-tray-icon) · [The mouse on the desktop](#the-mouse-on-the-desktop) · [Several monitors](#several-monitors) · [When it pauses](#when-it-pauses) · [Where your settings live](#where-your-settings-live) · [Updating](#updating) · [When something goes wrong](#when-something-goes-wrong) · [Command line](#command-line)

## Getting started

You need Windows 10 or 11 (64-bit) and a processor with AVX2. Most made since 2013 have
it; some budget Pentium, Celeron and Atom chips don't, and on those CharPaper won't start
at all.

1. Download one of the two above. You get a `.zip` file.
2. Right-click the file, choose **Extract All…**, then **Extract**. Extract it somewhere
   in your own folders, like Documents, not into Program Files: CharPaper saves its
   settings next to itself and can't write there.
3. Put a character into the `characters` folder. **CharPaper comes with none.** A
   character is a folder, like `characters\aki`, that you got from its author or
   [made yourself](making-a-character.md).
4. Double-click **charpaper.exe**.
5. If Windows shows "Windows protected your PC", click **More info**, then **Run anyway**.
   CharPaper isn't signed, which is why Windows doesn't recognize it yet.

To quit, click the power button at the top of the panel, or **Quit** in the menu of
CharPaper's icon by the clock.

To update, see [Updating](#updating).

## The panel

The panel sits at the right edge of the screen. The double arrow at its top hides it, and
the small arrow button left on that edge brings it back. With **Auto-hide button** on in the Settings tab, that button
disappears a few seconds after you move the pointer away, and comes back as soon as you
point at its spot on the edge.

- **Point at a setting** or a button, and the line at the bottom of the panel says what it
  does.
- **Turn the mouse wheel over a value** to change it. Anywhere else on the panel, the
  wheel scrolls.
- **Drag along a number's track** to change it, a step for every few pixels, as you would
  drag a number field in Blender.
- **Click a section's title** to fold it away.

| Tab | What's there |
|-----|--------------|
| **Character** | Which character, a tile each with a close-up of it, its outfit and the outfit's parts (a tag each, to click on and off), **Pose & face** (animation and expression), **Place** (environment, camera, **Lock orbit**, and **Parallax**, the camera turning to show more of the pointer's side), the **Cursor** section (whether the character follows the cursor, how strongly, and whether it reacts to clicks) and the **Physics** section (whether hair and clothes swing, in high quality, in the wind, and when the pointer brushes them). |
| **Look** | **Lighting** (sky strength and rotation, whether the sun follows the sky, the background and its blur, shadows), **Color** (view transform, exposure, white balance, saturation, contrast, LUT), then an effect to a section: bloom, depth of field, fog, ambient occlusion, ink strokes, and film (vignette, grain, aberration). |
| **Sound** | **Mute**, **Quiet while others play**, volume for everything, and for music, ambience and the character's sounds each, and with more than one stage, which one you hear: **Follows the pointer**, or the stage in **Sound from**. What's playing, which of the environment's tracks it is, and buttons under it for the playing order (in order, shuffle or repeat one), the track before, play and pause, and the next track. Under them, **Track** lists every track to pick one from. |
| **Performance** | The quality preset, frame rate limit and render scale, when to pause, and in **Advanced** what the presets set one by one, with the performance overlay. |
| **Settings** | Wallpaper or window, the graphics card on a computer with two, start with Windows, updates, monitors, and the panel's language, colors, size, side and auto-hiding button. |

A row only shows when it has something to offer. No camera row means the character has no
extra cameras; no **Follow cursor** row means its author didn't set gaze up, and no
**Reactions** row means the character has no hotspots. The **Physics** section shows only
for a character whose hair or clothes swing, and **Wind** only in an environment with wind.
Fog shows only in an environment with fog, and Depth of field only through a camera that
asks for it. A setting's finer rows hide while it's off.

Some sections start folded, and a folded section says at the end of its title how it's
set, such as whether an effect is on. While you've changed how the character looks, a bar
at the top of the Look tab offers **Restore defaults**, which takes the picture back to how
the character's author set it.

The **Performance** tab opens with the presets, which set everything that trades looks for
speed at once:

- **Fastest** turns off everything costly (fog, depth of field, ambient occlusion, mirrors)
  and the effects (bloom, strokes, vignette, grain, aberration), and draws at half
  resolution.
- **Moderate** stays off what's costly, but keeps cheap fog, the film effects, and mirrors
  at half their pixels.
- **Fancy**, the one you start with, puts the picture first and only holds back where the
  cost outgrows what it shows.
- **Best** sets everything to its most.

Change any of those settings yourself and the preset becomes **Custom**. CharPaper keeps
that mix of yours while you try a preset, and picking **Custom** brings it back. Each
stage has its own preset, except for shadow quality: every stage shares it, so a preset
picked on one monitor changes shadows on all of them. While a preset keeps an effect
off, its row shows Off; turning it up brings it back at the character's own amount.

On a laptop with two graphics cards, CharPaper draws on the faster one. **Settings → App →
Graphics card** switches it to the power-saving one, often built into the processor, which
spends less battery; CharPaper restarts to switch.

If your computer struggles, pick **Fastest** or **Moderate**. To fine-tune instead, lower
**Render scale**, set **Shadow quality** to Low, turn on **Fog jitter** and lower **Fog
quality** (or turn **Fog** off), set **Mirrors** to Half or Off, lower **Blur quality** or
depth of field's **Max size**, turn physics **High quality** off, and lower the **FPS
limit**. The **Performance overlay**
shows what each frame costs. Drag it wherever it's out of the way, a taskbar at the top
say; right-click it to put it back at the top.

## The tray icon

CharPaper's icon sits by the clock, in the taskbar's notification area; if you don't see
it, look under the arrow next to the clock. It's the way to CharPaper while windows cover
the desktop.

- **Click it** to pause CharPaper, and again to resume.
- **Right-click it** for the menu:
  - **Pause** or **Resume**, as the click does.
  - **Mute**, the same switch as in the Sound tab.
  - **Character**, to show another one. With more than one stage, it lists the stages
    first, then the characters of the one you point at.
  - **Open characters folder**.
  - **Quit**.

Pausing from the tray lasts until you resume, or until CharPaper starts again.

## The mouse on the desktop

With the **Orbit** camera chosen (it's the one every character has):

| Do this over the desktop | To |
|--------------------------|----|
| Hold the **right** button and drag | Turn around the character |
| Hold the **middle** button and drag | Slide the view sideways and up or down |
| Turn the **wheel** | Move closer or farther |

**Lock orbit** in the Character tab switches all three off, so you can't nudge the view by
accident. Cameras made by the character's author can't be moved.

**Touching the character.** Some characters react when you click them, or rest the
pointer on them: a giggle when poked, a purr while you hover over its head. Some react to
you being away, too: dozing off when the mouse has kept still for a while, waving when you
come back to the desktop. Their author decides where and how. A click counts only if you
press and let go without dragging, so turning the view never sets one off.

A reaction can also change what the character does from then on: a click that makes it
sit down, and another that makes it stand up. The animation it switches to shows in the
Character tab as if you had picked it, and you can pick another any time. **Reactions** in the
Character tab's **Cursor** section switches all of this off.

**Brushing hair and clothes.** With **Cursor pushes** on in the Character tab's **Physics**
section, moving the pointer over the character's hair or clothes pushes them aside, as a
hand would. It lets go a moment after you stop, and dragging to turn the view doesn't push
anything.

**Parallax.** Turn on **Parallax** in the Character tab's **Place** section and the camera
swings a little around what it looks at to show more of the side the pointer is on: move it
to the left and more of the scene's left comes into view. So the scene shows its depth:
what's in front slides one way, what's behind the other. **Strength** sets how far. It
works with the orbit camera and with the character's own cameras, pauses while you drag to
turn the view, and drifts slowly back to the middle three seconds after the mouse stops.
It's off at first.

Your desktop icons work as always. CharPaper only listens to the mouse over the desktop
and never takes a click away from anything. Clicking an icon that happens to sit over a
spot that reacts makes the character react too.

## Several monitors

By default the wallpaper is on your main monitor only. **Settings → Display** draws your
monitors side by side as they stand, each with its number and the stage it shows. Click
one, then pick what it shows in **Shows** under them: **Stage A**, **Stage B**, …, or
**Off**. The last monitor showing the wallpaper can't be turned off.

- A **stage** is one scene: a character with its own outfit, camera, environment and
  picture settings. Monitors on the same stage show the same scene.
- Give two monitors different stages to have a different character, or the same one set
  up differently, on each.
- When monitors share a stage, **Layout** picks between **Mirror** (the whole picture on
  each) and **Span** (one wide picture across them).
- The panel always shows and changes the stage under the mouse pointer.
- With more than one stage, **This monitor** under the panel's header says which stage
  the monitor it's on shows, and picks another. It never turns a monitor off; that's
  only in **Settings → Display**.
- You hear one stage: the one picked in **Sound → Sound from**, stage A at first. While no
  monitor shows it, you hear the first stage one does show. Turn on **Sound → Follows the
  pointer** to hear the stage the pointer is on instead: move to a monitor with another stage
  and the sound follows after a moment.
- With **Desktop covered** on, a stage whose monitors windows cover completely is silent,
  as it stops drawing.

## When it pauses

CharPaper stops drawing and playing sound, to leave the computer alone, when:

- the screen is locked or the screen saver runs, or Windows turns the screens off (always);
- an app runs fullscreen, such as a game (**Fullscreen app**, on by default);
- windows cover the whole desktop, one alone or several together, such as two snapped side by
  side (**Desktop covered**, on by default);
- the computer runs on battery (**On battery**, off by default);
- Windows' energy saver is on (**Energy saver**, on by default). Windows turns it on by
  itself when the battery runs low, and you can turn it on from Quick Settings;
- you pause it from the [tray icon](#the-tray-icon), until you resume.

With **Sound → Quiet while others play** (on by default), the sound alone fades out while
another app plays sound on the same speakers, such as a video, music or a call, and comes
back a few seconds after it stops. Music picks up where it stopped. Windows' own
notification sounds, and apps muted or turned all the way down in the volume mixer, don't
count.

## Where your settings live

Everything is in the folder you extracted. Nothing is installed, so deleting the folder
removes CharPaper. The one thing kept outside it is **Start with Windows**, which is an
entry in Windows' own list of startup apps: turn it off before deleting the folder, and
turn it on again after moving the folder.

| File or folder | What it is |
|----------------|------------|
| `characters\` | Your characters, one folder each. Each character's `thumbnails` folder holds the pictures of its outfits and a close-up of the character, which CharPaper takes when it first shows them: delete it and they're taken again. |
| `state.toml` | Every choice you made in the panel. Delete it to start fresh. |
| `charpaper.log` | What happened during the last run. `charpaper.previous.log` is the run before. |
| `locales\` | Translations of the panel. |
| `schemas\` | Reference files for people making characters. |
| `run-windowed.bat` | Starts CharPaper in an ordinary window. |
| `LICENSE-MIT`, `LICENSE-APACHE` | CharPaper's license: either one, your choice. |
| `THIRD-PARTY-LICENSES.html` | Every library inside CharPaper, and its license. |

## Updating

Each time it starts, CharPaper asks GitHub whether a newer version is out. Only finished
versions count, never the nightly build or a test version. When there is one, a dot shows
on the button that brings the panel back and on the **Settings** tab, and a banner at the
top of the **Settings** tab says a new version is out, with two rows:

- **New version** shows its number. Click it to see what changed since your version, in
  every version in between if you're a few behind. **Open on GitHub** under the list
  opens the version's page, with the full notes and the downloads.
- **Update** has two buttons. **Install** downloads it, checks the download isn't
  damaged, then restarts CharPaper with it. **Skip** stops offering that version;
  the next one is offered as usual.

While it downloads, **New version** shows how far along it is. You can carry on using
CharPaper meanwhile.

**To look right away**, click **Check** in **Settings → App → Update now**. If a newer
version is out, it downloads and installs at once, even one you skipped, and even with
**Check for updates** off. Otherwise the button says **Up to date**, or **Can't reach
GitHub** when CharPaper couldn't ask.

Installing replaces `charpaper.exe`, `locales`, `schemas`, `run-windowed.bat` and the
license files. Your characters, `state.toml` and the logs stay as they are. If the new
version comes with characters of its own, they are added next to yours, never over one
with the same name.

Some things to know:

- **The Blender add-on doesn't update with the app.** Download the new
  `charpaper_exporter` zip from the version's page (**Open on GitHub** under **New
  version**) and install it in Blender as you did the first time.
- **0.6.0 and older can't update themselves.** Update one of those by hand: extract
  the new version, then move `characters` and `state.toml` from the old folder into the
  new one.
- **CharPaper can only update itself where it can write.** That's another reason not to
  put it in Program Files. Where it can't, **New version** shows "failed": download the
  new version from its page and update by hand.
- **Updating leaves a `.update` folder behind for a moment.** CharPaper deletes it the
  next time it starts.
- **A failed update puts the old files back.** In the rare case that this fails too,
  they're kept in a `charpaper-backup-…` folder next to `charpaper.exe`, and
  `charpaper.log` says what happened.
- **To stop checking**, turn off **Settings → App → Check for updates**. CharPaper then
  contacts GitHub only when you click **Check**. The check only asks which version is the latest, and sends
  nothing but CharPaper's own version number.

## When something goes wrong

- **The wallpaper doesn't show.** Double-click `run-windowed.bat`. CharPaper opens in an
  ordinary window and stays that way until you set **Settings → App → Show as** back to
  Wallpaper.
- **The screen is empty or dark blue.** There is no character in `characters`, or the one
  chosen failed to load. The Character tab says which. With no character, it has a button
  that opens the folder, and a character put in shows up a few seconds later. With one
  that failed, a box at the top says what went wrong; `charpaper.log` has the rest.
- **The character is black.** Its environment has no lights. Pick another environment, or
  tell its author.
- **The taskbar and icons vanished for a moment.** Windows Explorer restarted, after an
  update or a crash. CharPaper puts itself back behind the icons once they return, and if
  Explorer took its picture with it, CharPaper starts again on its own, as it was, within
  about ten seconds.
- **CharPaper crashed.** A small helper starts it again a few seconds later, which is why
  Task Manager shows a second `charpaper.exe`. If it crashes three times in a row, each
  soon after starting, the helper gives up and leaves it closed: `charpaper.log` then
  says what happened on the last try. Ending CharPaper from Task Manager isn't a
  crash, so it stays closed.
- **A frozen picture stays on the desktop after a crash.** On Windows versions where that
  can happen, the same helper cleans it up. If the picture stays anyway, start CharPaper
  and quit it with the power button at the top of the panel.
- **Some settings went back to defaults.** CharPaper keeps the settings it can read.
  The next save copies the original to `state.toml.bad` or a numbered backup beside it.
- **Changes stop saving.** An unreadable `state.toml` or a settings version this build
  doesn't support puts settings in read-only mode. Check `charpaper.log` for the reason.
  Fix the file or switch to a version that can read it, then restart CharPaper.

When reporting a problem, attach `charpaper.log`.

## Command line

`charpaper.exe --help` lists everything. The useful ones:

| Option | What it does |
|--------|--------------|
| `--windowed` | Runs in an ordinary window. Remembered until you switch back in the Settings tab. |
| `--suite <name>` | Shows the character in `characters\<name>`. |
| `--language <tag>` | Sets the panel's language, like `ru-RU`. Remembered. |
| `--bake-environments <folder>` | Makes the missing sky files for every environment of the suite in that folder, then exits. With `--dry-run` it only lists them. |
| `--benchmark` | Measures what each graphics setting costs for about two minutes and writes `benchmark.txt`. Your settings stay as they are. |
| `--no-input-forwarding` | The wallpaper stops reacting to the mouse. |
| `--log-level <level>` | How much goes into the log: `off`, `error`, `warn`, `info`, `debug`, `trace`. |

`run-windowed.bat` passes its arguments on, so `run-windowed.bat --suite aki` works too.

---

[All docs](README.md)
