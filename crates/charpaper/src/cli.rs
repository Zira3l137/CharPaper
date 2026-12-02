use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use charpaper_update::Version;
use clap::Parser;

use crate::logging::LogLevel;
use crate::wallpaper::BackendOptions;

#[derive(Parser, Debug)]
#[command(name = "charpaper", version, about = "A Bevy live desktop wallpaper")]
pub struct Cli {
    /// Print this machine's desktop window layout and exit.
    ///
    /// Read-only: opens no window, allocates no GPU, modifies nothing. Start
    /// here when something does not work.
    #[cfg(feature = "diagnostics")]
    #[arg(long)]
    pub inspect: bool,

    /// Bake the missing reflection maps of every environment in a suite folder
    /// that has a panorama (`.hdr` or `.exr`), then exit.
    ///
    /// The app also does this itself the first time it shows such an
    /// environment. Existing maps are never touched; delete one to bake it
    /// again.
    #[arg(long, value_name = "DIR")]
    pub bake_environments: Option<PathBuf>,

    /// Measure how long the scene takes to draw with each render setting, then
    /// exit.
    ///
    /// Shows the suite as the wallpaper or in a window, as last chosen,
    /// with no frame-rate limit or vsync, for about two minutes. Each
    /// result changes one setting from your saved ones, which stay unchanged.
    /// Results are printed and written to benchmark.txt next to the executable.
    #[arg(long)]
    pub benchmark: bool,

    /// Which character suite to show: the name of a folder in `characters/`
    /// next to the executable. Defaults to the first in name order.
    #[arg(long, value_name = "NAME")]
    pub suite: Option<String>,

    /// The panel's language, as a tag such as `de-DE`, for a translation in
    /// `locales/` next to the executable. Remembered like a choice made in the
    /// Settings tab. Defaults to the one last chosen, then to the system's.
    #[arg(long, value_name = "TAG")]
    pub language: Option<String>,

    /// Run in an ordinary window and log what attaching would do, without
    /// touching any desktop window. With `--bake-environments`, only list what
    /// would be baked.
    #[arg(long)]
    pub dry_run: bool,

    /// Run in an ordinary window rather than behind the desktop icons.
    ///
    /// Remembered like a choice made in the Settings tab, which switches back.
    /// Use this while working on the scene, or when the wallpaper won't show.
    #[arg(long)]
    pub windowed: bool,

    #[cfg(all(windows, feature = "diagnostics"))]
    #[command(flatten)]
    backend: WindowsArgs,

    /// Check for a newer release as if this were the given version, such as
    /// `0.5.0`, even in a debug build. For testing updates against a release
    /// that exists.
    #[cfg(feature = "diagnostics")]
    #[arg(long, value_name = "VERSION")]
    pub update_from: Option<Version>,

    /// Crash on purpose this many seconds after starting, to test that the
    /// keeper starts the app again. The app it starts crashes too, so this
    /// also shows the keeper giving up after a few.
    #[cfg(feature = "diagnostics")]
    #[arg(long, value_name = "SECONDS")]
    pub crash_after: Option<f32>,

    /// Do not replay the mouse input the desktop keeps from the wallpaper.
    ///
    /// The wallpaper still renders; it just stops reacting to the mouse.
    #[arg(long)]
    pub no_input_forwarding: bool,

    /// Log level for charpaper's own crates.
    #[arg(long, value_enum, default_value = "info")]
    pub log_level: LogLevel,

    /// Log level for Bevy, wgpu and everything else.
    #[arg(long, value_enum, default_value = "warn")]
    pub bevy_log_level: LogLevel,

    /// Also write the log to charpaper.log next to the executable, as release
    /// builds always do. The run before's log is kept as charpaper.previous.log.
    #[arg(long)]
    pub log_file: bool,

    // The app starts itself with these to leave a keeper behind; see wallpaper/keeper.rs.
    #[arg(long, hide = true, value_name = "PID")]
    pub keep_desktop: Option<u32>,
    #[arg(long, hide = true, requires = "keep_desktop")]
    pub orphaned: bool,
    // Crashes in a row before this run, which a keeper started. A keeper is told it too.
    #[arg(long, hide = true, value_name = "COUNT", default_value_t = 0)]
    pub after_crash: u32,
    // What a keeper starts the app with again: everything after `--`.
    #[arg(last = true, hide = true, requires = "keep_desktop")]
    pub app_args: Vec<OsString>,
}

impl Cli {
    pub fn backend(&self) -> BackendOptions {
        #[cfg(all(windows, feature = "diagnostics"))]
        {
            let flags = &self.backend;
            use charpaper_windows::AttachStrategy;
            BackendOptions {
                strategy: match flags.strategy {
                    StrategyArg::Auto => AttachStrategy::Auto,
                    StrategyArg::ClassicWorkerW => AttachStrategy::ClassicWorkerW,
                    StrategyArg::RaisedDesktopChild => AttachStrategy::RaisedDesktopChild,
                    StrategyArg::ProgmanDirect => AttachStrategy::ProgmanDirect,
                },
                not_layered: flags.not_layered,
                no_spawn_workerw: flags.no_spawn_workerw,
                tree: flags.tree,
            }
        }
        #[cfg(not(all(windows, feature = "diagnostics")))]
        {
            BackendOptions::default()
        }
    }

    #[cfg(feature = "diagnostics")]
    pub fn update_from(&self) -> Option<Version> {
        self.update_from.clone()
    }

    #[cfg(not(feature = "diagnostics"))]
    pub fn update_from(&self) -> Option<Version> {
        None
    }

    #[cfg(feature = "diagnostics")]
    pub fn crash_after(&self) -> Option<Duration> {
        self.crash_after.map(Duration::from_secs_f32)
    }

    #[cfg(not(feature = "diagnostics"))]
    pub fn crash_after(&self) -> Option<Duration> {
        None
    }
}

#[cfg(all(windows, feature = "diagnostics"))]
#[derive(clap::Args, Debug)]
struct WindowsArgs {
    /// How to attach to the desktop.
    #[arg(long, value_enum, default_value = "auto")]
    strategy: StrategyArg,

    /// Leave out the WS_EX_LAYERED style the raised desktop of newer Windows 11 asks for.
    ///
    /// Try this first if the log reports a successful attach but nothing renders.
    #[arg(long)]
    not_layered: bool,

    /// Do not send the undocumented 0x052C message asking Explorer to create
    /// the background WorkerW.
    #[arg(long)]
    no_spawn_workerw: bool,

    /// Log the desktop's window tree at startup.
    #[arg(long)]
    tree: bool,
}

#[cfg(all(windows, feature = "diagnostics"))]
#[derive(clap::ValueEnum, Clone, Copy, Debug)]
enum StrategyArg {
    /// Pick the right one for this machine.
    Auto,
    /// Windows 10 and older Windows 11: inside the top-level WorkerW behind the icons.
    #[value(name = "classic")]
    ClassicWorkerW,
    /// Newer Windows 11: a layered child of Progman, below the icons.
    #[value(name = "raised")]
    RaisedDesktopChild,
    /// Last resort: straight into Progman. Draws over the icons.
    #[value(name = "progman")]
    ProgmanDirect,
}
