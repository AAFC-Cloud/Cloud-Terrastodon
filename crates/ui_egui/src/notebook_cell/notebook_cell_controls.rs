use super::NotebookCell;
use super::NotebookCellAction;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::ShellVariables;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Align;
use eframe::egui::Align2;
use eframe::egui::Button;
use eframe::egui::CursorIcon;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Layout;
use eframe::egui::PointerButton;
use eframe::egui::Popup;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;
use eframe::egui::pos2;
use eframe::egui::vec2;
use std::time::Duration;
use std::time::Instant;

impl NotebookCell {
    pub(super) const GUTTER: i8 = 58;
    pub(crate) const TOOLBAR_LEFT: f32 = Self::GUTTER as f32;
    pub(crate) const TOOLBAR_WIDTH: f32 = 166.0;

    fn toolbar_preference() -> Id {
        Id::new("notebook-cell-toolbar-left")
    }

    pub(crate) fn toolbar_on_left(ui: &Ui) -> bool {
        ui.data_mut(|data| {
            data.get_persisted::<bool>(Self::toolbar_preference())
                .unwrap_or_default()
        })
    }

    /// Draw the bin with strokes so it is available without a platform emoji font.
    fn delete_button(ui: &mut Ui, enabled: bool) -> bool {
        let response = ui
            .add_enabled(
                enabled,
                Button::new("")
                    .min_size(vec2(29.0, 21.0))
                    .frame_when_inactive(false),
            )
            .tooltip_above("Delete cell");
        response.widget_info(|| {
            WidgetInfo::labeled(WidgetType::Button, response.enabled(), "Delete cell")
        });
        let center = response.rect.center();
        let mut color = ui.style().interact(&response).fg_stroke.color;
        if !response.enabled() {
            color = ui.visuals().weak_text_color();
        } else if response.hovered() {
            color = ui.visuals().error_fg_color;
        }
        let stroke = Stroke::new(1.35, color);
        let painter = ui.painter();
        painter.hline(center.x - 6.0..=center.x + 6.0, center.y - 4.5, stroke);
        painter.hline(center.x - 2.0..=center.x + 2.0, center.y - 6.5, stroke);
        painter.rect_stroke(
            Rect::from_center_size(center + vec2(0.0, 1.5), vec2(10.0, 10.0)),
            1.5,
            stroke,
            StrokeKind::Inside,
        );
        for x in [-1.5, 1.5] {
            painter.vline(center.x + x, center.y - 1.0..=center.y + 4.0, stroke);
        }
        response.clicked()
    }

    /// The play target and the selection surface are disjoint. A click on the
    /// cell number, grip, or margin below the button always selects the cell.
    pub(super) fn show_gutter(
        &self,
        ui: &mut Ui,
        rect: Rect,
        index: usize,
        selected: bool,
        batch_running: bool,
    ) -> Option<NotebookCellAction> {
        let id = ui.make_persistent_id("cell-gutter");
        let left = ui.interact(
            Rect::from_min_max(rect.min, pos2(rect.left() + 24.0, rect.bottom())),
            id,
            Sense::click_and_drag(),
        );
        let lower = ui.interact(
            Rect::from_min_max(
                rect.min + vec2(24.0, 30.0),
                pos2(rect.left() + f32::from(Self::GUTTER), rect.bottom()),
            ),
            id.with("number"),
            Sense::click_and_drag(),
        );
        let gutter = left.union(lower);
        let color = if selected || gutter.hovered() {
            ui.visuals().selection.stroke.color
        } else {
            ui.visuals().weak_text_color()
        };
        let painter = ui.painter();
        painter.text(
            rect.min + vec2(37.0, 39.0),
            Align2::CENTER_CENTER,
            format!("[{}]", index + 1),
            FontId::monospace(11.0),
            color,
        );
        if selected || gutter.hovered() || gutter.dragged() {
            for x in [12.0, 17.0] {
                for y in [10.0, 15.0, 20.0] {
                    painter.circle_filled(rect.min + vec2(x, y), 1.25, color);
                }
            }
        }
        let action = if gutter.clicked() {
            gutter.request_focus();
            Some(NotebookCellAction::Select(ui.input(|i| i.modifiers), id))
        } else if !batch_running && gutter.drag_started_by(PointerButton::Primary) {
            gutter.request_focus();
            Some(NotebookCellAction::BeginDrag(id))
        } else {
            None
        };
        if !batch_running {
            gutter
                .on_hover_cursor(CursorIcon::Grab)
                .tooltip_above("Drag to move · Ctrl-click to toggle · Shift-click for a range");
        }
        action
    }

    pub(super) fn show_play(&mut self, ui: &mut Ui, rect: Rect, editor: Id, run: &mut bool) {
        let target = Rect::from_min_size(rect.min + vec2(25.0, 3.0), vec2(27.0, 25.0));
        let mut controls = ui.new_child(UiBuilder::new().id_salt("cell-play").max_rect(target));
        let (icon, hint) = if self.detached {
            ("↩", "Reattach to background run")
        } else if self.is_running() {
            ("■", "Cancel execution")
        } else if self.markdown && !self.editing {
            ("✎", "Edit Markdown")
        } else if self.markdown {
            ("▶", "Preview Markdown · Shift+Enter advances")
        } else if self.can_retry_approval() {
            (
                "▶",
                "Retry cell · Cancel pending approval and run again · Ctrl+Enter",
            )
        } else if self.needs_review() {
            (
                "▶",
                "Run (Review) · Review pasted or imported code before execution",
            )
        } else {
            (
                "▶",
                "Run cell · Ctrl+Enter to run · Shift+Enter to run and advance",
            )
        };
        let button = Button::new(RichText::new(icon).size(16.0))
            .min_size(target.size())
            .frame_when_inactive(false);
        let play = controls
            .add_enabled(
                self.is_running()
                    || self.markdown
                    || self.can_retry_approval()
                    || (!self.needs_response() && !self.source.trim().is_empty()),
                button,
            )
            .tooltip_above(hint);
        if play.clicked() {
            if self.detached {
                self.detached = false;
            } else if self.is_automatic() {
                self.stop_automatic_run("shell cell cancelled");
            } else if self.is_running() {
                self.cancel_execution("shell cell cancelled");
                ui.ctx().request_repaint();
            } else if self.markdown && !self.editing {
                self.editing = true;
                ui.memory_mut(|memory| memory.request_focus(editor));
            } else {
                *run = true;
            }
        }
    }

    /// Draw into the space above the source, without changing the height on hover.
    #[expect(
        clippy::too_many_arguments,
        reason = "Cell toolbar buttons use explicit run-all, active-cell, and variable state"
    )]
    pub(super) fn show_toolbar(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        variables: &mut ShellVariables,
        index: usize,
        batch_running: bool,
        cell_active_in_run: bool,
        run: &mut bool,
    ) -> Option<NotebookCellAction> {
        let popup = ui.make_persistent_id("cell-actions");
        let on_left = Self::toolbar_on_left(ui);
        let right_aligned = (rect.width() - Self::TOOLBAR_WIDTH - 5.0).max(0.0);
        let offset = if on_left {
            Self::TOOLBAR_LEFT.min(right_aligned)
        } else {
            right_aligned
        };
        let position = rect.left_top() + vec2(offset, -28.0);
        let bar = Rect::from_min_size(position, vec2(Self::TOOLBAR_WIDTH, 27.0));
        let focused = ui.memory(|memory| {
            memory.has_focus(ui.make_persistent_id("shell-cell-editor"))
                || memory.has_focus(ui.make_persistent_id("cell-gutter"))
        });
        if !focused
            && !ui.rect_contains_pointer(rect)
            && !ui.rect_contains_pointer(bar.expand(1.0))
            && !Popup::is_id_open(ui.ctx(), popup)
        {
            return None;
        }
        let mut toolbar = ui.new_child(
            UiBuilder::new()
                .id_salt("cell-toolbar")
                .max_rect(bar)
                .layout(Layout::left_to_right(Align::Center)),
        );
        toolbar.spacing_mut().item_spacing.x = 2.0;
        let mut action = None;
        Frame::popup(ui.style()).inner_margin(2).show(&mut toolbar, |ui| {
            let icon = |text: &str| Button::new(text).min_size(vec2(29.0, 21.0)).frame_when_inactive(false);
            if ui.add_enabled(!batch_running && index > 0, icon("▶↑"))
                .tooltip_above("Run all code cells above this cell").clicked() {
                action = Some(NotebookCellAction::RunAbove);
            }
            let playable = !self.is_running()
                && (self.can_retry_approval()
                    || (!self.needs_response() && !self.source.trim().is_empty()));
            if ui
                .add_enabled(playable, icon("▶"))
                .tooltip_above(if self.can_retry_approval() {
                    "Retry cell · Cancel pending approval and run again · Ctrl+Enter"
                } else {
                    "Run this cell · Ctrl+Enter"
                })
                .clicked()
            {
                *run = true;
            }
            if ui.add_enabled(!batch_running, icon("▶↓"))
                .tooltip_above("Run this cell and all code cells below").clicked() {
                action = Some(NotebookCellAction::RunFromHere);
            }
            let more = ui.add(icon("…")).tooltip_above("More cell actions");
            Popup::menu(&more).id(popup).show(|ui| {
                let direction = if on_left { "right" } else { "left" };
                if ui.button(format!("Move cell toolbar to the {direction}")).clicked() {
                    ui.data_mut(|data| data.insert_persisted(Self::toolbar_preference(), !on_left));
                    ui.close();
                }
                ui.separator();
                if self.markdown {
                    if ui.button(if self.editing { "Preview Markdown" } else { "Edit Markdown" }).clicked() {
                        self.editing = !self.editing;
                        ui.close();
                    }
                } else {
                    let (count, mut enabled, mixed) = self.save_selection.unwrap_or((1, self.save_results, false));
                    let label = if count > 1 {
                        format!("Save execution results ({count} selected)")
                    } else {
                        "Save execution results".to_string()
                    };
                    if ui.add(ShellCheckbox::new(&mut enabled, label).indeterminate(mixed))
                        .on_hover_text("Store results and assigned variables locally. They may contain sensitive data.")
                        .changed() {
                        action = Some(NotebookCellAction::SaveResults(enabled));
                        ui.close();
                    }
                    if count == 1 {
                        for (name, writer) in &variables.writers {
                            if *writer == self.cell_uuid {
                                ui.weak(format!("Includes {name}"));
                            }
                        }
                    }
                    if ui
                        .add_enabled(self.has_saved_result, Button::new("Clear saved result"))
                        .clicked()
                    {
                        action = Some(NotebookCellAction::ClearSaved);
                        ui.close();
                    }
                    if ui.add(ShellCheckbox::new(&mut self.auto_evaluate, "Auto-evaluate"))
                        .tooltip_above("Evaluate read-only edits after a short pause. Review pasted or imported code first.")
                        .changed() {
                        if !self.auto_evaluate {
                            self.stop_automatic_run("notebook auto-evaluation disabled");
                        }
                        self.schedule_automatic_run(ui.ctx(), Instant::now());
                    }
                    if ui.add(ShellCheckbox::new(&mut self.trace_enabled, "Trace pipeline"))
                        .tooltip_above("Inspect intermediate results locally on the next run")
                        .changed() && !self.trace_enabled {
                        self.trace = None;
                    }
                    if self.pending.is_none() && let Some(output) = &self.output
                        && output.value.peek_facet().is_some() && ui.button("Store result as variable").clicked() {
                        ui.ctx().copy_text(variables.store(output.value.clone_value()));
                        ui.close();
                    }
                    if self.background_admitted && !self.needs_response() {
                        if ui.button("Run again").tooltip_above("Existing readers keep the previous stream.").clicked() {
                            self.clear_runtime();
                            *run = true;
                            ui.close();
                        }
                        if !self.detached && ui.button("Detach from cell").clicked() {
                            self.detach();
                            ui.close();
                        }
                    }
                    if let Some(value) = self.live_output.as_ref()
                        && value.can_force_terminate()
                        && ui.button("Force terminate").tooltip_above("Kill only this run’s dedicated provider process. Unfinished work may be lost.").clicked() {
                        if value.force_terminate() {
                            self.cancel_execution("provider forcibly terminated");
                        }
                        ui.close();
                    }
                    ui.separator();
                    self.show_trust(ui);
                    if let Some(next) = self.show_disclosure(ui) {
                        action = Some(NotebookCellAction::DisclosureChanged(next));
                        ui.close();
                    }
                }
            });
            if Self::delete_button(
                ui,
                !cell_active_in_run && !self.is_running() && !self.needs_response(),
            ) {
                action = Some(NotebookCellAction::Remove);
            }
        });
        action
    }

    pub(super) fn show_status(&self, ui: &mut Ui) {
        if self.name.is_none()
            && !self.auto_needs_review
            && !self.is_running()
            && !self.needs_review()
            && !self.disclosure.allows_agent_read()
            && !self.trace_enabled
        {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(name) = &self.name {
                ui.monospace(RichText::new(name.as_str()).small());
            }
            if self.needs_review() {
                ui.weak(self.trust.label())
                    .tooltip_above(self.trust.tooltip());
            }
            if self.disclosure.allows_agent_read() {
                ui.small(self.disclosure.label());
            }
            if self.trace_enabled && self.trace.is_none() {
                ui.weak("Trace enabled");
            }
            if self.auto_needs_review {
                ui.weak("Select Run to review permissions");
            } else if self.pause.is_some() {
                ui.weak("Paused");
            } else if self.picker.is_some() || self.solicitation.is_some() {
                ui.weak("Waiting for input");
            } else if self.needs_response() {
                ui.weak("Waiting for approval");
            } else if self.detached {
                ui.weak("Running in background");
            } else if self.is_running() {
                ui.spinner();
                if self.is_cancelling() {
                    ui.weak("Cancelling");
                } else if self.is_automatic() {
                    ui.weak("Auto-evaluating");
                }
                if let Some(started_at) = self.active_started_at() {
                    ui.monospace(crate::portal_background_work::format_elapsed_duration(
                        started_at.elapsed(),
                    ))
                    .tooltip_above(
                        "Total time since the cell started, including setup and final processing",
                    );
                }
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            }
        });
    }
}
