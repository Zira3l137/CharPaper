//! Contracts for attaching, monitoring and restoring desktops across platforms.
//!
//! The application selects a [`WallpaperBackend`] and calls it on the main thread.

mod backend;
mod config;
mod cover;
mod error;
mod input;
mod unsupported;

pub use backend::DesktopActivity;
pub use backend::DesktopCheck;
pub use backend::DesktopMonitor;
pub use backend::DesktopWatch;
pub use backend::Ending;
pub use backend::ScreenArea;
pub use backend::WallpaperBackend;
pub use backend::WindowKey;
pub use config::WallpaperConfig;
pub use cover::Edges;
pub use cover::covered;
pub use error::WallpaperError;
pub use input::PointerButton;
pub use input::PointerEvent;
pub use input::PointerSource;
pub use input::Wake;
pub use raw_window_handle::RawWindowHandle;
pub use unsupported::UnsupportedBackend;
