use crate::app::MyApp;
use crate::authorization_request_view::AuthorizationRequestView;
use crate::authorization_session::AuthorizationSession;
use crate::background_load;
use crate::capture_gui_failure::capture_gui_failure;
use crate::chat_view::ChatView;
use crate::notebook_view::NotebookView;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use crate::registry_view::RegistryView;
use crate::registry_view::request_type;
use crate::response_tooltip::ResponseTooltip;
use crate::rule_history_row::RuleHistoryRow;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::RuleHistory;
use cloud_terrastodon_shell::RuleHistoryEntry;
use cloud_terrastodon_shell::SafetyHistoryArgs;
use eframe::egui::Id;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use std::time::SystemTime;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

type HistorySnapshot = (
    Option<(SystemTime, u64)>,
    Result<Vec<RuleHistoryRow>, DiagnosticReport>,
);

/// Links a recorded check to the rule, its source, and the linked type
/// definitions. History never needs to reopen a chat or execute its command.
pub(crate) struct RuleHistoryView;

impl RuleHistoryView {
    fn key(app: &MyApp, profile: Option<&CommandProfileId>, rule: Option<&AgentRuleId>) -> Id {
        Id::new((
            "rule-history",
            app.executor.account_scope().map(|s| s.account_id()),
            profile,
            rule,
        ))
    }

    pub fn refresh(
        ui: &mut Ui,
        app: &MyApp,
        profile: Option<&CommandProfileId>,
        rule: Option<&AgentRuleId>,
    ) {
        let key = Self::key(app, profile, rule);
        background_load::forget::<HistorySnapshot>(ui.ctx(), key);
        ui.ctx().request_repaint();
    }

    pub fn show_history(
        ui: &mut Ui,
        app: &mut MyApp,
        profile: Option<&CommandProfileId>,
        rule: Option<&AgentRuleId>,
    ) {
        let mut open = None;
        ui.heading(if profile.is_some() {
            "Rule history"
        } else {
            "Authorization requests"
        });
        if let Some(rule) = rule {
            ui.label(format!("Checks where {rule} contributed a decision."));
        }
        let key = Self::key(app, profile, rule);
        let tab = app.tabs.active_id();
        let filter = ui.make_persistent_id((key, tab, "only-this-tab"));
        let mut this_tab = ui.data(|d| d.get_temp::<bool>(filter)).unwrap_or(false);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut this_tab, false, "Everywhere");
            ui.selectable_value(&mut this_tab, true, "This tab")
                .tooltip_above("Checks started in this tab during the current session");
        });
        ui.data_mut(|d| d.insert_temp(filter, this_tab));
        ui.weak(format!("Up to {} recent checks. Open a timestamp for the request, or expand a row for matched rules and types. Decisions precede any manual response.", RuleHistory::LIMIT));
        let args = SafetyHistoryArgs {
            profile: profile.cloned(),
            rule: rule.cloned(),
            ..Default::default()
        };
        let store = app.agent_chat.approval_store();
        let session = AuthorizationSession::for_store(ui.ctx(), &store);
        let interval = Duration::from_secs(4);
        ui.ctx().request_repaint_after(interval);
        let state = background_load::load_with_activity(
            ui,
            key,
            0,
            interval,
            Some((
                &app.work_tracker,
                app.executor.cancellation(),
                "Reading rule history",
            )),
            move |previous: Option<Arc<HistorySnapshot>>| {
                let revision = store.history().revision()?;
                if let Some(previous) = previous
                    && previous.0 == revision
                    && previous.1.is_ok()
                    && !args
                        .profile
                        .as_ref()
                        .is_some_and(CommandProfileId::follows_active)
                {
                    return Ok(previous);
                }
                let origins = session.origins();
                let records = args
                    .list(&store)
                    .map(|checks| {
                        checks
                            .into_iter()
                            .map(|entry| {
                                let mut row = RuleHistoryRow::from(entry);
                                row.source_tab = origins.get(&row.check.check_id).map(|tab| tab.0);
                                row
                            })
                            .collect::<Vec<_>>()
                    })
                    .map_err(|error| capture_gui_failure(error, "Loading rule history"));
                Ok(Arc::new((revision, records)))
            },
        );
        match state {
            Err(error) => {
                DiagnosticReportView::new(&DiagnosticReport::new(error)).show(ui);
            }
            Ok(state) => {
                if let Some(records) = state.visible() {
                    match &records.1 {
                        Err(error) => {
                            DiagnosticReportView::new(error).show(ui);
                        }
                        Ok(rows) => {
                            open = ui
                                .push_id((key, this_tab), |ui| {
                                    Self::table(ui, rows, this_tab.then_some(tab.0))
                                })
                                .inner
                                .or(open);
                        }
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Loading rule history…");
                    });
                }
            }
        }
        if let Some(open) = open {
            open.apply(app);
        }
    }

    fn table(ui: &mut Ui, rows: &[RuleHistoryRow], tab: Option<u64>) -> Option<PortalTabOpen> {
        let mut rows = rows
            .iter()
            .filter(|row| tab.is_none() || row.source_tab == tab)
            .peekable();
        if rows.peek().is_none() {
            ui.label("No permission checks recorded yet for this selection.");
            return None;
        }
        let columns = [
            ReflectedTableColumn::new("Checked", "check.checked_at")
                .with_width(215.0)
                .with_header_hint("Open the authorization request")
                .with_navigation(|row| {
                    Some(PortalTabOpen::Current(
                        AuthorizationRequestView::Overview
                            .target(row.get::<RuleHistoryRow>()?.check.check_id),
                    ))
                }),
            ReflectedTableColumn::new("Command", "check.command")
                .with_width(210.0)
                .groupable()
                .with_header_hint("Open the command's argument type in Registry")
                .with_navigation(|row| {
                    Some(PortalTabOpen::Current(
                        row.get::<RuleHistoryRow>()?.operation_target()?,
                    ))
                }),
            ReflectedTableColumn::new("Decision", "check.decision")
                .with_width(92.0)
                .groupable(),
            ReflectedTableColumn::new("Gate", "gate")
                .with_width(98.0)
                .groupable(),
            ReflectedTableColumn::new("Profile", "check.profile")
                .with_width(140.0)
                .groupable()
                .with_navigation(|row| {
                    Some(PortalTabOpen::Current(PortalTabTarget::RuleProfile {
                        profile: row.get::<RuleHistoryRow>()?.check.profile.clone(),
                        rule: None,
                    }))
                }),
            ReflectedTableColumn::new("Origin", "check.origin")
                .with_width(82.0)
                .groupable(),
            ReflectedTableColumn::new("Source", "source")
                .with_width(100.0)
                .groupable()
                .with_navigation(|row| {
                    Some(PortalTabOpen::Current(
                        row.get::<RuleHistoryRow>()?.source_target()?,
                    ))
                }),
            ReflectedTableColumn::new("Source tab", "source_tab")
                .with_width(103.)
                .groupable()
                .with_header_hint("Tab that initiated this check, when known in this session"),
            ReflectedTableColumn::new("Matched rules", "rules")
                .with_width(245.0)
                .groupable()
                .with_header_hint("Expand a row to see each rule's decision")
                .with_navigation(|row| {
                    Some(PortalTabOpen::Current(
                        row.get::<RuleHistoryRow>()?.rule_target()?,
                    ))
                }),
            ReflectedTableColumn::new("Operation type", "check.operation")
                .with_width(350.0)
                .with_navigation(|row| {
                    Some(PortalTabOpen::Current(
                        row.get::<RuleHistoryRow>()?.operation_target()?,
                    ))
                }),
            ReflectedTableColumn::new("Method", "check.method")
                .with_width(340.0)
                .groupable(),
            ReflectedTableColumn::new("Argument types", "argument_types").with_width(340.0),
        ];
        ReflectedTable::new("checks", &columns)
            .without_selection()
            .with_search_hint("Search commands, profiles, rules and types")
            .with_result_count()
            .initially_sorted_by("check.checked_at")
            .initially_descending()
            .show_explorable_with_details(
                ui,
                rows,
                RuleHistoryRow::id,
                &mut HashMap::new(),
                |_| {},
                &mut Self,
            )
    }

    fn type_link(ui: &mut Ui, name: &str) -> Option<PortalTabOpen> {
        match name.parse::<RegisteredShape>() {
            Ok(shape) => {
                let link = ui
                    .link(shape.shape().type_name().to_string())
                    .tooltip_above(name);
                PortalTabOpen::from_navigation_response(&link, || {
                    RegistryView::Definition(shape).target()
                })
            }
            Err(error) => {
                ui.monospace(name)
                    .tooltip_above(format!("Unavailable in this build. {error}"));
                None
            }
        }
    }

    pub fn matched_rules(ui: &mut Ui, entry: &RuleHistoryEntry) -> Option<PortalTabOpen> {
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            if entry.contributions.is_empty() {
                ui.weak("No rule contributed a decision.");
            }
            for contribution in &entry.contributions {
                let link = ui
                    .link(contribution.to_string())
                    .tooltip_above("Open the current rule definition");
                open = PortalTabOpen::from_navigation_response(&link, || {
                    PortalTabTarget::RuleProfile {
                        profile: entry.profile.clone(),
                        rule: Some(contribution.id.clone()),
                    }
                })
                .or(open.take());
            }
        });
        open
    }

    pub fn details(ui: &mut Ui, entry: &RuleHistoryEntry) -> Option<PortalTabOpen> {
        let mut open = Self::matched_rules(ui, entry);
        ui.collapsing("Historical policy evidence", |ui| {
            if let Some(audit) = &entry.audit {
                ui.label(format!("Check: {:?}", audit.mode));
                ui.monospace(format!("Snapshot SHA-256: {}", audit.snapshot_id));
                if let Some(snapshot) = &audit.snapshot {
                    ui.weak("Metadata only. Historical rule source is not archived.");
                    ui.label(format!("Engine {} · schema {}", snapshot.engine_version, snapshot.schema));
                    if let Some(registry) = &snapshot.linked_registry_sha256 {
                        ui.monospace(format!("Linked registry SHA-256: {registry}"));
                    }
                    for (rule, outcome) in snapshot.ordered_rules.iter().zip(&audit.outcomes) {
                        let revision = rule.revision.map_or_else(|| "unversioned".into(), |r| format!("revision {r}"));
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("{} · {} · {:?}", rule.id, revision, outcome));
                            if rule.mandatory_baseline { ui.weak("Mandatory"); }
                            ui.monospace(&rule.source_sha256);
                        });
                    }
                } else {
                    ui.weak("Historical policy metadata unavailable or pruned. Current rules are not a substitute.");
                }
            } else {
                ui.weak("No revision witness was recorded for this check.");
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.strong("Request type");
            open = PortalTabOpen::from_navigation_response(&ui.link("$request"), || {
                RegistryView::Definition(request_type()).target()
            })
            .or(open.take());
            ui.separator();
            ui.strong("Operation");
            open = Self::type_link(ui, &entry.operation).or(open.take());
        });
        if let Some(method) = &entry.method {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Method");
                if let Some((receiver, label)) = method.rsplit_once("::") {
                    open = Self::type_link(ui, receiver).or(open.take());
                    ui.monospace(label);
                } else {
                    ui.monospace(method);
                }
            });
        }
        if !entry.argument_shapes.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Argument types");
                for name in &entry.argument_shapes {
                    open = Self::type_link(ui, name).or(open.take());
                }
            });
        }
        if let Some(effects) = &entry.effects {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Effects");
                if effects.is_empty() {
                    ui.label("Pure");
                }
                for effect in effects {
                    ui.label(format!("{effect:?}"));
                }
            });
        }
        if let Some(id) = entry.notebook {
            ui.horizontal_wrapped(|ui| {
                open = PortalTabOpen::from_navigation_response(
                    &ui.link(format!("Notebook {id}")),
                    || NotebookView::Editor.target(id),
                )
                .or(open.take());
                if let Some(cell) = entry.cell {
                    ui.monospace(format!("Cell {cell}"));
                }
                if let Some(run) = entry.run {
                    ui.monospace(format!("Run {run}"));
                }
            });
        }
        if let Some(id) = entry.chat {
            ui.horizontal_wrapped(|ui| {
                open =
                    PortalTabOpen::from_navigation_response(&ui.link(format!("Chat {id}")), || {
                        PortalTabTarget::Chat {
                            id,
                            view: ChatView::Conversation,
                        }
                    })
                    .or(open.take());
                if let Some(call) = entry.call {
                    ui.monospace(call.to_string());
                }
            });
        }
        if let Some(attempt) = entry.attempt_id {
            ui.monospace(format!("Attempt {attempt}"));
        }
        open
    }
}

impl<'row> ReflectedTableRowDetails<'row, PortalTabOpen> for RuleHistoryView {
    fn height(&self, _row: ReflectedValue<'row>) -> f32 {
        172.0
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen> {
        let entry = &row.get::<RuleHistoryRow>()?.check;
        ScrollArea::vertical()
            .max_height(height)
            .id_salt((entry.checked_at, entry.attempt_id))
            .show(ui, |ui| {
                let open =
                    PortalTabOpen::from_navigation_response(&ui.link("Open request"), || {
                        AuthorizationRequestView::Overview.target(entry.check_id)
                    });
                Self::details(ui, entry).or(open)
            })
            .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_address::format_shell_command;
    use crate::registry_view::tests::hit;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::ExpressionSurface;
    use cloud_terrastodon_shell::AgentShellCommand;
    use cloud_terrastodon_shell::NotebookCellId;
    use cloud_terrastodon_shell::NotebookId;
    use cloud_terrastodon_shell::RuleCheckId;
    use cloud_terrastodon_shell::RuleContribution;
    use cloud_terrastodon_shell::RulePhase;
    use cloud_terrastodon_shell::RuleVerdict;
    use eframe::egui::Context;
    use eframe::egui::PointerButton;
    use eyre::Result;
    use jiff::Timestamp;

    #[test]
    fn history_navigates_to_the_recorded_operation_and_rules_without_running_them() -> Result<()> {
        let command = AgentShellCommand::resolve("az rg list")?;
        let profile = CommandProfileId::new("restricted")?;
        let rule =
            "built-in:azure-explicit-identity".parse::<cloud_terrastodon_shell::AgentRuleId>()?;
        let book = NotebookId::new();
        let entry = RuleHistoryEntry {
            check_id: RuleCheckId::new(),
            checked_at: Timestamp::UNIX_EPOCH,
            phase: RulePhase::Admission,
            decision: RuleVerdict::Deny,
            origin: ExecutionOrigin::Agent,
            surface: ExpressionSurface::NotebookCell,
            profile: profile.clone(),
            command: command.name.clone(),
            operation: command.canonical_operation_name(),
            method: None,
            contributions: vec![RuleContribution {
                id: rule.clone(),
                verdict: RuleVerdict::Deny,
            }],
            audit: None,
            argument_shapes: vec![],
            effects: None,
            attempt_id: None,
            notebook: Some(book),
            cell: Some(NotebookCellId::new()),
            run: None,
            chat: None,
            call: None,
        };
        let rows = [RuleHistoryRow::from(entry.clone())];
        let source = hit(
            &Context::default(),
            "Notebook",
            PointerButton::Primary,
            |ui| RuleHistoryView::table(ui, &rows, None),
        );
        assert_eq!(
            source,
            Some(PortalTabOpen::Current(NotebookView::Editor.target(book)))
        );
        let destination = hit(
            &Context::default(),
            &command.name,
            PointerButton::Middle,
            |ui| RuleHistoryView::table(ui, &rows, None),
        );
        assert_eq!(
            destination,
            Some(PortalTabOpen::Background(
                RegistryView::Definition(RegisteredShape::from_shape(command.registration.shape))
                    .target()
            ))
        );
        let target = hit(
            &Context::default(),
            &entry.contributions[0].to_string(),
            PointerButton::Primary,
            |ui| RuleHistoryView::details(ui, &entry),
        );
        assert_eq!(
            target,
            Some(PortalTabOpen::Current(PortalTabTarget::RuleProfile {
                profile: profile.clone(),
                rule: Some(rule)
            }))
        );
        let address = format_shell_command(
            "ct safety history".into(),
            &SafetyHistoryArgs {
                profile: Some(profile),
                ..Default::default()
            },
        )?;
        assert!(
            address.contains("--profile") && address.contains("restricted"),
            "{address}"
        );
        Ok(())
    }
}
