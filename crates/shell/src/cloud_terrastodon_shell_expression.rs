use crate::AgentApprovalPolicy;
use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::AgentShellStageEvaluation;
use crate::CloudTerrastodonPreparedShellExpression;
use crate::CloudTerrastodonStandaloneShellArgs;
use crate::CloudTerrastodonStandaloneShellCommand;
use crate::ShellToolResults;
use crate::ShellVariables;
use crate::StandaloneShellHelpArgs;
use crate::StandaloneShellMapArgs;
use crate::StandaloneShellSelectArgs;
use crate::shell_execution_plan::ShellExecutionPlan;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use crate::shell_variable_reference::ShellVariableReference;
use crate::standalone_shell_variable_cli::StandaloneShellVariableCommand;
use crate::standalone_shell_where_cli::StandaloneShellWhereArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_cli::AzureShellIdentity;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Report;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet_value::Value;
use figue::ToArgs;
use std::str::FromStr;

/// A nonempty sequence of typed shell commands connected by pipes.
pub struct CloudTerrastodonShellExpression {
    commands: Vec<ShellPipelineStage>,
    input: Option<CliOutput>,
}

impl FromStr for CloudTerrastodonShellExpression {
    type Err = Report;

    fn from_str(input: &str) -> Result<Self> {
        if let Some((name, value)) = ShellVariableReference::assignment(input) {
            return Self::parse_assignment(name, value);
        }
        let mut stream = ShellTokenStream::new(input);
        let mut command_position = true;
        let mut predicate_pending = false;
        Self::from_tokens(std::iter::from_fn(move || {
            if std::mem::take(&mut predicate_pending) {
                match stream.take_stage_source() {
                    Err(error) => return Some(Err(error)),
                    Ok(source) if !source.trim().is_empty() => {
                        let argument = StandaloneShellWhereArgs::predicate_argument(source)
                            .unwrap_or_else(|| source.trim().to_owned());
                        return Some(Ok(ShellToken::Literal(argument)));
                    }
                    Ok(_) => {}
                }
            }
            let token = stream.next()?;
            if let Ok(token) = &token {
                match token {
                    ShellToken::Pipe => command_position = true,
                    ShellToken::Literal(name) if command_position && name == "ct" => (),
                    ShellToken::Literal(name) if command_position => {
                        predicate_pending =
                            CloudTerrastodonStandaloneShellCommand::normalize_symbol(name)
                                == "where";
                        command_position = false;
                    }
                    _ => command_position = false,
                }
            }
            Some(token)
        }))
    }
}

impl CloudTerrastodonShellExpression {
    /// Parse arguments already split by the user's shell. A standalone pipe separates stages.
    pub fn from_args(args: Vec<String>) -> Result<Self> {
        Self::from_tokens(args.into_iter().map(|arg| {
            Ok(if arg == "|" {
                ShellToken::Pipe
            } else {
                ShellToken::Literal(arg)
            })
        }))
    }

    pub(crate) fn from_tokens(
        tokens: impl IntoIterator<Item = Result<ShellToken>>,
    ) -> Result<Self> {
        let mut commands = Vec::new();
        let mut stage = Vec::new();
        for token in tokens {
            match token? {
                ShellToken::Pipe => {
                    ensure!(!stage.is_empty(), "a command is required before '|'");
                    Self::push_stage(std::mem::take(&mut stage), &mut commands)?;
                }
                token => stage.push(token),
            }
        }
        ensure!(!stage.is_empty(), "expected a shell command");
        Self::push_stage(stage, &mut commands)?;
        Ok(Self {
            commands,
            input: None,
        })
    }

    pub(crate) fn with_input(mut self, input: Option<CliOutput>) -> Self {
        self.input = input;
        self
    }

    fn parse_assignment(name: &str, source: &str) -> Result<Self> {
        ensure!(
            !source.trim().is_empty(),
            "variable assignment requires a value"
        );
        let mut expression = if facet_json::from_str::<Value>(source).is_ok() {
            Self {
                commands: vec![Self::parse_command(
                    vec!["value".to_owned(), "--".to_owned(), source.to_owned()],
                    1,
                )?],
                input: None,
            }
        } else {
            source.parse()?
        };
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
                    vec!["select".to_owned(), "--".to_owned(), selector.to_owned()],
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
        let maps_rows = tokens
            .iter()
            .any(|token| matches!(token, ShellToken::Block(_)))
            && command
                .and_then(|name| AgentShellCommand::resolve(name).ok())
                .is_some_and(|command| {
                    command.registration.shape == StandaloneShellSelectArgs::SHAPE
                        || command.registration.shape == StandaloneShellMapArgs::SHAPE
                });
        let takes_row_expression = command.is_some_and(|name| {
            matches!(
                CloudTerrastodonStandaloneShellCommand::normalize_symbol(name),
                "extend" | "where"
            )
        });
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
    fn parse_command(mut args: Vec<String>, position: usize) -> Result<ShellPipelineStage> {
        let args = if args.first().is_some_and(|program| program == "ct") {
            &mut args[1..]
        } else {
            &mut args[..]
        };
        ensure!(
            !args.is_empty(),
            "Shell stage {position} needs a command after ct"
        );
        let invocation = args
            .iter()
            .map(|arg| ShellTokenStream::quote_argument(arg))
            .collect::<Vec<_>>()
            .join(" ");
        let name = CloudTerrastodonStandaloneShellCommand::normalize_symbol(&args[0]);
        if name != args[0] {
            args[0] = name.to_owned();
        }
        let config = figue::builder::<CloudTerrastodonStandaloneShellArgs>()?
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
        let command_path = args[..path_len.max(1)].join(" ");
        let parsed = match figue::Driver::new(config).run().into_result() {
            Ok(parsed) => parsed,
            Err(error) => {
                if let Some(help) = StandaloneShellHelpArgs::normalize_request(args)? {
                    return Self::parse_command(help, position);
                }
                return Err(error).wrap_err_with(|| {
                    format!("Parsing shell stage {position} (`{command_path}`)")
                });
            }
        };
        let catalogue = AgentShellCommand::catalogue()
            .map_err(|error| eyre::eyre!("reflecting the agent shell commands: {error:#}"))?;
        let approval = parsed.report.layers.cli.value.as_ref().and_then(|cli| {
            catalogue.iter().find_map(|command| {
                let (arguments, explicit_arguments) =
                    command.explicit_arguments(cli, &parsed.value)?;
                Some(AgentShellStage {
                    invocation: invocation.clone(),
                    command: command.name.clone(),
                    arguments,
                    explicit_arguments,
                    pinned_arguments: None,
                    will_execute: true,
                    notes: Vec::new(),
                    resolved_identity: None,
                    rule_change: None,
                })
            })
        });
        Ok(ShellPipelineStage {
            args: parsed.value,
            approval,
            position,
            command_path,
        })
    }

    /// Inspect a single registered stage without requiring pipeline input or service access.
    pub(crate) fn single_stage(&self) -> Result<&AgentShellStage> {
        let [stage] = self.commands.as_slice() else {
            bail!("exact rule arguments must describe one command");
        };
        stage.approval()
    }

    /// Evaluate the executable stages using only the parsed command and static preflight.
    pub fn approval_evaluations(
        mut self,
        policy: &AgentApprovalPolicy,
    ) -> Result<Vec<AgentShellStageEvaluation>> {
        if let Some(plan) = self.preflight()? {
            return plan.approval_evaluations(policy);
        }
        self.commands
            .iter()
            .map(|stage| stage.approval()?.evaluate(policy))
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
        for stage in self.review_stages()? {
            if !stage.is_read_only()? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Review a notebook pipeline, including assignments to its own workspace.
    pub fn review_notebook(self) -> Result<Vec<AgentShellStage>> {
        self.review(Self::require_notebook_access)
    }

    fn review(mut self, admit: fn(&AgentShellStage) -> Result<()>) -> Result<Vec<AgentShellStage>> {
        let stages = self.review_stages()?;
        for stage in &stages {
            admit(stage)?;
        }
        Ok(stages)
    }

    fn review_stages(&mut self) -> Result<Vec<AgentShellStage>> {
        if let Some(plan) = self.preflight()? {
            return Ok(plan.stages().to_vec());
        }
        self.commands
            .iter()
            .map(|stage| stage.approval().cloned())
            .collect()
    }

    /// Validate every command and resolve account selectors before review or execution.
    pub async fn prepare(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        self.prepare_in(executor, None, None).await
    }

    /// Prepare a pipeline that may only read and transform data.
    pub async fn prepare_read_only(
        self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        self.prepare_in(
            executor,
            tool_results,
            Some(AgentShellStage::require_read_only),
        )
        .await
    }

    /// Prepare a user's notebook expression for service reads, local assignments, and logging.
    pub async fn prepare_notebook(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        ensure!(
            executor.origin() == ExecutionOrigin::User,
            "Notebook evaluation requires a human shell workspace"
        );
        self.prepare_in(executor, None, Some(Self::require_notebook_access))
            .await
    }

    /// Resolve a pipeline against the saved results belonging to the current chat thread.
    pub async fn prepare_with_tool_results(
        self,
        executor: &CloudTerrastodonExecutor,
        tool_results: &ShellToolResults,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        self.prepare_in(executor, Some(tool_results), None).await
    }

    fn require_notebook_access(stage: &AgentShellStage) -> Result<()> {
        let command = AgentShellCommand::resolve(&stage.command)?;
        ensure!(
            !stage.will_execute || command.is_read_only() || command.is_notebook_local_write(),
            "{} is unavailable in the notebook",
            stage.command,
        );
        Ok(())
    }

    async fn prepare_in(
        mut self,
        executor: &CloudTerrastodonExecutor,
        tool_results: Option<&ShellToolResults>,
        admit: Option<fn(&AgentShellStage) -> Result<()>>,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        if let Some(plan) = self.preflight()? {
            if let Some(admit) = admit {
                for stage in plan.stages() {
                    admit(stage)?;
                }
            }
            return Ok(plan);
        }
        // Validate the entire pipeline before any stage resolves an identity.
        let standalone = self.commands.len() == 1 && self.input.is_none();
        for command in &self.commands {
            let approval = command.approval()?;
            if executor.origin() == ExecutionOrigin::Agent {
                ensure!(
                    AgentShellCommand::resolve(&approval.command)?.is_available_to_agent(),
                    "Shell stage {} (`{}`) requires a human workspace",
                    command.position,
                    command.command_path,
                );
            }
            if let Some(admit) = admit {
                admit(approval)?;
            }
            if executor.origin() == ExecutionOrigin::Agent
                && let CloudTerrastodonStandaloneShellCommand::Account(account) =
                    &command.args.command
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
                stage.resolved_identity = Some(AzureShellIdentity::Azure(sign_in.authentication()));
                stage.notes.push(if sign_in.reauthenticate {
                    "Replaces the selected credential session and asks you to sign in.".to_owned()
                } else {
                    "Asks you to sign in with the selected account and credential source."
                        .to_owned()
                });
                return Ok(CloudTerrastodonPreparedShellExpression {
                    execution: ShellExecutionPlan::AgentAccountSignIn(sign_in),
                    stages: vec![stage],
                    needs_work_cache: false,
                });
            }
        }
        let mut stages = Vec::with_capacity(self.commands.len());
        let mut needs_work_cache = false;
        let mut commands = Vec::with_capacity(self.commands.len());
        for mut command in self.commands {
            let mut approval_notes = Vec::new();
            let mut rule_change = None;
            let mut identity = None;
            let (_, _, uses_cache) = command
                .args
                .prepare(
                    executor,
                    tool_results,
                    &mut approval_notes,
                    &mut rule_change,
                    &mut identity,
                )
                .await
                .wrap_err_with(|| {
                    format!(
                        "Preparing shell stage {} (`{}`)",
                        command.position, command.command_path
                    )
                })?;
            let mut stage = command.approval()?.clone();
            stage.rule_change = rule_change;
            stage
                .notes
                .extend(approval_notes.into_iter().map(str::to_owned));
            if identity.is_some() && executor.origin() == ExecutionOrigin::Agent {
                let pinned = Self::parse_command(
                    command
                        .args
                        .to_args()?
                        .into_iter()
                        .map(|arg| arg.to_string_lossy().into_owned())
                        .collect(),
                    command.position,
                )?;
                stage.pin_exact_arguments_from(pinned.approval()?)?;
            }
            stage.resolved_identity = identity;
            needs_work_cache |= uses_cache;
            stages.push(stage);
            commands.push(command.args);
        }
        Ok(CloudTerrastodonPreparedShellExpression {
            execution: ShellExecutionPlan::Pipeline {
                commands,
                tool_results: tool_results.cloned(),
                input: self.input,
            },
            stages,
            needs_work_cache,
        })
    }

    fn preflight(&mut self) -> Result<Option<CloudTerrastodonPreparedShellExpression>> {
        self.preflight_with_variables(None)
    }

    /// Prepare an expression that only describes a type, using the workspace's
    /// existing variable schemas. The resulting plan executes no upstream commands.
    pub fn prepare_shape_inspection(
        &mut self,
        variables: &ShellVariables,
    ) -> Result<Option<CloudTerrastodonPreparedShellExpression>> {
        if !self.last_value_stage().is_some_and(|index| {
            matches!(
                &self.commands[index].args.command,
                CloudTerrastodonStandaloneShellCommand::Shape(_)
            )
        }) {
            return Ok(None);
        }
        self.preflight_with_variables(Some(variables))
    }

    fn last_value_stage(&self) -> Option<usize> {
        self.commands.iter().rposition(|stage| {
            !matches!(
                stage.args.command,
                CloudTerrastodonStandaloneShellCommand::As(_)
            )
        })
    }

    fn preflight_with_variables(
        &mut self,
        variables: Option<&ShellVariables>,
    ) -> Result<Option<CloudTerrastodonPreparedShellExpression>> {
        let stage_count = self.commands.len();
        let last_value_stage = self.last_value_stage();
        let format = self
            .commands
            .last()
            .and_then(|stage| match &stage.args.command {
                CloudTerrastodonStandaloneShellCommand::As(args) => Some(args.presentation()),
                _ => None,
            });
        let mut input: Option<ShellPipelineShape> = None;
        let mut can_describe = self.input.is_none();
        for (index, stage) in self.commands.iter_mut().enumerate() {
            let has_input = index != 0 || self.input.is_some();
            input = match &stage.args.command {
                CloudTerrastodonStandaloneShellCommand::As(_) => {
                    ensure!(
                        has_input,
                        "{} requires output from a previous command",
                        stage.command_path
                    );
                    input
                }
                CloudTerrastodonStandaloneShellCommand::From(args) => {
                    ensure!(
                        has_input,
                        "{} requires output from a previous command",
                        stage.command_path
                    );
                    let shape = args.static_output_shape()?;
                    can_describe &= shape.is_some();
                    shape
                }
                CloudTerrastodonStandaloneShellCommand::Limit(args) => {
                    args.validate()?;
                    input.and_then(ShellPipelineShape::materialized_rows)
                }
                CloudTerrastodonStandaloneShellCommand::Last(_)
                | CloudTerrastodonStandaloneShellCommand::Reverse(_)
                | CloudTerrastodonStandaloneShellCommand::Unique(_) => {
                    ensure!(
                        has_input,
                        "{} requires input from a previous command",
                        stage.command_path
                    );
                    input.and_then(ShellPipelineShape::materialized_rows)
                }
                CloudTerrastodonStandaloneShellCommand::Count(_) => {
                    ensure!(has_input, "count requires input from a previous command");
                    input
                        .and_then(ShellPipelineShape::materialized_rows)
                        .map(|_| ShellPipelineShape::reflected(usize::SHAPE))
                }
                CloudTerrastodonStandaloneShellCommand::Sort(args) => {
                    ensure!(has_input, "sort requires input from a previous command");
                    args.validate()?;
                    input.and_then(ShellPipelineShape::materialized_rows)
                }
                CloudTerrastodonStandaloneShellCommand::Select(args)
                | CloudTerrastodonStandaloneShellCommand::Map(StandaloneShellMapArgs {
                    selection: args,
                    ..
                }) => {
                    ensure!(
                        has_input,
                        "{} requires input from a previous command",
                        stage.command_path
                    );
                    let operation = match &stage.args.command {
                        CloudTerrastodonStandaloneShellCommand::Map(map) => map.row_operation()?,
                        _ => ShellRowOperation::Map,
                    };
                    if let Some(program) = args.row_program()? {
                        input = match input {
                            Some(shape) => program
                                .static_mapped_shape(&shape, None, operation)
                                .wrap_err_with(|| format!("shell stage {}", index + 1))?,
                            None => None,
                        };
                        can_describe &= input.is_some();
                        continue;
                    }
                    args.selection_text()?;
                    if args.is_list_selector() {
                        input = None;
                        can_describe = false;
                        continue;
                    }
                    match input {
                        Some(shape) => shape
                            .selected(args)
                            .wrap_err_with(|| format!("shell stage {}", index + 1))?,
                        None => None,
                    }
                }
                CloudTerrastodonStandaloneShellCommand::Flatten(_) => {
                    ensure!(has_input, "flatten requires input from a previous command");
                    can_describe = false;
                    None
                }
                CloudTerrastodonStandaloneShellCommand::Is(_) => {
                    ensure!(has_input, "is requires input from a previous command");
                    input.map(|_| ShellPipelineShape::reflected(bool::SHAPE))
                }
                CloudTerrastodonStandaloneShellCommand::Variable(args) => match &args.command {
                    StandaloneShellVariableCommand::Set(args) => {
                        args.validate_input(has_input)?;
                        can_describe = false;
                        input.filter(|_| args.json.is_none())
                    }
                    StandaloneShellVariableCommand::Show(args) => {
                        can_describe &= index == 0;
                        if can_describe {
                            variables
                                .and_then(|variables| variables.get(&args.name))
                                .and_then(|value| {
                                    Some(ShellPipelineShape::Reflected {
                                        value: value.peek_facet()?.shape(),
                                        pipeline_rows: value
                                            .peek_facet_rows()
                                            .map(|rows| rows.shape()),
                                    })
                                })
                        } else {
                            None
                        }
                    }
                },
                CloudTerrastodonStandaloneShellCommand::Extend(args) => {
                    ensure!(has_input, "extend requires a previous command");
                    ShellRowOperation::Extend.validate(&args.program()?)?;
                    can_describe = false;
                    None
                }
                CloudTerrastodonStandaloneShellCommand::Where(args) => {
                    ensure!(has_input, "where requires a previous command");
                    ShellRowOperation::Filter.validate(&args.program()?)?;
                    can_describe = false;
                    None
                }
                CloudTerrastodonStandaloneShellCommand::Echo(args)
                    if has_input && args.text.is_empty() =>
                {
                    input
                }
                CloudTerrastodonStandaloneShellCommand::Shape(args) => {
                    if Some(index) == last_value_stage
                        && can_describe
                        && let Some(input) = input
                    {
                        // Schema inspection skips upstream execution, account
                        // resolution and review of the skipped commands.
                        let depth = args.depth;
                        let mut approval = stage.approval()?.clone();
                        approval.notes.push("Inspects the pipeline's result type without running the preceding commands.".to_owned());
                        let mut stages = Vec::with_capacity(stage_count);
                        for stage in &self.commands[..index] {
                            let mut skipped = stage.approval()?.clone();
                            skipped.will_execute = false;
                            stages.push(skipped);
                        }
                        stages.push(approval);
                        for stage in &self.commands[index + 1..] {
                            stages.push(stage.approval()?.clone());
                        }
                        return Ok(Some(CloudTerrastodonPreparedShellExpression {
                            execution: ShellExecutionPlan::Describe {
                                input,
                                depth,
                                format,
                            },
                            stages,
                            needs_work_cache: false,
                        }));
                    }
                    can_describe = false;
                    Some(args.static_output_shape())
                }
                _ => {
                    // A later command can establish a new schema for preflight,
                    // but it cannot make earlier commands safe to skip.
                    can_describe &= index == 0;
                    stage.args.static_source_shape()
                }
            };
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalRule;
    use crate::AgentApprovalStore;
    use crate::AgentChatThreadId;
    use crate::AgentCommandRule;
    use crate::shell_row_expression::ShellRowExpression;
    use crate::shell_row_program::ShellRowProgram;
    use crate::shell_row_scope::ShellRowScope;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_app::OutputPresentation;
    use facet::Facet;
    use facet_value::VObject;
    use teamy_cancellation::CancellationToken;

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
            CloudTerrastodonShellExpression::parse_command(
                resolved.commands[0]
                    .args
                    .to_args()?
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
        store.add_command_rule(approved.exact_permit_rule()?)?;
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
        let command = format!(r#"agent thread rename {thread_id} "A concise title""#);
        assert!(
            command
                .parse::<CloudTerrastodonShellExpression>()?
                .review_read_only()
                .is_err()
        );
        assert!(
            command
                .parse::<CloudTerrastodonShellExpression>()?
                .review_notebook()
                .is_err()
        );
        let expression: CloudTerrastodonShellExpression = command.parse()?;
        let [stage]: [_; 1] = expression
            .commands
            .try_into()
            .unwrap_or_else(|_| panic!("expected one rename stage"));
        let approval = stage.approval()?.clone();
        let prepared = CloudTerrastodonPreparedShellExpression {
            execution: ShellExecutionPlan::Pipeline {
                commands: vec![stage.args],
                tool_results: None,
                input: None,
            },
            stages: vec![approval],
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
            let CloudTerrastodonStandaloneShellCommand::Where(where_args) =
                &pipeline.commands[1].args.command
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
        policy.add_command_rule(AgentCommandRule::new(
            "az rg list",
            [
                ("account".into(), "personal".into()),
                ("tenant".into(), "personal".into()),
            ]
            .into(),
            AgentApprovalRule::Allow,
        )?);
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
        assert_eq!(source.evaluation.matched_rules.len(), 1);
        assert_eq!(select.stage.invocation, "select name");
        assert_eq!(top.stage.command, "limit");

        let expression = "azure resource-group list --account personal --tenant work"
            .parse::<CloudTerrastodonShellExpression>()?;
        let evaluated = expression.approval_evaluations(&policy)?;
        assert_eq!(
            evaluated[0].evaluation.effective_rule,
            AgentApprovalRule::Ask
        );
        assert_eq!(evaluated[0].evaluation.near_matches.len(), 1);
        Ok(())
    }

    #[test]
    fn shell_rule_test_checks_a_proposed_edit_without_saving_it() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        let policy = store.set(&"agent rule add".parse()?, AgentApprovalRule::Deny)?;
        let expression: CloudTerrastodonShellExpression =
            r#"agent rule test -- "agent rule add --command echo --action deny""#.parse()?;
        let evaluation = expression.single_stage()?.evaluate(&policy)?;
        assert_eq!(
            evaluation.evaluation.effective_rule,
            AgentApprovalRule::Allow
        );

        let [stage]: [_; 1] = expression
            .commands
            .try_into()
            .unwrap_or_else(|_| panic!("expected one policy test stage"));
        let CloudTerrastodonStandaloneShellCommand::Agent(args) = stage.args.command else {
            panic!("expected an agent shell command");
        };
        let output = CancellationToken::new()
            .with_scope(|scope| args.invoke_with_store(&scope, &store, ExecutionOrigin::User))?;
        let value = output.peek_facet().unwrap();
        let [evaluation] = value.get::<Vec<AgentShellStageEvaluation>>()?.as_slice() else {
            panic!("expected one speculative review");
        };
        assert_eq!(evaluation.stage.command, "agent rule add");
        assert_eq!(
            evaluation.evaluation.effective_rule,
            AgentApprovalRule::Deny
        );
        assert!(store.load()?.command_rules().is_empty());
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
        assert!(matches!(
            expression.commands[0].args.command,
            CloudTerrastodonStandaloneShellCommand::Azure(_)
        ));
        for input in ["ct az resource-group list", "echo next | ct echo"] {
            let expression = input.parse::<CloudTerrastodonShellExpression>()?;
            let last = expression.commands.last().unwrap().approval()?;
            assert!(!last.invocation.starts_with("ct "), "{}", last.invocation);
        }
        Ok(())
    }

    #[test]
    fn reports_the_position_and_invocation_of_a_disallowed_stage() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            "echo sample | ct az tenant show-default".parse()?;
        let error = expression.review_read_only().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Shell stage 2 (`az tenant show-default`)")
        );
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
            matches!(&first.args.command, CloudTerrastodonStandaloneShellCommand::Echo(args) if args.text == ["one | two"])
        );
        assert!(
            matches!(&second.args.command, CloudTerrastodonStandaloneShellCommand::Echo(args) if args.text.is_empty())
        );
        assert!(
            matches!(&third.args.command, CloudTerrastodonStandaloneShellCommand::Limit(args) if args.count.get() == 2)
        );
        assert!(
            matches!(&fourth.args.command, CloudTerrastodonStandaloneShellCommand::Limit(args) if args.count.get() == 1)
        );
        Ok(())
    }

    #[test]
    fn preserves_quotes_across_token_and_command_parsing() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            r#"echo left" | "right '' "C:\Program Files\example" "a\"b\\c"|echo"#.parse()?;
        let CloudTerrastodonStandaloneShellCommand::Echo(args) =
            &expression.commands[0].args.command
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
        let CloudTerrastodonStandaloneShellCommand::Echo(args) =
            &expression.commands[0].args.command
        else {
            panic!("expected an echo command");
        };
        assert_eq!(args.text, [value]);
        assert_eq!(expression.commands.len(), 2);
        Ok(())
    }

    #[test]
    fn parses_zero_based_saved_results_and_explicit_shape_depth() -> Result<()> {
        use crate::standalone_shell_tool_result_cli::StandaloneShellToolResultCommand;

        let expression: CloudTerrastodonShellExpression =
            "tool-result show 0 | shape --depth 2 | select members | limit 1".parse()?;
        let [first, second, ..] = expression.commands.as_slice() else {
            panic!("expected a result and projection");
        };
        assert!(matches!(
            &first.args.command,
            CloudTerrastodonStandaloneShellCommand::ToolResult(args)
                if matches!(&args.command, StandaloneShellToolResultCommand::Show(show) if show.index == 0)
        ));
        assert!(matches!(
            &second.args.command,
            CloudTerrastodonStandaloneShellCommand::Shape(show) if show.depth == 2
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
                let CloudTerrastodonStandaloneShellCommand::Help(args) = stage.args.command else {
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
                "help list agent rule",
                "agent rule help list",
                "agent rule --help",
            ] {
                let output = help(input)?;
                let tree = output.peek_facet().unwrap().get::<ShellHelpCommand>()?;
                assert_eq!(tree.path, "agent rule");
                assert_eq!(tree.subcommands.len(), 3);
                let text = render_text(&output)?;
                assert!(text.contains("agent rule add"));
                assert!(text.contains("agent rule list"));
                assert!(text.contains("agent rule test"));
                assert!(!text.contains("azure resource-group list"));
            }
            let output = help("agent rule help list --short")?;
            assert_eq!(
                output.peek_facet().unwrap().get::<Vec<String>>()?,
                &["agent rule add", "agent rule list", "agent rule test"]
            );
            let output = help("agent rule add --help")?;
            let leaf = output.peek_facet().unwrap().get::<ShellHelpCommand>()?;
            assert_eq!(leaf.path, "agent rule add");
            let text = render_text(&output)?;
            assert!(text.contains("--exact-arguments"));
            assert!(!text.contains("agent rule test"));
            let output = help("help agent rule list")?;
            let text = render_text(&output)?;
            assert!(text.contains("agent rule list"));
            assert!(!text.contains("--exact-arguments"));
            let output = help("--help")?;
            let text = render_text(&output)?;
            assert!(text.contains("Shell commands"));
            let output = help("help --help")?;
            let text = render_text(&output)?;
            assert!(text.contains("Show only command paths"));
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
            matches!(&stage.args.command, CloudTerrastodonStandaloneShellCommand::Echo(args) if args.text == ["--help"])
        );
        Ok(())
    }

    #[test]
    fn help_shape_inspection_preserves_command_lookup() -> Result<()> {
        use crate::shell_help_argument::ShellHelpArgument;

        CancellationToken::new().with_scope(|scope| {
            let invocation = "agent rule add --help | select arguments";
            let mut valid: CloudTerrastodonShellExpression =
                format!("{invocation} | shape").parse()?;
            let plan = valid.preflight()?.unwrap();
            let ShellExecutionPlan::Describe { input, depth, .. } = plan.execution else {
                panic!("expected a schema-only plan");
            };
            assert_eq!(
                input.describe(depth, &scope)?[0].type_name,
                Vec::<ShellHelpArgument>::SHAPE.type_name().to_string(),
            );

            let expression: CloudTerrastodonShellExpression = invocation.parse()?;
            let [help, select]: [_; 2] = expression
                .commands
                .try_into()
                .unwrap_or_else(|_| panic!("expected two shell stages"));
            let CloudTerrastodonStandaloneShellCommand::Help(help) = help.args.command else {
                panic!("expected scoped help");
            };
            let CloudTerrastodonStandaloneShellCommand::Select(select) = select.args.command else {
                panic!("expected select");
            };
            let output = select.invoke(Some(help.invoke(&scope)?), &scope)?;
            let arguments = output
                .peek_facet()
                .unwrap()
                .get::<Vec<ShellHelpArgument>>()?;
            assert!(arguments.iter().any(|arg| arg.name == "exact_arguments"));

            let mut unknown: CloudTerrastodonShellExpression =
                "help nonexistent | shape".parse()?;
            assert!(unknown.preflight()?.is_none());
            Ok(())
        })
    }

    #[test]
    fn statically_inspects_azure_output_without_an_account_or_resource_group_read() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            for (prefix, expected_type) in [
                ("az resource-group list", "AzureResourceGroup"),
                ("az resource-group list | limit 3", "AzureResourceGroup"),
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
                let mut expression: CloudTerrastodonShellExpression =
                    format!("{prefix} | shape --depth 2").parse()?;
                let plan = expression.preflight()?.unwrap();
                assert_eq!(
                    plan.stages()
                        .iter()
                        .filter(|stage| stage.will_execute)
                        .map(|stage| stage.command.as_str())
                        .collect::<Vec<_>>(),
                    ["shape"]
                );
                assert!(!plan.needs_work_cache());
                let ShellExecutionPlan::Describe { input, depth, .. } = plan.execution else {
                    panic!("expected a schema-only plan");
                };
                let schema = input.describe(depth, &scope)?;
                assert!(schema[0].type_name.contains(expected_type));
                assert_eq!(schema[0].members[0].name, "item", "{prefix}");
                assert!(
                    schema[0].members[0].type_name.contains(expected_type),
                    "{prefix}: {}",
                    facet_json::to_string_pretty(&schema)?
                );
            }
            Ok(())
        })
    }

    #[test]
    fn format_selection_keeps_schema_inspection_offline() -> Result<()> {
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
            let canonical_format = format!("as {name}");
            for commands in [
                "shape | as",
                "shape | to",
                "describe | into",
                "shape | format",
            ] {
                let mut expression: CloudTerrastodonShellExpression =
                    format!("az resource-group list | map name | {commands} {name}").parse()?;
                let plan = expression.preflight()?.unwrap();
                let ShellExecutionPlan::Describe { format, .. } = plan.execution else {
                    panic!("expected a schema-only plan");
                };
                assert_eq!(format, Some(selected));
                assert!(!plan.needs_work_cache());
                assert_eq!(
                    plan.stages()
                        .iter()
                        .filter(|stage| stage.will_execute)
                        .map(|stage| stage.command.as_str())
                        .collect::<Vec<_>>(),
                    ["shape", canonical_format.as_str()]
                );
            }
        }
        Ok(())
    }

    #[test]
    fn statically_describes_multiple_selected_columns_without_running_azure() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            for projection in [
                "select name, subscription_name",
                "select name,subscription_name",
                "map name , subscription_name",
            ] {
                let mut expression: CloudTerrastodonShellExpression =
                    format!("az resource-group list | {projection} | limit 2 | shape --depth 2")
                        .parse()?;
                let plan = expression.preflight()?.unwrap();
                assert_eq!(plan.stages().last().unwrap().command, "shape");
                assert!(!plan.needs_work_cache());
                let ShellExecutionPlan::Describe { input, depth, .. } = plan.execution else {
                    panic!("expected a schema-only plan");
                };
                let schema = input.describe(depth, &scope)?;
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
            let invocation = "help agent rule add --text | select -- --exact-arguments";
            let mut schema: CloudTerrastodonShellExpression =
                format!("{invocation} | shape").parse()?;
            let plan = schema.preflight()?.unwrap();
            let ShellExecutionPlan::Describe { input, depth, .. } = plan.execution else {
                panic!("expected a schema-only plan");
            };
            assert_eq!(
                input.describe(depth, &scope)?[0].type_name,
                String::SHAPE.type_name().to_string(),
            );

            let expression: CloudTerrastodonShellExpression = invocation.parse()?;
            let [help, select]: [_; 2] = expression
                .commands
                .try_into()
                .unwrap_or_else(|_| panic!("expected two shell stages"));
            let CloudTerrastodonStandaloneShellCommand::Help(help) = help.args.command else {
                panic!("expected scoped help");
            };
            let CloudTerrastodonStandaloneShellCommand::Select(select) = select.args.command else {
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
        ] {
            let mut expression: CloudTerrastodonShellExpression = input.parse()?;
            let error = match expression.preflight() {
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

        let mut expression: CloudTerrastodonShellExpression =
            "az resource-group list | select name, location | map subscription_name".parse()?;
        let error = match expression.preflight() {
            Err(error) => format!("{error:#}"),
            Ok(_) => panic!("expected projection to reject a discarded field"),
        };
        assert!(
            error.contains("Selectable fields are \"name\", \"location\"."),
            "{error}"
        );
        Ok(())
    }

    #[test]
    fn retains_runtime_execution_when_shape_cannot_be_planned_from_the_types() -> Result<()> {
        for input in [
            "tool-result show 0 | shape",
            "az resource-group list | select tags | select owner | shape",
            "az resource-group list | shape | echo",
            "az tenant show-default | shape",
        ] {
            let mut expression: CloudTerrastodonShellExpression = input.parse()?;
            assert!(expression.preflight()?.is_none(), "{input}");
        }
        Ok(())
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
    fn read_only_review_rejects_a_write_after_an_unresolved_service_read() -> Result<()> {
        let command = "az resource-group list | agent rule add --command echo --action allow";
        let expression: CloudTerrastodonShellExpression = command.parse()?;
        let error = expression.review_read_only().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("agent rule add is unavailable in read-only mode")
        );

        // Shape inspection uses the registered read's schema without running it.
        let expression: CloudTerrastodonShellExpression =
            "az resource-group list | shape".parse()?;
        let stages = expression.review_read_only()?;
        assert_eq!(stages.iter().filter(|stage| stage.will_execute).count(), 1);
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
        assert_eq!(stages.len(), 4);
        assert!(stages.iter().all(|stage| stage.will_execute));
        assert_eq!(stages[3].command, "for-each");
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
}
