//! Per-HWND state tracked by the Windows root-window DPI subclass.

use windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC;

/// Subclass state for the root Win32 window handling per-monitor DPI minimum
/// track sizes and `WM_DPICHANGED` canonical rectangle enforcement.
#[derive(Clone, Copy)]
pub(crate) struct WindowSubclassState {
    pub(crate) orig_proc: WNDPROC,
    pub(crate) min_logical: [f32; 2],
    pub(crate) zoom_factor: f32,
    pub(crate) in_dpi_change: bool,
    pub(crate) suppress_dpi_suggested_rect: bool,
    pub(crate) pending_dpi: Option<u32>,
}
