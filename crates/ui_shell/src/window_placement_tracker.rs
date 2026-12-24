//! Lifecycle coordinator for persisted physical-pixel window placement, DPI
//! minimum-size synchronization, and Win32 focus alignment on an `eframe` root window.

use crate::screen_rect::ScreenRect;
use crate::win32_window;
use crate::window_dpi_guard::WindowDpiGuard;
use crate::window_placement::WindowPlacement;
use eframe::CreationContext;
use eframe::egui::Context;
use eframe::egui::ViewportCommand;
use eframe::egui::ViewportId;
use eframe::egui::vec2;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

/// Delay before persisting root window move/resize geometry to disk.
pub const WINDOW_PLACEMENT_SAVE_DEBOUNCE: Duration = Duration::from_millis(750);

/// Tracks root window DPI minimum track size and debounced physical-pixel
/// placement persistence across `CreationContext`, `App::logic`/`App::ui`, and `App::on_exit`.
#[derive(Debug)]
pub struct WindowPlacementTracker {
    dpi_guard: WindowDpiGuard,
    placement_path: PathBuf,
    min_inner_size: [f32; 2],
    saved_placement: Option<WindowPlacement>,
    pending_placement: Option<WindowPlacement>,
    dirty_since: Option<Instant>,
    last_normal_rect: Option<ScreenRect>,
    pending_initial_maximize: bool,
    last_pixels_per_point: Option<f32>,
    last_zoom_factor: f32,
}

impl WindowPlacementTracker {
    /// Create a tracker that will persist physical placement at `placement_path`.
    #[must_use]
    pub fn new(placement_path: PathBuf, min_inner_size: [f32; 2]) -> Self {
        Self {
            dpi_guard: WindowDpiGuard::default(),
            placement_path,
            min_inner_size,
            saved_placement: None,
            pending_placement: None,
            dirty_since: None,
            last_normal_rect: None,
            pending_initial_maximize: false,
            last_pixels_per_point: None,
            last_zoom_factor: 1.0,
        }
    }

    /// Install the root DPI subclass and restore saved physical placement (clamped
    /// to currently attached monitors) before the window becomes visible.
    pub fn initialize(&mut self, cc: &CreationContext<'_>) {
        let zoom_factor = cc.egui_ctx.zoom_factor();
        self.last_zoom_factor = zoom_factor;
        self.dpi_guard = win32_window::install_dpi_guard(cc, self.min_inner_size, zoom_factor);
        let saved_placement = match WindowPlacement::load(&self.placement_path) {
            Ok(saved) => saved,
            Err(error) => {
                tracing::warn!(%error, "Failed to load saved window placement");
                None
            }
        };
        let mut pending_initial_maximize = false;
        #[cfg(windows)]
        if let Some(hwnd) = self.dpi_guard.hwnd_bits() {
            match win32_window::restore_initial_window_placement(hwnd, saved_placement.as_ref()) {
                Ok(should_maximize) => pending_initial_maximize = should_maximize,
                Err(error) => {
                    tracing::warn!(%error, "Could not restore initial window placement");
                }
            }
        }
        self.saved_placement = saved_placement;
        self.pending_placement = saved_placement;
        self.dirty_since = None;
        self.last_normal_rect = saved_placement.map(WindowPlacement::normal_rect);
        self.pending_initial_maximize = pending_initial_maximize;
    }

    /// Observe live window geometry and persist debounced updates.
    ///
    /// Call from `App::logic` (scheduling a repaint when dirty) and `App::ui`.
    pub fn sync_placement(&mut self, ctx: &Context, now: Instant) {
        #[cfg(windows)]
        if let Some(hwnd) = self.dpi_guard.hwnd_bits()
            && let Some(current) =
                win32_window::capture_window_placement(hwnd, self.last_normal_rect)
        {
            if !current.maximized() {
                self.last_normal_rect = Some(current.normal_rect());
            }
            if self.pending_placement != Some(current) {
                self.pending_placement = Some(current);
                if self.saved_placement == Some(current) {
                    self.dirty_since = None;
                } else {
                    self.dirty_since = Some(now);
                }
            }
        }

        if let (Some(placement), Some(dirty_since)) = (self.pending_placement, self.dirty_since)
            && self.saved_placement != Some(placement)
            && now.saturating_duration_since(dirty_since) >= WINDOW_PLACEMENT_SAVE_DEBOUNCE
        {
            match placement.save(&self.placement_path) {
                Ok(()) => {
                    self.saved_placement = Some(placement);
                    self.dirty_since = None;
                }
                Err(error) => {
                    tracing::warn!(%error, "Failed to save window placement");
                    self.dirty_since = Some(now);
                }
            }
        }

        if self.dirty_since.is_some() {
            ctx.request_repaint_after(WINDOW_PLACEMENT_SAVE_DEBOUNCE);
        }
    }

    /// Apply any deferred initial maximize command, synchronize DPI minimum track
    /// size after zoom or monitor-scale changes, and observe current placement.
    pub fn sync_frame(&mut self, ctx: &Context, now: Instant) {
        if std::mem::take(&mut self.pending_initial_maximize) {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Maximized(true));
        }
        let zoom_factor = ctx.zoom_factor();
        if (zoom_factor - self.last_zoom_factor).abs() > 0.001 {
            self.last_zoom_factor = zoom_factor;
            self.dpi_guard.update_zoom_factor(zoom_factor);
        }
        let ppp = ctx.pixels_per_point();
        if self
            .last_pixels_per_point
            .is_none_or(|prev| (prev - ppp).abs() > 0.001)
        {
            self.last_pixels_per_point = Some(ppp);
            ctx.send_viewport_cmd_to(
                ViewportId::ROOT,
                ViewportCommand::MinInnerSize(vec2(self.min_inner_size[0], self.min_inner_size[1])),
            );
        }
        self.sync_placement(ctx, now);
    }

    /// Flush any unsaved placement immediately on application shutdown.
    pub fn flush_on_exit(&mut self) {
        if let Some(placement) = self.pending_placement
            && self.saved_placement != Some(placement)
        {
            match placement.save(&self.placement_path) {
                Ok(()) => {
                    self.saved_placement = Some(placement);
                    self.dirty_since = None;
                }
                Err(error) => {
                    tracing::warn!(%error, "Failed to save window placement on exit");
                }
            }
        }
    }
}
