use crate::AuthPreflightReport;
use crate::AuthPreflightStage;
use crate::CloudTerrastodonShellExpression;
use crate::ShellVariables;
use crate::pipeline_authorization::pipeline_input;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::PipelineInputAuthorization;
use eyre::Result;
use facet::Facet;
#[derive(Facet)]
pub struct AuthPreflightArgs {
    /// Shell expression to inspect.
    #[facet(figue::positional)]
    pub expression: String,
}
impl AuthPreflightArgs {
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<CliOutput> {
        let mut expression = self.expression.parse::<CloudTerrastodonShellExpression>()?;
        let mut stages = Vec::new();
        let mut prior: Option<PipelineInputAuthorization> = None;
        for mut stage in expression.review_stages(variables)? {
            stage.pipeline_input = prior.take();
            stage.bind_variables(variables)?;
            if !stage.needs_pipeline_input
                && let Some(open) = stage
                    .args_snapshot
                    .as_ref()
                    .and_then(|s| s.peek_facet())
                    .and_then(|v| v.get::<crate::OpenCommand>().ok())
            {
                stage.resources = vec![
                    crate::file_open_target::FileOpenTarget::pin(&open.path, open.mode)?
                        .descriptor()?,
                ];
            }
            let request = stage.decision_for_executor(executor);
            let ask = stage
                .built_in()?
                .is_some_and(|cmd| cmd.registration.ask_by_default);
            let (decision, reason) = match executor.preview_authorization(&request, ask).await {
                Ok(Ok(())) => ("Permit", "Allowed by policy".to_owned()),
                Ok(Err(reason)) => ("Ask", reason),
                Err(error) => ("Deny", error.to_string()),
            };
            let hidden = request.has_hidden_inputs();
            let resources = request.referenced_resources().cloned().collect();
            prior = if stage.command == "variable show" {
                stage
                    .variable_name()
                    .and_then(|name| variables?.get(name))
                    .map(pipeline_input)
            } else if stage.command == "hide"
                || hidden
                    && !matches!(stage.command.as_str(), "shape show" | "disclose")
                    && (stage.command != "count" || stage.lineage().predicate_tainted)
            {
                let mut p = stage
                    .pipeline_input
                    .unwrap_or_else(|| pipeline_input(&CliOutput::none()));
                p.provenance = p.provenance.mark_hidden();
                if matches!(
                    stage.command.as_str(),
                    "where" | "where-variant" | "find" | "unique" | "set-diff"
                ) {
                    p.provenance = p.provenance.mark_predicate_tainted();
                }
                p.canonical_value = None;
                if stage.command != "hide" {
                    p.value_digest = None;
                }
                Some(p)
            } else {
                None
            };
            stages.push(AuthPreflightStage {
                command: stage.command,
                operation: request.operation,
                decision: decision.into(),
                reason,
                resources,
                has_hidden_inputs: hidden,
            });
        }
        Ok(CliOutput::facet(AuthPreflightReport { stages }))
    }
}
cloud_terrastodon_registry::register_thing!(AuthPreflightArgs);
cloud_terrastodon_registry::register_agent_command!(AuthPreflightArgs, ask_by_default: false, effects = []);
