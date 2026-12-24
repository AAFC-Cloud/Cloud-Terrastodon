//! RAII guard suppressing `WM_DPICHANGED` suggested-rect overrides during
//! initial physical-pixel window placement restoration.

use crate::win32_window::set_suppress_dpi_suggested_rect;

/// Suppresses `WM_DPICHANGED` `suggested_rect` application on `hwnd_key` for
/// the duration of an explicit physical-pixel `SetWindowPos` restore.
pub(crate) struct PlacementRestoreGuard {
    hwnd_key: isize,
    active: bool,
}

impl PlacementRestoreGuard {
    pub(crate) fn enter(hwnd_key: isize) -> Self {
        let active = set_suppress_dpi_suggested_rect(hwnd_key, true);
        Self { hwnd_key, active }
    }
}

impl Drop for PlacementRestoreGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = set_suppress_dpi_suggested_rect(self.hwnd_key, false);
        }
    }
}
