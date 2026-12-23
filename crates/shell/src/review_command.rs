use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::review_respond_cli::ReviewRespondArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
/// Respond to pending chat reviews.
#[derive(Facet)]
pub struct ReviewCommand {
    #[facet(figue::subcommand)]
    pub command: ReviewSubcommand,
}
#[derive(Facet)]
#[repr(u8)]
pub enum ReviewSubcommand {
    /// Submit a revision-bound decision.
    Respond(ReviewRespondArgs),
}
impl ReviewCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let ReviewSubcommand::Respond(args) = &self.command;
        let cmd = AgentShellCommand::for_args(args)?;
        Ok((cmd, cmd.name.clone(), false))
    }
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        rules: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        let ReviewSubcommand::Respond(args) = self.command;
        args.invoke(executor, rules)
    }
}
cloud_terrastodon_registry::register_thing!(ReviewCommand);
