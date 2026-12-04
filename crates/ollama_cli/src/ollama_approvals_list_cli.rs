use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_shell::AgentApprovalStore;
use eyre::Result;
use facet::Facet;

/// Show effective rules for all tool, command, and result gates.
#[derive(Debug, Facet)]
pub struct OllamaApprovalsListArgs {}

impl OllamaApprovalsListArgs {
    pub fn invoke(self) -> Result<CliOutput> {
        let policy = AgentApprovalStore::app_home().load()?;
        Ok(CliOutput::facet(policy.entries()?))
    }
}
