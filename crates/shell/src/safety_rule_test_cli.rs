use crate::AgentApprovalStore;
use crate::AgentShellStageEvaluation;
use crate::CloudTerrastodonShellExpression;
use crate::CommandProfileId;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellRuleExpression;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Explain execution rule matches for a command, optionally including a proposed rule.
#[derive(Debug, Facet)]
pub struct SafetyRuleTestArgs {
    /// Profile to test. Defaults to the current notebook, chat or workspace profile.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
    /// Include this validated proposal without writing it to the rule catalog.
    #[facet(figue::named)]
    pub preview_rule: Option<ShellRuleExpression>,
    /// Pass command arguments after `--`, or pass a whole pipeline as one quoted argument.
    #[facet(figue::positional, figue::label = "COMMAND")]
    pub arguments: Vec<String>,
}

impl SafetyRuleTestArgs {
    /// Render a shell command that tests the supplied expression as a single argument.
    pub fn test_expression_command(expression: &str) -> String {
        format!(
            "safety rule test -- {}",
            ShellTokenStream::quote_argument(expression)
        )
    }

    pub fn invoke(self) -> Result<CliOutput> {
        self.invoke_with_store(&AgentApprovalStore::app_home())
    }

    pub(crate) fn invoke_with_store(self, store: &AgentApprovalStore) -> Result<CliOutput> {
        let expression = match self.arguments.as_slice() {
            [expression] => expression.parse()?,
            _ => CloudTerrastodonShellExpression::from_args(self.arguments)?,
        };
        let mut policy = store.load()?;
        if let Some(profile) = self.profile {
            policy.select_profile(&profile)?;
        }
        if let Some(proposal) = self.preview_rule {
            policy = policy.with_proposed_rule(proposal)?;
        }
        Ok(CliOutput::facet(expression.approval_evaluations(&policy)?))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<AgentShellStageEvaluation>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(SafetyRuleTestArgs);
cloud_terrastodon_registry::register_agent_command!(SafetyRuleTestArgs, effects = [Read]);
crate::register_shell_command_context!(
    SafetyRuleTestArgs,
    ShellCommandContextRequirement::new::<SafetyRuleTestArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement,
        ])
        .with_rule_management(true),
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SafetyArgs;
    use crate::SafetyCommand;
    use crate::SafetyRuleAddArgs;
    use crate::SafetyRuleCommand;

    #[test]
    fn parses_preview_rule_and_add_expression_via_figue() -> Result<()> {
        let parsed: SafetyRuleTestArgs = figue::from_slice(&[
            "--preview-rule",
            "if { $request | is Execution } { permit }",
            "--",
            "echo",
            "hi",
        ])
        .into_result()?
        .get();
        assert_eq!(
            parsed
                .preview_rule
                .as_ref()
                .map(ShellRuleExpression::as_str),
            Some("if { $request | is Execution } { permit }")
        );
        assert_eq!(parsed.arguments, vec!["echo", "hi"]);

        let nested: SafetyArgs = figue::from_slice(&[
            "rule",
            "test",
            "--preview-rule",
            "if { $request | is Execution } { permit }",
            "--",
            "echo",
            "hi",
        ])
        .into_result()?
        .get();
        let SafetyCommand::Rule(rule) = nested.command else {
            eyre::bail!("expected rule subcommand");
        };
        let SafetyRuleCommand::Test(test_args) = rule.command else {
            eyre::bail!("expected test subcommand");
        };
        assert_eq!(
            test_args
                .preview_rule
                .as_ref()
                .map(ShellRuleExpression::as_str),
            Some("if { $request | is Execution } { permit }")
        );

        let add: SafetyRuleAddArgs =
            figue::from_slice(&["--expression", "if { $request | is Execution } { permit }"])
                .into_result()?
                .get();
        assert_eq!(
            add.expression.as_ref().map(ShellRuleExpression::as_str),
            Some("if { $request | is Execution } { permit }")
        );

        let invalid = figue::from_slice::<SafetyRuleTestArgs>(&[
            "--preview-rule",
            "if { ... } { permit }",
            "--",
            "echo",
            "hi",
        ])
        .into_result()
        .expect_err("invalid preview rule must fail CLI parsing");
        let rendered = format!("{invalid}");
        assert!(!rendered.contains("missing field"), "{rendered}");
        assert!(
            rendered.contains("validating shell rule expression"),
            "{rendered}"
        );

        let expr: CloudTerrastodonShellExpression =
            "safety rule test --preview-rule 'if { $request | is Execution } { permit }' -- echo hi"
                .parse()?;
        assert_eq!(expr.single_stage()?.command, "safety rule test");
        Ok(())
    }
}
