//! Windows multi-monitor DPI, minimum track-size, and physical-pixel window
//! placement helpers for `eframe`/`winit`.
//!
//! Works around two upstream Windows 11 mixed-DPI bugs in `eframe 0.36.2` / `winit 0.30.13`:
//! 1. `egui-winit` freezes `min_inner_size` as `PhysicalSize` using the startup monitor's DPI
//!    and never updates it on `ScaleFactorChanged`, so moving across monitors with different
//!    DPI scales snaps to a different logical minimum size and can block Win+Arrow snapping.
//! 2. `winit 0.30.13`'s `WM_DPICHANGED` handler overrides Windows 11's `suggested_rect` with
//!    manual re-scaling, title-bar cursor bias during edge resizes, and pixel nudging across
//!    monitor boundaries (`rust-windowing/winit#4041`).
//!
//! Subclassing the root `HWND` lets `winit` update its internal scale factor and notify `egui`
//! while enforcing exact per-monitor DPI minimum track sizes in `WM_GETMINMAXINFO` and applying
//! Windows's canonical `suggested_rect` in `WM_DPICHANGED` without recursive DPI ping-pong.
//! Secondary torn-off windows are not subclassed and keep their own viewport lifecycle.

use crate::window_dpi_guard::WindowDpiGuard;
use eframe::CreationContext;
use eframe::egui::ViewportBuilder;

/// Default opening inner window size in logical points.
pub const DEFAULT_WINDOW_INNER_SIZE: [f32; 2] = [1280.0, 800.0];

/// Minimum inner window size in logical points across all monitor DPIs.
pub const MIN_WINDOW_INNER_SIZE: [f32; 2] = [320.0, 240.0];

/// Standard Windows baseline DPI (100% scale).
const BASE_DPI: u32 = 96;

/// Strip legacy window geometry loaded from `eframe`'s persisted `.ron` file.
///
/// `eframe 0.36.2` still loads any persisted `"window"` entry even when `persist_window`
/// is `false`, and `egui-winit` passes that position as `LogicalPosition` which `winit 0.30.13`
/// scales by the primary monitor's DPI (pushing secondary-monitor windows offscreen in mixed-DPI
/// setups). Clearing those fields lets Win32 create the hidden window cleanly before
/// [`crate::window_placement::WindowPlacement`] restores exact physical-pixel coordinates.
#[must_use]
pub fn clear_eframe_persisted_window_geometry(
    mut builder: ViewportBuilder,
    default_inner_size: [f32; 2],
) -> ViewportBuilder {
    builder.position = None;
    builder.inner_size = Some(default_inner_size.into());
    builder.maximized = None;
    builder.fullscreen = None;
    builder
}

/// Compute the physical minimum inner size in pixels for a given DPI and `egui` zoom factor.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "bounded logical window dimensions scaled by monitor DPI fit in i32"
)]
pub fn scaled_min_inner_pixels(min_logical: [f32; 2], dpi: u32, zoom_factor: f32) -> (i32, i32) {
    let effective_dpi = if dpi == 0 { BASE_DPI } else { dpi };
    let zoom = if zoom_factor.is_finite() && zoom_factor > 0.0 {
        f64::from(zoom_factor)
    } else {
        1.0
    };
    let scale = (f64::from(effective_dpi) / f64::from(BASE_DPI)) * zoom;
    let width = (f64::from(min_logical[0].max(1.0)) * scale)
        .round()
        .clamp(1.0, 16_384.0) as i32;
    let height = (f64::from(min_logical[1].max(1.0)) * scale)
        .round()
        .clamp(1.0, 16_384.0) as i32;
    (width, height)
}

/// Whether a Win32 `RECT` suggested by `WM_DPICHANGED` has positive dimensions.
#[must_use]
pub const fn is_valid_suggested_rect(left: i32, top: i32, right: i32, bottom: i32) -> bool {
    right > left && bottom > top
}

/// Install the platform multi-monitor DPI guard on the root window when supported.
#[must_use]
pub fn install_dpi_guard(
    cc: &CreationContext<'_>,
    min_logical: [f32; 2],
    zoom_factor: f32,
) -> WindowDpiGuard {
    WindowDpiGuard::install(cc, min_logical, zoom_factor)
}

#[cfg(windows)]
mod platform {
    use super::BASE_DPI;
    use super::is_valid_suggested_rect;
    use super::scaled_min_inner_pixels;
    use crate::dpi_change_guard::DpiChangeGuard;
    use crate::monitor_work_area::MonitorWorkArea;
    use crate::placement_restore_guard::PlacementRestoreGuard;
    use crate::screen_rect::ScreenRect;
    use crate::window_placement::WindowPlacement;
    use crate::window_subclass_state::WindowSubclassState;
    use eyre::Result;
    use eyre::WrapErr;
    use eyre::eyre;
    use raw_window_handle::HasWindowHandle;
    use raw_window_handle::RawWindowHandle;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::io;
    use std::ptr;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Foundation::LPARAM;
    use windows_sys::Win32::Foundation::LRESULT;
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Foundation::WPARAM;
    use windows_sys::Win32::Graphics::Gdi::EnumDisplayMonitors;
    use windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW;
    use windows_sys::Win32::Graphics::Gdi::HDC;
    use windows_sys::Win32::Graphics::Gdi::HMONITOR;
    use windows_sys::Win32::Graphics::Gdi::MONITORINFO;
    use windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::CallWindowProcW;
    use windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW;
    use windows_sys::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE;
    use windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE;
    use windows_sys::Win32::UI::WindowsAndMessaging::GWLP_WNDPROC;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetMenu;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongW;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowPlacement;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
    use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    use windows_sys::Win32::UI::WindowsAndMessaging::IsZoomed;
    use windows_sys::Win32::UI::WindowsAndMessaging::MINMAXINFO;
    use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
    use windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE;
    use windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOZORDER;
    use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos;
    use windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT;
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_DPICHANGED;
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_GETMINMAXINFO;
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_NCDESTROY;
    use windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC;
    use windows_sys::core::BOOL;

    thread_local! {
        static SUBCLASSES: RefCell<HashMap<isize, WindowSubclassState>> =
            RefCell::new(HashMap::new());
    }

    pub(crate) fn install_root_subclass(
        handle_owner: &impl HasWindowHandle,
        min_logical: [f32; 2],
        zoom_factor: f32,
    ) -> Option<isize> {
        let Ok(window_handle) = handle_owner.window_handle() else {
            return None;
        };
        let RawWindowHandle::Win32(win32) = window_handle.as_raw() else {
            return None;
        };
        let hwnd_key = win32.hwnd.get();
        let hwnd = hwnd_key as HWND;
        let proc_addr = (root_wndproc as *const ()).addr().cast_signed();
        // SAFETY: `hwnd` is a valid Win32 window handle owned by this GUI thread, and
        // `root_wndproc` matches Win32's `WNDPROC` ABI.
        let prev = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_addr) };
        if prev == 0 {
            return None;
        }
        // SAFETY: Non-zero `GWLP_WNDPROC` returned by `SetWindowLongPtrW` is a valid
        // Win32 `WNDPROC` function pointer for `CallWindowProcW`.
        let orig_proc: WNDPROC = unsafe { std::mem::transmute::<isize, WNDPROC>(prev) };
        SUBCLASSES.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut() {
                map.insert(
                    hwnd_key,
                    WindowSubclassState {
                        orig_proc,
                        min_logical,
                        zoom_factor,
                        in_dpi_change: false,
                        suppress_dpi_suggested_rect: false,
                        pending_dpi: None,
                    },
                );
            }
        });
        Some(hwnd_key)
    }

    pub(crate) fn update_subclass_zoom_factor(hwnd_key: isize, zoom_factor: f32) {
        SUBCLASSES.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut()
                && let Some(state) = map.get_mut(&hwnd_key)
            {
                state.zoom_factor = zoom_factor;
            }
        });
    }

    pub(crate) fn set_suppress_dpi_suggested_rect(hwnd_key: isize, suppress: bool) -> bool {
        let mut updated = false;
        SUBCLASSES.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut()
                && let Some(state) = map.get_mut(&hwnd_key)
            {
                state.suppress_dpi_suggested_rect = suppress;
                updated = true;
            }
        });
        updated
    }

    pub(crate) fn finish_dpi_change(hwnd_key: isize) {
        SUBCLASSES.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut()
                && let Some(state) = map.get_mut(&hwnd_key)
            {
                state.in_dpi_change = false;
                state.pending_dpi = None;
            }
        });
    }

    unsafe extern "system" fn root_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let hwnd_key = hwnd as isize;
        let state_snapshot = SUBCLASSES.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|map| map.get(&hwnd_key).copied())
        });
        let Some(state) = state_snapshot else {
            // SAFETY: Fallback to default Win32 procedure when subclass state is absent.
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        };

        match msg {
            WM_NCDESTROY => {
                SUBCLASSES.with(|cell| {
                    if let Ok(mut map) = cell.try_borrow_mut() {
                        map.remove(&hwnd_key);
                    }
                });
                let orig_addr = state
                    .orig_proc
                    .map_or(0, |proc_fn| (proc_fn as *const ()).addr().cast_signed());
                if orig_addr != 0 {
                    // SAFETY: Restores the original `winit` window procedure on destruction.
                    let _ = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, orig_addr) };
                }
                call_prev(state.orig_proc, hwnd, msg, wparam, lparam)
            }
            WM_GETMINMAXINFO => {
                let result = call_prev(state.orig_proc, hwnd, msg, wparam, lparam);
                apply_dpi_min_track_size(hwnd, state, lparam);
                result
            }
            WM_DPICHANGED => handle_dpi_changed(hwnd, hwnd_key, state, wparam, lparam),
            _ => call_prev(state.orig_proc, hwnd, msg, wparam, lparam),
        }
    }

    fn call_prev(
        orig_proc: WNDPROC,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: `orig_proc` was returned by `SetWindowLongPtrW(GWLP_WNDPROC)` for `hwnd`.
        unsafe { CallWindowProcW(orig_proc, hwnd, msg, wparam, lparam) }
    }

    fn apply_dpi_min_track_size(hwnd: HWND, state: WindowSubclassState, lparam: LPARAM) {
        if lparam == 0 {
            return;
        }
        let dpi = state.pending_dpi.unwrap_or_else(|| {
            // SAFETY: `hwnd` is the live window receiving `WM_GETMINMAXINFO`.
            let reported = unsafe { GetDpiForWindow(hwnd) };
            if reported == 0 { BASE_DPI } else { reported }
        });
        let (min_w, min_h) = scaled_min_inner_pixels(state.min_logical, dpi, state.zoom_factor);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: min_w,
            bottom: min_h,
        };
        // SAFETY: Querying standard style flags on the live window handle.
        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) }.cast_unsigned();
        // SAFETY: Querying extended style flags on the live window handle.
        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) }.cast_unsigned();
        // SAFETY: Checking whether the window has a Win32 menu bar.
        let has_menu = BOOL::from(!unsafe { GetMenu(hwnd) }.is_null());
        // SAFETY: `rect` is a valid stack `RECT` adjusted in place for the live DPI frame.
        let adjusted =
            unsafe { AdjustWindowRectExForDpi(&raw mut rect, style, has_menu, ex_style, dpi) };
        if adjusted != 0 {
            let mmi_ptr = lparam as *mut MINMAXINFO;
            // SAFETY: Windows guarantees `lparam` in `WM_GETMINMAXINFO` points to a valid
            // writable `MINMAXINFO` structure for the duration of the message.
            unsafe {
                (*mmi_ptr).ptMinTrackSize = POINT {
                    x: rect.right - rect.left,
                    y: rect.bottom - rect.top,
                };
            }
        }
    }

    fn handle_dpi_changed(
        hwnd: HWND,
        hwnd_key: isize,
        state: WindowSubclassState,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if state.in_dpi_change {
            // Absorb recursive `WM_DPICHANGED` bounce-backs triggered by `winit`'s internal
            // `SetWindowPos` before we apply Windows's canonical `suggested_rect`.
            return 0;
        }
        let new_dpi = u32::try_from(wparam & 0xFFFF).unwrap_or(BASE_DPI);
        let suggested = if lparam == 0 {
            None
        } else {
            let rect_ptr = lparam as *const RECT;
            // SAFETY: Windows guarantees `lparam` in `WM_DPICHANGED` points to a valid `RECT`.
            let rect = unsafe { *rect_ptr };
            is_valid_suggested_rect(rect.left, rect.top, rect.right, rect.bottom).then_some(rect)
        };

        SUBCLASSES.with(|cell| {
            if let Ok(mut map) = cell.try_borrow_mut()
                && let Some(entry) = map.get_mut(&hwnd_key)
            {
                entry.in_dpi_change = true;
                entry.pending_dpi = (new_dpi > 0).then_some(new_dpi);
            }
        });
        let _guard = DpiChangeGuard { hwnd_key };

        // Let `winit` update its internal `scale_factor` and dispatch `ScaleFactorChanged` to `egui`.
        let _ = call_prev(state.orig_proc, hwnd, WM_DPICHANGED, wparam, lparam);

        // SAFETY: Querying whether the live window is minimized before applying `suggested_rect`.
        let minimized = unsafe { IsIconic(hwnd) } != 0;
        if !minimized
            && !state.suppress_dpi_suggested_rect
            && let Some(rect) = suggested
        {
            // SAFETY: Applies the exact outer rectangle Windows 11 supplied in `WM_DPICHANGED`.
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
        }
        0
    }

    /// Enumerate all attached displays and their physical-pixel work areas.
    #[must_use]
    pub fn enumerate_monitor_work_areas() -> Vec<MonitorWorkArea> {
        unsafe extern "system" fn collect(
            monitor: HMONITOR,
            _hdc: HDC,
            _clip: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            // SAFETY: `lparam` points to the live `Vec<MonitorWorkArea>` on our stack
            // during `EnumDisplayMonitors`.
            let list = unsafe { &mut *(lparam as *mut Vec<MonitorWorkArea>) };
            let Ok(cb_size) = u32::try_from(size_of::<MONITORINFO>()) else {
                return 1;
            };
            let mut info = MONITORINFO {
                cbSize: cb_size,
                rcMonitor: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                rcWork: RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                dwFlags: 0,
            };
            // SAFETY: `monitor` was enumerated by Windows and `info` is initialized with `cbSize`.
            if unsafe { GetMonitorInfoW(monitor, &raw mut info) } == 0 {
                return 1;
            }
            let Some(bounds) = ScreenRect::new(
                info.rcMonitor.left,
                info.rcMonitor.top,
                info.rcMonitor.right,
                info.rcMonitor.bottom,
            ) else {
                return 1;
            };
            let Some(work) = ScreenRect::new(
                info.rcWork.left,
                info.rcWork.top,
                info.rcWork.right,
                info.rcWork.bottom,
            ) else {
                return 1;
            };
            list.push(MonitorWorkArea {
                bounds,
                work,
                primary: (info.dwFlags & MONITORINFOF_PRIMARY) != 0,
            });
            1
        }

        let mut monitors = Vec::new();
        let ptr = (&raw mut monitors) as isize;
        // SAFETY: `collect` only mutates `monitors` synchronously during `EnumDisplayMonitors`.
        let _ = unsafe { EnumDisplayMonitors(ptr::null_mut(), ptr::null(), Some(collect), ptr) };
        monitors
    }

    /// Capture the current physical-pixel placement of a visible, non-minimized window.
    ///
    /// Returns `None` while the window is hidden or minimized so minimization and exit
    /// never overwrite valid geometry with `(-32000, -32000)` or zero dimensions.
    #[must_use]
    pub fn capture_window_placement(
        hwnd_bits: isize,
        fallback_normal_rect: Option<ScreenRect>,
    ) -> Option<WindowPlacement> {
        let hwnd = hwnd_bits as *mut c_void;
        // SAFETY: Querying visibility of our live root HWND on the GUI thread.
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return None;
        }
        // SAFETY: Querying minimized state of our live root HWND on the GUI thread.
        if unsafe { IsIconic(hwnd) } != 0 {
            return None;
        }
        // SAFETY: Querying maximized state of our live root HWND on the GUI thread.
        let maximized = unsafe { IsZoomed(hwnd) } != 0;
        let normal_rect = if maximized {
            fallback_normal_rect.or_else(|| {
                let cb_size = u32::try_from(size_of::<WINDOWPLACEMENT>()).ok()?;
                let mut placement = WINDOWPLACEMENT {
                    length: cb_size,
                    flags: 0,
                    showCmd: 0,
                    ptMinPosition: POINT { x: 0, y: 0 },
                    ptMaxPosition: POINT { x: 0, y: 0 },
                    rcNormalPosition: RECT {
                        left: 0,
                        top: 0,
                        right: 0,
                        bottom: 0,
                    },
                };
                // SAFETY: `placement` has `length` initialized to its struct size.
                if unsafe { GetWindowPlacement(hwnd, &raw mut placement) } == 0 {
                    return None;
                }
                let workspace_rect = ScreenRect::new(
                    placement.rcNormalPosition.left,
                    placement.rcNormalPosition.top,
                    placement.rcNormalPosition.right,
                    placement.rcNormalPosition.bottom,
                )?;
                // `WINDOWPLACEMENT::rcNormalPosition` uses workspace coordinates relative to
                // the primary monitor's work-area origin; shift back into true screen pixels.
                let monitors = enumerate_monitor_work_areas();
                let (dx, dy) =
                    monitors
                        .iter()
                        .find(|monitor| monitor.primary)
                        .map_or((0, 0), |primary| {
                            (
                                primary.work.left() - primary.bounds.left(),
                                primary.work.top() - primary.bounds.top(),
                            )
                        });
                workspace_rect.offset(dx, dy)
            })?
        } else {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            // SAFETY: `rect` is an initialized writable output buffer for our live HWND.
            if unsafe { GetWindowRect(hwnd, &raw mut rect) } == 0 {
                return None;
            }
            ScreenRect::new(rect.left, rect.top, rect.right, rect.bottom)?
        };
        WindowPlacement::new(normal_rect, maximized)
    }

    /// Move and size `hwnd_bits` to an exact physical-pixel outer rectangle.
    ///
    /// Moving across mixed-DPI monitors triggers `WM_DPICHANGED`, during which `winit` updates
    /// its scale factor and may temporarily resize the window to Windows's suggested rectangle.
    /// Applying `SetWindowPos` a second time once the window sits on the target monitor's DPI
    /// lands on `target` pixel-for-pixel while keeping `winit` and `egui` DPI state synced.
    pub fn apply_window_rect(hwnd_bits: isize, target: ScreenRect) -> Result<()> {
        let hwnd = hwnd_bits as *mut c_void;
        let _restore_guard = PlacementRestoreGuard::enter(hwnd_bits);
        // SAFETY: Positioning the identified root window in physical screen coordinates.
        if unsafe {
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                target.left(),
                target.top(),
                target.width(),
                target.height(),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        } == 0
        {
            return Err(io::Error::last_os_error())
                .wrap_err("applying initial physical window rectangle");
        }
        let mut observed = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `observed` is an initialized writable output buffer for `hwnd`.
        if unsafe { GetWindowRect(hwnd, &raw mut observed) } != 0
            && ScreenRect::new(observed.left, observed.top, observed.right, observed.bottom)
                != Some(target)
        {
            // SAFETY: Re-applying exact physical dimensions after a cross-DPI `WM_DPICHANGED` transition.
            if unsafe {
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    target.left(),
                    target.top(),
                    target.width(),
                    target.height(),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            } == 0
            {
                return Err(io::Error::last_os_error())
                    .wrap_err("settling physical window rectangle across DPI transition");
            }
        }
        Ok(())
    }

    /// Restore initial saved placement (clamped to current displays) or ensure the default
    /// OS-chosen placement is reachable before the window becomes visible.
    ///
    /// Returns `true` when the restored window should be maximized once visible.
    pub fn restore_initial_window_placement(
        hwnd_bits: isize,
        saved: Option<&WindowPlacement>,
    ) -> Result<bool> {
        let Some(saved) = saved else {
            let _ = ensure_window_on_screen(hwnd_bits)?;
            return Ok(false);
        };
        let monitors = enumerate_monitor_work_areas();
        let Some(target) = saved.normal_rect().fit_to_monitors(&monitors) else {
            return Err(eyre!("No display available to restore window placement"));
        };
        apply_window_rect(hwnd_bits, target)?;
        tracing::info!(
            left = target.left(),
            top = target.top(),
            width = target.width(),
            height = target.height(),
            maximized = saved.maximized(),
            "Restored physical window placement"
        );
        Ok(saved.maximized())
    }

    /// Ensure a non-minimized root window is reachable on an attached display's work area.
    ///
    /// Preserves windows that are already reachable (including Aero-snapped windows with DWM
    /// resize borders). Recovers windows that are completely offscreen, mostly offscreen,
    /// oversized for their monitor, or whose title bar cannot be reached.
    pub fn ensure_window_on_screen(hwnd_bits: isize) -> Result<bool> {
        let hwnd = hwnd_bits as *mut c_void;
        // SAFETY: The caller supplies the app's own live root HWND on the GUI thread.
        if unsafe { IsIconic(hwnd) } != 0 {
            return Ok(false);
        }
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: The rectangle is initialized and writable for the Win32 call.
        if unsafe { GetWindowRect(hwnd, &raw mut rect) } == 0 {
            return Err(io::Error::last_os_error()).wrap_err("reading current window rectangle");
        }
        let Some(current) = ScreenRect::new(rect.left, rect.top, rect.right, rect.bottom) else {
            return Ok(false);
        };
        let monitors = enumerate_monitor_work_areas();
        let Some(target) = current.fit_to_monitors(&monitors) else {
            return Err(eyre!("No display available for offscreen window recovery"));
        };
        if target == current {
            return Ok(false);
        }
        apply_window_rect(hwnd_bits, target)?;
        tracing::info!(
            left = target.left(),
            top = target.top(),
            width = target.width(),
            height = target.height(),
            "Recovered unreachable window onto display work area"
        );
        Ok(true)
    }
}

#[cfg(windows)]
pub use platform::apply_window_rect;
#[cfg(windows)]
pub use platform::capture_window_placement;
#[cfg(windows)]
pub use platform::ensure_window_on_screen;
#[cfg(windows)]
pub use platform::enumerate_monitor_work_areas;
#[cfg(windows)]
pub(crate) use platform::finish_dpi_change;
#[cfg(windows)]
pub(crate) use platform::install_root_subclass;
#[cfg(windows)]
pub use platform::restore_initial_window_placement;
#[cfg(windows)]
pub(crate) use platform::set_suppress_dpi_suggested_rect;
#[cfg(windows)]
pub(crate) use platform::update_subclass_zoom_factor;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_inner_pixels_scale_proportionally_across_monitor_dpis() {
        let min = [320.0, 240.0];
        assert_eq!(scaled_min_inner_pixels(min, 96, 1.0), (320, 240));
        assert_eq!(scaled_min_inner_pixels(min, 120, 1.0), (400, 300));
        assert_eq!(scaled_min_inner_pixels(min, 144, 1.0), (480, 360));
        assert_eq!(scaled_min_inner_pixels(min, 192, 1.0), (640, 480));
        assert_eq!(scaled_min_inner_pixels(min, 0, 1.0), (320, 240));
        assert_eq!(scaled_min_inner_pixels(min, 96, 1.25), (400, 300));
    }

    #[test]
    fn suggested_rect_validation_rejects_empty_or_inverted_rects() {
        assert!(is_valid_suggested_rect(0, 0, 960, 1040));
        assert!(is_valid_suggested_rect(-1920, 0, -960, 1040));
        assert!(!is_valid_suggested_rect(100, 100, 100, 500));
        assert!(!is_valid_suggested_rect(500, 100, 100, 500));
        assert!(!is_valid_suggested_rect(0, 500, 960, 500));
    }

    #[test]
    fn clear_eframe_persisted_window_geometry_strips_stale_position_and_state() {
        let polluted = ViewportBuilder::default()
            .with_title("Cloud Terrastodon")
            .with_min_inner_size(MIN_WINDOW_INNER_SIZE)
            .with_position([7986.0, 1676.0])
            .with_inner_size([878.0, 1048.0])
            .with_maximized(true)
            .with_fullscreen(true);

        let cleaned = clear_eframe_persisted_window_geometry(polluted, DEFAULT_WINDOW_INNER_SIZE);
        assert_eq!(cleaned.position, None);
        assert_eq!(cleaned.inner_size, Some(DEFAULT_WINDOW_INNER_SIZE.into()));
        assert_eq!(cleaned.maximized, None);
        assert_eq!(cleaned.fullscreen, None);
        assert_eq!(cleaned.title.as_deref(), Some("Cloud Terrastodon"));
        assert_eq!(cleaned.min_inner_size, Some(MIN_WINDOW_INNER_SIZE.into()));
    }
}
