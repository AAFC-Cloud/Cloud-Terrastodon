use crate::AgentApprovalPolicy;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::AgentShellStageEvaluation;
use crate::CloudTerrastodonPreparedShellExpression;
use crate::CloudTerrastodonShellContext;
use crate::HelpCommand;
use crate::IfCommand;
use crate::MapCommand;
use crate::PipelineInput;
use crate::PipelineStagePlan;
use crate::PlannedRows;
use crate::RegisteredPipelinePlanner;
use crate::RuleEvaluationContext;
use crate::SelectCommand;
use crate::ShapeCommand;
use crate::ShellCommand;
use crate::ShellCommandArgs;
use crate::ShellCommandArgsSnapshot;
use crate::ShellRunAs;
use crate::ShellStageGlobalArgs;
use crate::ShellToolResults;
use crate::ShellVariables;
use crate::is_command::IsCommand;
use crate::pipeline_behavior::PipelineBehavior;
use crate::pipeline_rewrite::PipelineRewrite;
use crate::planned_pipeline::PlannedPipeline;
use crate::prepared_shell_call::PreparedShellCall;
use crate::rule_request_path::RuleRequestPath;
use crate::shell_cli_route::ShellCliRoute;
use crate::shell_cli_source::ShellCliSource;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_pipeline_source::ShellPipelineSource;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_review_step::ShellReviewStep;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_scope_analyzer::ShellScopeAnalyzer;
use crate::shell_selector::ShellSelector;
use crate::shell_stage_command::ShellStageCommand;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use crate::shell_tool_result_info::ShellToolResultInfo;
use crate::shell_variable_reference::ShellVariableReference;
use crate::tool_result_command::ToolResultSubcommand;
use crate::value_command::ValueCommand;
use crate::variable_command::VariableSubcommand;
use crate::where_command::WhereCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::RegisteredCliFamily;
use cloud_terrastodon_app::RegisteredCliLeaf;
use cloud_terrastodon_auth_cli::AccountLoginAzureArgs;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::ArgumentPresentationChoice;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::PresentedArgumentSlot;
use cloud_terrastodon_execution::PresentedOperationArguments;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use eyre::Report;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet_value::Value;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::RwLock;
use std::sync::Weak;
use teamy_cancellation::CancellationScope;

/// A nonempty sequence of typed shell commands connected by pipes and optional `;` statements.
pub struct CloudTerrastodonShellExpression {
    pub(crate) commands: Vec<ShellPipelineStage>,
    pub(crate) following_statements: Vec<Self>,
    input: Option<CliOutput>,
}

tokio::task_local! {
    static RULE_SOURCE: Weak<str>;
    static PARSE_CATALOGUE: Option<Arc<cloud_terrastodon_mods::Snapshot>>;
}

impl FromStr for CloudTerrastodonShellExpression {
    type Err = Report;

    fn from_str(input: &str) -> Result<Self> {
        if PARSE_CATALOGUE.try_with(|_| ()).is_err() {
            let snapshot = crate::mod_catalogue::live_catalogue()?;
            return PARSE_CATALOGUE.sync_scope(snapshot, || Self::from_str(input));
        }
        let mut parts = ShellTokenStream::split_top_level(input, &[';'])?;
        if parts.len() > 1 && parts.last().is_some_and(|part| part.trim().is_empty()) {
            parts.pop();
        }
        ensure!(
            !parts.is_empty() && parts.iter().all(|part| !part.trim().is_empty()),
            "expected a shell command"
        );
        let mut statements = parts
            .into_iter()
            .map(|part| Self::parse_single_statement(part.trim()))
            .collect::<Result<Vec<_>>>()?;
        for statement in &statements {
            if statement
                .commands
                .iter()
                .any(|stage| matches!(stage.args().shell_command(), Some(ShellCommand::Solicit(_))))
            {
                // The token parser has already appended the implicit variable assignment.
                ensure!(
                    statements.len() == 1
                        && statement.commands.len() == 2
                        && matches!(
                            statement.commands[0].args().shell_command(),
                            Some(ShellCommand::Solicit(_))
                        ),
                    "Use solicit as a standalone cell"
                );
            }
        }
        let mut first = statements.remove(0);
        first.following_statements = statements;
        Ok(first)
    }
}

impl CloudTerrastodonShellExpression {
    /// Inspect all executable paths, keeping quoted preflight targets inert.
    pub fn notebook_agent_access(&self) -> Result<crate::NotebookAgentAccess> {
        crate::NotebookAgentAccess::expression(self)
    }

    fn parse_single_statement(input: &str) -> Result<Self> {
        // A newline can continue a pipeline or a quoted value. A new assignment
        // at the start of a following line needs an explicit statement boundary.
        if input.contains('\n') {
            for line in ShellTokenStream::split_top_level(input, &['\n'])?
                .into_iter()
                .skip(1)
            {
                ensure!(
                    ShellVariableReference::assignment(line)
                        .is_none_or(|(_, rhs)| rhs.starts_with('=')),
                    "Separate multiple shell statements with semicolons (';') before starting another assignment"
                );
            }
        }
        if let Some((name, value)) = ShellVariableReference::assignment(input) {
            return Self::parse_assignment(name, value);
        }
        // Preserve a JSON string literal before shell tokenization removes its quotes.
        if input.starts_with("var") {
            let mut tokens = ShellTokenStream::new(input);
            if let Some(Ok(ShellToken::Literal(command))) = tokens.next()
                && matches!(command.as_str(), "var" | "variable")
                && matches!(tokens.next(),Some(Ok(ShellToken::Literal(op))) if op=="set")
                && let Some(Ok(ShellToken::Literal(name))) = tokens.next()
            {
                let json = tokens.remainder().trim();
                if json.starts_with('"') && Self::assignment_is_literal(json)? {
                    return Self::from_tokens(
                        [command, "set".into(), name, json.into()]
                            .into_iter()
                            .map(|s| Ok(ShellToken::Literal(s))),
                    );
                }
            }
        }
        let mut stream = ShellTokenStream::new(input);
        let mut command_position = true;
        let mut predicate_pending = false;
        Self::from_tokens(std::iter::from_fn(move || {
            if std::mem::take(&mut predicate_pending) {
                match stream.take_stage_source() {
                    Err(error) => return Some(Err(error)),
                    Ok(source) if !source.trim().is_empty() => {
                        let argument = WhereCommand::predicate_argument(source)
                            .unwrap_or_else(|| source.trim().to_owned());
                        return Some(Ok(ShellToken::Literal(argument)));
                    }
                    Ok(_) => {}
                }
            }
            let token = stream.next()?;
            if let Ok(token) = &token {
                match token {
                    ShellToken::Pipe | ShellToken::Semicolon => command_position = true,
                    ShellToken::Literal(name) if command_position && name == "ct" => (),
                    ShellToken::Literal(name) if command_position => {
                        predicate_pending = ShellCommand::normalize_symbol(name) == "where";
                        command_position = false;
                    }
                    _ => command_position = false,
                }
            }
            Some(token)
        }))
    }

    /// Parse arguments already split by the user's shell. Standalone `|` and `;` separate stages and statements.
    pub fn from_args(args: Vec<String>) -> Result<Self> {
        Self::from_tokens(args.into_iter().map(|arg| {
            Ok(match arg.as_str() {
                "|" => ShellToken::Pipe,
                ";" => ShellToken::Semicolon,
                _ => ShellToken::Literal(arg),
            })
        }))
    }

    pub(crate) fn from_tokens(
        tokens: impl IntoIterator<Item = Result<ShellToken>>,
    ) -> Result<Self> {
        let mut statements = Vec::new();
        let mut commands = Vec::new();
        let mut stage = Vec::new();
        for token in tokens {
            match token? {
                ShellToken::Pipe => {
                    ensure!(!stage.is_empty(), "a command is required before '|'");
                    Self::push_stage(std::mem::take(&mut stage), &mut commands)?;
                }
                ShellToken::Semicolon => {
                    ensure!(!stage.is_empty(), "a command is required before ';'");
                    Self::push_stage(std::mem::take(&mut stage), &mut commands)?;
                    statements.push(Self {
                        commands: std::mem::take(&mut commands),
                        following_statements: Vec::new(),
                        input: None,
                    });
                }
                token => stage.push(token),
            }
        }
        if !stage.is_empty() {
            Self::push_stage(stage, &mut commands)?;
            statements.push(Self {
                commands,
                following_statements: Vec::new(),
                input: None,
            });
        } else {
            ensure!(commands.is_empty(), "expected a shell command after '|'");
        }
        ensure!(!statements.is_empty(), "expected a shell command");
        let standalone = statements.len() == 1;
        for statement in &mut statements {
            if let Some(ShellCommand::Solicit(request)) = statement
                .commands
                .first()
                .and_then(|s| s.args().shell_command())
            {
                request.validate()?;
                ensure!(
                    standalone && statement.commands.len() == 1,
                    "Use solicit as a standalone cell"
                );
                // Use ordinary assignment review, authorization and publication.
                statement.commands.push(Self::parse_command(
                    vec![
                        "variable".into(),
                        "set".into(),
                        "--".into(),
                        request.name.clone(),
                    ],
                    2,
                )?);
            }
        }
        let mut first = statements.remove(0);
        first.following_statements = statements;
        Ok(first)
    }

    pub(crate) fn inherit_row(
        &mut self,
        provenance: &cloud_terrastodon_execution::ValueProvenance,
    ) -> Result<()> {
        for cmd in &mut self.commands {
            cmd.inherit_row(provenance)?;
        }
        for statement in &mut self.following_statements {
            statement.inherit_row(provenance)?;
        }
        Ok(())
    }
    pub(crate) fn with_input(mut self, input: Option<CliOutput>) -> Self {
        self.input = input;
        self
    }

    // A JSON decoder may accept a valid prefix. Only use the literal shortcut
    // when that one shell token consumes the entire right-hand side.
    fn assignment_is_literal(source: &str) -> Result<bool> {
        let mut tokens = ShellTokenStream::new(source);
        tokens.next().transpose()?;
        let tail = tokens.remainder();
        let first = &source[..source.len() - tail.len()];
        if facet_json::from_str::<Value>(first).is_err() || tail.trim_start().starts_with('|') {
            return Ok(false);
        }
        ensure!(
            tail.trim().is_empty(),
            "Unexpected input after a literal. Separate multiple shell statements with semicolons (';')"
        );
        Ok(true)
    }

    fn parse_assignment(name: &str, source: &str) -> Result<Self> {
        ensure!(
            !source.trim().is_empty(),
            "variable assignment requires a value"
        );
        let mut expression = if Self::assignment_is_literal(source)? {
            Self {
                commands: vec![Self::parse_command(
                    vec!["value".to_owned(), "--".to_owned(), source.to_owned()],
                    1,
                )?],
                following_statements: Vec::new(),
                input: None,
            }
        } else {
            source.parse()?
        };
        ensure!(
            expression.following_statements.is_empty(),
            "variable assignment value must be a single pipeline"
        );
        expression.commands.push(Self::parse_command(
            vec![
                "variable".to_owned(),
                "set".to_owned(),
                "--".to_owned(),
                name.to_owned(),
            ],
            expression.commands.len() + 1,
        )?);
        Ok(expression)
    }

    fn push_stage(tokens: Vec<ShellToken>, commands: &mut Vec<ShellPipelineStage>) -> Result<()> {
        let stage = match tokens.as_slice() {
            [ShellToken::Literal(prefix), rest @ ..] if prefix == "ct" => rest,
            stage => stage,
        };
        if let [ShellToken::Literal(reference)] = stage
            && let Some(reference) = ShellVariableReference::parse(reference)?
        {
            commands.push(Self::parse_command(
                vec![
                    "variable".to_owned(),
                    "show".to_owned(),
                    reference.name.to_owned(),
                ],
                commands.len() + 1,
            )?);
            for selector in reference.selectors {
                commands.push(Self::parse_command(
                    selector.arguments(),
                    commands.len() + 1,
                )?);
            }
            return Ok(());
        }
        if let [
            ShellToken::Literal(variable),
            ShellToken::Literal(set),
            ShellToken::Literal(name),
            ShellToken::Block(body),
        ] = stage
            && matches!(variable.as_str(), "var" | "variable")
            && set == "set"
            && facet_json::from_str::<Value>(&format!("{{{body}}}")).is_err()
        {
            let assignment = Self::parse_assignment(name, body)?;
            let position = commands.len() + 1;
            commands.extend(assignment.commands.into_iter().zip(position..).map(
                |(mut command, position)| {
                    command.position = position;
                    command
                },
            ));
            return Ok(());
        }
        // Lower path substitutions to ordinary, separately authorized pipeline stages.
        let slot = match stage {
            [ShellToken::Literal(cmd), ..] if cmd == "open" => Some(1),
            [ShellToken::Literal(cmd), ShellToken::Literal(op), ..]
                if (cmd == "path" && op == "join") || (cmd == "files" && op == "list") =>
            {
                Some(2)
            }
            _ => None,
        };
        if let Some(slot) = slot
            && let Some(ShellToken::Literal(value)) = stage.get(slot)
            && let Some(body) = value.strip_prefix("$(").and_then(|s| s.strip_suffix(')'))
        {
            let nested = Self::parse_single_statement(body.trim())?;
            ensure!(
                nested.following_statements.is_empty()
                    && nested.commands.iter().all(|cmd| matches!(
                        cmd.args().shell_command(),
                        Some(
                            ShellCommand::Repo(_)
                                | ShellCommand::Path(_)
                                | ShellCommand::Variable(_)
                        )
                    ) && matches!(
                        cmd.command_path.as_str(),
                        "repo show" | "path join" | "variable show" | "var show"
                    )),
                "Use repo show, var show or path join to build a path"
            );
            for mut cmd in nested.commands {
                cmd.position = commands.len() + 1;
                commands.push(cmd);
            }
            let mut tokens = tokens;
            let slot = slot
                + usize::from(matches!(tokens.first(),Some(ShellToken::Literal(s)) if s=="ct"));
            tokens[slot] = ShellToken::Literal("$_".into());
            commands.push(Self::parse_stage(tokens, commands.len() + 1)?);
            return Ok(());
        }
        commands.push(Self::parse_stage(tokens, commands.len() + 1)?);
        Ok(())
    }

    pub(crate) fn parse_stage(
        tokens: Vec<ShellToken>,
        position: usize,
    ) -> Result<ShellPipelineStage> {
        if let [ShellToken::Array(json)] = tokens.as_slice() {
            return Self::parse_command(vec!["value".to_owned(), json.clone()], position);
        }
        let command = match tokens.as_slice() {
            [
                ShellToken::Literal(prefix),
                ShellToken::Literal(command),
                ..,
            ] if prefix == "ct" => Some(command),
            [ShellToken::Literal(command), ..] => Some(command),
            _ => None,
        };
        if command.is_some_and(|s| s == "run-as")
            && !matches!(
                tokens.last(),
                Some(ShellToken::Literal(arg)) if matches!(arg.as_str(), "--help" | "-h")
            )
        {
            ensure!(
                matches!(tokens.last(), Some(ShellToken::Block(s)) if !s.trim().is_empty()),
                "expected run-as agent {{ ... }}"
            );
        }
        let maps_rows = tokens
            .iter()
            .any(|token| matches!(token, ShellToken::Block(_)))
            && command
                .and_then(|name| AgentShellCommand::resolve(name).ok())
                .is_some_and(|command| {
                    command.registration.shape == SelectCommand::SHAPE
                        || command.registration.shape == MapCommand::SHAPE
                });
        let takes_row_expression = command
            .is_some_and(|name| matches!(ShellCommand::normalize_symbol(name), "extend" | "where"));
        let mut args = tokens
            .into_iter()
            .map(|token| {
                Ok(match token {
                    ShellToken::Literal(argument) | ShellToken::Array(argument) => argument,
                    ShellToken::Splat(reference) => {
                        bail!("splat @{reference} must be used inside a row block");
                    }
                    ShellToken::Block(body) if maps_rows => format!("--each={body}"),
                    ShellToken::Block(body) => format!("{{{body}}}"),
                    ShellToken::Pipe => {
                        bail!("unexpected pipeline separator in a shell stage");
                    }
                    ShellToken::Semicolon => {
                        bail!("unexpected statement separator in a shell stage");
                    }
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if takes_row_expression {
            let start = if args.first().is_some_and(|argument| argument == "ct") {
                2
            } else {
                1
            };
            if let Some(body) = args.get(start..)
                && !body.is_empty()
                && !body.first().is_some_and(|argument| argument == "--")
                && !matches!(body, [help] if help == "--help" || help == "-h")
            {
                // Option spellings inside these expressions belong to nested commands.
                args.insert(start, "--".to_owned());
            }
        }
        Self::parse_command(args, position)
    }
    pub(crate) fn parse_command(args: Vec<String>, position: usize) -> Result<ShellPipelineStage> {
        let start = usize::from(args.first().is_some_and(|program| program == "ct"));
        let mut stage_args = args[start..].to_vec();
        // A redundant help suffix must retain the requested route. Otherwise
        // the native route resolver interprets this as help for "help" itself.
        if stage_args.len() > 2
            && stage_args[0] == "help"
            && stage_args
                .last()
                .is_some_and(|arg| matches!(arg.as_str(), "--help" | "-h"))
            && !stage_args.iter().any(|arg| arg == "--")
        {
            stage_args.pop();
        }
        ensure!(
            !stage_args.is_empty(),
            "Shell stage {position} needs a command after ct"
        );
        if let [literal] = stage_args.as_slice()
            && ValueCommand::is_number_literal(literal)
        {
            return Self::parse_command(
                vec!["value".to_owned(), "--".to_owned(), literal.clone()],
                position,
            );
        }
        let invocation = stage_args
            .iter()
            .map(|arg| ShellTokenStream::quote_argument(arg))
            .collect::<Vec<_>>()
            .join(" ");
        let global_args = ShellStageGlobalArgs::extract_from_args(&mut stage_args)
            .wrap_err_with(|| format!("Parsing shell stage {position} global options"))?;
        ensure!(
            !stage_args.is_empty(),
            "Shell stage {position} needs a command"
        );
        let hint = match stage_args[0].as_str() {
            "ls" => Some(
                "Use files list PATH (with repo show or path join for explicit locations). Run 'tutor files'.",
            ),
            "pwd" | "cd" => Some(
                "Use repo list or repo show and path join for explicit locations. Run 'tutor files'.",
            ),
            "cat" => Some("Use open PATH | read. Run 'tutor files'."),
            "grep" => Some("Use lines | find TERM. Run 'tutor search'."),
            "head" => Some("Use limit 5. Run 'tutor pipes'."),
            "tail" => Some("Use last 5. Run 'tutor pipes'."),
            "test" if position > 1 => {
                Some("Use `| safety test` to check execution and disclosure rules.")
            }
            "auth" if stage_args.get(1).is_some_and(|arg| arg == "preflight") => {
                Some("Use `safety preflight` to preview a quoted command.")
            }
            "agent"
                if stage_args
                    .get(1)
                    .is_some_and(|arg| matches!(arg.as_str(), "rule" | "profile")) =>
            {
                Some("Use `safety rule` or `safety profile` to manage permissions.")
            }
            _ => None,
        };

        let catalogue = match PARSE_CATALOGUE.try_with(Clone::clone) {
            Ok(value) => value,
            Err(_) => crate::mod_catalogue::live_catalogue()?,
        };
        if let Some(snapshot) = catalogue {
            if let Some(stage) = crate::foreign_invocation::ForeignInvocation::resolve(
                &snapshot,
                &stage_args,
                &invocation,
                position,
                &global_args,
            )? {
                return Ok(stage);
            }
            snapshot.diagnose(&stage_args[0])?;
        }
        if ShapeCommand::defaults_to_show(&stage_args[0], stage_args.get(1).map(String::as_str)) {
            stage_args.insert(1, "show".to_owned());
        }
        match stage_args[0].as_str() {
            "if" => IfCommand::normalize_else(&mut stage_args)?,
            "is" => IsCommand::normalize_comparison(&mut stage_args),
            _ => {}
        }
        let args = stage_args.as_mut_slice();
        let name = ShellCommand::normalize_symbol(&args[0]);
        if name != args[0] {
            args[0] = name.to_owned();
        }
        let catalogue = AgentShellCommand::catalogue()
            .map_err(|error| eyre::eyre!("reflecting the agent shell commands: {error:#}"))?;
        if let Some((command, route, path_len)) = catalogue
            .iter()
            .flat_map(|command| {
                command
                    .native_routes
                    .iter()
                    .map(move |route| (command, route))
            })
            .filter_map(|(command, route)| Some((command, route, route.prefix_length(args)?)))
            .max_by_key(|(_, _, length)| *length)
        {
            if args[path_len..]
                .last()
                .is_some_and(|argument| matches!(argument.as_str(), "--help" | "-h"))
                && !args[path_len..].iter().any(|argument| argument == "--")
            {
                return Self::parse_command(
                    std::iter::once("help".to_owned())
                        .chain(command.name.split_whitespace().map(str::to_owned))
                        .collect(),
                    position,
                );
            }
            if let Some(depth) = ShapeCommand::parse_shape_flag(&args[path_len..])? {
                return Self::parse_command(
                    ShapeCommand::rewrite_command_shape(command, depth, position)?,
                    position,
                );
            }
            let mut stage = ShellCliSource::get()?
                .parse(command, route, args, path_len, position, invocation)
                .wrap_err_with(|| {
                    format!(
                        "Parsing shell stage {position} (`{}`)",
                        args[..path_len].join(" ")
                    )
                })?;
            stage.apply_globals(global_args);
            return Ok(stage);
        }
        if RegisteredCliFamily::catalogue()?
            .iter()
            .any(|(_, family)| family.name == args[0] || family.aliases.contains(&args[0].as_str()))
        {
            if let Some(help) = HelpCommand::normalize_request(args)? {
                return Self::parse_command(help, position);
            }
            let schema = ShellCliSource::embedded_schema()?;
            let mut level = schema.args();
            let mut path_len = 0;
            for token in args.iter() {
                let Some(command) = level.find_subcommand(token) else {
                    break;
                };
                path_len += 1;
                level = command.args();
            }
            if ShapeCommand::parse_shape_flag(&args[path_len..])?.is_some() {
                let group = args[..path_len.max(1)].join(" ");
                bail!(
                    "`{group}` is a command group and does not declare an output shape. Run `help list {group} --short` to see available subcommands"
                );
            }
            if path_len > 0
                && path_len < args.len()
                && level.has_subcommands()
                && !args[path_len].starts_with('-')
            {
                let group = args[..path_len].join(" ");
                let attempted = args[..=path_len].join(" ");
                bail!(
                    "Shell stage {position} (`{attempted}`) is not registered for the shell. Run `help list {group} --short` to see available subcommands"
                );
            }
            bail!(
                "Shell stage {position} (`{}`) is not registered for the shell",
                args[..path_len.max(1)].join(" ")
            );
        }
        let config = figue::builder::<ShellCommandArgs>()?
            .cli(|cli| cli.args(args.iter().map(String::as_str)).strict())
            .build();
        let mut level = config.schema.args();
        let mut path_len = 0;
        for token in args.iter() {
            let Some(command) = level.find_subcommand(token) else {
                break;
            };
            path_len += 1;
            level = command.args();
        }
        let is_command_group = level.has_subcommands();
        let command_path = args[..path_len.max(1)].join(" ");
        let mut registered = Vec::new();
        for command in catalogue
            .iter()
            .filter(|command| !command.cli_path.is_empty())
        {
            if let Some(leaf) = RegisteredCliLeaf::for_shape(command.registration.shape)? {
                registered.push((&command.cli_path, leaf));
            }
        }
        let mut shell_args_snapshot = None;
        let parsed = match figue::Driver::new(config)
            .run_with(|value| {
                for (path, leaf) in registered {
                    if let Some(selected) = ShellCliRoute::selected(value, path)
                        && let Some(command) = leaf.decode_selected(value, selected)?
                    {
                        return Ok(ShellStageCommand::Registered(command));
                    }
                }
                let decoded: ShellCommandArgs = figue::from_config_value(value)?;
                if let Ok(snapshot) = figue::from_config_value::<ShellCommandArgs>(value)
                    && let Ok(output) = CliOutput::facet(snapshot)
                        .view_facet(|peek| RegisteredCliLeaf::selected_value(peek).ok().flatten())
                {
                    shell_args_snapshot = Some(ShellCommandArgsSnapshot::new(output));
                }
                Ok(ShellStageCommand::Shell(
                    Box::new(decoded),
                    None,
                    OnceLock::new(),
                ))
            })
            .into_result()
        {
            Ok(parsed) => parsed,
            Err(error) => {
                if let Some(help) = HelpCommand::normalize_request(args)? {
                    // Converting a dry run into an ordinary help stage would execute its prefix.
                    ensure!(
                        position == 1
                            || !matches!(
                                command_path.as_str(),
                                "safety test" | "safety preflight" | "safety rule test"
                            ),
                        "Open `{}` separately to avoid running the preceding commands",
                        help.join(" ")
                    );
                    return Self::parse_command(help, position);
                }
                if let Some(depth) = ShapeCommand::parse_shape_flag(&args[path_len..])? {
                    let app_group = if path_len == 0 {
                        let mut app_level = ShellCliSource::get()?.schema()?.args();
                        let mut app_len = 0;
                        for token in args.iter() {
                            let Some(command) = app_level.find_subcommand(token) else {
                                break;
                            };
                            app_len += 1;
                            app_level = command.args();
                        }
                        (app_len > 0 && app_level.has_subcommands())
                            .then(|| args[..app_len].join(" "))
                    } else {
                        None
                    };
                    if let Some(group) = app_group {
                        bail!(
                            "`{group}` is a command group and does not declare an output shape. Run `help list {group} --short` to see available subcommands"
                        );
                    }
                    if is_command_group {
                        bail!(
                            "`{command_path}` is a command group and does not declare an output shape. Run `help list {command_path} --short` to see available subcommands"
                        );
                    }
                    if path_len > 0
                        && let Some(command) = catalogue.iter().find(|command| {
                            command.name == command_path
                                || command.aliases.iter().any(|alias| alias == &command_path)
                        })
                    {
                        return Self::parse_command(
                            ShapeCommand::rewrite_command_shape(command, depth, position)?,
                            position,
                        );
                    }
                }
                return Err(error).wrap_err_with(|| {
                    format!(
                        "Parsing shell stage {position} (`{command_path}`) {}",
                        hint.unwrap_or("")
                    )
                });
            }
        };
        let argument_provenance = cloud_terrastodon_app::figue_field_provenance(&parsed)?;
        let mut args = parsed.value;
        match args.shell_command() {
            Some(ShellCommand::Open(open)) => open.validate()?,
            Some(ShellCommand::Files(crate::FilesArgs {
                command: crate::FilesCommand::List(list),
            })) => list.validate()?,
            _ => {}
        }
        if matches!(args.shell_command(), Some(ShellCommand::RunAs(_))) {
            args.children()?;
        }
        let args_snapshot = args.args_snapshot().or(shell_args_snapshot);
        let invocation_plan = args.invocation_plan();
        let leaf = args.planning_arguments()?;
        let selected = parsed.report.layers.cli.value.as_ref().and_then(|cli| {
            let leaf = leaf?;
            catalogue.iter().find_map(|command| {
                if command.cli_path.is_empty() || !leaf.shape().is_shape(command.registration.shape)
                {
                    return None;
                }
                let arguments = command.explicit_arguments(cli, &command.cli_path)?;
                Some((command, arguments))
            })
        });
        let approval = selected.map(|(command, arguments)| {
            let mut stage =
                command.stage(invocation, arguments, leaf, invocation_plan, args_snapshot);
            stage.argument_provenance = argument_provenance;
            stage.notes.extend(global_args.notes());
            stage.global_args = global_args.clone();
            stage
        });
        Ok(ShellPipelineStage::parsed(
            args,
            approval,
            position,
            command_path,
            global_args,
        ))
    }

    /// Inspect a single registered stage without requiring pipeline input or service access.
    pub(crate) fn single_stage(&self) -> Result<&AgentShellStage> {
        ensure!(
            self.following_statements.is_empty(),
            "exact rule arguments must describe one command"
        );
        let [stage] = self.commands.as_slice() else {
            bail!("exact rule arguments must describe one command");
        };
        stage.approval()
    }

    /// Collect the typed request prefix. A dotted selection can represent more
    /// than one field, so count stages independently of path depth.
    fn request_path(&self) -> Option<(Vec<ShellSelector<'_>>, usize)> {
        match self.commands.first()?.args().shell_command()? {
            ShellCommand::Request(_) => {}
            ShellCommand::Variable(var) if matches!(&var.command, VariableSubcommand::Show(show) if show.name == "request") =>
                {}
            _ => return None,
        }
        let mut path = Vec::new();
        let mut consumed = 1;
        for stage in &self.commands[1..] {
            match stage.args().shell_command() {
                Some(ShellCommand::Select(select)) if select.each.is_none() => {
                    let [field] = select.fields.as_slice() else {
                        break;
                    };
                    if field.contains(',') || matches!(field.as_str(), "*" | "**") {
                        break;
                    }
                    path.extend(field.split('.').map(ShellSelector::Field));
                }
                Some(ShellCommand::Call(call)) => path.push(ShellSelector::Call(&call.name)),
                _ => break,
            }
            consumed += 1;
        }
        Some((path, consumed))
    }

    /// Statically verify that every stage across all statements and nested `if` branches
    /// is admissible inside the isolated rule-evaluation subshell.
    pub(crate) fn validate_for_rule_evaluation(&self) -> Result<()> {
        let request = self.request_path().map(|(steps, consumed)| {
            (
                RuleRequestPath::legacy(&steps).unwrap_or(RuleRequestPath::Request(steps)),
                consumed,
            )
        });
        if let Some((path, _)) = &request {
            path.shape()?;
        }
        for (index, stage) in self.commands.iter().enumerate() {
            let path = request
                .as_ref()
                .and_then(|(path, consumed)| (*consumed == index).then_some(path));
            crate::shell_rule_expression::validate_stage_for_rule_evaluation(stage, path)?;
        }
        // The request path above also covers comparisons against optional
        // or dynamic data. For other receivers, use the regular planner so
        // even an untaken branch must name an available pure function.
        if self
            .commands
            .iter()
            .skip(request.as_ref().map_or(0, |(_, consumed)| *consumed))
            .any(|stage| matches!(stage.args().shell_command(), Some(ShellCommand::Call(_))))
        {
            self.plan_pipeline(PipelineInput::UnknownShape, None, None)?;
        }
        for statement in &self.following_statements {
            statement.validate_for_rule_evaluation()?;
        }
        Ok(())
    }

    /// Keep a rule's parsed branches available for the lifetime of its validated source.
    pub(crate) fn with_rule_source<T>(source: &Arc<str>, validate: impl FnOnce() -> T) -> T {
        RULE_SOURCE.sync_scope(Arc::downgrade(source), validate)
    }

    pub(crate) fn parse_cached_rule_expression(source: &str) -> Result<Arc<Self>> {
        type ParsedRules = HashMap<String, (Weak<str>, Arc<CloudTerrastodonShellExpression>)>;
        static CACHE: OnceLock<RwLock<ParsedRules>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
        let owner = RULE_SOURCE.try_with(Clone::clone);
        if let Some((live, parsed)) = cache.read().unwrap_or_else(|p| p.into_inner()).get(source)
            && live.strong_count() > 0
        {
            return Ok(Arc::clone(parsed));
        }
        // Saved rules and their nested branches only use built-in syntax.
        let parsed = Arc::new(PARSE_CATALOGUE.sync_scope(None, || source.parse::<Self>())?);
        if let Ok(owner) = owner {
            let mut guard = cache.write().unwrap_or_else(|p| p.into_inner());
            guard.retain(|_, (live, _)| live.strong_count() > 0);
            guard.insert(source.to_owned(), (owner, Arc::clone(&parsed)));
        }
        Ok(parsed)
    }

    fn rule_evaluation_cache() -> Result<WorkCache> {
        static CACHE: Mutex<Option<WorkCache>> = Mutex::new(None);
        let mut guard = CACHE
            .lock()
            .map_err(|_| eyre::eyre!("rule evaluation cache lock poisoned"))?;
        if let Some(cache) = guard.as_ref() {
            return Ok(cache.clone());
        }
        let cache = WorkCache::temporary()?;
        *guard = Some(cache.clone());
        Ok(cache)
    }

    /// Evaluate this expression inside the isolated rule-evaluation subshell.
    ///
    /// Stops early as soon as a `permit` or `deny` decision is emitted into `rule_eval`.
    pub(crate) fn invoke_in_rule_evaluation<'a>(
        &'a self,
        cancellation: &'a CancellationScope,
        variables: &'a mut ShellVariables,
        rule_eval: &'a RuleEvaluationContext,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let executor = CloudTerrastodonExecutor::new(
                Self::rule_evaluation_cache()?,
                Arc::new(AnonymousAuthenticationProvider),
                cancellation.clone(),
            );
            self.invoke_in_rule_evaluation_with_executor(
                &executor,
                self.input.as_ref().map(CliOutput::clone_value),
                variables,
                rule_eval,
            )
            .await
        })
    }

    pub(crate) fn invoke_in_rule_evaluation_with_executor<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
        initial_input: Option<CliOutput>,
        variables: &'a mut ShellVariables,
        rule_eval: &'a RuleEvaluationContext,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let mut skip = 0;
            let mut initial_input = initial_input;
            if let Some((steps, consumed)) = self.request_path() {
                let legacy = RuleRequestPath::legacy(&steps);
                if let Some(ShellCommand::Is(test)) = self
                    .commands
                    .get(consumed)
                    .and_then(|stage| stage.args().shell_command())
                {
                    let path = legacy.unwrap_or(RuleRequestPath::Request(steps));
                    initial_input = Some(CliOutput::facet(test.compare(&path, rule_eval)?));
                    skip = consumed + 1;
                } else if let Some(path) = legacy {
                    initial_input = Some(CliOutput::facet(
                        path.resolve(rule_eval)?
                            .ok_or_else(|| eyre::eyre!("Missing request field"))?,
                    ));
                    skip = consumed;
                }
            }
            let rewrite = if skip > 0 {
                None
            } else {
                self.preflight_with_input(initial_input.as_ref(), Some(variables), None)?
            };
            let first_command = rewrite
                .as_ref()
                .map_or(skip, PipelineRewrite::first_command);
            let mut input = match rewrite {
                Some(rewrite) => {
                    executor.cancellation().bail_if_cancelled()?;
                    Some(rewrite.evaluate(executor.cancellation())?)
                }
                None => initial_input,
            };
            for stage in self.commands.iter().skip(first_command) {
                executor.cancellation().bail_if_cancelled()?;
                if rule_eval.has_decision() {
                    break;
                }
                let output = match stage.args() {
                    ShellStageCommand::Shell(args, ..) => args
                        .invoke_in_rule_evaluation(executor, input, variables, rule_eval)
                        .await
                        .wrap_err_with(|| {
                            format!(
                                "Executing rule stage {} (`{}`)",
                                stage.position, stage.command_path
                            )
                        })?,
                    ShellStageCommand::Registered(_) | ShellStageCommand::Foreign(_) => {
                        bail!(
                            "Shell stage {} (`{}`) is unavailable in the rule-evaluation context",
                            stage.position,
                            stage.command_path
                        );
                    }
                };
                input = Some(output);
                if rule_eval.has_decision() {
                    return Ok(input.unwrap_or_else(CliOutput::none));
                }
            }
            let mut last = input.unwrap_or_else(CliOutput::none);
            for statement in &self.following_statements {
                if rule_eval.has_decision() {
                    break;
                }
                executor.cancellation().bail_if_cancelled()?;
                last = statement
                    .invoke_in_rule_evaluation_with_executor(
                        executor,
                        statement.input.as_ref().map(CliOutput::clone_value),
                        variables,
                        rule_eval,
                    )
                    .await?;
            }
            Ok(last)
        })
    }

    fn default_shell_context(origin: ExecutionOrigin) -> CloudTerrastodonShellContext {
        match origin {
            ExecutionOrigin::User => CloudTerrastodonShellContext::terminal(),
            ExecutionOrigin::Agent => CloudTerrastodonShellContext::agent_chat(true, true),
        }
    }

    /// Evaluate the executable stages using only the parsed command and static preflight.
    pub fn approval_evaluations(
        mut self,
        policy: &AgentApprovalPolicy,
    ) -> Result<Vec<AgentShellStageEvaluation>> {
        self.review_stages(None)?
            .into_iter()
            .map(|stage| stage.evaluate(policy))
            .collect()
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.prepare(executor).await?.invoke(executor).await
    }

    /// Review the executable stages without resolving an account or doing a read.
    pub fn review_read_only(self) -> Result<Vec<AgentShellStage>> {
        self.review(AgentShellStage::require_read_only)
    }

    /// Classify the executable plan without resolving accounts or running commands.
    pub fn is_read_only(&mut self) -> Result<bool> {
        self.is_read_only_in(None)
    }

    /// Classify a pipeline using the notebook's current variable schemas.
    pub fn is_read_only_with_variables(&mut self, variables: &ShellVariables) -> Result<bool> {
        self.is_read_only_in(Some(variables))
    }

    fn is_read_only_in(&mut self, variables: Option<&ShellVariables>) -> Result<bool> {
        for stage in self.review_stages(variables)? {
            if !stage.is_read_only()? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Review a notebook pipeline, enforcing notebook shell-context requirements.
    pub fn review_notebook(mut self) -> Result<Vec<AgentShellStage>> {
        if self.standalone_azure_login().is_some() {
            return self.review_stages(None);
        }
        ensure!(
            !self.contains_azure_login()?,
            "account login azure must run as a standalone notebook command"
        );
        self.review(Self::require_notebook_context)
    }

    /// Review a notebook cell. Schema inspection followed only by presentation needs no review.
    pub fn review_notebook_with_variables(
        mut self,
        variables: &ShellVariables,
    ) -> Result<Option<Vec<AgentShellStage>>> {
        ensure!(
            self.standalone_azure_login().is_some() || !self.contains_azure_login()?,
            "account login azure must run as a standalone notebook command"
        );
        if !self.following_statements.is_empty() {
            let following = std::mem::take(&mut self.following_statements);
            let mut stages = self
                .review_notebook_with_variables(variables)?
                .unwrap_or_default();
            for next in following {
                stages.extend(
                    next.review_notebook_with_variables(variables)?
                        .unwrap_or_default(),
                );
            }
            return Ok((!stages.is_empty()).then_some(stages));
        }
        let plan = self.planned_output(Some(variables), None)?;
        let mut stages = self.planned_stages(&plan)?;
        // A human approves concrete provider arguments before a notebook cell runs.
        // Only a saved value can be reviewed without executing upstream operations.
        for (index, stage) in stages.iter_mut().enumerate() {
            if !stage.will_execute || !stage.needs_pipeline_input || stage.run_as.is_some() {
                continue;
            }
            let saved = match self.commands.first().and_then(|s| s.args().shell_command()) {
                Some(ShellCommand::Variable(args)) if index == 1 => match &args.command {
                    VariableSubcommand::Show(show) => variables.get(&show.name),
                    _ => None,
                },
                _ => None,
            };
            let command = &mut self.commands[index];
            if !matches!(command.args(), ShellStageCommand::Foreign(_)) {
                continue;
            };
            let value = saved.ok_or_else(|| eyre::eyre!("Save the text in a separate cell, then run $reply | {} to approve the exact text", stage.command))?;
            stage.set_pipeline_input(
                crate::pipeline_authorization::pipeline_input(value)?,
                crate::stream_consumption::StreamConsumption::Bind,
            );
            *stage = command.review_operand(value, stage.clone())?;
        }
        if plan.rewrite.as_ref().is_some_and(|inspection| {
            matches!(inspection, PipelineRewrite::Inspect { .. })
                && self.commands[inspection.position()..]
                    .iter()
                    .all(|stage| matches!(stage.args().shell_command(), Some(ShellCommand::As(_))))
        }) {
            return Ok(None);
        }
        if self.standalone_azure_login().is_some() {
            return Ok(Some(stages));
        }
        let stages = self.expand_reviews(stages, &plan, Some(variables), false, None)?;
        for stage in stages.iter().filter(|stage| stage.will_execute) {
            Self::require_notebook_context(stage)?;
        }
        Ok(Some(stages))
    }

    fn review(mut self, admit: fn(&AgentShellStage) -> Result<()>) -> Result<Vec<AgentShellStage>> {
        let stages = self.review_stages(None)?;
        for stage in &stages {
            admit(stage)?;
        }
        Ok(stages)
    }

    pub(crate) fn review_stages(
        &mut self,
        variables: Option<&ShellVariables>,
    ) -> Result<Vec<AgentShellStage>> {
        self.review_tree(variables, self.input.is_some(), None)
    }
    fn review_tree(
        &self,
        variables: Option<&ShellVariables>,
        present: bool,
        caller: Option<ShellRunAs>,
    ) -> Result<Vec<AgentShellStage>> {
        let plan = self.preview_plan(present, variables)?;
        let stages = self
            .commands
            .iter()
            .map(|s| s.review(caller, Some(&plan)))
            .collect::<Result<Vec<_>>>()?;
        self.expand_reviews(stages, &plan, variables, present, caller)
    }
    fn expand_reviews(
        &self,
        reviews: Vec<AgentShellStage>,
        plan: &PlannedPipeline,
        variables: Option<&ShellVariables>,
        mut present: bool,
        caller: Option<ShellRunAs>,
    ) -> Result<Vec<AgentShellStage>> {
        let mut stages = Vec::new();
        for (parsed, stage) in self.commands.iter().zip(reviews) {
            let active = stage.will_execute;
            stages.push(stage);
            if !active {
                continue;
            }
            Self::expand_children(
                parsed,
                plan.rows_at(parsed.position),
                variables,
                present,
                caller,
                &mut stages,
            )?;
            present = true;
        }
        for next in &self.following_statements {
            stages.extend(next.review_tree(variables, false, caller)?);
        }
        Ok(stages)
    }

    fn expand_children(
        parsed: &ShellPipelineStage,
        planned_rows: Option<&[Vec<ShellReviewStep>]>,
        variables: Option<&ShellVariables>,
        present: bool,
        caller: Option<ShellRunAs>,
        stages: &mut Vec<AgentShellStage>,
    ) -> Result<()> {
        let nested = match parsed.args().shell_command() {
            Some(ShellCommand::RunAs(args)) => Some(args.identity),
            _ => caller,
        };
        let children = parsed.args().children()?;
        for expr in children.expressions() {
            stages.extend(expr.review_tree(variables, present, nested)?);
        }
        Self::expand_rows(
            planned_rows.unwrap_or_else(|| children.pipelines()),
            variables,
            nested,
            stages,
        )
    }

    // A bound row can change argument values, never the fixed command path.
    // Review each potential operation even when a later template stage may
    // inspect its shape instead of executing it for a particular row.
    fn expand_rows(
        pipelines: &[Vec<ShellReviewStep>],
        variables: Option<&ShellVariables>,
        caller: Option<ShellRunAs>,
        stages: &mut Vec<AgentShellStage>,
    ) -> Result<()> {
        for pipeline in pipelines {
            for (index, step) in pipeline.iter().enumerate() {
                match step {
                    ShellReviewStep::Concrete(command, plan) => {
                        let stage = command.review(caller, plan.as_deref())?;
                        let active = stage.will_execute;
                        stages.push(stage);
                        if active {
                            Self::expand_children(
                                command,
                                plan.as_ref()
                                    .and_then(|plan| plan.rows_at(command.position)),
                                variables,
                                index > 0,
                                caller,
                                stages,
                            )?;
                        }
                    }
                    ShellReviewStep::Row(stage, nested) => {
                        let mut stage = stage.as_ref().clone();
                        stage.run_as = caller;
                        stages.push(stage);
                        Self::expand_rows(nested, variables, caller, stages)?;
                    }
                    ShellReviewStep::Deferred(command) => {
                        let mut stage = ShellReviewStep::deferred(command);
                        stage.run_as = caller;
                        stages.push(stage);
                    }
                    ShellReviewStep::Provider(stage) => {
                        let mut stage = stage.as_ref().clone();
                        stage.run_as = caller;
                        stages.push(stage);
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn preview_plan(
        &self,
        inherited: bool,
        variables: Option<&ShellVariables>,
    ) -> Result<PlannedPipeline> {
        if inherited {
            self.plan_pipeline(PipelineInput::UnknownShape, variables, None)
        } else {
            self.planned_output(variables, None)
        }
    }

    #[cfg(test)]
    /// A condition and both branches inherit the enclosing pipeline input.
    /// Preflight has metadata for it, but must never execute a producer to obtain it.
    pub(crate) fn review_with_inherited_input(
        &self,
        variables: Option<&ShellVariables>,
    ) -> Result<Vec<AgentShellStage>> {
        let plan = self.plan_pipeline(PipelineInput::UnknownShape, variables, None)?;
        self.planned_stages(&plan)
    }

    fn planned_stages(&self, plan: &PlannedPipeline) -> Result<Vec<AgentShellStage>> {
        self.commands
            .iter()
            .map(|stage| stage.review(None, Some(plan)))
            .collect()
    }

    /// Validate the pipeline and resolve account selectors for the stages that run.
    pub async fn prepare(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        let context = Self::default_shell_context(executor.origin());
        self.prepare_in(
            executor,
            None,
            None,
            None,
            context,
            &Self::default_rule_store(executor),
        )
        .await
    }

    fn default_rule_store(executor: &CloudTerrastodonExecutor) -> AgentApprovalStore {
        AgentApprovalStore::for_demo_scope(executor.account_scope().map(|s| s.account_id()))
    }

    /// Prepare a pipeline that may only read and transform data.
    pub async fn prepare_read_only(
        self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        self.prepare_read_only_in(
            executor,
            tool_results,
            None,
            &Self::default_rule_store(executor),
        )
        .await
    }

    pub(crate) async fn prepare_read_only_in(
        self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
        variables: Option<&ShellVariables>,
        rule_store: &AgentApprovalStore,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        let context = Self::default_shell_context(executor.origin());
        self.prepare_in(
            executor,
            tool_results,
            variables,
            Some(AgentShellStage::require_read_only),
            context,
            rule_store,
        )
        .await
    }

    /// Prepare a user's notebook expression for manual execution in a human shell workspace.
    pub async fn prepare_notebook(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        self.prepare_notebook_with_variables(executor, None, false)
            .await
    }

    /// Prepare a notebook cell with its saved variable schemas and evaluation mode.
    pub async fn prepare_notebook_with_variables(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        read_only: bool,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        self.prepare_notebook_with_variables_in(
            executor,
            variables,
            read_only,
            &Self::default_rule_store(executor),
        )
        .await
    }

    /// Prepare a cell against a specific rule and notebook store.
    pub async fn prepare_notebook_with_variables_in(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        read_only: bool,
        rule_store: &AgentApprovalStore,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        let shell_context = CloudTerrastodonShellContext::notebook();
        if executor.origin() == ExecutionOrigin::Agent {
            ensure!(
                !read_only && crate::ShellRunAs::uses_notebook_policy(executor),
                "Agent notebook runs require an explicit play with a notebook authorization policy"
            );
            ensure!(
                !self.contains_azure_login()?,
                "Interactive sign-in requires a human notebook run"
            );
            return self
                .prepare_in(executor, None, variables, None, shell_context, rule_store)
                .await;
        }
        if !read_only {
            if let Some(login) = self.standalone_azure_login() {
                let plan = self.planned_output(variables, None)?;
                let mut stages = self.planned_stages(&plan)?;
                let command = &self.commands[0];
                let stage = &mut stages[0];
                stage.begin_attempt();
                let resolved = AgentShellCommand::resolve(&stage.command)?;
                resolved.require_context(&shell_context).wrap_err_with(|| {
                    format!(
                        "Shell stage {} (`{}`)",
                        command.position, command.command_path
                    )
                })?;
                let sign_in = login
                    .prepare_notebook(executor)
                    .wrap_err("Preparing notebook account sign-in")?;
                command
                    .args()
                    .canonicalize_arguments(stage, executor)
                    .await?;
                Self::ensure_resolved_account_slot(
                    stage,
                    sign_in.authentication().account_id,
                    Some(sign_in.alias.as_str()),
                    executor,
                );
                stage.resolved_scope =
                    Some(ResolvedAuthenticationScope::Azure(sign_in.authentication()));
                stage.notes.push(if sign_in.reauthenticate {
                    "Opens an account reauthentication widget in the notebook.".to_owned()
                } else {
                    "Opens an account sign-in widget in the notebook.".to_owned()
                });
                return Ok(CloudTerrastodonPreparedShellExpression {
                    execution: ShellExecutionPlan::NotebookAccountSignIn(sign_in),
                    metadata: stages,
                    needs_work_cache: false,
                });
            }
            ensure!(
                !self.contains_azure_login()?,
                "account login azure must run as a standalone notebook command"
            );
        }
        let admit = read_only
            .then_some(AgentShellStage::require_read_only as fn(&AgentShellStage) -> Result<()>);
        self.prepare_in(executor, None, variables, admit, shell_context, rule_store)
            .await
    }

    fn standalone_azure_login(&self) -> Option<&AccountLoginAzureArgs> {
        if self.commands.len() != 1 || !self.following_statements.is_empty() || self.input.is_some()
        {
            return None;
        }
        let ShellCommand::Account(account) = self.commands[0].args().shell_command()? else {
            return None;
        };
        account.azure_login()
    }

    fn contains_azure_login(&self) -> Result<bool> {
        fn command(stage: &ShellPipelineStage) -> Result<bool> {
            if matches!(
                stage.args().shell_command(),
                Some(ShellCommand::Account(account)) if account.azure_login().is_some()
            ) {
                return Ok(true);
            }
            let children = stage.args().children()?;
            for child in children.expressions() {
                if child.contains_azure_login()? {
                    return Ok(true);
                }
            }
            rows(children.pipelines())
        }
        fn rows(pipelines: &[Vec<ShellReviewStep>]) -> Result<bool> {
            for step in pipelines.iter().flatten() {
                if match step {
                    ShellReviewStep::Concrete(stage, _) => command(stage)?,
                    ShellReviewStep::Row(_, nested) => rows(nested)?,
                    ShellReviewStep::Deferred(command) => {
                        command.registration.shape == AccountLoginAzureArgs::SHAPE
                    }
                    ShellReviewStep::Provider(_) => false,
                } {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        for statement in std::iter::once(self).chain(&self.following_statements) {
            for stage in &statement.commands {
                if command(stage)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Resolve a pipeline against the saved results belonging to the current chat thread.
    pub async fn prepare_with_tool_results(
        self,
        executor: &CloudTerrastodonExecutor,
        tool_results: &ShellToolResults,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        let context = Self::default_shell_context(executor.origin());
        self.prepare_in(
            executor,
            Some(tool_results),
            None,
            None,
            context,
            &Self::default_rule_store(executor),
        )
        .await
    }

    fn ensure_resolved_account_slot(
        stage: &mut AgentShellStage,
        account_id: CloudTerrastodonAccountId,
        known_alias: Option<&str>,
        executor: &CloudTerrastodonExecutor,
    ) {
        let canonical_id = account_id.to_string();
        let alias = known_alias.map(str::to_owned).or_else(|| {
            executor
                .lookup_account_metadata(&CloudTerrastodonAccountArgument::Id(account_id))
                .ok()
                .flatten()
                .map(|profile| profile.alias.to_string())
        });
        let presented = stage
            .presented_arguments
            .get_or_insert_with(|| PresentedOperationArguments { slots: Vec::new() });
        let slot = if let Some(slot) = presented
            .slots
            .iter_mut()
            .find(|slot| slot.path.as_slice() == ["account"])
        {
            slot
        } else {
            presented.slots.push(PresentedArgumentSlot {
                path: vec!["account".to_owned()],
                display: canonical_id.clone(),
                canonical_value: canonical_id.clone(),
                choices: vec![ArgumentPresentationChoice {
                    label: canonical_id.clone(),
                    value: canonical_id.clone(),
                    is_canonical: true,
                }],
                unresolved_note: None,
            });
            let last = presented.slots.len() - 1;
            &mut presented.slots[last]
        };
        if slot.unresolved_note.is_some() || slot.choices.len() < 2 {
            slot.canonical_value = canonical_id.clone();
            slot.unresolved_note = None;
            if let Some(alias) = alias {
                slot.display = alias.clone();
                slot.choices = vec![
                    ArgumentPresentationChoice {
                        label: alias.clone(),
                        value: alias,
                        is_canonical: false,
                    },
                    ArgumentPresentationChoice {
                        label: canonical_id.clone(),
                        value: canonical_id,
                        is_canonical: true,
                    },
                ];
            }
        }
    }

    fn require_notebook_context(stage: &AgentShellStage) -> Result<()> {
        if !stage.will_execute {
            return Ok(());
        }
        stage.require_context(&CloudTerrastodonShellContext::notebook())
    }

    pub(crate) fn prepare_in<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        tool_results: Option<&'a ShellToolResults>,
        variables: Option<&'a ShellVariables>,
        admit: Option<fn(&AgentShellStage) -> Result<()>>,
        shell_context: CloudTerrastodonShellContext,
        rule_store: &'a AgentApprovalStore,
    ) -> ExecutionFuture<'a, CloudTerrastodonPreparedShellExpression> {
        Box::pin(async move {
            let plan = self
                .prepare_statement(
                    executor,
                    tool_results,
                    variables,
                    admit,
                    shell_context,
                    None,
                    false,
                    rule_store,
                )
                .await?;
            ShellScopeAnalyzer::new(variables).analyze_prepared(&plan)?;
            Ok(plan)
        })
    }
    #[allow(
        clippy::too_many_arguments,
        reason = "Nested planning preserves caller and pipeline input independently"
    )]
    pub(crate) fn prepare_statement<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        tool_results: Option<&'a ShellToolResults>,
        variables: Option<&'a ShellVariables>,
        admit: Option<fn(&AgentShellStage) -> Result<()>>,
        shell_context: CloudTerrastodonShellContext,
        caller: Option<ShellRunAs>,
        inherited: bool,
        rule_store: &'a AgentApprovalStore,
    ) -> ExecutionFuture<'a, CloudTerrastodonPreparedShellExpression> {
        Box::pin(async move {
            let plan = if inherited {
                self.plan_pipeline(PipelineInput::UnknownShape, variables, tool_results)?
            } else {
                self.planned_output(variables, tool_results)?
            };
            let standalone = self.commands.len() == 1
                && self.following_statements.is_empty()
                && self.input.is_none();

            let mut commands = self
                .commands
                .into_iter()
                .map(|stage| PreparedShellCall::lower(stage, caller, &plan))
                .collect::<Result<Vec<_>>>()?;
            let first_command = plan
                .rewrite
                .as_ref()
                .map_or(0, PipelineRewrite::first_command);
            // Inspection consumes the prefix as metadata only. It never becomes executable.
            let stages: Vec<_> = commands
                .drain(..first_command)
                .map(|c| c.into_parts().1)
                .collect();
            if let Some(admit) = admit {
                for stage in stages
                    .iter()
                    .chain(commands.iter().map(PreparedShellCall::review))
                    .filter(|s| s.will_execute)
                {
                    admit(stage)?;
                }
            }
            for command in &commands {
                let approval = command.review();
                if let Some(admit) = admit {
                    let mut rows = Vec::new();
                    Self::expand_rows(
                        plan.rows_at(command.position())
                            .unwrap_or(command.command().children()?.pipelines()),
                        variables,
                        caller,
                        &mut rows,
                    )?;
                    for stage in rows {
                        admit(&stage)?;
                    }
                }
                approval.require_context(&shell_context).wrap_err_with(|| {
                    format!(
                        "Shell stage {} (`{}`)",
                        command.position(),
                        approval.command
                    )
                })?;
                if (executor.origin() == ExecutionOrigin::Agent || approval.run_as.is_some())
                    && let Some(ShellCommand::Account(account)) = command.shell_command()
                    && let Some(login) = account.azure_login()
                {
                    ensure!(
                        standalone,
                        "account login azure must run as a standalone Agent Chat command"
                    );
                    let mut stage = approval.clone();
                    let sign_in = login
                        .prepare_agent(executor)
                        .wrap_err("Preparing account sign-in")?;
                    command
                        .command()
                        .canonicalize_arguments(&mut stage, executor)
                        .await?;
                    Self::ensure_resolved_account_slot(
                        &mut stage,
                        sign_in.authentication().account_id,
                        None,
                        executor,
                    );
                    stage.resolved_scope =
                        Some(ResolvedAuthenticationScope::Azure(sign_in.authentication()));
                    stage.notes.push(if sign_in.reauthenticate {
                        "Replaces the selected credential session and asks you to sign in."
                            .to_owned()
                    } else {
                        "Asks you to sign in with the selected account and credential source."
                            .to_owned()
                    });
                    return Ok(CloudTerrastodonPreparedShellExpression {
                        execution: ShellExecutionPlan::AgentAccountSignIn(sign_in),
                        metadata: vec![stage],
                        needs_work_cache: false,
                    });
                }
            }
            let PlannedPipeline {
                rewrite,
                output_shape,
                ..
            } = plan;
            let mut needs_work_cache = false;
            let mut upstream = if first_command == 0 {
                self.input.as_ref()
            } else {
                None
            };
            let mut present = inherited || upstream.is_some();
            for call in &mut commands {
                needs_work_cache |= call
                    .prepare(executor, variables, upstream, tool_results, rule_store)
                    .await
                    .wrap_err_with(|| {
                        format!(
                            "Preparing shell stage {} (`{}`)",
                            call.position(),
                            call.review().command
                        )
                    })?;
                needs_work_cache |= call
                    .prepare_children(
                        executor,
                        tool_results,
                        variables,
                        admit,
                        &shell_context,
                        present,
                        rule_store,
                    )
                    .await?;
                present = true;
                upstream = None;
                let stage = call.review();
                if let Some(admit) = admit {
                    admit(stage)?;
                }
            }
            let mut following = Vec::with_capacity(self.following_statements.len());
            for statement in self.following_statements {
                let prepared = statement
                    .prepare_statement(
                        executor,
                        tool_results,
                        variables,
                        admit,
                        shell_context.clone(),
                        caller,
                        false,
                        rule_store,
                    )
                    .await?;
                needs_work_cache |= prepared.needs_work_cache;

                following.push(prepared);
            }
            Ok(CloudTerrastodonPreparedShellExpression {
                execution: ShellExecutionPlan::Pipeline {
                    commands,
                    output_shape,
                    tool_results: tool_results.cloned(),
                    admit,
                    source: match rewrite {
                        Some(PipelineRewrite::Inspect { evaluate, .. }) => {
                            ShellPipelineSource::Inspection(evaluate)
                        }
                        Some(PipelineRewrite::Test { .. }) => ShellPipelineSource::Input(None),
                        None => ShellPipelineSource::Input(self.input.map(Box::new)),
                    },
                    following,
                },
                metadata: stages,
                needs_work_cache,
            })
        })
    }

    /// Infer the final statement's output without preparing or executing a command.
    pub(crate) fn notebook_output_type(
        &self,
        variables: Option<&ShellVariables>,
    ) -> Option<String> {
        let last = self.following_statements.last().unwrap_or(self);
        if let [only] = last.commands.as_slice()
            && matches!(only.args().shell_command(), Some(ShellCommand::RunAs(_)))
        {
            return only
                .args()
                .children()
                .ok()?
                .expressions()
                .next()?
                .notebook_output_type(variables);
        }
        let shape = last.planned_output(variables, None).ok()?.output_shape;
        match shape? {
            ShellPipelineShape::List(item) => Some(format!("Vec<{item}>")),
            ShellPipelineShape::Projection { fields, list } => {
                let fields = fields
                    .iter()
                    .map(|(name, ty)| format!("{name}: {ty}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(if list {
                    format!("Vec<{{{fields}}}>")
                } else {
                    format!("{{{fields}}}")
                })
            }
            other => other.source_shape().map(|shape| shape.to_string()),
        }
    }

    #[cfg(test)]
    fn preflight(
        &self,
        variables: Option<&ShellVariables>,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<Option<PipelineRewrite>> {
        Ok(self.planned_output(variables, tool_results)?.rewrite)
    }

    fn planned_output(
        &self,
        variables: Option<&ShellVariables>,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<PlannedPipeline> {
        if let Some(snapshot) = crate::mod_catalogue::live_catalogue()? {
            for command in &self.commands {
                if let ShellStageCommand::Foreign(call) = command.args() {
                    snapshot.require_active(&call.key)?;
                    continue;
                }
                let name = &command.approval()?.command;
                let owner = AgentShellCommand::resolve(name)?.mod_id();
                snapshot.require_builtin(owner, name)?;
            }
        }
        self.plan_with_input(self.input.as_ref(), variables, tool_results)
    }

    fn preflight_with_input(
        &self,
        initial_input: Option<&CliOutput>,
        variables: Option<&ShellVariables>,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<Option<PipelineRewrite>> {
        Ok(self
            .plan_with_input(initial_input, variables, tool_results)?
            .rewrite)
    }

    fn plan_with_input(
        &self,
        initial_input: Option<&CliOutput>,
        variables: Option<&ShellVariables>,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<PlannedPipeline> {
        let input = match initial_input {
            Some(input) => PipelineInput::from_output_shape(ShellPipelineShape::from_output(input)),
            None => PipelineInput::Absent,
        };
        self.plan_pipeline(input, variables, tool_results)
    }

    fn plan_pipeline(
        &self,
        input: PipelineInput,
        variables: Option<&ShellVariables>,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<PlannedPipeline> {
        Self::plan_stages(&self.commands, input, variables, tool_results)
    }

    pub(crate) fn plan_stages(
        commands: &[ShellPipelineStage],
        mut input: PipelineInput,
        variables: Option<&ShellVariables>,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<PlannedPipeline> {
        let mut plan = PlannedPipeline::default();
        for (index, stage) in commands.iter().enumerate() {
            if let PipelineBehavior::Forward(action) =
                PipelineBehavior::of(stage.args(), input.is_present())
            {
                action.validate(input.is_present(), index + 1 < commands.len())?;
                // Preserve absence, a known shape, or an unknown shape exactly.
                continue;
            }
            ensure!(
                index + 1 == commands.len()
                    || (index + 2 == commands.len()
                        && matches!(commands[index+1].args().shell_command(),Some(ShellCommand::Variable(v)) if v.assignment_name().is_some()))
                    || !matches!(
                        stage.args().shell_command(),
                        Some(ShellCommand::Background(_))
                    ),
                "background must be the final pipeline stage"
            );
            stage
                .args()
                .validate_pipeline_input(&input)
                .wrap_err_with(|| {
                    format!("shell stage {} (`{}`)", stage.position, stage.command_path)
                })?;
            if let Some(args) = stage.args().planning_arguments()?
                && let Some(planner) = RegisteredPipelinePlanner::for_shape(args.shape())?
            {
                match planner.plan(args, input).wrap_err_with(|| {
                    format!("shell stage {} (`{}`)", stage.position, stage.command_path)
                })? {
                    PipelineStagePlan::Rows(rows) => {
                        plan.rows.insert(stage.position, rows.pipelines);
                        input = PipelineInput::from_output_shape(rows.output_shape);
                    }
                    PipelineStagePlan::Call(function) => {
                        plan.methods.insert(stage.position, function);
                        input = PipelineInput::KnownShape(ShellPipelineShape::reflected(
                            function.output_shape,
                        ));
                    }
                    PipelineStagePlan::Invoke { output_shape } => {
                        input = PipelineInput::from_output_shape(output_shape);
                    }
                    PipelineStagePlan::Inspect {
                        output_shape,
                        evaluate,
                        kind,
                    } => {
                        input = PipelineInput::KnownShape(output_shape);
                        plan.rewrite = Some(PipelineRewrite::Inspect {
                            position: stage.position,
                            evaluate,
                            kind,
                        });
                    }
                }
                continue;
            }
            let Some(shell_command) = stage.args().shell_command() else {
                input = PipelineInput::from_output_shape(stage.args().static_source_shape());
                continue;
            };
            let has_input = input.is_present();
            let input_shape = input.into_known_shape();
            let output_shape = match shell_command {
                ShellCommand::Background(_) | ShellCommand::New(_) | ShellCommand::Snapshot(_) => {
                    ensure!(has_input, "stream command requires pipeline input");
                    input_shape
                }
                ShellCommand::Cancel(_) => {
                    ensure!(has_input, "cancel requires pipeline input");
                    Some(ShellPipelineShape::reflected(String::SHAPE))
                }
                ShellCommand::Scope(_) => Some(ShellPipelineShape::reflected(usize::SHAPE)),
                ShellCommand::Pause(_) => input_shape,
                ShellCommand::Pick(_) => {
                    ensure!(has_input, "pick requires input from a previous command");
                    input_shape
                        .map(ShellPipelineShape::picked_item)
                        .transpose()?
                        .flatten()
                }
                ShellCommand::Solicit(args) => {
                    ensure!(!has_input, "solicit cannot consume pipeline input");
                    Some(ShellPipelineShape::reflected(args.target.shape()))
                }
                ShellCommand::Disclose(_) | ShellCommand::As(_) => {
                    ensure!(
                        has_input,
                        "{} requires output from a previous command",
                        stage.command_path
                    );
                    input_shape
                }
                ShellCommand::From(args) => {
                    ensure!(
                        has_input,
                        "{} requires output from a previous command",
                        stage.command_path
                    );
                    args.static_output_shape()?
                }
                ShellCommand::Find(_) => {
                    ensure!(
                        has_input,
                        "find requires pipeline input. Use lines | find TERM. Run 'tutor search'."
                    );
                    input_shape.and_then(|shape| {
                        if shape.source_shape().is_some_and(|s| {
                            s.is_shape(String::SHAPE) || s.is_shape(Vec::<String>::SHAPE)
                        }) {
                            Some(ShellPipelineShape::reflected(Vec::<String>::SHAPE))
                        } else {
                            shape.materialized_rows()
                        }
                    })
                }
                ShellCommand::Chars(_) => {
                    ensure!(has_input, "chars requires text from a previous command");
                    Some(ShellPipelineShape::reflected(Vec::<char>::SHAPE))
                }
                ShellCommand::Read(a) => {
                    ensure!(has_input, "read requires open");
                    a.validate()?;
                    Some(ShellPipelineShape::reflected(if a.bytes() {
                        Vec::<u8>::SHAPE
                    } else {
                        String::SHAPE
                    }))
                }
                ShellCommand::Write(_) => {
                    ensure!(has_input, "write requires open");
                    Some(ShellPipelineShape::reflected(usize::SHAPE))
                }
                ShellCommand::Substring(_) => {
                    ensure!(has_input, "substring requires text from a previous command");
                    Some(ShellPipelineShape::reflected(String::SHAPE))
                }
                ShellCommand::Limit(_)
                | ShellCommand::Last(_)
                | ShellCommand::Reverse(_)
                | ShellCommand::Unique(_) => {
                    ensure!(
                        has_input,
                        "{} requires input from a previous command. Try lines | limit 5 or lines | last 5. Run 'tutor pipes'.",
                        stage.command_path
                    );
                    input_shape.and_then(ShellPipelineShape::materialized_rows)
                }
                ShellCommand::Count(_) => {
                    ensure!(has_input, "count requires input from a previous command");
                    input_shape
                        .and_then(ShellPipelineShape::materialized_rows)
                        .map(|_| ShellPipelineShape::reflected(usize::SHAPE))
                }
                ShellCommand::Sort(args) => {
                    ensure!(has_input, "sort requires input from a previous command");
                    args.validate()?;
                    input_shape.and_then(ShellPipelineShape::materialized_rows)
                }
                ShellCommand::Flatten(_) => {
                    ensure!(has_input, "flatten requires input from a previous command");
                    None
                }
                ShellCommand::Safety(args) => {
                    if args.tests_pipeline(index > 0)? {
                        ensure!(
                            plan.rewrite.is_none(),
                            "Use safety test before shape and only once per pipeline"
                        );
                        let mut stages = Vec::new();
                        for (offset, previous) in commands[..index].iter().enumerate() {
                            stages.push(previous.review(None, Some(&plan))?);
                            Self::expand_children(
                                previous,
                                plan.rows_at(previous.position),
                                variables,
                                offset > 0,
                                None,
                                &mut stages,
                            )?;
                        }
                        plan.rewrite = Some(PipelineRewrite::Test {
                            position: stage.position,
                            stages,
                        });
                    }
                    Some(args.static_source_shape())
                }
                ShellCommand::Assert(_) => {
                    ensure!(has_input, "assert requires input from a previous command");
                    Some(ShellPipelineShape::reflected(bool::SHAPE))
                }
                ShellCommand::Is(_) => {
                    ensure!(has_input, "is requires input from a previous command");
                    Some(ShellPipelineShape::reflected(bool::SHAPE))
                }
                ShellCommand::Variable(args) => match &args.command {
                    VariableSubcommand::Unset(_) => {
                        Some(ShellPipelineShape::reflected(bool::SHAPE))
                    }
                    VariableSubcommand::Set(_) => Some(ShellPipelineShape::reflected(Value::SHAPE)),
                    VariableSubcommand::Show(args) if crate::notebook_preflight::active() => {
                        crate::notebook_preflight::lookup(&args.name)?
                    }
                    VariableSubcommand::Show(args) => variables
                        .and_then(|variables| variables.get(&args.name))
                        .and_then(ShellPipelineShape::from_output),
                },
                ShellCommand::ToolResult(args) => match &args.command {
                    ToolResultSubcommand::List(_) => Some(ShellPipelineShape::reflected(
                        Vec::<ShellToolResultInfo>::SHAPE,
                    )),
                    ToolResultSubcommand::Show(args) => tool_results
                        .map(|results| results.output_shape(args.index))
                        .transpose()?
                        .flatten(),
                },
                ShellCommand::Extend(args) => {
                    ensure!(has_input, "extend requires a previous command");
                    let rows = PlannedRows::plan(
                        &args.program()?,
                        input_shape,
                        None,
                        ShellRowOperation::Extend,
                    )?;
                    plan.rows.insert(stage.position, rows.pipelines);
                    rows.output_shape
                }
                ShellCommand::Value(args) => args.static_output_shape()?,
                ShellCommand::Debug(_)
                | ShellCommand::Error(_)
                | ShellCommand::Info(_)
                | ShellCommand::Trace(_)
                | ShellCommand::Warn(_) => input_shape,
                _ => stage.args().static_source_shape(),
            };
            input = PipelineInput::from_output_shape(output_shape);
        }
        plan.output_shape = input.into_known_shape();
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalRule;
    use crate::AgentChatThreadId;
    use crate::SafetyArgs;
    use crate::SafetyCommand;
    use crate::ShellRuleEngine;
    use crate::ShellRuleEntry;
    use crate::ShellRuleExpression;
    use crate::shell_row_expression::ShellRowExpression;
    use crate::shell_row_program::ShellRowProgram;
    use crate::shell_row_scope::ShellRowScope;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_app::OutputPresentation;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::OperationAuthorizationDecision;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_registry::Effect;
    use facet::Facet;
    use facet_value::VObject;
    use jiff::Timestamp;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn assignments_need_explicit_statement_boundaries() -> Result<()> {
        for input in [
            "$a = 5\n$b = \"321\"",
            "$a = echo first\r\n  $b=2",
            "$a = 5\necho next",
            "$a = [1,2] $b=3",
            "var set a \"first\"\necho second",
        ] {
            let error = input
                .parse::<CloudTerrastodonShellExpression>()
                .err()
                .expect("missing semicolon");
            assert!(error.to_string().contains("semicolons"), "{error:#}");
        }
        let both = "$a = 5;\n$b = \"321\"".parse::<CloudTerrastodonShellExpression>()?;
        assert_eq!(both.following_statements.len(), 1);
        for source in [
            "echo 'one\n$b = literal'",
            "echo one\n | echo",
            "$a = [1,\n2]",
        ] {
            source.parse::<CloudTerrastodonShellExpression>()?;
        }
        let count = "$a = [1,2]\n | count".parse::<CloudTerrastodonShellExpression>()?;
        assert_eq!(
            count.commands.len(),
            3,
            "the pipeline must run before assignment"
        );
        Ok(())
    }

    #[test]
    fn exact_approval_pins_aliases_to_the_resolved_account_and_tenant() -> Result<()> {
        let account = "00000000-0000-0000-0000-000000000001";
        let tenant = "00000000-0000-0000-0000-000000000002";
        let alternate_account = "00000000-0000-0000-0000-000000000003";
        let invocation = "az rg list --account example --tenant example";
        let expression: CloudTerrastodonShellExpression = invocation.parse()?;
        let resolved_args = |account| -> Result<ShellPipelineStage> {
            let resolved: CloudTerrastodonShellExpression = format!(
                "azure resource-group list --tenant {tenant} --account {account} --auth-source azure-cli"
            )
            .parse()?;
            let stage = &resolved.commands[0];
            CloudTerrastodonShellExpression::parse_command(
                stage
                    .args()
                    .bound_arguments(&stage.approval()?.command)?
                    .into_iter()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect(),
                1,
            )
        };
        let pinned = resolved_args(account)?;
        let mut approved = expression.single_stage()?.clone();
        approved.pin_exact_arguments_from(pinned.approval()?)?;

        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().join("agent-chat"));
        store.enable_shell_rules(vec![approved.exact_permit_rule()?])?;
        let policy = store.load()?;
        assert_eq!(
            approved.evaluate(&policy)?.evaluation.effective_rule,
            AgentApprovalRule::Allow
        );
        assert_eq!(
            pinned
                .approval()?
                .evaluate(&policy)?
                .evaluation
                .effective_rule,
            AgentApprovalRule::Allow
        );

        let mut reassigned = expression.single_stage()?.clone();
        reassigned.pin_exact_arguments_from(resolved_args(alternate_account)?.approval()?)?;
        assert_eq!(
            reassigned.evaluate(&policy)?.evaluation.effective_rule,
            AgentApprovalRule::Ask
        );
        Ok(())
    }

    #[test]
    fn agent_rename_requires_the_current_thread_and_write_admission() -> Result<()> {
        let thread_id = AgentChatThreadId::new();
        let command = format!(r#"agent chat rename {thread_id} "A concise title""#);
        assert!(
            command
                .parse::<CloudTerrastodonShellExpression>()?
                .review_read_only()
                .is_err()
        );
        let notebook_stages = command
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook()?;
        assert_eq!(notebook_stages.len(), 1);
        assert_eq!(notebook_stages[0].command, "agent chat rename");
        let expression: CloudTerrastodonShellExpression = command.parse()?;
        let [stage]: [_; 1] = expression
            .commands
            .try_into()
            .unwrap_or_else(|_| panic!("expected one rename stage"));
        let prepared = CloudTerrastodonPreparedShellExpression {
            execution: ShellExecutionPlan::Pipeline {
                commands: vec![PreparedShellCall::lower(stage, None, &Default::default())?],
                output_shape: None,
                tool_results: None,
                admit: None,
                source: ShellPipelineSource::Input(None),
                following: Vec::new(),
            },
            metadata: vec![],
            needs_work_cache: false,
        };
        prepared.ensure_chat_thread_access(Some(thread_id))?;
        assert!(
            prepared
                .ensure_chat_thread_access(Some(AgentChatThreadId::new()))
                .is_err()
        );
        assert!(prepared.ensure_chat_thread_access(None).is_err());
        Ok(())
    }

    #[test]
    fn where_checks_variant_presence_and_preserves_literals_in_short_predicates() -> Result<()> {
        let mut namespace = VObject::new();
        namespace.insert("Entra", Value::from(VObject::new()));
        let mut row = VObject::new();
        row.insert("namespace", Value::from(namespace));
        row.insert("property", Value::from("some value, with & and |"));
        row.insert("some_other", Value::from(4));
        let row = Value::from(row);
        let scope = ShellRowScope::dynamic(&row, &row, None);

        for (predicate, expected) in [
            ("namespace.Entra", true),
            ("{$_.namespace.Entra}", true),
            ("namespace.Gitea", false),
            (r#"namespace has key "Entra""#, true),
            (r#"namespace has key "Gitea""#, false),
            (
                r#"property == "some value, with & and |", some_other == 4"#,
                true,
            ),
            (
                r#"property == "some value, with & and |", some_other == 5"#,
                false,
            ),
            ("namespace.Gitea && namespace.Gitea.instance == 4", false),
        ] {
            let pipeline: CloudTerrastodonShellExpression =
                format!("account list | where {predicate} | select alias").parse()?;
            let ShellCommand::Where(where_args) =
                pipeline.commands[1].args().shell_command().unwrap()
            else {
                bail!("expected a where stage");
            };
            let ShellRowProgram::Expression(ShellRowExpression::Value(expression)) =
                where_args.program()?
            else {
                bail!("expected a predicate expression");
            };
            assert_eq!(
                expression.evaluate(scope)?.as_bool(),
                Some(expected),
                "{predicate}"
            );
        }
        Ok(())
    }

    #[test]
    fn variable_shorthand_stores_the_projected_pipeline_result() -> Result<()> {
        for text in [
            "$item = $temp1.groups[0]",
            "var set item { $temp1.groups[0] }",
        ] {
            let stages = text
                .parse::<CloudTerrastodonShellExpression>()?
                .review_notebook()?;
            assert_eq!(
                stages
                    .iter()
                    .map(|stage| stage.invocation.as_str())
                    .collect::<Vec<_>>(),
                [
                    "variable show temp1",
                    "select -- groups",
                    "select -- 0",
                    "variable set -- item"
                ]
            );
        }

        let stages = "$item=4"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook()?;
        assert_eq!(stages[0].invocation, "value -- 4");
        assert_eq!(stages[1].invocation, "variable set -- item");
        assert!(
            "$item=4"
                .parse::<CloudTerrastodonShellExpression>()?
                .review_read_only()
                .is_err()
        );
        assert!(
            "var set item"
                .parse::<CloudTerrastodonShellExpression>()?
                .review_notebook()
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn rule_test_evaluates_explicit_flags_on_each_stage_without_resolving_accounts() -> Result<()> {
        let mut policy = AgentApprovalPolicy::default();
        let allow_personal: CloudTerrastodonShellExpression =
            "az rg list --account personal --tenant personal".parse()?;
        policy.add_shell_rule(
            "allow-rg-personal",
            allow_personal.single_stage()?.exact_permit_rule()?,
        )?;
        let expression = "az rg list --account=personal --tenant personal | select name | top 3"
            .parse::<CloudTerrastodonShellExpression>()?;
        let evaluated = expression.approval_evaluations(&policy)?;
        let [source, select, top] = evaluated.as_slice() else {
            panic!("expected three pipeline stages");
        };
        assert_eq!(source.stage.command, "azure resource-group list");
        assert_eq!(
            source.stage.arguments.len(),
            2,
            "defaults are omitted from matching"
        );
        assert_eq!(source.evaluation.effective_rule, AgentApprovalRule::Allow);
        assert_eq!(source.evaluation.matched_rule_ids, ["allow-rg-personal"]);
        assert_eq!(select.stage.invocation, "select name");
        assert_eq!(top.stage.command, "limit");

        let expression = "azure resource-group list --account personal --tenant work"
            .parse::<CloudTerrastodonShellExpression>()?;
        let evaluated = expression.approval_evaluations(&policy)?;
        assert_eq!(
            evaluated[0].evaluation.effective_rule,
            AgentApprovalRule::Ask
        );
        assert!(evaluated[0].evaluation.matched_rule_ids.is_empty());
        Ok(())
    }

    #[test]
    fn shell_rule_test_checks_a_proposed_edit_without_saving_it() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        let policy =
            store.enable_shell_rules(vec![crate::ShellRuleExpression::for_operation_decision(
                &AgentShellCommand::resolve("safety rule add")?.canonical_operation_name(),
                None,
                AgentApprovalRule::Deny,
            )?])?;
        let expression: CloudTerrastodonShellExpression =
            r#"safety rule test -- "safety rule add --command echo --action deny""#.parse()?;
        let evaluation = expression.single_stage()?.evaluate(&policy)?;
        assert_eq!(evaluation.evaluation.effective_rule, AgentApprovalRule::Ask);

        let [stage]: [_; 1] = expression
            .commands
            .try_into()
            .unwrap_or_else(|_| panic!("expected one policy test stage"));
        let ShellCommand::Safety(SafetyArgs {
            command: SafetyCommand::Rule(args),
        }) = stage.into_args().into_shell_command().unwrap()
        else {
            panic!("expected a safety rule command");
        };
        let output = CancellationToken::new()
            .with_scope(|scope| args.invoke_with_store(&scope, &store, ExecutionOrigin::User))?;
        let value = output.peek_facet().unwrap();
        let [evaluation] = value.get::<Vec<AgentShellStageEvaluation>>()?.as_slice() else {
            panic!("expected one speculative review");
        };
        assert_eq!(evaluation.stage.command, "safety rule add");
        assert_eq!(
            evaluation.evaluation.effective_rule,
            AgentApprovalRule::Deny
        );
        assert_eq!(store.load()?.shell_rules(), policy.shell_rules());
        Ok(())
    }

    #[test]
    fn rejects_malformed_expressions() {
        for input in [
            "az resource-group list --account work --tenant work --no-cache",
            "echo hello | top 0",
            "echo hello | unknown-command",
            "echo hello || echo goodbye",
            "echo hello |",
            "| echo hello",
            "pwsh -Command whoami",
        ] {
            assert!(
                input.parse::<CloudTerrastodonShellExpression>().is_err(),
                "{input}"
            );
        }
    }

    #[test]
    fn parses_bare_and_ct_prefixed_commands() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            "az resource-group list | top 2".parse()?;
        assert_eq!(
            expression.commands[0].approval()?.command,
            "azure resource-group list"
        );
        assert_eq!(expression.commands[1].approval()?.command, "limit");
        for input in ["ct az resource-group list", "echo next | ct echo"] {
            let expression = input.parse::<CloudTerrastodonShellExpression>()?;
            let last = expression.commands.last().unwrap().approval()?;
            assert!(!last.invocation.starts_with("ct "), "{}", last.invocation);
        }
        Ok(())
    }

    #[test]
    fn reports_the_position_and_invocation_of_a_disallowed_stage() -> Result<()> {
        let Err(error) = "echo sample | ct az rg browse".parse::<CloudTerrastodonShellExpression>()
        else {
            panic!("unregistered mounted leaf was accepted");
        };
        assert!(error.to_string().contains("Shell stage 2 (`az rg browse`)"));
        Ok(())
    }

    #[test]
    fn treats_each_unquoted_pipe_as_a_command_boundary() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            "echo 'one | two' | echo | top 2 | limit 1".parse()?;
        let [first, second, third, fourth] = expression.commands.as_slice() else {
            panic!("expected four commands");
        };
        assert!(
            matches!(first.args().shell_command().unwrap(), ShellCommand::Echo(args) if args.text == ["one | two"])
        );
        assert!(
            matches!(second.args().shell_command().unwrap(), ShellCommand::Echo(args) if args.text.is_empty())
        );
        assert!(
            matches!(third.args().shell_command().unwrap(), ShellCommand::Limit(args) if args.count.get() == 2)
        );
        assert!(
            matches!(fourth.args().shell_command().unwrap(), ShellCommand::Limit(args) if args.count.get() == 1)
        );
        Ok(())
    }

    #[test]
    fn preserves_quotes_across_token_and_command_parsing() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            r#"echo left" | "right '' "C:\Program Files\example" "a\"b\\c"|echo"#.parse()?;
        let ShellCommand::Echo(args) = expression.commands[0].args().shell_command().unwrap()
        else {
            panic!("expected an echo command");
        };
        assert_eq!(
            args.text,
            ["left | right", "", r"C:\Program Files\example", "a\"b\\c"]
        );
        assert_eq!(expression.commands.len(), 2);
        assert!(
            "echo 'oops"
                .parse::<CloudTerrastodonShellExpression>()
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn accepts_long_arguments_and_multiline_expressions() -> Result<()> {
        let value = format!("{}\nnext line", "é".repeat(5000));
        let expression: CloudTerrastodonShellExpression =
            format!("echo '{value}'\n|\n echo").parse()?;
        let ShellCommand::Echo(args) = expression.commands[0].args().shell_command().unwrap()
        else {
            panic!("expected an echo command");
        };
        assert_eq!(args.text, [value]);
        assert_eq!(expression.commands.len(), 2);
        Ok(())
    }

    #[test]
    fn parses_zero_based_saved_results_and_explicit_shape_depth() -> Result<()> {
        use crate::ShapeSubcommand;
        use crate::tool_result_command::ToolResultSubcommand;

        let expression: CloudTerrastodonShellExpression =
            "tool-result show 0 | shape --depth 2 | select members | limit 1".parse()?;
        let [first, second, ..] = expression.commands.as_slice() else {
            panic!("expected a result and projection");
        };
        assert!(matches!(
            first.args().shell_command().unwrap(),
            ShellCommand::ToolResult(args)
                if matches!(&args.command, ToolResultSubcommand::Show(show) if show.index == 0)
        ));
        assert!(matches!(
            second.args().shell_command().unwrap(),
            ShellCommand::Shape(args)
                if matches!(&args.command, ShapeSubcommand::Show(show) if show.depth == 2)
        ));
        Ok(())
    }

    #[test]
    fn shell_help_lists_and_describes_only_available_operations() -> Result<()> {
        use crate::shell_help_command::ShellHelpCommand;
        use cloud_terrastodon_app::OutputFormat;

        CancellationToken::new().with_scope(|scope| {
            let render_text = |output: &CliOutput| -> Result<String> {
                Ok(output
                    .render(Some(OutputFormat::Text), false, &scope)?
                    .unwrap())
            };
            let help = |input: &str| -> Result<CliOutput> {
                let expression: CloudTerrastodonShellExpression = input.parse()?;
                let [stage]: [_; 1] = expression
                    .commands
                    .try_into()
                    .unwrap_or_else(|_| panic!("expected one shell stage"));
                assert_eq!(stage.approval()?.command, "help");
                let ShellCommand::Help(args) = stage.into_args().into_shell_command().unwrap()
                else {
                    panic!("expected a help operation");
                };
                let (command, _, needs_cache) = args.prepare()?;
                assert_eq!(command.name, "help");
                assert!(!needs_cache);
                args.invoke(&scope)
            };

            let overview = help("help")?;
            let tree = overview.peek_facet().unwrap().get::<ShellHelpCommand>()?;
            assert!(tree.subcommands.iter().any(|command| {
                command.name == "map" && command.aliases.iter().any(|alias| alias == "%")
            }));
            let overview = render_text(&overview)?;
            assert!(overview.contains("help list --short"));
            assert!(overview.contains("map / %"));
            assert!(overview.contains("select / project"));

            let list = help("help list --short")?;
            let paths = list.peek_facet().unwrap().get::<Vec<String>>()?;
            assert!(paths.iter().any(|path| path == "help"));
            assert!(paths.iter().any(|path| path == "azure resource-group list"));
            assert!(!paths.iter().any(|path| path.contains("browse")));
            let text = render_text(&list)?;
            assert!(text.lines().eq(paths.iter().map(String::as_str)));

            let details = help("help az rg list")?;
            for duplicate in ["help az rg list --help", "ct help az rg list -h"] {
                let result = help(duplicate)?;
                assert_eq!(
                    result.peek_facet().unwrap().get::<ShellHelpCommand>()?.path,
                    "azure resource-group list"
                );
            }
            let leaf = details.peek_facet().unwrap().get::<ShellHelpCommand>()?;
            assert_eq!(leaf.path, "azure resource-group list");
            assert!(leaf.subcommands.is_empty());
            assert!(
                leaf.arguments
                    .iter()
                    .any(|argument| argument.flags.iter().any(|flag| flag == "--tenant"))
            );
            let details = render_text(&details)?;
            assert!(details.contains("azure resource-group list"));
            assert!(details.contains("--account"));
            assert!(details.contains("--tenant"));
            assert!(!details.contains('\u{1b}'));
            assert!(help("help az rg browse").is_err());
            assert!(help("help --short").is_err());
            assert!(help("help list --short --text").is_err());

            for input in [
                "help list safety rule",
                "safety rule help list",
                "safety rule --help",
            ] {
                let output = help(input)?;
                let tree = output.peek_facet().unwrap().get::<ShellHelpCommand>()?;
                assert_eq!(tree.path, "safety rule");
                assert_eq!(tree.subcommands.len(), 6);
                let text = render_text(&output)?;
                assert!(text.contains("safety rule add"));
                assert!(text.contains("safety rule list"));
                assert!(text.contains("safety rule test"));
                assert!(!text.contains("azure resource-group list"));
            }
            let output = help("safety rule help list --short")?;
            assert_eq!(
                output.peek_facet().unwrap().get::<Vec<String>>()?,
                &[
                    "safety rule add",
                    "safety rule convert",
                    "safety rule list",
                    "safety rule show",
                    "safety rule template",
                    "safety rule test"
                ]
            );
            let output = help("safety rule add --help")?;
            let leaf = output.peek_facet().unwrap().get::<ShellHelpCommand>()?;
            assert_eq!(leaf.path, "safety rule add");
            let text = render_text(&output)?;
            assert!(text.contains("--exact-arguments"));
            assert!(!text.contains("safety rule test"));
            let output = help("help safety rule list")?;
            let text = render_text(&output)?;
            assert!(text.contains("safety rule list"));
            assert!(!text.contains("--exact-arguments"));
            let output = help("--help")?;
            let text = render_text(&output)?;
            assert!(text.contains("Shell commands"));

            // Agent-context help omits human-workspace-only and rule-evaluation-only commands.
            let agent_list = HelpCommand {
                command: vec!["list".to_owned()],
                short: true,
                text: false,
            }
            .invoke_in_context(
                Some(&CloudTerrastodonShellContext::agent_chat(true, true)),
                &scope,
            )?;
            let agent_paths = agent_list.peek_facet().unwrap().get::<Vec<String>>()?;
            assert!(agent_paths.iter().any(|path| path == "where"));
            assert!(!agent_paths.iter().any(|path| path == "for-each"));
            assert!(!agent_paths.iter().any(|path| path == "variable set"));
            assert!(!agent_paths.iter().any(|path| path == "permit"));

            // Unknown subcommands beneath a valid family name the attempted subcommand and suggest scoped help.
            let unknown_subcommand = "azure dev-ops user search --help"
                .parse::<CloudTerrastodonShellExpression>()
                .err()
                .unwrap();
            let message = format!("{unknown_subcommand:#}");
            assert!(message.contains("`azure dev-ops user`"));
            assert!(message.contains("help list azure dev-ops --short"));
            let output = help("help --help")?;
            let text = render_text(&output)?;
            assert!(text.contains("Show only command paths"));

            // Both shell built-ins and registered commands produce genuine Figue ANSI help
            // in styled previews (and `| as ansi`) while keeping plain text and `help --text`
            // free of escape sequences.
            for (input, expected_summary, expected_token) in [
                (
                    "variable set --help",
                    "Store a value or the preceding pipeline's typed result.",
                    "<NAME>",
                ),
                (
                    "var set --help",
                    "Store a value or the preceding pipeline's typed result.",
                    "<JSON>",
                ),
                ("help variable set", "Workspace variable name.", "<NAME>"),
                (
                    "safety rule add --help",
                    "Propose a `ct` shell authorization rule",
                    "--exact-arguments",
                ),
                ("run-as --help", "agent permissions", "USAGE:"),
            ] {
                let output = help(input)?;
                let styled = output
                    .render_styled_preview(OutputFormat::Text, &scope)?
                    .unwrap();
                assert!(
                    styled.contains("\x1b["),
                    "{input} styled preview missed Figue ANSI sequences:\n{styled}"
                );
                assert!(
                    styled.contains("\x1b[32m"),
                    "{input} styled preview missed Figue green option/arg styling:\n{styled}"
                );
                let plain = render_text(&output)?;
                assert!(
                    !plain.contains('\x1b'),
                    "{input} plain text leaked ANSI:\n{plain}"
                );
                assert!(plain.contains("USAGE:"), "{input} missed USAGE:\n{plain}");
                assert!(
                    plain.contains(expected_summary),
                    "{input} missed summary {expected_summary:?}:\n{plain}"
                );
                assert!(
                    plain.contains(expected_token),
                    "{input} missed token {expected_token:?}:\n{plain}"
                );
                assert_eq!(strip_ansi_escapes::strip_str(&styled), plain);

                let ansi = output
                    .render(Some(OutputFormat::Ansi), false, &scope)?
                    .unwrap();
                assert_eq!(ansi, styled);
            }

            let plain_help_value = help("help --text variable set")?;
            let plain_string = plain_help_value.peek_facet().unwrap().get::<String>()?;
            assert!(!plain_string.contains('\x1b'));
            assert!(plain_string.contains("USAGE:"));
            assert!(plain_string.contains("<NAME>"));
            Ok(())
        })
    }

    #[test]
    fn help_suffix_respects_positional_separator() -> Result<()> {
        let expression: CloudTerrastodonShellExpression = "echo -- --help".parse()?;
        let [stage] = expression.commands.as_slice() else {
            panic!("expected one shell stage");
        };
        assert_eq!(stage.approval()?.command, "echo");
        assert!(
            matches!(stage.args().shell_command().unwrap(), ShellCommand::Echo(args) if args.text == ["--help"])
        );
        Ok(())
    }

    #[test]
    fn help_shape_inspection_preserves_command_lookup() -> Result<()> {
        use crate::shell_help_argument::ShellHelpArgument;

        CancellationToken::new().with_scope(|scope| {
            let invocation = "safety rule add --help | select arguments";
            let valid: CloudTerrastodonShellExpression = format!("{invocation} | shape").parse()?;
            let rewrite = valid.preflight(None, None)?.unwrap();
            let described = rewrite.evaluate(&scope)?;
            let types = described
                .peek_facet()
                .unwrap()
                .get::<Vec<crate::ShellShapeType>>()?;
            assert_eq!(
                types[0].type_name,
                Vec::<ShellHelpArgument>::SHAPE.type_name().to_string(),
            );

            let expression: CloudTerrastodonShellExpression = invocation.parse()?;
            let [help, select]: [_; 2] = expression
                .commands
                .try_into()
                .unwrap_or_else(|_| panic!("expected two shell stages"));
            let ShellCommand::Help(help) = help.into_args().into_shell_command().unwrap() else {
                panic!("expected scoped help");
            };
            let ShellCommand::Select(select) = select.into_args().into_shell_command().unwrap()
            else {
                panic!("expected select");
            };
            let output = select.invoke(Some(help.invoke(&scope)?), &scope)?;
            let arguments = output
                .peek_facet()
                .unwrap()
                .get::<Vec<ShellHelpArgument>>()?;
            assert!(arguments.iter().any(|arg| arg.name == "exact_arguments"));

            let unknown: CloudTerrastodonShellExpression = "help nonexistent | shape".parse()?;
            assert!(unknown.preflight(None, None).is_err());
            Ok(())
        })
    }

    #[test]
    fn statically_inspects_azure_output_without_an_account_or_resource_group_read() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            for (prefix, expected_type) in [
                ("az resource-group list", "AzureResourceGroup"),
                ("az resource-group list | limit 3", "AzureResourceGroup"),
                ("az resource-group list | where name", "AzureResourceGroup"),
                (
                    "az resource-group list | where { echo true } | var set groups",
                    "AzureResourceGroup",
                ),
                (
                    "az resource-group list | where name | select name",
                    "AzureResourceGroupName",
                ),
                (
                    "az resource-group list | select name",
                    "AzureResourceGroupName",
                ),
                (
                    "az resource-group list | limit 3 | select name",
                    "AzureResourceGroupName",
                ),
                (
                    "az resource-group list | select name | limit 3",
                    "AzureResourceGroupName",
                ),
                (
                    "az resource-group list | by name | project name",
                    "AzureResourceGroupName",
                ),
                (
                    "account list | select alias",
                    "CloudTerrastodonAccountAlias",
                ),
                ("account list | limit 3", "CloudTerrastodonAccountListEntry"),
                ("az tenant list | select tenant_id", "AzureTenantId"),
            ] {
                let expression: CloudTerrastodonShellExpression =
                    format!("{prefix} | shape --depth 2").parse()?;
                let plan = expression.planned_output(None, None)?;
                assert_eq!(
                    expression
                        .planned_stages(&plan)?
                        .iter()
                        .filter(|stage| stage.will_execute)
                        .map(|stage| stage.command.as_str())
                        .collect::<Vec<_>>(),
                    ["shape show"]
                );
                let described = plan.rewrite.unwrap().evaluate(&scope)?;
                let types = described
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<crate::ShellShapeType>>()?;
                let schema = types;
                assert!(schema[0].type_name.contains(expected_type));
                assert_eq!(schema[0].members[0].name, "item", "{prefix}");
                assert!(
                    schema[0].members[0].type_name.contains(expected_type),
                    "{prefix}: {}",
                    facet_json::to_string_pretty(schema)?
                );
            }
            Ok(())
        })
    }

    #[tokio::test]
    async fn format_selection_keeps_schema_inspection_offline() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for (name, selected) in [
                    ("json", OutputPresentation::Terminal(OutputFormat::Json)),
                    (
                        "facet",
                        OutputPresentation::Terminal(OutputFormat::FacetPretty),
                    ),
                    ("text", OutputPresentation::Terminal(OutputFormat::Text)),
                    ("tree", OutputPresentation::Tree),
                    ("rich", OutputPresentation::Rich),
                ] {
                    for commands in [
                        "shape | as",
                        "shape | to",
                        "describe | into",
                        "shape | format",
                    ] {
                        let expression: CloudTerrastodonShellExpression =
                            format!("az resource-group list | map name | {commands} {name}")
                                .parse()?;
                        let plan = expression.prepare_read_only(&executor, None).await?;
                        assert!(!plan.needs_work_cache());
                        assert_eq!(
                            plan.stages()
                                .iter()
                                .filter(|stage| stage.will_execute)
                                .map(|stage| stage.command.as_str())
                                .collect::<Vec<_>>(),
                            ["shape show", "as"]
                        );
                        assert_eq!(plan.invoke(&executor).await?.presentation(), Some(selected));
                    }
                }
                Ok(())
            })
            .await
    }

    #[test]
    fn statically_describes_multiple_selected_columns_without_running_azure() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            for projection in [
                "select name, subscription_name",
                "select name,subscription_name",
                "map name , subscription_name",
            ] {
                let expression: CloudTerrastodonShellExpression =
                    format!("az resource-group list | {projection} | limit 2 | shape --depth 2")
                        .parse()?;
                let rewrite = expression.preflight(None, None)?.unwrap();
                let described = rewrite.evaluate(&scope)?;
                let types = described
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<crate::ShellShapeType>>()?;
                let schema = types;
                assert_eq!(schema[0].members[0].name, "item");
                let fields: Vec<_> = schema[1]
                    .members
                    .iter()
                    .map(|member| member.name.as_str())
                    .collect();
                assert_eq!(fields, ["name", "subscription_name"]);
            }
            Ok(())
        })
    }

    #[test]
    fn searches_scoped_help_for_a_literal_flag() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let invocation = "help safety rule add --text | select -- --exact-arguments";
            let schema: CloudTerrastodonShellExpression =
                format!("{invocation} | shape").parse()?;
            let rewrite = schema.preflight(None, None)?.unwrap();
            let described = rewrite.evaluate(&scope)?;
            let types = described
                .peek_facet()
                .unwrap()
                .get::<Vec<crate::ShellShapeType>>()?;
            assert_eq!(types[0].type_name, String::SHAPE.type_name().to_string(),);

            let expression: CloudTerrastodonShellExpression = invocation.parse()?;
            let [help, select]: [_; 2] = expression
                .commands
                .try_into()
                .unwrap_or_else(|_| panic!("expected two shell stages"));
            let ShellCommand::Help(help) = help.into_args().into_shell_command().unwrap() else {
                panic!("expected scoped help");
            };
            let ShellCommand::Select(select) = select.into_args().into_shell_command().unwrap()
            else {
                panic!("expected select");
            };
            let output = select.invoke(Some(help.invoke(&scope)?), &scope)?;
            let filtered = output.peek_facet().unwrap().get::<String>()?;
            assert!(!filtered.is_empty());
            assert!(
                filtered
                    .lines()
                    .all(|line| line.contains("--exact-arguments"))
            );
            Ok(())
        })
    }

    #[test]
    fn preflight_reports_unknown_fields_without_an_azure_identity() -> Result<()> {
        for input in [
            "az resource-group list | select missing, subscription_id",
            "az resource-group list | limit 3 | map missing, subscription_id | shape",
            "az resource-group list | where { echo true } | select missing, subscription_id | shape",
        ] {
            let expression: CloudTerrastodonShellExpression = input.parse()?;
            let error = match expression.preflight(None, None) {
                Err(error) => format!("{error:#}"),
                Ok(_) => panic!("expected invalid projection to fail before approval"),
            };
            assert!(
                error.contains("\"missing\", \"subscription_id\""),
                "{error}"
            );
            assert!(error.contains("\"subscription_name\""), "{error}");
            assert!(error.contains("\"name\""), "{error}");
        }

        let expression: CloudTerrastodonShellExpression =
            "az resource-group list | select name, location | map subscription_name".parse()?;
        let error = match expression.preflight(None, None) {
            Err(error) => format!("{error:#}"),
            Ok(_) => panic!("expected projection to reject a discarded field"),
        };
        assert!(
            error.contains("Selectable fields are \"name\", \"location\"."),
            "{error}"
        );

        let expression: CloudTerrastodonShellExpression =
            r#"az resource-group list | where missing == "value" | shape"#.parse()?;
        let error = expression.review_read_only().unwrap_err();
        assert!(format!("{error:#}").contains("no selectable field \"missing\""));
        Ok(())
    }

    #[test]
    fn preflight_distinguishes_absent_input_from_unknown_shape() -> Result<()> {
        let expression: CloudTerrastodonShellExpression = "select name | shape".parse()?;
        let error = expression.review_read_only().unwrap_err();
        assert!(format!("{error:#}").contains("requires input from a previous command"));

        let expression = "select name | shape"
            .parse::<CloudTerrastodonShellExpression>()?
            .with_input(Some(CliOutput::none()));
        let Err(error) = expression.preflight(None, None) else {
            panic!("expected shape to require schema metadata");
        };
        assert!(format!("{error:#}").contains("shape could not determine the input type"));
        Ok(())
    }

    #[test]
    fn refuses_to_run_the_prefix_when_shape_cannot_be_planned_from_the_types() -> Result<()> {
        for input in [
            "tool-result show 0 | shape",
            "az resource-group list | select tags | select owner | shape",
        ] {
            let expression: CloudTerrastodonShellExpression = input.parse()?;
            let error = expression.review_read_only().unwrap_err();
            assert!(
                format!("{error:#}").contains("shape could not determine the input type"),
                "{input}: {error:#}"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_piped_organization_is_bound_and_reviewed_before_catalogue_access() -> Result<()> {
        use crate::ShellInvocationApproval;
        use cloud_terrastodon_execution::ExecutionFuture;

        struct DenyOrganization;
        impl ShellInvocationApproval for DenyOrganization {
            fn approve<'a>(
                &'a self,
                stage: &'a AgentShellStage,
                operand: &'a CliOutput,
                _executor: &'a CloudTerrastodonExecutor,
            ) -> ExecutionFuture<'a, ()> {
                Box::pin(async move {
                    assert!(
                        facet_json::peek_to_string(operand.peek_facet().unwrap())?
                            .contains("dev.azure.com/example")
                    );
                    assert_eq!(stage.command, "azure dev-ops organization show");
                    assert!(!stage.needs_pipeline_input);
                    let input = stage.pipeline_input.as_ref().unwrap();
                    assert_eq!(input.bound_field.as_deref(), Some("organization"));
                    let field =
                        cloud_terrastodon_execution::FieldProvenancePath::parse("organization")?;
                    assert_eq!(
                        stage.argument_provenance.get(&field),
                        Some(&input.provenance)
                    );
                    let tenant =
                        cloud_terrastodon_execution::FieldProvenancePath::parse("require_tenant")?;
                    assert_ne!(
                        stage.argument_provenance.get(&tenant),
                        Some(&input.provenance)
                    );
                    let canonical = stage
                        .canonical_arguments
                        .as_ref()
                        .unwrap()
                        .value
                        .as_object()
                        .unwrap();
                    assert_eq!(
                        canonical.get("require_tenant").and_then(|v| v.as_bool()),
                        Some(true)
                    );
                    let permit = stage.exact_permit_rule()?;
                    assert!(
                        permit.as_str().contains("dev.azure.com/example"),
                        "expected canonical org URL in permit rule: {permit}"
                    );
                    bail!("declined at concrete organization review");
                })
            }
        }

        CancellationToken::new().with_async_scope(async |scope| {
            let directory = tempfile::tempdir()?;
            let store = AgentApprovalStore::new(directory.path().join("approvals"));
            let executor = CloudTerrastodonExecutor::new(WorkCache::temporary()?, Arc::new(AnonymousAuthenticationProvider), scope)
                .with_origin(ExecutionOrigin::Agent)
                .with_authorization_policy(Arc::new(crate::CommandProfilePolicy::for_agent(
                    &crate::CommandProfileId::default(),
                    &store.enable_test_reads()?,
                    cloud_terrastodon_execution::OperationAuthorizationDecisionLog::in_memory(),
                )?));
            let source = "echo https://dev.azure.com/example/Example/_apis/wit/workitems/42 | from string as AzureDevOpsWorkItemUrl | select org_id | azdo org show --require-tenant";
            let expression: CloudTerrastodonShellExpression = source.parse()?;
            let prepared = expression.prepare_read_only(&executor, None).await?;
            assert!(prepared.stages()[3].needs_pipeline_input);
            assert!(!prepared.needs_work_cache());
            let Err(error) = prepared.invoke_with_agent_review(&executor, &store, None, &DenyOrganization).await else { panic!("denied pipeline was invoked"); };
            assert!(format!("{error:#}").contains("declined at concrete organization review"));

            let expression: CloudTerrastodonShellExpression = source.parse()?;
            let prepared = expression.prepare_read_only(&executor, None).await?;
            let Err(error) = prepared.invoke(&executor).await else { panic!("agent pipeline omitted review"); };
            assert!(format!("{error:#}").contains("require a reviewer"));

            for (command, reason) in [
                ("echo example | azdo org show", "pipeline input must have type AzureDevOpsOrganizationUrl"),
                ("echo example | azdo org show explicit", "either a command argument or a pipeline value"),
                ("azdo org show", "supply a command argument or pipeline input"),
            ] {
                let expression: CloudTerrastodonShellExpression = command.parse()?;
                let error = expression.review_read_only().unwrap_err();
                assert!(format!("{error:#}").contains(reason), "{command}: {error:#}");
            }
            Ok(())
        }).await
    }

    #[tokio::test]
    async fn shape_shows_numeric_literals_and_registered_types_and_lists_the_catalogue()
    -> Result<()> {
        use crate::shell_help_command::ShellHelpCommand;
        use cloud_terrastodon_registry::RegisteredShape;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for (command, expected_type) in [
                    ("1 | shape", "i64"),
                    ("-1 | shape show", "i64"),
                    ("1.5 | describe --depth 1", "f64"),
                    ("shape show AzureResourceGroup", "AzureResourceGroup"),
                    ("shape AzureResourceGroup", "AzureResourceGroup"),
                ] {
                    let expression: CloudTerrastodonShellExpression = command.parse()?;
                    let plan = expression.prepare_read_only(&executor, None).await?;
                    assert_eq!(
                        plan.stages()
                            .iter()
                            .filter(|stage| stage.will_execute)
                            .map(|stage| stage.command.as_str())
                            .collect::<Vec<_>>(),
                        ["shape show"],
                    );
                    let output = plan.invoke(&executor).await?;
                    let report = output
                        .peek_facet()
                        .unwrap()
                        .get::<Vec<crate::ShellShapeType>>()?;
                    assert_eq!(report[0].type_name, expected_type);
                }

                let list: CloudTerrastodonShellExpression = "shape list".parse()?;
                let output = list.invoke(&executor).await?;
                let shapes = output.peek_facet().unwrap().get::<Vec<RegisteredShape>>()?;
                assert_eq!(shapes.as_slice(), RegisteredShape::linked());
                let group: RegisteredShape = "AzureResourceGroup".parse()?;
                assert!(shapes.contains(&group));
                assert_eq!(group.to_string().parse::<RegisteredShape>()?, group);

                let help: CloudTerrastodonShellExpression = "shape --help".parse()?;
                let output = help.invoke(&executor).await?;
                let group = output.peek_facet().unwrap().get::<ShellHelpCommand>()?;
                assert!(
                    group
                        .subcommands
                        .iter()
                        .any(|command| command.name == "show")
                );
                assert!(
                    group
                        .subcommands
                        .iter()
                        .any(|command| command.name == "list")
                );

                for alias in ["shape", "describe"] {
                    assert!(std::ptr::eq(
                        AgentShellCommand::resolve(alias)?,
                        AgentShellCommand::resolve("shape show")?
                    ));
                }
                let mut policy = AgentApprovalPolicy::default();
                policy.add_shell_rule(
                    "no-shape",
                    crate::ShellRuleExpression::for_operation_decision(
                        &AgentShellCommand::resolve("shape")?.canonical_operation_name(),
                        None,
                        AgentApprovalRule::Deny,
                    )?,
                )?;
                let shape: CloudTerrastodonShellExpression = "1 | shape show".parse()?;
                assert_eq!(
                    shape.approval_evaluations(&policy)?[1]
                        .evaluation
                        .effective_rule,
                    AgentApprovalRule::Deny
                );
                for (command, reason) in [
                    (
                        "shape show",
                        "requires a registered type name or pipeline input",
                    ),
                    (
                        "1 | shape show AzureResourceGroup",
                        "accepts either a registered type name or pipeline input",
                    ),
                    ("1 | shape list", "requires no pipeline input"),
                ] {
                    let expression: CloudTerrastodonShellExpression = command.parse()?;
                    let error = expression.review_read_only().unwrap_err();
                    assert!(
                        format!("{error:#}").contains(reason),
                        "{command}: {error:#}"
                    );
                }
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn shell_text_slicing_preserves_saved_results_and_sharing_limits() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let results = ShellToolResults::default();
                let text = format!("a🌱é {}", "z".repeat(110));
                results.insert(CliOutput::facet(text.clone()))?;
                let run = async |source: &str| {
                    source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_read_only(&executor, Some(&results))
                        .await?
                        .invoke(&executor)
                        .await
                };
                let slice = run("tool-result show 0 | substring --start 1 --length 3").await?;
                assert_eq!(slice.peek_facet().unwrap().as_str(), Some("🌱é "));
                let rows =
                    run("tool-result show 0 | as --max-tokens 7 | chars | limit 100").await?;
                assert_eq!(rows.max_share_tokens(), Some(7));
                let rendered =
                    rows.render(Some(OutputFormat::Json), false, executor.cancellation())?;
                let chars: Vec<char> = facet_json::from_str(&rendered.unwrap())?;
                assert_eq!(chars, text.chars().take(100).collect::<Vec<_>>());
                let count = run("tool-result show 0 | chars | head 200 | count").await?;
                assert_eq!(*count.peek_facet().unwrap().get::<usize>()?, 114);
                assert_eq!(
                    results.get(0)?.peek_facet().unwrap().as_str(),
                    Some(text.as_str())
                );
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn shape_replaces_the_prefix_and_feeds_the_remaining_commands() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                let expression: CloudTerrastodonShellExpression =
                    "az resource-group list | var set groups | shape | info | var set schema"
                        .parse()?;
                let plan = expression.prepare_notebook(&executor).await?;
                assert!(!plan.needs_work_cache());
                assert_eq!(
                    plan.assigned_variable_names().collect::<Vec<_>>(),
                    ["schema"]
                );
                assert_eq!(
                    plan.stages()
                        .iter()
                        .filter(|stage| stage.will_execute)
                        .map(|stage| stage.command.as_str())
                        .collect::<Vec<_>>(),
                    ["shape show", "info", "variable set"],
                );
                let output = plan
                    .invoke_with_variables_mut(&executor, &mut variables)
                    .await?;
                let types = output
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<crate::ShellShapeType>>()?;
                assert!(types[0].type_name.contains("AzureResourceGroup"));
                assert!(variables.get("groups").is_none());
                let assigned = variables
                    .get("schema")
                    .unwrap()
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<crate::ShellShapeType>>()?;
                assert_eq!(assigned[0].type_name, types[0].type_name);

                let expression: CloudTerrastodonShellExpression =
                    "az resource-group list | shape | info | shape | echo".parse()?;
                let plan = expression.prepare_read_only(&executor, None).await?;
                assert_eq!(
                    plan.stages()
                        .iter()
                        .map(|stage| stage.will_execute)
                        .collect::<Vec<_>>(),
                    [false, false, false, true, true],
                );
                let output = plan.invoke(&executor).await?;
                let types = output
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<crate::ShellShapeType>>()?;
                assert!(types[0].type_name.contains("ShellShapeType"));

                let results = ShellToolResults::default();
                results.insert(CliOutput::facet(String::from("saved result")))?;
                let expression: CloudTerrastodonShellExpression =
                    "tool-result show 0 | shape".parse()?;
                let plan = expression
                    .prepare_read_only(&executor, Some(&results))
                    .await?;
                assert!(!plan.stages()[0].will_execute);
                let output = plan.invoke(&executor).await?;
                let types = output
                    .peek_facet()
                    .unwrap()
                    .get::<Vec<crate::ShellShapeType>>()?;
                assert_eq!(types[0].type_name, String::SHAPE.type_name().to_string());
                Ok(())
            })
            .await
    }
    #[test]
    fn explicit_notebook_runs_admit_log_commands_but_auto_evaluation_does_not() -> Result<()> {
        for level in ["trace", "debug", "info", "warn", "error"] {
            let input = format!("echo preserved | {level} a test message");
            let expression: CloudTerrastodonShellExpression = input.parse()?;
            let stages = expression.review_notebook()?;
            assert_eq!(stages[1].command, level);
            assert!(stages[1].invocation.contains("a test message"));
            let expression: CloudTerrastodonShellExpression = input.parse()?;
            assert!(expression.review_read_only().is_err());
        }
        Ok(())
    }

    #[test]
    fn row_and_template_writes_are_included_in_review() -> Result<()> {
        let target = std::env::temp_dir().join("review-only.txt");
        let open = format!(
            r#"open "{}" --mode write"#,
            target.to_string_lossy().replace('\\', "/")
        );
        let vars = ShellVariables::default();
        for source in [
            format!("[1] | map {{ if {{ value true }} {{ {open} }} }}"),
            format!("[1] | select {{ if {{ value true }} {{ {open} }} }}"),
            format!("[1] | where {{ if {{ value true }} {{ {open} }} }}"),
            format!("[1] | extend {{ item = if {{ value true }} {{ {open} }} }}"),
            format!("[1] | for-each '{open} | shape --depth={{}}'"),
            format!(
                r#"[1] | for-each 'if "value true" "{}" --stop-after={{}}'"#,
                open.replace('"', "\\\"")
            ),
        ] {
            let mut expression: CloudTerrastodonShellExpression = source.parse()?;
            assert!(!expression.is_read_only()?, "{source}");
            assert!(!expression.is_read_only_with_variables(&vars)?, "{source}");
            let review = source
                .parse::<CloudTerrastodonShellExpression>()?
                .review_notebook_with_variables(&vars)?
                .unwrap();
            assert!(
                review
                    .iter()
                    .any(|stage| stage.command == "open" && stage.will_execute),
                "{source}"
            );
            let error = expression.review_read_only().unwrap_err();
            assert!(
                format!("{error:#}").contains("open is unavailable in read-only mode"),
                "{source}: {error:#}"
            );
        }
        Ok(())
    }

    #[test]
    fn read_only_review_rejects_a_write_after_an_unresolved_service_read() -> Result<()> {
        let command = "az resource-group list | safety rule add --command echo --action allow";
        let expression: CloudTerrastodonShellExpression = command.parse()?;
        let error = expression.review_read_only().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("safety rule add is unavailable in read-only mode")
        );

        // Shape inspection uses the registered read's schema without running it.
        let expression: CloudTerrastodonShellExpression =
            "az resource-group list | shape".parse()?;
        let stages = expression.review_read_only()?;
        assert_eq!(stages.iter().filter(|stage| stage.will_execute).count(), 1);

        // Manual notebook review admits write commands available in the notebook context.
        let notebook_stages = "safety rule add --command echo --action allow"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook()?;
        assert_eq!(notebook_stages.len(), 1);
        assert_eq!(notebook_stages[0].command, "safety rule add");
        Ok(())
    }

    #[test]
    fn prune_invocation_only_plans_deletion_without_dry_run() -> Result<()> {
        let registration = AgentShellCommand::resolve("azdo build definition folder prune")?;
        assert_eq!(
            registration.registration.effects().collect::<Vec<_>>(),
            [Effect::Read, Effect::Write]
        );
        assert!(!registration.is_read_only());
        assert!(registration.supports_read_only_invocation());

        let command = "az dev-ops build definition folder prune --org example --project Example";
        let expression: CloudTerrastodonShellExpression = format!("{command} --dry-run").parse()?;
        let stages = expression.review_read_only()?;
        let plan = stages[0].invocation_plan.as_ref().unwrap();
        let [prune] = plan.children() else {
            panic!("expected one forwarded request");
        };
        assert_eq!(prune.children().len(), 2);

        let expression: CloudTerrastodonShellExpression = command.parse()?;
        let plan = expression.single_stage()?.invocation_plan.as_ref().unwrap();
        assert!(
            plan.children()[0]
                .children()
                .iter()
                .any(|child| !child.is_read_only())
        );
        assert!(expression.review_read_only().is_err());
        Ok(())
    }

    #[test]
    fn organization_list_admits_a_local_read_without_child_requests() -> Result<()> {
        let expression: CloudTerrastodonShellExpression = "az dev-ops org list".parse()?;
        let stages = expression.review_read_only()?;
        let plan = stages[0].invocation_plan.as_ref().unwrap();
        assert_eq!(plan.direct_effects(), &[Effect::Read]);
        assert!(plan.children().is_empty());
        Ok(())
    }

    #[test]
    fn read_only_review_admits_group_and_work_item_pipeline_stages() -> Result<()> {
        let expression: CloudTerrastodonShellExpression = concat!(
            "ct az devops work-item show 123 --org example --project Example ",
            "| field Custom.MemberEmails | lines ",
            "| for-each 'az ad user lookup-address --address={} | select id'"
        )
        .parse()?;
        let stages = expression.review_read_only()?;
        assert!(stages.iter().all(|stage| stage.will_execute));
        assert_eq!(stages[3].command, "for-each");
        assert_eq!(stages[4].command, "azure entra user lookup-address");
        assert_eq!(stages[5].command, "select");
        let group_id = "00000000-0000-0000-0000-000000000001";
        for command in [
            "ct az ad group list".to_owned(),
            format!("ct az ad group show --group-id={group_id} | as json"),
            format!("ct az ad group member list --group-id={group_id}"),
            format!("ct az ad group owner list --group-id={group_id}"),
            "ct az ad user lookup-address --address=person@example.test | select id".to_owned(),
        ] {
            let expression: CloudTerrastodonShellExpression = command.parse()?;
            assert!(
                expression
                    .review_read_only()?
                    .iter()
                    .all(|stage| stage.will_execute)
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn rule_subshell_supports_semicolon_chaining_if_branching_and_isolated_variables()
    -> Result<()> {
        let stage = "echo hello"
            .parse::<CloudTerrastodonShellExpression>()?
            .single_stage()?
            .clone();
        let request = stage.to_decision_request(
            ExecutionOrigin::Agent,
            OperationAuthorizationScopeContext::default().with_thread_id("thread-1"),
        );

        let rule_one: ShellRuleExpression = concat!(
            r#"$flag = "yes"; "#,
            r#"if { $flag | is '"yes"' } { $leaked = "secret" } { deny --reason "wrong branch" }"#,
        )
        .parse()?;
        let rule_two: ShellRuleExpression = concat!(
            r#"if { $request.origin | is '"agent"' } { "#,
            r#"if { $request.operation | is '"cloud_terrastodon_shell::echo_command::EchoCommand"' } { "#,
r#"permit --scope thread --message "allowed by rule-two" "#,
            r#"} "#,
            r#"}"#,
        )
        .parse()?;
        let leak_probe: ShellRuleExpression = r#"var show leaked"#.parse()?;

        let engine = ShellRuleEngine::new(vec![
            ShellRuleEntry {
                revision: None,
                id: "rule-one".parse()?,
                expression: rule_one,
            },
            ShellRuleEntry {
                revision: None,
                id: "rule-two".parse()?,
                expression: rule_two,
            },
        ]);

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let decision = engine
                    .evaluate_at(&request, Timestamp::UNIX_EPOCH, &scope)
                    .await?;
                let OperationAuthorizationDecision::Permit(permit) = decision else {
                    bail!("expected permit from rule-two, got {decision:?}");
                };
                assert_eq!(permit.rule_id.as_deref(), Some("rule-two"));
                assert_eq!(permit.max_uses, None);
                assert_eq!(permit.note.as_deref(), Some("allowed by rule-two"));

                // Verify local variables from rule-one never leak into a subsequent rule.
                let leak_engine = ShellRuleEngine::new(vec![
                    ShellRuleEntry {
                        revision: None,
                        id: "set-local".parse()?,
                        expression: r#"$leaked = "secret""#.parse()?,
                    },
                    ShellRuleEntry {
                        revision: None,
                        id: "read-leaked".parse()?,
                        expression: leak_probe,
                    },
                ]);
                let leak_error = leak_engine
                    .evaluate_at(&request, Timestamp::UNIX_EPOCH, &scope)
                    .await
                    .unwrap_err();
                assert!(
                    format!("{leak_error:#}").contains("leaked"),
                    "expected missing variable error across isolated rules, got {leak_error:#}"
                );
                Ok(())
            })
            .await
    }

    #[test]
    fn rule_expression_static_validation_rejects_effectful_commands_and_untaken_branches() {
        for invalid in [
            "az rg list",
            "for-each 'echo {}'",
            "safety rule add --command echo --action permit",
            r#"if { value false } { az rg list } { permit --any-args }"#,
            r#"if { value true } { permit --any-args } { az tenant list }"#,
            r#"if { value true } { permit --any-args --equivalent-args }"#,
            r#"if { value true } { deny --reason "   " }"#,
            r#"$request.argument_shapes | where { echo true }"#,
        ] {
            assert!(
                invalid.parse::<ShellRuleExpression>().is_err(),
                "expected static rule validation to reject {invalid:?}"
            );
        }
    }

    #[tokio::test]
    async fn rule_evaluation_only_commands_are_rejected_outside_rule_evaluation() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let user_executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let agent_executor = user_executor.with_origin(ExecutionOrigin::Agent);

                for command in ["request", "permit --any-args", r#"deny --reason "no""#] {
                    let user_err = command
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare(&user_executor)
                        .await
                        .err()
                        .expect("terminal should reject rule-evaluation-only command");
                    assert!(
                        format!("{user_err:#}").contains("rule-evaluation"),
                        "{command}: {user_err:#}"
                    );

                    let review_err = command
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_notebook()
                        .expect_err("notebook review should reject rule-evaluation-only command");
                    assert!(
                        format!("{review_err:#}").contains("rule-evaluation"),
                        "{command}: {review_err:#}"
                    );

                    let notebook_err = command
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&user_executor)
                        .await
                        .err()
                        .expect("notebook should reject rule-evaluation-only command");
                    assert!(
                        format!("{notebook_err:#}").contains("rule-evaluation"),
                        "{command}: {notebook_err:#}"
                    );

                    let agent_err = command
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare(&agent_executor)
                        .await
                        .err()
                        .expect("agent chat should reject rule-evaluation-only command");
                    assert!(
                        format!("{agent_err:#}").contains("rule-evaluation"),
                        "{command}: {agent_err:#}"
                    );
                }
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn shipped_built_in_rules_execute_through_shell_rule_engine_and_executor() -> Result<()> {
        let engine = Arc::new(ShellRuleEngine::with_shipped_built_ins()?);
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let base_executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_origin(ExecutionOrigin::Agent)
                .with_authorization_policy(engine.clone());

                for (command, expected_reason) in [
                    ("az rg list --account personal", "require an explicit --tenant"),
                    ("az rg list --tenant personal", "require an explicit --account"),
                    (
                        "azdo group list --org example --project Example --auth-source pat",
                        "require an explicit --account",
                    ),
                    (
                        "azdo group list --org example --project Example --account personal",
                        "require an explicit --tenant or --auth-source pat",
                    ),
                ] {
                    let err = command
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare(&base_executor)
                        .await
                        .err()
                        .unwrap_or_else(|| panic!("expected built-in rule to deny {command:?}"));
                    assert!(
                        format!("{err:#}").contains(expected_reason),
                        "{command}: {err:#}"
                    );
                }

                // PAT authentication with an explicit account satisfies the Azure DevOps built-in rule.
                let pat_stage = "azdo group list --org example --project Example --account personal --auth-source pat"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .single_stage()?
                    .clone();
                let pat_request = pat_stage.to_decision_request(
                    ExecutionOrigin::Agent,
                    OperationAuthorizationScopeContext::default(),
                );
                let pat_decision = engine
                    .evaluate_at(&pat_request, Timestamp::UNIX_EPOCH, base_executor.cancellation())
                    .await?;
                assert_eq!(pat_decision, OperationAuthorizationDecision::Abstain);

                // PipelinePlanner preflight (`| shape`) skips execution and rule denial cleanly.
                let inspect_prune: CloudTerrastodonShellExpression =
                    "az dev-ops build definition folder prune --org example --project Example | shape"
                        .parse()?;
                let prepared = inspect_prune.prepare_read_only(&base_executor, None).await?;
                assert!(!prepared.stages()[0].will_execute);
                assert!(prepared.stages()[1].will_execute);
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn notebook_allows_standalone_azure_login_handoff_and_blocks_piped_or_auto_runs()
    -> Result<()> {
        use cloud_terrastodon_app::OutputFormat;
        use cloud_terrastodon_auth_cli::NotebookAccountSignIn;
        use cloud_terrastodon_auth_types::AzureBearerAuthSource;
        use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let variables = ShellVariables::default();

                let mut standalone: CloudTerrastodonShellExpression =
                    "account login azure admin".parse()?;
                assert!(!standalone.is_read_only_with_variables(&variables)?);

                let stages = "account login azure admin"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_notebook()?;
                assert_eq!(stages.len(), 1);
                assert_eq!(stages[0].command, "account login azure");

                let reviewed = "account login azure admin --reauthenticate"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_notebook_with_variables(&variables)?
                    .expect("account login azure should still require review when untrusted");
                assert_eq!(reviewed.len(), 1);
                assert_eq!(reviewed[0].command, "account login azure");

                // Automatic read-only notebook evaluation never runs account login azure.
                assert!(
                    "account login azure admin"
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(&executor, Some(&variables), true)
                        .await
                        .is_err()
                );

                // Piped and sequenced invocations are rejected cleanly.
                for invalid in [
                    "account login azure admin | count",
                    "account login azure admin; echo done",
                    "echo start; account login azure admin",
                    "if { value true } { account login azure admin }",
                    "run-as agent { if { value false } { account login azure admin } }",
                ] {
                    let variable_review_err = invalid
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_notebook_with_variables(&variables)
                        .unwrap_err();
                    assert!(
                        format!("{variable_review_err:#}").contains("standalone notebook command"),
                        "{invalid}: {variable_review_err:#}"
                    );
                    let review_err = invalid
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_notebook()
                        .unwrap_err();
                    assert!(
                        format!("{review_err:#}").contains("standalone notebook command"),
                        "{invalid}: {review_err:#}"
                    );
                    let prepare_err = invalid
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&executor)
                        .await
                        .err()
                        .unwrap_or_else(|| panic!("expected {invalid:?} to fail"));
                    assert!(
                        format!("{prepare_err:#}").contains("standalone notebook command"),
                        "{invalid}: {prepare_err:#}"
                    );
                }

                // Invoking a prepared notebook sign-in emits the typed handoff and plain text.
                let authentication = AzureBearerAuthenticationSelection {
                    account_id: "22222222-2222-4222-8222-222222222222".parse()?,
                    auth_source: AzureBearerAuthSource::AzureCli,
                    tenant_id: "11111111-1111-4111-8111-111111111111".parse()?,
                };
                let sign_in =
                    NotebookAccountSignIn::new("admin".parse()?, authentication, true, true)?;
                let prepared = CloudTerrastodonPreparedShellExpression {
                    execution: ShellExecutionPlan::NotebookAccountSignIn(sign_in.clone()),
                    metadata: stages,
                    needs_work_cache: false,
                };
                let mut writable_vars = ShellVariables::default();
                let output = prepared
                    .invoke_with_variables_mut(&executor, &mut writable_vars)
                    .await?;
                assert_eq!(
                    output
                        .peek_facet()
                        .expect("notebook sign-in should emit a Facet value")
                        .get::<NotebookAccountSignIn>()?,
                    &sign_in
                );
                let text = output
                    .render(Some(OutputFormat::Text), false, executor.cancellation())?
                    .expect("notebook sign-in should render text");
                assert!(text.contains("Accounts page"), "{text}");
                assert!(text.contains("reauthenticate admin"), "{text}");
                assert!(text.contains("device code"), "{text}");
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn stage_global_args_parse_expose_help_reject_host_globals_and_enforce_timeout()
    -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );

                // Per-stage global flags parse on registered commands and shell builtins,
                // preserve leaf flags, and surface in review notes.
                let stages = "echo hello --stop-after-duration 2s --stop-after checkpoint | count --stop-after-duration=500ms"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_notebook()?;
                assert_eq!(stages.len(), 2);
                assert_eq!(stages[0].global_args.stop_after_duration.as_deref(), Some("2s"));
                assert_eq!(stages[0].global_args.stop_after.as_deref(), Some("checkpoint"));
                assert!(stages[0].notes.iter().any(|note| note.contains("2s")));
                assert_eq!(
                    stages[1].global_args.stop_after_duration.as_deref(),
                    Some("500ms")
                );

                // Positional arguments after `--` are never consumed as stage globals.
                let mut variables = ShellVariables::default();
                let literal = "echo -- --stop-after-duration 2s"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&executor)
                    .await?
                    .invoke_with_variables_mut(&executor, &mut variables)
                    .await?;
                let echoed = literal
                    .peek_facet()
                    .expect("echo should emit a Facet string")
                    .get::<String>()?;
                assert_eq!(echoed, "--stop-after-duration 2s");

                // Invalid durations fail eagerly at parse time.
                let bad_duration = "echo hello --stop-after-duration bogus"
                    .parse::<CloudTerrastodonShellExpression>()
                    .err()
                    .expect("invalid duration must fail eagerly");
                assert!(
                    format!("{bad_duration:#}").contains("invalid --stop-after-duration"),
                    "{bad_duration:#}"
                );

                // Entrypoint GlobalArgs (--debug, --log-file, etc.) do not leak into shell stages,
                // while --stop-after-duration parses cleanly on registered Azure commands.
                let az_stages = "az resource-group list --stop-after-duration 10s"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_notebook()?;
                assert_eq!(az_stages.len(), 1);
                assert_eq!(
                    az_stages[0].global_args.stop_after_duration.as_deref(),
                    Some("10s")
                );

                let leaked_global = "az resource-group list --debug"
                    .parse::<CloudTerrastodonShellExpression>()
                    .err()
                    .expect("host GlobalArgs must not be accepted in shell stages");
                assert!(
                    format!("{leaked_global:#}").contains("global application arguments")
                        || format!("{leaked_global:#}").contains("debug"),
                    "{leaked_global:#}"
                );

                // Shell root help surfaces both per-stage options.
                let help_text = HelpCommand {
                    command: Vec::new(),
                    short: false,
                    text: true,
                }
                .text(&scope)?;
                assert!(help_text.contains("--stop-after-duration"), "{help_text}");
                assert!(help_text.contains("--stop-after"), "{help_text}");

                let help_root = crate::shell_help_command::ShellHelpCommand::find(&[])?;
                let help_flags: Vec<&str> = help_root
                    .arguments
                    .iter()
                    .flat_map(|arg| arg.flags.iter().map(String::as_str))
                    .collect();
                assert!(help_flags.contains(&"--stop-after-duration"));
                assert!(help_flags.contains(&"--stop-after"));

                Ok(())
            })
            .await
    }
}
