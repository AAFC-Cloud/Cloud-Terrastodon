use super::portal_shell_cell_preview::show_cell_preview;
use eframe::egui::Color32;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

/// Show a failure with the source that produced it.
pub(super) fn show_cell_error(ui: &mut Ui, resize_id: Id, source: &str, error: &DiagnosticReport) {
    if ui.button("Copy cell and error").clicked() {
        ui.ctx().copy_text(format!("{source}\n\n{error}"));
    }

    let auto_shrink = ui.data(|data| data.get_temp::<f32>(resize_id).is_none());
    show_cell_preview(
        ui,
        resize_id,
        "error-grip",
        280.0,
        "Drag to resize error preview",
        |ui, height| {
            // The diagnostic palette is designed for a dark background.
            Frame::new()
                .fill(Color32::from_gray(30))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(height)
                        .min_scrolled_height(height)
                        .auto_shrink([true, auto_shrink])
                        .show(ui, |ui| {
                            ui.add(
                                Label::new(
                                    RichText::new(source).monospace().color(Color32::LIGHT_GRAY),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                            ui.separator();
                            ui.add(
                                Label::new(DiagnosticReportView::new(error).layout_job())
                                    .selectable(true)
                                    .wrap(),
                            );
                        });
                });
        },
    );
}

#[cfg(test)]
mod tests {
    use super::super::portal_shell_cell_output::PortalShellCellOutput;
    use super::*;
    use cloud_terrastodon_app::CliOutput;
    use eframe::egui::Context;
    use eframe::egui::CursorIcon;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::OutputCommand;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::vec2;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn copy_includes_verbatim_source_and_plain_diagnostic() {
        let context = Context::default();
        let source = "var show temp1\n\t| % groups[0]\n";
        let error = DiagnosticReport::new(eyre::eyre!("\x1b[91mField unavailable\x1b[0m"));
        let draw = |events| {
            let mut output = context.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| show_cell_error(ui, Id::new("result-height"), source, &error),
            );
            output.textures_delta.clear();
            output
        };
        let frame = draw(Vec::new());
        let button = frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == "Copy cell and error" => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        let click = |pressed| {
            draw(vec![
                Event::PointerMoved(button),
                Event::PointerButton {
                    pos: button,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ])
        };

        click(true);
        let copied = click(false)
            .platform_output
            .commands
            .into_iter()
            .find_map(|command| match command {
                OutputCommand::CopyText(text) => Some(text),
                _ => None,
            })
            .unwrap();
        let diagnostic = copied.strip_prefix(&format!("{source}\n\n")).unwrap();
        assert_eq!(diagnostic, error.to_string());
        assert!(diagnostic.contains("Field unavailable"));
        assert!(!diagnostic.contains('\x1b'));
    }

    #[test]
    fn dragging_the_error_grip_resizes_the_cell_preview() -> eyre::Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let context = Context::default();
            let resize_id = Id::new("result-height");
            let error = DiagnosticReport::new(eyre::eyre!("{}", "Diagnostic line\n".repeat(80)));
            let result = PortalShellCellOutput::new(CliOutput::facet("Recovered"), &scope)?;
            let draw = |events, failed| {
                let mut top = 0.0;
                let mut frame = context.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(960.0, 640.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                top = ui.next_widget_position().y;
                                if failed {
                                    show_cell_error(ui, resize_id, "echo hello", &error);
                                } else {
                                    result.show(ui, resize_id, false, &scope, |_, _| {});
                                }
                            });
                    },
                );
                frame.textures_delta.clear();
                let grip_id = resize_id.with(if failed { "error-grip" } else { "grip" });
                let grip = context.read_response(grip_id).unwrap().rect.center();
                (grip, grip.y - top, frame.platform_output.cursor_icon)
            };
            let (grip, initial_height, _) = draw(vec![], true);
            assert_eq!(
                draw(vec![Event::PointerMoved(grip)], true).2,
                CursorIcon::ResizeVertical
            );
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            draw(vec![button(grip, true)], true);
            let end = grip + vec2(0.0, 60.0);
            draw(vec![Event::PointerMoved(end)], true);
            assert_eq!(
                context.data(|data| data.get_temp::<f32>(resize_id)),
                Some(340.0)
            );
            draw(vec![button(end, false)], true);
            let (_, resized_height, _) = draw(vec![], true);
            assert!(resized_height >= initial_height + 55.0);

            let (_, result_height, _) = draw(vec![], false);
            assert!(result_height >= 340.0);
            Ok(())
        })
    }
}
