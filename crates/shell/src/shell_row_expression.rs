use crate::AgentApprovalStore;
use crate::ShellVariables;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_row_pipeline::ShellRowPipeline;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_scope::ShellRowShapeScope;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;

/// One expression evaluated against the current row.
pub(crate) enum ShellRowExpression {
    Value(ShellRowValueExpression),
    Pipeline(ShellRowPipeline),
    All(Vec<Self>),
}

impl ShellRowExpression {
    pub fn parse(source: &str) -> Result<Self> {
        let source = source.trim();
        let source = match source
            .strip_prefix('{')
            .and_then(|body| body.strip_suffix('}'))
        {
            Some(body)
                if ShellTokenStream::split_top_level(source, &['|'])?.len() == 1
                    && facet_json::from_str::<Value>(source).is_err() =>
            {
                body
            }
            _ => source,
        };
        let terms = ShellTokenStream::conjunctions(source)?;
        if terms.len() > 1 {
            eyre::ensure!(
                terms.iter().all(|term| !term.trim().is_empty()),
                "Both sides of && must be Boolean expressions"
            );
            return Ok(Self::All(
                terms.into_iter().map(Self::parse).collect::<Result<_>>()?,
            ));
        }
        let stages = ShellTokenStream::split_top_level(source, &['|'])?;
        if let [source] = stages.as_slice()
            && let Some(value) = ShellRowValueExpression::parse(source)?
        {
            Ok(Self::Value(value))
        } else {
            Ok(Self::Pipeline(ShellRowPipeline::parse(&stages)?))
        }
    }

    pub fn uses_commands(&self) -> bool {
        match self {
            Self::Pipeline(_) => true,
            Self::Value(_) => false,
            Self::All(terms) => terms.iter().any(Self::uses_commands),
        }
    }

    pub(crate) fn static_shape(
        &self,
        scope: ShellRowShapeScope<'_>,
    ) -> Result<Option<ShellPipelineShape>> {
        match self {
            Self::Value(expression) => expression.static_shape(scope),
            Self::Pipeline(pipeline) => pipeline.static_shape(scope),
            Self::All(terms) => {
                for term in terms {
                    term.static_shape(scope)?;
                }
                Ok(Some(ShellPipelineShape::reflected(bool::SHAPE)))
            }
        }
    }

    pub async fn evaluate(
        &self,
        scope: ShellRowScope<'_>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        rule_store: Option<&AgentApprovalStore>,
        read_only: bool,
    ) -> Result<(Value, ValueProvenance)> {
        match self {
            Self::Value(expression) => Ok((expression.evaluate(scope)?, scope.provenance())),
            Self::All(terms) => {
                let mut provenance = scope.provenance();
                for term in terms {
                    let (value, source) =
                        Box::pin(term.evaluate(scope, executor, variables, rule_store, read_only))
                            .await?;
                    provenance = provenance.join(&source);
                    if !value
                        .as_bool()
                        .ok_or_else(|| eyre!("Expected a Boolean on each side of &&"))?
                    {
                        return Ok((Value::from(false), provenance));
                    }
                }
                Ok((Value::from(true), provenance))
            }
            Self::Pipeline(pipeline) => {
                let output = pipeline
                    .invoke(scope, executor, variables, rule_store, read_only)
                    .await?;
                let value = output.peek_facet().map(peek_to_value).transpose()?;
                let provenance = output.provenance().clone();
                output.into_result()?;
                value
                    .map(|v| (v, provenance))
                    .ok_or_else(|| eyre!("row pipeline did not return a Facet value"))
            }
        }
    }

    pub async fn evaluate_output(
        &self,
        scope: ShellRowScope<'_>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        rule_store: Option<&AgentApprovalStore>,
        read_only: bool,
    ) -> Result<CliOutput> {
        match self {
            Self::Value(expression) => expression.evaluate_input(scope),
            Self::All(_) => {
                let (value, provenance) = self
                    .evaluate(scope, executor, variables, rule_store, read_only)
                    .await?;
                Ok(CliOutput::facet(value).with_provenance(provenance))
            }
            Self::Pipeline(pipeline) => {
                pipeline
                    .invoke(scope, executor, variables, rule_store, read_only)
                    .await
            }
        }
    }
}
