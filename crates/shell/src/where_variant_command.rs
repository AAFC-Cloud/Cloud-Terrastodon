use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::IfCommand;
use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::RuleEvaluationContext;
use crate::ShellVariables;
use crate::result_projection::ResultProjection;
use crate::shell_list_view::ShellListView;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

/// Match a named enum variant and project its payload, or evaluate a braced branch when matched.
#[derive(Clone, Facet)]
pub struct WhereVariantCommand {
    /// Variant name, matched case-insensitively.
    #[facet(figue::positional)]
    pub variant: String,
    /// Optional braced expression evaluated when the variant matches, receiving the payload as input and `$variant`.
    #[facet(figue::positional)]
    pub body: Option<String>,
}

impl WhereVariantCommand {
    pub(crate) fn parse_cached_body(&self) -> Result<Option<Arc<CloudTerrastodonShellExpression>>> {
        let Some(raw) = &self.body else {
            return Ok(None);
        };
        let source = IfCommand::strip_braces(raw);
        if source.is_empty() {
            return Ok(None);
        }
        CloudTerrastodonShellExpression::parse_cached_rule_expression(source)
            .wrap_err("parsing match branch expression")
            .map(Some)
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            !self.variant.is_empty(),
            "where-variant requires a variant name"
        );
        if let Some(body) = &self.body {
            let source = IfCommand::strip_braces(body);
            ensure!(!source.is_empty(), "match branch cannot be empty");
        }
        let command = AgentShellCommand::for_args(self)?;
        Ok((
            command,
            format!("{} {:?}", command.name, self.variant),
            false,
        ))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        ResultProjection::Match(&self.variant).invoke(input, scope)
    }

    pub(crate) async fn invoke_in(
        self,
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
    ) -> Result<CliOutput> {
        let Some(body) = self.body.clone() else {
            return self.invoke(input, executor.cancellation());
        };
        let matched =
            ResultProjection::Match(&self.variant).invoke(input, executor.cancellation())?;
        let program: ShellRowProgram = body.parse()?;
        ShellRowOperation::Map
            .invoke(Some(matched), program, executor, variables, None)
            .await
    }

    pub(crate) async fn invoke_in_rule_evaluation(
        self,
        executor: &CloudTerrastodonExecutor,
        input: Option<CliOutput>,
        variables: &mut ShellVariables,
        rule_eval: &RuleEvaluationContext,
    ) -> Result<CliOutput> {
        let Some(branch) = self.parse_cached_body()? else {
            return self.invoke(input, executor.cancellation());
        };
        let input =
            input.ok_or_else(|| eyre::eyre!("match requires input from a previous command"))?;
        let is_list = input
            .peek_facet_rows()
            .and_then(ShellListView::new)
            .is_some();
        if !is_list {
            let Some(payload) = ResultProjection::match_single(&self.variant, &input)? else {
                return Ok(CliOutput::none());
            };
            let depth = variables.depth();
            variables.push_scope();
            variables.set("variant", payload.clone_value())?;
            let result = branch
                .invoke_in_rule_evaluation_with_executor(
                    executor,
                    Some(payload),
                    variables,
                    rule_eval,
                )
                .await;
            variables.pop_to_depth(depth);
            return result;
        }
        let matched =
            ResultProjection::Match(&self.variant).invoke(Some(input), executor.cancellation())?;
        let depth = variables.depth();
        variables.push_scope();
        variables.set("variant", matched.clone_value())?;
        let result = branch
            .invoke_in_rule_evaluation_with_executor(executor, Some(matched), variables, rule_eval)
            .await;
        variables.pop_to_depth(depth);
        result
    }
}

impl PipelinePlanner for WhereVariantCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        if self.body.is_some() {
            ensure!(input.is_present(), "expected input from a previous command");
            return Ok(PipelineStagePlan::Invoke { output_shape: None });
        }
        ResultProjection::Match(&self.variant).plan(input)
    }
}

cloud_terrastodon_registry::register_thing!(WhereVariantCommand);
crate::register_pipeline_planner!(WhereVariantCommand);

cloud_terrastodon_registry::register_agent_command!(WhereVariantCommand, effects = []);
