use crate::AgentApprovalStore;
use crate::AgentRuleRecord;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List shipped and user rules with their revisions and review states.
#[derive(Debug, Facet)]
pub struct AgentRuleListArgs {}

impl AgentRuleListArgs {
    pub fn invoke(self) -> Result<CliOutput> {
        self.invoke_with_store(&AgentApprovalStore::app_home())
    }

    pub(crate) fn invoke_with_store(self, store: &AgentApprovalStore) -> Result<CliOutput> {
        let policy = store.load()?;
        Ok(CliOutput::facet(policy.rule_records().to_vec()))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<AgentRuleRecord>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(AgentRuleListArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRuleListArgs, ask_by_default: true, effects = [Read]);
crate::register_shell_command_context!(
    AgentRuleListArgs,
    ShellCommandContextRequirement::new::<AgentRuleListArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement,
        ])
        .with_rule_management(true),
);
