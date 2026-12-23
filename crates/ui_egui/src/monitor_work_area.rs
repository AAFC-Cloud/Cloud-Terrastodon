//! Physical-pixel geometry for one attached display monitor.

use crate::screen_rect::ScreenRect;

/// Physical-pixel bounds and usable work area for one attached display.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MonitorWorkArea {
    /// Full display rectangle in physical Win32 screen coordinates.
    pub(crate) bounds: ScreenRect,
    /// Usable work area excluding docked taskbars and appbars, in physical screen coordinates.
    pub(crate) work: ScreenRect,
    /// Whether this display is the OS primary monitor.
    pub(crate) primary: bool,
}
