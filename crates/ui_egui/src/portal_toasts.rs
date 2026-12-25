use crate::app::MyApp;
use crate::icons::page_icon;
use crate::portal_background_work::format_elapsed_duration;
use crate::portal_log_toast::PortalLogToast;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_window_id::PortalWindowId;
use crate::response_tooltip::ResponseTooltip;
use crate::status_bar_presentation::StatusBarPresentation;
use crate::ui_action_id::UiActionId;
use crate::ui_appearance_preferences::UiAppearancePreferences;
use crate::ui_theme_colors::UiThemeColors;
use cloud_terrastodon_command::app_work::ActiveAppWork;
use cloud_terrastodon_command::app_work::AppWorkId;
use cloud_terrastodon_ui_shell::shell_theme_resource::ShellThemeResource;
use eframe::egui::Align;
use eframe::egui::Align2;
use eframe::egui::Area;
use eframe::egui::Color32;
use eframe::egui::Context;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::Order;
use eframe::egui::Panel;
use eframe::egui::Response;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Shadow;
use eframe::egui::Stroke;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;
use std::collections::HashSet;
use std::time::Duration;
use std::time::Instant;
use teamy_tracing::capture::LogLevel;
use teamy_tracing::gui::escape_display;

const TOAST_MARGIN: f32 = 10.0;
const TOAST_WIDTH: f32 = 360.0;

impl MyApp {
    /// Collect new log notices and snapshot active work once per frame so
    /// per-pane status bars share the same state and hover countdowns.
    pub(crate) fn prepare_activity_frame(&mut self, now: Instant) {
        self.collect_log_toasts(now);
        for toast in &mut self.log_toasts {
            toast.begin_frame();
        }
        self.active_work_snapshot = self.work_tracker.active_work().unwrap_or_default();
    }

    pub(crate) fn show_status_bar(&mut self, ui: &mut Ui, now: Instant) {
        let prefs = self.tabs.navigation;
        let appearance = UiAppearancePreferences::load(ui.ctx());
        let window_id = self.tabs.active_window();
        let tab_id = Some(self.tabs.active_id());
        let show_work = appearance
            .effective_visibility(UiActionId::StatusBarWork, window_id, tab_id, Some(&prefs))
            .is_inline(true);
        let show_logs = appearance
            .effective_visibility(UiActionId::StatusBarLogs, window_id, tab_id, Some(&prefs))
            .is_inline(true);
        let work = if show_work {
            self.active_work_snapshot.as_slice()
        } else {
            &[]
        };
        let (click, menu_open) = show_activity_bar(
            ui,
            &mut self.log_toasts,
            work,
            show_logs,
            self.egui_config.demo_mode,
            now,
            window_id,
            tab_id,
        );
        self.apply_activity_click(ui, click);
        if let Some(open) = menu_open {
            open.apply(self);
        }
    }

    pub(crate) fn show_floating_toasts(&mut self, ui: &mut Ui, now: Instant) {
        let prefs = self.tabs.navigation;
        let work = if prefs.status_bar_work {
            self.active_work_snapshot.as_slice()
        } else {
            &[]
        };
        let click = show_toast_stack(
            ui,
            &mut self.log_toasts,
            work,
            prefs.status_bar_logs,
            self.egui_config.demo_mode,
            now,
        );
        self.apply_activity_click(ui, click);
    }

    pub(crate) fn finish_activity_frame(&mut self, ctx: &Context, now: Instant) {
        let mode = self.tabs.navigation.status_bar;
        let previous = self.log_toasts.len();
        if mode == StatusBarPresentation::Hidden || !self.tabs.navigation.status_bar_logs {
            self.log_toasts.clear();
        } else {
            for toast in &mut self.log_toasts {
                toast.finish_frame(now);
            }
            self.log_toasts.retain(PortalLogToast::is_visible);
        }
        if self.log_toasts.len() != previous {
            ctx.request_repaint();
        }
        if mode != StatusBarPresentation::Hidden {
            // Capture is independent of the window and does not wake egui.
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn apply_activity_click(&mut self, ui: &Ui, click: Option<ToastClick>) {
        if let Some((open, record, work_job)) = click {
            open.open_with(self, move |app, tab| {
                if let Some(record) = record {
                    app.pending_log_jumps.insert(tab, record);
                }
                if let Some((work_id, description)) = work_job {
                    app.select_background_work_logs(work_id, description);
                }
            });
            ui.ctx().request_repaint();
        }
    }

    fn collect_log_toasts(&mut self, now: Instant) {
        let records = self.log_capture.records_since(&mut self.log_toast_cursor);
        if self.egui_config.demo_mode
            || self.tabs.navigation.status_bar == StatusBarPresentation::Hidden
            || !self.tabs.navigation.status_bar_logs
        {
            self.log_toasts.clear();
            return;
        }
        let start = self.log_toast_cursor - records.len();
        let mut messages = HashSet::new();
        let mut recent = Vec::with_capacity(4);
        for (index, record) in records.iter().enumerate().rev() {
            if let Some(toast) = PortalLogToast::from_record(start + index, record, now)
                && messages.insert(record.message.as_ref())
            {
                recent.push(toast);
                if recent.len() == 4 {
                    break;
                }
            }
        }
        self.log_toasts.extend(recent.into_iter().rev());
    }
}

type ToastWorkSelection = (AppWorkId, String);
type WorkToastClick = (PortalTabOpen, ToastWorkSelection);
type ToastClick = (PortalTabOpen, Option<usize>, Option<ToastWorkSelection>);

fn log_link(response: &Response, record: usize) -> Option<PortalTabOpen> {
    PortalTabOpen::from_link_with_drag(
        response,
        || {
            Some(PortalTabOpen::Current(PortalTabTarget::Page(
                PortalPage::Logs,
            )))
        },
        |drag| {
            drag.after_open(move |app, tab| {
                app.pending_log_jumps.insert(tab, record);
            })
        },
    )
}

fn work_link(response: &Response, job: &ActiveAppWork) -> Option<PortalTabOpen> {
    PortalTabOpen::from_link_with_drag(
        response,
        || {
            Some(PortalTabOpen::Current(PortalTabTarget::Page(
                PortalPage::BackgroundWork,
            )))
        },
        |drag| {
            let id = job.work_id;
            let description = job.description.clone();
            drag.after_open(move |app, _| app.select_background_work_logs(id, description.clone()));
        },
    )
}

/// Reserve a docked status bar below the window or split pane so work and
/// notices stay visible without covering page content.
#[allow(
    clippy::too_many_arguments,
    reason = "Explicitly passes status bar slices, scope identifiers, and timestamp without a parameter bag."
)]
fn show_activity_bar(
    ui: &mut Ui,
    logs: &mut [PortalLogToast],
    work: &[ActiveAppWork],
    show_logs: bool,
    demo_mode: bool,
    now: Instant,
    window_id: PortalWindowId,
    tab_id: Option<PortalTabId>,
) -> (Option<ToastClick>, Option<PortalTabOpen>) {
    let mut open = None;
    let bar_height = ui.text_style_height(&TextStyle::Body).max(18.0) + 10.0;
    let fill = ShellThemeResource::active(ui).palette.chrome_bar_color();
    let panel = Panel::bottom(ui.make_persistent_id("portal_status_bar"))
        .resizable(false)
        .exact_size(bar_height)
        .frame(
            Frame::new()
                .fill(fill)
                .inner_margin(Margin::symmetric(8, 3)),
        )
        .show(ui, |ui| {
            ScrollArea::horizontal()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal_centered(|ui| {
                        let mut shown_any = false;
                        if show_logs {
                            for toast in logs.iter_mut().rev() {
                                if shown_any {
                                    ui.separator();
                                }
                                shown_any = true;
                                let color = if toast.level == LogLevel::Error {
                                    ui.visuals().error_fg_color
                                } else {
                                    ui.visuals().text_color()
                                };
                                let response = ui
                                    .push_id(toast.record_index, |ui| {
                                        ui.scope(|ui| {
                                            ui.set_max_width(TOAST_WIDTH);
                                            ui.add(
                                                Label::new(RichText::new(&toast.text).color(color))
                                                    .truncate()
                                                    .sense(Sense::click()),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .tooltip_above(&toast.text)
                                        })
                                        .inner
                                    })
                                    .inner;
                                toast.mark_hovered(response.contains_pointer());
                                if let Some(destination) = log_link(&response, toast.record_index) {
                                    open = Some((destination, Some(toast.record_index), None));
                                    toast.dismiss();
                                }
                            }
                        }
                        for job in work {
                            if shown_any {
                                ui.separator();
                            }
                            shown_any = true;
                            let description = if demo_mode {
                                "Background work".to_owned()
                            } else {
                                escape_display(&job.description)
                            };
                            let elapsed = format_elapsed_duration(
                                now.saturating_duration_since(job.started_at),
                            );
                            let state = if job.cancel_requested {
                                "Cancelling · "
                            } else {
                                ""
                            };
                            ui.spinner();
                            let response = ui
                                .push_id(job.id, |ui| {
                                    ui.link(
                                        RichText::new(format!("{elapsed} · {state}{description}"))
                                            .monospace(),
                                    )
                                })
                                .inner;
                            if let Some(destination) = work_link(&response, job) {
                                open = Some((
                                    destination,
                                    None,
                                    Some((job.work_id, job.description.clone())),
                                ));
                            }
                        }
                    });
                });
        });
    let rect = panel.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        Stroke::new(1.0, UiThemeColors::split_divider_fill(ui.visuals(), false)),
    );
    let strings = UiAppearancePreferences::load(ui.ctx()).strings(window_id, tab_id);
    let actions: Vec<_> = crate::ui_action_surface::UiActionSurface::StatusBar
        .actions()
        .into_iter()
        .map(
            |descriptor| cloud_terrastodon_ui_shell::shell_action_item::ShellActionItem {
                key: descriptor.id.key(),
                label: descriptor.id.label(strings),
                default_visibility: descriptor.default_visibility,
            },
        )
        .collect();
    let mut menu_open = None;
    PortalNavigationPreferences::status_bar_context_menu_with(
        ui,
        &panel.response,
        window_id,
        tab_id,
        &actions,
        |ui| {
            if let Some(link) =
                crate::portal_theme_ui::show_appearance_menu_links(ui, window_id, tab_id, false)
            {
                menu_open = Some(link);
            }
        },
    );
    (open, menu_open)
}

fn show_toast_stack(
    ui: &mut Ui,
    logs: &mut [PortalLogToast],
    work: &[ActiveAppWork],
    show_logs: bool,
    demo_mode: bool,
    now: Instant,
) -> Option<ToastClick> {
    let viewport = ui.ctx().content_rect();
    let width = (viewport.width() - 2.0 * TOAST_MARGIN).min(TOAST_WIDTH);
    if width <= 2.0 * TOAST_MARGIN {
        return None;
    }
    let (work_open, reserved_height) =
        show_background_work_toasts(ui, work, demo_mode, now, width, viewport.height() * 0.5);
    let mut open = work_open.map(|(open, job)| (open, None, Some(job)));
    let mut bottom = TOAST_MARGIN + reserved_height;
    if show_logs {
        for toast in logs.iter_mut() {
            let area = Area::new(Id::new(("portal-log-toast", toast.record_index)))
                .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-TOAST_MARGIN, -bottom))
                .default_width(width)
                .order(Order::Foreground)
                .show(ui, |ui| {
                    ui.set_width(width);
                    let text = if toast.level == LogLevel::Error {
                        RichText::new(&toast.text).color(ui.visuals().error_fg_color)
                    } else {
                        RichText::new(&toast.text)
                    };
                    let response = toast_frame(ui, PortalPage::Logs, text);
                    let hovered = response.contains_pointer();
                    toast.mark_hovered(hovered);
                    if !hovered && toast.is_visible() {
                        ui.ctx().request_repaint_after(Duration::from_millis(33));
                    }
                    let bar = response.rect.shrink2(Vec2::new(5.0, 0.0));
                    let start = bar.left_bottom() - Vec2::new(0.0, 2.0);
                    ui.painter().line_segment(
                        [
                            start,
                            start + Vec2::new(bar.width() * toast.progress(), 0.0),
                        ],
                        Stroke::new(2.0, ui.visuals().weak_text_color()),
                    );
                    log_link(&response, toast.record_index)
                });
            bottom += area.response.rect.height() + TOAST_MARGIN;
            if let Some(destination) = area.inner {
                open = Some((destination, Some(toast.record_index), None));
                toast.dismiss();
            }
        }
    }
    open
}

/// Draw one notice per live job, with the oldest job at the bottom of the stack.
fn show_background_work_toasts(
    ui: &mut Ui,
    work: &[ActiveAppWork],
    demo_mode: bool,
    now: Instant,
    width: f32,
    max_height: f32,
) -> (Option<WorkToastClick>, f32) {
    if work.is_empty() {
        return (None, 0.0);
    }
    let area = Area::new(Id::new("portal-background-work-toasts"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::splat(-TOAST_MARGIN))
        .default_width(width)
        .order(Order::Foreground)
        .show(ui, |ui| {
            ui.set_width(width);
            ui.set_max_height(max_height);
            ui.spacing_mut().item_spacing.y = TOAST_MARGIN;
            ScrollArea::vertical()
                .max_height(max_height)
                .min_scrolled_height(0.0)
                .auto_shrink([false, true])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    let mut open = None;
                    for job in work.iter().rev() {
                        let response = ui
                            .push_id(job.id, |ui| {
                                show_background_work_toast(ui, job, now, demo_mode)
                            })
                            .inner;
                        if let Some(destination) = work_link(&response, job) {
                            open = Some((destination, (job.work_id, job.description.clone())));
                        }
                    }
                    open
                })
                .inner
        });
    (area.inner, area.response.rect.height() + TOAST_MARGIN)
}

fn show_background_work_toast(
    ui: &mut Ui,
    job: &ActiveAppWork,
    now: Instant,
    demo_mode: bool,
) -> Response {
    let elapsed_text = format_elapsed_duration(now.saturating_duration_since(job.started_at));
    let description = if demo_mode {
        "Background work".to_owned()
    } else {
        escape_display(&job.description)
    };
    let display_description = if job.cancel_requested {
        format!("Cancelling · {description}")
    } else {
        description
    };
    let accessible_text = format!("{elapsed_text} · {display_description}");
    let content_width = (ui.available_width() - 2.0 * TOAST_MARGIN).max(0.0);
    let mono_font = TextStyle::Monospace.resolve(ui.style());
    // Reserve enough width for `59m 59s` in monospace so the description stays
    // horizontally anchored as seconds and minutes tick upward.
    let target_prefix_width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap("59m 59s".to_owned(), mono_font, Color32::TRANSPARENT)
            .size()
            .x
    });
    let prefix_width = target_prefix_width.min((content_width - 24.0).max(0.0) * 0.45);
    let row_height = ui.text_style_height(&TextStyle::Body).max(16.0);
    let response = Frame::window(ui.style())
        .inner_margin(TOAST_MARGIN)
        .shadow(Shadow::NONE)
        .stroke(Stroke::NONE)
        .show(ui, |ui| {
            ui.set_width(content_width);
            ui.horizontal(|ui| {
                ui.add(
                    Image::new(page_icon(PortalPage::BackgroundWork))
                        .fit_to_exact_size(Vec2::splat(16.0)),
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(prefix_width, row_height),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(&elapsed_text)
                                    .monospace()
                                    .color(ui.visuals().weak_text_color()),
                            )
                            .truncate(),
                        );
                    },
                );
                ui.add(Label::new(RichText::new(&display_description)).truncate());
            });
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, response.enabled(), &accessible_text)
    });
    response.tooltip_above(accessible_text)
}

fn toast_frame(ui: &mut Ui, page: PortalPage, text: RichText) -> Response {
    let content_width = (ui.available_width() - 2.0 * TOAST_MARGIN).max(0.0);
    let accessible_text = text.text().to_owned();
    let response = Frame::window(ui.style())
        .inner_margin(TOAST_MARGIN)
        .shadow(Shadow::NONE)
        .stroke(Stroke::NONE)
        .show(ui, |ui| {
            ui.set_width(content_width);
            ui.horizontal(|ui| {
                ui.add(Image::new(page_icon(page)).fit_to_exact_size(Vec2::splat(16.0)));
                ui.add(Label::new(text).truncate());
            });
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, response.enabled(), &accessible_text)
    });
    response.tooltip_above(accessible_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use std::sync::Arc;
    use std::time::SystemTime;
    use teamy_tracing::capture::LogRecord;

    fn log_notice(record_index: usize, now: Instant) -> PortalLogToast {
        PortalLogToast::from_record(
            record_index,
            &LogRecord {
                timestamp: SystemTime::UNIX_EPOCH,
                level: LogLevel::Info,
                target: Arc::from("test"),
                message: Arc::from("Log notice"),
                fields: Vec::new(),
                spans: Vec::new(),
                file: None,
                line: None,
            },
            now,
        )
        .unwrap()
    }

    #[tokio::test]
    async fn running_work_toasts_recover_their_width_and_follow_each_job() -> eyre::Result<()> {
        let first = tokio::spawn(async {});
        let second = tokio::spawn(async {});
        let now = Instant::now();
        let work = [
            ActiveAppWork {
                id: first.id(),
                work_id: AppWorkId::new(),
                description: "Inspect resource inventory".to_owned(),
                started_at: now - Duration::from_secs(72),
                cancel_requested: false,
            },
            ActiveAppWork {
                id: second.id(),
                work_id: AppWorkId::new(),
                description: "Load management group hierarchy".to_owned(),
                started_at: now - Duration::from_secs(3),
                cancel_requested: false,
            },
        ];
        first.await?;
        second.await?;

        let context = Context::default();
        let mut logs = vec![log_notice(0, now)];
        for width in [375., 1100.] {
            let mut dock_logs = vec![log_notice(1, now)];
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 550.))),
                    ..Default::default()
                },
                |ui| {
                    let before = ui.available_rect_before_wrap();
                    assert!(
                        show_activity_bar(
                            ui,
                            &mut dock_logs,
                            &work,
                            true,
                            false,
                            now,
                            PortalWindowId::ROOT,
                            None,
                        )
                        .0
                        .is_none()
                    );
                    let after = ui.available_rect_before_wrap();
                    assert!(after.bottom() < before.bottom() - 16.);
                    assert!(after.bottom() > before.bottom() - 70.);
                    assert_eq!(before.width(), after.width());
                },
            );
            frame.textures_delta.clear();
            let texts: Vec<_> = frame
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    Shape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect();
            assert!(
                texts
                    .iter()
                    .any(|text| text == "1m 12s · Inspect resource inventory"),
                "status bar work item should omit padded leading whitespace: {texts:?}"
            );
            assert!(
                !texts.iter().any(|text| text.starts_with("   ")),
                "status bar should not pad elapsed timestamps with spaces: {texts:?}"
            );
        }
        let mut draw = |work: &[ActiveAppWork], demo_mode, width| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 550.0))),
                ..Default::default()
            };
            for toast in &mut logs {
                toast.begin_frame();
            }
            let mut output = context.run_ui(input, |ui| {
                assert!(show_toast_stack(ui, &mut logs, work, true, demo_mode, now).is_none());
            });
            for toast in &mut logs {
                toast.finish_frame(now);
            }
            logs.retain(PortalLogToast::is_visible);
            output.textures_delta.clear();
            output
                .shapes
                .into_iter()
                .filter_map(|shape| match shape.shape {
                    Shape::Text(text) => Some((
                        text.galley.text().to_owned(),
                        text.visual_bounding_rect(),
                        text.galley.elided,
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        draw(&work, false, 168.0);
        assert!(
            draw(&work, false, 168.0)
                .iter()
                .any(|(_, _, elided)| *elided)
        );
        draw(&work, false, 700.0);
        let mut stacked_log = Rect::NOTHING;
        for _ in 0..8 {
            let painted = draw(&work, false, 700.0);
            let (_, first_rect, first_elided) = painted
                .iter()
                .find(|(text, _, _)| text == "Inspect resource inventory")
                .unwrap();
            let (_, second_rect, second_elided) = painted
                .iter()
                .find(|(text, _, _)| text == "Load management group hierarchy")
                .unwrap();
            assert!(!first_elided && !second_elided);
            // humantime elapsed prefixes render in minutes and seconds without
            // shifting the description start column between `3s` and `1m 12s`.
            assert!(painted.iter().any(|(text, _, _)| text == "1m 12s"));
            assert!(painted.iter().any(|(text, _, _)| text == "3s"));
            assert!((first_rect.left() - second_rect.left()).abs() <= 0.5);
            assert!(second_rect.bottom() < first_rect.top());
            let (_, log_label, _) = painted
                .iter()
                .find(|(text, _, _)| text == "Log notice")
                .unwrap();
            assert!(log_label.bottom() < second_rect.top());
            stacked_log = *log_label;
        }

        let demo = draw(&work, true, 700.0);
        assert_eq!(
            demo.iter()
                .filter(|(text, _, _)| text == "Background work")
                .count(),
            2
        );
        assert!(
            !demo
                .iter()
                .any(|(text, _, _)| work.iter().any(|job| text == &job.description))
        );

        let remaining = draw(&work[1..], false, 700.0);
        assert!(
            remaining
                .iter()
                .any(|(text, _, _)| text == &work[1].description)
        );
        assert!(
            !remaining
                .iter()
                .any(|(text, _, _)| text == &work[0].description)
        );

        let finished = draw(&[], false, 700.0);
        assert!(
            !finished
                .iter()
                .any(|(text, _, _)| text == &work[1].description)
        );
        let (_, log_at_bottom, _) = finished
            .iter()
            .find(|(text, _, _)| text == "Log notice")
            .unwrap();
        assert!(log_at_bottom.top() > stacked_log.top());
        Ok(())
    }

    #[tokio::test]
    async fn clicking_log_and_work_toasts_requests_the_expected_tab_navigation() -> eyre::Result<()>
    {
        let task = tokio::spawn(async {});
        let work_id = AppWorkId::new();
        let now = Instant::now();
        let work = [ActiveAppWork {
            id: task.id(),
            work_id,
            description: "Inspect resource inventory".to_owned(),
            started_at: now,
            cancel_requested: false,
        }];
        task.await?;
        let context = Context::default();
        let mut logs = vec![log_notice(42, now)];
        let draw = |logs: &mut Vec<PortalLogToast>, now, modifiers, mut events: Vec<Event>| {
            events.insert(0, Event::ModifiersChanged(modifiers));
            let mut open = None;
            for toast in logs.iter_mut() {
                toast.begin_frame();
            }
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(700.0, 550.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    open = show_toast_stack(ui, logs, &work, true, false, now).or(open.take());
                },
            );
            for toast in logs.iter_mut() {
                toast.finish_frame(now);
            }
            logs.retain(PortalLogToast::is_visible);
            output.textures_delta.clear();
            (open, output.shapes)
        };
        let mut frame_time = now;
        draw(&mut logs, frame_time, Modifiers::NONE, Vec::new());
        let (_, shapes) = draw(&mut logs, frame_time, Modifiers::NONE, Vec::new());

        for (label, modifiers, expected) in [
            (
                "Log notice",
                Modifiers::CTRL,
                (
                    PortalTabOpen::Background(PortalTabTarget::Page(PortalPage::Logs)),
                    Some(42),
                    None,
                ),
            ),
            (
                "Inspect resource inventory",
                Modifiers::NONE,
                (
                    PortalTabOpen::Current(PortalTabTarget::Page(PortalPage::BackgroundWork)),
                    None,
                    Some((work_id, "Inspect resource inventory".to_owned())),
                ),
            ),
        ] {
            let pos = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text().ends_with(label) => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap();
            draw(
                &mut logs,
                frame_time,
                modifiers,
                vec![Event::PointerMoved(pos)],
            );
            if expected.1.is_some() {
                let progress = logs[0].progress();
                frame_time += Duration::from_secs(6);
                draw(&mut logs, frame_time, modifiers, Vec::new());
                assert_eq!(logs[0].progress(), progress);
            }
            for pressed in [true, false] {
                let (open, _) = draw(
                    &mut logs,
                    frame_time,
                    modifiers,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers,
                    }],
                );
                if pressed {
                    assert!(open.is_none());
                } else {
                    assert_eq!(open.as_ref(), Some(&expected));
                }
            }
        }
        assert!(logs.is_empty());
        Ok(())
    }

    #[test]
    fn right_clicking_the_status_bar_customizes_items_and_split_placement() {
        use eframe::egui::UiBuilder;
        use eframe::egui::pos2;
        use eframe::egui::vec2;

        let ctx = Context::default();
        ctx.options_mut(|options| options.warn_on_id_clash = true);
        ctx.global_style_mut(|style| style.animation_time = 0.0);
        let now = Instant::now();
        let mut logs = vec![log_notice(7, now)];
        let mut run = |events| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(720.0, 420.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    // Render two per-pane status bars simultaneously to verify
                    // pane-scoped panel IDs do not clash.
                    for (pane, left) in [(0_u8, 0.0), (1_u8, 360.0)] {
                        let bounds = Rect::from_min_size(pos2(left, 0.0), vec2(360.0, 420.0));
                        let mut child = ui.new_child(
                            UiBuilder::new()
                                .id_salt(("status-bar-pane", pane))
                                .max_rect(bounds),
                        );
                        child.shrink_clip_rect(bounds);
                        let _ = show_activity_bar(
                            &mut child,
                            &mut logs,
                            &[],
                            true,
                            false,
                            now,
                            PortalWindowId::ROOT,
                            None,
                        );
                    }
                },
            );
            output.textures_delta.clear();
            output
        };
        let initial = run(vec![]);
        let initial_texts: Vec<_> = initial
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            !initial_texts
                .iter()
                .any(|text| text.contains("use of Panel ID")),
            "per-pane status bars must not clash on Panel IDs: {initial_texts:?}"
        );

        let mut click = |pos, button| {
            let event = |pressed| Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            };
            run(vec![Event::PointerMoved(pos), event(true)]);
            run(vec![event(false)]);
            run(vec![])
        };

        let mut output = click(pos2(120.0, 405.0), PointerButton::Secondary);
        for label in ["Log notices", "Status bar per split", "Floating toasts"] {
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing status bar menu item {label}"));
            output = click(pos, PointerButton::Primary);
        }

        let prefs = PortalNavigationPreferences::load(&ctx);
        assert!(!prefs.status_bar_logs);
        assert!(prefs.status_bar_work);
        assert!(prefs.status_bar_per_pane);
        assert_eq!(prefs.status_bar, StatusBarPresentation::Floating);
    }
}
