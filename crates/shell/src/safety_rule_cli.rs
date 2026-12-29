use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::CommandProfileId;
use crate::SafetyRuleAddArgs;
use crate::SafetyRuleConvertArgs;
use crate::SafetyRuleListArgs;
use crate::SafetyRuleReviewArgs;
use crate::SafetyRuleShowArgs;
use crate::SafetyRuleTemplateArgs;
use crate::SafetyRuleTestArgs;
use crate::ShellRuleExpression;
use crate::StructuredRuleConversion;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Manage a profile's rules for command execution and disclosure to models.
#[derive(Debug, Facet)]
pub struct SafetyRuleArgs {
    #[facet(figue::subcommand)]
    pub command: SafetyRuleCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum SafetyRuleCommand {
    /// List shipped and user rules with review states.
    List(SafetyRuleListArgs),
    /// Inspect a specific rule and its active revision.
    Show(SafetyRuleShowArgs),
    /// Generate an editable shell rule for read-only or account-scoped access.
    Template(SafetyRuleTemplateArgs),
    /// Convert rule source and structured JSON without enabling or saving anything.
    Convert(SafetyRuleConvertArgs),
    /// Propose a command rule for review.
    Add(SafetyRuleAddArgs),
    /// Decide whether a rule revision is enabled.
    Review(SafetyRuleReviewArgs),
    /// Explain execution rule matches for a command, optionally including a proposed rule.
    Test(SafetyRuleTestArgs),
}

impl SafetyRuleArgs {
    /// An explicitly named profile takes precedence over the workspace selection.
    pub(crate) fn inherit_profile(&mut self, selected: &CommandProfileId) {
        let profile = match &mut self.command {
            SafetyRuleCommand::List(args) => &mut args.profile,
            SafetyRuleCommand::Show(args) => &mut args.profile,
            SafetyRuleCommand::Add(args) => &mut args.profile,
            SafetyRuleCommand::Review(args) => &mut args.profile,
            SafetyRuleCommand::Test(args) => &mut args.profile,
            SafetyRuleCommand::Template(_) | SafetyRuleCommand::Convert(_) => return,
        };
        profile.get_or_insert_with(|| selected.clone());
    }

    pub fn invoke(self, scope: &CancellationScope) -> Result<CliOutput> {
        self.invoke_with_store(
            scope,
            &AgentApprovalStore::app_home(),
            ExecutionOrigin::User,
        )
    }

    pub(crate) fn invoke_with_store(
        self,
        scope: &CancellationScope,
        store: &AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        match self.command {
            SafetyRuleCommand::List(args) => args.invoke_with_store(store),
            SafetyRuleCommand::Show(args) => args.invoke(store),
            SafetyRuleCommand::Template(args) => args.invoke(),
            SafetyRuleCommand::Convert(args) => args.invoke(),
            SafetyRuleCommand::Add(args) => args.invoke_with_store(scope, store, origin),
            SafetyRuleCommand::Review(args) => {
                ensure!(
                    origin == ExecutionOrigin::User,
                    "reviewing a rule requires the user"
                );
                args.invoke_with_store(scope, store)
            }
            SafetyRuleCommand::Test(args) => args.invoke_with_store(store),
        }
    }

    pub(crate) fn prepare(
        &self,
        rule_change: &mut Option<ShellRuleExpression>,
    ) -> Result<&'static AgentShellCommand> {
        match &self.command {
            SafetyRuleCommand::List(args) => AgentShellCommand::for_args(args),
            SafetyRuleCommand::Show(args) => AgentShellCommand::for_args(args),
            SafetyRuleCommand::Template(args) => AgentShellCommand::for_args(args),
            SafetyRuleCommand::Convert(args) => AgentShellCommand::for_args(args),
            SafetyRuleCommand::Add(args) => args.prepare(rule_change),
            SafetyRuleCommand::Review(_) => {
                bail!(
                    "run ct safety rule review in the CLI or review the rule in Rules & Profiles"
                );
            }
            SafetyRuleCommand::Test(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) fn static_source_shape(&self) -> ShellPipelineShape {
        ShellPipelineShape::reflected(match &self.command {
            SafetyRuleCommand::List(args) => args.static_source_shape(),
            SafetyRuleCommand::Show(args) => args.static_source_shape(),
            SafetyRuleCommand::Template(_) => ShellRuleExpression::SHAPE,
            SafetyRuleCommand::Convert(_) => StructuredRuleConversion::SHAPE,
            SafetyRuleCommand::Add(args) => args.static_source_shape(),
            SafetyRuleCommand::Review(args) => args.static_source_shape(),
            SafetyRuleCommand::Test(args) => args.static_source_shape(),
        })
    }
}
