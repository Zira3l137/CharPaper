use std::time::Duration;

use charpaper_scene::SceneConfig;
use charpaper_settings::DisplayMode;
use charpaper_ui::UiConfig;
use charpaper_update::Version;
use charpaper_wallpaper::WallpaperConfig;

use crate::cli::Cli;
use crate::logging::LogLevels;
use crate::wallpaper::BackendOptions;

#[derive(Clone, Debug)]
pub struct AppConfig {
    // As asked for on the command line. None leaves it to state.toml.
    pub mode: Option<DisplayMode>,
    pub window: WindowConfig,
    pub scene: SceneConfig,
    pub wallpaper: WallpaperConfig,
    pub backend: BackendOptions,
    pub ui: UiConfig,
    pub log: LogLevels,
    // Release builds have no console to log to, so they always write the file.
    pub log_file: bool,
    pub benchmark: bool,
    // The version to check for updates as. None checks as this build, and not at all in a
    // debug build, which would replace target/'s executable.
    pub update_from: Option<Version>,
    // Crashes in a row before this run, when a keeper started it.
    pub after_crash: u32,
    pub crash_after: Option<Duration>,
}

#[derive(Clone, Debug)]
pub struct WindowConfig {
    pub start_hidden: bool,
    pub decorations: bool,
    pub skip_taskbar: bool,
    pub vsync: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self { start_hidden: true, decorations: false, skip_taskbar: true, vsync: true }
    }
}

impl AppConfig {
    pub fn from_cli(cli: &Cli) -> Self {
        let mut cfg = Self {
            mode: cli.windowed.then_some(DisplayMode::Windowed),
            window: WindowConfig::default(),
            scene: SceneConfig::default(),
            wallpaper: WallpaperConfig::default(),
            backend: cli.backend(),
            ui: UiConfig::default(),
            log: LogLevels { ours: cli.log_level, engine: cli.bevy_log_level },
            log_file: cli.log_file || !cfg!(debug_assertions),
            benchmark: cli.benchmark,
            update_from: cli.update_from(),
            after_crash: cli.after_crash,
            crash_after: cli.crash_after(),
        };

        cfg.scene.suite = cli.suite.clone();
        cfg.ui.language = cli.language.clone();

        if cli.no_input_forwarding {
            cfg.wallpaper.forward_input = false;
        }

        // A dry run never reparents, so a hidden borderless window would stay invisible.
        if cli.dry_run {
            cfg.wallpaper.dry_run = true;
            cfg.window.start_hidden = false;
            cfg.window.decorations = true;
        }

        // Vsync would hold every frame to the monitor's refresh, hiding what it really costs.
        if cli.benchmark {
            cfg.window.vsync = false;
        }

        cfg
    }

    pub fn run_windowed(&mut self) {
        self.wallpaper.enabled = false;
        self.window.start_hidden = false;
        self.window.decorations = true;
        self.window.skip_taskbar = false;
    }
}
