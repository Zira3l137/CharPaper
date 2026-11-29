use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::RenderCreation;
use bevy::render::settings::WgpuSettings;
use bevy::window::PresentMode;
use bevy::window::WindowLevel;
use bevy::window::WindowResolution;
use charpaper_audio::SoundPlugin;
use charpaper_monitor::MonitorPlugin;
use charpaper_scene::ARMATURE_SOURCE;
use charpaper_scene::CHARACTERS_SOURCE;
use charpaper_scene::ScenePlugin;
use charpaper_scene::suite_source;
use charpaper_settings::DisplayMode;
use charpaper_settings::GraphicsCard;
use charpaper_settings::STATE_FILE;
use charpaper_ui::SettingsPanelPlugin;
use charpaper_update::Version;

use crate::benchmark;
use crate::benchmark::BenchmarkPlugin;
use crate::config::AppConfig;
use crate::config::WindowConfig;
use crate::gpu;
use crate::gpu::GpuPlugin;
use crate::logging;
use crate::login::LoginPlugin;
use crate::open::OpenPlugin;
use crate::pacing::PacingPlugin;
use crate::restart;
use crate::restart::Restart;
use crate::restart::RestartPlugin;
use crate::save::StatePlugin;
use crate::update::Installer;
use crate::update::UpdatePlugin;
use crate::wallpaper::WallpaperPlugin;

const CHARACTERS_DIR: &str = "characters";
const LOCALES_DIR: &str = "locales";
// The size of the window when it isn't attached, as with --windowed. Attached, it covers its
// monitor.
const WINDOWED_SIZE: (u32, u32) = (1280, 720);

// Everything the app reads and writes sits next to the executable: suites in
// characters/, translations in locales/, the viewer's choices in state.toml.
pub fn run(mut config: AppConfig) -> Result<()> {
    let exe = std::env::current_exe().context("cannot locate the executable")?;
    // Under `cargo run` this is `target/<profile>/`.
    let exe_dir = exe.parent().context("the executable has no parent folder")?.to_path_buf();
    config.scene.characters_dir = exe_dir.join(CHARACTERS_DIR);
    config.ui.locales_dir = exe_dir.join(LOCALES_DIR);
    let state_path = exe_dir.join(STATE_FILE);
    let loaded = charpaper_settings::load(&state_path);
    let mut state = loaded.state.clone();
    // A language or mode asked for on the command line becomes the one chosen, and is saved
    // as such.
    if config.ui.language.is_some() {
        state.ui.language = config.ui.language.clone();
    }
    config.ui.language = state.ui.language.clone();
    if let Some(mode) = config.mode {
        state.system.mode = mode;
    }
    if state.system.mode == DisplayMode::Windowed {
        config.run_windowed();
    }
    if config.benchmark {
        benchmark::unthrottle(&mut state.render);
    }
    // Each suite's files come out of its suite.chr, or off the disk when it has none.
    let source = || suite_source(config.scene.characters_dir.clone());
    let mut app = App::new();
    // Reported once the logger exists, which is only after DefaultPlugins.
    let mut log_problem = None;
    if config.log_file {
        match logging::open_file(&exe_dir) {
            Ok(file) => {
                app.insert_resource(file);
            }
            Err(err) => log_problem = Some(err),
        }
    }
    // Must come before DefaultPlugins, which builds the asset sources.
    app.register_asset_source(CHARACTERS_SOURCE, source())
        .register_asset_source(ARMATURE_SOURCE, source())
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: Some(window(&config.window)), ..default() })
                .set(logging::plugin(config.log))
                .set(renderer(state.system.graphics_card)),
        )
        // The plugins below start from defaults wherever these aren't inserted first.
        .insert_resource(state.system)
        .insert_resource(state.ui)
        .insert_resource(state.render)
        .insert_resource(state.screen)
        .insert_resource(state.audio)
        .insert_resource(state.hearing)
        .insert_resource(state.stages)
        .add_plugins((
            SoundPlugin,
            MonitorPlugin,
            WallpaperPlugin {
                config: config.wallpaper.clone(),
                backend: config.backend.clone(),
                after_crash: config.after_crash,
            },
            ScenePlugin { config: config.scene.clone() },
            SettingsPanelPlugin { config: config.ui.clone() },
            PacingPlugin,
            LoginPlugin { exe: exe.clone() },
            OpenPlugin { characters_dir: config.scene.characters_dir.clone() },
            GpuPlugin,
        ));
    if let Some(err) = log_problem {
        warn!("cannot write {}: {err}", exe_dir.join(logging::LOG_FILE).display());
    }
    logging::log_panics();
    // GPU time of each of Bevy's render passes, which Tracy shows beside the CPU's.
    #[cfg(feature = "profile")]
    app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);
    // The benchmark changes settings and the look as it goes, none of which may be saved, so
    // a new mode couldn't be either.
    let restart = Restart::default();
    let installer = Installer::default();
    let check = !config.benchmark && (!cfg!(debug_assertions) || config.update_from.is_some());
    let current = config.update_from.clone().unwrap_or_else(|| {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("the workspace version is semver")
    });
    app.add_plugins(UpdatePlugin {
        app_dir: exe_dir.clone(),
        current,
        check,
        installer: installer.clone(),
        restart: restart.clone(),
    });
    if let Some(after) = config.crash_after {
        app.add_systems(Update, move |time: Res<Time<Real>>| {
            if time.elapsed() > after {
                panic!("crashing on purpose, as --crash-after asked");
            }
        });
    }
    if config.benchmark {
        app.add_plugins(BenchmarkPlugin { results: exe_dir.join(benchmark::RESULTS_FILE) });
    } else {
        app.add_plugins(StatePlugin { path: state_path, loaded });
        app.add_plugins(RestartPlugin { restart: restart.clone() });
    }
    let exit = app.run();

    // Bevy has stopped and the windows are off the desktop, so nothing holds the files.
    if let Some(staged) = installer.take() {
        match charpaper_update::install(&staged, &exe) {
            Ok(()) => info!("installed CharPaper {}", staged.version),
            Err(err) => error!("cannot install CharPaper {}: {err}", staged.version),
        }
    }
    if restart.asked()
        && let Err(err) = restart::start_again(&exe)
    {
        error!("cannot start again: {err}");
    }

    match exit {
        AppExit::Success => Ok(()),
        AppExit::Error(code) => bail!("bevy exited with status {code}"),
    }
}

// Bevy's own settings, but for which graphics card draws, which it would take from
// WGPU_POWER_PREF. That still wins when set, for trying a card out.
fn renderer(card: GraphicsCard) -> RenderPlugin {
    let mut settings = WgpuSettings::default();
    if std::env::var_os("WGPU_POWER_PREF").is_none() {
        settings.power_preference = gpu::power_preference(card);
    }
    RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(settings)), ..default() }
}

fn window(config: &WindowConfig) -> Window {
    Window {
        title: "charpaper".into(),
        resolution: WindowResolution::new(WINDOWED_SIZE.0, WINDOWED_SIZE.1),
        decorations: config.decorations,
        resizable: false,
        // The wallpaper plugin shows it once attached, so no floating window flashes by.
        visible: !config.start_hidden,
        skip_taskbar: config.skip_taskbar,
        // Not topmost: that fights the reparenting.
        window_level: WindowLevel::Normal,
        present_mode: if config.vsync { PresentMode::default() } else { PresentMode::AutoNoVsync },
        ..default()
    }
}
