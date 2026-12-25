use crate::agent_chat::rule_highlight;
use eframe::egui::Frame;
use eframe::egui::Label;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::Ui;

/// Render one pending operation inside a distinct bordered card:
/// a prominent syntax-highlighted command header at the top, followed by
/// its approval controls indented underneath to make multi-operation hierarchy obvious.
pub(crate) fn show_operation_review_card<R>(
    ui: &mut Ui,
    command: &str,
    badge: Option<&str>,
    add_body: impl FnOnce(&mut Ui) -> R,
) -> R {
    Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            Frame::new()
                .fill(ui.visuals().extreme_bg_color)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .corner_radius(4)
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        if let Some(badge) = badge {
                            ui.label(RichText::new(badge).small().strong());
                            ui.weak("·");
                        }
                        ui.vertical(|ui| {
                            ui.add(
                                Label::new(rule_highlight(ui, command))
                                    .wrap()
                                    .selectable(true),
                            );
                        });
                    });
                });
            ui.add_space(4.0);
            ui.indent("operation-review-body", add_body).inner
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::show_operation_review_card;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    #[test]
    fn multiple_operation_cards_align_headers_and_indent_bodies() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 400.0))),
                ..Default::default()
            },
            |ui| {
                show_operation_review_card(ui, "transcriber listen", Some("1 of 2"), |ui| {
                    ui.label("First decision controls");
                });
                ui.add_space(6.0);
                show_operation_review_card(ui, "variable set -- heard", Some("2 of 2"), |ui| {
                    ui.label("Second decision controls");
                });
            },
        );
        output.textures_delta.clear();

        let text_rect = |needle: &str| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text().contains(needle) => {
                        Some(text.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("expected rendered text containing {needle:?}"))
        };

        let first_badge = text_rect("1 of 2");
        let first_cmd = text_rect("transcriber listen");
        let first_body = text_rect("First decision controls");
        let second_cmd = text_rect("variable set -- heard");
        let second_body = text_rect("Second decision controls");

        assert!(
            (first_cmd.left() - second_cmd.left()).abs() < 2.0,
            "sibling commands should share indentation: {first_cmd:?} vs {second_cmd:?}"
        );
        assert!(
            first_body.left() > first_badge.left() + 8.0,
            "body should be indented beneath card header: {first_body:?} vs {first_badge:?}"
        );
        assert!(
            second_cmd.top() > first_body.bottom() + 8.0,
            "boxed cards should separate sibling operations vertically: {first_body:?} vs {second_cmd:?}"
        );
        assert!(
            (first_body.left() - second_body.left()).abs() < 2.0,
            "sibling card bodies should share indentation: {first_body:?} vs {second_body:?}"
        );
    }

    #[test]
    fn wrapped_long_command_stays_inside_indented_header_box() {
        let ctx = Context::default();
        let command = r#"open --mode write "C:\Users\example\workspace\recordings\cttranscript-2026-12-25-session-notes.txt""#;
        let mut card_rect = Rect::NOTHING;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 300.0))),
                ..Default::default()
            },
            |ui| {
                ui.indent("notebook-cell-review", |ui| {
                    card_rect = ui
                        .scope(|ui| {
                            show_operation_review_card(ui, command, Some("1 of 2"), |ui| {
                                ui.label("Approval controls");
                            });
                        })
                        .response
                        .rect;
                });
            },
        );
        output.textures_delta.clear();

        let badge = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text().contains("1 of 2") => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
            .expect("expected badge text");

        let command_text = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text().contains("cttranscript-2026-12-25") => {
                    Some(text)
                }
                _ => None,
            })
            .expect("expected rendered command text");

        assert!(
            command_text.galley.rows.len() >= 2,
            "expected long command to wrap onto multiple lines"
        );
        let cmd_rect = command_text.visual_bounding_rect();
        assert!(
            cmd_rect.left() >= card_rect.left() + 12.0,
            "wrapped command must never clip left past the card border: cmd={cmd_rect:?}, card={card_rect:?}"
        );
        assert!(
            cmd_rect.left() > badge.right(),
            "wrapped command lines should remain aligned in the column right of the badge: cmd={cmd_rect:?}, badge={badge:?}"
        );
        for (idx, row) in command_text.galley.rows.iter().enumerate() {
            let row_left = command_text.pos.x + row.rect().left();
            assert!(
                row_left >= card_rect.left() + 12.0,
                "wrapped row {idx} clipped left past card border: row_left={row_left}, card={card_rect:?}"
            );
        }
    }
}
