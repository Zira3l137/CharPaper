use std::io;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use charpaper_wallpaper::DesktopActivity;
use charpaper_wallpaper::DesktopCheck;
use charpaper_wallpaper::DesktopMonitor;
use charpaper_wallpaper::DesktopWatch;
use charpaper_wallpaper::Ending;
use charpaper_wallpaper::PointerSource;
use charpaper_wallpaper::RawWindowHandle;
use charpaper_wallpaper::ScreenArea;
use charpaper_wallpaper::Wake;
use charpaper_wallpaper::WallpaperBackend;
use charpaper_wallpaper::WallpaperError;
use charpaper_wallpaper::WindowKey;

use tracing::debug;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::activity;
use crate::desktop;
use crate::desktop::ShellWindows;
use crate::monitors;
use crate::options::Options;
use crate::pointer::DesktopPointer;
use crate::sound::OtherSound;
use crate::sys;
use crate::sys::Hwnd;

// Shared with the pointer, which has to know about windows attached after it started too.
#[derive(Clone, Default)]
pub(crate) struct AttachedWindows(Arc<Mutex<Vec<(WindowKey, Hwnd)>>>);

impl AttachedWindows {
    // Only the app's main thread locks it, so it never waits.
    pub fn list(&self) -> MutexGuard<'_, Vec<(WindowKey, Hwnd)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, window: WindowKey) -> Option<Hwnd> {
        self.list().iter().find(|(key, _)| *key == window).map(|&(_, hwnd)| hwnd)
    }
}

pub struct WindowsBackend {
    options: Options,
    attached: AttachedWindows,
    // The shell windows of the last attach. They all go when Explorer restarts.
    shell: Option<ShellWindows>,
    // Their Progman, shared with the watchdog thread.
    progman: Arc<AtomicUsize>,
    // Started the first time it's asked for.
    other_sound: Option<OtherSound>,
}

impl WindowsBackend {
    pub fn new(options: Options) -> Self {
        if options.tree {
            for line in desktop::dump_window_tree() {
                debug!("{line}");
            }
        }
        let shell = desktop::find_shell_windows();
        if !shell.progman.is_null() {
            debug!("auto strategy resolves to {:?}", shell.recommended_strategy());
        }
        Self {
            options,
            attached: AttachedWindows::default(),
            shell: None,
            progman: Arc::default(),
            other_sound: None,
        }
    }
}

impl WallpaperBackend for WindowsBackend {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn attach(
        &mut self,
        window: WindowKey,
        handle: RawWindowHandle,
        area: ScreenArea,
    ) -> Result<(), WallpaperError> {
        let RawWindowHandle::Win32(win32) = handle else {
            return Err(WallpaperError::WrongHandleKind);
        };
        let hwnd = Hwnd(win32.hwnd.get() as HWND);

        debug!("our window HWND = {hwnd:#x}, going to {area:?}");
        let shell = desktop::attach(hwnd, area, &self.options)?;
        self.progman.store(shell.progman.0 as usize, Ordering::Relaxed);
        self.shell = Some(shell);
        let mut list = self.attached.list();
        list.retain(|(key, _)| *key != window);
        list.push((window, hwnd));
        Ok(())
    }

    fn place(&mut self, window: WindowKey, area: ScreenArea) -> Result<(), WallpaperError> {
        match self.attached.get(window) {
            Some(hwnd) => desktop::place(hwnd, sys::parent(hwnd), area),
            None => Ok(()),
        }
    }

    fn detach(&mut self, window: WindowKey) {
        let mut list = self.attached.list();
        let gone: Vec<Hwnd> =
            list.iter().filter(|(key, _)| *key == window).map(|&(_, hwnd)| hwnd).collect();
        list.retain(|(key, _)| *key != window);
        drop(list);
        desktop::leave(&gone);
    }

    fn release(&mut self) {
        let gone: Vec<Hwnd> = self.attached.list().drain(..).map(|(_, hwnd)| hwnd).collect();
        desktop::leave(&gone);
    }

    fn can_keep(&self) -> bool {
        true
    }

    // Out of the app's job when the job allows it, since a job can end all its processes at
    // once. No console either, which a debug build would otherwise open.
    fn spawn_keeper(&self, keeper: &mut Command) -> io::Result<()> {
        let quiet = CREATE_NO_WINDOW;
        match keeper.creation_flags(quiet | CREATE_BREAKAWAY_FROM_JOB).spawn() {
            Ok(_) => Ok(()),
            Err(_) => keeper.creation_flags(quiet).spawn().map(drop),
        }
    }

    // 101 is a Rust panic that unwinds. A crash otherwise ends the process with an NTSTATUS
    // error, whose top two bits are set: an access violation, a stack overflow, or the
    // fail-fast that panic = "abort" ends with. Ended by someone, it gets 1 from Task Manager
    // and taskkill, and -1 from PowerShell's Stop-Process, which has those bits set too.
    fn watch_app(&mut self, app: u32) -> Ending {
        match sys::wait_for_exit(app) {
            Some(0) => Ending::Clean,
            Some(u32::MAX) => Ending::Ended,
            Some(code) if code == 101 || code >> 30 == 0b11 => Ending::Crashed,
            _ => Ending::Ended,
        }
    }

    // A ghost of the windows may be left. Only the classic desktop shows one; repaint knows.
    fn tidy(&mut self) {
        desktop::repaint();
    }

    fn monitors(&mut self) -> Vec<DesktopMonitor> {
        monitors::monitors()
    }

    fn forward_input(
        &mut self,
        wake: Wake,
    ) -> Result<Option<Box<dyn PointerSource>>, WallpaperError> {
        if self.attached.list().is_empty() {
            return Ok(None);
        }
        Ok(Some(Box::new(DesktopPointer::new(self.attached.clone(), wake)?)))
    }

    // A new Progman means a new Explorer. A WorkerW can also be replaced while Explorer keeps
    // running, which raises the new one over our window on the raised desktop. Either way, a
    // window of ours still standing needs attaching again, once the icons are back. Windows
    // destroyed with their parent are found here too: winit isn't always told.
    fn check_desktop(&mut self) -> DesktopCheck {
        let Some(shell) = self.shell else {
            return DesktopCheck::default();
        };
        let progman = sys::find_window("Progman");
        let replaced = progman != shell.progman
            || (!shell.worker_w.is_null() && !sys::is_window(shell.worker_w));
        let (mut adrift, mut gone) = (Vec::new(), Vec::new());
        for &(key, hwnd) in self.attached.list().iter() {
            if !sys::is_window(hwnd) {
                gone.push(key);
                continue;
            }
            let parent = sys::parent(hwnd);
            if replaced || (parent != shell.progman && parent != shell.worker_w) {
                adrift.push(key);
            }
        }
        if !replaced && adrift.is_empty() && gone.is_empty() {
            return DesktopCheck::default();
        }
        let down = progman.is_null() || desktop::find_shell_windows().defview.is_null();
        DesktopCheck { adrift, gone, down }
    }

    // Neither call sends Explorer a message, so a hung or dying Explorer can't stall them.
    fn desktop_watch(&self) -> Option<DesktopWatch> {
        let progman = self.progman.clone();
        Some(Box::new(move || {
            let attached = Hwnd(progman.load(Ordering::Relaxed) as HWND);
            !attached.is_null()
                && (!sys::is_window(attached) || sys::find_window("Progman") != attached)
        }))
    }

    fn activity(&mut self) -> DesktopActivity {
        activity::desktop_activity(&self.attached.list())
    }

    fn others_playing(&mut self) -> Option<bool> {
        Some(self.other_sound.get_or_insert_with(OtherSound::start).heard())
    }

    fn cursor_position(&mut self) -> Option<[i32; 2]> {
        sys::cursor_pos().map(|point| [point.x, point.y])
    }
}

pub fn inspect_report() -> Vec<String> {
    let shell = desktop::find_shell_windows();
    let recommended = match shell.progman.is_null() {
        true => "none: there is no Progman, so Explorer may not be running".to_string(),
        false => format!("{:?}", shell.recommended_strategy()),
    };
    let mut out = vec![format!("recommended strategy: {recommended}")];
    out.extend(desktop::dump_window_tree());
    out
}
