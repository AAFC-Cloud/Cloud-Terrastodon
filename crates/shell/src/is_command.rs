use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

#[derive(Clone, Facet)]
pub struct IsCommand {
    /// The JSON value to compare with the previous result.
    #[facet(figue::positional)]
    pub expected: String,
    /// JSON array of canonical argument names allowed to vary in an authorization comparison.
    #[facet(figue::named, default)]
    pub except_arguments: Option<String>,
}

impl IsCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.constraint(&self.expected_value()?)?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    fn expected_value(&self) -> Result<Value> {
        facet_json::from_str(&self.expected).wrap_err("reading the expected JSON value for is")
    }

    fn constraint(&self, expected: &Value) -> Result<Option<OperationAuthorizationArgumentMatch>> {
        let Some(fields) = &self.except_arguments else {
            return Ok(None);
        };
        let reviewed = canonical(expected).ok_or_else(|| eyre!("expected canonical arguments"))?;
        let constraint = OperationAuthorizationArgumentMatch::ExceptFields {
            reviewed: reviewed.clone(),
            fields: facet_json::from_str(fields)?,
        };
        eyre::ensure!(
            constraint.matches_arguments(Some(&reviewed)),
            "Choose one or more existing arguments to vary"
        );
        Ok(Some(constraint))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("is requires output from a previous command"))?;
        let expected = self.expected_value()?;
        let constraint = self.constraint(&expected)?;
        input.project_facet(|actual| {
            scope.bail_if_cancelled()?;
            let actual = peek_to_value(actual)?;
            Ok(match &constraint {
                Some(rule) => rule.matches_arguments(canonical(&actual).as_ref()),
                None => actual == expected,
            })
        })
    }
}

fn canonical(wrapper: &Value) -> Option<CanonicalOperationArguments> {
    Some(CanonicalOperationArguments::new(
        wrapper.as_object()?.get("value")?.clone(),
    ))
}

cloud_terrastodon_registry::register_agent_command!(IsCommand, ask_by_default: false, effects = []);
