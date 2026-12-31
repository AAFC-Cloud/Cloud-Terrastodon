use arbitrary::Arbitrary;
use facet::Facet;
use teamy_tracing::capture::LogBuffer;
pub mod account;
pub mod add_work_dir;
pub mod agent;
mod shell_cli;
pub mod test;
pub use cloud_terrastodon_azure_cli as azure;
pub use cloud_terrastodon_azure_devops_cli as azure_devops;
pub mod cache;
pub mod clean;
pub mod copy_results;
pub mod dump;
pub mod dump_azure_devops;
pub mod dump_everything;
pub mod egui;
pub mod excalidraw;
pub mod extract_uuid;
pub mod get_path;
pub mod gitea;
pub mod jwt;
pub mod nslookup;
pub mod outage;
pub mod perform_code_generation_from_imports;
pub mod pick;
pub mod ratatui;
pub mod registry;
pub mod rest;
pub use cloud_terrastodon_source_cli as source;
pub mod terraform;
pub mod write_all_imports;

use self::account::AccountArgs;
use self::shell_cli::ShellArgs;
use self::test::TestArgs;
use crate::cli::add_work_dir::AddWorkDirArgs;
use crate::cli::agent::AgentArgs;
use crate::cli::cache::CacheArgs;
use crate::cli::clean::CleanArgs;
use crate::cli::copy_results::CopyResultsArgs;
use crate::cli::dump::DumpArgs;
use crate::cli::dump_azure_devops::DumpAzureDevOpsArgs;
use crate::cli::dump_everything::DumpEverythingArgs;
use crate::cli::egui::EguiArgs;
use crate::cli::excalidraw::ExcalidrawArgs;
use crate::cli::extract_uuid::ExtractUuidArgs;
use crate::cli::get_path::GetPathArgs;
use crate::cli::gitea::GiteaArgs;
use crate::cli::jwt::JwtArgs;
use crate::cli::nslookup::NslookupArgs;
use crate::cli::outage::OutageArgs;
use crate::cli::perform_code_generation_from_imports::PerformCodeGenerationFromImportsArgs;
use crate::cli::pick::PickArgs;
use crate::cli::ratatui::RatatuiArgs;
use crate::cli::registry::RegistryArgs;
use crate::cli::rest::RestArgs;
use crate::cli::terraform::TerraformArgs;
use crate::cli::write_all_imports::WriteAllImportsArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_bmc_helix_cli::BmcHelixArgs;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama_cli::OllamaArgs;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::EchoCommand;
use cloud_terrastodon_shell::FavoritesArgs;
use cloud_terrastodon_shell::ModArgs;
use cloud_terrastodon_shell::NotebookArgs;
use cloud_terrastodon_shell::SafetyArgs;
use cloud_terrastodon_shell::UiArgs;
use eyre::Result;

/// Top-level commands defined by the host.
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum CloudTerrastodonCommand {
    /// Manage named accounts and their explicit authentication sessions.
    Account(AccountArgs),
    /// List or run registered runtime verification cases.
    Test(TestArgs),
    /// Launch the Ratatui-based interface.
    Ratatui(RatatuiArgs),
    /// Launch the egui-based interface.
    Egui(EguiArgs),
    /// Interact with local Excalidraw documents through the filesystem.
    Excalidraw(ExcalidrawArgs),
    /// Return the supplied text, or pass through the previous result in a pipeline.
    Echo(EchoCommand),
    /// Inspect, register and select local mod builds.
    Mod(ModArgs),
    /// Remove generated artifacts.
    Clean(CleanArgs),
    /// Write Terraform import definitions for known resources.
    WriteAllImports(WriteAllImportsArgs),
    /// Perform code generation from existing import definitions.
    PerformCodeGenerationFromImports(PerformCodeGenerationFromImportsArgs),
    /// Dump all available data to disk for diagnostics.
    DumpEverything(DumpEverythingArgs),
    /// Dump Azure DevOps metadata to disk.
    DumpAzureDevOps(DumpAzureDevOpsArgs),
    /// Print the path to a well-known application directory.
    GetPath(GetPathArgs),
    /// Resolve DNS names to IP addresses.
    Nslookup(NslookupArgs),
    /// Investigate a suspected outage by correlating DNS with Azure resources.
    Outage(OutageArgs),
    /// Issue raw REST requests with service-specific authentication.
    Rest(RestArgs),
    /// Copy the latest run results to another location.
    CopyResults(CopyResultsArgs),
    /// Register a directory as a working directory.
    AddWorkDir(AddWorkDirArgs),
    /// Perform Terraform-specific operations.
    #[facet(figue::alias = "tf")]
    Terraform(TerraformArgs),
    /// Perform Gitea-specific operations via the `tea` CLI.
    #[facet(figue::alias = "gitea")]
    Tea(GiteaArgs),
    /// Manage BMC Helix servers and browse tickets and work orders.
    Helix(BmcHelixArgs),
    /// List installed Ollama models and run local conversations.
    Ollama(OllamaArgs),
    /// Manage Agent Chat conversations, windows and instructions.
    Agent(AgentArgs),
    /// Manage profiles and inspect command execution and disclosure permissions.
    Safety(SafetyArgs),
    /// Inspect, curate, and run event-sourced Notebooks.
    #[facet(figue::alias = "nb")]
    Notebook(NotebookArgs),
    /// Manage saved omnibar locations and folders.
    #[facet(figue::alias = "favourites", figue::alias = "bookmarks")]
    Favorites(FavoritesArgs),
    /// Inspect and customize Cloud Terrastodon's UI theme, locale, and action surfaces.
    Ui(UiArgs),
    /// Run a typed shell expression.
    Shell(ShellArgs),
    /// Decode or inspect JWTs.
    Jwt(JwtArgs),
    /// Extract UUIDs from text input (use '-' to read from stdin)
    ExtractUuid(ExtractUuidArgs),
    /// Pick from stdin or the filesystem
    Pick(PickArgs),
    /// Inspect and manage the command cache
    Cache(CacheArgs),
    /// Inspect registered types, Things, operations, functions and icons.
    Registry(RegistryArgs),
    /// Plan cloud inventories from read-only registry operations.
    Dump(DumpArgs),
}

impl<'a> Arbitrary<'a> for CloudTerrastodonCommand {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self::Rest(RestArgs::arbitrary(u)?))
    }
}
cloud_terrastodon_registry::register_thing!(CloudTerrastodonCommand);
cloud_terrastodon_registry::register_arbitrary!(CloudTerrastodonCommand);
impl CloudTerrastodonCommand {
    pub async fn invoke(
        self,
        cancellation: &CancellationScope,
        executor: &CloudTerrastodonExecutor,
        log_capture: Option<LogBuffer>,
    ) -> Result<CliOutput> {
        // Box child futures so large commands do not enlarge every dispatcher stack frame.
        match self {
            CloudTerrastodonCommand::Account(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Test(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Ratatui(args) => Box::pin(args.invoke(executor)).await,
            CloudTerrastodonCommand::Egui(args) => {
                Box::pin(args.invoke(executor, log_capture)).await
            }
            CloudTerrastodonCommand::Excalidraw(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Echo(args) => return args.invoke(None),
            CloudTerrastodonCommand::Mod(args) => return args.invoke(executor).await,
            CloudTerrastodonCommand::Clean(args) => {
                Box::pin(args.invoke(executor.cache()?, cancellation)).await
            }
            CloudTerrastodonCommand::WriteAllImports(args) => Box::pin(args.invoke(executor)).await,
            CloudTerrastodonCommand::PerformCodeGenerationFromImports(args) => {
                Box::pin(args.invoke(executor)).await
            }
            CloudTerrastodonCommand::DumpEverything(args) => Box::pin(args.invoke(executor)).await,
            CloudTerrastodonCommand::DumpAzureDevOps(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::GetPath(args) => Box::pin(args.invoke(cancellation)).await,
            CloudTerrastodonCommand::Nslookup(args) => Box::pin(args.invoke(cancellation)).await,
            CloudTerrastodonCommand::Outage(args) => Box::pin(args.invoke(executor)).await,
            CloudTerrastodonCommand::Rest(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::CopyResults(args) => Box::pin(args.invoke(cancellation)).await,
            CloudTerrastodonCommand::AddWorkDir(args) => Box::pin(args.invoke(cancellation)).await,
            CloudTerrastodonCommand::Terraform(args) => Box::pin(args.invoke(executor)).await,
            CloudTerrastodonCommand::Tea(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Helix(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Ollama(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Agent(args) => {
                let store = AgentApprovalStore::for_demo_scope(
                    executor.account_scope().map(|scope| scope.account_id()),
                );
                return Box::pin(args.invoke_with_executor(executor, &store)).await;
            }
            CloudTerrastodonCommand::Safety(args) => {
                let store = AgentApprovalStore::for_demo_scope(
                    executor.account_scope().map(|scope| scope.account_id()),
                );
                return Box::pin(args.invoke(executor, &store)).await;
            }
            CloudTerrastodonCommand::Favorites(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Notebook(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Ui(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Shell(args) => {
                return Box::pin(args.invoke(executor)).await;
            }
            CloudTerrastodonCommand::Jwt(args) => Box::pin(args.invoke(cancellation)).await,
            CloudTerrastodonCommand::ExtractUuid(args) => Box::pin(args.invoke(cancellation)).await,
            CloudTerrastodonCommand::Pick(args) => Box::pin(args.invoke(cancellation)).await,
            CloudTerrastodonCommand::Cache(args) => Box::pin(args.invoke(executor)).await,
            CloudTerrastodonCommand::Registry(args) => {
                return Box::pin(args.invoke(cancellation)).await;
            }
            CloudTerrastodonCommand::Dump(args) => {
                return Box::pin(args.invoke(cancellation)).await;
            }
        }?;
        Ok(CliOutput::none())
    }
}
