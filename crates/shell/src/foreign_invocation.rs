use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::ShellStageGlobalArgs;
use crate::foreign_shape::ForeignShape;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_stage_command::ShellStageCommand;
use cloud_terrastodon_ctmp::Argument;
use cloud_terrastodon_ctmp::Output;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;

/// A resolved provider call. The build key pins the complete embedded contract
/// through the executable digest, even if the selection changes during review.
pub(crate) struct ForeignInvocation {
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
        input: &cloud_terrastodon_app::CliOutput,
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
        self.arguments.insert(field.clone(), vec![text.to_owned()]);
        let mut bound = stage.clone();
        bound
            .arguments
            .insert(field.clone(), format!("{:?}", [text]));
        bound.canonical_arguments = Some(CanonicalOperationArguments::new(facet_json::from_str(
            &facet_json::to_string(&self.arguments)?,
        )?));
        bound.invocation = format!("{} -- {:?}", stage.invocation, text);
        bound.needs_pipeline_input = false;
        Ok(bound)
    }

    pub(crate) async fn invoke(
        self,
        executor: &cloud_terrastodon_execution::CloudTerrastodonExecutor,
    ) -> Result<cloud_terrastodon_app::CliOutput> {
        use crate::provider_session::ProviderSession;
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_registry::Effect;
        use std::time::Duration;
        let store = crate::mod_store()?;
        let stamp = store.catalogue_stamp()?;
        let snapshot = store.snapshot()?;
        snapshot.require_active(&self.key)?;
        let (build, descriptor) = snapshot.catalogue.resolve(&self.key)?;
        let mut path = self.command.split_whitespace();
        let root = path.next().ok_or_else(|| eyre!("empty provider path"))?;
        let mut node = descriptor
            .commands
            .iter()
            .find(|c| c.name == root)
            .ok_or_else(|| eyre!("unknown provider"))?;
        for name in path {
            node = node.child(name).ok_or_else(|| eyre!("unknown operation"))?;
        }
        let contract = node
            .contract
            .as_ref()
            .ok_or_else(|| eyre!("missing contract"))?;
        let audio = node.transport.as_deref() == Some(cloud_terrastodon_ctmp::StdioCall::TRANSPORT);
        if audio {
            ensure!(
                self.output
                    .as_ref()
                    .is_some_and(ForeignShape::is_text_result),
                "unsupported CTMP result type"
            );
        } else {
            ensure!(
                node.name == "status" && contract.effects == [Effect::Read],
                "{} has no supported runtime codec",
                self.command
            );
            cloud_terrastodon_ctmp_vox::check_status(descriptor, contract)?;
        }
        let arguments = facet_json::to_string(&self.arguments)?;
        let canonical = CanonicalOperationArguments::new(facet_json::from_str(&arguments)?);
        let (admitted, timeout) = executor
            .admit_provider(self.plan, contract.input.clone(), canonical)
            .await?;
        if audio {
            let work = ProviderSession::call(
                (&snapshot, stamp),
                &admitted,
                &self.key,
                build.clone(),
                cloud_terrastodon_ctmp::StdioCall {
                    command: self.command,
                    arguments: self.arguments,
                },
                self.streaming,
            );
            let work = crate::shell_stream::supervise_provider(work);
            let mut results = if let Some(limit) = timeout {
                tokio::time::timeout(limit, work)
                    .await
                    .map_err(|_| eyre!("CTMP invocation timed out"))??
            } else {
                work.await?
            };
            if self.streaming {
                return Ok(CliOutput::facet(results));
            }
            return Ok(CliOutput::facet(
                results
                    .pop()
                    .ok_or_else(|| eyre!("missing scalar result"))?,
            ));
        }
        let cap = Duration::from_secs(15);
        let work = ProviderSession::status(
            (&snapshot, stamp),
            &admitted,
            &self.key,
            build.clone(),
            self.command,
            arguments,
        );
        tokio::select! {
            biased;
            _ = admitted.cancellation().cancelled() => Err(eyre!("Vox invocation cancelled")),
            response = tokio::time::timeout(timeout.unwrap_or(cap).min(cap),work) => {
                Ok(CliOutput::facet(response.map_err(|_|eyre!("Vox invocation timed out"))??))
            }
        }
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
            let approval = AgentShellStage {
                resources: Vec::new(),
                argument_provenance: Default::default(),
                pipeline_input: None,
                required_contexts,
                command: command.clone(),
                operation_name,
                invocation: invocation.to_owned(),
                arguments: arguments
                    .iter()
                    .map(|(k, v)| (k.clone(), format!("{v:?}")))
                    .collect(),
                argument_shapes: vec![contract.input.clone()],
                canonical_arguments: Some(CanonicalOperationArguments::new(canonical)),
                presented_arguments: None,
                args_snapshot: None,
                will_execute: true,
                invocation_plan: Some(plan.clone()),
                notes,
                resolved_scope: None,
                needs_pipeline_input: false,
                rule_change: None,
                global_args: global_args.clone(),
            };
            return Ok(Some(ShellPipelineStage {
                args: ShellStageCommand::Foreign(Box::new(Self {
                    command: command.clone(),
                    streaming: matches!(contract.output, Output::Stream(_)),
                    pipeline_text,
                    key,
                    plan,
                    output,
                    arguments,
                })),
                approval: Some(approval),
                position,
                command_path: command,
                global_args: global_args.clone(),
            }));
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
                ShellPipelineShape::reflected(String::SHAPE)
            } else {
                ShellPipelineShape::Foreign(shape)
            }
        })
    }
}
