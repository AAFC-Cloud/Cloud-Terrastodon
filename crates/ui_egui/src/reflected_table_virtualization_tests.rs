use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::Id;
use eframe::egui::ImageSource;
use eframe::egui::Modifiers;
use eframe::egui::MouseWheelUnit;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::TouchPhase;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use facet::Facet;
use std::cell::Cell;
use std::collections::HashMap;
use std::collections::HashSet;

const DRAWN_ROWS: &str = "virtualization-test-drawn-rows";

#[derive(Facet)]
struct InventoryRow {
    index: usize,
}

fn record_draw(ui: &Ui, value: ReflectedValue<'_>) -> Option<ImageSource<'static>> {
    let index = *value.column("index").unwrap().get::<usize>().unwrap();
    ui.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<usize>>(Id::new(DRAWN_ROWS))
            .push(index);
    });
    None
}

#[test]
fn cached_inventory_draws_only_viewport_rows_as_it_scrolls() {
    let context = Context::default();
    let columns = [ReflectedTableColumn::new("Name", "index").with_icon(record_draw)];
    let table = ReflectedTable::new("virtual-inventory", &columns);
    let rows: Vec<_> = (0..10_000).map(|index| InventoryRow { index }).collect();
    let mut order = None;
    let mut checked_rows = HashMap::new();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 240.0));
    let mut frame = |events| {
        let prepared = Cell::new(0);
        let mut output = context.run_ui(
            RawInput {
                events,
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.data_mut(|data| data.insert_temp(Id::new(DRAWN_ROWS), Vec::<usize>::new()));
                table.show_cached(
                    ui,
                    &rows,
                    &mut checked_rows,
                    &mut order,
                    |row| {
                        prepared.set(prepared.get() + 1);
                        Id::new(row.index)
                    },
                    None,
                );
            },
        );
        output.textures_delta.clear();
        let drawn = context.data(|data| data.get_temp::<Vec<usize>>(Id::new(DRAWN_ROWS)).unwrap());
        (drawn, prepared.get())
    };

    let (initial, _) = frame(vec![]);
    assert_eq!(initial.first(), Some(&0));
    assert!(initial.len() <= 16, "drawn on initial frame: {initial:?}");

    frame(vec![
        Event::PointerMoved(Pos2::new(80.0, 120.0)),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::ZERO,
            phase: TouchPhase::Start,
            modifiers: Modifiers::NONE,
        },
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -3_000.0),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
        },
    ]);
    let (scrolled, prepared) = frame(vec![]);
    assert!(scrolled.first().is_some_and(|index| *index > 80));
    assert!(scrolled.len() <= 16, "drawn after scrolling: {scrolled:?}");
    assert_eq!(prepared, 0);
}

#[test]
fn expanded_inline_table_keeps_its_height_above_the_notebook_viewport() {
    struct Details<'a>(&'a mut bool);

    impl<'row> ReflectedTableRowDetails<'row> for Details<'_> {
        fn height(&self, _row: ReflectedValue<'row>) -> f32 {
            120.0
        }

        fn show(
            &mut self,
            ui: &mut Ui,
            _row: ReflectedValue<'row>,
            _height: f32,
        ) -> Option<PortalTabOpen> {
            *self.0 = true;
            ui.label("Expanded details");
            None
        }
    }

    let context = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 240.0));
    let rows = [InventoryRow { index: 0 }, InventoryRow { index: 1 }];
    let columns = [ReflectedTableColumn::new("Name", "index")];
    let table_id = "inline-notebook-result";
    let frame = |offset| {
        let mut measured = (0.0, 0.0, 0.0, false);
        let mut details_drawn = false;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let notebook = ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .vertical_scroll_offset(offset)
                    .show(ui, |ui| {
                        // The first row is already expanded before the notebook is scrolled.
                        let expansion_id = ui.id().with(Id::new(table_id)).with("expanded-rows");
                        ui.data_mut(|data| {
                            data.insert_temp(expansion_id, HashSet::from([Id::new(0usize)]));
                        });
                        ReflectedTable::new(table_id, &columns)
                            .without_selection()
                            .show_inline_rows(
                                ui,
                                240.0,
                                rows.len(),
                                |index| rows.get(index).map(ReflectedValue::from),
                                Some(&mut Details(&mut details_drawn)),
                            );
                        ui.add_space(480.0);
                        let end = ui.label("Final notebook heading");
                        ui.clip_rect().contains(end.rect.center())
                    });
                measured = (
                    notebook.content_size.y,
                    notebook.inner_rect.height(),
                    notebook.state.offset.y,
                    notebook.inner,
                );
            },
        );
        output.textures_delta.clear();
        (measured, details_drawn)
    };

    let ((content_height, viewport_height, _, bottom_visible), details_drawn) = frame(0.0);
    assert!(details_drawn);
    assert!(!bottom_visible);
    let end_offset = content_height - viewport_height;
    let ((scrolled_height, _, scrolled_offset, bottom_visible), details_drawn) = frame(end_offset);
    assert!(!details_drawn);
    assert!(
        (scrolled_height - content_height).abs() < 1.0,
        "content shrank or grew from {content_height} to {scrolled_height}"
    );
    assert!((scrolled_offset - end_offset).abs() < 1.0);
    assert!(bottom_visible);
}
