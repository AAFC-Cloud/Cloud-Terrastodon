use cloud_terrastodon_ctmp::Manifest;
use cloud_terrastodon_ctmp::ModDescriptor;
use cloud_terrastodon_ctmp::PROTOCOL;
use cloud_terrastodon_ctmp::Thing;
use cloud_terrastodon_ctmp::TypeGraph;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;

mod original {
    use facet::Facet;
    #[derive(Facet, PartialEq)]
    #[facet(transparent)]
    pub struct ClipId(pub String);
}

mod moved {
    use facet::Facet;
    #[derive(Facet, PartialEq)]
    #[facet(transparent)]
    pub struct ClipId(pub String);
}

#[derive(Facet, PartialEq)]
struct Clip {
    #[facet(rename = "id")]
    identifier: original::ClipId,
    #[facet(sensitive)]
    key: String,
    #[facet(skip)]
    transient: bool,
}

fn fixture() -> Result<Manifest> {
    let mut producer = TypeGraph::new("audio");
    let mut consumer = TypeGraph::new("player");
    consumer.bind::<moved::ClipId>("audio", "ClipId")?;
    producer.export(Vec::<Option<Clip>>::SHAPE)?;
    consumer.export(moved::ClipId::SHAPE)?;
    Ok(Manifest {
        protocol: PROTOCOL,
        provider: "studio".into(),
        version: "1".into(),
        mods: vec![
            ModDescriptor {
                id: "audio".into(),
                commands: vec![],
                things: producer.finish(),
            },
            ModDescriptor {
                id: "player".into(),
                commands: vec![],
                things: consumer.finish(),
            },
        ],
        dependencies: BTreeMap::new(),
    })
}

#[test]
fn nested_fields_and_shared_ids_are_stable_across_source_moves() -> Result<()> {
    let mut manifest = fixture()?;
    let types = &manifest.mods[0].things;
    assert_eq!(
        types["audio::Clip"],
        Thing::Record(BTreeMap::from([
            ("id".into(), "audio::ClipId".into()),
            ("key".into(), "core::String".into())
        ]))
    );
    assert!(types.contains_key("audio::ClipId"));
    let bytes = manifest.encode()?;
    assert_eq!(Manifest::decode(bytes.as_bytes())?, manifest);
    manifest.mods.reverse();
    manifest.validate()?;
    manifest.mods[0]
        .things
        .insert("audio::ClipId".into(), Thing::Scalar("bool".into()));
    assert!(manifest.validate().is_err());
    Ok(())
}

#[test]
fn ambiguous_subcommand_names_identify_the_namespace_and_both_claimants() -> Result<()> {
    use cloud_terrastodon_ctmp::Command;
    let mut manifest = fixture()?;
    let mut parent = Command::new("clips", &[]);
    parent.children = vec![
        Command::new("list", &["ls"]),
        Command::new("listen", &["ls"]),
    ];
    manifest.mods[0].commands.push(parent);
    let error = format!("{:#}", manifest.validate().unwrap_err());
    for text in ["studio::audio", "clips", "\"ls\"", "\"list\"", "\"listen\""] {
        assert!(error.contains(text), "missing {text} in {error}");
    }
    Ok(())
}

#[test]
fn ambiguous_types_and_dangling_edges_are_rejected() -> Result<()> {
    let mut types = TypeGraph::new("audio");
    types.export(original::ClipId::SHAPE)?;
    assert!(types.export(moved::ClipId::SHAPE).is_err());
    let mut manifest = fixture()?;
    manifest.mods[0].things.remove("audio::ClipId");
    assert!(manifest.validate().is_err());
    Ok(())
}

#[cfg(windows)]
#[test]
fn reads_a_copy_of_the_test_executable_as_bytes() -> Result<()> {
    let directory = tempfile::tempdir()?;
    let staged = directory.path().join("unsigned.exe");
    std::fs::copy(std::env::current_exe()?, &staged)?;
    let manifest = fixture()?;
    assert!(Manifest::inspect(&std::fs::read(&staged)?).is_err());
    manifest.embed(&staged)?;
    let image = std::fs::read(staged)?;
    assert_eq!(Manifest::inspect(&image)?, manifest);
    assert!(Manifest::inspect(&image[..256]).is_err());
    let mut corrupt = image;
    let encoded = manifest.encode()?;
    let offset = corrupt
        .windows(encoded.len())
        .position(|w| w == encoded.as_bytes())
        .unwrap();
    corrupt[offset] = b'!';
    assert!(Manifest::inspect(&corrupt).is_err());
    Ok(())
}

#[derive(Facet, PartialEq)]
#[facet(proxy = String)]
struct Title(String);

impl TryFrom<String> for Title {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty() {
            return Err("empty title");
        }
        Ok(Self(value))
    }
}
impl From<&Title> for String {
    fn from(value: &Title) -> Self {
        value.0.clone()
    }
}

#[derive(Facet, PartialEq)]
struct Track(Title, u32);

#[derive(Facet, PartialEq)]
#[facet(tag = "kind")]
#[repr(u8)]
enum Source {
    Web { url: url::Url },
}

#[derive(Facet, PartialEq)]
#[facet(untagged)]
#[repr(u8)]
enum Position {
    Frame(u32),
    Label(String),
}

#[derive(Facet, PartialEq)]
struct Recording {
    #[facet(flatten)]
    clip: Clip,
    track: Track,
    time: jiff::Timestamp,
    idempotency: uuid::Uuid,
    path: std::path::PathBuf,
    elapsed: std::time::Duration,
    source: Source,
    position: Position,
}

#[test]
fn validates_provider_json_against_exported_graph() -> Result<()> {
    use cloud_terrastodon_ctmp::validate_ctmp_payload;
    let mut graph = TypeGraph::new("audio");
    let id = graph.export(Recording::SHAPE)?;
    let descriptor = ModDescriptor {
        id: "audio".into(),
        commands: vec![],
        things: graph.finish(),
    };
    let value = Recording {
        clip: Clip {
            identifier: original::ClipId("demo".into()),
            key: "private".into(),
            transient: true,
        },
        track: Track(Title::try_from(String::from("intro")).unwrap(), 7),
        time: jiff::Timestamp::UNIX_EPOCH,
        idempotency: uuid::Uuid::nil(),
        path: "sample.wav".into(),
        elapsed: std::time::Duration::from_millis(300),
        source: Source::Web {
            url: "https://example.org/".parse()?,
        },
        position: Position::Frame(23),
    };
    let json = facet_json::to_string(&value)?;
    validate_ctmp_payload(&descriptor, &id, &json)?;
    for invalid in [
        json.replace("\"demo\"", "false"),
        json.replace("https://example.org/", "relative"),
        json.replace("00000000-", "bad-"),
        json.replace("\"intro\"", "false"),
        json.replace("1970-", "bad-"),
    ] {
        assert!(
            validate_ctmp_payload(&descriptor, &id, &invalid).is_err(),
            "{invalid}"
        );
    }
    Ok(())
}

#[test]
fn sensitive_positionals_cannot_be_bound_to_pipeline_text() -> Result<()> {
    use cloud_terrastodon_ctmp::CTMP_VOX_TRANSPORT;
    #[derive(Facet)]
    struct Credentials {
        #[facet(figue::positional, sensitive)]
        password: String,
    }
    let mut descriptor = ModDescriptor::from_cli::<Credentials>("login", &[])?;
    let command = &mut descriptor.commands[0];
    command.transport = Some(CTMP_VOX_TRANSPORT.into());
    command.pipeline_text = Some("password".into());
    let mut manifest = fixture()?;
    manifest.mods.push(descriptor);
    assert!(manifest.validate().is_err());
    manifest.mods.last_mut().unwrap().commands[0].pipeline_text = None;
    manifest.validate()
}

#[test]
fn page_labels_count_unicode_scalars_and_accept_family_icons() -> Result<()> {
    use cloud_terrastodon_ctmp::Command;
    use cloud_terrastodon_ctmp::Contract;
    use cloud_terrastodon_ctmp::Navigation;
    use cloud_terrastodon_ctmp::Output;
    use cloud_terrastodon_registry::Effect;
    let mut manifest = fixture()?;
    let mut page = Command::new("browse", &[]);
    page.contract = Some(Contract {
        input: "audio::Clip".into(),
        output: Output::Value("audio::Clip".into()),
        effects: vec![Effect::Read],
    });
    page.navigation = Some(Navigation {
        id: "library".into(),
        label: "音".repeat(120),
        icon: "👨‍👩‍👧‍👦".into(),
        arguments: vec![],
    });
    manifest.mods[0].commands.push(page);
    manifest.validate()?;
    manifest.mods[0].commands[0]
        .navigation
        .as_mut()
        .unwrap()
        .label
        .push('楽');
    assert!(manifest.validate().is_err());
    Ok(())
}

#[test]
fn call_request_validation_permits_omitted_defaulted_cli_arguments() -> Result<()> {
    use cloud_terrastodon_ctmp::Command;
    use cloud_terrastodon_ctmp::Contract;
    use cloud_terrastodon_ctmp::CtmpCallRequest;
    use cloud_terrastodon_ctmp::Output;
    use cloud_terrastodon_ctmp::TypeGraph;
    use cloud_terrastodon_registry::Effect;

    #[derive(Facet)]
    struct QueryArgs {
        #[facet(figue::positional)]
        query: String,
        #[facet(figue::named, default)]
        include_uncertain: bool,
    }

    let config = figue::builder::<QueryArgs>()?.build();
    let mut types = TypeGraph::new("query");
    let mut command = Command::new("query", &[]);
    command.reflect::<QueryArgs>(&config.schema, &mut types)?;
    let input = types.export(QueryArgs::SHAPE)?;
    command.contract = Some(Contract {
        input,
        output: Output::Unit,
        effects: vec![Effect::Read],
    });
    let descriptor = ModDescriptor {
        id: "query".into(),
        commands: vec![command],
        things: types.finish(),
    };
    let omitted_default = CtmpCallRequest {
        command_path: vec!["query".into()],
        arguments_json: r#"{"query":"hello"}"#.into(),
        pipeline_input_json: None,
        streaming: false,
    };
    omitted_default.validate(&descriptor)?;

    let missing_required = CtmpCallRequest {
        command_path: vec!["query".into()],
        arguments_json: r#"{}"#.into(),
        pipeline_input_json: None,
        streaming: false,
    };
    assert!(missing_required.validate(&descriptor).is_err());
    Ok(())
}

#[test]
fn model_backend_contract_binds_validates_and_discovers_routes() -> Result<()> {
    use cloud_terrastodon_ctmp::Command;
    use cloud_terrastodon_ctmp::Contract;
    use cloud_terrastodon_ctmp::MODEL_BACKEND_CHAT_FRAME_TYPE_ID;
    use cloud_terrastodon_ctmp::MODEL_BACKEND_CHAT_REQUEST_TYPE_ID;
    use cloud_terrastodon_ctmp::MODEL_BACKEND_LIST_TYPE_ID;
    use cloud_terrastodon_ctmp::ModelBackendChatFrame;
    use cloud_terrastodon_ctmp::ModelBackendChatRequest;
    use cloud_terrastodon_ctmp::ModelBackendInfo;
    use cloud_terrastodon_ctmp::ModelBackendListResponse;
    use cloud_terrastodon_ctmp::ModelBackendMessage;
    use cloud_terrastodon_ctmp::ModelBackendRole;
    use cloud_terrastodon_ctmp::ModelBackendToolCall;
    use cloud_terrastodon_ctmp::ModelBackendToolDefinition;
    use cloud_terrastodon_ctmp::ModelBackendUsage;
    use cloud_terrastodon_ctmp::Output;
    use cloud_terrastodon_ctmp::validate_ctmp_payload;
    use cloud_terrastodon_registry::Effect;

    #[derive(Facet)]
    struct EmptyArgs {}

    let mut types = TypeGraph::new("zerogrep");
    types.bind_model_backend()?;
    let empty_input = types.export(EmptyArgs::SHAPE)?;
    let list_output = types.export(ModelBackendListResponse::SHAPE)?;
    let chat_input = types.export(ModelBackendChatRequest::SHAPE)?;
    let chat_output = types.export(ModelBackendChatFrame::SHAPE)?;
    assert_eq!(list_output, MODEL_BACKEND_LIST_TYPE_ID);
    assert_eq!(chat_input, MODEL_BACKEND_CHAT_REQUEST_TYPE_ID);
    assert_eq!(chat_output, MODEL_BACKEND_CHAT_FRAME_TYPE_ID);

    let mut list_cmd = Command::new("models", &[]);
    list_cmd.contract = Some(Contract {
        input: empty_input,
        output: Output::Value(list_output),
        effects: vec![Effect::Read],
    });
    let mut chat_cmd = Command::new("chat", &[]);
    chat_cmd.contract = Some(Contract {
        input: chat_input,
        output: Output::Stream(chat_output),
        effects: vec![Effect::Read],
    });
    let mut root = Command::new("teamy-zerogrep", &["zerogrep"]);
    root.children = vec![list_cmd, chat_cmd];
    let descriptor = ModDescriptor {
        id: "teamy-zerogrep".into(),
        commands: vec![root],
        things: types.finish(),
    };
    // Verify a second independent model-backend mod produces identical shared
    // ctmp::* Thing graphs so both can be active simultaneously without collision.
    let mut second_types = TypeGraph::new("teamy-llm");
    second_types.bind_model_backend()?;
    let second_empty = second_types.export(EmptyArgs::SHAPE)?;
    let second_list = second_types.export(ModelBackendListResponse::SHAPE)?;
    let second_chat_in = second_types.export(ModelBackendChatRequest::SHAPE)?;
    let second_chat_out = second_types.export(ModelBackendChatFrame::SHAPE)?;
    let mut second_list_cmd = Command::new("models", &[]);
    second_list_cmd.contract = Some(Contract {
        input: second_empty,
        output: Output::Value(second_list),
        effects: vec![Effect::Read],
    });
    let mut second_chat_cmd = Command::new("chat", &[]);
    second_chat_cmd.contract = Some(Contract {
        input: second_chat_in,
        output: Output::Stream(second_chat_out),
        effects: vec![Effect::Read],
    });
    let mut second_root = Command::new("teamy-llm", &[]);
    second_root.children = vec![second_list_cmd, second_chat_cmd];
    let second_descriptor = ModDescriptor {
        id: "teamy-llm".into(),
        commands: vec![second_root],
        things: second_types.finish(),
    };
    let manifest = Manifest {
        protocol: PROTOCOL,
        provider: "multi-model".into(),
        version: "0.1.0".into(),
        mods: vec![descriptor.clone(), second_descriptor],
        dependencies: BTreeMap::new(),
    };
    manifest.validate()?;

    let routes = descriptor
        .model_backend_routes()
        .expect("model backend routes should be discovered");
    assert_eq!(routes.list_command_path, ["teamy-zerogrep", "models"]);
    assert_eq!(routes.chat_command_path, ["teamy-zerogrep", "chat"]);

    let list_payload = ModelBackendListResponse {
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
    validate_ctmp_payload(
        &descriptor,
        MODEL_BACKEND_LIST_TYPE_ID,
        &facet_json::to_string(&list_payload)?,
    )?;

    let chat_req = ModelBackendChatRequest {
        model: "savant-1.4".into(),
        messages: vec![ModelBackendMessage {
            role: ModelBackendRole::User,
            content: "Locate the CLI parser".into(),
            thinking: None,
            tool_calls: vec![],
            tool_call_id: None,
            tool_name: None,
            images_base64: vec![],
        }],
        tools: vec![ModelBackendToolDefinition {
            name: "cloud_terrastodon_shell".into(),
            description: "Run one CT shell pipeline".into(),
            parameters_json: r#"{"type":"object"}"#.into(),
        }],
        context_tokens: Some(4_000_000),
    };
    validate_ctmp_payload(
        &descriptor,
        MODEL_BACKEND_CHAT_REQUEST_TYPE_ID,
        &facet_json::to_string(&chat_req)?,
    )?;

    for frame in [
        ModelBackendChatFrame::Delta {
            content: "Checking...".into(),
            thinking: None,
        },
        ModelBackendChatFrame::Done {
            message: Box::new(ModelBackendMessage {
                role: ModelBackendRole::Assistant,
                content: String::new(),
                thinking: None,
                tool_calls: vec![ModelBackendToolCall {
                    id: Some("call_1".into()),
                    name: "cloud_terrastodon_shell".into(),
                    arguments_json: r#"{"command":"help list --short"}"#.into(),
                }],
                tool_call_id: None,
                tool_name: None,
                images_base64: vec![],
            }),
            done_reason: Some("tool_calls".into()),
            usage: Some(ModelBackendUsage {
                prompt_tokens: Some(120),
                generated_tokens: Some(18),
                eval_nanos: Some(250_000_000),
                model_maximum_context: Some(4_000_000),
                loaded_context: Some(4_000_000),
            }),
        },
    ] {
        validate_ctmp_payload(
            &descriptor,
            MODEL_BACKEND_CHAT_FRAME_TYPE_ID,
            &facet_json::to_string(&frame)?,
        )?;
    }
    Ok(())
}
