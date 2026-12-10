use super::agent_chat_permit_scope_choice::AgentChatPermitScopeChoice;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentShellStage;
use eframe::egui::CollapsingHeader;
use eframe::egui::ComboBox;
use eframe::egui::Slider;
use eframe::egui::Ui;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use jiff::Span;
use jiff::Timestamp;
use jiff::ToSpan;
use std::collections::BTreeMap;
use std::time::Duration;

/// Inline permit configuration controls for one pending Agent Chat stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct AgentChatPermitDraft {
    pub scope: AgentChatPermitScopeChoice,
    /// Discrete grant duration slider step (`0..=6`, defaulting to `2` = 8 hours, up to `6` = Unlimited).
    pub timespan_step: usize,
    /// Optional per-execution timeout in seconds.
    pub execution_timeout_secs: Option<u64>,
    /// Optional call-count cap (`None` = unlimited).
    pub max_uses: Option<u64>,
    /// Match any arguments instead of requiring structural equivalence.
    pub any_arguments: bool,
    /// Selected presentation choice index per argument slot path (defaults to index 0, preferring alias).
    pub presentation_choices: BTreeMap<String, usize>,
}

impl Default for AgentChatPermitDraft {
    fn default() -> Self {
        Self {
            scope: AgentChatPermitScopeChoice::Thread,
            timespan_step: Self::DEFAULT_TIMESPAN_STEP,
            execution_timeout_secs: None,
            max_uses: None,
            any_arguments: false,
            presentation_choices: BTreeMap::new(),
        }
    }
}

impl AgentChatPermitDraft {
    /// Default slider position corresponding to an 8-hour grant.
    pub(super) const DEFAULT_TIMESPAN_STEP: usize = 2;
    pub(super) const MAX_TIMESPAN_STEP: usize = 6;

    pub(super) const TIMEOUT_PRESETS: [(Option<u64>, &str); 6] = [
        (None, "Default"),
        (Some(15), "15s"),
        (Some(30), "30s"),
        (Some(60), "1m"),
        (Some(300), "5m"),
        (Some(900), "15m"),
    ];

    pub(super) const MAX_USES_PRESETS: [(Option<u64>, &str); 5] = [
        (Some(1), "1 try"),
        (Some(3), "3 tries"),
        (Some(10), "10 tries"),
        (Some(25), "25 tries"),
        (None, "Unlimited"),
    ];

    /// Construct a draft initialized with safe defaults for `scope_context`.
    pub(super) fn for_context(scope_context: &OperationAuthorizationScopeContext) -> Self {
        let scope = if scope_context.thread_id.is_some() {
            AgentChatPermitScopeChoice::Thread
        } else if scope_context.turn_id.is_some() {
            AgentChatPermitScopeChoice::Turn
        } else if scope_context.tool_call_id.is_some() {
            AgentChatPermitScopeChoice::ToolCall
        } else {
            AgentChatPermitScopeChoice::Global
        };
        Self {
            scope,
            ..Self::default()
        }
    }

    pub(super) fn timespan_label(step: usize) -> &'static str {
        match step {
            0 => "15 minutes",
            1 => "1 hour",
            2 => "8 hours",
            3 => "24 hours",
            4 => "7 days",
            5 => "30 days",
            _ => "Unlimited",
        }
    }

    pub(super) fn grant_timespan(&self) -> Option<Span> {
        match self.timespan_step {
            0 => Some(15.minutes()),
            1 => Some(1.hour()),
            2 => Some(8.hours()),
            3 => Some(24.hours()),
            4 => Some(7.days()),
            5 => Some(30.days()),
            _ => None,
        }
    }

    pub(super) fn execution_timeout(&self) -> Option<Duration> {
        self.execution_timeout_secs
            .filter(|secs| *secs > 0)
            .map(Duration::from_secs)
    }

    pub(super) fn timeout_label(&self) -> String {
        match self.execution_timeout_secs {
            None | Some(0) => "Default".to_owned(),
            Some(secs) if secs % 60 == 0 => format!("{}m", secs / 60),
            Some(secs) => format!("{secs}s"),
        }
    }

    pub(super) fn max_uses_label(&self) -> String {
        match self.max_uses {
            None => "Unlimited".to_owned(),
            Some(1) => "1 try".to_owned(),
            Some(count) => format!("{count} tries"),
        }
    }

    /// Build a one-shot permit bound to the current tool call, preserving any selected timeout.
    pub(super) fn build_once_permit(
        &self,
        stage: &AgentShellStage,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<OperationAuthorizationPermitDetails> {
        let scope = if scope_context.tool_call_id.is_some() {
            AgentChatPermitScopeChoice::ToolCall.resolve(scope_context)?
        } else if scope_context.turn_id.is_some() {
            AgentChatPermitScopeChoice::Turn.resolve(scope_context)?
        } else if scope_context.thread_id.is_some() {
            AgentChatPermitScopeChoice::Thread.resolve(scope_context)?
        } else {
            AgentChatPermitScopeChoice::Global.resolve(scope_context)?
        };
        let argument_match = match &stage.canonical_arguments {
            Some(canonical) => {
                OperationAuthorizationArgumentMatch::StructurallyEquivalent(canonical.clone())
            }
            None => OperationAuthorizationArgumentMatch::AnyArguments,
        };
        Ok(OperationAuthorizationPermitDetails {
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: stage.operation_name.clone(),
            granted_at: now,
            grant_timespan: None,
            execution_timeout: self.execution_timeout(),
            max_uses: Some(1),
            scope,
            argument_match,
            approved_subspace_snapshot: stage.subspace_snapshot(),
            rule_id: None,
            note: Some("Permitted once in Agent Chat".to_owned()),
        })
    }

    /// Build a permit using all customized inline controls (scope, timespan, timeout, call budget, arguments).
    pub(super) fn build_permit(
        &self,
        stage: &AgentShellStage,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<OperationAuthorizationPermitDetails> {
        if let Some(limit) = self.max_uses {
            ensure!(limit > 0, "call budget must be at least 1");
        }
        let scope = self.scope.resolve(scope_context)?;
        let argument_match = if self.any_arguments {
            OperationAuthorizationArgumentMatch::AnyArguments
        } else {
            let canonical = stage.canonical_arguments.clone().ok_or_else(|| {
                eyre!(
                    "canonical arguments are unavailable for `{}`",
                    stage.command
                )
            })?;
            OperationAuthorizationArgumentMatch::StructurallyEquivalent(canonical)
        };
        Ok(OperationAuthorizationPermitDetails {
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: stage.operation_name.clone(),
            granted_at: now,
            grant_timespan: self.grant_timespan(),
            execution_timeout: self.execution_timeout(),
            max_uses: self.max_uses,
            scope,
            argument_match,
            approved_subspace_snapshot: stage.subspace_snapshot(),
            rule_id: None,
            note: Some(format!(
                "Permitted in Agent Chat ({}, {})",
                self.scope.label(),
                Self::timespan_label(self.timespan_step)
            )),
        })
    }

    /// Render the collapsible inline permit option controls (scope, arguments, duration, timeout, budget).
    pub(super) fn show_options(
        &mut self,
        ui: &mut Ui,
        id_salt: &str,
        scope_context: &OperationAuthorizationScopeContext,
    ) {
        CollapsingHeader::new("Permit options")
            .id_salt(("permit-options", id_salt))
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Scope");
                    ComboBox::from_id_salt("permit-scope")
                        .selected_text(self.scope.label())
                        .show_ui(ui, |ui| {
                            for choice in AgentChatPermitScopeChoice::ALL {
                                let available = choice.resolve(scope_context).is_ok();
                                ui.add_enabled_ui(available, |ui| {
                                    ui.selectable_value(&mut self.scope, choice, choice.label());
                                });
                            }
                        });

                    ui.label("Arguments");
                    let args_label = if self.any_arguments {
                        "Any arguments"
                    } else {
                        "Equivalent arguments"
                    };
                    ComboBox::from_id_salt("permit-arg-match")
                        .selected_text(args_label)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.any_arguments,
                                false,
                                "Equivalent arguments",
                            );
                            ui.selectable_value(&mut self.any_arguments, true, "Any arguments");
                        });
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label("Valid for");
                    ui.add(
                        Slider::new(&mut self.timespan_step, 0..=Self::MAX_TIMESPAN_STEP)
                            .custom_formatter(|value, _| {
                                Self::timespan_label(value.round() as usize).to_owned()
                            })
                            .show_value(true),
                    );
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label("Timeout");
                    ComboBox::from_id_salt("permit-timeout")
                        .selected_text(self.timeout_label())
                        .show_ui(ui, |ui| {
                            for (value, label) in Self::TIMEOUT_PRESETS {
                                ui.selectable_value(&mut self.execution_timeout_secs, value, label);
                            }
                        });

                    ui.label("Call budget");
                    ComboBox::from_id_salt("permit-max-uses")
                        .selected_text(self.max_uses_label())
                        .show_ui(ui, |ui| {
                            for (value, label) in Self::MAX_USES_PRESETS {
                                ui.selectable_value(&mut self.max_uses, value, label);
                            }
                        });
                });
            });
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

    #[test]
    fn default_timespan_is_eight_hours_and_slider_reaches_unlimited() {
        let mut draft = AgentChatPermitDraft::default();
        assert_eq!(
            AgentChatPermitDraft::timespan_label(draft.timespan_step),
            "8 hours"
        );
        assert_eq!(
            draft.grant_timespan().map(Span::fieldwise),
            Some(8.hours().fieldwise())
        );
        draft.timespan_step = AgentChatPermitDraft::MAX_TIMESPAN_STEP;
        assert_eq!(
            AgentChatPermitDraft::timespan_label(draft.timespan_step),
            "Unlimited"
        );
        assert!(draft.grant_timespan().is_none());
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
            timespan_step: 2,
            execution_timeout_secs: Some(30),
            max_uses: Some(3),
            any_arguments: false,
            presentation_choices: BTreeMap::new(),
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

        let once = draft.build_once_permit(&stage, &context, now)?;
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
