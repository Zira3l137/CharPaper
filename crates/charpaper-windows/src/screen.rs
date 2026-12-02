use std::ffi::c_void;
use std::sync::Once;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;

use tracing::warn;
use windows_sys::Win32::System::Power::DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS;
use windows_sys::Win32::System::Power::POWERBROADCAST_SETTING;
use windows_sys::Win32::System::Power::PowerSettingRegisterNotification;
use windows_sys::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
use windows_sys::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;
use windows_sys::Win32::UI::WindowsAndMessaging::PBT_POWERSETTINGCHANGE;
use windows_sys::core::GUID;

// What Windows says of the screens: 0 off, 1 on, 2 dimmed.
const OFF: u32 = 0;
const ON: u32 = 1;

static SCREENS: AtomicU32 = AtomicU32::new(ON);
static WATCHING: Once = Once::new();

// Whether Windows turned the screens off, as its power settings do after a while, without
// locking. Nothing asked can tell; Windows only says so as it happens, to whoever asked to be
// told, here through a callback on a thread of its own, which answers at once with how they
// are now.
pub fn is_off() -> bool {
    WATCHING.call_once(watch);
    SCREENS.load(Ordering::Relaxed) == OFF
}

fn watch() {
    // Windows keeps the pointer to these for as long as the process asks to be told.
    let recipient = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(changed),
        Context: std::ptr::null_mut(),
    }));
    let mut handle = std::ptr::null_mut();
    // SAFETY: the GUID and callback descriptor outlive the registration, and handle is writable.
    let result = unsafe {
        PowerSettingRegisterNotification(
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_CALLBACK,
            recipient as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS as *mut c_void,
            &mut handle,
        )
    };
    if result != 0 {
        warn!("cannot tell when the screens turn off: error {result}");
    }
}

unsafe extern "system" fn changed(
    _context: *const c_void,
    kind: u32,
    setting: *const c_void,
) -> u32 {
    if kind != PBT_POWERSETTINGCHANGE || setting.is_null() {
        return 0;
    }
    let setting = setting.cast::<POWERBROADCAST_SETTING>();
    // SAFETY: Windows supplies the fixed header for this event. Read its fields without
    // borrowing a full struct because the payload is variable-length.
    let (guid, length) = unsafe {
        (
            (&raw const (*setting).PowerSetting).read_unaligned(),
            (&raw const (*setting).DataLength).read_unaligned(),
        )
    };
    if same(&guid, &GUID_CONSOLE_DISPLAY_STATE) && length == size_of::<u32>() as u32 {
        // SAFETY: DataLength confirms that the payload contains the display state's DWORD.
        let state = unsafe { (&raw const (*setting).Data).cast::<u32>().read_unaligned() };
        SCREENS.store(state, Ordering::Relaxed);
    }
    0
}

// windows-sys's GUID has no PartialEq.
fn same(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_notification_needs_a_full_dword() {
        #[repr(C)]
        struct Notification {
            guid: GUID,
            length: u32,
            data: u32,
        }

        let mut setting = Notification { guid: GUID_CONSOLE_DISPLAY_STATE, length: 1, data: OFF };
        let event = PBT_POWERSETTINGCHANGE;

        // SAFETY: this fixture has the fixed header layout and accessible storage for four bytes.
        unsafe { changed(std::ptr::null(), event, (&raw const setting).cast()) };
        assert_eq!(SCREENS.load(Ordering::Relaxed), ON);

        setting.length = 4;
        // SAFETY: the fixture now also declares its full four-byte payload.
        unsafe { changed(std::ptr::null(), event, (&raw const setting).cast()) };
        assert_eq!(SCREENS.swap(ON, Ordering::Relaxed), OFF);
    }
}
