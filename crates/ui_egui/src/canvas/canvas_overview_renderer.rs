use super::canvas_editor::CanvasEditor;
use super::canvas_library::ensure_canvas;
use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_painter::zoom_label;
use super::canvas_textures::CanvasTextures;
use super::canvas_view::CanvasView;
use crate::format_timestamp::format_timestamp;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use cloud_terrastodon_ui_shell::reflected_table_cell_renderer::ReflectedTableCellRenderer;
use eframe::egui::CursorIcon;
use eframe::egui::Label;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Ui;
use eframe::egui::vec2;
use eyre::Result;
use std::collections::HashMap;
use std::sync::mpsc::Receiver;

/// Stateful cell renderer for the Excalidraw overview [`crate::reflected_table::ReflectedTable`],
/// painting live [`CanvasPainter::preview`] thumbnails, rich drawing titles, whole-row click/drag
/// navigation, and thumbnail hover previews.
pub(super) struct CanvasOverviewRenderer<'a> {
    pub(super) editors: &'a mut HashMap<CanvasId, CanvasEditor>,
    pub(super) textures: &'a mut CanvasTextures,
    pub(super) loading: &'a mut HashMap<CanvasId, Option<Receiver<Result<CanvasSnapshot>>>>,
    pub(super) load_error: &'a HashMap<CanvasId, String>,
    pub(super) store: &'a CanvasStore,
    pub(super) wide: bool,
    thumbnails: HashMap<CanvasId, Rect>,
}

impl<'a> CanvasOverviewRenderer<'a> {
    pub(super) const PREVIEW_COLUMN_KEY: &'static str = "preview";
    pub(super) const TITLE_COLUMN_KEY: &'static str = "title";

    pub(super) fn new(
        editors: &'a mut HashMap<CanvasId, CanvasEditor>,
        textures: &'a mut CanvasTextures,
        loading: &'a mut HashMap<CanvasId, Option<Receiver<Result<CanvasSnapshot>>>>,
        load_error: &'a HashMap<CanvasId, String>,
        store: &'a CanvasStore,
        wide: bool,
    ) -> Self {
        Self {
            editors,
            textures,
            loading,
            load_error,
            store,
            wide,
            thumbnails: HashMap::new(),
        }
    }

    fn draw_thumbnail(&mut self, ui: &mut Ui, id: CanvasId) {
        ensure_canvas(
            ui.ctx(),
            id,
            self.store,
            self.editors,
            self.loading,
            self.load_error,
        );
        let frame = ui.max_rect().shrink(5.);
        let Some(editor) = self.editors.get(&id) else {
            if self.load_error.contains_key(&id) {
                ui.weak("Unavailable");
            } else {
                ui.spinner();
            }
            return;
        };
        CanvasPainter::preview(
            ui.make_persistent_id(("canvas-thumbnail", id)),
            ui.painter(),
            frame,
            editor.doc.viewport,
            &editor.doc,
            self.textures,
            None,
        );
    }
}

impl<'row> ReflectedTableCellRenderer<'row, PortalTabOpen> for CanvasOverviewRenderer<'_> {
    fn show_cell(
        &mut self,
        ui: &mut Ui,
        column: &ReflectedTableColumn,
        row: ReflectedValue<'row>,
    ) -> Option<Option<PortalTabOpen>> {
        let entry = row.get::<CanvasSummary>()?;
        match column.key() {
            Self::PREVIEW_COLUMN_KEY => {
                let thumbnail = ui.max_rect().intersect(ui.clip_rect());
                self.thumbnails.insert(entry.id, thumbnail);
                self.draw_thumbnail(ui, entry.id);
                Some(None)
            }
            Self::TITLE_COLUMN_KEY => {
                let view = self
                    .editors
                    .get(&entry.id)
                    .map_or(entry.viewport, |editor| editor.doc.viewport);
                let zoom = zoom_label(view.zoom);
                let time = format_timestamp(entry.revision.saved_at);
                ui.vertical(|ui| {
                    ui.add_space(if self.wide { 24. } else { 7. });
                    ui.add(
                        Label::new(RichText::new(entry.title.as_str()).strong().size(15.))
                            .truncate(),
                    );
                    let details = if self.wide {
                        format!(
                            "{zoom}  ·  r{}  ·  {}",
                            entry.revision.number, entry.revision.change
                        )
                    } else {
                        let unit = if entry.elements == 1 { "item" } else { "items" };
                        format!("{zoom}  ·  {} {unit}", entry.elements)
                    };
                    ui.add(Label::new(RichText::new(details).weak().small()).truncate());
                    if !self.wide {
                        ui.add(Label::new(RichText::new(&time).weak().small()).truncate());
                    }
                });
                Some(None)
            }
            _ => None,
        }
    }

    fn after_row(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        row_rect: Rect,
    ) -> Option<PortalTabOpen> {
        let entry = row.get::<CanvasSummary>()?;
        let id = entry.id;
        let response = ui
            .interact(
                row_rect,
                ui.make_persistent_id(("canvas-row", id)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.hovered() {
            ui.painter()
                .rect_filled(row_rect, 3, ACCENT.gamma_multiply(0.10));
        }
        if let Some(request) =
            PortalTabOpen::from_navigation_response(&response, || CanvasView::Editor.target(id))
        {
            return Some(request);
        }
        let thumbnail = self.thumbnails.get(&id).copied().unwrap_or(Rect::NOTHING);
        if response.hover_pos().is_some_and(|p| thumbnail.contains(p))
            && let Some(editor) = self.editors.get(&id)
        {
            response.on_hover_ui_at_pointer(|ui| {
                let view = editor.doc.viewport;
                let max = vec2(404., 266.).min(ui.ctx().content_rect().size() * 0.65);
                let [w, h] = view.preview([f64::from(max.x), f64::from(max.y)]).size;
                let (frame, _) = ui.allocate_exact_size(vec2(w as f32, h as f32), Sense::hover());
                CanvasPainter::preview(
                    ui.make_persistent_id(("canvas-detail", id)),
                    ui.painter(),
                    frame,
                    view,
                    &editor.doc,
                    self.textures,
                    None,
                );
                ui.weak(format!("Last view at {}", zoom_label(view.zoom)));
            });
        }
        None
    }
}
