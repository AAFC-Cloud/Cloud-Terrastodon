use super::canvas_painter::CanvasPainter;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::Id;
use eframe::egui::ViewportId;
use std::collections::HashMap;
use std::time::Duration;
use std::time::Instant;

/// Motion belongs to the drawing or thumbnail, independent of the pixel
/// coordinates it occupies after scrolling or rearranging a split view.
pub(super) struct CanvasMotion {
    view: CanvasViewport,
    changed: Option<Instant>,
    pub seen: u64,
}

impl CanvasMotion {
    const DELAY: Duration = Duration::from_millis(100);

    pub fn observe(slots: &mut HashMap<Id, Self>, surface: &CanvasPainter) -> Duration {
        let ctx = surface.paint.ctx();
        let id = surface.id.with(ctx.viewport_id());
        let seen = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
        let slot = slots.entry(id).or_insert(Self {
            view: surface.view,
            changed: None,
            seen,
        });
        if slot.view != surface.view {
            slot.changed = Some(Instant::now());
            slot.view = surface.view;
        }
        slot.seen = seen;
        slot.changed.map_or(Duration::ZERO, |then| {
            Self::DELAY.saturating_sub(then.elapsed())
        })
    }
}
