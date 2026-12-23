use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::SafetyProfileCreateArgs;
use crate::SafetyProfileListArgs;
use crate::SafetyProfileShowArgs;
use crate::SafetyProfileUseArgs;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Manage named execution and disclosure rules for notebooks and chats.
#[derive(Debug, Facet)]
pub struct SafetyProfileArgs {
    #[facet(figue::subcommand)]
    pub command: SafetyProfileCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum SafetyProfileCommand {
    /// List available profiles and the active selection.
    List(SafetyProfileListArgs),
    /// Inspect a profile's revisions and associated notebooks.
    Show(SafetyProfileShowArgs),
    /// Create a profile or fork another profile with --from.
    Create(SafetyProfileCreateArgs),
    /// Set the default for notebooks and chats following the active profile.
    Use(SafetyProfileUseArgs),
}

impl SafetyProfileArgs {
    pub(crate) fn invoke(
        self,
        scope: &CancellationScope,
        store: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        ensure!(
            origin == ExecutionOrigin::User
                || matches!(
                    self.command,
                    SafetyProfileCommand::List(_) | SafetyProfileCommand::Show(_)
                ),
            "Only a user can create or activate rule profiles"
        );
        match self.command {
            SafetyProfileCommand::List(args) => args.invoke(store),
            SafetyProfileCommand::Show(args) => args.invoke(store),
            SafetyProfileCommand::Create(args) => args.invoke(store, scope),
            SafetyProfileCommand::Use(args) => args.invoke(store, scope),
        }
    }

    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            SafetyProfileCommand::List(args) => AgentShellCommand::for_args(args),
            SafetyProfileCommand::Show(args) => AgentShellCommand::for_args(args),
            SafetyProfileCommand::Create(_) | SafetyProfileCommand::Use(_) => {
                bail!("Manage profiles in Rules & Profiles or from the standalone CLI");
            }
        }
    }

    pub(crate) fn static_source_shape(&self) -> ShellPipelineShape {
        ShellPipelineShape::reflected(match &self.command {
            SafetyProfileCommand::List(args) => args.static_source_shape(),
            SafetyProfileCommand::Show(args) => args.static_source_shape(),
            SafetyProfileCommand::Create(args) => args.static_source_shape(),
            SafetyProfileCommand::Use(args) => args.static_source_shape(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalRule;
    use crate::AgentProfileDetails;
    use crate::AgentShellStageEvaluation;
    use crate::CommandProfileId;
    use crate::NotebookEventKind;
    use crate::NotebookId;
    use crate::SafetyArgs;
    use crate::ShellRuleExpression;
    use crate::ShellVariables;
    use crate::shell_children::ShellChildren;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_execution::ExecutionOrigin::User;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn profile_commands_share_templates_and_respect_the_session_selection() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let id = CommandProfileId::new("restricted")?;
        let notebooks = store.notebook_store();
        let follows = notebooks.create("Follow default", User)?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                variables.rule_profile = id.clone();
                let invoke = async |arguments: &[&str]| {
                    figue::from_slice::<SafetyArgs>(arguments)
                        .into_result()?
                        .get()
                        .invoke_in_workspace(
                            &executor,
                            &store,
                            Some(&variables),
                            ShellChildren::Leaf,
                        )
                        .await
                };
                invoke(&["profile", "create", "restricted"]).await?;
                let pinned =
                    notebooks.create_with_profile(NotebookId::new(), "Pinned", User, id.clone())?;
                let template = invoke(&[
                    "rule",
                    "template",
                    "deny-account",
                    "--account",
                    "sample",
                    "--tenant",
                    "synthetic",
                ])
                .await?;
                let definition = template
                    .peek_facet()
                    .unwrap()
                    .get::<ShellRuleExpression>()?
                    .diagnostic_definition();
                invoke(&[
                    "rule",
                    "add",
                    "--id",
                    "blocked",
                    "--expression",
                    &definition,
                ])
                .await?;
                invoke(&[
                    "rule",
                    "review",
                    "blocked",
                    "--revision",
                    "1",
                    "--decision",
                    "enable",
                ])
                .await?;
                let show = async || {
                    let out = invoke(&["profile", "show", "restricted"]).await?;
                    eyre::Ok(
                        out.peek_facet()
                            .unwrap()
                            .get::<AgentProfileDetails>()?
                            .clone(),
                    )
                };
                let details = show().await?;
                assert!(!details.profile.active);
                assert_eq!(details.notebooks.len(), 1);
                assert_eq!(details.notebooks[0].id, pinned.id);
                let rule = details
                    .rules
                    .iter()
                    .find(|r| r.id.as_str() == "blocked")
                    .unwrap();
                assert!(
                    rule.active()
                        .unwrap()
                        .definition
                        .shell_expression()
                        .is_some()
                );
                assert!(
                    invoke(&["rule", "show", "blocked", "--profile", "default"])
                        .await
                        .is_err()
                );
                invoke(&[
                    "rule",
                    "add",
                    "--id",
                    "block-echo",
                    "--command",
                    "echo",
                    "--action",
                    "deny",
                ])
                .await?;
                invoke(&[
                    "rule",
                    "review",
                    "block-echo",
                    "--revision",
                    "1",
                    "--decision",
                    "enable",
                ])
                .await?;
                for (options, expected) in [
                    (
                        vec!["rule", "test", "--", "echo synthetic"],
                        AgentApprovalRule::Deny,
                    ),
                    (
                        vec![
                            "rule",
                            "test",
                            "--profile",
                            "default",
                            "--",
                            "echo synthetic",
                        ],
                        AgentApprovalRule::Ask,
                    ),
                ] {
                    let out = invoke(&options).await?;
                    let stages = out
                        .peek_facet()
                        .unwrap()
                        .get::<Vec<AgentShellStageEvaluation>>()?;
                    assert_eq!(stages[0].evaluation.effective_rule, expected);
                }
                assert_eq!(store.load()?.active_profile_id(), &CommandProfileId::base());
                invoke(&["profile", "use", "restricted"]).await?;
                assert_eq!(show().await?.notebooks.len(), 2);
                notebooks.append_event(
                    pinned.id,
                    User,
                    NotebookEventKind::RuleProfileSelected {
                        profile_id: CommandProfileId::base(),
                    },
                )?;
                let details = show().await?;
                assert!(details.profile.active);
                assert_eq!(details.notebooks.len(), 1);
                assert_eq!(details.notebooks[0].id, follows.id);
                eyre::Ok(())
            })
            .await
    }
}
