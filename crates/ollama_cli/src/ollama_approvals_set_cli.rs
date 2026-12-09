use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_shell::AgentApprovalEntry;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentApprovalTarget;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Save one decision rule for future Agent Chat turns.
#[derive(Debug, Clone, Facet)]
pub struct OllamaApprovalsSetArgs {
    /// Approval target from `ct ollama approvals list`. Quote command names containing spaces.
    #[facet(figue::positional)]
    pub target: AgentApprovalTarget,
    /// The decision to use for this gate (ask, allow, or deny).
    #[facet(figue::positional)]
    pub rule: AgentApprovalRule,
}

impl OllamaApprovalsSetArgs {
    fn save(self, executor: &CloudTerrastodonExecutor) -> Result<AgentApprovalEntry> {
        let policy = executor
            .cancellation()
            .with_deferral("saving an Agent Chat approval rule", |_| {
                AgentApprovalStore::app_home().set(&self.target, self.rule)
            })?;
        Ok(AgentApprovalEntry {
            rule: policy.configured_rule(&self.target),
            target: self.target,
        })
    }

    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.save(executor)?))
    }
}

impl Operation for OllamaApprovalsSetArgs {
    type Subspace = SingleActionSubspace;
    type Output = AgentApprovalEntry;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.save(&executor) })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaApprovalsSetArgs);

cloud_terrastodon_registry::register_operation!(
    OllamaApprovalsSetArgs,
    cli {
        ask_by_default: true,
    },
);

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
