use super::agent_chat_execution_timeout_choice::AgentChatExecutionTimeoutChoice;
use super::agent_chat_permit_argument_match_choice::AgentChatPermitArgumentMatchChoice;
use super::agent_chat_permit_call_budget_choice::AgentChatPermitCallBudgetChoice;
use super::agent_chat_permit_duration_choice::AgentChatPermitDurationChoice;
use super::agent_chat_permit_scope_choice::AgentChatPermitScopeChoice;
use super::permit_argument_constraint::PermitArgumentConstraint;
use crate::reflected_value_editor::ReflectedValueEditor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentShellStage;
use eframe::egui::Slider;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;

/// Scoped permit configuration for recording a reusable permit in the decision log.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
pub(crate) struct AgentChatPermitDraft {
    /// Lifetime boundary over which this permit applies.
    pub scope: AgentChatPermitScopeChoice,
    /// Whether this permit matches equivalent arguments or any arguments.
    pub arguments: PermitArgumentConstraint,
    /// How long the permit remains valid.
    pub valid_for: AgentChatPermitDurationChoice,
    /// Optional per-execution timeout for runs matched by this permit.
    pub timeout: AgentChatExecutionTimeoutChoice,
    /// Maximum number of calls allowed under this permit.
    pub call_budget: AgentChatPermitCallBudgetChoice,
}

impl AgentChatPermitDraft {
    /// Construct a permit draft initialized with safe defaults for `scope_context`
    /// and whether the stage has canonical arguments available.
    pub(super) fn for_context(
        scope_context: &OperationAuthorizationScopeContext,
        has_canonical_arguments: bool,
    ) -> Self {
        let mut draft = Self::default();
        draft.normalize_for_context(scope_context, has_canonical_arguments);
        draft
    }

    /// Snap any context-unavailable scope or argument match to a valid default.
    pub(super) fn normalize_for_context(
        &mut self,
        scope_context: &OperationAuthorizationScopeContext,
        has_canonical_arguments: bool,
    ) {
        if self.scope.resolve(scope_context).is_err() {
            self.scope = Self::default_scope(scope_context);
        }
        if !has_canonical_arguments {
            self.arguments = PermitArgumentConstraint::Any;
        }
    }

    pub(super) fn default_scope(
        scope_context: &OperationAuthorizationScopeContext,
    ) -> AgentChatPermitScopeChoice {
        if scope_context.effective_notebook_id().is_some() {
            AgentChatPermitScopeChoice::Thread
        } else if scope_context.turn_id.is_some() {
            AgentChatPermitScopeChoice::Turn
        } else if scope_context.tool_call_id.is_some() {
            AgentChatPermitScopeChoice::ToolCall
        } else {
            AgentChatPermitScopeChoice::Global
        }
    }

    /// Build a one-shot permit bound to the current tool call, preserving any selected timeout.
    pub(super) fn build_once_permit(
        timeout: AgentChatExecutionTimeoutChoice,
        stage: &AgentShellStage,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<OperationAuthorizationPermitDetails> {
        let scope = if scope_context.tool_call_id.is_some() {
            AgentChatPermitScopeChoice::ToolCall
        } else if scope_context.turn_id.is_some() {
            AgentChatPermitScopeChoice::Turn
        } else if scope_context.effective_notebook_id().is_some() {
            AgentChatPermitScopeChoice::Thread
        } else {
            AgentChatPermitScopeChoice::Global
        };
        let draft = Self {
            scope,
            timeout,
            valid_for: AgentChatPermitDurationChoice::Unlimited,
            call_budget: AgentChatPermitCallBudgetChoice::Tries1,
            ..Self::for_context(scope_context, stage.canonical_arguments.is_some())
        };
        draft.build_permit(stage, scope_context, now)
    }

    /// Build a permit using every configured field on this draft.
    pub(super) fn build_permit(
        &self,
        stage: &AgentShellStage,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<OperationAuthorizationPermitDetails> {
        self.build_for_request(
            &stage.to_decision_request(ExecutionOrigin::Agent, scope_context.clone()),
            now,
        )
    }

    /// Start from a single call in this play of the cell.
    pub(crate) fn for_cell(request: &OperationAuthorizationDecisionRequest) -> Self {
        let mut draft = Self {
            scope: AgentChatPermitScopeChoice::CellRun,
            call_budget: AgentChatPermitCallBudgetChoice::Tries1,
            valid_for: AgentChatPermitDurationChoice::Unlimited,
            ..Self::default()
        };
        draft.normalize_for_context(
            &request.scope_context,
            request.canonical_arguments.is_some(),
        );
        draft
    }

    /// Both review surfaces resolve against the actual principal and call.
    pub(crate) fn build_for_request(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
    ) -> Result<OperationAuthorizationPermitDetails> {
        let scope = self
            .scope
            .resolve_for(&request.scope_context, request.origin)?;
        let reviewed = || {
            request.canonical_arguments.clone().ok_or_else(|| {
                eyre!(
                    "canonical arguments are unavailable for `{}`",
                    request.operation
                )
            })
        };
        let argument_match = match &self.arguments {
            PermitArgumentConstraint::Any => OperationAuthorizationArgumentMatch::AnyArguments,
            PermitArgumentConstraint::Exact => {
                OperationAuthorizationArgumentMatch::StructurallyEquivalent(reviewed()?)
            }
            PermitArgumentConstraint::VaryFields { fields } => {
                let constraint = OperationAuthorizationArgumentMatch::ExceptFields {
                    reviewed: reviewed()?,
                    fields: fields.clone(),
                };
                eyre::ensure!(
                    constraint.matches(request),
                    "Choose one or more existing arguments to vary"
                );
                constraint
            }
            PermitArgumentConstraint::Text { field, starts_with } => {
                let constraint = OperationAuthorizationArgumentMatch::StringField {
                    reviewed: reviewed()?,
                    field: field.clone(),
                    prefix: starts_with.clone(),
                };
                eyre::ensure!(
                    constraint.matches(request),
                    "Choose a scalar text field and a prefix matching the reviewed call"
                );
                constraint
            }
        };
        Ok(OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants: Vec::new(),
            granted_by: None,
            review_tx_id: None,
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: request.operation.clone(),
            granted_at: now,
            grant_timespan: self.valid_for.grant_timespan(),
            execution_timeout: self.timeout.duration(),
            max_uses: self.call_budget.max_uses(),
            scope,
            argument_match,
            approved_subspace_snapshot: request
                .subspace_snapshot
                .clone()
                .ok_or_else(|| eyre!("Cannot verify the action subspace"))?,
            rule_id: None,
            note: Some(format!(
                "Permitted for {} ({}, {})",
                request.origin.label(),
                self.scope.label(),
                self.valid_for.label()
            )),
        })
    }

    /// Register editors for all permit choice fields on `editor`.
    pub(crate) fn configure_editor<'a>(
        editor: ReflectedValueEditor<'a>,
        scope_context: &'a OperationAuthorizationScopeContext,
        canonical: Option<&cloud_terrastodon_execution::CanonicalOperationArguments>,
    ) -> ReflectedValueEditor<'a> {
        let has_canonical_arguments = canonical.is_some();
        let mut names: Vec<String> = canonical
            .and_then(|args| args.as_value().as_object())
            .into_iter()
            .flat_map(|object| object.iter().map(|(name, _)| name.as_str().to_owned()))
            .collect();
        names.sort();
        let can_vary = !names.is_empty();
        editor
            .with_custom::<Vec<String>>(move |ui, varying| {
                let mut changed = false;
                ui.vertical(|ui| {
                    ui.weak("Checked arguments can vary. All others must match.");
                    for name in &names {
                        let mut checked = varying.contains(name);
                        if ui.checkbox(&mut checked, name.as_str()).changed() {
                            changed = true;
                            if checked {
                                varying.push(name.clone());
                            } else {
                                varying.retain(|field| field != name);
                            }
                        }
                    }
                });
                changed
            })
            .with_enum_options::<AgentChatPermitScopeChoice>(
                None,
                Some(Box::new(move |index, _| {
                    AgentChatPermitScopeChoice::from_variant_index(index)
                        .is_some_and(|choice| choice.resolve(scope_context).is_ok())
                })),
                Some(Box::new(|index, variant| {
                    AgentChatPermitScopeChoice::from_variant_index(index).map_or_else(
                        || variant.effective_name().to_owned(),
                        |choice| choice.label().to_owned(),
                    )
                })),
            )
            .with_enum_options::<PermitArgumentConstraint>(
                None,
                Some(Box::new(move |index, _| match index {
                    2 => true,
                    3 => can_vary,
                    _ => has_canonical_arguments,
                })),
                Some(Box::new(|index, _| {
                    match index {
                        0 => "Exact arguments",
                        1 => "Vary one text field",
                        3 => "Vary selected arguments",
                        _ => "Any arguments",
                    }
                    .to_owned()
                })),
            )
            .with_enum_options::<AgentChatPermitArgumentMatchChoice>(
                None,
                Some(Box::new(move |index, _| match index {
                    1 => true,
                    2 => can_vary,
                    _ => has_canonical_arguments,
                })),
                Some(Box::new(|index, variant| {
                    AgentChatPermitArgumentMatchChoice::from_variant_index(index).map_or_else(
                        || variant.effective_name().to_owned(),
                        |choice| choice.label().to_owned(),
                    )
                })),
            )
            .with_custom::<AgentChatPermitDurationChoice>(|ui, duration| {
                let mut step = duration.step_index();
                let response = ui.add(
                    Slider::new(&mut step, 0..=AgentChatPermitDurationChoice::MAX_STEP)
                        .custom_formatter(|value, _| {
                            AgentChatPermitDurationChoice::from_step_index(value.round() as usize)
                                .label()
                                .to_owned()
                        })
                        .show_value(true),
                );
                let updated = AgentChatPermitDurationChoice::from_step_index(step);
                let changed = updated != *duration || response.changed();
                *duration = updated;
                changed
            })
            .with_enum_labels::<AgentChatExecutionTimeoutChoice>(|index, variant| {
                AgentChatExecutionTimeoutChoice::from_variant_index(index).map_or_else(
                    || variant.effective_name().to_owned(),
                    |choice| choice.label().to_owned(),
                )
            })
            .with_enum_labels::<AgentChatPermitCallBudgetChoice>(|index, variant| {
                AgentChatPermitCallBudgetChoice::from_variant_index(index).map_or_else(
                    || variant.effective_name().to_owned(),
                    |choice| choice.label().to_owned(),
                )
            })
    }

    /// Format a concise relative elapsed timestamp such as `2 days ago` or `3 hours ago`.
    pub(super) fn format_relative_elapsed(granted_at: Timestamp, now: Timestamp) -> String {
        let elapsed_secs = now.as_second().saturating_sub(granted_at.as_second());
        if elapsed_secs < 60 {
            return "just now".to_owned();
        }
        let minutes = elapsed_secs / 60;
        if minutes < 60 {
            return if minutes == 1 {
                "1 minute ago".to_owned()
            } else {
                format!("{minutes} minutes ago")
            };
        }
        let hours = minutes / 60;
        if hours < 24 {
            return if hours == 1 {
                "1 hour ago".to_owned()
            } else {
                format!("{hours} hours ago")
            };
        }
        let days = hours / 24;
        if days == 1 {
            "1 day ago".to_owned()
        } else {
            format!("{days} days ago")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use jiff::Span;
    use jiff::ToSpan;
    use std::time::Duration;

    #[test]
    fn default_duration_is_eight_hours_and_unlimited_has_no_expiry() {
        let mut draft = AgentChatPermitDraft::default();
        assert_eq!(draft.valid_for, AgentChatPermitDurationChoice::Hours8);
        assert_eq!(draft.valid_for.label(), "8 hours");
        assert_eq!(
            draft.valid_for.grant_timespan().map(Span::fieldwise),
            Some(8.hours().fieldwise())
        );
        draft.valid_for = AgentChatPermitDurationChoice::Unlimited;
        assert_eq!(draft.valid_for.label(), "Unlimited");
        assert!(draft.valid_for.grant_timespan().is_none());
    }

    #[test]
    fn builds_scoped_permits_with_timeout_budget_and_argument_match() -> Result<()> {
        let stage = "az rg list --account personal --tenant personal"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_read_only()?
            .remove(0);
        let context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-1")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let now = Timestamp::from_second(1_700_000_000)?;
        let draft = AgentChatPermitDraft {
            scope: AgentChatPermitScopeChoice::Thread,
            arguments: PermitArgumentConstraint::Exact,
            valid_for: AgentChatPermitDurationChoice::Hours8,
            timeout: AgentChatExecutionTimeoutChoice::Seconds30,
            call_budget: AgentChatPermitCallBudgetChoice::Tries3,
        };

        let permit = draft.build_permit(&stage, &context, now)?;
        assert_eq!(
            permit.scope,
            OperationAuthorizationScope::Thread("thread-1".to_owned())
        );
        assert_eq!(
            permit.grant_timespan.map(Span::fieldwise),
            Some(8.hours().fieldwise())
        );
        assert_eq!(permit.execution_timeout, Some(Duration::from_secs(30)));
        assert_eq!(permit.max_uses, Some(3));
        assert!(matches!(
            permit.argument_match,
            OperationAuthorizationArgumentMatch::StructurallyEquivalent(_)
        ));

        let once = AgentChatPermitDraft::build_once_permit(
            AgentChatExecutionTimeoutChoice::Seconds30,
            &stage,
            &context,
            now,
        )?;
        assert_eq!(
            once.scope,
            OperationAuthorizationScope::ToolCall("call-1".to_owned())
        );
        assert_eq!(once.max_uses, Some(1));
        assert_eq!(once.execution_timeout, Some(Duration::from_secs(30)));
        Ok(())
    }

    #[test]
    fn formats_relative_grant_history() -> Result<()> {
        let base = Timestamp::from_second(1_700_000_000)?;
        assert_eq!(
            AgentChatPermitDraft::format_relative_elapsed(base, base + 20.seconds()),
            "just now"
        );
        assert_eq!(
            AgentChatPermitDraft::format_relative_elapsed(base, base + 5.minutes()),
            "5 minutes ago"
        );
        assert_eq!(
            AgentChatPermitDraft::format_relative_elapsed(base, base + 3.hours()),
            "3 hours ago"
        );
        assert_eq!(
            AgentChatPermitDraft::format_relative_elapsed(base, base + 48.hours()),
            "2 days ago"
        );
        Ok(())
    }
}
