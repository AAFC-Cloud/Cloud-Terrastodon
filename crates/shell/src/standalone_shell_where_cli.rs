use crate::shell_row_expression::ShellRowExpression;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_token_stream::ShellTokenStream;
use eyre::Result;
use facet::Facet;

/// Keep rows that satisfy a predicate on their fields.
#[derive(Facet)]
pub struct StandaloneShellWhereArgs {
    /// Use field paths, comparisons, or `field has key "name"`. Join conditions with a comma or `&&`.
    #[facet(figue::positional)]
    pub expression: Vec<String>,
}

impl StandaloneShellWhereArgs {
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

cloud_terrastodon_registry::register_agent_command!(StandaloneShellWhereArgs, ask_by_default: false, effects = []);
