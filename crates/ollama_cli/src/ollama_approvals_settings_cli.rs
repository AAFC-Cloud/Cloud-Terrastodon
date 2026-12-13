use crate::OllamaApprovalsSettingsSubspace;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentChatSettings;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;

/// Show or update Agent Chat settings for future turns.
#[derive(Debug, Clone, Facet)]
pub struct OllamaApprovalsSettingsArgs {
    /// Maximum estimated tokens in each tool result shared with the model.
    #[facet(figue::named)]
    pub max_result_tokens: Option<usize>,
    /// Shared token allowance between model responses when the context size is unknown.
    #[facet(figue::named)]
    pub unknown_context_tokens: Option<usize>,
    /// Require approval for steps that the configured rules would allow automatically.
    #[facet(figue::named, default)]
    pub force_approval: bool,
    /// Use the configured approval rules without an override.
    #[facet(figue::named, default)]
    pub use_configured_rules: bool,
    /// Restrict Agent Chat shell execution to reads and transformations.
    #[facet(figue::named, default)]
    pub read_only: bool,
    /// Let Agent Chat propose writes subject to its command rules and approvals.
    #[facet(figue::named, default)]
    pub allow_writes: bool,
}

impl OllamaApprovalsSettingsArgs {
    fn validate_flags(&self) -> Result<()> {
        ensure!(
            !(self.force_approval && self.use_configured_rules),
            "--force-approval and --use-configured-rules are mutually exclusive"
        );
        ensure!(
            !(self.read_only && self.allow_writes),
            "--read-only and --allow-writes are mutually exclusive"
        );
        Ok(())
    }

    fn apply(self, executor: &CloudTerrastodonExecutor) -> Result<AgentChatSettings> {
        self.validate_flags()?;
        let force_approval =
            (self.force_approval || self.use_configured_rules).then_some(self.force_approval);
        let read_only = (self.read_only || self.allow_writes).then_some(self.read_only);
        let store = AgentApprovalStore::app_home();
        let policy = if self.max_result_tokens.is_none()
            && self.unknown_context_tokens.is_none()
            && force_approval.is_none()
            && read_only.is_none()
        {
            store.load()?
        } else {
            executor
                .cancellation()
                .with_deferral("saving Agent Chat settings", |_| {
                    store.update_settings(|settings| {
                        if let Some(max_result_tokens) = self.max_result_tokens {
                            settings.max_result_tokens = max_result_tokens;
                        }
                        if let Some(unknown_context_tokens) = self.unknown_context_tokens {
                            settings.unknown_context_tokens = unknown_context_tokens;
                        }
                        if let Some(force_approval) = force_approval {
                            settings.force_approval = force_approval;
                        }
                        if let Some(read_only) = read_only {
                            settings.read_only = read_only;
                        }
                    })
                })?
        };
        Ok(policy.settings)
    }

    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.apply(executor)?))
    }
}

impl Operation for OllamaApprovalsSettingsArgs {
    type Subspace = OllamaApprovalsSettingsSubspace;
    type Output = AgentChatSettings;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        if self.max_result_tokens.is_none()
            && self.unknown_context_tokens.is_none()
            && !self.force_approval
            && !self.use_configured_rules
            && !self.read_only
            && !self.allow_writes
        {
            OllamaApprovalsSettingsSubspace::Show
        } else {
            OllamaApprovalsSettingsSubspace::Update
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            OllamaApprovalsSettingsSubspace::Show => ActionSubspaceSpec::leaf(&[Effect::Read]),
            OllamaApprovalsSettingsSubspace::Update => {
                ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
            }
        }
    }

    fn validate(&self) -> Result<(), Self::Error> {
        self.validate_flags()
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.apply(&executor) })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaApprovalsSettingsArgs);

cloud_terrastodon_registry::register_operation!(
    OllamaApprovalsSettingsArgs,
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
    fn settings_flags_identify_independent_updates() -> Result<()> {
        let config = figue::builder::<OllamaArgs>()?
            .cli(|cli| {
                cli.args([
                    "approvals",
                    "settings",
                    "--max-result-tokens",
                    "0",
                    "--unknown-context-tokens",
                    "2048",
                    "--force-approval",
                ])
                .strict()
            })
            .build();
        let parsed = figue::Driver::new(config).run().into_result()?.value;
        let OllamaCommand::Approvals(approvals) = parsed.command else {
            panic!("expected approvals command");
        };
        let OllamaApprovalsCommand::Settings(args) = approvals.command else {
            panic!("expected approval settings");
        };
        assert_eq!(args.max_result_tokens, Some(0));
        assert_eq!(args.unknown_context_tokens, Some(2048));
        assert!(args.force_approval);
        assert!(!args.use_configured_rules);
        Ok(())
    }
}
