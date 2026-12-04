use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

#[derive(Facet)]
pub struct StandaloneShellVariableShowArgs {
    /// Variable name.
    #[facet(figue::positional)]
    pub name: String,
}

impl StandaloneShellVariableShowArgs {
    pub(crate) fn invoke(self, variables: Option<&ShellVariables>) -> Result<CliOutput> {
        let variables = variables.ok_or_else(|| eyre!("This command needs a shell workspace"))?;
        variables
            .get(&self.name)
            .map(CliOutput::clone_value)
            .ok_or_else(|| eyre!("Variable {:?} does not exist", self.name))
    }
}

cloud_terrastodon_registry::register_agent_command!(
    StandaloneShellVariableShowArgs,
    ask_by_default: false,
    effects = [Read],
);
