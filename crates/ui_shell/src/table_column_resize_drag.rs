use eframe::egui::Context;
use eframe::egui::Id;

/// Active column-boundary drag snapshot so leftward cascade collapse and
/// mid-drag reversal compute smoothly relative to the drag's starting geometry.
#[derive(Clone, Debug)]
pub(crate) struct TableColumnResizeDrag {
    pub boundary_index: usize,
    pub anchor_x: f32,
    pub initial_widths: Vec<f32>,
}

impl TableColumnResizeDrag {
    fn storage_id(table_id: Id) -> Id {
        Id::new(("table-column-resize-drag-v1", table_id))
    }

    #[must_use]
    pub fn load(ctx: &Context, table_id: Id) -> Option<Self> {
        ctx.data(|data| data.get_temp::<Self>(Self::storage_id(table_id)))
    }

    pub fn save(ctx: &Context, table_id: Id, drag: Self) {
        ctx.data_mut(|data| data.insert_temp(Self::storage_id(table_id), drag));
    }

    pub fn clear(ctx: &Context, table_id: Id) {
        ctx.data_mut(|data| data.remove::<Self>(Self::storage_id(table_id)));
    }
}
