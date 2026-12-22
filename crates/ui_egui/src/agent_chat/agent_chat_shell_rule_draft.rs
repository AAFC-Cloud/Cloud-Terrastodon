use super::shell_rule_check::ShellRuleCheck;
use super::shell_rule_template_draft::ShellRuleTemplateDraft;
use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::AgentRuleRecord;
use cloud_terrastodon_shell::RuleTarget;
use cloud_terrastodon_shell::ShellRuleExpression;
use eframe::egui::Context;
use eyre::Result;
use std::sync::Arc;

pub(super) type ShellRuleProposal = (Option<AgentRuleId>, ShellRuleExpression, Option<String>);

/// In-progress user rule, shared by views of the same profile and rule ID.
#[derive(Debug, Default)]
pub(super) struct AgentChatShellRuleDraft {
    pub id: String,
    pub description: String,
    pub expression: String,
    pub target: RuleTarget,
    pub builder: ShellRuleTemplateDraft,
    pub template_check: ShellRuleCheck<ShellRuleTemplateDraft>,
    pub expression_check: ShellRuleCheck<String>,
}

impl AgentChatShellRuleDraft {
    pub fn for_revision(record: &AgentRuleRecord) -> Self {
        let current = &record.current.definition;
        Self {
            id: record.id.to_string(),
            target: current.target(),
            description: current.summary(),
            expression: current
                .shell_expression()
                .map(|source| source.as_str().to_owned())
                .unwrap_or_default(),
            ..Self::default()
        }
    }

    fn rule_id(&self) -> Result<Option<AgentRuleId>> {
        if self.id.trim().is_empty() {
            return Ok(None);
        }
        let id: AgentRuleId = self.id.trim().parse()?;
        id.require_user_id()?;
        Ok(Some(id))
    }

    /// Metadata edits do not change how the shell interprets the expression.
    /// Use the current fields when preparing a proposal, including after a retry.
    pub fn validate(&mut self, ctx: &Context) -> Option<Result<ShellRuleProposal, Arc<str>>> {
        if self.expression.trim().is_empty() {
            return None;
        }
        let id = match self.rule_id() {
            Ok(id) => id,
            Err(error) => return Some(Err(format!("{error:#}").into())),
        };
        let validation = self
            .expression_check
            .poll(ctx, &self.expression, |source| source.parse())?;
        Some(validation.map(|expression| {
            let description =
                (!self.description.trim().is_empty()).then(|| self.description.trim().to_owned());
            (id, expression, description)
        }))
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    async fn validate(draft: &mut AgentChatShellRuleDraft) -> Result<ShellRuleProposal, Arc<str>> {
        let ctx = Context::default();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(result) = draft.validate(&ctx) {
                    return result;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("validation should complete")
    }

    #[tokio::test]
    async fn only_the_current_expression_can_enable_save() {
        use super::super::shell_rule_check::STARTS;

        let ctx = Context::default();
        let mut draft = AgentChatShellRuleDraft {
            expression: "permit".into(),
            ..Default::default()
        };
        // Change the source before the UI has consumed the first answer.
        assert!(draft.validate(&ctx).is_none());
        draft.expression = "az rg list".into();
        assert!(validate(&mut draft).await.is_err());
        draft.expression = "permit --timeout 30s".into();
        assert!(draft.validate(&ctx).is_none());
        assert!(validate(&mut draft).await.is_ok());
        let previous = STARTS.get();
        draft.id = "built-in:custom".into();
        assert!(matches!(draft.validate(&ctx), Some(Err(_))));
        draft.id = "fresh-id".into();
        draft.description = " Updated ".into();
        let (id, expression, description) = draft.validate(&ctx).unwrap().unwrap();
        assert_eq!(id.unwrap().as_str(), "fresh-id");
        assert_eq!(expression.as_str(), "permit --timeout 30s");
        assert_eq!(description.as_deref(), Some("Updated"));
        assert_eq!(STARTS.get(), previous);
        draft.clear();
        assert!(draft.validate(&ctx).is_none());
    }

    #[tokio::test]
    async fn validates_user_rule_id_and_rejects_effectful_expressions() {
        let mut draft = AgentChatShellRuleDraft {
            id: "built-in:custom".to_owned(),
            description: String::new(),
            expression: "if { $request.origin | is '\"agent\"' } { permit --any-args }".to_owned(),
            ..Default::default()
        };
        assert!(validate(&mut draft).await.is_err());

        draft.id = "allow-echo".to_owned();
        draft.expression = "az rg list".to_owned();
        assert!(validate(&mut draft).await.is_err());

        draft.expression =
            r#"if { $request.operation | is '"cloud_terrastodon_shell::echo_command::EchoCommand"' } { permit --timeout 30s --any-args }"#
                .to_owned();
        draft.description = "Allow echo for 8 hours".to_owned();
        let (id, expression, description) =
            validate(&mut draft).await.expect("valid shell rule draft");
        assert_eq!(id.unwrap().as_str(), "allow-echo");
        assert!(expression.as_str().contains("permit --timeout 30s"));
        assert_eq!(description.as_deref(), Some("Allow echo for 8 hours"));
    }
}
