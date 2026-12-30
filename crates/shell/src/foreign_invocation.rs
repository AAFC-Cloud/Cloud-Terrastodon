use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::ShellStageGlobalArgs;
use crate::foreign_shape::ForeignShape;
use crate::provider_daemon_pool::POOL;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_stage_command::ShellStageCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_ctmp::Argument;
use cloud_terrastodon_ctmp::CtmpCallRequest;
use cloud_terrastodon_ctmp::Output;
use cloud_terrastodon_ctmp::Thing;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::ValueProvenance;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_mods::Store;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet_value::Value;
use std::collections::BTreeMap;

/// A resolved provider call. The build key pins the complete embedded contract
/// through the executable digest, even if the selection changes during review.
pub(crate) struct ForeignInvocation {
    lineage: ValueProvenance,
    pipeline_json: Option<String>,
    command: String,
    pub key: String,
    pub pipeline_text: Option<String>,
    pub plan: InvocationPlan,
    pub(crate) streaming: bool,
    pub output: Option<ForeignShape>,
    pub arguments: BTreeMap<String, Vec<String>>,
}

impl ForeignInvocation {
    /// Resolve the text as data. No reparsing of generated speech as shell syntax.
    pub(crate) fn bind_text(
        &mut self,
        input: &CliOutput,
        stage: &AgentShellStage,
    ) -> Result<AgentShellStage> {
        let field = self
            .pipeline_text
            .take()
            .ok_or_else(|| eyre!("missing pipeline field"))?;
        let text = input
            .peek_facet()
            .and_then(|v| v.innermost_peek().as_str())
            .ok_or_else(|| eyre!("expected text for {field}"))?;
        ensure!(
            !text.trim().is_empty(),
            "no text to pass to {}",
            self.command
        );
        self.lineage = self.lineage.join(input.provenance());
        self.pipeline_json = Some(facet_json::to_string(&text.to_owned())?);
        self.arguments.insert(field.clone(), vec![text.to_owned()]);
        let mut bound = stage.clone();
        bound
            .arguments
            .insert(field, facet_json::to_string(&[text.to_owned()])?);
        bound.canonical_arguments = Some(CanonicalOperationArguments::new(facet_json::from_str(
            &facet_json::to_string(&self.arguments)?,
        )?));
        bound.invocation = format!(
            "{} -- {}",
            stage.invocation,
            facet_json::to_string(&text.to_owned())?
        );
        bound.needs_pipeline_input = false;
        Ok(bound)
    }

    pub(crate) async fn invoke(mut self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        // A bound flag or a branch condition can carry hidden content even
        // when the command has no pipeline text. Protect diagnostics too.
        if let Some(stage) = executor.stage_request() {
            for source in stage
                .argument_provenance
                .values()
                .chain(stage.pipeline_input.iter().map(|input| &input.provenance))
            {
                self.lineage = self.lineage.join(source);
            }
        }
        let store = crate::mod_store()?;
        let epoch = Store::generation();
        let stamp = store.catalogue_stamp()?;
        let snapshot = store.snapshot()?;
        snapshot.require_active(&self.key)?;
        let (build, d) = snapshot.catalogue.resolve(&self.key)?;
        let command_path: Vec<_> = self.command.split_whitespace().map(str::to_owned).collect();
        let mut node = d
            .commands
            .iter()
            .find(|c| Some(&c.name) == command_path.first())
            .ok_or_else(|| eyre!("missing root"))?;
        for name in command_path.iter().skip(1) {
            node = node.child(name).ok_or_else(|| eyre!("unknown command"))?;
        }
        let contract = node
            .contract
            .as_ref()
            .ok_or_else(|| eyre!("missing contract"))?;
        let Some(Thing::Record(fields)) = d.things.get(&contract.input) else {
            eyre::bail!("expected CTMP argument record");
        };
        let mut args = BTreeMap::new();
        for (name, values) in &self.arguments {
            let mut ty = fields
                .get(name)
                .ok_or_else(|| eyre!("undeclared argument {name}"))?;
            while let Some(Thing::Optional(inner) | Thing::Pointer(inner)) = d.things.get(ty) {
                ty = inner;
            }
            let list = matches!(d.things.get(ty), Some(Thing::List(_)));
            if let Some(Thing::List(inner)) = d.things.get(ty) {
                ty = inner;
            }
            while let Some(Thing::Pointer(inner)) = d.things.get(ty) {
                ty = inner;
            }
            let textual = match d.things.get(ty) {
                Some(Thing::Scalar(name)) => matches!(
                    name.as_str(),
                    "String" | "str" | "char" | "PathBuf" | "Timestamp" | "Uuid" | "Url"
                ),
                Some(Thing::Enum(_)) => true,
                _ => false,
            };
            let mut parsed = values
                .iter()
                .map(|value| {
                    if textual {
                        Ok(Value::from(value.clone()))
                    } else {
                        eyre::Ok(facet_json::from_str::<Value>(value)?)
                    }
                })
                .collect::<Result<Vec<_>>>()?;
            args.insert(
                name.clone(),
                if list {
                    facet_json::from_str(&facet_json::to_string(&parsed)?)?
                } else {
                    ensure!(parsed.len() == 1, "expected scalar {name}");
                    parsed.remove(0)
                },
            );
        }
        let request = CtmpCallRequest {
            command_path,
            arguments_json: facet_json::to_string(&args)?,
            pipeline_input_json: self.pipeline_json,
            streaming: self.streaming,
        };
        request.validate(d)?;
        let canonical = CanonicalOperationArguments::new(facet_json::from_str(
            &facet_json::to_string(&self.arguments)?,
        )?);
        let (admitted, timeout) = executor
            .admit_provider(self.plan, contract.input.clone(), canonical)
            .await?;
        let work = crate::shell_stream::supervise_provider(async {
            let session = POOL
                .acquire(&self.key, epoch, stamp, build.clone(), &admitted)
                .await?;
            session.call(&admitted, d, request, &self.lineage).await
        });
        let mut rows = if let Some(limit) = timeout {
            tokio::time::timeout(limit, work)
                .await
                .wrap_err("CTMP invocation timed out")??
        } else {
            work.await?
        };
        let output = if self
            .output
            .as_ref()
            .is_some_and(ForeignShape::is_text_result)
        {
            let mut values = rows
                .into_iter()
                .map(|row| match row {
                    Ok(v) => eyre::Ok(facet_json::from_str::<Result<String, String>>(
                        &facet_json::to_string(&v)?,
                    )?),
                    Err(e) => Ok(Err(e)),
                })
                .collect::<Result<Vec<_>>>()?;
            if self.streaming {
                CliOutput::facet(values)
            } else {
                CliOutput::facet(values.pop().ok_or_else(|| eyre!("missing result"))?)
            }
        } else if self.streaming {
            CliOutput::facet(
                rows.into_iter()
                    .map(|row| match row {
                        Ok(v) => eyre::Ok(v),
                        Err(e) => crate::provider_session::error_row(e),
                    })
                    .collect::<Result<Vec<Value>>>()?,
            )
        } else if matches!(contract.output, Output::Unit) {
            CliOutput::none()
        } else {
            let value = rows
                .pop()
                .ok_or_else(|| eyre!("missing result"))?
                .map_err(|e| eyre!("{e}"))?;
            if let Some(text) = value.as_string() {
                CliOutput::facet(text.as_str().to_owned())
            } else {
                CliOutput::facet(value)
            }
        };
        Ok(output.with_provenance(self.lineage))
    }
    pub(crate) fn resolve(
        snapshot: &Snapshot,
        args: &[String],
        invocation: &str,
        position: usize,
        global_args: &ShellStageGlobalArgs,
    ) -> Result<Option<ShellPipelineStage>> {
        for (build, descriptor) in snapshot.foreign() {
            let Some(mut node) = descriptor
                .commands
                .iter()
                .find(|c| c.spellings().any(|s| s == args[0]))
            else {
                continue;
            };
            let mut path = vec![node.name.clone()];
            let mut required_contexts = node.required_contexts.clone();
            let mut rest = &args[1..];
            while let Some(child) = rest.first().and_then(|next| node.child(next)) {
                path.push(child.name.clone());
                required_contexts.extend_from_slice(&child.required_contexts);
                node = child;
                rest = &rest[1..];
            }
            // An explicitly registered child wins. Preserve literal text such as
            // 'say help' and the end-of-options separator.
            let bare_help = rest.first().is_some_and(|s| s == "help")
                && !node.arguments.iter().any(|arg| {
                    arg.flags.is_empty()
                        && (arg.accepted_values.is_empty()
                            || arg.accepted_values.iter().any(|v| v == "help"))
                });
            if bare_help
                || rest
                    .last()
                    .is_some_and(|arg| matches!(arg.as_str(), "--help" | "-h"))
                    && !rest.iter().any(|arg| arg == "--")
            {
                ensure!(args[0] != "help", "help is reserved for shell discovery");
                if bare_help {
                    path.extend_from_slice(&rest[1..]);
                }
                path.insert(0, "help".to_owned());
                return CloudTerrastodonShellExpression::parse_command(path, position).map(Some);
            }
            let command = path.join(" ");
            let contract = node
                .contract
                .as_ref()
                .ok_or_else(|| eyre!("expected a registered subcommand of {command}"))?;
            let output = match &contract.output {
                Output::Unavailable => {
                    eyre::bail!(
                        "{command} has unavailable output metadata in this build. Check for an updated provider in Mods."
                    );
                }
                Output::Unit => None,
                Output::Value(name) | Output::Stream(name) => {
                    Some(ForeignShape::new(name.clone(), descriptor.things.clone()))
                }
            };
            let mut arguments = Self::bind(&node.arguments, rest, node.pipeline_text.as_deref())?;
            let pipeline_text = node
                .pipeline_text
                .clone()
                .filter(|name| !arguments.contains_key(name));
            let mut defaults = Vec::new();
            for arg in &node.arguments {
                ensure!(
                    !arg.sensitive || !arguments.contains_key(&arg.name),
                    "configure credentials in the provider instead of passing secrets through shell history"
                );
                if let Some(value) = &arg.shell_default
                    && !arguments.contains_key(&arg.name)
                {
                    arguments.insert(arg.name.clone(), vec![value.clone()]);
                    defaults.push(format!("Shell default {} = {value}", arg.name));
                }
            }
            let canonical = facet_json::from_str(&facet_json::to_string(&arguments)?)?;
            let key = build.key(&descriptor.id);
            let operation_name = format!("ctmp/{}/{key}/{command}", build.manifest.provider);
            let plan = InvocationPlan::from_snapshot(TransitiveActionSubspaceSnapshot {
                operation: operation_name.clone(),
                subspace: "default".into(),
                direct_effects: contract.effects.clone(),
                children: vec![],
            });
            let mut notes = vec![format!("Provider {} · {key}", build.manifest.provider)];
            notes.extend(defaults);
            notes.extend(global_args.notes());
            let streaming = matches!(contract.output, Output::Stream(_));
            let approval = AgentShellStage {
                attempt_id: None,
                run_as: None,
                resources: Vec::new(),
                argument_provenance: Default::default(),
                pipeline_input: None,
                required_contexts,
                command: command.clone(),
                operation_name,
                invocation: invocation.to_owned(),
                arguments: arguments
                    .iter()
                    .map(|(name, values)| eyre::Ok((name.clone(), facet_json::to_string(values)?)))
                    .collect::<Result<_>>()?,
                argument_shapes: vec![contract.input.clone()],
                canonical_arguments: Some(CanonicalOperationArguments::new(canonical)),
                presented_arguments: None,
                args_snapshot: None,
                will_execute: true,
                streams_rows: streaming,
                deferred_preparation: false,
                invocation_plan: Some(plan.clone()),
                notes,
                resolved_scope: None,
                needs_pipeline_input: false,
                rule_change: None,
                global_args: global_args.clone(),
            };
            return Ok(Some(ShellPipelineStage::parsed(
                ShellStageCommand::Foreign(Box::new(Self {
                    lineage: Default::default(),
                    pipeline_json: None,
                    command: command.clone(),
                    streaming,
                    pipeline_text,
                    key,
                    plan,
                    output,
                    arguments,
                })),
                Some(approval),
                position,
                command,
                global_args.clone(),
            )));
        }
        Ok(None)
    }

    fn bind(
        spec: &[Argument],
        tokens: &[String],
        pipeline_text: Option<&str>,
    ) -> Result<BTreeMap<String, Vec<String>>> {
        let mut values = BTreeMap::<String, Vec<String>>::new();
        let mut positional = spec.iter().filter(|a| a.flags.is_empty()).peekable();
        let mut tokens = tokens.iter();
        let mut literal = false;
        while let Some(token) = tokens.next() {
            if !literal && token == "--" {
                literal = true;
                continue;
            }
            let (arg, value) = if !literal && token.starts_with('-') && token != "-" {
                let (name, inline) = token
                    .split_once('=')
                    .map_or((token.as_str(), None), |(k, v)| (k, Some(v)));
                let arg = spec
                    .iter()
                    .find(|a| a.flags.iter().any(|f| f == name))
                    .ok_or_else(|| eyre!("unknown flag {name}"))?;
                let value = if arg.counted || arg.value_type == "bool" {
                    inline.unwrap_or("true")
                } else if let Some(value) = inline {
                    value
                } else {
                    tokens
                        .next()
                        .ok_or_else(|| eyre!("missing value for {name}"))?
                        .as_str()
                };
                (arg, value)
            } else {
                let arg = *positional
                    .peek()
                    .ok_or_else(|| eyre!("unexpected positional argument"))?;
                if !arg.repeatable {
                    positional.next();
                }
                (arg, token.as_str())
            };
            ensure!(
                arg.accepted_values.is_empty() || arg.accepted_values.iter().any(|v| v == value),
                "invalid value for {}",
                arg.name
            );
            let field = values.entry(arg.name.clone()).or_default();
            ensure!(
                field.is_empty() || arg.repeatable || arg.counted,
                "duplicate argument {}",
                arg.name
            );
            field.push(value.to_owned());
        }
        for arg in spec {
            ensure!(
                !arg.required
                    || arg.has_default
                    || values.contains_key(&arg.name)
                    || pipeline_text == Some(arg.name.as_str()),
                "missing required argument {}",
                arg.name
            );
        }
        Ok(values)
    }

    pub fn shape(&self) -> Option<ShellPipelineShape> {
        use facet::Facet;
        self.output.clone().map(|shape| {
            if shape.is_text_result() {
                if self.streaming {
                    ShellPipelineShape::List(<Result<String, String>>::SHAPE)
                } else {
                    ShellPipelineShape::reflected(<Result<String, String>>::SHAPE)
                }
            } else if shape.is_string() {
                if self.streaming {
                    ShellPipelineShape::List(String::SHAPE)
                } else {
                    ShellPipelineShape::reflected(String::SHAPE)
                }
            } else if self.streaming {
                ShellPipelineShape::Foreign(shape.into_list())
            } else {
                ShellPipelineShape::Foreign(shape)
            }
        })
    }
}
