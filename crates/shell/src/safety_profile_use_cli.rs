use crate::AgentApprovalStore;
use crate::AgentProfileSummary;
use crate::CommandProfileId;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// Select the profile followed by unpinned chats and notebooks.
#[derive(Debug, Facet)]
pub struct SafetyProfileUseArgs {
    /// Name an existing profile to make active.
    #[facet(figue::positional)]
    pub id: CommandProfileId,
}

impl SafetyProfileUseArgs {
    pub(crate) fn invoke(
        self,
        store: &AgentApprovalStore,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let policy = scope.with_deferral("changing the active rule profile", |_| {
            store.activate_profile(&self.id)
        })?;
        Ok(CliOutput::facet(AgentProfileSummary::from_policy(
            &policy, &self.id,
        )?))
    }
    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        <AgentProfileSummary>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(SafetyProfileUseArgs);
