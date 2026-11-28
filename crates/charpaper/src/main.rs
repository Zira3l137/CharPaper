#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod app;
mod benchmark;
mod cli;
mod commands;
mod config;
mod gpu;
mod logging;
mod login;
mod open;
mod pacing;
mod restart;
mod save;
mod update;
mod wallpaper;

use anyhow::Result;
#[cfg(feature = "diagnostics")]
use charpaper_monitor::CountingAllocator;
use clap::Parser;
use mimalloc::MiMalloc;

use crate::cli::Cli;
use crate::config::AppConfig;
use crate::wallpaper::KeeperArgs;

// Counted for the performance monitor's heap row.
#[cfg(feature = "diagnostics")]
#[global_allocator]
static ALLOCATOR: CountingAllocator<MiMalloc> = CountingAllocator(MiMalloc);

#[cfg(not(feature = "diagnostics"))]
#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

fn main() -> Result<()> {
    let args = Cli::parse();
    if let Some(app) = args.keep_desktop {
        wallpaper::keep_desktop(KeeperArgs {
            app,
            orphaned: args.orphaned,
            crashes: args.after_crash,
            app_args: args.app_args,
        });
        return Ok(());
    }
    #[cfg(feature = "diagnostics")]
    if args.inspect {
        commands::inspect();
        return Ok(());
    }
    if let Some(path) = &args.bake_environments {
        return commands::bake_environments(path, args.dry_run);
    }
    app::run(AppConfig::from_cli(&args))
}
