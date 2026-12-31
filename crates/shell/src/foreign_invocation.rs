use crate::AgentApprovalStore;
use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression;
use crate::ShellStageGlobalArgs;
use crate::foreign_shape::ForeignShape;
use crate::provider_daemon_pool::POOL;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_pipeline_stage::ShellPipelineStage;
use crate::shell_stage_command::ShellStageCommand;
use crate::shell_variable_access::ShellVariableAccess;
use crate::stream_pipeline::StreamPipeline;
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
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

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
    pub(crate) stream_input_control: Option<String>,
    pub(crate) stream_end_control: Option<String>,
    pub(crate) accepts_stream_input: bool,
    pub output: Option<ForeignShape>,
    pub arguments: BTreeMap<String, Vec<String>>,
}

impl ForeignInvocation {
    pub(crate) fn command_name(&self) -> &str {
        &self.command
    }

    /// Extract incremental text from a streamed item while preserving exact
    /// whitespace tokens (such as `" sky"`). Skips `null` and empty strings.
    pub(crate) fn extract_stream_text(value: &Value) -> Option<String> {
        if let Some(text) = value.as_string() {
            let text = text.as_str();
            return (!text.is_empty()).then(|| text.to_owned());
        }
        if let Some(object) = value.as_object() {
            for key in ["text", "token", "value"] {
                if let Some(field) = object.get(key)
                    && let Some(text) = field.as_string()
                {
                    let text = text.as_str();
                    return (!text.is_empty()).then(|| text.to_owned());
                }
            }
        }
        None
    }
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

    pub(crate) async fn invoke(
        mut self,
        executor: &CloudTerrastodonExecutor,
        input: Option<CliOutput>,
        stream_input: Option<StreamPipeline>,
        variables: &mut ShellVariableAccess<'_>,
        rule_store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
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
        if let Some(collected) = &input {
            self.lineage = self.lineage.join(collected.provenance());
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
        if self.accepts_stream_input {
            ensure!(
                self.stream_input_control.is_some()
                    && node.stream_input_control == self.stream_input_control
                    && node.stream_end_control == self.stream_end_control,
                "provider streaming input controls changed after resolution"
            );
        }
        let canonical = CanonicalOperationArguments::new(facet_json::from_str(
            &facet_json::to_string(&self.arguments)?,
        )?);
        let (admitted, timeout) = executor
            .admit_provider(self.plan, contract.input.clone(), canonical)
            .await?;
        let lineage = self.lineage.clone();
        let accepts_stream_input = self.accepts_stream_input;
        let key = self.key.clone();
        let work = crate::shell_stream::supervise_provider(async {
            let session = POOL
                .acquire(&key, epoch, stamp, build.clone(), &admitted)
                .await?;
            if let Some(stream_pipeline) = stream_input {
                let parent_cancellation = admitted.cancellation().clone();
                let (_, paired) = admitted.with_async_child_scope(|group| async move {
                    let (input_tx, input_rx) = tokio::sync::mpsc::channel::<Option<String>>(32);
                    let upstream_failed = AtomicBool::new(false);
                    let producer = async {
                        let result = stream_pipeline
                            .stream_into(
                                &group,
                                variables,
                                rule_store,
                                input_tx,
                                Self::extract_stream_text,
                            )
                            .await;
                        if result.is_err() && !parent_cancellation.is_cancelled() {
                            upstream_failed.store(true, Ordering::Release);
                            group
                                .cancellation()
                                .request_cancel("upstream stream failed");
                        }
                        result
                    };
                    let consumer = async {
                        let result = session
                            .call_with_stream_input(&group, d, request, &lineage, Some(input_rx))
                            .await;
                        group
                            .cancellation()
                            .request_cancel("provider stream finished");
                        result
                    };
                    let (producer_result, consumer_result) = tokio::join!(producer, consumer);
                    parent_cancellation.bail_if_cancelled()?;
                    if upstream_failed.load(Ordering::Acquire) {
                        let provenance = producer_result?;
                        return eyre::Ok((consumer_result?, Some(provenance)));
                    }
                    let rows = consumer_result?;
                    let upstream_provenance = match producer_result {
                        Ok(provenance) => Some(provenance),
                        Err(error)
                            if error.chain().any(|cause| {
                                cause.is::<teamy_cancellation::CancellationError>()
                            }) =>
                        {
                            None
                        }
                        Err(error) => return Err(error),
                    };
                    eyre::Ok((rows, upstream_provenance))
                });
                paired.await
            } else if accepts_stream_input && let Some(collected) = input {
                let raw_rows = crate::shell_stream::rows(&collected, admitted.cancellation())?;
                let chunks: Vec<String> = raw_rows
                    .iter()
                    .filter_map(Self::extract_stream_text)
                    .collect();
                let parent_cancellation = admitted.cancellation().clone();
                let (_, paired) = admitted.with_async_child_scope(|group| async move {
                    let (input_tx, input_rx) = tokio::sync::mpsc::channel::<Option<String>>(32);
                    let producer = async {
                        for chunk in chunks {
                            tokio::select! {
                                biased;
                                _ = group.cancellation().cancelled() => {
                                    group.cancellation().bail_if_cancelled()?;
                                }
                                sent = input_tx.send(Some(chunk)) => {
                                    if sent.is_err() {
                                        return eyre::Ok(());
                                    }
                                }
                            }
                        }
                        tokio::select! {
                            biased;
                            _ = group.cancellation().cancelled() => {
                                group.cancellation().bail_if_cancelled()?;
                            }
                            _ = input_tx.send(None) => {}
                        }
                        eyre::Ok(())
                    };
                    let consumer = async {
                        let result = session
                            .call_with_stream_input(&group, d, request, &lineage, Some(input_rx))
                            .await;
                        group
                            .cancellation()
                            .request_cancel("provider stream finished");
                        result
                    };
                    let (producer_result, consumer_result) = tokio::join!(producer, consumer);
                    parent_cancellation.bail_if_cancelled()?;
                    let rows = consumer_result?;
                    if let Err(error) = producer_result
                        && !error
                            .chain()
                            .any(|cause| cause.is::<teamy_cancellation::CancellationError>())
                    {
                        return Err(error);
                    }
                    eyre::Ok((rows, None))
                });
                paired.await
            } else {
                let rows = session.call(&admitted, d, request, &lineage).await?;
                Ok((rows, None))
            }
        });
        let (mut rows, upstream_provenance) = if let Some(limit) = timeout {
            tokio::time::timeout(limit, work)
                .await
                .wrap_err("CTMP invocation timed out")??
        } else {
            work.await?
        };
        if let Some(provenance) = upstream_provenance {
            self.lineage = self.lineage.join(&provenance);
        }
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
            ensure!(
                !matches!(contract.output, Output::Unavailable),
                "{command} has unavailable output metadata in this build. Check for an updated provider in Mods."
            );
            let mut arguments = Self::bind(&node.arguments, rest, node.pipeline_text.as_deref())?;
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
            let stream_flag_enabled = node.stream_flag.as_deref().is_some_and(|flag| {
                arguments
                    .get(flag)
                    .and_then(|values| values.last())
                    .is_some_and(|value| value == "true")
            });
            let streaming = matches!(contract.output, Output::Stream(_)) || stream_flag_enabled;
            let output = if stream_flag_enabled && let Some(name) = &node.stream_output {
                Some(ForeignShape::new(name.clone(), descriptor.things.clone()))
            } else {
                match &contract.output {
                    Output::Unavailable => unreachable!(),
                    Output::Unit => None,
                    Output::Value(name) | Output::Stream(name) => {
                        Some(ForeignShape::new(name.clone(), descriptor.things.clone()))
                    }
                }
            };
            let stream_input_control = streaming
                .then(|| node.stream_input_control.clone())
                .flatten()
                .filter(|name| node.controls.contains_key(name));
            let stream_end_control = streaming
                .then(|| node.stream_end_control.clone())
                .flatten()
                .filter(|name| node.controls.contains_key(name));
            let has_literal_pipeline_text = node
                .pipeline_text
                .as_ref()
                .is_some_and(|name| arguments.contains_key(name));
            let accepts_stream_input = stream_input_control.is_some() && !has_literal_pipeline_text;
            let pipeline_text = if accepts_stream_input {
                None
            } else {
                node.pipeline_text
                    .clone()
                    .filter(|name| !arguments.contains_key(name))
            };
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
                    stream_input_control,
                    stream_end_control,
                    accepts_stream_input,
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

#[cfg(test)]
mod tests {
    use super::ForeignInvocation;
    use eyre::Result;
    use facet_value::Value;

    #[test]
    fn extract_stream_text_preserves_whitespace_and_skips_empty_or_null() -> Result<()> {
        assert_eq!(
            ForeignInvocation::extract_stream_text(&Value::from(" sky")),
            Some(" sky".to_owned())
        );
        assert_eq!(
            ForeignInvocation::extract_stream_text(&Value::from(" ")),
            Some(" ".to_owned())
        );
        assert_eq!(
            ForeignInvocation::extract_stream_text(&Value::from("")),
            None
        );
        assert_eq!(ForeignInvocation::extract_stream_text(&Value::NULL), None);

        let token_obj: Value =
            facet_json::from_str(r#"{"sequence":1,"text":" blue","done":false}"#)?;
        assert_eq!(
            ForeignInvocation::extract_stream_text(&token_obj),
            Some(" blue".to_owned())
        );
        let empty_token_obj: Value =
            facet_json::from_str(r#"{"sequence":2,"text":"","done":true}"#)?;
        assert_eq!(
            ForeignInvocation::extract_stream_text(&empty_token_obj),
            None
        );

        let value_obj: Value = facet_json::from_str(r#"{"key":"a","value":"spoken"}"#)?;
        assert_eq!(
            ForeignInvocation::extract_stream_text(&value_obj),
            Some("spoken".to_owned())
        );
        Ok(())
    }
}
