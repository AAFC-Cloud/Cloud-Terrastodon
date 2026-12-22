use crate::AgentShellCommand;
use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::ShellPipelineShape;
use crate::shell_decoded_value::ShellDecodedValue;
use crate::shell_token_stream::ShellTokenStream;
use crate::shell_variable_reference::ShellVariableReference;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_registry::PureFunction;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Call a registered, pure function that borrows the preceding value.
#[derive(Clone, Facet)]
pub struct CallCommand {
    /// Function label on the input type. Quote labels containing spaces.
    #[facet(figue::positional)]
    pub name: String,
}

impl PipelinePlanner for CallCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        ensure!(
            input.is_present(),
            "call requires a value from a previous command"
        );
        let output_shape = match input.into_known_shape() {
            Some(shape) => {
                let receiver = shape.source_shape().ok_or_else(|| {
                    eyre!("call requires a single reflected value with a registered input type")
                })?;
                let function = PureFunction::resolve_method(receiver, &self.name)?;
                Some(ShellPipelineShape::reflected(function.output_shape))
            }
            None => {
                ensure!(
                    PureFunction::has_method(&self.name),
                    "Unknown registered function {:?}",
                    self.name
                );
                None
            }
        };
        Ok(PipelineStagePlan::Invoke { output_shape })
    }
}

impl CallCommand {
    /// Format the pipeline stage, including the end-of-options marker when
    /// a label could otherwise be interpreted as a flag.
    pub fn stage(label: &str) -> String {
        let separator = if label.starts_with('-') { " -- " } else { " " };
        format!("call{separator}{}", ShellTokenStream::quote_argument(label))
    }

    /// A copyable method invocation on a named variable. Registry labels may
    /// contain spaces or other characters that require a quoted pipeline stage.
    pub fn on_variable(variable: &str, label: &str) -> String {
        if ShellVariableReference::is_name(label) {
            format!("${variable}.{label}()")
        } else {
            format!("${variable} | {}", Self::stage(label))
        }
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            !self.name.trim().is_empty(),
            "call requires a function name"
        );
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, Self::stage(&self.name), false))
    }

    pub(crate) fn invoke(&self, input: Option<CliOutput>) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("call requires a value from a previous command"))?;
        let receiver = input
            .peek_facet()
            .ok_or_else(|| eyre!("call requires a reflected value"))?;
        let function = PureFunction::resolve_method(receiver.shape(), &self.name)?;
        let result = function
            .invoke_reflected(receiver)
            .wrap_err_with(|| format!("calling {} on {}", function.label, receiver.shape()))?;
        input.project_facet_output(CliOutput::new(ShellDecodedValue(result)))
    }
}

cloud_terrastodon_registry::register_thing!(CallCommand);
cloud_terrastodon_registry::register_agent_command!(CallCommand, effects = []);
crate::register_pipeline_planner!(CallCommand);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalStore;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellVariables;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_execution::FieldProvenancePath;
    use cloud_terrastodon_execution::ValueProvenance;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::FunctionKind;
    use cloud_terrastodon_registry::FunctionTraitContract;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[derive(Facet)]
    struct Work {
        action: TransitiveActionSubspaceSnapshot,
    }

    fn fail_on_invocation(_: &Work) -> Result<bool> {
        eyre::bail!("this projection cannot be invoked during planning");
    }
    cloud_terrastodon_registry::register_fn_ref!(
        Work => bool,
        kind = FunctionKind::Projection,
        label = "check action",
        trait_contract = FunctionTraitContract::Inherent,
        invoke = fail_on_invocation,
    );

    fn work() -> Work {
        Work {
            action: TransitiveActionSubspaceSnapshot {
                operation: "offline".into(),
                subspace: "inspect".into(),
                direct_effects: vec![Effect::Read],
                children: Vec::new(),
            },
        }
    }

    #[tokio::test]
    async fn notebook_methods_and_explicit_calls_share_the_review_and_use_a_borrowed_field()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().to_owned());
        let mut variables = ShellVariables::default();
        variables.set("work", CliOutput::facet(work()))?;
        let mut provenance = ValueProvenance::new();
        provenance.fields.insert(
            FieldProvenancePath::new("direct_effects")?,
            ValueProvenance::new().mark_hidden(),
        );
        variables.set(
            "restricted",
            CliOutput::facet(work().action).with_provenance(provenance),
        )?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for source in [
                    "$work.action.read_only()",
                    "var show work | select action | call read_only",
                ] {
                    let expression: CloudTerrastodonShellExpression = source.parse()?;
                    assert_eq!(
                        expression.notebook_output_type(Some(&variables)).as_deref(),
                        Some("bool")
                    );
                    let stages = source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_notebook_with_variables(&variables)?
                        .unwrap();
                    assert_eq!(
                        stages
                            .iter()
                            .map(|s| s.command.as_str())
                            .collect::<Vec<_>>(),
                        ["variable show", "select", "call"]
                    );
                    assert_eq!(stages[2].invocation, "call read_only");
                    let result = expression
                        .prepare_notebook_with_variables_in(
                            &executor,
                            Some(&variables),
                            false,
                            &store,
                        )
                        .await?
                        .invoke_with_variables_in(&executor, &variables, &store)
                        .await?;
                    assert!(*result.peek_facet().unwrap().get::<bool>()?);
                }
                assert!(
                    variables
                        .get("work")
                        .unwrap()
                        .peek_facet()
                        .unwrap()
                        .get::<Work>()?
                        .action
                        .is_read_only()
                );
                let restricted = "$restricted.transitive_effects()"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables_in(&executor, Some(&variables), false, &store)
                    .await?
                    .invoke_with_variables_in(&executor, &variables, &store)
                    .await?;
                assert!(restricted.provenance().predicate_tainted);
                assert!(restricted.provenance().has_hidden_content());

                let label = CallCommand::on_variable("work", "check action");
                let inspect =
                    format!("{label} | shape").parse::<CloudTerrastodonShellExpression>()?;
                let result = inspect
                    .prepare_notebook_with_variables_in(&executor, Some(&variables), false, &store)
                    .await?
                    .invoke_with_variables_in(&executor, &variables, &store)
                    .await?;
                assert!(result.peek_facet().is_some());
                let invalid = "$work.read_only()".parse::<CloudTerrastodonShellExpression>()?;
                assert!(invalid.review_notebook_with_variables(&variables).is_err());
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn result_inherits_disclosure_restrictions_and_function_failures_keep_the_cause() -> Result<()>
    {
        let input =
            CliOutput::facet(work().action).with_provenance(ValueProvenance::new().mark_hidden());
        let result = CallCommand {
            name: "transitive_effects".into(),
        }
        .invoke(Some(input))?;
        assert!(result.provenance().has_hidden_content());
        assert_eq!(
            result.peek_facet().unwrap().get::<Vec<Effect>>()?,
            &[Effect::Read]
        );
        let failing = CallCommand {
            name: "check action".into(),
        };
        let Err(error) = failing.invoke(Some(CliOutput::facet(work()))) else {
            panic!("expected failure")
        };
        assert!(format!("{error:#}").contains("cannot be invoked during planning"));
        Ok(())
    }
}
