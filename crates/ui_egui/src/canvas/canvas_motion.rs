use super::canvas_painter::CanvasPainter;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::Id;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::time::Duration;
use std::time::Instant;

/// Last camera motion per drawing surface, including simultaneous previews.
/// Retain only requested levels and view state between passes.
pub(super) struct CanvasMotion {
    view: CanvasViewport,
    changed: Option<Instant>,
    pub seen: u64,
    pub demand: Vec<(CanvasAssetDigest, u32)>,
}

impl CanvasMotion {
    /// On a cold start request detail immediately. During continuous zooming
    /// keep the current preview until the camera pauses for a few frames.
    const DELAY: Duration = Duration::from_millis(100);

    pub fn observe(
        slots: &mut HashMap<Id, Self>,
        surface: &CanvasPainter,
        plan: &BTreeMap<&CanvasAssetDigest, (u32, bool)>,
    ) -> Duration {
        let ctx = surface.paint.ctx();
        let origin = surface.area.min;
        let id = Id::new((
            ctx.viewport_id(),
            surface.paint.layer_id(),
            origin.x.to_bits(),
            origin.y.to_bits(),
        ));
        let seen = ctx.cumulative_pass_nr();
        let slot = slots.entry(id).or_insert(Self {
            view: surface.view,
            changed: None,
            seen,
            demand: Vec::new(),
        });
        if slot.view != surface.view {
            slot.changed = Some(Instant::now());
            slot.view = surface.view;
        }
        slot.seen = seen;
        slot.demand.clear();
        slot.demand
            .extend(plan.iter().map(|(&key, &(side, _))| (*key, side)));
        slot.changed.map_or(Duration::ZERO, |then| {
            Self::DELAY.saturating_sub(then.elapsed())
        })
    }
}
