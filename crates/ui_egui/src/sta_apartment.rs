use eyre::Result;
use eyre::ensure;
use std::marker::PhantomData;
use std::rc::Rc;
use windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED;
use windows_sys::Win32::System::Com::CoInitializeEx;
use windows_sys::Win32::System::Com::CoUninitialize;

/// COM must be uninitialized on the same thread that initialized it.
pub(crate) struct StaApartment(PhantomData<Rc<()>>);

impl StaApartment {
    pub fn initialize() -> Result<Self> {
        // SAFETY: The reserved argument is null. Both S_OK and S_FALSE
        // require a matching CoUninitialize on this thread.
        let result = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        ensure!(
            result >= 0,
            "Could not initialize the file picker ({result:#x})"
        );
        Ok(Self(PhantomData))
    }
}

impl Drop for StaApartment {
    fn drop(&mut self) {
        // SAFETY: Only a successful initialization creates this non-Send guard.
        unsafe { CoUninitialize() };
    }
}
