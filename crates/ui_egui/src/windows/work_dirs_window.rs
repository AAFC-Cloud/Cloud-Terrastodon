use crate::app::MyApp;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_config::WorkDirsConfig;
use eframe::egui::Context;
use eframe::egui::DragAndDrop;
use eframe::egui::Frame;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Window;

pub fn draw_work_dirs_window(app: &mut MyApp, ctx: &Context) {
    // Keep the existing floating-window behavior for backwards compatibility
    let mut dnd_response = None;

    Window::new("TF Work Dirs").show(ctx, |ui| {
        work_dirs_ui(app, ui, &mut dnd_response);
    });

    // handle drag and drop logic
    if let Some(DNDResponse {
        source_index,
        mut destination_index,
    }) = dnd_response
    {
        destination_index -= (source_index < destination_index) as usize;
        let Some(item) = app.work_dirs_config.work_dirs.remove_index(source_index) else {
            tracing::warn!(source_index, "Dragged work directory no longer exists");
            return;
        };
        destination_index = destination_index.min(app.work_dirs_config.work_dirs.len());
        app.work_dirs_config
            .work_dirs
            .shift_insert(destination_index, item);
    }
}

/// The directory name is both a page link and a handle for reordering the
/// current list. Only consume a drop when it belongs to this list.
pub fn work_dirs_ui(app: &mut MyApp, ui: &mut Ui, dnd_response: &mut Option<DNDResponse>) {
    if let Some(open) = directory_list(ui, &mut app.work_dirs_config, dnd_response) {
        open.apply(app);
    }
}

fn directory_list(
    ui: &mut Ui,
    config: &mut WorkDirsConfig,
    dnd_response: &mut Option<DNDResponse>,
) -> Option<PortalTabOpen> {
    let list = ui.make_persistent_id("work-dirs");
    let source = DragAndDrop::payload::<PortalNavigationDrag>(ui.ctx())
        .filter(|drag| drag.reorder_list == Some(list))
        .and_then(|drag| {
            let PortalTabTarget::LocalPath(path) = drag.open()?.target() else {
                return None;
            };
            config.work_dirs.get_index_of(path)
        });
    let mut insert_at = None;
    let mut open = None;
    let mut remove = None;
    let response = Frame::NONE
        .inner_margin(4.)
        .show(ui, |ui| {
            // Egui retains this list's bounds from the previous frame.
            let bounds = ui.response().rect.expand(4.);
            if config.work_dirs.is_empty() {
                ui.label("There's nothing here!");
            }
            for (index, path) in config.work_dirs.iter().enumerate() {
                let row = ui
                    .horizontal(|ui| {
                        let link = ui.link(path.display().to_string());
                        if let Some(action) = PortalTabOpen::from_navigation_item(
                            &link,
                            || PortalTabTarget::LocalPath(path.clone()),
                            |drag| {
                                drag.reorder_list = Some(list);
                                drag.origin = bounds;
                            },
                        ) {
                            open = Some(action);
                        }
                        if ui.button("-").clicked() {
                            remove = Some(index);
                        }
                    })
                    .response;
                if source.is_some()
                    && row.contains_pointer()
                    && let Some(pointer) = ui.input(|input| input.pointer.interact_pos())
                {
                    let below = pointer.y >= row.rect.center().y;
                    insert_at = Some(index + usize::from(below));
                    ui.painter().hline(
                        row.rect.x_range(),
                        if below {
                            row.rect.bottom()
                        } else {
                            row.rect.top()
                        },
                        Stroke::new(2.0, ui.visuals().selection.stroke.color),
                    );
                }
            }
        })
        .response;
    if let Some(index) = remove {
        config.work_dirs.remove_index(index);
    } else if let Some(source_index) = source
        && response
            .dnd_release_payload::<PortalNavigationDrag>()
            .is_some()
    {
        *dnd_response = Some(DNDResponse {
            source_index,
            destination_index: insert_at.unwrap_or(config.work_dirs.len()),
        });
    }
    open
}

/// Drag-and-drop response data
pub struct DNDResponse {
    pub source_index: usize,
    pub destination_index: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    #[test]
    fn directory_drag_reorders_inside_the_list_and_opens_a_pane_outside() {
        let ctx = Context::default();
        let mut dirs = WorkDirsConfig::default();
        dirs.work_dirs.insert("First".into());
        dirs.work_dirs.insert("Second".into());
        let mut draw = |events| {
            let mut reorder = None;
            let mut frame = ctx.run_ui(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(520., 340.))),
                    ..Default::default()
                },
                |ui| {
                    assert!(directory_list(ui, &mut dirs, &mut reorder).is_none());
                },
            );
            frame.textures_delta.clear();
            (frame, reorder)
        };
        let (frame, _) = draw(Vec::new());
        let label = |name| {
            frame
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(text) if text.galley.text() == name => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let first = label("First");
        let second = label("Second") + 3. * Vec2::Y;
        let pane = Pos2::new(470., 210.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for to in [second, pane] {
            draw(vec![Event::PointerMoved(first), button(first, true)]);
            draw(vec![Event::PointerMoved(to)]);
            let drag = DragAndDrop::payload::<PortalNavigationDrag>(&ctx).unwrap();
            assert_eq!(
                drag.open().unwrap().target(),
                &PortalTabTarget::LocalPath("First".into())
            );
            assert_eq!(drag.origin.contains(to), to == second);
            let (_, reordered) = draw(vec![button(to, false)]);
            assert_eq!(
                reordered.map(|r| (r.source_index, r.destination_index)),
                (to == second).then_some((0, 2))
            );
        }
    }
}
