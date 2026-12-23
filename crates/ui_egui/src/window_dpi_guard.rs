//! Handle to the root window's Windows multi-monitor DPI subclass.

use eframe::CreationContext;

/// Lightweight handle for querying the root `HWND` and updating `egui` zoom
/// factor on the subclassed root window.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WindowDpiGuard {
    #[cfg(windows)]
    hwnd_key: Option<isize>,
}

impl WindowDpiGuard {
    #[cfg(windows)]
    pub(crate) fn install(
        cc: &CreationContext<'_>,
        min_logical: [f32; 2],
        zoom_factor: f32,
    ) -> Self {
        Self {
            hwnd_key: crate::win32_window::install_root_subclass(cc, min_logical, zoom_factor),
        }
    }

    #[cfg(not(windows))]
    pub(crate) fn install(
        _cc: &CreationContext<'_>,
        _min_logical: [f32; 2],
        _zoom_factor: f32,
    ) -> Self {
        Self {}
    }

    #[cfg(windows)]
    #[must_use]
    pub(crate) const fn hwnd_bits(&self) -> Option<isize> {
        self.hwnd_key
    }

    #[cfg(windows)]
    pub(crate) fn update_zoom_factor(&self, zoom_factor: f32) {
        if let Some(hwnd_key) = self.hwnd_key {
            crate::win32_window::update_subclass_zoom_factor(hwnd_key, zoom_factor);
        }
    }

    #[cfg(not(windows))]
    pub(crate) fn update_zoom_factor(&self, _zoom_factor: f32) {}
}
