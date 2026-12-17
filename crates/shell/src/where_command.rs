use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::ShellPipelineShape;
use crate::shell_row_expression::ShellRowExpression;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_token_stream::ShellTokenStream;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;

/// Keep rows that satisfy a predicate on their fields.
#[derive(Clone, Facet)]
pub struct WhereCommand {
    /// Use field paths, comparisons, or `field has key "name"`. Join conditions with a comma or `&&`.
    #[facet(figue::positional, default)]
    pub expression: Vec<String>,
}

impl WhereCommand {
    /// Preserve the source spelling before tokenizing arguments removes literal quotes.
    pub(crate) fn predicate_argument(source: &str) -> Option<String> {
        let source = source.trim();
        if matches!(source, "" | "--help" | "-h") {
            return None;
        }
        let source = source
            .strip_prefix("--")
            .and_then(|tail| tail.strip_prefix(char::is_whitespace))
            .map_or(source, str::trim_start);
        Some(if source.starts_with('{') && source.ends_with('}') {
            source.to_owned()
        } else {
            format!("{{{source}}}")
        })
    }

    pub(crate) fn program(&self) -> Result<ShellRowProgram> {
        self.parse_program()
            .wrap_err(r#"Try where name == "example". Run 'tutor search'."#)
    }
    fn parse_program(&self) -> Result<ShellRowProgram> {
        let source = self.expression.join(" ");
        let body = source
            .strip_prefix('{')
            .and_then(|body| body.strip_suffix('}'))
            .unwrap_or(&source);
        if ShellTokenStream::split_top_level(body, &['|'])?.len() == 1
            && let Some(expression) = ShellRowValueExpression::parse_predicate(body)?
        {
            return Ok(ShellRowProgram::Expression(ShellRowExpression::Value(
                expression,
            )));
        }
        ShellRowProgram::from_arguments(&self.expression)
    }
}

cloud_terrastodon_registry::register_agent_command!(WhereCommand, ask_by_default: false, effects = []);

impl PipelinePlanner for WhereCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        ensure!(input.is_present(), "where requires a previous command");
        if self.expression.is_empty() {
            return crate::result_projection::ResultProjection::Healthy.plan(input);
        }
        let program = self.program()?;
        ShellRowOperation::Filter.validate(&program)?;
        let input_shape = input.into_known_shape();
        if let ShellRowProgram::Expression(ShellRowExpression::Value(predicate)) = program
            && let Some((container, row, _)) =
                input_shape.as_ref().and_then(ShellPipelineShape::row_input)
        {
            predicate.validate_required_references(ShellRowScope::new(
                container,
                Some(row),
                None,
            ))?;
        }
        Ok(PipelineStagePlan::Invoke {
            output_shape: input_shape.and_then(ShellPipelineShape::materialized_rows),
        })
    }
}

cloud_terrastodon_registry::register_thing!(WhereCommand);
crate::register_pipeline_planner!(WhereCommand);
