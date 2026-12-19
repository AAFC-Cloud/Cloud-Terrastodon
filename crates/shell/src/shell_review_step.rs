use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::ShellCommand;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_row_expression::ShellRowExpression;
use crate::shell_row_pipeline_stage::ShellRowPipelineStage;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_reference::ShellRowReference;
use crate::shell_token::ShellToken;
use eyre::Result;

/// A command in a row program or template, before any row exists. Unbound
/// arguments never become fake literal values or executable command lines.
pub(crate) enum ShellReviewStep {
    Concrete(Box<ShellPipelineStage>),
    Row(Box<AgentShellStage>, Vec<Vec<Self>>),
    Deferred(&'static AgentShellCommand),
    Provider(String),
}

impl ShellReviewStep {
    /// Each row field and each semicolon-delimited statement starts a fresh
    /// caller scope. Nested row operations inherit the current pipeline caller.
    pub(crate) fn template(tokens: &[ShellToken]) -> Result<Vec<Self>> {
        if tokens.iter().any(|token| matches!(token,ShellToken::Literal(s) if crate::for_each_command::ForEachCommand::binding(s).is_some())) {
            let mut path = String::new();
            for token in tokens {
                let ShellToken::Literal(word) = token else { break };
                if path.is_empty() && word == "ct" { continue; }
                if !path.is_empty() { path.push(' '); }
                path.push_str(ShellCommand::normalize_symbol(word));
                if let Ok(command) = AgentShellCommand::resolve(&path) {
                    return Ok(vec![Self::Deferred(command)]);
                }
            }
            eyre::bail!("Expected a fixed command path before the for-each binding");
        }
        let expression =
            CloudTerrastodonShellExpression::from_tokens(tokens.iter().cloned().map(Ok))?;
        Ok(expression
            .commands
            .into_iter()
            .map(|s| Self::Concrete(Box::new(s)))
            .collect())
    }

    pub(crate) fn rows(program: &ShellRowProgram) -> Result<Vec<Vec<Self>>> {
        let mut pipelines = Vec::new();
        match program {
            ShellRowProgram::Expression(expr) => Self::expression(expr, &mut pipelines)?,
            ShellRowProgram::Record(fields) => {
                for (_, expr) in fields {
                    Self::expression(expr, &mut pipelines)?;
                }
            }
        }
        Ok(pipelines)
    }

    fn expression(expr: &ShellRowExpression, pipelines: &mut Vec<Vec<Self>>) -> Result<()> {
        let ShellRowExpression::Pipeline(pipeline) = expr else {
            return Ok(());
        };
        let mut steps = Vec::new();
        for stage in pipeline.stages() {
            match stage {
                ShellRowPipelineStage::Block(tokens) => steps.extend(Self::template(tokens)?),
                ShellRowPipelineStage::Row {
                    approval, program, ..
                } => steps.push(Self::Row(approval.clone(), Self::rows(program)?)),
                ShellRowPipelineStage::Commands { arguments, .. } => {
                    for row in arguments {
                        if let Some(op) = &row.provider_operation {
                            steps.push(Self::Provider(op.clone()));
                            continue;
                        }
                        let mut dynamic = !row.splats.is_empty() || row.needs_text;
                        for arg in &row.arguments {
                            let value = arg.split_once('=').map_or(arg.as_str(), |(_, v)| v);
                            dynamic |= ShellRowReference::parse(value)?.is_some();
                        }
                        if dynamic {
                            steps.push(Self::Deferred(
                                row.command
                                    .ok_or_else(|| eyre::eyre!("Missing row command"))?,
                            ));
                        } else {
                            let stage = CloudTerrastodonShellExpression::parse_command(
                                row.arguments.clone(),
                                1,
                            )?;
                            steps.push(Self::Concrete(Box::new(stage)));
                        }
                    }
                }
            }
        }
        pipelines.push(steps);
        Ok(())
    }
}
