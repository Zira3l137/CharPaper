use std::io;

use crate::TrayAction;
use crate::TrayMenu;
use crate::Wake;

// No tray on this system yet: the app goes on without one.
pub struct Tray;

impl Tray {
    pub fn start(_menu: TrayMenu, _wake: Wake) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn show(&self, _menu: TrayMenu) {}

    pub fn actions(&self) -> Vec<TrayAction> {
        Vec::new()
    }
}
