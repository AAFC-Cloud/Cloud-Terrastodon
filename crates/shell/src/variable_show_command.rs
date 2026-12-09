use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Clone, Facet)]
pub struct VariableShowCommand {
    /// Variable name.
    #[facet(figue::positional)]
    pub name: String,
}

impl VariableShowCommand {
    pub(crate) fn invoke(self, variables: Option<&ShellVariables>) -> Result<CliOutput> {
        let variables = variables.ok_or_else(|| eyre!("This command needs a shell workspace"))?;
        variables
            .get(&self.name)
            .map(CliOutput::clone_value)
            .ok_or_else(|| eyre!("Variable {:?} does not exist", self.name))
    }
}

cloud_terrastodon_registry::register_thing!(VariableShowCommand);
cloud_terrastodon_registry::register_agent_command!(
    VariableShowCommand,
    ask_by_default: false,
    effects = [Read],
);
crate::register_shell_command_context!(
    VariableShowCommand,
    ShellCommandContextRequirement::new::<VariableShowCommand>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleEvaluation,
        ])
        .with_local_rule_evaluation(true),
);
