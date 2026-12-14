use crate::AgentShellCommand;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;

#[derive(Clone, Facet)]
pub struct VariableSetCommand {
    /// Workspace variable name.
    #[facet(figue::positional)]
    pub name: String,
    /// A JSON value. Omit it to store the preceding pipeline's typed result.
    #[facet(figue::positional)]
    pub json: Option<String>,
}

impl VariableSetCommand {
    pub(crate) fn validate_input(&self, has_input: bool) -> Result<()> {
        ensure!(
            self.json.is_some() || has_input,
            "var set requires a value or pipeline input"
        );
        Ok(())
    }

    fn explicit_value(&self) -> Result<Option<Value>> {
        self.json
            .as_deref()
            .map(|json| facet_json::from_str(json).wrap_err("reading the variable's JSON value"))
            .transpose()
    }

    pub(crate) fn prepare(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            executor.origin() == ExecutionOrigin::User
                || (executor.scope_context().thread_id.is_some()
                    && executor.scope_context().tool_call_id.is_some()),
            "var set requires a private chat or human workspace"
        );
        ShellVariables::validate_name(&self.name)?;
        self.explicit_value()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        variables: Option<&mut ShellVariables>,
    ) -> Result<CliOutput> {
        let variables =
            variables.ok_or_else(|| eyre!("var set requires a writable shell workspace"))?;
        let output = self
            .explicit_value()?
            .map(CliOutput::facet)
            .or(input)
            .ok_or_else(|| eyre!("var set requires a value or pipeline input"))?;
        variables.set(&self.name, output.clone_value())?;
        Ok(output)
    }
}

cloud_terrastodon_registry::register_thing!(VariableSetCommand);
cloud_terrastodon_registry::register_agent_command!(
    VariableSetCommand,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    VariableSetCommand,
    ShellCommandContextRequirement::new::<VariableSetCommand>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleEvaluation,
        ])
        .with_local_rule_evaluation(true),
);
