//! Check the shipped cells against the actual application command tree.
//! Speech mods are external executables. Supply only their offline argument
//! and result contracts here. The staged mod test also checks their real schemas.
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliFamily;
use cloud_terrastodon_app::CliFamilyFuture;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliPipelineInput;
use cloud_terrastodon_entrypoint as _;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_shell::ShellNotebookCell;
use cloud_terrastodon_shell::preflight_notebook;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::path::Path;

#[derive(Facet)]
struct TranscriberArgs {
    #[facet(figue::subcommand)]
    command: Transcriber,
}
#[derive(Facet)]
#[allow(dead_code)] // Only the reflected schema is exercised.
#[repr(u8)]
enum Transcriber {
    Listen(ListenArgs),
    Microphone(MicrophoneArgs),
}
#[derive(Facet)]
struct MicrophoneArgs {
    #[facet(figue::subcommand)]
    command: Microphone,
}
#[derive(Facet)]
#[allow(dead_code)] // Only the reflected schema is exercised.
#[repr(u8)]
enum Microphone {
    Transcribe(TranscribeArgs),
}
#[derive(Facet)]
struct TranscribeArgs {
    #[facet(figue::subcommand)]
    command: Transcribe,
}
#[derive(Facet)]
#[allow(dead_code)] // Only the reflected schema is exercised.
#[repr(u8)]
enum Transcribe {
    Words(WordsArgs),
}
#[derive(Clone, Facet)]
struct WordsArgs {
    #[facet(figue::named)]
    duration_ms: u64,
}
#[derive(Clone, Facet)]
struct ListenArgs {}
#[derive(Facet)]
struct TtsArgs {
    #[facet(figue::subcommand)]
    command: Tts,
}
#[derive(Facet)]
#[allow(dead_code)] // Only the reflected schema is exercised.
#[repr(u8)]
enum Tts {
    Say(SayArgs),
}
#[derive(Clone, Facet)]
struct SayArgs {
    #[facet(figue::positional)]
    text: Option<String>,
    #[facet(figue::named, default)]
    stream: bool,
}

#[derive(Clone, Facet)]
#[allow(dead_code)] // Only the reflected schema is exercised.
struct SpokenToken {
    sequence: u64,
    text: String,
}

macro_rules! family {
    ($ty:ty,$name:literal) => {
        impl CliFamily for $ty {
            fn invoke_family<'a>(&'a self, _: &'a CloudTerrastodonExecutor) -> CliFamilyFuture<'a> {
                panic!("preflight must never invoke a command")
            }
        }
        cloud_terrastodon_registry::register_thing!($ty);
        cloud_terrastodon_app::register_cli_family!($ty, $name, &[]);
    };
}
family!(TranscriberArgs, "transcriber");
family!(TtsArgs, "tts");

// Native row commands must be read-only. These schema-only substitutes have
// no side effects. The staged-mod suite covers actual provider admission.
macro_rules! leaf {
    ($ty:ty,$output:ty,$input:expr) => {
        impl CliCommand for $ty {
            fn output_shape(&self) -> &'static Shape {
                <$output>::SHAPE
            }
            fn pipeline_input(&self) -> CliPipelineInput {
                $input
            }
            fn invoke<'a>(&'a self, _: &'a CloudTerrastodonExecutor) -> ExecutionFuture<'a, CliOutput> {
                panic!("preflight must never invoke a command")
            }
        }
        cloud_terrastodon_registry::register_thing!($ty);
        cloud_terrastodon_app::register_cli_leaf!($ty,agent_review={
            local_effects: &[cloud_terrastodon_registry::Effect::Read],
            requests: &[],
            output_shape: Some(<$output>::SHAPE),
            read_only_usage: None,
        });
    }
}
leaf!(
    ListenArgs,
    Vec<std::result::Result<String, String>>,
    CliPipelineInput::Forbidden
);
leaf!(
    WordsArgs,
    Vec<std::result::Result<String, String>>,
    CliPipelineInput::Forbidden
);
impl CliCommand for SayArgs {
    fn output_shape(&self) -> &'static Shape {
        if self.stream {
            SpokenToken::SHAPE
        } else {
            std::result::Result::<String, String>::SHAPE
        }
    }

    fn streams_rows(&self) -> bool {
        self.stream
    }

    fn pipeline_input(&self) -> CliPipelineInput {
        if self.stream {
            CliPipelineInput::Ignored
        } else if self.text.is_some() {
            CliPipelineInput::Forbidden
        } else {
            CliPipelineInput::required::<String>("text")
        }
    }

    fn invoke<'a>(&'a self, _: &'a CloudTerrastodonExecutor) -> ExecutionFuture<'a, CliOutput> {
        panic!("preflight must never invoke a command")
    }
}
cloud_terrastodon_registry::register_thing!(SpokenToken);
cloud_terrastodon_registry::register_thing!(SayArgs);
cloud_terrastodon_app::register_cli_leaf!(
    SayArgs,
    agent_review = {
        local_effects: &[cloud_terrastodon_registry::Effect::Read],
        requests: &[],
        output_shape: Some(std::result::Result::<String, String>::SHAPE),
        read_only_usage: None,
    },
);

#[test]
fn bundled_notebooks_pass_preflight() -> Result<()> {
    let mut checked = 0;
    let mut failures = Vec::new();
    for entry in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui_egui/assets"))?
    {
        let path = entry?.path();
        if path.to_string_lossy().ends_with(".notebook.json") {
            let source = std::fs::read_to_string(&path)?
                .replace("CHAT_ID", "chat-00000000-0000-4000-8000-000000000001");
            let cells: Vec<ShellNotebookCell> = facet_json::from_str(&source)?;
            if let Err(error) =
                preflight_notebook(&cells).wrap_err_with(|| path.display().to_string())
            {
                failures.push(format!("{error:#}"));
            }
            checked += 1;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(checked >= 6);
    Ok(())
}

#[test]
fn live_voice_notebook_picks_ollama_model_and_flattens_inner_ollama_run_stage() -> Result<()> {
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::ShellVariables;

    let raw = include_str!("../../ui_egui/assets/live-voice.notebook.json");
    assert!(!raw.contains("YOUR_INSTALLED_MODEL"));
    let cells: Vec<ShellNotebookCell> = facet_json::from_str(raw)?;
    preflight_notebook(&cells)?;

    let code_cells: Vec<&str> = cells
        .iter()
        .filter_map(|cell| match cell {
            ShellNotebookCell::Code(code) => Some(code.as_str()),
            ShellNotebookCell::Markdown(_) => None,
        })
        .collect();
    assert!(
        code_cells.contains(
            &"$model = ollama model list | pick \"Choose an Ollama model\" | select name"
        ),
        "expected model picker cell in live-voice.notebook.json: {code_cells:?}"
    );
    let replies_cell = code_cells
        .iter()
        .find(|code| code.contains("ollama run $model"))
        .expect("expected replies cell using $model");

    let mut variables = ShellVariables::default();
    variables.set(
        "heard",
        CliOutput::facet(vec![std::result::Result::<String, String>::Ok(
            "hello".to_owned(),
        )]),
    )?;
    let stages = replies_cell
        .parse::<CloudTerrastodonShellExpression>()?
        .review_notebook_with_variables(&variables)?
        .expect("expected executable stages for replies cell");
    let ollama_stage = stages
        .iter()
        .find(|stage| stage.command == "ollama run")
        .expect("expected flattened inner ollama run stage from map { $_ | ollama run $model }");
    assert_eq!(
        ollama_stage.operation_name,
        "cloud_terrastodon_ollama_cli::ollama_run_cli::OllamaRunArgs"
    );
    assert_eq!(
        ollama_stage.subspace_snapshot().transitive_effects(),
        vec![Effect::Read]
    );
    Ok(())
}

#[tokio::test]
async fn live_voice_replies_background_pipeline_preserves_mapped_shape_through_ollama_run()
-> Result<()> {
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::ShellPipelineShape;
    use cloud_terrastodon_shell::ShellVariables;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_origin(ExecutionOrigin::User);
            let mut variables = ShellVariables::default();
            variables.set("model", CliOutput::facet("llama3.2:latest".to_owned()))?;
            let expr: CloudTerrastodonShellExpression =
                "$replies = transcriber listen | ? | map --stable { $_ | ollama run $model } | background"
                    .parse()?;
            let shape_expr: CloudTerrastodonShellExpression =
                "transcriber listen | ? | map --stable { $_ | ollama run $model } | shape"
                    .parse()?;
            let prepared = expr
                .prepare_notebook_with_variables(&executor, Some(&variables), false)
                .await?;
            assert!(prepared.is_background());
            let background_shape = prepared
                .output_shape()
                .expect("background pipeline must preserve mapped output shape");
            assert!(background_shape.is_mapped_entries());
            let ShellPipelineShape::Projection { fields, list: true } = background_shape else {
                panic!("expected list projection on background pipeline");
            };
            assert_eq!(fields[0].0, "key");
            assert!(fields[0].1.is_type::<String>());
            assert_eq!(fields[1].0, "value");
            assert!(fields[1].1.is_type::<std::result::Result<String, String>>());

            let shape_output = shape_expr
                .prepare_notebook_with_variables(&executor, Some(&variables), false)
                .await?
                .invoke_with_variables_mut(&executor, &mut variables)
                .await?;
            let types = shape_output
                .peek_facet()
                .unwrap()
                .get::<Vec<cloud_terrastodon_shell::ShellShapeType>>()?;
            let root = &types[0];
            assert!(
                root.members.iter().any(|member| member.name == "item"),
                "expected list projection root, got {}",
                root.type_name
            );
            let projection = &types[1];
            let member_names: Vec<_> = projection
                .members
                .iter()
                .map(|member| (member.name.as_str(), member.type_name.as_str()))
                .collect();
            assert_eq!(
                member_names,
                [("key", "String"), ("value", "Result<String, String>")]
            );
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn live_voice_streaming_notebook_parses_and_preserves_token_and_speech_shapes() -> Result<()>
{
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::ShellPipelineShape;
    use cloud_terrastodon_shell::ShellVariables;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    let raw = include_str!("../../ui_egui/assets/live-voice-streaming.notebook.json");
    let cells: Vec<ShellNotebookCell> = facet_json::from_str(raw)?;
    preflight_notebook(&cells)?;

    let code_cells: Vec<&str> = cells
        .iter()
        .filter_map(|cell| match cell {
            ShellNotebookCell::Code(code) => Some(code.as_str()),
            ShellNotebookCell::Markdown(_) => None,
        })
        .collect();
    let tokens_cell = code_cells
        .iter()
        .find(|code| code.contains("ollama run") && code.contains("--stream"))
        .expect("expected streaming ollama run cell");
    let spoken_cell = code_cells
        .iter()
        .find(|code| code.contains("tts say --stream"))
        .expect("expected streaming tts say cell");

    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_origin(ExecutionOrigin::User);
            let mut variables = ShellVariables::default();
            let model_output = "echo llama3.2:latest | from string as OllamaModelName"
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables(&executor, Some(&variables), false)
                .await?
                .invoke_with_variables_mut(&executor, &mut variables)
                .await?;
            variables.set("model", model_output)?;

            let prepared_tokens = tokens_cell
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables(&executor, Some(&variables), false)
                .await?;
            assert!(prepared_tokens.is_background());
            let tokens_shape = prepared_tokens
                .output_shape()
                .expect("streaming ollama run must preserve OllamaStreamToken list shape");
            let ShellPipelineShape::List(item_shape) = tokens_shape else {
                panic!("expected List(OllamaStreamToken) shape for $tokens");
            };
            assert_eq!(item_shape.type_name().to_string(), "OllamaStreamToken");

            let shape_output = "$model | ollama run --prompt \"hi\" --stream | shape"
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables(&executor, Some(&variables), false)
                .await?
                .invoke_with_variables_mut(&executor, &mut variables)
                .await?;
            let types = shape_output
                .peek_facet()
                .unwrap()
                .get::<Vec<cloud_terrastodon_shell::ShellShapeType>>()?;
            let type_names: Vec<&str> = types.iter().map(|ty| ty.type_name.as_str()).collect();
            assert!(
                types
                    .iter()
                    .any(|ty| ty.type_name.contains("OllamaStreamToken")
                        && ty.members.iter().any(|m| m.name == "sequence")
                        && ty.members.iter().any(|m| m.name == "text")
                        && ty.members.iter().any(|m| m.name == "thinking")
                        && ty.members.iter().any(|m| m.name == "elapsed_ms")
                        && ty.members.iter().any(|m| m.name == "done")),
                "expected OllamaStreamToken fields in shape output: {type_names:?}"
            );

            let tokens_placeholder =
                "value '[{\"sequence\":1,\"text\":\"hello\",\"elapsed_ms\":1,\"done\":false}]'"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?
                    .invoke_with_variables_mut(&executor, &mut variables)
                    .await?;
            variables.set("tokens", tokens_placeholder)?;
            let prepared_spoken = spoken_cell
                .parse::<CloudTerrastodonShellExpression>()?
                .prepare_notebook_with_variables(&executor, Some(&variables), false)
                .await?;
            assert!(prepared_spoken.is_background());
            let spoken_shape = prepared_spoken
                .output_shape()
                .expect("streaming tts say must preserve SpokenToken list shape");
            let ShellPipelineShape::List(spoken_item_shape) = spoken_shape else {
                panic!("expected List(SpokenToken) shape for $spoken");
            };
            assert!(spoken_item_shape.is_shape(SpokenToken::SHAPE));
            eyre::Ok(())
        })
        .await
}
