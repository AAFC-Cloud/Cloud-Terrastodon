use crate::agent_chat::AgentChat;
use crate::app::MyApp;
use crate::chat_view::ChatView;
use crate::icons::AGENT_CHAT_ICON;
use crate::icons::navigation_icon;
use crate::icons::page_icon;
use crate::notebook_view::NotebookView;
use crate::notebook_workspace::NotebookWorkspace;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use crate::scope_navigation::navigation_tile;
use crate::sidebar_state::SidebarState;
use cloud_terrastodon_iconography::NavigationIcon;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::CommandProfileId;
use eframe::egui::Frame;
use eframe::egui::Image;
use eframe::egui::ImageSource;
use eframe::egui::Label;
use eframe::egui::Margin;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eframe::egui::Vec2;

/// Draw the Shell rail before the page consumes the remaining pane. A notebook
/// and a chat each use the same snapshot for navigation and their editor.
pub(crate) fn show_shell_navigation(
    app: &mut MyApp,
    ui: &mut Ui,
    target: &PortalTabTarget,
) -> bool {
    app.agent_chat
        .poll_rules(ui.ctx(), &app.work_tracker, app.executor.cancellation());
    let notebook = if let PortalTabTarget::Notebook { id, .. } = target {
        app.notebooks.refresh_open(ui, *id);
        app.notebooks.open.get(id)
    } else {
        let chat = match target {
            PortalTabTarget::Chat { id, .. } => Some((
                app.agent_chat.chat_title(*id).unwrap_or("Loading chat…"),
                *id,
            )),
            _ => None,
        };
        match target {
            PortalTabTarget::RuleProfile { profile, rule } => {
                rule_header(ui, profile, rule.as_ref())
            }
            PortalTabTarget::RuleActivity { profile, rule } => rule_header(ui, profile, Some(rule)),
            PortalTabTarget::RuleHistory(Some(profile)) => rule_header(ui, profile, None),
            _ => show_shell_header_bar(ui, chat),
        }
        None
    };
    let pane = app.tabs.active_pane();
    let mut sidebar = app.tabs.pane_resource_navigation(pane);
    let mods_badge = app
        .nav_worker
        .current
        .iter()
        .find(|item| item.entry.key == "mods")
        .and_then(|item| item.entry.presentation.badge.as_deref());
    let open = show_sidebar(
        ui,
        &mut sidebar,
        target,
        &app.agent_chat,
        notebook,
        mods_badge,
    );
    app.tabs.set_pane_resource_navigation(pane, sidebar);
    open.is_some_and(|open| open.apply(app))
}

pub(crate) fn show_shell_header_bar(ui: &mut Ui, chat: Option<(&str, AgentChatThreadId)>) {
    Frame::NONE
        .inner_margin(Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    Image::new(page_icon(PortalPage::SHELL_HOME))
                        .fit_to_exact_size(Vec2::splat(30.0)),
                );
                ui.vertical(|ui| {
                    let title = chat.map_or(
                        PortalPage::SHELL_HOME.main_navigation_title(),
                        |(title, _)| title,
                    );
                    ui.add(Label::new(RichText::new(title).strong().size(22.)).truncate())
                        .tooltip_above(title);
                    if let Some((_, id)) = chat {
                        let text = id.to_string();
                        if ui.link(&text).tooltip_above("Copy chat ID").clicked() {
                            ui.ctx().copy_text(text);
                        }
                    }
                });
            });
        });
}

pub(crate) fn show_sidebar(
    ui: &mut Ui,
    sidebar: &mut SidebarState,
    target: &PortalTabTarget,
    chat: &AgentChat,
    notebook: Option<&NotebookWorkspace>,
    mods_badge: Option<&str>,
) -> Option<PortalTabOpen> {
    sidebar.show_resource(
        ui,
        "Shell navigation",
        188.0,
        Frame::NONE,
        |ui, expanded| {
            ScrollArea::vertical()
                .show(ui, |ui| match target {
                    PortalTabTarget::Chat { id, view } => {
                        chat_links(ui, expanded, chat, *id, *view)
                    }
                    PortalTabTarget::Notebook { id, view } => {
                        if expanded && let Some(book) = notebook {
                            Frame::NONE
                                .inner_margin(Margin::symmetric(12, 5))
                                .show(ui, |ui| {
                                    ui.add(
                                        Label::new(RichText::new(&book.title).strong()).truncate(),
                                    )
                                    .tooltip_above(format!("{} (r{})", book.title, book.revision));
                                    ui.weak(format!("r{}", book.revision));
                                });
                        }
                        let mut open = None;
                        for candidate in NotebookView::ALL {
                            open = navigation_tile(
                                ui,
                                candidate.label(),
                                candidate.icon(),
                                candidate == *view,
                                expanded,
                                || candidate.target(*id),
                            )
                            .or(open);
                        }
                        let human =
                            notebook.and_then(|book| resolve_profile(chat, &book.human_profile_id));
                        let agent =
                            notebook.and_then(|book| resolve_profile(chat, &book.agent_profile_id));
                        if human != agent {
                            open = profile_link(
                                ui,
                                expanded,
                                "Human",
                                navigation_icon(NavigationIcon::IAM_USER),
                                human,
                            )
                            .or(open);
                            open = profile_link(ui, expanded, "Agent", AGENT_CHAT_ICON, agent)
                                .or(open);
                        } else {
                            open = profile_link(
                                ui,
                                expanded,
                                "Profile",
                                page_icon(PortalPage::AgentChatTools),
                                human,
                            )
                            .or(open);
                        }
                        parent_link(ui, expanded, "All notebooks", PortalPage::Notebooks).or(open)
                    }
                    PortalTabTarget::RuleProfile { profile, rule } => {
                        rule_links(ui, expanded, profile, rule.as_ref(), false)
                    }
                    PortalTabTarget::RuleHistory(Some(profile)) => {
                        rule_links(ui, expanded, profile, None, true)
                    }
                    PortalTabTarget::RuleActivity { profile, rule } => {
                        rule_links(ui, expanded, profile, Some(rule), true)
                    }
                    _ => shell_links(
                        ui,
                        expanded,
                        target,
                        chat.awaiting_rule_review_count(),
                        mods_badge,
                    ),
                })
                .inner
        },
    )
}

fn rule_header(ui: &mut Ui, profile: &CommandProfileId, rule: Option<&AgentRuleId>) {
    Frame::NONE
        .inner_margin(Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    Image::new(page_icon(PortalPage::AgentChatTools))
                        .fit_to_exact_size(Vec2::splat(30.0)),
                );
                ui.vertical(|ui| {
                    let title = rule.map_or_else(|| profile.as_str(), AgentRuleId::as_str);
                    ui.add(Label::new(RichText::new(title).strong().size(22.)).truncate())
                        .tooltip_above(title);
                    if rule.is_some() {
                        ui.weak(format!("Shell rule · {profile}"));
                    } else {
                        ui.weak("Rule profile");
                    }
                });
            });
        });
}

fn rule_links(
    ui: &mut Ui,
    expanded: bool,
    profile: &CommandProfileId,
    rule: Option<&AgentRuleId>,
    history: bool,
) -> Option<PortalTabOpen> {
    let mut open = navigation_tile(
        ui,
        "Overview",
        page_icon(PortalPage::AgentChatTools),
        !history,
        expanded,
        || PortalTabTarget::RuleProfile {
            profile: profile.clone(),
            rule: rule.cloned(),
        },
    );
    open = navigation_tile(
        ui,
        "Rule history",
        page_icon(PortalPage::History),
        history,
        expanded,
        || match rule {
            Some(rule) => PortalTabTarget::RuleActivity {
                profile: profile.clone(),
                rule: rule.clone(),
            },
            None => PortalTabTarget::RuleHistory(Some(profile.clone())),
        },
    )
    .or(open);
    if rule.is_some() {
        ui.separator();
        navigation_tile(
            ui,
            "Profile",
            navigation_icon(NavigationIcon::BACK),
            false,
            expanded,
            || PortalTabTarget::RuleProfile {
                profile: profile.clone(),
                rule: None,
            },
        )
        .or(open)
    } else {
        parent_link(ui, expanded, "All profiles", PortalPage::AgentChatTools).or(open)
    }
}

fn shell_links(
    ui: &mut Ui,
    expanded: bool,
    target: &PortalTabTarget,
    awaiting_review: usize,
    mods_badge: Option<&str>,
) -> Option<PortalTabOpen> {
    let mut open = None;
    for page in PortalPage::SHELL_PAGES {
        let badge;
        let label = if page == PortalPage::AgentChatTools && awaiting_review > 0 {
            badge = format!("{} ({awaiting_review})", page.title());
            &badge
        } else if page == PortalPage::Mods
            && let Some(count) = mods_badge
        {
            badge = format!("{} ({count})", page.title());
            &badge
        } else {
            page.title()
        };
        open = navigation_tile(
            ui,
            label,
            page_icon(page),
            target.page() == page && !matches!(target, PortalTabTarget::ChatCreate),
            expanded,
            || PortalTabTarget::Page(page),
        )
        .or(open);
        if page == PortalPage::AgentChatTools {
            open = navigation_tile(
                ui,
                "Rule history",
                page_icon(PortalPage::History),
                false,
                expanded,
                || PortalTabTarget::RuleHistory(None),
            )
            .or(open);
        }
    }
    open
}

fn chat_links(
    ui: &mut Ui,
    expanded: bool,
    chat: &AgentChat,
    id: AgentChatThreadId,
    view: ChatView,
) -> Option<PortalTabOpen> {
    let mut open = None;
    for tab in ChatView::NAVIGATION {
        open = navigation_tile(
            ui,
            tab.label(),
            tab.icon(),
            view == tab || (view == ChatView::History && tab == ChatView::Conversation),
            expanded,
            || PortalTabTarget::Chat { id, view: tab },
        )
        .or(open);
    }
    let profile = chat
        .headers
        .get(&id)
        .and_then(|(_, profile)| resolve_profile(chat, profile));
    open = profile_link(
        ui,
        expanded,
        "Profile",
        page_icon(PortalPage::AgentChatTools),
        profile,
    )
    .or(open);
    parent_link(ui, expanded, "All chats", PortalPage::AgentChat).or(open)
}

fn resolve_profile<'a>(
    chat: &'a AgentChat,
    profile: &'a CommandProfileId,
) -> Option<&'a CommandProfileId> {
    if profile.follows_active() {
        Some(chat.ready_rules()?.resolve_id(profile))
    } else {
        Some(profile)
    }
}

fn profile_link(
    ui: &mut Ui,
    expanded: bool,
    label: &str,
    icon: ImageSource<'static>,
    profile: Option<&CommandProfileId>,
) -> Option<PortalTabOpen> {
    let page = PortalPage::AgentChatTools;
    let title = profile.map_or_else(|| page.title().to_owned(), |id| format!("{label} · {id}"));
    navigation_tile(ui, &title, icon, false, expanded, || match profile {
        Some(profile) => PortalTabTarget::RuleProfile {
            profile: profile.clone(),
            rule: None,
        },
        None => PortalTabTarget::Page(page),
    })
}

fn parent_link(
    ui: &mut Ui,
    expanded: bool,
    title: &str,
    page: PortalPage,
) -> Option<PortalTabOpen> {
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(6.0);
    navigation_tile(
        ui,
        title,
        navigation_icon(NavigationIcon::BACK),
        false,
        expanded,
        || PortalTabTarget::Page(page),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::AgentApprovalStore;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::RawInput;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;

    fn click(
        chat: &AgentChat,
        book: Option<&NotebookWorkspace>,
        target: &PortalTabTarget,
        label: &str,
    ) -> (Vec<String>, PortalTabOpen) {
        click_with_sidebar(chat, book, target, label, SidebarState::expanded())
    }

    fn click_with_sidebar(
        chat: &AgentChat,
        book: Option<&NotebookWorkspace>,
        target: &PortalTabTarget,
        label: &str,
        mut sidebar: SidebarState,
    ) -> (Vec<String>, PortalTabOpen) {
        let context = Context::default();
        egui_extras::install_image_loaders(&context);
        context.enable_accesskit();
        let mut draw = |events| {
            let mut open = None;
            let mut output = context.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    open = show_sidebar(ui, &mut sidebar, target, chat, book, None);
                },
            );
            output.textures_delta.clear();
            (output, open)
        };
        let tree = draw(vec![]).0.platform_output.accesskit_update.unwrap();
        let labels = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect::<Vec<_>>();
        let (id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap_or_else(|| panic!("missing {label} in {labels:?}"));
        let (_, open) = draw(vec![Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: *id,
            data: None,
        })]);
        (labels, open.expect("navigation click"))
    }

    #[test]
    fn rule_navigation_keeps_the_profile_and_rule_when_switching_to_history() -> eyre::Result<()> {
        let chat = AgentChat::default();
        let profile = CommandProfileId::new("synthetic")?;
        let id: AgentRuleId = "permit-help".parse()?;
        let overview = PortalTabTarget::RuleProfile {
            profile: profile.clone(),
            rule: Some(id.clone()),
        };
        let history = PortalTabTarget::RuleActivity {
            profile: profile.clone(),
            rule: id,
        };
        let (labels, action) = click(&chat, None, &overview, "Rule history");
        assert!(
            !labels
                .iter()
                .any(|name| name == "Chats" || name == "System prompt")
        );
        assert_eq!(action, PortalTabOpen::Current(history.clone()));
        assert_eq!(
            click(&chat, None, &history, "Overview").1,
            PortalTabOpen::Current(overview)
        );
        assert_eq!(
            click(&chat, None, &history, "Profile").1,
            PortalTabOpen::Current(PortalTabTarget::RuleProfile {
                profile,
                rule: None
            })
        );
        Ok(())
    }

    #[test]
    fn commands_and_chats_share_the_same_shell_destinations() {
        let chat = AgentChat::default();
        for (from, to) in [
            (PortalPage::AgentChat, PortalPage::ShellCommands),
            (PortalPage::ShellCommands, PortalPage::AgentChat),
            (PortalPage::Mods, PortalPage::Registry),
            (PortalPage::Registry, PortalPage::Mods),
        ] {
            let (labels, open) = click(&chat, None, &PortalTabTarget::Page(from), to.title());
            assert_eq!(open, PortalTabOpen::Current(PortalTabTarget::Page(to)));
            for title in [
                "Chats",
                "Notebooks",
                "Notebook Examples",
                "Models",
                "Rules & Profiles",
                "System prompt",
                "Commands",
                "Registry",
                "Mods",
            ] {
                assert_eq!(
                    labels.iter().filter(|item| *item == title).count(),
                    1,
                    "{labels:?}"
                );
            }
        }
    }

    #[test]
    fn compact_resource_navigation_returns_to_the_corresponding_inventory() {
        let chat = AgentChat::default();
        let book = NotebookWorkspace::default();
        for (target, label, page) in [
            (
                NotebookView::Variables.target(book.id),
                "All notebooks",
                PortalPage::Notebooks,
            ),
            (
                PortalTabTarget::Chat {
                    id: AgentChatThreadId::new(),
                    view: ChatView::Limits,
                },
                "All chats",
                PortalPage::AgentChat,
            ),
        ] {
            let (_, selected) = click_with_sidebar(
                &chat,
                Some(&book),
                &target,
                label,
                SidebarState::icons_only(),
            );
            assert_eq!(
                selected,
                PortalTabOpen::Current(PortalTabTarget::Page(page))
            );
        }
    }

    #[test]
    fn resource_links_follow_the_workspace_or_the_pinned_profile() -> eyre::Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().into());
        let restricted = CommandProfileId::new("restricted")?;
        let mut chat = AgentChat::default();
        chat.rules = Some(store.create_profile(restricted.clone(), None)?);
        let mut book = NotebookWorkspace::default();
        book.agent_profile_id = restricted.clone();
        let editor = NotebookView::Editor.target(book.id);
        let profile = |profile| {
            PortalTabOpen::Current(PortalTabTarget::RuleProfile {
                profile,
                rule: None,
            })
        };
        let (labels, selected) = click(&chat, Some(&book), &editor, "Agent · restricted");
        assert_eq!(selected, profile(restricted.clone()));
        assert!(labels.iter().any(|label| label == "All notebooks"));
        assert!(
            !labels
                .iter()
                .any(|label| label == "System prompt" || label == "Models")
        );
        assert_eq!(
            click(&chat, Some(&book), &editor, "Human · default").1,
            profile(CommandProfileId::base())
        );

        chat.rules = Some(store.activate_profile(&restricted)?);
        assert_eq!(
            click(&chat, Some(&book), &editor, "Profile · restricted").1,
            profile(restricted)
        );
        let id = AgentChatThreadId::new();
        chat.headers
            .insert(id, ("Test chat".into(), CommandProfileId::base()));
        let thread = PortalTabTarget::Chat {
            id,
            view: ChatView::Permissions,
        };
        let (labels, selected) = click(&chat, None, &thread, "Profile · default");
        assert_eq!(selected, profile(CommandProfileId::base()));
        assert!(labels.iter().any(|label| label == "All chats"));
        assert!(
            !labels
                .iter()
                .any(|label| label == "System prompt" || label == "Examples")
        );
        Ok(())
    }
}
