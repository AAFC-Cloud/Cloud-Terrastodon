use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::ShellRuleExpression;
use eyre::Result;

/// In-progress user `ct` shell rule authored in Agent Chat Tools settings.
#[derive(Debug, Default, Clone)]
pub(super) struct AgentChatShellRuleDraft {
    pub id: String,
    pub description: String,
    pub expression: String,
}

impl AgentChatShellRuleDraft {
    /// Statically validate the draft rule ID (if supplied) and `ct` shell expression.
    pub(super) fn validate(
        &self,
    ) -> Result<(Option<AgentRuleId>, ShellRuleExpression, Option<String>)> {
        let id = if self.id.trim().is_empty() {
            None
        } else {
            let parsed: AgentRuleId = self.id.trim().parse()?;
            parsed.require_user_id()?;
            Some(parsed)
        };
        let expression: ShellRuleExpression = self.expression.parse()?;
        let description =
            (!self.description.trim().is_empty()).then(|| self.description.trim().to_owned());
        Ok((id, expression, description))
    }

    pub(super) fn clear(&mut self) {
        self.id.clear();
        self.description.clear();
        self.expression.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::AgentChatShellRuleDraft;

    #[test]
    fn validates_user_rule_id_and_rejects_effectful_expressions() {
        let mut draft = AgentChatShellRuleDraft {
            id: "built-in:custom".to_owned(),
            description: String::new(),
            expression: "if { $request.origin | is '\"agent\"' } { permit --any-args }".to_owned(),
        };
        assert!(draft.validate().is_err());

        draft.id = "allow-echo".to_owned();
        draft.expression = "az rg list".to_owned();
        assert!(draft.validate().is_err());

        draft.expression =
            r#"if { $request.operation | is '"cloud_terrastodon_shell::echo_command::EchoCommand"' } { permit --timeout 30s --any-args }"#
                .to_owned();
        draft.description = "Allow echo for 8 hours".to_owned();
        let (id, expression, description) = draft.validate().expect("valid shell rule draft");
        assert_eq!(id.unwrap().as_str(), "allow-echo");
        assert!(expression.as_str().contains("permit --timeout 30s"));
        assert_eq!(description.as_deref(), Some("Allow echo for 8 hours"));
    }
}
