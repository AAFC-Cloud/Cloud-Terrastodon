use crate::AgentApprovalStore;
use crate::FileOpenMode;
use crate::LiveFileHandle;
use crate::file_open_target::FileOpenTarget;
use crate::file_path_normalization::absolute;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;
#[derive(Facet)]
pub struct OpenCommand {
    #[facet(figue::positional)]
    pub path: PathBuf,
    #[facet(figue::named, default)]
    pub mode: FileOpenMode,
}
impl OpenCommand {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.path.as_os_str() == "$_" {
            return Ok(());
        }
        absolute(&self.path)
    }
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &AgentApprovalStore,
        target: FileOpenTarget,
    ) -> Result<CliOutput> {
        let file = target.open(store.directory())?;
        LiveFileHandle::lease(file, target.descriptor()?, executor)
    }
}
cloud_terrastodon_registry::register_thing!(OpenCommand);
cloud_terrastodon_registry::register_agent_command!(OpenCommand,ask_by_default:true,effects=[Read,Write]);
