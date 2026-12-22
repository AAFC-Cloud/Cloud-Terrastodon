use super::agent_chat_rule_reviews::show_rules;
use super::agent_chat_state::AgentChat;
use crate::app::MyApp;
use crate::inventory_table::show_inventory_table;
use crate::notebook_registry::NotebookRegistry;
use crate::notebook_view::NotebookView;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use crate::rule_history_view::RuleHistoryView;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentProfileSummary;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::ShellNotebookCell;
use eframe::egui::Button;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use egui_extras::Column;
use teamy_tracing::gui::DiagnosticReportView;
use teamy_tracing::gui::escape_display;

pub(super) fn show_profiles(ui: &mut Ui, app: &mut MyApp, target: &PortalTabTarget) {
    if let PortalTabTarget::RuleHistory(profile) = target {
        RuleHistoryView::show_history(ui, app, profile.as_ref());
        return;
    }
    let mut open = None;
    let PortalTabTarget::RuleProfile { profile, rule } = target else {
        if let Some(open) = inventory(ui, &mut app.agent_chat) {
            open.apply(app);
        }
        return;
    };
    ui.horizontal_wrapped(|ui| {
        open = PortalTabOpen::from_response(&ui.link("All profiles"), || {
            PortalTabTarget::Page(PortalPage::AgentChatTools)
        });
        ui.weak("›");
        if let Some(rule) = rule {
            open = PortalTabOpen::from_response(&ui.link(profile.as_str()), || {
                PortalTabTarget::RuleProfile {
                    profile: profile.clone(),
                    rule: None,
                }
            })
            .or(open.take());
            ui.weak("›");
            ui.strong(rule.as_str());
        } else {
            ui.strong(profile.as_str());
        }
        ui.separator();
        open = PortalTabOpen::from_navigation_response(&ui.link("Rule history"), || {
            PortalTabTarget::RuleHistory(Some(profile.clone()))
        })
        .or(open.take());
    });
    ui.separator();
    ui.push_id((profile, rule), |ui| {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if rule.is_none() && app.agent_chat.ready_rules().is_some() {
                    profile_header(ui, &mut app.agent_chat, profile);
                }
                open = show_rules(ui, &mut app.agent_chat, profile, rule.as_ref()).or(open.take());
                if rule.is_none()
                    && let Some(policy) = app.agent_chat.ready_rules()
                    && policy.profile_records(profile).is_ok()
                {
                    ui.separator();
                    open =
                        linked_notebooks(ui, &mut app.notebooks, policy, profile).or(open.take());
                }
            });
    });
    if let Some(open) = open {
        open.apply(app);
    }
}

pub(super) fn ready(ui: &mut Ui, chat: &mut AgentChat) -> bool {
    if chat.rules_error.is_some() && ui.button("Reload approvals").clicked() {
        chat.reload_approvals();
        ui.ctx().request_repaint();
    }
    chat.show_rules_status(ui);
    chat.ready_rules().is_some()
}

fn inventory(ui: &mut Ui, chat: &mut AgentChat) -> Option<PortalTabOpen> {
    let history = ui
        .horizontal_wrapped(|ui| {
            ui.heading("Rules & profiles");
            ui.separator();
            PortalTabOpen::from_navigation_response(&ui.link("Rule history"), || {
                PortalTabTarget::RuleHistory(None)
            })
        })
        .inner;
    if history.is_some() {
        return history;
    }
    if !ready(ui, chat) {
        return None;
    }
    ui.label("Profiles decide which commands can run and which results can be shared with a model. Each decision defaults to Ask.");
    ui.weak("Changing the active profile affects chats and notebooks that follow it. A pinned profile stays selected.");
    ui.add_space(8.0);
    new_profile(ui, chat, None);
    let policy = chat.rules.as_ref()?;
    let rows = policy.profile_ids().and_then(|ids| {
        ids.iter()
            .map(|id| AgentProfileSummary::from_policy(policy, id))
            .collect::<eyre::Result<Vec<_>>>()
    });
    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
            return None;
        }
    };
    let mut open = None;
    let mut activate = None;
    let narrow = ui.available_width() < 480.;
    show_inventory_table(ui, |table| {
        let mut table = table
            .id_salt(("rule-profiles", narrow))
            .column(Column::remainder().at_least(90.).clip(true));
        if !narrow {
            table = table
                .column(Column::initial(96.).clip(true))
                .column(Column::initial(136.).clip(true));
        }
        table
            .column(Column::initial(122.).clip(true))
            .header(30., |mut header| {
                header.col(|ui| {
                    ui.strong("Profile");
                });
                if !narrow {
                    header.col(|ui| {
                        ui.strong("Enabled");
                    });
                    header.col(|ui| {
                        ui.strong("Needs review");
                    });
                }
                header.col(|ui| {
                    ui.strong("Default");
                });
            })
            .body(|body| {
                body.rows(30., rows.len(), |mut row| {
                    let entry = &rows[row.index()];
                    row.col(|ui| {
                        let response = ui.link(entry.id.as_str()).tooltip_above(format!(
                            "{} enabled · {} awaiting review",
                            entry.enabled, entry.awaiting_review
                        ));
                        open = PortalTabOpen::from_response(&response, || {
                            PortalTabTarget::RuleProfile {
                                profile: entry.id.clone(),
                                rule: None,
                            }
                        })
                        .or(open.take());
                    });
                    if !narrow {
                        row.col(|ui| {
                            ui.label(entry.enabled.to_string());
                        });
                        row.col(|ui| {
                            ui.label(entry.awaiting_review.to_string());
                        });
                    }
                    row.col(|ui| {
                        if entry.active {
                            ui.strong("Active");
                        } else if ui.button("Make active").clicked() {
                            activate = Some(entry.id.clone());
                        }
                    });
                })
            });
    });
    if let Some(profile) = activate {
        chat.update_rules(ui, move |store| store.activate_profile(&profile));
    }
    open
}

fn new_profile(ui: &mut Ui, chat: &mut AgentChat, from: Option<&CommandProfileId>) {
    let key = ui.make_persistent_id(("new-profile", from));
    let mut name = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.add(
            TextEdit::singleline(&mut name)
                .hint_text("New profile ID")
                .desired_width(210.),
        );
        let valid = CommandProfileId::new(name.trim()).and_then(|id| {
            id.require_named()?;
            eyre::ensure!(
                chat.rules
                    .as_ref()
                    .is_some_and(|p| p.profile_records(&id).is_err()),
                "Profile already exists"
            );
            Ok(id)
        });
        let action = if from.is_some() {
            "Fork profile"
        } else {
            "Create profile"
        };
        let save = ui
            .add_enabled(
                valid.is_ok() && chat.ready_rules().is_some(),
                Button::new(action),
            )
            .clicked();
        match valid {
            Ok(id) if save => {
                let source = from.cloned();
                chat.update_rules(ui, move |store| store.create_profile(id, source.as_ref()));
                name.clear();
            }
            Err(error) if !name.trim().is_empty() => {
                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
            }
            _ => {}
        }
    });
    ui.data_mut(|d| d.insert_temp(key, name));
}

fn profile_header(ui: &mut Ui, chat: &mut AgentChat, profile: &CommandProfileId) {
    let Some(policy) = chat.ready_rules() else {
        return;
    };
    if policy.profile_records(profile).is_err() {
        return;
    }
    let active = profile == policy.active_profile_id();
    ui.horizontal_wrapped(|ui| {
        ui.heading(profile.as_str());
        if active {
            ui.strong("Active");
        } else if ui.button("Make active").clicked() {
            let id = profile.clone();
            chat.update_rules(ui, move |store| store.activate_profile(&id));
        }
    });
    ui.collapsing("Fork into a new profile", |ui| {
        ui.label("Copy the rules and their review states. Changes to the copy are independent.");
        new_profile(ui, chat, Some(profile));
    });
}

fn linked_notebooks(
    ui: &mut Ui,
    books: &mut NotebookRegistry,
    policy: &AgentApprovalPolicy,
    profile: &CommandProfileId,
) -> Option<PortalTabOpen> {
    if let Some(id) = books.completed(ui) {
        return Some(PortalTabOpen::Current(NotebookView::Editor.target(id)));
    }
    books.ensure_summaries_loaded(ui);
    ui.heading("Notebooks using this profile");
    ui.label(
        "Pipe a command into safety test to check execution and disclosure without running the command.",
    );
    ui.monospace("run-as agent { az rg list | safety test --execute deny --disclose abstain }");
    if ui
        .add_enabled(
            books.creating.is_none(),
            Button::new("Create notebook using this profile"),
        )
        .clicked()
    {
        let id = profile.clone();
        books.start(ui, move |store| {
            NotebookRegistry::create_in_profile(
                &store,
                format!("{id} profile tests"),
                vec![ShellNotebookCell::Code(String::new())],
                id,
            )
        });
    }
    if let Some(error) = &books.error {
        DiagnosticReportView::new(error).show(ui);
    }
    if books.loading_summaries() {
        ui.spinner();
        return None;
    }
    let mut open = None;
    let matches = books
        .summaries
        .iter()
        .filter(|book| {
            policy.resolve_id(&book.human_profile_id) == profile
                || policy.resolve_id(&book.agent_profile_id) == profile
        })
        .collect::<Vec<_>>();
    if matches.is_empty() {
        ui.weak("No notebooks use this profile yet.");
    }
    ScrollArea::vertical()
        .id_salt("profile-books")
        .max_height(220.)
        .show_rows(
            ui,
            ui.spacing().interact_size.y,
            matches.len(),
            |ui, range| {
                for book in &matches[range] {
                    ui.horizontal(|ui| {
                        let response = ui
                            .link(escape_display(&book.title))
                            .tooltip_above(book.id.to_string());
                        open = PortalTabOpen::from_response(&response, || {
                            NotebookView::Editor.target(book.id)
                        })
                        .or(open.take());
                        if book.human_profile_id.follows_active() {
                            ui.weak("Follows active profile");
                        }
                    });
                }
            },
        );
    open
}
