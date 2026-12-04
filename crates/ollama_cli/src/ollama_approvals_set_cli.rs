use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_shell::AgentApprovalEntry;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentApprovalTarget;
use eyre::Result;
use facet::Facet;

/// Save one decision rule for future Agent Chat turns.
#[derive(Debug, Facet)]
pub struct OllamaApprovalsSetArgs {
    /// Approval target from `ct ollama approvals list`. Quote command names containing spaces.
    #[facet(figue::positional)]
    pub target: AgentApprovalTarget,
    /// The decision to use for this gate (ask, allow, or deny).
    #[facet(figue::positional)]
    pub rule: AgentApprovalRule,
}

impl OllamaApprovalsSetArgs {
    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let policy = executor
            .cancellation()
            .with_deferral("saving an Agent Chat approval rule", |_| {
                AgentApprovalStore::app_home().set(&self.target, self.rule)
            })?;
        Ok(CliOutput::facet(AgentApprovalEntry {
            rule: policy.configured_rule(&self.target),
            target: self.target,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OllamaApprovalsCommand;
    use crate::OllamaArgs;
    use crate::OllamaCommand;

    #[test]
    fn parses_approval_targets_and_rules_from_the_cli() -> Result<()> {
        for (spelling, target, rule) in [
            ("az resource-group list", "azure resource-group list", "ask"),
            ("shell_execute", "shell_execute", "allow"),
            ("tool-result-sharing", "tool-result-sharing", "deny"),
        ] {
            let config = figue::builder::<OllamaArgs>()?
                .cli(|cli| cli.args(["approvals", "set", spelling, rule]).strict())
                .build();
            let parsed = figue::Driver::new(config).run().into_result()?.value;
            let OllamaCommand::Approvals(approvals) = parsed.command else {
                panic!("expected approval settings");
            };
            let OllamaApprovalsCommand::Set(args) = approvals.command else {
                panic!("expected a decision update");
            };
            assert_eq!(args.target.name(), target);
            assert_eq!(args.rule, rule.parse()?);
        }
        Ok(())
    }
}
