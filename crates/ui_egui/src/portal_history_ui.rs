use crate::app::MyApp;
use crate::authorization_request_view::AuthorizationRequestView;
use crate::icons::navigation_icon;
use crate::icons::page_icon;
use crate::icons::portal_target_icon;
use crate::icons::resource_icon;
use crate::navigation_visit::NavigationVisit;
use crate::portal_history_entry::PortalHistoryEntry;
use crate::portal_page::PortalPage;
use crate::portal_resource_output_target::PortalResourceOutputTarget;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_scope_view::PortalScopeView;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use crate::rule_history_view::RuleHistoryView;
use crate::scope_navigation::navigation_tile;
use cloud_terrastodon_iconography::NavigationIcon;
use eframe::egui::Atom;
use eframe::egui::Button;
use eframe::egui::CentralPanel;
use eframe::egui::Frame;
use eframe::egui::Image;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use itertools::Itertools;
use jiff::Timestamp;
use jiff::tz::TimeZone;

impl MyApp {
    pub(crate) fn record_portal_visit(&mut self) {
        self.sync_azure_content();
        self.record_portal_visit_to(self.tabs.active().clone(), self.tabs.active_id());
    }

    pub(crate) fn record_portal_visit_to(&mut self, target: PortalTabTarget, tab: PortalTabId) {
        if target.page() == PortalPage::History {
            return;
        }
        let resource_kind = match &target {
            PortalTabTarget::Resource(id)
            | PortalTabTarget::ScopeView {
                scope: PortalResourceScope::Resource(id),
                view: PortalScopeView::ActivityLog | PortalScopeView::AccessControl,
            }
            | PortalTabTarget::ResourceOutput {
                resource: PortalResourceOutputTarget::Scope(PortalResourceScope::Resource(id)),
                ..
            } => self
                .inventory_resource(id)
                .map(|resource| resource.kind.clone()),
            _ => None,
        };
        let title = self.portal_tab_title(&target).into_owned();
        let authentication = self
            .azure_content_for_tab(tab)
            .and_then(|content| content.authentication)
            .filter(|_| PortalHistoryEntry::uses_azure_authentication(&target));
        let devops_authentication = target.devops_organization().and_then(|organization| {
            self.ready_azure_devops_authentication_in(
                self.azure_content_for_tab(tab)?,
                organization,
            )
        });
        self.record_navigation_scope(tab, &target);
        self.portal_history.record(PortalHistoryEntry {
            tab: Some(tab),
            target,
            title,
            visited_at: Timestamp::now(),
            resource_kind,
            authentication,
            devops_authentication,
        });
    }

    pub(crate) fn show_history_resource(&mut self, ui: &mut Ui, target: &PortalTabTarget) {
        let pane = self.tabs.active_pane();
        let mut sidebar = self.tabs.pane_resource_navigation(pane);
        let request = matches!(target, PortalTabTarget::AuthorizationRequest { .. });
        let heading = if request {
            "Authorization request"
        } else {
            "History"
        };
        Frame::NONE
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        Image::new(page_icon(PortalPage::History))
                            .fit_to_exact_size(Vec2::splat(28.)),
                    );
                    ui.label(RichText::new(heading).strong().size(22.));
                    if let PortalTabTarget::AuthorizationRequest { check, .. } = target {
                        let text = check.to_string();
                        if ui.link(&text).tooltip_above("Copy check ID").clicked() {
                            ui.ctx().copy_text(text);
                        }
                    }
                });
            });
        let open = sidebar.show_resource(
            ui,
            "History navigation",
            202.0,
            Frame::NONE,
            |ui, expanded| {
                ScrollArea::vertical()
                    .show(ui, |ui| history_links(ui, expanded, target))
                    .inner
            },
        );
        self.tabs.set_pane_resource_navigation(pane, sidebar);
        if open.is_some_and(|open| open.apply(self)) {
            return;
        }
        CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin::symmetric(12, 8)))
            .show(ui, |ui| match target {
                PortalTabTarget::AuthorizationRequest { check, view } => {
                    view.show(ui, self, *check)
                }
                PortalTabTarget::RuleHistory(None) => {
                    RuleHistoryView::show_history(ui, self, None, None)
                }
                _ => self.show_portal_history(ui, matches!(target, PortalTabTarget::TabHistory)),
            });
    }

    fn show_portal_history(&mut self, ui: &mut Ui, this_tab: bool) {
        let tab = self.tabs.active_id();
        ui.heading(if this_tab {
            "Tab history"
        } else {
            "App history"
        });
        let entries = self
            .portal_history
            .visible(self.azure.authentication, this_tab.then_some(tab));
        if entries.is_empty() {
            ui.label(if this_tab {
                "No pages visited in this tab yet."
            } else {
                "No pages visited yet."
            });
            return;
        }
        let target = ScrollArea::vertical()
            .id_salt(("portal_history", this_tab))
            .show(ui, |ui| {
                let mut target = None;
                let zone = TimeZone::system();
                for (day, entries) in &entries
                    .into_iter()
                    .map(|entry| (entry.visited_at.to_zoned_datetime(zone.clone()), entry))
                    .chunk_by(|(time, _)| time.date())
                {
                    ui.label(RichText::new(day.strftime("%A, %B %-d, %Y").to_string()).strong());
                    for (time, entry) in entries {
                        let icon = entry
                            .resource_kind
                            .as_ref()
                            .map_or_else(|| portal_target_icon(self, &entry.target), resource_icon);
                        let title = if self.egui_config.demo_mode && entry.title.contains('@') {
                            "Redacted title"
                        } else {
                            entry.title.as_str()
                        };
                        let button = Button::new((
                            Image::new(icon).fit_to_exact_size(Vec2::splat(16.0)),
                            title,
                            Atom::grow(),
                        ))
                        .right_text(RichText::new(time.strftime("%H:%M:%S").to_string()).weak())
                        .min_size(Vec2::new(ui.available_width(), 30.0))
                        .frame_when_inactive(false)
                        .truncate();
                        let response = ui.add(button).tooltip_above(title);
                        if let Some(action) =
                            PortalTabOpen::from_navigation_response(&response, || {
                                entry.target.clone()
                            })
                        {
                            target = Some((
                                action,
                                NavigationVisit {
                                    target: entry.target.clone(),
                                    authentication: entry
                                        .devops_authentication
                                        .or_else(|| entry.authentication.map(Into::into)),
                                    origin: None,
                                },
                            ));
                        }
                    }
                    ui.add_space(12.0);
                }
                target
            })
            .inner;
        if let Some((action, visit)) = target {
            visit.open(self, action, |_| true, |_, _| {});
        }
    }
}

fn history_links(ui: &mut Ui, expanded: bool, target: &PortalTabTarget) -> Option<PortalTabOpen> {
    let mut open = None;
    if let PortalTabTarget::AuthorizationRequest { check, view } = target {
        for candidate in [
            AuthorizationRequestView::Overview,
            AuthorizationRequestView::Rules,
        ] {
            open = navigation_tile(
                ui,
                candidate.label(),
                page_icon(if candidate == AuthorizationRequestView::Overview {
                    PortalPage::History
                } else {
                    PortalPage::AgentChatTools
                }),
                candidate == *view,
                expanded,
                || candidate.target(*check),
            )
            .or(open);
        }
        ui.separator();
        return navigation_tile(
            ui,
            "All requests",
            navigation_icon(NavigationIcon::BACK),
            false,
            expanded,
            || PortalTabTarget::RuleHistory(None),
        )
        .or(open);
    }
    for (title, destination, icon) in [
        (
            "App history",
            PortalTabTarget::Page(PortalPage::History),
            PortalPage::History,
        ),
        (
            "Tab history",
            PortalTabTarget::TabHistory,
            PortalPage::ShellCommands,
        ),
        (
            "Authorization requests",
            PortalTabTarget::RuleHistory(None),
            PortalPage::AgentChatTools,
        ),
    ] {
        open = navigation_tile(
            ui,
            title,
            page_icon(icon),
            *target == destination,
            expanded,
            || destination,
        )
        .or(open);
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry_view::tests::hit;
    use cloud_terrastodon_shell::RuleCheckId;
    use eframe::egui::Context;
    use eframe::egui::PointerButton;

    #[test]
    fn history_rail_opens_tab_and_request_views_without_losing_check_identity() {
        let context = Context::default();
        egui_extras::install_image_loaders(&context);
        let app = PortalTabTarget::Page(PortalPage::History);
        for (label, target) in [
            ("Tab history", PortalTabTarget::TabHistory),
            ("Authorization requests", PortalTabTarget::RuleHistory(None)),
        ] {
            let action = hit(&context, label, PointerButton::Primary, |ui| {
                history_links(ui, true, &app)
            });
            assert_eq!(action, Some(PortalTabOpen::Current(target)));
        }
        let id = RuleCheckId::new();
        let overview = AuthorizationRequestView::Overview.target(id);
        let action = hit(&context, "Rules", PointerButton::Middle, |ui| {
            history_links(ui, true, &overview)
        });
        assert_eq!(
            action,
            Some(PortalTabOpen::Background(
                AuthorizationRequestView::Rules.target(id)
            ))
        );
    }
}
