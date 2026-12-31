use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Rect;

/// Tracks the reserved bottom strip across vertically collapsible navigation
/// rails rendered in the same pane so one wide Collapse All button can rest
/// directly beneath their individual vertical-collapse toggles.
#[derive(Clone, Debug, Default)]
pub(crate) struct SidebarCollapseAllStrip {
    active: bool,
    rects: Vec<Rect>,
}

impl SidebarCollapseAllStrip {
    pub const HEIGHT: f32 = 20.0;

    fn storage_id() -> Id {
        Id::new("sidebar-collapse-all-strip-active")
    }

    pub fn begin(ctx: &Context, active: bool) {
        ctx.data_mut(|data| {
            data.insert_temp(
                Self::storage_id(),
                Self {
                    active,
                    rects: Vec::new(),
                },
            );
        });
    }

    pub fn set_active(ctx: &Context, active: bool) {
        ctx.data_mut(|data| {
            if let Some(mut strip) = data.get_temp::<Self>(Self::storage_id()) {
                strip.active = active;
                data.insert_temp(Self::storage_id(), strip);
            }
        });
    }

    #[must_use]
    pub fn is_active(ctx: &Context) -> bool {
        ctx.data(|data| {
            data.get_temp::<Self>(Self::storage_id())
                .is_some_and(|strip| strip.active)
        })
    }

    pub fn record(ctx: &Context, rect: Rect) {
        if !rect.is_positive() {
            return;
        }
        ctx.data_mut(|data| {
            if let Some(mut strip) = data.get_temp::<Self>(Self::storage_id()) {
                strip.rects.push(rect);
                data.insert_temp(Self::storage_id(), strip);
            }
        });
    }

    #[must_use]
    pub fn finish(ctx: &Context) -> Option<Rect> {
        let strip = ctx.data_mut(|data| data.remove_temp::<Self>(Self::storage_id()))?;
        let first = *strip.rects.first()?;
        let mut union = first;
        for rect in strip.rects.into_iter().skip(1) {
            if (rect.bottom() - first.bottom()).abs() <= 2.0
                && (rect.top() - first.top()).abs() <= 2.0
            {
                union = union.union(rect);
            }
        }
        union.is_positive().then_some(union)
    }
}
