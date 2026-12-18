use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::HelpCommand;
use crate::ShapeCommand;
use crate::ShellCommand;
use crate::ShellVariables;
use crate::shell_cli_source::ShellCliSource;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_row_command::ShellRowCommand;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_pipeline_stage::ShellRowPipelineStage;
use crate::shell_row_reference::ShellRowReference;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_scope::ShellRowShapeScope;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_stage_command::ShellStageCommand;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use crate::where_command::WhereCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use facet_value::Value;
use std::collections::BTreeSet;

/// Fixed command paths with per-row bindings. Provider calls require manual notebook admission.
pub(crate) struct ShellRowPipeline {
    source: Option<ShellRowValueExpression>,
    stages: Vec<ShellRowPipelineStage>,
}

impl ShellRowPipeline {
    pub(crate) fn stages(&self) -> &[ShellRowPipelineStage] {
        &self.stages
    }

    pub(crate) fn parse(parts: &[&str]) -> Result<Self> {
        let mut stages = Vec::new();
        let mut commands = Vec::new();
        let mut command_output = None;
        let (source, parts) = match parts {
            [first, rest @ ..] if !rest.is_empty() => {
                match ShellRowValueExpression::parse(first)? {
                    Some(value) => (Some(value), rest),
                    None => (None, parts),
                }
            }
            _ => (None, parts),
        };
        for (index, part) in parts.iter().enumerate() {
            let mut stream = ShellTokenStream::new(part);
            let mut first = stream.next().transpose()?;
            if matches!(&first, Some(ShellToken::Literal(name)) if name == "ct") {
                first = stream.next().transpose()?;
            }
            let body = stream.remainder();
            let arguments = stream.collect::<Result<Vec<_>>>()?;
            let Some(ShellToken::Literal(name)) = first else {
                bail!("expected a fixed shell command, got {:?}", part.trim());
            };
            let command = ShellCommand::normalize_symbol(&name);
            let predicate = (command == "where")
                .then(|| WhereCommand::predicate_argument(body))
                .flatten();
            let row_block = arguments
                .iter()
                .any(|token| matches!(token, ShellToken::Block(_)))
                && AgentShellCommand::resolve(command).is_ok_and(|command| {
                    matches!(command.name.as_str(), "map" | "select" | "where")
                });
            let implicit_block = if name == "%"
                && let [ShellToken::Literal(child), _, ..] = arguments.as_slice()
            {
                ShellCliSource::embedded_schema()?
                    .args()
                    .find_subcommand(child)
                    .is_some()
            } else {
                false
            };
            if row_block || implicit_block || predicate.is_some() || command == "run-as" {
                ensure!(
                    command != "run-as" || index + 1 < parts.len(),
                    "run-as requires a following pipeline stage"
                );
                let arguments = if let Some(predicate) = predicate {
                    vec![ShellToken::Literal(predicate)]
                } else if implicit_block {
                    vec![ShellToken::Block(body.to_owned())]
                } else {
                    arguments
                };
                let stage = Self::parse_row_stage(name, arguments, index + 1)
                    .wrap_err_with(|| format!("Parsing row command `{}`", part.trim()))?;
                if !commands.is_empty() {
                    stages.push(ShellRowPipelineStage::Commands {
                        arguments: std::mem::take(&mut commands),
                        output_shape: command_output.take(),
                    });
                }
                stages.push(stage);
                continue;
            }
            let (arguments, output_shape) = Self::parse_command(&name, &arguments)
                .wrap_err_with(|| format!("Parsing row command `{}`", part.trim()))?;
            ensure!(
                stages.is_empty()
                    || !arguments
                        .command
                        .is_some_and(|command| command.name.starts_with("shape ")),
                "shape cannot inspect across row operations inside a row block"
            );
            commands.push(arguments);
            command_output = output_shape;
        }
        if !commands.is_empty() {
            stages.push(ShellRowPipelineStage::Commands {
                arguments: commands,
                output_shape: command_output,
            });
        }
        let source = if source.is_none()
            && matches!(stages.first(), Some(ShellRowPipelineStage::Commands { arguments, .. })
                if arguments.first().is_some_and(|command| command.needs_text))
        {
            ShellRowValueExpression::parse("$_")?
        } else {
            source
        };
        Ok(Self { source, stages })
    }

    fn parse_row_stage(
        name: String,
        arguments: Vec<ShellToken>,
        position: usize,
    ) -> Result<ShellRowPipelineStage> {
        let tokens = std::iter::once(ShellToken::Literal(name))
            .chain(arguments)
            .collect();
        let stage = CloudTerrastodonShellExpression::parse_stage(tokens, position)?;
        let approval = Box::new(stage.approval()?.clone());
        let command = stage
            .args
            .into_shell_command()
            .ok_or_else(|| eyre!("expected a fixed row operation with a braced expression"))?;
        let (program, operation, parallelism) = match command {
            ShellCommand::RunAs(args) => {
                return Ok(ShellRowPipelineStage::RunAs {
                    identity: args.identity,
                    approval,
                });
            }
            ShellCommand::Map(args) => (
                args.selection.row_program()?,
                args.row_operation()?,
                args.selection.row_parallelism(),
            ),
            ShellCommand::Select(args) => (
                args.row_program()?,
                ShellRowOperation::Map,
                args.row_parallelism(),
            ),
            ShellCommand::Where(args) => (Some(args.program()?), ShellRowOperation::Filter, None),
            _ => {
                bail!("expected a fixed row operation with a braced expression");
            }
        };
        let program = program.ok_or_else(|| eyre!("expected a braced row expression"))?;
        operation.validate(&program)?;
        Ok(ShellRowPipelineStage::Row {
            approval,
            program,
            operation,
            parallelism,
        })
    }

    fn parse_command(
        name: &str,
        arguments: &[ShellToken],
    ) -> Result<(ShellRowCommand, Option<&'static Shape>)> {
        let schema = ShellCliSource::embedded_schema()?;
        let mut level = schema.args();
        let mut words = vec![name];
        let mut splats = Vec::new();
        let mut after_flags = false;
        for token in arguments {
            match token {
                ShellToken::Literal(word) => {
                    after_flags |= word == "--";
                    words.push(word.as_str());
                }
                ShellToken::Splat(reference) => {
                    ensure!(
                        !after_flags,
                        "put the splat before the end-of-options marker"
                    );
                    let reference = ShellRowReference::from_atom(reference).ok_or_else(|| {
                        eyre!("splat @{reference} needs a row reference such as @$_.account")
                    })?;
                    splats.push((words.len(), reference));
                }
                _ => {
                    bail!("use a separate shell stage for nested blocks and array sources");
                }
            }
        }
        if words
            .iter()
            .any(|word| matches!(*word, "help" | "--help" | "-h"))
            && let Some(help) = HelpCommand::normalize_request(
                &words
                    .iter()
                    .map(|word| (*word).to_owned())
                    .collect::<Vec<_>>(),
            )?
        {
            return Ok((
                ShellRowCommand {
                    arguments: help,
                    splats: Vec::new(),
                    explicit_flags: BTreeSet::new(),
                    command: None,
                    provider_operation: None,
                    needs_text: false,
                },
                None,
            ));
        }
        if ShapeCommand::defaults_to_show(name, words.get(1).copied()) {
            words.insert(1, "show");
            for (position, _) in &mut splats {
                *position += 1;
            }
        }
        let mut path = Vec::new();
        for (index, word) in words.iter().enumerate() {
            let word = if index == 0 {
                ShellCommand::normalize_symbol(word)
            } else {
                word
            };
            let Some(command) = level.find_subcommand(word) else {
                break;
            };
            path.push(command.cli_name());
            level = command.args();
        }
        if path.is_empty() {
            ensure!(
                splats.is_empty() && words.iter().all(|word| !word.contains('$')),
                "pass row data to provider commands through the pipeline"
            );
            let arguments = words
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>();
            let stage = CloudTerrastodonShellExpression::parse_command(arguments.clone(), 1)?;
            // The application can mount native leaves (e.g. Ollama) directly
            // on its root schema, outside the embedded shell command tree.
            let approval = stage.approval()?;
            let (command, provider_operation) = match &stage.args {
                ShellStageCommand::Foreign(_) if stage.args.needs_pipeline_input() => {
                    (None, Some(approval.operation_name.clone()))
                }
                ShellStageCommand::Registered(leaf) if matches!(leaf.pipeline_input(), cloud_terrastodon_app::CliPipelineInput::Required { shape, .. } if shape.is_type::<String>()) =>
                {
                    let command = AgentShellCommand::resolve(&approval.command)?;
                    ensure!(
                        command.is_read_only(),
                        "{} requires a read-only command",
                        approval.command
                    );
                    (Some(command), None)
                }
                _ => return Err(eyre!("expected a fixed command that accepts pipeline text")),
            };
            let mut output = stage
                .args
                .static_source_shape()
                .and_then(|shape| shape.source_shape());
            if command.is_some() && output.is_some_and(|shape| shape.is_type::<String>()) {
                output = Some(std::result::Result::<String, String>::SHAPE);
            }
            return Ok((
                ShellRowCommand {
                    arguments,
                    splats: Vec::new(),
                    explicit_flags: BTreeSet::new(),
                    command,
                    provider_operation,
                    needs_text: true,
                },
                output,
            ));
        }
        ensure!(
            splats.iter().all(|(position, _)| *position >= path.len()),
            "put the splat after the command name"
        );
        let splats: Vec<_> = splats.into_iter().map(|(_, reference)| reference).collect();
        let canonical_path = path.join(" ");
        let arguments = &words[path.len()..];
        if level.has_subcommands() {
            let group = words[..path.len()].join(" ");
            let reason = match arguments
                .first()
                .filter(|argument| !argument.starts_with('-'))
            {
                Some(subcommand) => format!("Unknown subcommand {subcommand:?} under `{group}`"),
                None => format!("Expected a subcommand for `{group}`"),
            };
            let prefix = format!("{canonical_path} ");
            let commands = AgentShellCommand::catalogue()
                .map_err(|error| eyre!("reflecting the shell commands: {error:#}"))?;
            let choices = commands
                .iter()
                .filter(|command| command.is_read_only())
                .filter_map(|command| {
                    command
                        .name
                        .strip_prefix(&prefix)?
                        .split_whitespace()
                        .next()
                })
                .collect::<BTreeSet<_>>();
            if choices.is_empty() {
                bail!("{reason}. `{group}` has no read-only shell commands");
            }
            let choices = choices
                .into_iter()
                .map(|choice| format!("`{group} {choice}`"))
                .collect::<Vec<_>>()
                .join(", ");
            bail!("{reason}. Try {choices} or run `{group} --help` for usage");
        }
        let command = AgentShellCommand::resolve(&canonical_path).wrap_err_with(|| {
            format!(
                "`{}` is unavailable in a read-only row pipeline",
                words[..path.len()].join(" ")
            )
        })?;
        ensure!(
            command.is_read_only(),
            "{} is unavailable in a read-only row pipeline",
            command.name
        );

        let find_flag = |token: &str| {
            let (flag, _) = token.split_once('=').unwrap_or((token, ""));
            level.args().into_iter().find_map(|(_, argument)| {
                let matches = if let Some(long) = flag.strip_prefix("--") {
                    argument.matches_long_flag(long)
                } else if let Some(short) = flag.strip_prefix('-') {
                    argument.kind().short().is_some_and(|letter| {
                        short.starts_with(letter) && short.len() == letter.len_utf8()
                    })
                } else {
                    false
                };
                matches.then(|| argument.long_name()).flatten()
            })
        };
        let has_positional = level
            .args()
            .into_iter()
            .any(|(_, argument)| argument.kind().is_positional());
        let mut inferred_flags = level
            .args()
            .into_iter()
            .filter(|(_, argument)| argument.required())
            .filter_map(|(_, argument)| argument.long_name())
            .filter(|name| {
                !arguments
                    .iter()
                    .take_while(|word| **word != "--")
                    .any(|word| find_flag(word).as_ref() == Some(name))
            });
        let inferred_flag = inferred_flags
            .next()
            .filter(|_| inferred_flags.next().is_none());

        let mut output = words[..path.len()]
            .iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>();
        let mut arguments = arguments.iter().copied().peekable();
        let mut flags = true;
        let mut inferred = false;
        while let Some(argument) = arguments.next() {
            if flags && argument == "--" {
                flags = false;
            } else if flags
                && argument.starts_with('-')
                && !argument.contains('=')
                && let Some(next) = arguments.peek().copied()
                && ShellRowReference::parse(next)?.is_some()
            {
                let flag = find_flag(argument)
                    .ok_or_else(|| eyre!("unknown flag {argument:?} for {}", command.name))?;
                output.push(format!("--{flag}={next}"));
                arguments.next();
                continue;
            }

            if flags
                && let Some((flag, value)) = argument.split_once('=')
                && ShellRowReference::parse(value)?.is_some()
            {
                let flag = find_flag(flag)
                    .ok_or_else(|| eyre!("row bindings require a fixed flag name, got {flag:?}"))?;
                output.push(format!("--{flag}={value}"));
                continue;
            }
            if ShellRowReference::parse(argument)?.is_some() && !has_positional {
                let flag = inferred_flag
                    .as_ref()
                    .filter(|_| flags && !inferred)
                    .ok_or_else(|| {
                        eyre!(
                            "use an explicit named flag for the row binding in {}",
                            command.name
                        )
                    })?;
                inferred = true;
                output.push(format!("--{flag}={argument}"));
            } else {
                output.push(argument.to_owned());
            }
        }
        // A template consisting of named bindings has enough syntax to check
        // the required flags without inventing values to parse as service IDs.
        let explicit_flags = if splats.is_empty() {
            BTreeSet::new()
        } else {
            output[path.len()..]
                .iter()
                .map(String::as_str)
                .take_while(|argument| *argument != "--")
                .filter_map(find_flag)
                .collect()
        };
        let needs_text = if splats.is_empty()
            && output.iter().all(|word| !word.contains('$'))
            && command.registration.output_shape.is_some()
        {
            CloudTerrastodonShellExpression::parse_command(output.clone(), 1).is_ok_and(|stage| {
                matches!(stage.args, ShellStageCommand::Registered(ref leaf)
                    if matches!(leaf.pipeline_input(), cloud_terrastodon_app::CliPipelineInput::Required { shape, .. } if shape.is_type::<String>()))
            })
        } else {
            false
        };
        let output_shape = command
            .registration
            .output_shape
            .filter(|_| {
                if needs_text {
                    return true;
                }
                let bindings = output[path.len()..]
                    .iter()
                    .filter_map(|argument| {
                        let (flag, value) = argument.split_once('=')?;
                        let flag = flag.strip_prefix("--")?;
                        ShellRowReference::from_atom(value).map(|_| flag)
                    })
                    .collect::<BTreeSet<_>>();
                splats.is_empty()
                    && bindings.len() == output.len() - path.len()
                    && level.args().into_iter().all(|(_, argument)| {
                        let bound = argument
                            .long_name()
                            .is_some_and(|name| bindings.contains(name.as_str()));
                        if bound {
                            !argument.value().inner_if_option().is_bool_or_vec_of_bool()
                        } else {
                            !argument.required()
                        }
                    })
            })
            .map(|shape| {
                // Legacy scalar text operations participate in the typed row protocol.
                if needs_text && shape.is_type::<String>() {
                    std::result::Result::<String, String>::SHAPE
                } else {
                    shape
                }
            });
        Ok((
            ShellRowCommand {
                arguments: output,
                splats,
                explicit_flags,
                command: Some(command),
                provider_operation: None,
                needs_text,
            },
            output_shape,
        ))
    }

    pub(crate) fn static_shape(
        &self,
        scope: ShellRowShapeScope<'_>,
    ) -> Result<Option<ShellPipelineShape>> {
        let mut shape = match &self.source {
            Some(source) => source.static_shape(scope)?,
            None => None,
        };
        for stage in &self.stages {
            shape = match stage {
                ShellRowPipelineStage::RunAs { .. } => shape,
                ShellRowPipelineStage::Commands {
                    arguments,
                    output_shape: Some(output),
                } => {
                    let [command] = arguments.as_slice() else {
                        return Ok(None);
                    };
                    if command.needs_text
                        && let Some(source) = shape.as_ref()
                    {
                        ensure!(
                            source
                                .source_shape()
                                .and_then(ShellPipelineShape::innermost)
                                .is_some_and(
                                    |item| item.is_type::<String>() || item.is_type::<Value>()
                                ),
                            "pipeline input must have type String"
                        );
                    }
                    for (_, value) in command
                        .arguments
                        .iter()
                        .filter_map(|word| word.split_once('='))
                    {
                        if let Some(reference) = ShellRowReference::from_atom(value)
                            && !reference.is_static_scalar(scope)?
                        {
                            return Ok(None);
                        }
                    }
                    Some(ShellPipelineShape::reflected(output))
                }
                ShellRowPipelineStage::Commands {
                    output_shape: None, ..
                } => return Ok(None),
                ShellRowPipelineStage::Row {
                    operation: ShellRowOperation::Filter,
                    ..
                } => return Ok(None),
                ShellRowPipelineStage::Row {
                    program, operation, ..
                } => {
                    let Some(input) = shape else {
                        return Ok(None);
                    };
                    program.static_mapped_shape(&input, Some(&scope), *operation)?
                }
            };
        }
        Ok(shape)
    }

    fn bind(commands: &[ShellRowCommand], scope: ShellRowScope<'_>) -> Result<Vec<ShellToken>> {
        let mut tokens = Vec::new();
        for command in commands {
            if !tokens.is_empty() {
                tokens.push(ShellToken::Pipe);
            }
            command.bind(scope, &mut tokens)?;
        }
        Ok(tokens)
    }

    pub(crate) fn invoke<'a>(
        &'a self,
        scope: ShellRowScope<'a>,
        executor: &'a CloudTerrastodonExecutor,
        variables: Option<&'a ShellVariables>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            ensure!(
                executor.origin() != ExecutionOrigin::Agent,
                "row pipelines run in a human shell session"
            );
            let mut row = variables.map(ShellVariables::row_scope).unwrap_or_default();
            let mut scoped = None;
            let mut output = self
                .source
                .as_ref()
                .map(|source| source.evaluate_input(scope))
                .transpose()?;
            for stage in &self.stages {
                let executor = scoped.as_ref().unwrap_or(executor);
                executor.cancellation().bail_if_cancelled()?;
                // A row pipeline is split into independently bound command runs.
                // Authorize the stages between them under the same scoped caller.
                if let ShellRowPipelineStage::RunAs { approval, .. }
                | ShellRowPipelineStage::Row { approval, .. } = stage
                    && (approval.is_caller_transition() || !executor.caller().is_human())
                {
                    let mut stage = approval.as_ref().clone();
                    stage.begin_attempt();
                    if let Some(snapshot) = crate::mod_catalogue::live_catalogue()? {
                        stage.require_active(&snapshot)?;
                    }
                    if let Some(input) = &output {
                        let consumption = if stage.is_caller_transition() {
                            crate::stream_consumption::StreamConsumption::Forward
                        } else {
                            crate::stream_consumption::StreamConsumption::Drain
                        };
                        stage.bind_metadata(executor, input, consumption)?;
                    }
                    executor
                        .evaluate_authorization_request(&stage.decision_for_executor(executor))
                        .await?;
                }
                let next = match stage {
                    ShellRowPipelineStage::RunAs { identity, .. } => {
                        if executor.caller().is_human() {
                            scoped = Some(identity.scoped(executor)?);
                        }
                        continue;
                    }
                    ShellRowPipelineStage::Commands {
                        arguments: commands,
                        ..
                    } => {
                        // Bind after validating the command paths. Data remains a single argument.
                        let tokens = Self::bind(commands, scope)?;
                        let mut expression = CloudTerrastodonShellExpression::from_tokens(
                            tokens.into_iter().map(Ok),
                        )?;
                        expression.inherit_row(&scope.provenance())?;
                        // Dynamic rows from streams must bind as a scalar, never as re-parsed shell text.
                        if commands.first().is_some_and(|command| command.needs_text)
                            && let Some(value) = output.as_ref().and_then(CliOutput::peek_facet)
                            && let Ok(dynamic) = value.innermost_peek().get::<Value>()
                            && let Some(text) = dynamic.as_string()
                        {
                            output = Some(
                                CliOutput::facet(text.as_str().to_owned()).with_provenance(
                                    output
                                        .as_ref()
                                        .map(|v| v.provenance().clone())
                                        .unwrap_or_default(),
                                ),
                            );
                        }
                        let prepared = if let Some(operation) =
                            commands.iter().find_map(|c| c.provider_operation.as_ref())
                        {
                            ensure!(
                                executor.origin() == ExecutionOrigin::User
                                    && executor.has_authorization_policies()
                                    && executor.scope_context().cell_run_id.is_some(),
                                "provider row commands require a manual notebook run with authorization"
                            );
                            ensure!(
                                &expression.single_stage()?.operation_name == operation,
                                "the provider changed while processing rows"
                            );
                            expression
                                .with_input(output)
                                .prepare_notebook_with_variables(executor, variables, false)
                                .await?
                        } else {
                            expression
                                .with_input(output)
                                .prepare_read_only_in(executor, None, variables)
                                .await?
                        };
                        let result = crate::shell_stream::in_row(async {
                            if executor.caller().is_human() {
                                prepared.invoke_with_variables_mut(executor, &mut row).await
                            } else {
                                prepared.invoke_with_variables(executor, &row).await
                            }
                        })
                        .await?;
                        if let [command] = commands.as_slice()
                            && command.needs_text
                            && command
                                .command
                                .and_then(|c| c.registration.output_shape)
                                .is_some_and(|shape| shape.is_type::<String>())
                            && !result.is_failure()
                        {
                            // Dispatch and cancellation errors propagate. Only returned data is wrapped.
                            result.project_facet_rows(|payload| {
                                let text = payload.get::<String>()?;
                                Ok(std::result::Result::<String, String>::Ok(text.clone()))
                            })?
                        } else {
                            result
                        }
                    }
                    ShellRowPipelineStage::Row {
                        program,
                        operation,
                        parallelism,
                        ..
                    } => {
                        operation
                            .invoke_scoped(
                                output,
                                program,
                                executor,
                                variables,
                                Some(&scope),
                                *parallelism,
                            )
                            .await?
                    }
                };
                if next.is_failure() {
                    next.into_result()?;
                    bail!("row pipeline failed");
                }
                output = Some(next);
            }
            output.ok_or_else(|| eyre!("row pipeline did not produce output"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_row_value::ShellRowValue;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;
    use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
    use facet_value::VArray;

    fn bind(input: &str, scope: ShellRowScope<'_>) -> Result<Vec<ShellToken>> {
        let pipeline = ShellRowPipeline::parse(&ShellTokenStream::split_top_level(input, &['|'])?)?;
        let [
            ShellRowPipelineStage::Commands {
                arguments: commands,
                ..
            },
        ] = pipeline.stages.as_slice()
        else {
            bail!("expected fixed commands");
        };
        ShellRowPipeline::bind(commands, scope)
    }

    #[test]
    fn row_pipeline_distinguishes_mapping_from_projection() -> Result<()> {
        let pipeline = ShellRowPipeline::parse(&[
            "$0.groups",
            "% echo $_.id",
            "map --stable --throttle-limit 2 { $_ }",
            "% --values { $_ } --no-parallel",
            "map { $_ } --values --parallel",
            "get { $_.value } --throttle-limit=3",
        ])?;
        assert!(matches!(
            pipeline.stages.as_slice(),
            [
                ShellRowPipelineStage::Row {
                    operation: ShellRowOperation::Associate { stable: false },
                    parallelism: Some(unlimited),
                    ..
                },
                ShellRowPipelineStage::Row {
                    operation: ShellRowOperation::Associate { stable: true },
                    parallelism: Some(throttled),
                    ..
                },
                ShellRowPipelineStage::Row {
                    operation: ShellRowOperation::MapValues { stable: false },
                    parallelism: None,
                    ..
                },
                ShellRowPipelineStage::Row {
                    operation: ShellRowOperation::MapValues { stable: false },
                    parallelism: Some(explicit_parallel),
                    ..
                },
                ShellRowPipelineStage::Row {
                    operation: ShellRowOperation::Map,
                    parallelism: Some(projection_limit),
                    ..
                },
            ] if unlimited.get() == usize::MAX && throttled.get() == 2
                && explicit_parallel.get() == usize::MAX && projection_limit.get() == 3
        ));
        Ok(())
    }

    #[test]
    fn expands_a_typed_outer_row_splat_into_the_fixed_command_flags() -> Result<()> {
        #[derive(Facet)]
        struct Selection {
            account: AzureBearerAuthenticationSelection,
        }
        let source = CliOutput::facet(Selection {
            account: AzureBearerAuthenticationSelection {
                tenant_id: "20000000-0000-4000-8000-000000000002".parse()?,
                account_id: "30000000-0000-4000-8000-000000000003".parse()?,
                auth_source: AzureBearerAuthSource::Browser,
            },
        });
        let serialized = facet_value::peek_to_value(source.peek_facet().unwrap())?;
        let outer = ShellRowValue::Reflected {
            value: &serialized,
            source: &source,
            index: None,
        };
        let outer_scope = ShellRowScope::new(outer, outer, None);
        let row: Value = facet_json::from_str(r#"{"id":"10000000-0000-4000-8000-000000000001"}"#)?;
        let scope = ShellRowScope::dynamic(&row, &row, Some(&outer_scope));
        let command = "az ad group owner list --group-id $3.id @$0.account";
        let bound = bind(command, scope)?;
        let flags = bound
            .iter()
            .filter_map(|token| match token {
                ShellToken::Literal(text) if text.starts_with("--") => Some(text.as_str()),
                _ => None,
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(
            flags,
            BTreeSet::from([
                "--account=30000000-0000-4000-8000-000000000003",
                "--auth-source=browser",
                "--group-id=10000000-0000-4000-8000-000000000001",
                "--tenant=20000000-0000-4000-8000-000000000002",
            ])
        );
        CloudTerrastodonShellExpression::from_tokens(bound.into_iter().map(Ok))?
            .review_read_only()?;
        for duplicate in ["--tenant example", "@$0.account"] {
            let error = bind(&format!("{command} {duplicate}"), scope)
                .err()
                .unwrap();
            assert!(error.to_string().contains("more than once"), "{error}");
        }
        let quoted = bind(r#"echo "@$0.account""#, scope)?;
        assert!(matches!(&quoted[1], ShellToken::Literal(text) if text == "@$0.account"));
        Ok(())
    }

    #[test]
    fn derives_bare_group_binding_from_the_cli_schema() -> Result<()> {
        let row = Value::from("00000000-0000-0000-0000-000000000001");
        for input in [
            "az ad group show $_",
            "az ad group show --group-id $_",
            "az ad group show --group-id=$_",
            "az ad group member list $_",
            "az ad group owner list $_",
        ] {
            let bound = bind(input, ShellRowScope::dynamic(&row, &row, None))?;
            assert!(
                matches!(bound.last(), Some(ShellToken::Literal(argument)) if argument == "--group-id=00000000-0000-0000-0000-000000000001")
            );
            assert_eq!(
                CloudTerrastodonShellExpression::from_tokens(bound.into_iter().map(Ok))?
                    .review_read_only()?
                    .len(),
                1,
            );
        }
        Ok(())
    }

    #[test]
    fn binds_an_organization_for_the_tracked_organization_lookup() -> Result<()> {
        let organization = "https://dev.azure.com/example";
        let invocation = "az devops org show $_ --require-tenant";
        let review = |value: &str| {
            let row = Value::from(value);
            let bound = bind(invocation, ShellRowScope::dynamic(&row, &row, None))?;
            CloudTerrastodonShellExpression::from_tokens(bound.into_iter().map(Ok))?
                .review_read_only()
        };
        assert_eq!(
            review(organization)?[0].command,
            "azure dev-ops organization show"
        );
        assert!(review("https://dev.azure.com/example/Example/_apis/wit/workItems/123").is_err());
        Ok(())
    }

    #[test]
    fn filters_inside_a_multiline_row_pipeline() -> Result<()> {
        let expression: CloudTerrastodonShellExpression = r#"
            var show checked-groups
            | select { var show work-item-organization | select {
                var show member-resolutions
                | where { $_.status == "Unresolved" }
                | ? { $0.tenant_id != $2.tenant_id }
                | select { az ad user lookup-address --report --address $_.address --tenant $2.tenant_id }
            } }
            | as json
        "#
        .parse()?;
        assert_eq!(expression.review_read_only()?[1].command, "select");
        Ok(())
    }

    #[test]
    fn rejects_shape_that_would_cross_a_nested_row_operation() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            "[1] | select { [1] | where { $_ > 0 } | describe }".parse()?;
        let error = expression.review_read_only().unwrap_err();
        assert!(format!("{error:#}").contains("shape cannot inspect across row operations"));
        Ok(())
    }

    #[test]
    fn binds_the_current_group_and_outer_tenant_to_the_azure_command() -> Result<()> {
        let group_id = "00000000-0000-0000-0000-000000000001";
        let tenant_id = "00000000-0000-0000-0000-000000000002";
        let outer = facet_json::from_str(&format!(r#"{{"tenant_id":"{tenant_id}"}}"#))?;
        let row = Value::from(group_id);
        let outer_scope = ShellRowScope::dynamic(&outer, &outer, None);
        let groups = Value::from(VArray::from(vec![row.clone()]));
        let bound = bind(
            "az ad group show --group-id $3 --tenant $0.tenant_id",
            ShellRowScope::dynamic(&groups, &row, Some(&outer_scope)),
        )?;
        assert!(matches!(
            &bound[4..],
            [ShellToken::Literal(group), ShellToken::Literal(tenant)]
                if group == &format!("--group-id={group_id}")
                    && tenant == &format!("--tenant={tenant_id}")
        ));
        CloudTerrastodonShellExpression::from_tokens(bound.into_iter().map(Ok))?
            .review_read_only()?;
        Ok(())
    }

    #[test]
    fn member_command_error_names_the_attempt_and_available_read() -> Result<()> {
        let source = "az ad group member show --group-id $_";
        let expression: CloudTerrastodonShellExpression =
            format!("var show temp1 | % groups | % {{ {source} }}").parse()?;
        let error = expression.review_read_only().unwrap_err();
        let diagnostic = format!("{error:#}");
        assert!(diagnostic.contains(source), "{diagnostic}");
        assert!(
            diagnostic.contains("`az ad group member list`"),
            "{diagnostic}"
        );
        assert!(
            diagnostic.contains("`az ad group member --help`"),
            "{diagnostic}"
        );
        assert!(
            !diagnostic.contains("`az ad group member add`"),
            "{diagnostic}"
        );

        let row: Value = facet_json::from_str(r#"{"id":"00000000-0000-0000-0000-000000000001"}"#)?;
        let bound = bind(
            "az ad group member list --group-id $_.id",
            ShellRowScope::dynamic(&row, &row, None),
        )?;
        assert!(
            matches!(bound.last(), Some(ShellToken::Literal(argument)) if argument == "--group-id=00000000-0000-0000-0000-000000000001")
        );
        Ok(())
    }

    #[test]
    fn group_help_is_available_inside_a_row_pipeline() -> Result<()> {
        let row = Value::from(1);
        let bound = bind(
            "az ad group member --help",
            ShellRowScope::dynamic(&row, &row, None),
        )?;
        let expression = CloudTerrastodonShellExpression::from_tokens(bound.into_iter().map(Ok))?;
        let stages = expression.review_read_only()?;
        assert_eq!(stages[0].command, "help");
        Ok(())
    }

    #[test]
    fn row_data_cannot_change_pipe_or_flag_structure() -> Result<()> {
        let row: Value =
            facet_json::from_str(r#"{"nested":{"text":"two words | echo injected"}}"#)?;
        let bound = bind(
            "echo $_.nested.text | as json",
            ShellRowScope::dynamic(&row, &row, None),
        )?;
        assert!(
            matches!(bound.as_slice(), [ShellToken::Literal(command), ShellToken::Literal(argument), ShellToken::Pipe, ShellToken::Literal(presentation), ShellToken::Literal(format)] if command == "echo" && argument == "two words | echo injected" && presentation == "as" && format == "json")
        );
        let row = Value::from("--help");
        assert!(bind("echo $1", ShellRowScope::dynamic(&row, &row, None)).is_err());
        assert!(bind("echo -- $1", ShellRowScope::dynamic(&row, &row, None)).is_ok());
        assert!(ShellRowPipeline::parse(&["$_ echo"]).is_err());
        assert!(ShellRowPipeline::parse(&["echo --$_=value"]).is_err());
        assert!(ShellRowPipeline::parse(&["echo --$0=value"]).is_err());
        assert!(
            ShellRowPipeline::parse(&["$0", "% { agent rule add --command=echo --action=allow }"])
                .is_err()
        );
        Ok(())
    }
}
