use super::ChatMeasurement;
use super::ChatModelBackend;
use super::ChatModelEntry;
use super::ChatModelSelector;
use super::ChatModelTurnResponse;
use crate::provider_daemon_pool::POOL;
use crate::provider_daemon_pool::Stamp;
use cloud_terrastodon_ctmp::CtmpCallRequest;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_ctmp::ModelBackendChatFrame;
use cloud_terrastodon_ctmp::ModelBackendChatRequest;
use cloud_terrastodon_ctmp::ModelBackendListResponse;
use cloud_terrastodon_ctmp::ModelBackendMessage;
use cloud_terrastodon_ctmp::ModelBackendRole;
use cloud_terrastodon_ctmp::ModelBackendRoutes;
use cloud_terrastodon_ctmp::ModelBackendToolCall;
use cloud_terrastodon_ctmp::ModelBackendToolDefinition;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_mods::Build;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use cloud_terrastodon_ollama_types::OllamaImage;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolCallFunction;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use cloud_terrastodon_ollama_types::OllamaToolKind;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet_value::Value;
use std::future::Future;
use std::pin::Pin;

/// [`ChatModelBackend`] backed by an active CTMP v3 mod advertising [`ModelBackendRoutes`].
#[derive(Debug, Clone)]
pub struct CtmpChatModelBackend {
    pub mod_id: String,
    pub key: String,
    pub epoch: u64,
    pub stamp: Stamp,
    pub build: Build,
    pub descriptor: ModDescriptor,
    pub routes: ModelBackendRoutes,
}

impl CtmpChatModelBackend {
    pub(crate) fn new(
        key: String,
        epoch: u64,
        stamp: Stamp,
        build: Build,
        descriptor: ModDescriptor,
        routes: ModelBackendRoutes,
    ) -> Self {
        Self {
            mod_id: descriptor.id.clone(),
            key,
            epoch,
            stamp,
            build,
            descriptor,
            routes,
        }
    }

    pub(crate) fn build_list_request(&self) -> CtmpCallRequest {
        CtmpCallRequest {
            command_path: self.routes.list_command_path.clone(),
            arguments_json: "{}".into(),
            pipeline_input_json: None,
            streaming: false,
        }
    }

    pub(crate) fn build_chat_request(&self, body: &OllamaChatBody) -> Result<CtmpCallRequest> {
        let model = match ChatModelSelector::parse(&body.model)? {
            ChatModelSelector::Ctmp { mod_id, model_id } => {
                ensure!(
                    mod_id == self.mod_id,
                    "Model `{}` belongs to CTMP mod `{mod_id}`, not `{}`",
                    body.model,
                    self.mod_id
                );
                model_id
            }
            ChatModelSelector::Ollama(name) => {
                eyre::bail!(
                    "Ollama model `{name}` cannot be dispatched to CTMP mod `{}`",
                    self.mod_id
                );
            }
        };
        let wire_request = to_wire_chat_request(model, body)?;
        Ok(CtmpCallRequest {
            command_path: self.routes.chat_command_path.clone(),
            arguments_json: facet_json::to_string(&wire_request)?,
            pipeline_input_json: None,
            streaming: true,
        })
    }

    pub(crate) fn decode_list_response(
        &self,
        values: Vec<Result<Value, String>>,
    ) -> Result<Vec<ChatModelEntry>> {
        let first = values
            .into_iter()
            .next()
            .ok_or_else(|| {
                eyre!(
                    "CTMP model backend `{}` returned no model list",
                    self.mod_id
                )
            })?
            .map_err(|error| eyre!("{error}"))?;
        let response: ModelBackendListResponse =
            facet_json::from_str(&facet_json::to_string(&first)?)
                .wrap_err_with(|| format!("Decoding model list from `{}`", self.mod_id))?;
        response
            .models
            .into_iter()
            .map(|info| ChatModelEntry::from_ctmp(&self.mod_id, info))
            .collect()
    }
}

impl ChatModelBackend for CtmpChatModelBackend {
    fn provider_id(&self) -> &str {
        &self.mod_id
    }

    fn list_models<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
        _refresh: bool,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ChatModelEntry>>> + Send + 'a>> {
        Box::pin(async move {
            let request = self.build_list_request();
            let session = POOL
                .acquire_model_backend(
                    &self.key,
                    self.epoch,
                    self.stamp,
                    self.build.clone(),
                    executor,
                )
                .await?;
            let rows = session
                .call_model_backend(executor, &self.descriptor, request, |_| Ok(()))
                .await?;
            self.decode_list_response(rows)
        })
    }

    fn stream_chat<'a>(
        &'a self,
        body: OllamaChatBody,
        executor: &'a CloudTerrastodonExecutor,
        on_delta: &'a mut (dyn FnMut(&str) -> Result<()> + Send),
    ) -> Pin<Box<dyn Future<Output = Result<ChatModelTurnResponse>> + Send + 'a>> {
        Box::pin(async move {
            let request = self.build_chat_request(&body)?;
            let session = POOL
                .acquire_model_backend(
                    &self.key,
                    self.epoch,
                    self.stamp,
                    self.build.clone(),
                    executor,
                )
                .await?;
            let mut streamed_content = String::new();
            let mut streamed_thinking = String::new();
            let mut final_frame = None;
            let rows = session
                .call_model_backend(executor, &self.descriptor, request, |value| {
                    let frame: ModelBackendChatFrame = facet_json::from_str(
                        &facet_json::to_string(&value)?,
                    )
                    .wrap_err_with(|| format!("Decoding chat frame from `{}`", self.mod_id))?;
                    apply_chat_frame(
                        frame,
                        &mut streamed_content,
                        &mut streamed_thinking,
                        &mut final_frame,
                        on_delta,
                    )
                })
                .await?;
            for row in rows {
                if let Err(error) = row {
                    eyre::bail!("{error}");
                }
            }
            finalize_chat_turn(
                &self.mod_id,
                final_frame,
                streamed_content,
                streamed_thinking,
            )
        })
    }
}

fn apply_chat_frame(
    frame: ModelBackendChatFrame,
    streamed_content: &mut String,
    streamed_thinking: &mut String,
    final_frame: &mut Option<ModelBackendChatFrame>,
    on_delta: &mut (dyn FnMut(&str) -> Result<()> + Send),
) -> Result<()> {
    match frame {
        ModelBackendChatFrame::Delta { content, thinking } => {
            if let Some(chunk) = thinking {
                streamed_thinking.push_str(&chunk);
            }
            if !content.is_empty() {
                streamed_content.push_str(&content);
                on_delta(&content)?;
            }
        }
        done @ ModelBackendChatFrame::Done { .. } => {
            *final_frame = Some(done);
        }
    }
    Ok(())
}

fn finalize_chat_turn(
    mod_id: &str,
    final_frame: Option<ModelBackendChatFrame>,
    streamed_content: String,
    streamed_thinking: String,
) -> Result<ChatModelTurnResponse> {
    let Some(ModelBackendChatFrame::Done {
        mut message,
        done_reason,
        usage,
    }) = final_frame
    else {
        eyre::bail!("CTMP model backend `{mod_id}` ended without a final Done frame");
    };
    if message.content.is_empty() && !streamed_content.is_empty() {
        message.content = streamed_content;
    }
    if message.thinking.is_none() && !streamed_thinking.is_empty() {
        message.thinking = Some(streamed_thinking);
    }
    let converted = from_wire_message(*message)?;
    ensure!(
        converted.role == OllamaMessageRole::Assistant,
        "CTMP model backend `{mod_id}` returned non-assistant final message"
    );
    let measurement = usage
        .as_ref()
        .map(ChatMeasurement::from_backend_usage)
        .unwrap_or_default();
    Ok(ChatModelTurnResponse {
        message: converted,
        done_reason,
        measurement,
    })
}

fn to_wire_chat_request(model: String, body: &OllamaChatBody) -> Result<ModelBackendChatRequest> {
    let messages = body
        .messages
        .iter()
        .map(to_wire_message)
        .collect::<Result<Vec<_>>>()?;
    let tools = body
        .tools
        .iter()
        .map(to_wire_tool_definition)
        .collect::<Result<Vec<_>>>()?;
    Ok(ModelBackendChatRequest {
        model,
        messages,
        tools,
        context_tokens: body.options.as_ref().and_then(|options| options.num_ctx),
    })
}

fn to_wire_role(role: OllamaMessageRole) -> ModelBackendRole {
    match role {
        OllamaMessageRole::System => ModelBackendRole::System,
        OllamaMessageRole::User => ModelBackendRole::User,
        OllamaMessageRole::Assistant => ModelBackendRole::Assistant,
        OllamaMessageRole::Tool => ModelBackendRole::Tool,
    }
}

fn from_wire_role(role: ModelBackendRole) -> OllamaMessageRole {
    match role {
        ModelBackendRole::System => OllamaMessageRole::System,
        ModelBackendRole::User => OllamaMessageRole::User,
        ModelBackendRole::Assistant => OllamaMessageRole::Assistant,
        ModelBackendRole::Tool => OllamaMessageRole::Tool,
    }
}

fn to_wire_tool_definition(tool: &OllamaToolDefinition) -> Result<ModelBackendToolDefinition> {
    Ok(ModelBackendToolDefinition {
        name: tool.function.name.to_string(),
        description: tool.function.description.clone(),
        parameters_json: facet_json::to_string(&tool.function.parameters)?,
    })
}

fn to_wire_message(message: &OllamaMessage) -> Result<ModelBackendMessage> {
    let tool_calls = message
        .tool_calls
        .iter()
        .map(|call| {
            eyre::Ok(ModelBackendToolCall {
                id: call.id.clone(),
                name: call.function.name.clone(),
                arguments_json: facet_json::to_string(&call.function.arguments)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(ModelBackendMessage {
        role: to_wire_role(message.role),
        content: message.content.clone(),
        thinking: message.thinking.clone(),
        tool_calls,
        tool_call_id: message.tool_call_id.clone(),
        tool_name: message.tool_name.clone(),
        images_base64: message.images.iter().map(String::from).collect(),
    })
}

fn from_wire_message(message: ModelBackendMessage) -> Result<OllamaMessage> {
    let tool_calls = message
        .tool_calls
        .into_iter()
        .enumerate()
        .map(|(index, call)| {
            let args_value: Value = facet_json::from_str(&call.arguments_json)
                .wrap_err_with(|| format!("Decoding arguments for tool call `{}`", call.name))?;
            ensure!(
                args_value.is_object(),
                "Tool call `{}` arguments must be a JSON object",
                call.name
            );
            let canonical_args = facet_json::to_string(&args_value)?;
            let encoded_name = facet_json::to_string(&call.name)?;
            let function_json = format!(
                r#"{{"index":{index},"name":{encoded_name},"arguments":{canonical_args}}}"#
            );
            let function: OllamaToolCallFunction = facet_json::from_str(&function_json)
                .wrap_err_with(|| format!("Converting tool call `{}`", call.name))?;
            eyre::Ok(OllamaToolCall {
                id: call.id,
                kind: Some(OllamaToolKind::Function),
                function,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let images = message
        .images_base64
        .into_iter()
        .map(OllamaImage::try_from)
        .collect::<Result<Vec<_>>>()?;
    Ok(OllamaMessage {
        role: from_wire_role(message.role),
        content: message.content,
        thinking: message.thinking,
        images,
        tool_calls,
        tool_name: message.tool_name,
        tool_call_id: message.tool_call_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_ctmp::Command as CtmpCommand;
    use cloud_terrastodon_ctmp::Contract;
    use cloud_terrastodon_ctmp::CtmpControlMessage as Control;
    use cloud_terrastodon_ctmp::CtmpStreamEvent as Event;
    use cloud_terrastodon_ctmp::MODEL_BACKEND_CHAT_FRAME_TYPE_ID;
    use cloud_terrastodon_ctmp::MODEL_BACKEND_LIST_TYPE_ID;
    use cloud_terrastodon_ctmp::ModelBackendInfo;
    use cloud_terrastodon_ctmp::ModelBackendUsage;
    use cloud_terrastodon_ctmp::Output;
    use cloud_terrastodon_ctmp::TypeGraph;
    use cloud_terrastodon_ctmp::validate_ctmp_payload;
    use cloud_terrastodon_ctmp_vox::CtmpClient;
    use cloud_terrastodon_ctmp_vox::CtmpService;
    use cloud_terrastodon_ctmp_vox::CtmpServiceDispatcher;
    use cloud_terrastodon_ctmp_vox::Rx;
    use cloud_terrastodon_ctmp_vox::Tx;
    use cloud_terrastodon_ctmp_vox::acceptor_on;
    use cloud_terrastodon_ctmp_vox::channel;
    use cloud_terrastodon_ctmp_vox::initiator_on;
    use cloud_terrastodon_ctmp_vox::memory_link_pair;
    use cloud_terrastodon_ollama_types::OllamaChatOptions;
    use cloud_terrastodon_ollama_types::OllamaToolFunctionDefinition;
    use cloud_terrastodon_registry::Effect;
    use facet::Facet;
    use std::time::Duration;

    #[derive(Facet)]
    struct EmptyArgs {}

    #[derive(Clone)]
    struct MockModelService(ModDescriptor);

    impl CtmpService for MockModelService {
        async fn describe(&self) -> String {
            facet_json::to_string(&self.0).unwrap()
        }

        async fn invoke(
            &self,
            request: CtmpCallRequest,
            events: Tx<Event>,
            control: Rx<Control>,
        ) -> bool {
            cloud_terrastodon_ctmp_vox::dispatch(
                &self.0,
                request,
                events,
                control,
                async |req, tx, _commands| {
                    match req.command_path.last().map(String::as_str) {
                        Some("models") => {
                            let payload = ModelBackendListResponse {
                                models: vec![ModelBackendInfo {
                                    id: "savant-1.4".into(),
                                    display_name: Some("SubQ Savant 1.4".into()),
                                    provider_label: "ZeroGrep".into(),
                                    context_window_tokens: Some(4_000_000),
                                    loaded_context_tokens: Some(4_000_000),
                                    supports_tools: true,
                                    supports_thinking: true,
                                    supports_vision: false,
                                    family: Some("subq".into()),
                                    parameter_size: None,
                                }],
                            };
                            tx.send(Event::Item(Ok(facet_json::to_string(&payload)?)))
                                .await?;
                        }
                        Some("chat") => {
                            let chat_req: ModelBackendChatRequest =
                                facet_json::from_str(&req.arguments_json)?;
                            assert_eq!(chat_req.model, "savant-1.4");
                            assert_eq!(chat_req.context_tokens, Some(128_000));
                            assert_eq!(chat_req.tools.len(), 1);
                            tx.send(Event::Item(Ok(facet_json::to_string(
                                &ModelBackendChatFrame::Delta {
                                    content: "Inspecting ".into(),
                                    thinking: Some("check shell".into()),
                                },
                            )?)))
                            .await?;
                            tx.send(Event::Item(Ok(facet_json::to_string(
                                &ModelBackendChatFrame::Delta {
                                    content: "repo...".into(),
                                    thinking: None,
                                },
                            )?)))
                            .await?;
                            tx.send(Event::Item(Ok(facet_json::to_string(
                                &ModelBackendChatFrame::Done {
                                    message: Box::new(ModelBackendMessage {
                                        role: ModelBackendRole::Assistant,
                                        content: String::new(),
                                        thinking: None,
                                        tool_calls: vec![ModelBackendToolCall {
                                            id: Some("call_42".into()),
                                            name: "cloud_terrastodon_shell".into(),
                                            arguments_json: r#"{"command":"help list --short"}"#
                                                .into(),
                                        }],
                                        tool_call_id: None,
                                        tool_name: None,
                                        images_base64: vec![],
                                    }),
                                    done_reason: Some("tool_calls".into()),
                                    usage: Some(ModelBackendUsage {
                                        prompt_tokens: Some(320),
                                        generated_tokens: Some(24),
                                        eval_nanos: Some(400_000_000),
                                        model_maximum_context: Some(4_000_000),
                                        loaded_context: Some(4_000_000),
                                    }),
                                },
                            )?)))
                            .await?;
                        }
                        other => {
                            eyre::bail!("unexpected route {other:?}");
                        }
                    }
                    Ok(None)
                },
            )
            .await
        }
    }

    fn mock_descriptor() -> Result<ModDescriptor> {
        let mut types = TypeGraph::new("teamy-zerogrep");
        types.bind_model_backend()?;
        let empty = types.export(EmptyArgs::SHAPE)?;
        let list_out = types.export(ModelBackendListResponse::SHAPE)?;
        let chat_in = types.export(ModelBackendChatRequest::SHAPE)?;
        let chat_out = types.export(ModelBackendChatFrame::SHAPE)?;
        let mut list_cmd = CtmpCommand::new("models", &[]);
        list_cmd.contract = Some(Contract {
            input: empty,
            output: Output::Value(list_out),
            effects: vec![Effect::Read],
        });
        let mut chat_cmd = CtmpCommand::new("chat", &[]);
        chat_cmd.contract = Some(Contract {
            input: chat_in,
            output: Output::Stream(chat_out),
            effects: vec![Effect::Read],
        });
        let mut root = CtmpCommand::new("teamy-zerogrep", &[]);
        root.children = vec![list_cmd, chat_cmd];
        Ok(ModDescriptor {
            id: "teamy-zerogrep".into(),
            commands: vec![root],
            things: types.finish(),
        })
    }

    #[tokio::test]
    async fn ctmp_model_backend_streams_deltas_tool_calls_and_measurement_over_vox() -> Result<()> {
        let descriptor = mock_descriptor()?;
        let routes = descriptor
            .model_backend_routes()
            .expect("routes discovered");
        let service = MockModelService(descriptor.clone());
        let (client_link, server_link) = memory_link_pair(32);
        let serve = async move {
            let connection = acceptor_on(server_link)
                .on_lane(CtmpServiceDispatcher::new(service))
                .establish_connection()
                .await
                .unwrap();
            connection.closed().await;
        };
        let exercise = async move {
            let client = initiator_on(client_link)
                .establish::<CtmpClient>()
                .await
                .unwrap();
            let described: ModDescriptor = facet_json::from_str(&client.describe().await.unwrap())?;

            // 1. List models over Vox
            let list_req = CtmpCallRequest {
                command_path: routes.list_command_path.clone(),
                arguments_json: "{}".into(),
                pipeline_input_json: None,
                streaming: false,
            };
            list_req.validate(&described)?;
            let (events, mut rx) = channel();
            let (_tx, control) = channel();
            let (ok, listed) = tokio::join!(client.invoke(list_req, events, control), async {
                let mut rows: Vec<Result<Value, String>> = Vec::new();
                while let Some(frame) = rx.recv().await.unwrap() {
                    let mut event = None;
                    frame.map(|v| event = Some(v));
                    match event.unwrap() {
                        Event::Item(Ok(json)) => {
                            rows.push(Ok(validate_ctmp_payload(
                                &described,
                                MODEL_BACKEND_LIST_TYPE_ID,
                                &json,
                            )?));
                        }
                        Event::Completed { .. } => break,
                        other => {
                            eyre::bail!("unexpected list event {other:?}");
                        }
                    }
                }
                eyre::Ok(rows)
            });
            assert!(ok.unwrap());
            let listed = listed?;
            let first = listed.into_iter().next().unwrap().unwrap();
            let list_response: ModelBackendListResponse =
                facet_json::from_str(&facet_json::to_string(&first)?)?;
            let entries = list_response
                .models
                .into_iter()
                .map(|info| ChatModelEntry::from_ctmp(&described.id, info))
                .collect::<Result<Vec<_>>>()?;
            assert_eq!(entries.len(), 1);
            assert_eq!(
                entries[0].selector.as_str(),
                "ctmp:teamy-zerogrep/savant-1.4"
            );
            assert_eq!(entries[0].source.label(), "ZeroGrep");
            assert_eq!(entries[0].model_maximum_context, Some(4_000_000));

            // 2. Stream chat turn with deltas, tool call, and measurement over Vox
            let body = OllamaChatBody {
                model: entries[0].selector.clone(),
                messages: vec![OllamaMessage::new(OllamaMessageRole::User, "hi")],
                stream: true,
                tools: vec![OllamaToolDefinition {
                    kind: OllamaToolKind::Function,
                    function: OllamaToolFunctionDefinition {
                        name: "cloud_terrastodon_shell".parse()?,
                        description: "Run one CT shell pipeline".into(),
                        parameters: facet_json::from_str(r#"{"type":"object"}"#)?,
                    },
                }],
                options: Some(OllamaChatOptions {
                    num_ctx: Some(128_000),
                }),
            };
            let wire_req = to_wire_chat_request("savant-1.4".into(), &body)?;
            let chat_req = CtmpCallRequest {
                command_path: routes.chat_command_path.clone(),
                arguments_json: facet_json::to_string(&wire_req)?,
                pipeline_input_json: None,
                streaming: true,
            };
            chat_req.validate(&described)?;
            let (events, mut rx) = channel();
            let (_tx, control) = channel();
            let mut deltas = Vec::new();
            let mut streamed_content = String::new();
            let mut streamed_thinking = String::new();
            let mut final_frame = None;
            let (ok, streamed) = tokio::join!(client.invoke(chat_req, events, control), async {
                while let Some(frame) = rx.recv().await.unwrap() {
                    let mut event = None;
                    frame.map(|v| event = Some(v));
                    match event.unwrap() {
                        Event::Item(Ok(json)) => {
                            let validated = validate_ctmp_payload(
                                &described,
                                MODEL_BACKEND_CHAT_FRAME_TYPE_ID,
                                &json,
                            )?;
                            let decoded: ModelBackendChatFrame =
                                facet_json::from_str(&facet_json::to_string(&validated)?)?;
                            let mut push = |text: &str| {
                                deltas.push(text.to_owned());
                                Ok(())
                            };
                            apply_chat_frame(
                                decoded,
                                &mut streamed_content,
                                &mut streamed_thinking,
                                &mut final_frame,
                                &mut push,
                            )?;
                        }
                        Event::Completed { .. } => break,
                        other => {
                            eyre::bail!("unexpected chat event {other:?}");
                        }
                    }
                }
                finalize_chat_turn(
                    &described.id,
                    final_frame,
                    streamed_content,
                    streamed_thinking,
                )
            });
            assert!(ok.unwrap());
            let turn = streamed?;
            assert_eq!(deltas, vec!["Inspecting ", "repo..."]);
            assert_eq!(turn.message.content, "Inspecting repo...");
            assert_eq!(turn.message.thinking.as_deref(), Some("check shell"));
            assert_eq!(turn.message.tool_calls.len(), 1);
            assert_eq!(turn.message.tool_calls[0].id.as_deref(), Some("call_42"));
            assert_eq!(
                turn.message.tool_calls[0].function.name,
                "cloud_terrastodon_shell"
            );
            assert_eq!(turn.measurement.prompt_tokens, Some(320));
            assert_eq!(turn.measurement.generated_tokens, Some(24));
            assert_eq!(turn.measurement.model_maximum, Some(4_000_000));
            assert_eq!(turn.measurement.loaded_context, Some(4_000_000));
            eyre::Ok(())
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            tokio::select! {
                result = exercise => result,
                () = serve => Err(eyre!("unexpected server disconnect")),
            }
        })
        .await?
    }
}
