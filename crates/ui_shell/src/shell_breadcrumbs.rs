use crate::portal_route::PortalRoute;
use crate::portal_tab_metadata::PortalTabMetadata;
use crate::portal_tabs::PortalTabs;
use crate::response_tooltip::ResponseTooltip;
use crate::shell_icon::ShellIcon;
use crate::shell_tab_open::ShellTabOpen;
use eframe::egui::Button;
use eframe::egui::CursorIcon;
use eframe::egui::Frame;
use eframe::egui::Margin;
use eframe::egui::ScrollArea;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::style::ScrollStyle;

/// Scrollable horizontal breadcrumb container with thin solid scrollbar that sticks to the right edge.
pub fn scroll_breadcrumbs<T>(
    ui: &mut Ui,
    id_salt: &str,
    breadcrumbs: impl FnOnce(&mut Ui) -> T,
) -> T {
    // The enclosing horizontal row gives this scrollbar its own local style.
    ui.spacing_mut().scroll = ScrollStyle {
        bar_width: 4.0,
        bar_inner_margin: 3.0,
        ..ScrollStyle::solid()
    };
    ScrollArea::horizontal()
        .id_salt(id_salt)
        .stick_to_right(true)
        .show(ui, |ui| ui.horizontal(breadcrumbs).inner)
        .inner
}

/// Show visit-history breadcrumbs up to the current history cursor, returning either
/// an in-tab jump position or a background/split open action.
pub fn show_visit_breadcrumbs<R, M>(
    ui: &mut Ui,
    tabs: &PortalTabs<R, M>,
    leading_icon: ShellIcon,
    mut title_for: impl FnMut(&R) -> String,
    mut icon_for: impl FnMut(&R) -> ShellIcon,
) -> Option<(usize, ShellTabOpen<R>)>
where
    R: PortalRoute + Send + Sync,
    M: PortalTabMetadata<R>,
{
    let (visits, current) = tabs.history();
    Frame::new()
        .inner_margin(Margin {
            left: 12,
            top: 4,
            ..Margin::ZERO
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let tint = ui.visuals().weak_text_color();
                leading_icon
                    .add_inline(ui, Vec2::splat(14.0), tint)
                    .tooltip_above("Tab history");
                scroll_breadcrumbs(ui, "portal-visit-breadcrumbs", |ui| {
                    let mut destination = None;
                    for (position, visit) in visits[..=current].iter().enumerate() {
                        if position > 0 {
                            ui.label("›");
                        }
                        let title = title_for(visit);
                        let icon = icon_for(visit);
                        if let Some(open) =
                            breadcrumb_item(ui, visit, &title, icon, position == current)
                        {
                            destination = Some((position, open));
                        }
                    }
                    destination
                })
            })
            .inner
        })
        .inner
}

/// Show structural hierarchy breadcrumbs while keeping the root (Home) item pinned
/// on the left when the rest of the trail overflows horizontally.
pub fn show_hierarchy_breadcrumbs<R>(
    ui: &mut Ui,
    target: &R,
    hierarchy: &[R],
    mut title_for: impl FnMut(&R) -> String,
    mut icon_for: impl FnMut(&R) -> ShellIcon,
) -> Option<ShellTabOpen<R>>
where
    R: PortalRoute + Send + Sync,
{
    let (home, rest) = hierarchy.split_first()?;
    if rest.is_empty() {
        return None;
    }
    Frame::new()
        .inner_margin(Margin {
            left: 12,
            top: 2,
            ..Margin::ZERO
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let home_title = title_for(home);
                let home_icon = icon_for(home);
                let open_home = breadcrumb_item(ui, home, &home_title, home_icon, false);
                ui.label("›");
                let parent = scroll_breadcrumbs(ui, "portal-hierarchy", |ui| {
                    let mut parent = None;
                    for (position, scope) in rest.iter().enumerate() {
                        if position > 0 {
                            ui.label("›");
                        }
                        let title = title_for(scope);
                        let icon = icon_for(scope);
                        if let Some(open) =
                            breadcrumb_item(ui, scope, &title, icon, scope == target)
                        {
                            parent = Some(open);
                        }
                    }
                    parent
                });
                open_home.or(parent)
            })
            .inner
        })
        .inner
}

fn breadcrumb_item<R: PortalRoute + Send + Sync>(
    ui: &mut Ui,
    target: &R,
    title: &str,
    icon: ShellIcon,
    current: bool,
) -> Option<ShellTabOpen<R>> {
    const ICON_SIZE: f32 = 14.0;
    const ICON_GAP: f32 = 4.0;
    let tint = if current {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().text_color()
    };
    if current {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = ICON_GAP;
            icon.add_inline(ui, Vec2::splat(ICON_SIZE), tint);
            ui.strong(title);
        });
        None
    } else {
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = ICON_GAP;
                icon.add_inline(ui, Vec2::splat(ICON_SIZE), tint);
                ui.add(
                    Button::new(title)
                        .small()
                        .frame(false)
                        .wrap_mode(TextWrapMode::Extend),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
            })
            .inner;
        ShellTabOpen::from_link_with_drag(
            &response,
            || target.clone(),
            |drag| {
                drag.title = title.to_owned();
                drag.icon = icon;
            },
        )
    }
}
