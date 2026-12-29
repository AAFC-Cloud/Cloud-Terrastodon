use crate::portal_route::PortalRoute;
use crate::response_tooltip::ResponseTooltip;
use crate::shell_icon::ShellIcon;
use crate::shell_tab_open::ShellTabOpen;
use crate::shell_theme_resource::ShellThemeResource;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Layout;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;

/// Resource identity banner rendered below breadcrumbs and above Resource nav + View,
/// matching Cloud Terrastodon's Azure-style resource header.
#[derive(Clone)]
pub struct ShellResourceHeader<R> {
    pub icon: ShellIcon,
    pub title: String,
    pub subtitle: String,
    pub parent_label: Option<String>,
    pub parent_route: Option<R>,
    pub metadata: Vec<String>,
    pub type_link: Option<(String, R)>,
}

impl<R> ShellResourceHeader<R> {
    #[must_use]
    pub fn new(icon: ShellIcon, title: impl Into<String>, subtitle: impl Into<String>) -> Self {
        Self {
            icon,
            title: title.into(),
            subtitle: subtitle.into(),
            parent_label: None,
            parent_route: None,
            metadata: Vec::new(),
            type_link: None,
        }
    }

    #[must_use]
    pub fn with_parent(mut self, label: impl Into<String>, route: R) -> Self {
        self.parent_label = Some(label.into());
        self.parent_route = Some(route);
        self
    }

    #[must_use]
    pub fn with_metadata(mut self, items: impl IntoIterator<Item = String>) -> Self {
        self.metadata.extend(items);
        self
    }

    /// Render the banner with optional right-aligned actions and a subtle divider hairline.
    pub fn show(&self, ui: &mut Ui, actions: impl FnOnce(&mut Ui)) -> Option<ShellTabOpen<R>>
    where
        R: PortalRoute + Send + Sync,
    {
        let mut open = None;
        let active_palette = ShellThemeResource::active(ui).palette;
        let response = Frame::NONE
            .inner_margin(Margin {
                left: 12,
                right: 12,
                top: 6,
                bottom: 10,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let icon_tint = ui.visuals().hyperlink_color;
                    let icon_size = Vec2::splat(38.0);
                    let icon_response = {
                        let (rect, response) = ui.allocate_exact_size(
                            icon_size,
                            if self.parent_route.is_some() {
                                Sense::click_and_drag()
                            } else {
                                Sense::hover()
                            },
                        );
                        if self.parent_route.is_some() && response.hovered() {
                            ui.painter().rect_filled(
                                rect.expand(2.0),
                                6.0,
                                active_palette.hover_color(),
                            );
                        }
                        self.icon.paint_at(ui, rect.shrink(2.0), icon_tint);
                        let response = if let Some(parent_label) = &self.parent_label {
                            response
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .tooltip_above(parent_label.as_str())
                        } else {
                            response
                        };
                        if let Some(parent_label) = &self.parent_label {
                            response.widget_info(|| {
                                WidgetInfo::labeled(
                                    WidgetType::Button,
                                    ui.is_enabled(),
                                    parent_label.as_str(),
                                )
                            });
                        }
                        response
                    };

                    if let Some(parent_route) = &self.parent_route {
                        let title = self
                            .parent_label
                            .as_deref()
                            .unwrap_or(&self.subtitle)
                            .to_owned();
                        if open.is_none() {
                            open = ShellTabOpen::from_navigation_item(
                                &icon_response,
                                || parent_route.clone(),
                                |drag| {
                                    drag.title = title;
                                    drag.icon = self.icon.clone();
                                },
                            );
                        }
                    }

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&self.title).heading().strong().size(22.0));
                            ui.with_layout(Layout::right_to_left(Align::Center), actions);
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if let Some(parent_route) = &self.parent_route {
                                let tooltip =
                                    self.parent_label.as_deref().unwrap_or(&self.subtitle);
                                let subtitle_button = ui
                                    .add(
                                        Button::new(
                                            RichText::new(&self.subtitle).size(12.0).weak(),
                                        )
                                        .small()
                                        .frame(false)
                                        .sense(Sense::click_and_drag()),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .tooltip_above(tooltip);
                                if open.is_none() {
                                    open = ShellTabOpen::from_navigation_item(
                                        &subtitle_button,
                                        || parent_route.clone(),
                                        |drag| {
                                            drag.title = tooltip.to_owned();
                                            drag.icon = self.icon.clone();
                                        },
                                    );
                                }
                            } else {
                                ui.label(RichText::new(&self.subtitle).size(12.0).weak());
                            }
                            if let Some((label, target)) = &self.type_link {
                                ui.weak("·");
                                let link = ui
                                    .add(
                                        Button::new(RichText::new(label).size(12.0))
                                            .small()
                                            .frame(false)
                                            .sense(Sense::click_and_drag()),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .tooltip_above("Inspect type in Registry");
                                if open.is_none() {
                                    open = ShellTabOpen::from_navigation_item(
                                        &link,
                                        || target.clone(),
                                        |drag| drag.title = label.clone(),
                                    );
                                }
                            }
                            for item in &self.metadata {
                                ui.label(RichText::new("·").size(12.0).weak());
                                ui.label(RichText::new(item).size(12.0).weak());
                            }
                        });
                    });
                });
            })
            .response;

        let divider = active_palette.line_color();
        ui.painter().hline(
            response.rect.x_range(),
            response.rect.bottom(),
            Stroke::new(1.0, divider),
        );
        open
    }
}
