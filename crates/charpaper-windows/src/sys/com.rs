use std::marker::PhantomData;
use std::rc::Rc;

use windows::Win32::System::Com::COINIT;
use windows::Win32::System::Com::CoInitializeEx;
use windows::Win32::System::Com::CoUninitialize;

// Every successful COM initialization must be balanced back on this thread.
pub(crate) struct ComApartment(PhantomData<Rc<()>>);

impl ComApartment {
    pub fn initialize(mode: COINIT) -> windows::core::Result<Self> {
        // SAFETY: the reserved argument is null, and COM records initialization for this thread.
        unsafe { CoInitializeEx(None, mode) }.ok()?;
        Ok(Self(PhantomData))
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: initialization succeeded and the guard cannot move to another thread.
        unsafe { CoUninitialize() };
    }
}
