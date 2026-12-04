use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_shell::AgentApprovalStore;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Show or update Agent Chat settings for future turns.
#[derive(Debug, Facet)]
pub struct OllamaApprovalsSettingsArgs {
    /// Maximum JSON bytes in each tool result shared with the model.
    #[facet(figue::named)]
    pub max_result_bytes: Option<usize>,
    /// Total result JSON bytes between model responses when the context size is unknown.
    #[facet(figue::named)]
    pub unknown_context_bytes: Option<usize>,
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
    pub fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        ensure!(
            !(self.force_approval && self.use_configured_rules),
            "--force-approval and --use-configured-rules are mutually exclusive"
        );
        let force_approval =
            (self.force_approval || self.use_configured_rules).then_some(self.force_approval);
        ensure!(
            !(self.read_only && self.allow_writes),
            "--read-only and --allow-writes are mutually exclusive"
        );
        let read_only = (self.read_only || self.allow_writes).then_some(self.read_only);
        let store = AgentApprovalStore::app_home();
        let policy = if self.max_result_bytes.is_none()
            && self.unknown_context_bytes.is_none()
            && force_approval.is_none()
            && read_only.is_none()
        {
            store.load()?
        } else {
            executor
                .cancellation()
                .with_deferral("saving Agent Chat settings", |_| {
                    store.update_settings(|settings| {
                        if let Some(max_result_bytes) = self.max_result_bytes {
                            settings.max_result_bytes = max_result_bytes;
                        }
                        if let Some(unknown_context_bytes) = self.unknown_context_bytes {
                            settings.unknown_context_bytes = unknown_context_bytes;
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
        Ok(CliOutput::facet(policy.settings))
    }
}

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
                    "--max-result-bytes",
                    "0",
                    "--unknown-context-bytes",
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
        assert_eq!(args.max_result_bytes, Some(0));
        assert_eq!(args.unknown_context_bytes, Some(2048));
        assert!(args.force_approval);
        assert!(!args.use_configured_rules);
        Ok(())
    }
}
