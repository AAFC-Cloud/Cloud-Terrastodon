//! RAII guard clearing transient `WM_DPICHANGED` re-entrancy state.

use crate::win32_window::finish_dpi_change;

/// Resets `in_dpi_change` and `pending_dpi` when leaving `WM_DPICHANGED`.
pub(crate) struct DpiChangeGuard {
    pub(crate) hwnd_key: isize,
}

impl Drop for DpiChangeGuard {
    fn drop(&mut self) {
        finish_dpi_change(self.hwnd_key);
    }
}
