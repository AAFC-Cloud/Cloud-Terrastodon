use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::HelpCommand;
use crate::PipelineInput;
use crate::PlannedRows;
use crate::ShapeCommand;
use crate::ShellCommand;
use crate::ShellVariables;
use crate::shell_cli_source::ShellCliSource;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_review_step::ShellReviewStep;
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
use crate::shell_variable_access::ShellVariableAccess;
use crate::where_command::WhereCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::RegisteredCliLeaf;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet_value::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Fixed command paths with per-row bindings. Provider calls require manual notebook admission.
pub(crate) struct ShellRowPipeline {
    source: Option<ShellRowValueExpression>,
    stages: Vec<ShellRowPipelineStage>,
}

impl ShellRowPipeline {
    pub(crate) fn parse(parts: &[&str]) -> Result<Self> {
        let mut stages = Vec::new();
        let mut commands = Vec::new();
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
            if row_block
                || implicit_block
                || predicate.is_some()
                || matches!(command, "run-as" | "if")
            {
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
                    stages.push(ShellRowPipelineStage::Commands(std::mem::take(
                        &mut commands,
                    )));
                }
                stages.push(stage);
                continue;
            }
            let arguments = Self::parse_command(&name, &arguments)
                .wrap_err_with(|| format!("Parsing row command `{}`", part.trim()))?;
            ensure!(
                stages.is_empty()
                    || !arguments
                        .command
                        .is_some_and(|command| command.name.starts_with("shape ")),
                "shape cannot inspect across row operations inside a row block"
            );
            commands.push(arguments);
        }
        if !commands.is_empty() {
            stages.push(ShellRowPipelineStage::Commands(commands));
        }
        let source = if source.is_none()
            && matches!(stages.first(), Some(ShellRowPipelineStage::Commands(arguments))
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
        let tokens: Vec<_> = std::iter::once(ShellToken::Literal(name))
            .chain(arguments)
            .collect();
        let stage = CloudTerrastodonShellExpression::parse_stage(tokens.clone(), position)?;
        let approval = Box::new(stage.approval()?.clone());
        let command = stage
            .into_args()
            .into_shell_command()
            .ok_or_else(|| eyre!("expected a fixed row operation with a braced expression"))?;
        let (program, operation, parallelism) = match command {
            ShellCommand::RunAs(_) | ShellCommand::If(_) => {
                return Ok(ShellRowPipelineStage::Block(tokens));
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

    fn parse_command(name: &str, arguments: &[ShellToken]) -> Result<ShellRowCommand> {
        let embedded = ShellCliSource::embedded_schema()?;
        let mut level = embedded.args();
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
            return Ok(ShellRowCommand {
                arguments: help,
                splats: Vec::new(),
                explicit_flags: BTreeSet::new(),
                command: None,
                provider: None,
                needs_text: false,
                output_shape: None,
            });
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
            level = ShellCliSource::get()?.schema()?.args();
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
            let (command, provider) = match stage.args() {
                ShellStageCommand::Foreign(_) if stage.args().needs_pipeline_input() => {
                    (None, Some(Box::new(stage.review(None, None)?)))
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
            return Ok(ShellRowCommand {
                arguments,
                splats: Vec::new(),
                explicit_flags: BTreeSet::new(),
                command,
                provider,
                needs_text: true,
                output_shape: stage
                    .args()
                    .static_source_shape()
                    .and_then(|shape| shape.source_shape()),
            });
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
                && ShellRowCommand::is_argument_binding(next)?
            {
                let flag = find_flag(argument)
                    .ok_or_else(|| eyre!("unknown flag {argument:?} for {}", command.name))?;
                output.push(format!("--{flag}={next}"));
                arguments.next();
                continue;
            }

            if flags
                && let Some((flag, value)) = argument.split_once('=')
                && ShellRowCommand::is_argument_binding(value)?
            {
                let flag = find_flag(flag)
                    .ok_or_else(|| eyre!("row bindings require a fixed flag name, got {flag:?}"))?;
                output.push(format!("--{flag}={value}"));
                continue;
            }
            if ShellRowCommand::is_argument_binding(argument)? && !has_positional {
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
        let supplied_flags: BTreeSet<String> = output[path.len()..]
            .iter()
            .map(String::as_str)
            .take_while(|argument| *argument != "--")
            .filter_map(find_flag)
            .collect();
        let explicit_flags = if splats.is_empty() {
            BTreeSet::new()
        } else {
            supplied_flags.clone()
        };
        let needs_text = if splats.is_empty() && command.registration.output_shape.is_some() {
            if output.iter().all(|word| !word.contains('$')) {
                CloudTerrastodonShellExpression::parse_command(output.clone(), 1).is_ok_and(
                    |stage| {
                        matches!(stage.args(), ShellStageCommand::Registered(leaf)
                            if matches!(leaf.pipeline_input(), cloud_terrastodon_app::CliPipelineInput::Required { shape, .. } if shape.is_type::<String>()))
                    },
                )
            } else {
                RegisteredCliLeaf::for_shape(command.registration.shape)?
                    .and_then(RegisteredCliLeaf::pipeline_text_flag)
                    .is_some_and(|flag| !supplied_flags.contains(flag))
            }
        } else {
            false
        };
        let output_shape = command.registration.output_shape.filter(|_| {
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
        });
        Ok(ShellRowCommand {
            arguments: output,
            splats,
            explicit_flags,
            command: Some(command),
            provider: None,
            needs_text,
            output_shape,
        })
    }

    pub(crate) fn plan(
        &self,
        scope: Option<ShellRowShapeScope<'_>>,
    ) -> Result<(Option<ShellPipelineShape>, Vec<ShellReviewStep>)> {
        let mut steps = Vec::new();
        let mut input = match (&self.source, scope) {
            (Some(source), Some(scope)) => {
                source.validate_required_references(scope)?;
                PipelineInput::from_output_shape(source.static_shape(scope)?)
            }
            (Some(_), None) => PipelineInput::UnknownShape,
            (None, _) => PipelineInput::Absent,
        };
        for stage in &self.stages {
            input = match stage {
                ShellRowPipelineStage::Block(tokens) => {
                    steps.extend(ShellReviewStep::template(tokens)?);
                    PipelineInput::UnknownShape
                }
                ShellRowPipelineStage::Commands(commands) => {
                    Self::plan_commands(commands, input, scope, &mut steps)?
                }
                ShellRowPipelineStage::Row {
                    approval,
                    program,
                    operation,
                    ..
                } => {
                    let (output, nested) = if let Some(scope) = scope {
                        let rows = PlannedRows::plan(
                            program,
                            input.into_known_shape(),
                            Some(&scope),
                            *operation,
                        )?;
                        (rows.output_shape, rows.pipelines)
                    } else {
                        (None, PlannedRows::unbound(program)?)
                    };
                    steps.push(ShellReviewStep::Row(approval.clone(), nested));
                    PipelineInput::from_output_shape(output)
                }
            };
        }
        Ok((input.into_known_shape(), steps))
    }

    fn plan_commands(
        commands: &[ShellRowCommand],
        mut input: PipelineInput,
        scope: Option<ShellRowShapeScope<'_>>,
        steps: &mut Vec<ShellReviewStep>,
    ) -> Result<PipelineInput> {
        let mut fixed = Vec::new();
        for (index, row) in commands.iter().enumerate() {
            if !row.requires_row()? {
                fixed.push(CloudTerrastodonShellExpression::parse_command(
                    row.arguments.clone(),
                    index + 1,
                )?);
                continue;
            }
            input = Self::plan_fixed(std::mem::take(&mut fixed), input, scope.is_some(), steps)?;
            steps.push(if let Some(provider) = &row.provider {
                ShellReviewStep::Provider(provider.clone())
            } else {
                ShellReviewStep::Deferred(row.command.ok_or_else(|| eyre!("Missing row command"))?)
            });
            input = match scope {
                Some(scope) => row.bound_shape(input, scope, commands.len() == 1)?,
                None => PipelineInput::UnknownShape,
            };
        }
        Self::plan_fixed(fixed, input, scope.is_some(), steps)
    }

    /// Fixed stages share the ordinary shell planner. A binding splits the run
    /// without substituting example data or executing the preceding commands.
    fn plan_fixed(
        commands: Vec<ShellPipelineStage>,
        mut input: PipelineInput,
        typed: bool,
        steps: &mut Vec<ShellReviewStep>,
    ) -> Result<PipelineInput> {
        if commands.is_empty() {
            return Ok(input);
        }
        let plan = if typed {
            let plan = CloudTerrastodonShellExpression::plan_stages(&commands, input, None, None)?;
            input = PipelineInput::from_output_shape(plan.output_shape.clone());
            Some(Arc::new(plan))
        } else {
            None
        };
        steps.extend(
            commands
                .into_iter()
                .map(|stage| ShellReviewStep::Concrete(Box::new(stage), plan.clone())),
        );
        Ok(input)
    }

    fn bind(
        commands: &[ShellRowCommand],
        scope: ShellRowScope<'_>,
        variables: Option<&ShellVariables>,
        provenance: &mut ValueProvenance,
    ) -> Result<Vec<ShellToken>> {
        let mut tokens = Vec::new();
        for command in commands {
            if !tokens.is_empty() {
                tokens.push(ShellToken::Pipe);
            }
            command.bind(scope, variables, &mut tokens, provenance)?;
        }
        Ok(tokens)
    }

    pub(crate) fn invoke<'a>(
        &'a self,
        scope: ShellRowScope<'a>,
        executor: &'a CloudTerrastodonExecutor,
        variables: Option<&'a ShellVariables>,
        rule_store: Option<&'a AgentApprovalStore>,
        read_only: bool,
    ) -> ExecutionFuture<'a, (CliOutput, Option<ShellPipelineShape>)> {
        Box::pin(async move {
            ensure!(
                executor.origin() != ExecutionOrigin::Agent,
                "row pipelines run in a human shell session"
            );
            let rule_store = rule_store
                .ok_or_else(|| eyre!("Row command requires a shell authorization store"))?;
            let mut row = variables.map(ShellVariables::row_scope).unwrap_or_default();

            let mut output = self
                .source
                .as_ref()
                .map(|source| source.evaluate_input(scope))
                .transpose()?;
            let mut output_shape = None;
            for stage in &self.stages {
                executor.cancellation().bail_if_cancelled()?;
                // A row pipeline is split into independently bound command runs.
                // Authorize the stages between them under the same scoped caller.
                let next = match stage {
                    ShellRowPipelineStage::Block(tokens) => {
                        let mut expr = CloudTerrastodonShellExpression::from_tokens(
                            tokens.iter().cloned().map(Ok),
                        )?;
                        expr.inherit_row(&scope.provenance())?;
                        let prepared = expr
                            .with_input(output)
                            .prepare_read_only_in(executor, None, Some(&row), rule_store)
                            .await?;
                        output_shape = prepared.output_shape().cloned();
                        crate::shell_stream::in_row(prepared.invoke_in(
                            executor,
                            rule_store,
                            ShellVariableAccess::Writable(&mut row),
                            None,
                            None,
                        ))
                        .await?
                    }
                    ShellRowPipelineStage::Commands(commands) => {
                        // Bind after validating the command paths. Data remains a single argument.
                        let mut provenance = scope.provenance();
                        let tokens = Self::bind(commands, scope, Some(&row), &mut provenance)?;
                        let mut expression = CloudTerrastodonShellExpression::from_tokens(
                            tokens.into_iter().map(Ok),
                        )?;
                        expression.inherit_row(&provenance)?;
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
                        let prepared = if let Some(provider) =
                            commands.iter().find_map(|c| c.provider.as_ref())
                        {
                            if read_only {
                                provider.require_read_only()?;
                            }
                            ensure!(
                                executor.origin() == ExecutionOrigin::User
                                    && executor.has_authorization_policies()
                                    && executor.scope_context().cell_run_id.is_some(),
                                "provider row commands require a manual notebook run with authorization"
                            );
                            ensure!(
                                expression.single_stage()?.operation_name
                                    == provider.operation_name,
                                "the provider changed while processing rows"
                            );
                            expression
                                .with_input(output)
                                .prepare_notebook_with_variables_in(
                                    executor,
                                    Some(&row),
                                    read_only,
                                    rule_store,
                                )
                                .await?
                        } else {
                            expression
                                .with_input(output)
                                .prepare_read_only_in(executor, None, Some(&row), rule_store)
                                .await?
                        };
                        let access = if executor.caller().is_human() {
                            ShellVariableAccess::Writable(&mut row)
                        } else {
                            ShellVariableAccess::ReadOnly(&row)
                        };
                        output_shape = prepared.output_shape().cloned();
                        let result = crate::shell_stream::in_row(
                            prepared.invoke_in(executor, rule_store, access, None, None),
                        )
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
                        output_shape = None;
                        operation
                            .invoke_scoped(
                                output,
                                program,
                                executor,
                                Some(&row),
                                Some(&scope),
                                *parallelism,
                                Some(rule_store),
                                read_only,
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
            Ok((
                output.ok_or_else(|| eyre!("row pipeline did not produce output"))?,
                output_shape,
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_row_value::ShellRowValue;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;
    use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
    use facet::Facet;
    use facet_value::VArray;

    fn bind(input: &str, scope: ShellRowScope<'_>) -> Result<Vec<ShellToken>> {
        let pipeline = ShellRowPipeline::parse(&ShellTokenStream::split_top_level(input, &['|'])?)?;
        let [ShellRowPipelineStage::Commands(commands)] = pipeline.stages.as_slice() else {
            bail!("expected fixed commands");
        };
        let mut provenance = ValueProvenance::new();
        ShellRowPipeline::bind(commands, scope, None, &mut provenance)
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
            ShellRowPipeline::parse(&["$0", "% { safety rule add --command=echo --action=allow }"])
                .is_err()
        );
        Ok(())
    }
}
