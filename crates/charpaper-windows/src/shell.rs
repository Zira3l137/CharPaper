use std::ptr;
use std::thread;

use tracing::warn;
use windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows_sys::Win32::System::Com::COINIT_DISABLE_OLE1DDE;
use windows_sys::Win32::System::Com::CoInitializeEx;
use windows_sys::Win32::System::Com::CoUninitialize;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::sys::wide;

// Opens a web address in the default browser or a folder in File Explorer, as double-clicking
// it would. ShellExecute may pass it to shell extensions that need COM set up on the calling
// thread, which Bevy's worker threads never do, so it runs on a short-lived thread that does.
// Not waited for: starting a browser can take a moment.
pub fn open(target: &str) {
    let (verb, file) = (wide("open"), wide(target));
    let owned = target.to_owned();
    let spawned = thread::Builder::new().name("open".into()).spawn(move || {
        let flags = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
        // SAFETY: the reserved pointer is null and the flags select this thread's STA.
        let com = unsafe { CoInitializeEx(ptr::null(), flags) } >= 0;
        // SAFETY: verb and file are owned, nul-terminated UTF-16 strings that live through the call.
        let result = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        // Not a real handle: anything above 32 means it worked, and anything else is an
        // error code from before Win32 had GetLastError.
        if result as isize <= 32 {
            warn!("cannot open {owned}: error {}", result as isize);
        }
        if com {
            // SAFETY: this thread matched a successful initialization and holds no COM objects.
            unsafe { CoUninitialize() };
        }
    });
    if let Err(err) = spawned {
        warn!("cannot open {target}: {err}");
    }
}
