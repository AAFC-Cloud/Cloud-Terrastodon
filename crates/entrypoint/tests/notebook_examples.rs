//! Check the shipped cells against the actual application command tree.
//! Speech mods are external executables. Supply only their offline argument
//! and result contracts here. The staged mod test also checks their real schemas.
use cloud_terrastodon_app::{CliCommand, CliFamily, CliFamilyFuture, CliOutput, CliPipelineInput};
use cloud_terrastodon_entrypoint as _;
use cloud_terrastodon_execution::{CloudTerrastodonExecutor, ExecutionFuture};
use cloud_terrastodon_shell::{ShellNotebookCell, preflight_notebook};
use eyre::{Result, WrapErr};
use facet::{Facet, Shape};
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
