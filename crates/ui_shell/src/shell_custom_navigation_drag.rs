use crate::portal_window_id::PortalWindowId;
use crate::shell_icon::ShellIcon;

/// Origin window and preview metadata for a host-specific navigation drag payload.
///
/// Returned by [`crate::portal_shell_host::PortalShellHost::active_custom_navigation_drag`]
/// so [`crate::portal_shell::PortalShell`] can track cross-window drop targets, render the
/// floating OS drag preview, and tear the item off into a new OS window on release.
#[derive(Clone)]
pub struct ShellCustomNavigationDrag {
    pub source_window: PortalWindowId,
    pub title: String,
    pub icon: ShellIcon,
}
