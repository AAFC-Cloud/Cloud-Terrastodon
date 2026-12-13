use eframe::CreationContext;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::RawInput;
use eframe::egui::ViewportId;
use raw_window_handle::HasWindowHandle;
use raw_window_handle::RawWindowHandle;
use std::num::NonZeroIsize;
use tracing::debug;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;
use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;

/// Keeps Win32 keyboard focus and egui's window-focus flag aligned for the
/// top-level desktop window.
///
/// On Windows, if the top-level window is active ([GetActiveWindow]) and in
/// the foreground ([GetForegroundWindow]) while no window on the GUI thread
/// holds Win32 keyboard focus ([GetFocus] returns `NULL`), Windows delivers
/// ordinary keystrokes as [`WM_SYSKEYDOWN`] and [`WM_SYSCHAR`] with bit 29
/// (`KF_ALTDOWN`) clear. `winit` still translates those into text input, so
/// typing works, yet `winit`'s `has_active_focus()` stays `false` (hiding
/// `TextEdit` carets and focused borders) and `DefWindowProcW` plays the
/// default Windows beep for each `WM_SYSCHAR`. Clicking inside an already
/// active window does not re-send `WM_ACTIVATE`, so focus stays broken until
/// another window steals and returns activation.
///
/// Reclaiming focus with [SetFocus] when our own visible, enabled,
/// non-minimized window is already foreground and active restores normal
/// `WM_KEYDOWN`/`WM_CHAR` delivery and `WindowEvent::Focused(true)` without
/// stealing focus from other applications or owned popups.
///
/// [GetActiveWindow]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getactivewindow
/// [GetFocus]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getfocus
/// [GetForegroundWindow]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getforegroundwindow
/// [SetFocus]: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setfocus
/// [`WM_SYSKEYDOWN`]: https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-syskeydown
/// [`WM_SYSCHAR`]: https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-syschar
#[derive(Debug, Default)]
pub(crate) struct WindowsFocusSync {
    hwnd: Option<NonZeroIsize>,
    requested_initial_repaint: bool,
}

impl WindowsFocusSync {
    pub(crate) fn from_creation_context(context: &CreationContext<'_>) -> Self {
        let hwnd = context
            .window_handle()
            .ok()
            .and_then(|handle| match handle.as_raw() {
                RawWindowHandle::Win32(window) => Some(window.hwnd),
                _ => None,
            });
        Self {
            hwnd,
            requested_initial_repaint: false,
        }
    }

    pub(crate) fn sync(&mut self, ctx: &Context, input: &mut RawInput) {
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let hwnd = hwnd.get() as HWND;
        // SAFETY: `hwnd` is borrowed from eframe's live root window on the GUI
        // thread. These read-only Win32 queries tolerate any handle and do not
        // transfer ownership.
        let (visible, enabled, minimized, is_foreground, is_active, current_focus) = unsafe {
            (
                IsWindowVisible(hwnd) != 0,
                IsWindowEnabled(hwnd) != 0,
                IsIconic(hwnd) != 0,
                GetForegroundWindow() == hwnd,
                GetActiveWindow() == hwnd,
                GetFocus(),
            )
        };
        self.reconcile_state(
            ctx,
            input,
            visible,
            enabled,
            minimized,
            is_foreground,
            is_active,
            current_focus.is_null(),
            current_focus == hwnd,
            || {
                // SAFETY: `reconcile_state` only invokes this closure when our
                // own GUI-thread window is visible, enabled, non-minimized,
                // foreground, active, and `GetFocus()` is NULL.
                unsafe {
                    SetFocus(hwnd);
                    GetFocus() == hwnd
                }
            },
        );
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "explicit Win32 window visibility, activation, and focus snapshot"
    )]
    fn reconcile_state(
        &mut self,
        ctx: &Context,
        input: &mut RawInput,
        visible: bool,
        enabled: bool,
        minimized: bool,
        is_foreground: bool,
        is_active: bool,
        focus_is_null: bool,
        focus_is_self: bool,
        restore_focus: impl FnOnce() -> bool,
    ) {
        if input.viewport_id != ViewportId::ROOT {
            return;
        }
        if !visible {
            // eframe paints Frame 1 while hidden before `post_rendering` calls
            // `window.set_visible(true)`. Schedule one follow-up pass so we
            // verify Win32 focus immediately after the window is shown.
            if !self.requested_initial_repaint {
                self.requested_initial_repaint = true;
                ctx.request_repaint();
            }
            return;
        }
        self.requested_initial_repaint = true;

        if !enabled || minimized || !is_foreground || !is_active {
            return;
        }

        let has_keyboard_focus = if focus_is_null {
            debug!(
                egui_focused = input.focused,
                viewport_focused = ?input.viewport().focused,
                "Active foreground Windows GUI window has no Win32 keyboard focus; calling SetFocus"
            );
            let restored = restore_focus();
            if restored {
                ctx.request_repaint();
            }
            restored
        } else {
            focus_is_self
        };

        let has_focus_loss_event = input
            .events
            .iter()
            .any(|event| matches!(event, Event::WindowFocused(false)));
        if has_keyboard_focus && !input.focused && !has_focus_loss_event {
            if !focus_is_null {
                debug!(
                    viewport_focused = ?input.viewport().focused,
                    "Synchronizing stale egui focus flag with focused foreground Windows window"
                );
            }
            input.focused = true;
            if let Some(viewport) = input.viewports.get_mut(&input.viewport_id) {
                viewport.focused = Some(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn active_foreground_window_with_null_win32_focus_restores_focus_and_syncs_raw_input() {
        let ctx = Context::default();
        let mut sync = WindowsFocusSync::default();
        let mut input = RawInput {
            focused: false,
            ..Default::default()
        };
        let restore_calls = Cell::new(0usize);

        sync.reconcile_state(
            &ctx,
            &mut input,
            true,
            true,
            false,
            true,
            true,
            true,
            false,
            || {
                restore_calls.set(restore_calls.get() + 1);
                true
            },
        );

        assert_eq!(restore_calls.get(), 1);
        assert!(input.focused);
        assert_eq!(input.viewport().focused, Some(true));
    }

    #[test]
    fn already_focused_foreground_window_syncs_stale_egui_focused_flag_without_set_focus() {
        let ctx = Context::default();
        let mut sync = WindowsFocusSync::default();
        let mut input = RawInput {
            focused: false,
            ..Default::default()
        };
        let restore_calls = Cell::new(0usize);

        sync.reconcile_state(
            &ctx,
            &mut input,
            true,
            true,
            false,
            true,
            true,
            false,
            true,
            || {
                restore_calls.set(restore_calls.get() + 1);
                true
            },
        );

        assert_eq!(restore_calls.get(), 0);
        assert!(input.focused);
        assert_eq!(input.viewport().focused, Some(true));
    }

    #[test]
    fn non_root_viewport_input_is_never_modified() {
        let ctx = Context::default();
        let mut sync = WindowsFocusSync::default();
        let child_viewport = ViewportId::from_hash_of("child-viewport");
        let mut input = RawInput {
            viewport_id: child_viewport,
            focused: false,
            ..Default::default()
        };
        input.viewports.entry(child_viewport).or_default();

        sync.reconcile_state(
            &ctx,
            &mut input,
            true,
            true,
            false,
            true,
            true,
            true,
            false,
            || panic!("SetFocus should not run for a child viewport"),
        );

        assert!(!input.focused);
        assert_eq!(input.viewport().focused, None);
    }

    #[test]
    fn background_disabled_minimized_or_child_focused_window_never_steals_focus() {
        let ctx = Context::default();
        let cases = [
            // Hidden startup frame
            (false, true, false, true, true, true, false),
            // Disabled by modal dialog
            (true, false, false, true, true, true, false),
            // Minimized
            (true, true, true, true, true, true, false),
            // Background window (another app is foreground)
            (true, true, false, false, false, true, false),
            // Another owned/child HWND on the thread holds keyboard focus
            (true, true, false, true, true, false, false),
        ];

        for (visible, enabled, minimized, is_foreground, is_active, focus_is_null, focus_is_self) in
            cases
        {
            let mut sync = WindowsFocusSync::default();
            let mut input = RawInput {
                focused: false,
                ..Default::default()
            };
            let restore_calls = Cell::new(0usize);

            sync.reconcile_state(
                &ctx,
                &mut input,
                visible,
                enabled,
                minimized,
                is_foreground,
                is_active,
                focus_is_null,
                focus_is_self,
                || {
                    restore_calls.set(restore_calls.get() + 1);
                    true
                },
            );

            assert_eq!(restore_calls.get(), 0);
            assert!(!input.focused);
        }
    }

    #[test]
    fn focus_loss_event_in_current_batch_prevents_forcing_focused_true() {
        let ctx = Context::default();
        let mut sync = WindowsFocusSync::default();
        let mut input = RawInput {
            focused: false,
            events: vec![Event::WindowFocused(false)],
            ..Default::default()
        };

        sync.reconcile_state(
            &ctx,
            &mut input,
            true,
            true,
            false,
            true,
            true,
            false,
            true,
            || panic!("SetFocus should not be called when focus is already on self"),
        );

        assert!(!input.focused);
    }

    #[test]
    fn failed_set_focus_does_not_claim_egui_focus() {
        let ctx = Context::default();
        let mut sync = WindowsFocusSync::default();
        let mut input = RawInput {
            focused: false,
            ..Default::default()
        };

        sync.reconcile_state(
            &ctx,
            &mut input,
            true,
            true,
            false,
            true,
            true,
            true,
            false,
            || false,
        );

        assert!(!input.focused);
    }
}
