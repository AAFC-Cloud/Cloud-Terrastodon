use crate::AgentApprovalStore;
use crate::CommandProfileId;
use crate::NotebookId;
use crate::NotebookStore;
use crate::NotebookSummary;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Create a new persisted Notebook with an explicit title.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCreateArgs {
    /// Notebook title shown in listings and snapshots.
    #[facet(figue::positional)]
    pub title: String,
    /// Pin a rule profile for human and agent cells.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
}

impl NotebookCreateArgs {
    pub(crate) fn invoke(
        self,
        store: &NotebookStore,
        rules: &AgentApprovalStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        if let Some(profile) = &self.profile {
            eyre::ensure!(
                executor.origin() == ExecutionOrigin::User,
                "Only a user can select a notebook profile"
            );
            rules.load()?.profile(profile)?;
        }
        let snapshot = store.create_with_profile(
            NotebookId::new(),
            self.title,
            executor.origin(),
            self.profile.unwrap_or_default(),
        )?;
        Ok(CliOutput::facet(NotebookSummary::from(&snapshot)))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        NotebookSummary::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCreateArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCreateArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCreateArgs,
    ShellCommandContextRequirement::new::<NotebookCreateArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);
