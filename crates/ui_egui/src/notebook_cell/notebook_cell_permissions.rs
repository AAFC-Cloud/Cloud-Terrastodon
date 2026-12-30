use super::notebook_cell_permission_outcome::NotebookCellPermissionOutcome;
use super::notebook_cell_permission_stage::NotebookCellPermissionStage;
use super::notebook_cell_preflight_outcome::NotebookCellPreflightOutcome;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::RuleHistory;
use cloud_terrastodon_shell::ShellRuleEngine;
use cloud_terrastodon_shell::ShellRunAs;
use eframe::egui::Color32;
use eframe::egui::Grid;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Sense;
use eframe::egui::Ui;
use eframe::egui::collapsing_header::CollapsingState;
use eyre::Result;
use jiff::Timestamp;
use tracing::warn;

/// Flattened per-stage permission evaluations captured for one Notebook cell run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct NotebookCellPermissions {
    pub profile_id: Option<CommandProfileId>,
    pub stages: Vec<NotebookCellPermissionStage>,
}

impl NotebookCellPermissions {
    fn load_agent_profile(
        approval_store: &AgentApprovalStore,
        agent_profile_id: Option<&CommandProfileId>,
    ) -> Option<CommandProfile> {
        let profile_id = agent_profile_id?;
        let policy = match approval_store.load() {
            Ok(policy) => policy,
            Err(error) => {
                warn!(
                    profile_id = %profile_id,
                    %error,
                    "Failed to load approval policy while previewing notebook cell permissions"
                );
                return None;
            }
        };
        match policy.profile(profile_id) {
            Ok(profile) => Some(profile),
            Err(error) => {
                warn!(
                    profile_id = %profile_id,
                    %error,
                    "Failed to resolve agent profile while previewing notebook cell permissions"
                );
                None
            }
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.stages.is_empty()
    }

    pub(crate) fn counts(&self) -> (usize, usize, usize, usize) {
        let mut permitted = 0;
        let mut asking = 0;
        let mut denied = 0;
        let mut pending = 0;
        for stage in &self.stages {
            match stage.outcome {
                NotebookCellPermissionOutcome::Permit => permitted += 1,
                NotebookCellPermissionOutcome::Ask => asking += 1,
                NotebookCellPermissionOutcome::Deny => denied += 1,
                NotebookCellPermissionOutcome::Pending | NotebookCellPermissionOutcome::Abstain => {
                    pending += 1;
                }
            }
        }
        (permitted, asking, denied, pending)
    }

    /// Evaluate every flattened executable stage asynchronously for automatic
    /// read-only notebook previews without blocking a Tokio worker thread.
    #[expect(
        clippy::too_many_arguments,
        reason = "Automatic preflight evaluation takes explicit flattened stages, caller, profiles, approval store, decision log, and timestamp"
    )]
    pub(crate) async fn evaluate_automatic_async(
        stages: Vec<AgentShellStage>,
        caller: &CallerPrincipal,
        authorized_executor: &CloudTerrastodonExecutor,
        human_profile: &CommandProfile,
        agent_profile_id: Option<&CommandProfileId>,
        approval_store: &AgentApprovalStore,
        decision_log: &OperationAuthorizationDecisionLog,
        now: Timestamp,
    ) -> Result<Self> {
        let mut report = Self {
            profile_id: Some(human_profile.id.clone()),
            stages: Vec::new(),
        };
        let agent_profile = Self::load_agent_profile(approval_store, agent_profile_id);

        for stage in stages
            .into_iter()
            .filter(|stage| stage.will_execute && !stage.is_caller_transition())
        {
            if stage.awaits_method() {
                report
                    .stages
                    .push(NotebookCellPermissionStage::from_stage_pending(
                        &stage,
                        caller.origin(),
                        "Method target resolved from pipeline input at runtime".to_owned(),
                    ));
                continue;
            }
            let is_agent_stage = !caller.is_human() || stage.run_as == Some(ShellRunAs::Agent);
            if is_agent_stage {
                let stage_caller = if stage.run_as == Some(ShellRunAs::Agent) {
                    ShellRunAs::Agent.caller(caller)
                } else {
                    caller.clone()
                };
                let mut request = stage.to_decision_request(
                    ExecutionOrigin::Agent,
                    authorized_executor.scope_context().clone(),
                );
                request.caller = Some(stage_caller);
                if let Some(agent_profile) = &agent_profile {
                    let (result, contributions) =
                        ShellRuleEngine::explain(agent_profile.evaluate_at(
                            &request,
                            &[],
                            Some(decision_log),
                            false,
                            now,
                            authorized_executor.cancellation(),
                        ))
                        .await;
                    match result {
                        Ok(decision) => {
                            report
                                .stages
                                .push(NotebookCellPermissionStage::from_decision(
                                    stage.command.clone(),
                                    &request,
                                    &decision,
                                    &contributions,
                                    true,
                                    false,
                                ));
                        }
                        Err(error) => {
                            report
                                .stages
                                .push(NotebookCellPermissionStage::from_stage_pending(
                                    &stage,
                                    ExecutionOrigin::Agent,
                                    format!("Agent policy preview unavailable · {error}"),
                                ));
                        }
                    }
                } else {
                    report
                        .stages
                        .push(NotebookCellPermissionStage::from_stage_pending(
                            &stage,
                            ExecutionOrigin::Agent,
                            "Evaluated against agent profile at preparation".to_owned(),
                        ));
                }
                continue;
            }

            let request = stage.decision_for_executor(authorized_executor);
            let (result, contributions) = ShellRuleEngine::explain(human_profile.evaluate_at(
                &request,
                &[],
                Some(decision_log),
                false,
                now,
                authorized_executor.cancellation(),
            ))
            .await;
            let decision = result?;
            report
                .stages
                .push(NotebookCellPermissionStage::from_decision(
                    stage.command.clone(),
                    &request,
                    &decision,
                    &contributions,
                    true,
                    false,
                ));
        }
        Ok(report)
    }

    /// Evaluate every flattened executable stage for a Notebook cell during preflight.
    ///
    /// Returns the captured permission report alongside any human stages that require
    /// inline approval, the first ask reason, and the first preflight denial diagnostic.
    #[expect(
        clippy::too_many_arguments,
        reason = "Preflight evaluation takes explicit flattened stages, caller, profiles, approval store, decision log, history, and timestamp"
    )]
    pub(crate) fn evaluate_preflight(
        stages: Vec<AgentShellStage>,
        caller: &CallerPrincipal,
        authorized_executor: &CloudTerrastodonExecutor,
        human_profile: &CommandProfile,
        agent_profile_id: Option<&CommandProfileId>,
        approval_store: &AgentApprovalStore,
        decision_log: &OperationAuthorizationDecisionLog,
        history: &RuleHistory,
        now: Timestamp,
        automatic_read_only: bool,
    ) -> Result<NotebookCellPreflightOutcome> {
        let mut report = Self {
            profile_id: Some(human_profile.id.clone()),
            stages: Vec::new(),
        };
        let mut asking_stages = Vec::new();
        let mut ask_reason = None;
        let mut denial_error = None;
        let agent_profile = Self::load_agent_profile(approval_store, agent_profile_id);

        for stage in stages
            .into_iter()
            .filter(|stage| stage.will_execute && !stage.is_caller_transition())
        {
            if stage.awaits_method() {
                report
                    .stages
                    .push(NotebookCellPermissionStage::from_stage_pending(
                        &stage,
                        caller.origin(),
                        "Method target resolved from pipeline input at runtime".to_owned(),
                    ));
                continue;
            }
            let is_agent_stage = !caller.is_human() || stage.run_as == Some(ShellRunAs::Agent);
            if is_agent_stage {
                let stage_caller = if stage.run_as == Some(ShellRunAs::Agent) {
                    ShellRunAs::Agent.caller(caller)
                } else {
                    caller.clone()
                };
                let mut request = stage.to_decision_request(
                    ExecutionOrigin::Agent,
                    authorized_executor.scope_context().clone(),
                );
                request.caller = Some(stage_caller);
                if let Some(agent_profile) = &agent_profile {
                    match agent_profile.evaluate_sync_explained(
                        &request,
                        &[],
                        Some(decision_log),
                        now,
                        authorized_executor.cancellation(),
                    ) {
                        Ok((decision, contributions)) => {
                            report
                                .stages
                                .push(NotebookCellPermissionStage::from_decision(
                                    stage.command.clone(),
                                    &request,
                                    &decision,
                                    &contributions,
                                    automatic_read_only,
                                    false,
                                ));
                        }
                        Err(error) => {
                            report
                                .stages
                                .push(NotebookCellPermissionStage::from_stage_pending(
                                    &stage,
                                    ExecutionOrigin::Agent,
                                    format!("Agent policy preview unavailable · {error}"),
                                ));
                        }
                    }
                } else {
                    report
                        .stages
                        .push(NotebookCellPermissionStage::from_stage_pending(
                            &stage,
                            ExecutionOrigin::Agent,
                            "Evaluated against agent profile at preparation".to_owned(),
                        ));
                }
                continue;
            }

            let request = stage.decision_for_executor(authorized_executor);
            let (decision, contributions) = if automatic_read_only {
                human_profile.evaluate_sync_explained(
                    &request,
                    &[],
                    Some(decision_log),
                    now,
                    authorized_executor.cancellation(),
                )?
            } else {
                human_profile.review_notebook_explained(
                    &request,
                    decision_log,
                    history,
                    now,
                    authorized_executor.cancellation(),
                )?
            };
            report
                .stages
                .push(NotebookCellPermissionStage::from_decision(
                    stage.command.clone(),
                    &request,
                    &decision,
                    &contributions,
                    automatic_read_only,
                    false,
                ));
            match decision {
                OperationAuthorizationDecision::Permit(_)
                | OperationAuthorizationDecision::Abstain => {}
                OperationAuthorizationDecision::Deny(deny) => {
                    if denial_error.is_none() {
                        denial_error = Some(deny.format_diagnostic());
                    }
                }
                // A rule requiring fresh confirmation must bind its answer
                // to the concrete attempt allocated by the prepared plan.
                OperationAuthorizationDecision::Ask(ask) if ask.requires_confirmation => {}
                OperationAuthorizationDecision::Ask(ask) => {
                    if ask_reason.is_none() {
                        ask_reason = ask.reason;
                    }
                    asking_stages.push(stage);
                }
            }
        }

        Ok(NotebookCellPreflightOutcome {
            permissions: report,
            asking_stages,
            ask_reason,
            denial_error,
        })
    }

    /// Merge a runtime policy evaluation into this cell's captured permissions without
    /// duplicating rows across streaming iterations.
    pub(crate) fn record_runtime(&mut self, mut entry: NotebookCellPermissionStage) {
        let index = self
            .stages
            .iter()
            .position(|stage| {
                stage.operation == entry.operation
                    && stage.principal == entry.principal
                    && stage.runtime_calls == 0
            })
            .or_else(|| {
                self.stages.iter().position(|stage| {
                    stage.operation == entry.operation && stage.principal == entry.principal
                })
            });
        if let Some(index) = index {
            let existing = &mut self.stages[index];
            existing.outcome = entry.outcome;
            existing.reason = entry.reason;
            if !entry.effects.is_empty() {
                existing.effects = entry.effects;
            }
            existing.runtime_calls = existing.runtime_calls.saturating_add(1);
        } else {
            entry.runtime_calls = entry.runtime_calls.max(1);
            self.stages.push(entry);
        }
    }

    /// Render the collapsible per-cell `Permissions` section alongside `Result` and `Logs`.
    pub(crate) fn show(permissions: Option<&Self>, ui: &mut Ui) {
        let Some(permissions) = permissions.filter(|permissions| !permissions.is_empty()) else {
            return;
        };
        let (permitted, asking, denied, pending) = permissions.counts();
        let total = permissions.stages.len();
        let mut clicked = false;
        let mut response = CollapsingState::load_with_default_open(
            ui.ctx(),
            ui.make_persistent_id("cell-permissions"),
            false,
        )
        .show_header(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                clicked |= ui
                    .add(Label::new("Permissions").sense(Sense::click()))
                    .clicked();
                let count_label = if total == 1 {
                    "1 stage".to_owned()
                } else {
                    format!("{total} stages")
                };
                clicked |= ui
                    .add(
                        Label::new(RichText::new(count_label).small().weak()).sense(Sense::click()),
                    )
                    .clicked();
                if permitted > 0 {
                    clicked |= ui
                        .add(
                            Label::new(
                                RichText::new(format!("Permit {permitted}"))
                                    .small()
                                    .color(NotebookCellPermissionOutcome::Permit.color(ui)),
                            )
                            .sense(Sense::click()),
                        )
                        .clicked();
                }
                if asking > 0 {
                    clicked |= ui
                        .add(
                            Label::new(
                                RichText::new(format!("Ask {asking}"))
                                    .small()
                                    .color(NotebookCellPermissionOutcome::Ask.color(ui)),
                            )
                            .sense(Sense::click()),
                        )
                        .clicked();
                }
                if denied > 0 {
                    clicked |= ui
                        .add(
                            Label::new(
                                RichText::new(format!("Deny {denied}"))
                                    .small()
                                    .color(NotebookCellPermissionOutcome::Deny.color(ui)),
                            )
                            .sense(Sense::click()),
                        )
                        .clicked();
                }
                if pending > 0 {
                    clicked |= ui
                        .add(
                            Label::new(RichText::new(format!("Pending {pending}")).small().weak())
                                .sense(Sense::click()),
                        )
                        .clicked();
                }
                if let Some(profile_id) = &permissions.profile_id {
                    clicked |= ui
                        .add(
                            Label::new(
                                RichText::new(format!("Profile · {profile_id}"))
                                    .small()
                                    .weak(),
                            )
                            .sense(Sense::click()),
                        )
                        .clicked();
                }
            });
        });
        if clicked {
            response.toggle();
        }
        response.body(|ui| {
            ScrollArea::both()
                .id_salt("cell-permissions-scroll")
                .max_height(240.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    Grid::new(ui.make_persistent_id("cell-permissions-grid"))
                        .striped(true)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            ui.strong("Stage");
                            ui.strong("Operation");
                            ui.strong("Effects");
                            ui.strong("Outcome");
                            ui.strong("Reason");
                            ui.end_row();
                            for stage in &permissions.stages {
                                ui.horizontal(|ui| {
                                    ui.monospace(&stage.command);
                                    if stage.principal == ExecutionOrigin::Agent {
                                        ui.label(
                                            RichText::new("Agent")
                                                .small()
                                                .strong()
                                                .color(Color32::from_rgb(107, 63, 160)),
                                        );
                                    }
                                    if stage.runtime_calls > 1 {
                                        ui.weak(format!("×{}", stage.runtime_calls));
                                    }
                                });
                                ui.add(
                                    Label::new(RichText::new(&stage.operation).monospace().small())
                                        .truncate(),
                                )
                                .tooltip_above(&stage.operation);
                                let effect_color = if stage.is_write() {
                                    Color32::from_rgb(164, 38, 44)
                                } else if stage.effects.is_empty() {
                                    ui.visuals().weak_text_color()
                                } else {
                                    Color32::from_rgb(16, 124, 16)
                                };
                                ui.label(
                                    RichText::new(stage.effects_label())
                                        .small()
                                        .strong()
                                        .color(effect_color),
                                );
                                ui.label(
                                    RichText::new(stage.outcome.label())
                                        .small()
                                        .strong()
                                        .color(stage.outcome.color(ui)),
                                );
                                ui.add(Label::new(RichText::new(&stage.reason).small()).wrap());
                                ui.end_row();
                            }
                        });
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::NotebookCellPermissions;
    use crate::notebook_cell::notebook_cell_permission_outcome::NotebookCellPermissionOutcome;
    use crate::notebook_cell::notebook_cell_permission_stage::NotebookCellPermissionStage;
    use crate::notebook_cell::notebook_interaction_tests::button;
    use crate::notebook_cell::notebook_interaction_tests::draw;
    use crate::notebook_cell::notebook_interaction_tests::find;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_shell::CommandProfileId;
    use eframe::egui::Context;

    #[test]
    fn permissions_section_shows_badge_counts_and_expands_flattened_stages() {
        let permissions = NotebookCellPermissions {
            profile_id: Some(CommandProfileId::default()),
            stages: vec![
                NotebookCellPermissionStage {
                    command: "map".to_owned(),
                    operation: "cloud_terrastodon_shell::map_command::MapCommand".to_owned(),
                    effects: Vec::new(),
                    principal: ExecutionOrigin::User,
                    outcome: NotebookCellPermissionOutcome::Permit,
                    reason: "Matched profile rule `reads` · Rules: reads (permit)".to_owned(),
                    runtime_calls: 1,
                },
                NotebookCellPermissionStage {
                    command: "ollama run".to_owned(),
                    operation: "cloud_terrastodon_ollama_cli::ollama_run_cli::OllamaRunArgs"
                        .to_owned(),
                    effects: vec![Effect::Read],
                    principal: ExecutionOrigin::User,
                    outcome: NotebookCellPermissionOutcome::Permit,
                    reason: "Human approval granted (scope: cell, max uses: 1)".to_owned(),
                    runtime_calls: 3,
                },
            ],
        };
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.0);

        let closed = draw(&ctx, vec![], |ui| {
            NotebookCellPermissions::show(Some(&permissions), ui);
        });
        let header_pos = find(&closed, "Permissions");
        find(&closed, "2 stages");
        find(&closed, "Permit 2");

        // Expand the Permissions section.
        draw(&ctx, button(header_pos, true), |ui| {
            NotebookCellPermissions::show(Some(&permissions), ui);
        });
        draw(&ctx, button(header_pos, false), |ui| {
            NotebookCellPermissions::show(Some(&permissions), ui);
        });
        let open = draw(&ctx, vec![], |ui| {
            NotebookCellPermissions::show(Some(&permissions), ui);
        });
        find(&open, "ollama run");
        find(&open, "Read");
        find(&open, "×3");
        find(&open, "Human approval granted (scope: cell, max uses: 1)");
    }
}
