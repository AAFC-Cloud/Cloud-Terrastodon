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
leaf!(
    SayArgs,
    std::result::Result<String, String>,
    CliPipelineInput::required::<String>("text")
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
